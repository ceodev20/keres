//! Gateway bearer-token authentication (Stage 12).
//!
//! Reuses the Stage 11 std-only token machinery (`mcp::auth`) under the
//! gateway's own keyring credential id (`gateway::local`), so each local
//! automation surface rotates independently. The threat model is identical to
//! ADR-011 §5, stated honestly: loopback binding keeps other machines out;
//! same-user processes can read the OS keyring by design of the OS — that
//! residual risk is documented, not hidden.

use std::sync::RwLock;

use crate::errors::KeresError;
use crate::gateway::GATEWAY_TOKEN_CREDENTIAL_ID;
use crate::network::credential_store::CredentialStore;

pub use crate::mcp::auth::{bearer_token, constant_time_eq};

/// Owns the local gateway token. Same caching contract as the MCP service:
/// verification never performs keyring I/O after warm-up; rotation updates
/// both cache and store.
pub struct TokenService {
    inner: crate::mcp::auth::TokenService,
    cached: RwLock<Option<String>>,
}

impl TokenService {
    pub fn new(store: std::sync::Arc<dyn CredentialStore>) -> Self {
        Self {
            inner: crate::mcp::auth::TokenService::with_credential(
                store,
                GATEWAY_TOKEN_CREDENTIAL_ID,
                "gateway-local",
            ),
            cached: RwLock::new(None),
        }
    }

    /// Returns the active token, generating and persisting one on first use.
    pub fn token(&self) -> Result<String, KeresError> {
        if let Some(token) = self.cached.read().expect("token cache poisoned").clone() {
            return Ok(token);
        }
        let token = self.inner.token()?;
        *self.cached.write().expect("token cache poisoned") = Some(token.clone());
        Ok(token)
    }

    /// Replaces the active token with a freshly generated one.
    pub fn rotate(&self) -> Result<String, KeresError> {
        let token = self.inner.rotate()?;
        *self.cached.write().expect("token cache poisoned") = Some(token.clone());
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
    use std::sync::Arc;

    fn service() -> TokenService {
        TokenService::new(std::sync::Arc::new(InMemoryCredentialStore::new()))
    }

    #[test]
    fn gateway_token_is_isolated_from_mcp_credential() {
        let store: std::sync::Arc<dyn CredentialStore> =
            std::sync::Arc::new(InMemoryCredentialStore::new());
        let mcp = crate::mcp::auth::TokenService::new(Arc::clone(&store));
        let gateway = TokenService::new(Arc::clone(&store));
        let mcp_token = mcp.rotate().unwrap();
        let gateway_token = gateway.token().unwrap();
        assert_ne!(mcp_token, gateway_token);
        // Rotating one does not disturb the other.
        gateway.rotate().unwrap();
        assert!(mcp.verify(&mcp_token).unwrap());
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
}
