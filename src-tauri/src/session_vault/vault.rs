//! Vault create/open/report (Stage 29 / ADR-035).

use zeroize::Zeroizing;

use crate::automation::model::StorageStateModel;
use crate::errors::KeresError;
use crate::session_vault::crypto;
use crate::session_vault::model::{
    CompatibilityReport, ReportTarget, VaultFile, VaultKdf, VaultMeta, MAX_COOKIES,
    MAX_PLAINTEXT_BYTES, MAX_STORAGE_ENTRIES, VAULT_FORMAT, VAULT_VERSION,
};

/// Validates capture-time bounds before encryption. Counts only — values
/// never enter errors or logs.
fn check_state_bounds(state: &StorageStateModel) -> Result<(), KeresError> {
    if state.cookies.len() > MAX_COOKIES {
        return Err(KeresError::session_vault_too_large());
    }
    let entries: usize = state
        .origins
        .iter()
        .map(|origin| origin.local_storage.len() + origin.session_storage.len())
        .sum();
    if entries > MAX_STORAGE_ENTRIES {
        return Err(KeresError::session_vault_too_large());
    }
    Ok(())
}

/// Encrypts a captured `StorageStateModel` into a vault document.
pub fn create_vault(
    state: &StorageStateModel,
    meta: &VaultMeta,
    password: &Zeroizing<String>,
) -> Result<VaultFile, KeresError> {
    check_state_bounds(state)?;
    let plaintext = serde_json::to_vec(state)
        .map_err(|error| KeresError::session_vault_corrupt(error.to_string()))?;
    if plaintext.len() > MAX_PLAINTEXT_BYTES {
        return Err(KeresError::session_vault_too_large());
    }
    let (salt_b64, nonce_b64, ciphertext_b64, sha256_hex) =
        crypto::encrypt_session(password.as_bytes(), &plaintext)?;
    Ok(VaultFile {
        format: VAULT_FORMAT.to_string(),
        version: VAULT_VERSION,
        profile_id: meta.profile_id.clone(),
        environment_id: meta.environment_id.clone(),
        target_os: meta.target_os.clone(),
        engine: meta.engine.clone(),
        captured_at_ms: meta.captured_at_ms,
        keres_version: env!("CARGO_PKG_VERSION").to_string(),
        kdf: VaultKdf::current(salt_b64),
        nonce_b64,
        ciphertext_b64,
        sha256_hex,
    })
}

/// Parses vault envelope JSON without decrypting (used by import/list to
/// validate structure and report provenance before the password exists).
pub fn inspect_vault_text(text: &str) -> Result<VaultFile, KeresError> {
    let vault: VaultFile = serde_json::from_str(text)
        .map_err(|error| KeresError::session_vault_corrupt(error.to_string()))?;
    if vault.format != VAULT_FORMAT {
        return Err(KeresError::session_vault_corrupt(
            "not a Keres session vault",
        ));
    }
    if vault.version != VAULT_VERSION {
        return Err(KeresError::session_vault_incompatible(vault.version));
    }
    Ok(vault)
}

/// Decrypts a vault into login state. Ciphertext size is capped before the
/// KDF runs so hostile files fail fast.
pub fn open_vault(
    vault: &VaultFile,
    password: &Zeroizing<String>,
) -> Result<StorageStateModel, KeresError> {
    if vault.format != VAULT_FORMAT {
        return Err(KeresError::session_vault_corrupt(
            "not a Keres session vault",
        ));
    }
    if vault.version != VAULT_VERSION {
        return Err(KeresError::session_vault_incompatible(vault.version));
    }
    // Ciphertext expands plaintext by GCM tag (16 B) plus base64 (~4/3):
    // reject absurd sizes before spending Argon2 time.
    if vault.ciphertext_b64.len() > MAX_PLAINTEXT_BYTES * 2 {
        return Err(KeresError::session_vault_too_large());
    }
    let plaintext = crypto::decrypt_session(
        password.as_bytes(),
        &vault.kdf.salt_b64,
        &vault.nonce_b64,
        &vault.ciphertext_b64,
    )?;
    if plaintext.len() > MAX_PLAINTEXT_BYTES {
        return Err(KeresError::session_vault_too_large());
    }
    let state: StorageStateModel = serde_json::from_slice(&plaintext)
        .map_err(|_| KeresError::session_vault_decrypt_failed())?;
    check_state_bounds(&state)?;
    Ok(state)
}

/// Builds the restore report: what the vault holds and what may still
/// rechallenge on the destination. Pure function — no I/O, no secrets.
pub fn compatibility_report(vault: &VaultFile, target: &ReportTarget) -> CompatibilityReport {
    let mut warnings = Vec::new();
    if vault.target_os != target.target_os {
        warnings.push(format!(
            "vault appears as {} but the destination profile appears as {}; sites may rechallenge",
            vault.target_os, target.target_os
        ));
    }
    if vault.engine != target.engine {
        warnings.push(format!(
            "vault was captured on {} but the destination uses {}; cookies transfer, some storage may not apply",
            vault.engine, target.engine
        ));
    }
    if target.headless {
        warnings.push(
            "destination runs headless; display and media signals come from the pinned environment, not a screen"
                .to_string(),
        );
    }
    if vault.target_os != target.host_os && target.target_os != target.host_os {
        warnings.push(
            "destination host OS differs from the pinned OS; browser signals stay pinned but network and fonts differ"
                .to_string(),
        );
    }
    // The network always differs after a move (new IP/route): state this once
    // so "perfect" is never overpromised.
    warnings.push(
        "the network identity changed with the move; some sites may ask for re-login regardless"
            .to_string(),
    );
    CompatibilityReport {
        can_restore: true,
        cookies: 0,
        origins: 0,
        vault_target_os: vault.target_os.clone(),
        profile_target_os: target.target_os.clone(),
        vault_engine: vault.engine.clone(),
        profile_engine: target.engine.clone(),
        warnings,
    }
}

/// Same as [`compatibility_report`] with decrypted counts filled in.
pub fn compatibility_report_with_counts(
    vault: &VaultFile,
    state: &StorageStateModel,
    target: &ReportTarget,
) -> CompatibilityReport {
    let mut report = compatibility_report(vault, target);
    report.cookies = state.cookies.len();
    report.origins = state.origins.len();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::{CookieModel, StorageEntry, StorageOriginState};

    fn sample_state() -> StorageStateModel {
        StorageStateModel {
            cookies: vec![CookieModel {
                name: "session".into(),
                value: "abc".into(),
                domain: "example.com".into(),
                path: "/".into(),
                secure: true,
                http_only: true,
                same_site: Some("Lax".into()),
                expires_ms: None,
            }],
            origins: vec![StorageOriginState {
                origin: "https://example.com".into(),
                local_storage: vec![StorageEntry {
                    key: "k".into(),
                    value: "v".into(),
                }],
                session_storage: Vec::new(),
            }],
        }
    }

    fn sample_meta() -> VaultMeta {
        VaultMeta {
            profile_id: "profile_1".into(),
            environment_id: "environment_1".into(),
            target_os: "windows".into(),
            engine: "chromium".into(),
            captured_at_ms: 1,
        }
    }

    #[test]
    fn create_open_round_trip() {
        let password = Zeroizing::new("vault-password".to_string());
        let vault = create_vault(&sample_state(), &sample_meta(), &password).unwrap();
        assert_eq!(vault.format, VAULT_FORMAT);
        assert_eq!(vault.sha256_hex.len(), 64);
        let state = open_vault(&vault, &password).unwrap();
        assert_eq!(state, sample_state());
    }

    #[test]
    fn inspect_rejects_non_vault_json() {
        assert!(inspect_vault_text("{\"format\":\"nope\"}").is_err());
    }

    #[test]
    fn inspect_rejects_future_version() {
        let password = Zeroizing::new("p".to_string());
        let mut vault = create_vault(&sample_state(), &sample_meta(), &password).unwrap();
        vault.version = 999;
        let text = serde_json::to_string(&vault).unwrap();
        let error = inspect_vault_text(&text).unwrap_err();
        assert_eq!(error.code, "SESSION_VAULT_INCOMPATIBLE");
    }

    #[test]
    fn report_warns_on_os_and_engine_mismatch() {
        let password = Zeroizing::new("p".to_string());
        let vault = create_vault(&sample_state(), &sample_meta(), &password).unwrap();
        let target = ReportTarget {
            target_os: "windows".into(),
            engine: "camoufox".into(),
            headless: true,
            host_os: "linux".into(),
        };
        let report = compatibility_report(&vault, &target);
        assert!(report.can_restore);
        assert!(report.warnings.iter().any(|w| w.contains("camoufox")));
        assert!(report.warnings.iter().any(|w| w.contains("headless")));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("network identity")));
    }

    #[test]
    fn oversized_state_is_refused_before_encryption() {
        let password = Zeroizing::new("p".to_string());
        let mut state = sample_state();
        state.cookies = (0..MAX_COOKIES + 1)
            .map(|i| CookieModel {
                name: format!("c{i}"),
                value: "v".into(),
                domain: "example.com".into(),
                path: "/".into(),
                secure: false,
                http_only: false,
                same_site: None,
                expires_ms: None,
            })
            .collect();
        let error = create_vault(&state, &sample_meta(), &password).unwrap_err();
        assert_eq!(error.code, "SESSION_VAULT_TOO_LARGE");
    }
}
