//! Entitlement cache: seal, validate, grace (Stage 26).
//!
//! The on-disk cache is tamper-evident, not tamper-proof: the seal is
//! `sha256(seal_key || canonical_payload_json)` where the seal key lives in
//! the OS keyring. Deleting the cache just drops to Free — there is no
//! privilege in forging it, only in keeping a stale Pro alive past grace,
//! which the `valid_until_ms` window bounds to 30 days.

use sha2::{Digest, Sha256};

use super::model::{Entitlement, GRACE_PERIOD_MS, STALE_AFTER_MS};
use super::store::SealedEntitlement;
use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;

/// Keyring id for the cache seal key. Random per install, never leaves the
/// keyring except into the seal hash.
pub const SEAL_KEY_CREDENTIAL_ID: &str = "keres::entitlement_seal_key";
/// Keyring id for the account refresh token.
pub const REFRESH_TOKEN_CREDENTIAL_ID: &str = "keres::account_refresh";

/// Canonical payload encoding: compact JSON of the entitlement. One producer
/// (this module) and one consumer (`verify`), so compact form is stable.
pub fn canonical_payload(entitlement: &Entitlement) -> Vec<u8> {
    serde_json::to_vec(entitlement).unwrap_or_default()
}

pub fn compute_seal(seal_key: &str, payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seal_key.as_bytes());
    hasher.update([0x1f]);
    hasher.update(payload);
    hex_encode(&hasher.finalize())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Resolves the seal key from the keyring, generating and storing one on
/// first use. The generated value uses the std-only token generator (same
/// pattern as the MCP loopback tokens — no `rand` dependency).
pub fn seal_key(credentials: &dyn CredentialStore) -> Result<String, KeresError> {
    if let Some((_, key)) = credentials.get(SEAL_KEY_CREDENTIAL_ID)? {
        if !key.is_empty() {
            return Ok(key);
        }
    }
    let key = crate::mcp::auth::generate_token();
    credentials.set(SEAL_KEY_CREDENTIAL_ID, "seal", &key)?;
    Ok(key)
}

pub fn seal(
    entitlement: &Entitlement,
    credentials: &dyn CredentialStore,
) -> Result<SealedEntitlement, KeresError> {
    let key = seal_key(credentials)?;
    let payload = canonical_payload(entitlement);
    let seal = compute_seal(&key, &payload);
    Ok(SealedEntitlement {
        payload: entitlement.clone(),
        seal,
    })
}

/// Verifies the seal. `Ok(None)` = no cache. `Err` = tampered/corrupt (the
/// caller drops to Free and reports honestly; see manager).
pub fn verify(
    sealed: &SealedEntitlement,
    credentials: &dyn CredentialStore,
) -> Result<Option<Entitlement>, KeresError> {
    let key = seal_key(credentials)?;
    let expected = compute_seal(&key, &canonical_payload(&sealed.payload));
    if constant_time_eq(&expected, &sealed.seal) {
        Ok(Some(sealed.payload.clone()))
    } else {
        Err(KeresError::storage(
            "the saved Pro entitlement looks tampered with or corrupted; sign in again to repair it",
        ))
    }
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Applies the offline policy to a verified cached entitlement:
///
///   - past `valid_until_ms` → `ENTITLEMENT_EXPIRED` (caller drops to Free).
///   - past `cached_at + STALE_AFTER` but within grace → same entitlement
///     with `stale: true` (warning, still valid).
///   - otherwise unchanged.
///
/// Fresh server snapshots always pass through here too so `stale` clears.
pub fn apply_offline_policy(
    mut entitlement: Entitlement,
    now_ms: u64,
) -> Result<Entitlement, KeresError> {
    if now_ms > entitlement.valid_until_ms {
        return Err(KeresError::entitlement_expired());
    }
    entitlement.stale = now_ms.saturating_sub(entitlement.cached_at_ms) > STALE_AFTER_MS;
    // Clamp absurd server windows to the 30-day policy maximum.
    let max_valid = entitlement.cached_at_ms.saturating_add(GRACE_PERIOD_MS);
    if entitlement.valid_until_ms > max_valid {
        entitlement.valid_until_ms = max_valid;
    }
    Ok(entitlement)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::model::{Plan, PLAN_VERSION};

    // Tests use an in-memory credential stand-in via the network module's
    // test fake. Import path is crate-internal; keep the seam trait-based.
    #[test]
    fn seal_and_verify_round_trips() {
        let credentials = InMemoryForTest::default();
        let entitlement = Entitlement {
            plan: Plan::Pro,
            plan_version: PLAN_VERSION,
            profile_cap: None,
            sync_enabled: true,
            cli_enabled: true,
            cloud_enabled: true,
            cached_at_ms: 1_000,
            valid_until_ms: 2_000,
            stale: false,
        };
        let sealed = seal(&entitlement, &credentials).unwrap();
        assert_eq!(verify(&sealed, &credentials).unwrap().unwrap(), entitlement);
    }

    #[test]
    fn tampered_payload_fails_verification() {
        let credentials = InMemoryForTest::default();
        let entitlement = Entitlement::free(1_000);
        let mut sealed = seal(&entitlement, &credentials).unwrap();
        sealed.payload.sync_enabled = true;
        assert!(verify(&sealed, &credentials).is_err());
    }

    #[test]
    fn tampered_seal_fails_verification() {
        let credentials = InMemoryForTest::default();
        let mut sealed = seal(&Entitlement::free(1_000), &credentials).unwrap();
        sealed.seal = "00".repeat(32);
        assert!(verify(&sealed, &credentials).is_err());
    }

    #[test]
    fn different_keyring_rejects_foreign_cache() {
        let writer = InMemoryForTest::default();
        let reader = InMemoryForTest::default();
        let sealed = seal(&Entitlement::free(1_000), &writer).unwrap();
        assert!(verify(&sealed, &reader).is_err());
    }

    #[test]
    fn stale_flag_after_seven_days_within_grace() {
        let mut entitlement = Entitlement::free(1_000);
        entitlement.valid_until_ms = 1_000 + GRACE_PERIOD_MS;
        let out = apply_offline_policy(entitlement, 1_000 + STALE_AFTER_MS + 1).unwrap();
        assert!(out.stale);
    }

    #[test]
    fn expired_past_grace_is_an_error() {
        let mut entitlement = Entitlement::free(1_000);
        entitlement.valid_until_ms = 2_000;
        let error = apply_offline_policy(entitlement, 2_001).unwrap_err();
        assert_eq!(error.code, "ENTITLEMENT_EXPIRED");
    }

    #[test]
    fn fresh_snapshot_clears_stale() {
        let mut entitlement = Entitlement::free(1_000);
        entitlement.stale = true;
        let out = apply_offline_policy(entitlement, 1_001).unwrap();
        assert!(!out.stale);
    }

    // Minimal in-test credential fake (the network module's fake is
    // #[cfg(test)]-gated to its own module, so this mirrors it here).
    #[derive(Default)]
    struct InMemoryForTest {
        entries: std::sync::Mutex<std::collections::HashMap<String, (String, String)>>,
    }

    impl CredentialStore for InMemoryForTest {
        fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
            self.entries
                .lock()
                .expect("lock poisoned")
                .insert(id.to_string(), (username.to_string(), password.to_string()));
            Ok(())
        }

        fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
            Ok(self.entries.lock().expect("lock poisoned").get(id).cloned())
        }

        fn delete(&self, id: &str) -> Result<(), KeresError> {
            self.entries.lock().expect("lock poisoned").remove(id);
            Ok(())
        }
    }
}
