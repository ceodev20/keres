//! Local MCP bearer-token authentication (Stage 11).
//!
//! Threat model, stated honestly (AGENTS.md §20/§51):
//!
//! - The HTTP transport binds to `127.0.0.1` only; remote machines cannot
//!   reach it.
//! - The bearer token gates *local* processes: another user's processes and
//!   anything without the token are rejected. Same-user processes can read the
//!   OS keyring by design of the OS — that residual risk is documented, not
//!   hidden. Rotation is supported so a leaked token can be replaced.
//! - Tokens never appear in logs (`token`/`authorization` are redacted) and
//!   never in config files.

use std::sync::RwLock;

use crate::errors::KeresError;
use crate::mcp::MCP_TOKEN_CREDENTIAL_ID;
use crate::network::credential_store::CredentialStore;

/// Generates a 128-bit token as 32 lowercase hex characters.
///
/// Keres has no `rand` crate dependency (repo rule). Entropy is mixed from a
/// nanosecond clock, the process id, a process-lifetime counter, and an ASLR
/// address value, then expanded through SplitMix64 — the same std-only pattern
/// used for environment seeds. Sufficient for a loopback-scoped credential;
/// rotation is cheap if one ever leaks.
pub fn generate_token() -> String {
    use crate::fingerprint::seed::{fnv1a64, SplitMix64};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let pid = u64::from(std::process::id());
    // A code-section address from the ASLR layout adds per-boot entropy that
    // a second process starting in the same nanosecond cannot predict.
    static ASLR_ANCHOR: u8 = 0;
    let address = &ASLR_ANCHOR as *const u8 as u64;

    let mut bytes = Vec::with_capacity(32);
    bytes.extend_from_slice(&nanos.to_le_bytes());
    bytes.extend_from_slice(&pid.to_le_bytes());
    bytes.extend_from_slice(&counter.to_le_bytes());
    bytes.extend_from_slice(&address.to_le_bytes());

    let mut rng = SplitMix64::from_seed(&fnv1a64(&bytes).to_le_bytes());
    let mut token = String::with_capacity(32);
    while token.len() < 32 {
        let chunk = rng.next();
        let part = format!("{chunk:016x}");
        let needed = 32 - token.len();
        token.push_str(&part[..needed.min(part.len())]);
    }
    token
}

/// Constant-time equality over byte strings. Length differences still leak
/// length only, which reveals nothing usable about the token content here.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    let mut diff = (a.len() ^ b.len()) as u8;
    let len = a.len().max(b.len());
    for index in 0..len {
        let left = a.get(index).copied().unwrap_or(0);
        let right = b.get(index).copied().unwrap_or(0);
        diff |= left ^ right;
    }
    diff == 0
}

/// Extracts `Bearer <token>` from an Authorization header value.
pub fn bearer_token(header_value: &str) -> Option<&str> {
    let rest = header_value.strip_prefix("Bearer ").or_else(|| {
        header_value
            .strip_prefix("bearer ")
            .or_else(|| header_value.strip_prefix("BEARER "))
    })?;
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Owns a local bearer token: generation, keyring persistence, caching, and
/// verification. The cache is authoritative at runtime so verification does
/// not hit the OS keyring on every request; rotation updates both.
///
/// The credential id is parameterized so each local automation surface owns
/// its own secret (MCP uses `mcp::local`, the Stage 12 gateway uses
/// `gateway::local`): rotating one never silently breaks the other.
pub struct TokenService {
    store: std::sync::Arc<dyn CredentialStore>,
    credential_id: &'static str,
    label: &'static str,
    cached: RwLock<Option<String>>,
}

impl TokenService {
    pub fn new(store: std::sync::Arc<dyn CredentialStore>) -> Self {
        Self::with_credential(store, MCP_TOKEN_CREDENTIAL_ID, "mcp-local")
    }

    /// A token service under an explicit keyring credential id.
    pub fn with_credential(
        store: std::sync::Arc<dyn CredentialStore>,
        credential_id: &'static str,
        label: &'static str,
    ) -> Self {
        Self {
            store,
            credential_id,
            label,
            cached: RwLock::new(None),
        }
    }

    fn load_from_store(&self) -> Result<Option<String>, KeresError> {
        Ok(self
            .store
            .get(self.credential_id)?
            .map(|(_, password)| password))
    }

    /// Returns the active token, generating and persisting one on first use.
    pub fn token(&self) -> Result<String, KeresError> {
        if let Some(token) = self.cached.read().expect("token cache poisoned").clone() {
            return Ok(token);
        }
        if let Some(existing) = self.load_from_store()? {
            *self.cached.write().expect("token cache poisoned") = Some(existing.clone());
            return Ok(existing);
        }
        self.rotate()
    }

    /// Replaces the active token with a freshly generated one.
    pub fn rotate(&self) -> Result<String, KeresError> {
        let token = generate_token();
        // The username half of the keyring credential is a stable label; the
        // secret lives in the password half.
        self.store.set(self.credential_id, self.label, &token)?;
        *self.cached.write().expect("token cache poisoned") = Some(token.clone());
        log::info!(
            "local access token rotated (credential={})",
            self.credential_id
        );
        Ok(token)
    }

    /// Verifies a presented token against the active one.
    pub fn verify(&self, presented: &str) -> Result<bool, KeresError> {
        let active = self.token()?;
        Ok(constant_time_eq(presented, &active))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::credential_store::InMemoryCredentialStore;

    fn service() -> TokenService {
        TokenService::new(std::sync::Arc::new(InMemoryCredentialStore::new()))
    }

    #[test]
    fn tokens_are_32_hex_characters_and_unique() {
        let first = generate_token();
        let second = generate_token();
        assert_eq!(first.len(), 32);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn token_persists_across_service_instances_via_the_store() {
        let store: std::sync::Arc<dyn CredentialStore> =
            std::sync::Arc::new(InMemoryCredentialStore::new());
        let first = TokenService::new(store.clone()).rotate().unwrap();
        let second = TokenService::new(store).token().unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn rotate_replaces_the_active_token() {
        let service = service();
        let first = service.token().unwrap();
        let second = service.rotate().unwrap();
        assert_ne!(first, second);
        assert!(service.verify(&second).unwrap());
        assert!(!service.verify(&first).unwrap());
    }

    #[test]
    fn verify_rejects_wrong_tokens() {
        let service = service();
        assert!(!service.verify("not-the-token").unwrap());
    }

    #[test]
    fn constant_time_eq_matches_std_semantics() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
        assert!(!constant_time_eq("", "a"));
        assert!(constant_time_eq("", ""));
    }

    #[test]
    fn bearer_token_parses_authorization_header() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("bearer xyz "), Some("xyz"));
        assert_eq!(bearer_token("Basic abc"), None);
        assert_eq!(bearer_token("Bearer "), None);
        assert_eq!(bearer_token(""), None);
    }
}
