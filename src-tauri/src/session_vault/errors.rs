//! Structured errors for session vaults (Stage 29 / ADR-035).
//!
//! Vault failures are recoverable and carry the `Session` category. Messages
//! are deliberately coarse: decrypt failures never distinguish wrong password
//! from tampering, and no message ever contains cookie values, origins, or
//! password material.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// Wrong password OR modified vault (indistinguishable by design).
    pub fn session_vault_decrypt_failed() -> Self {
        Self::new(
            "SESSION_VAULT_DECRYPT_FAILED",
            ErrorCategory::Session,
            "the vault password is incorrect or the vault was modified",
        )
    }

    pub fn session_vault_corrupt(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_VAULT_CORRUPT",
            ErrorCategory::Session,
            format!("the session vault is corrupt: {reason}"),
        )
    }

    pub fn session_vault_incompatible(version: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_VAULT_INCOMPATIBLE",
            ErrorCategory::Session,
            format!("session vault version {version} is not supported by this Keres version"),
        )
    }

    pub fn session_vault_too_large() -> Self {
        Self::new(
            "SESSION_VAULT_TOO_LARGE",
            ErrorCategory::Session,
            "the session state exceeds the vault size limits",
        )
    }

    /// No live session exists for the profile (capture/inject need a running
    /// browser: launch the profile and log in first).
    pub fn session_vault_no_session(profile: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_VAULT_NO_SESSION",
            ErrorCategory::Session,
            format!("profile {profile} has no running session; launch it first"),
        )
    }

    /// A vault password could not be obtained (empty stdin / no TTY).
    pub fn session_vault_password_unavailable() -> Self {
        Self::new(
            "SESSION_VAULT_PASSWORD_UNAVAILABLE",
            ErrorCategory::Session,
            "a vault password is required (type it at the prompt or set KERES_VAULT_PASSWORD)",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_errors_use_session_category() {
        for error in [
            KeresError::session_vault_decrypt_failed(),
            KeresError::session_vault_corrupt("x"),
            KeresError::session_vault_incompatible(99),
            KeresError::session_vault_too_large(),
            KeresError::session_vault_no_session("p"),
            KeresError::session_vault_password_unavailable(),
        ] {
            assert_eq!(error.category, ErrorCategory::Session);
            assert!(error.to_dto().recoverable);
            // No secret-adjacent words leak into messages.
            for needle in ["cookie", "password=", "token"] {
                assert!(
                    !error.message.to_lowercase().contains(needle),
                    "message leaks: {}",
                    error.message
                );
            }
        }
    }
}
