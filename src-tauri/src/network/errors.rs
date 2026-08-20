//! Structured errors for the network layer (Stage 8).
//!
//! Network failures are recoverable and user-facing: a broken or unsupported
//! proxy must never crash Keres and must never silently degrade to a direct
//! connection. Every error carries a stable code and the `Network` category so
//! the frontend can map it to a clear message. Messages never include secrets
//! or full proxy URLs (which may transiently embed credentials).

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// The proxy configuration is structurally invalid (bad host/port, missing
    /// details, missing credential reference).
    pub fn network_configuration_invalid(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_CONFIGURATION_INVALID",
            ErrorCategory::Network,
            format!("the profile network configuration is invalid: {reason}"),
        )
    }

    /// The configured proxy is unreachable (connection refused, DNS failure,
    /// transport error during a probe or launch resolution).
    pub fn network_proxy_unavailable(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_PROXY_UNAVAILABLE",
            ErrorCategory::Network,
            format!("the configured proxy is not reachable: {reason}"),
        )
    }

    /// The proxy rejected the provided credentials (HTTP 407 or SOCKS auth
    /// error). The message must never contain the credentials.
    pub fn network_proxy_auth_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_PROXY_AUTH_FAILED",
            ErrorCategory::Network,
            format!("the proxy rejected the provided credentials: {reason}"),
        )
    }

    /// The proxy did not respond within the probe timeout.
    pub fn network_proxy_timeout() -> Self {
        Self::new(
            "NETWORK_PROXY_TIMEOUT",
            ErrorCategory::Network,
            "the proxy did not respond in time",
        )
    }

    /// The requested proxy form is not supported by the resolved engine. Used
    /// for Gecko proxy authentication, which has no reliable pref-based path:
    /// the launch is refused instead of silently applying a partial config.
    pub fn network_proxy_unsupported(
        engine: impl std::fmt::Display,
        reason: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "NETWORK_PROXY_UNSUPPORTED",
            ErrorCategory::Network,
            format!("the {engine} runtime does not support this proxy configuration: {reason}"),
        )
    }

    /// A profile references a credential that no longer exists in the store.
    /// Keres never silently falls back to another credential or to direct.
    pub fn network_credential_not_found(credential: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_CREDENTIAL_NOT_FOUND",
            ErrorCategory::Network,
            format!(
                "the proxy configuration references credential {credential}, which no longer exists"
            ),
        )
    }

    /// The OS keyring store could not be accessed. The message never contains
    /// the secret value.
    pub fn network_credential_store_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_CREDENTIAL_STORE_FAILED",
            ErrorCategory::Network,
            format!("unable to access the credential store: {reason}"),
        )
    }

    /// A network test failed with a user-presentable reason.
    pub fn network_test_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "NETWORK_TEST_FAILED",
            ErrorCategory::Network,
            format!("the network test failed: {reason}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_errors_use_network_category() {
        let error = KeresError::network_proxy_unavailable("connection refused");
        assert_eq!(error.category, ErrorCategory::Network);
        assert_eq!(error.code, "NETWORK_PROXY_UNAVAILABLE");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn network_error_codes_are_stable() {
        assert_eq!(
            KeresError::network_configuration_invalid("bad host").code,
            "NETWORK_CONFIGURATION_INVALID"
        );
        assert_eq!(
            KeresError::network_proxy_auth_failed("407").code,
            "NETWORK_PROXY_AUTH_FAILED"
        );
        assert_eq!(
            KeresError::network_proxy_timeout().code,
            "NETWORK_PROXY_TIMEOUT"
        );
        assert_eq!(
            KeresError::network_proxy_unsupported("gecko", "auth").code,
            "NETWORK_PROXY_UNSUPPORTED"
        );
        assert_eq!(
            KeresError::network_credential_not_found("p1").code,
            "NETWORK_CREDENTIAL_NOT_FOUND"
        );
        assert_eq!(
            KeresError::network_credential_store_failed("keyring").code,
            "NETWORK_CREDENTIAL_STORE_FAILED"
        );
        assert_eq!(
            KeresError::network_test_failed("boom").code,
            "NETWORK_TEST_FAILED"
        );
    }

    #[test]
    fn credential_errors_never_mention_the_secret() {
        let error = KeresError::network_credential_store_failed("denied");
        assert!(!error.message.contains("secret"));
        assert!(!error.message.contains("password"));
    }
}
