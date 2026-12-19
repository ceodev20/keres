//! Vault cryptography (Stage 29 / ADR-035).
//!
//! Construction, from established primitives only (AGENTS.md §26,
//! PROFILE_PORTABILITY §25 — never hand-rolled ciphers):
//!
//! ```text
//! password --Argon2id(m=19MiB, t=2, p=1)--> 256-bit key --AES-256-GCM--> ciphertext
//! ```
//!
//! Argon2id parameters are the OWASP minimum for password-based encryption;
//! the salt (128-bit) and nonce (96-bit) come from the OS RNG. Wrong password
//! and tampered ciphertext are indistinguishable by design (`open` reports one
//! ambiguous error for both).

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::RngCore;
use sha2::{Digest, Sha256};

/// OWASP-minimum Argon2id cost for interactive password encryption.
pub const ARGON2_M_COST_KIB: u32 = 19_456;
pub const ARGON2_T_COST: u32 = 2;
pub const ARGON2_P_COST: u32 = 1;
pub const SALT_BYTES: usize = 16;
pub const NONCE_BYTES: usize = 12;
pub const KEY_BYTES: usize = 32;

fn b64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn b64_decode(text: &str) -> Result<Vec<u8>, crate::errors::KeresError> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|_| crate::errors::KeresError::session_vault_corrupt("invalid base64 encoding"))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Derives the 256-bit vault key. The cost is fixed per vault (stored in
/// `VaultKdf`) so future versions can raise it without breaking old files.
pub fn derive_key(
    password: &[u8],
    salt: &[u8],
    m_cost_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<[u8; KEY_BYTES], crate::errors::KeresError> {
    let params = Params::new(m_cost_kib, t_cost, p_cost, Some(KEY_BYTES))
        .map_err(|_| crate::errors::KeresError::session_vault_corrupt("invalid KDF parameters"))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; KEY_BYTES];
    argon2
        .hash_password_into(password, salt, &mut key)
        .map_err(|_| crate::errors::KeresError::session_vault_corrupt("key derivation failed"))?;
    Ok(key)
}

/// Encrypts vault plaintext. Returns `(salt_b64, nonce_b64, ciphertext_b64,
/// sha256_hex_of_ciphertext)`.
pub fn encrypt_session(
    password: &[u8],
    plaintext: &[u8],
) -> Result<(String, String, String, String), crate::errors::KeresError> {
    let mut salt = [0u8; SALT_BYTES];
    rand::thread_rng().fill_bytes(&mut salt);
    let key = derive_key(
        password,
        &salt,
        ARGON2_M_COST_KIB,
        ARGON2_T_COST,
        ARGON2_P_COST,
    )?;
    let mut nonce_bytes = [0u8; NONCE_BYTES];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| crate::errors::KeresError::internal("vault cipher init failed"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|_| crate::errors::KeresError::internal("vault encryption failed"))?;
    let sha = sha256_hex(&ciphertext);
    Ok((
        b64_encode(&salt),
        b64_encode(&nonce_bytes),
        b64_encode(&ciphertext),
        sha,
    ))
}

/// Decrypts vault ciphertext. Any failure — wrong password, tampered bytes,
/// truncated input — surfaces as the single ambiguous decrypt error.
fn fast_bundle_key(password: &[u8]) -> [u8; KEY_BYTES] {
    let mut hasher = Sha256::new();
    hasher.update(b"keres-cloud-bundle-v2\0");
    hasher.update(password);
    let digest = hasher.finalize();
    let mut key = [0u8; KEY_BYTES];
    key.copy_from_slice(&digest);
    key
}

/// Fast v2 Cloud bundle encryption for random high-entropy data keys.
pub fn encrypt_bundle_fast(
    password: &[u8],
    plaintext: &[u8],
) -> Result<(Vec<u8>, Vec<u8>, String), crate::errors::KeresError> {
    let key = fast_bundle_key(password);
    let mut nonce_bytes = [0u8; NONCE_BYTES];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| crate::errors::KeresError::internal("bundle cipher init failed"))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .map_err(|_| crate::errors::KeresError::internal("bundle encryption failed"))?;
    let sha = sha256_hex(&ciphertext);
    Ok((nonce_bytes.to_vec(), ciphertext, sha))
}

pub fn decrypt_bundle_fast(
    password: &[u8],
    nonce: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, crate::errors::KeresError> {
    if nonce.len() != NONCE_BYTES {
        return Err(crate::errors::KeresError::session_vault_decrypt_failed());
    }
    let key = fast_bundle_key(password);
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| crate::errors::KeresError::session_vault_decrypt_failed())?;
    cipher
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| crate::errors::KeresError::session_vault_decrypt_failed())
}

pub fn decrypt_session(
    password: &[u8],
    salt_b64: &str,
    nonce_b64: &str,
    ciphertext_b64: &str,
) -> Result<Vec<u8>, crate::errors::KeresError> {
    let salt = b64_decode(salt_b64)?;
    let nonce = b64_decode(nonce_b64)?;
    let ciphertext = b64_decode(ciphertext_b64)?;
    if nonce.len() != NONCE_BYTES {
        return Err(crate::errors::KeresError::session_vault_decrypt_failed());
    }
    // Only the current cost opens v1 vaults; other costs fail closed here
    // (future versions dispatch on `VaultKdf` instead of rejecting).
    let key = derive_key(
        password,
        &salt,
        ARGON2_M_COST_KIB,
        ARGON2_T_COST,
        ARGON2_P_COST,
    )
    .map_err(|_| crate::errors::KeresError::session_vault_decrypt_failed())?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| crate::errors::KeresError::session_vault_decrypt_failed())?;
    cipher
        .decrypt(Nonce::from_slice(&nonce), ciphertext.as_ref())
        .map_err(|_| crate::errors::KeresError::session_vault_decrypt_failed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_decrypts_with_same_password() {
        let (salt, nonce, ct, sha) = encrypt_session(b"correct horse", b"{\"a\":1}").unwrap();
        assert_eq!(sha.len(), 64);
        let plain = decrypt_session(b"correct horse", &salt, &nonce, &ct).unwrap();
        assert_eq!(plain, b"{\"a\":1}");
    }

    #[test]
    fn wrong_password_and_tamper_are_indistinguishable() {
        let (salt, nonce, ct, _) = encrypt_session(b"right", b"secret").unwrap();
        let wrong = decrypt_session(b"wrong", &salt, &nonce, &ct).unwrap_err();
        assert_eq!(wrong.code, "SESSION_VAULT_DECRYPT_FAILED");
        let mut tampered = b64_decode(&ct).unwrap();
        tampered[0] ^= 0x01;
        let tampered_b64 = b64_encode(&tampered);
        let tampered_err = decrypt_session(b"right", &salt, &nonce, &tampered_b64).unwrap_err();
        assert_eq!(tampered_err.code, wrong.code);
    }

    #[test]
    fn salts_and_nonces_are_unique() {
        let (s1, n1, _, _) = encrypt_session(b"p", b"x").unwrap();
        let (s2, n2, _, _) = encrypt_session(b"p", b"x").unwrap();
        assert_ne!(s1, s2);
        assert_ne!(n1, n2);
    }
}
