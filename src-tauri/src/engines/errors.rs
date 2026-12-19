//! Structured errors for the engine layer (Stage 4+).
//!
//! Engine failures are recoverable: a missing, invalid, or failed-to-start
//! runtime must never crash Keres. Each error carries a stable code and the
//! `Engine` category so the frontend can map it to a clear message.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// No compatible runtime could be resolved (not installed, download failed,
    /// or none discovered). The message should tell the user how to proceed.
    pub fn engine_runtime_unavailable(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_RUNTIME_UNAVAILABLE",
            ErrorCategory::Engine,
            format!("no compatible browser runtime is available: {reason}"),
        )
    }

    pub fn engine_runtime_invalid(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_RUNTIME_INVALID",
            ErrorCategory::Engine,
            format!("the browser runtime failed validation: {reason}"),
        )
    }

    pub fn engine_runtime_download_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_RUNTIME_DOWNLOAD_FAILED",
            ErrorCategory::Engine,
            format!("unable to download the browser runtime: {reason}"),
        )
    }

    pub fn engine_install_paused() -> Self {
        Self::new(
            "ENGINE_INSTALL_PAUSED",
            ErrorCategory::Engine,
            "the browser download is paused; resume when you are ready".to_string(),
        )
    }

    pub fn engine_runtime_verify_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_RUNTIME_VERIFY_FAILED",
            ErrorCategory::Engine,
            format!("the browser runtime failed integrity verification: {reason}"),
        )
    }

    pub fn engine_startup_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_STARTUP_FAILED",
            ErrorCategory::Engine,
            format!("the browser process failed to start: {reason}"),
        )
    }

    pub fn engine_startup_timeout(id: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_STARTUP_TIMEOUT",
            ErrorCategory::Engine,
            format!("runtime {id} did not become ready within the startup timeout"),
        )
    }

    pub fn engine_cdp_connect_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_CDP_CONNECT_FAILED",
            ErrorCategory::Engine,
            format!("unable to connect to the browser automation endpoint: {reason}"),
        )
    }

    pub fn engine_cdp_response_timeout() -> Self {
        Self::new(
            "ENGINE_CDP_RESPONSE_TIMEOUT",
            ErrorCategory::Engine,
            "the browser automation endpoint did not respond in time",
        )
    }

    pub fn engine_bidi_connect_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_BIDI_CONNECT_FAILED",
            ErrorCategory::Engine,
            format!("unable to connect to the browser automation endpoint: {reason}"),
        )
    }

    pub fn engine_bidi_response_timeout() -> Self {
        Self::new(
            "ENGINE_BIDI_RESPONSE_TIMEOUT",
            ErrorCategory::Engine,
            "the browser automation endpoint did not respond in time",
        )
    }

    /// A BiDi command returned an error response (e.g. `session.new` failed).
    pub fn engine_bidi_session_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_BIDI_SESSION_FAILED",
            ErrorCategory::Engine,
            format!("the browser automation session failed: {reason}"),
        )
    }

    /// The discovered engine runtime exists but is below the minimum supported
    /// version (Stage 6 compatibility checking).
    pub fn engine_incompatible(
        engine: impl std::fmt::Display,
        reason: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "ENGINE_INCOMPATIBLE",
            ErrorCategory::Engine,
            format!("the {engine} runtime is incompatible: {reason}"),
        )
    }

    /// The engine or its adapter does not support the requested capability.
    /// Produced by the protocol adapter's subscription default, which the
    /// session stage (9) invokes.
    #[allow(dead_code)]
    pub fn engine_feature_unsupported(
        engine: impl std::fmt::Display,
        capability: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "ENGINE_FEATURE_UNSUPPORTED",
            ErrorCategory::Engine,
            format!("the {engine} runtime does not support {capability}"),
        )
    }

    /// The engine adapter does not implement the requested automation protocol.
    /// Not yet produced by any flow (adapters are status-level only), so it is
    /// part of the error vocabulary for the session stage.
    #[allow(dead_code)]
    pub fn engine_protocol_unsupported(protocol: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_PROTOCOL_UNSUPPORTED",
            ErrorCategory::Engine,
            format!("the automation protocol {protocol} is not supported"),
        )
    }

    /// An explicitly requested engine variant (Camoufox) cannot be resolved.
    /// Deliberately a hard error: an explicit variant choice is never silently
    /// downgraded to the stock engine (AGENTS.md §11/§15).
    pub fn engine_variant_unavailable(variant: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_VARIANT_UNAVAILABLE",
            ErrorCategory::Engine,
            format!(
                "the {variant} engine variant is not installed; install it or choose another engine"
            ),
        )
    }

    /// An engine update check failed (feed unreachable, unparsable, or the
    /// engine has no update feed). Read-only; never implies an upgrade.
    pub fn engine_update_check_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_UPDATE_CHECK_FAILED",
            ErrorCategory::Engine,
            format!("the engine update check failed: {reason}"),
        )
    }

    /// Rolling an engine runtime back failed (the quarantine move could not be
    /// performed).
    pub fn engine_rollback_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_ROLLBACK_FAILED",
            ErrorCategory::Engine,
            format!("the engine runtime could not be rolled back: {reason}"),
        )
    }

    /// The engine has no previous managed version to roll back to.
    pub fn engine_no_previous_version(engine: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_NO_PREVIOUS_VERSION",
            ErrorCategory::Engine,
            format!("the {engine} runtime has no previous managed version to roll back to"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_errors_use_engine_category() {
        let error = KeresError::engine_runtime_unavailable("not installed");
        assert_eq!(error.category, ErrorCategory::Engine);
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn engine_error_codes_are_stable() {
        assert_eq!(
            KeresError::engine_runtime_invalid("bad binary").code,
            "ENGINE_RUNTIME_INVALID"
        );
        assert_eq!(
            KeresError::engine_runtime_download_failed("timeout").code,
            "ENGINE_RUNTIME_DOWNLOAD_FAILED"
        );
        assert_eq!(
            KeresError::engine_runtime_verify_failed("checksum").code,
            "ENGINE_RUNTIME_VERIFY_FAILED"
        );
        assert_eq!(
            KeresError::engine_startup_failed("spawn").code,
            "ENGINE_STARTUP_FAILED"
        );
        assert_eq!(
            KeresError::engine_startup_timeout("rt_1").code,
            "ENGINE_STARTUP_TIMEOUT"
        );
        assert_eq!(
            KeresError::engine_cdp_connect_failed("refused").code,
            "ENGINE_CDP_CONNECT_FAILED"
        );
        assert_eq!(
            KeresError::engine_cdp_response_timeout().code,
            "ENGINE_CDP_RESPONSE_TIMEOUT"
        );
        assert_eq!(
            KeresError::engine_bidi_connect_failed("refused").code,
            "ENGINE_BIDI_CONNECT_FAILED"
        );
        assert_eq!(
            KeresError::engine_bidi_response_timeout().code,
            "ENGINE_BIDI_RESPONSE_TIMEOUT"
        );
        assert_eq!(
            KeresError::engine_bidi_session_failed("denied").code,
            "ENGINE_BIDI_SESSION_FAILED"
        );
        assert_eq!(
            KeresError::engine_incompatible("chromium", "old version").code,
            "ENGINE_INCOMPATIBLE"
        );
        assert_eq!(
            KeresError::engine_feature_unsupported("gecko", "network_control").code,
            "ENGINE_FEATURE_UNSUPPORTED"
        );
        assert_eq!(
            KeresError::engine_protocol_unsupported("biDi").code,
            "ENGINE_PROTOCOL_UNSUPPORTED"
        );
        assert_eq!(
            KeresError::engine_variant_unavailable("camoufox").code,
            "ENGINE_VARIANT_UNAVAILABLE"
        );
    }

    #[test]
    fn engine_variant_errors_are_recoverable() {
        let error = KeresError::engine_variant_unavailable("camoufox");
        assert_eq!(error.category, ErrorCategory::Engine);
        assert!(error.to_dto().recoverable);
    }
}
