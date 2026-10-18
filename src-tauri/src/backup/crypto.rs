//! Per-file authenticated encryption for backups (Stage 30 / ADR-036).
//!
//! Same construction as the session vault (established primitives only,
//! AGENTS.md §26): `password --Argon2id--> 256-bit key --AES-256-GCM--> file`.
//! One salt per backup (stored in the plaintext manifest), one random nonce
//! per file (stored beside its hash). Wrong password and tampered bytes are
//! indistinguishable by design — both surface as `BACKUP_DECRYPT_FAILED`.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use rand::RngCore;

use super::model::KdfParams;
use crate::errors::KeresError;

/// Reuses the vault-grade Argon2id cost so backup passwords get identical
/// protection to login vaults. Single source of truth lives in
/// `session_vault::crypto`; these constants mirror it deliberately so a
/// future cost bump touches both call sites in one review.
pub use crate::session_vault::crypto::{
    derive_key, ARGON2_M_COST_KIB, ARGON2_P_COST, ARGON2_T_COST, NONCE_BYTES, SALT_BYTES,
};

fn b64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn b64_decode(text: &str) -> Result<Vec<u8>, KeresError> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|_| KeresError::backup_corrupted("invalid base64 encoding in backup manifest"))
}

/// Fresh per-backup KDF parameters (salt from the OS RNG).
pub fn fresh_kdf() -> Result<(KdfParams, Vec<u8>), KeresError> {
    let mut salt = vec![0u8; SALT_BYTES];
    rand::thread_rng().fill_bytes(&mut salt);
    Ok((
        KdfParams {
            algorithm: "argon2id".to_string(),
            m_cost_kib: ARGON2_M_COST_KIB,
            t_cost: ARGON2_T_COST,
            p_cost: ARGON2_P_COST,
            salt_b64: b64_encode(&salt),
        },
        salt,
    ))
}

/// KDF parameters for opening an existing backup: only the stored cost opens
/// it (future versions dispatch on these fields instead of failing closed).
pub fn open_kdf(params: &KdfParams) -> Result<Vec<u8>, KeresError> {
    if params.algorithm != "argon2id"
        || params.m_cost_kib != ARGON2_M_COST_KIB
        || params.t_cost != ARGON2_T_COST
        || params.p_cost != ARGON2_P_COST
    {
        return Err(KeresError::backup_version_unsupported(format!(
            "unsupported backup KDF {}",
            params.algorithm
        )));
    }
    let salt = b64_decode(&params.salt_b64)?;
    if salt.len() != SALT_BYTES {
        return Err(KeresError::backup_corrupted(
            "backup KDF salt has an unexpected length",
        ));
    }
    Ok(salt)
}

/// Encrypts one file's bytes. Returns `(nonce_b64, ciphertext)`.
pub fn encrypt_file(key: &[u8; 32], plaintext: &[u8]) -> Result<(String, Vec<u8>), KeresError> {
    let mut nonce_bytes = [0u8; NONCE_BYTES];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| KeresError::internal("backup cipher init failed"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|_| KeresError::internal("backup encryption failed"))?;
    Ok((b64_encode(&nonce_bytes), ciphertext))
}

/// Decrypts one file's bytes. Any failure is the single ambiguous error.
pub fn decrypt_file(
    key: &[u8; 32],
    nonce_b64: &str,
    ciphertext: &[u8],
) -> Result<Vec<u8>, KeresError> {
    let nonce = b64_decode(nonce_b64).map_err(|_| KeresError::backup_decrypt_failed())?;
    if nonce.len() != NONCE_BYTES {
        return Err(KeresError::backup_decrypt_failed());
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| KeresError::backup_decrypt_failed())?;
    cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext)
        .map_err(|_| KeresError::backup_decrypt_failed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_round_trip() {
        let (params, salt) = fresh_kdf().unwrap();
        let key = derive_key(
            b"pw",
            &salt,
            params.m_cost_kib,
            params.t_cost,
            params.p_cost,
        )
        .unwrap();
        let (nonce, ct) = encrypt_file(&key, b"workspace-bytes").unwrap();
        assert_eq!(decrypt_file(&key, &nonce, &ct).unwrap(), b"workspace-bytes");
    }

    #[test]
    fn wrong_key_and_tamper_share_one_error() {
        let (params, salt) = fresh_kdf().unwrap();
        let key = derive_key(
            b"right",
            &salt,
            params.m_cost_kib,
            params.t_cost,
            params.p_cost,
        )
        .unwrap();
        let other = derive_key(
            b"wrong",
            &salt,
            params.m_cost_kib,
            params.t_cost,
            params.p_cost,
        )
        .unwrap();
        let (nonce, ct) = encrypt_file(&key, b"secret").unwrap();
        assert_eq!(
            decrypt_file(&other, &nonce, &ct).unwrap_err().code,
            "BACKUP_DECRYPT_FAILED"
        );
        let mut tampered = ct.clone();
        tampered[0] ^= 0x01;
        assert_eq!(
            decrypt_file(&key, &nonce, &tampered).unwrap_err().code,
            "BACKUP_DECRYPT_FAILED"
        );
    }
}
