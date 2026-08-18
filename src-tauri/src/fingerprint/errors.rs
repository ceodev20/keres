//! Structured errors for the fingerprint/environment layer (Stage 7).
//!
//! Environment failures are recoverable: a missing, invalid, or locked
//! environment must never crash Keres. Each error carries a stable code and
//! the `Fingerprint` category so the frontend can map it to a clear message.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// The requested profile has no stored browser environment. Callers should
    /// create one (or offer to regenerate it) rather than fall back to a
    /// default silently, so identity never drifts without the user knowing.
    pub fn environment_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_NOT_FOUND",
            ErrorCategory::Fingerprint,
            format!("profile {id} has no browser environment"),
        )
    }

    /// A coherent environment could not be produced from the profile seed.
    pub fn environment_generation_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_GENERATION_FAILED",
            ErrorCategory::Fingerprint,
            format!("unable to generate a browser environment: {reason}"),
        )
    }

    /// An environment model failed validation (malformed or internally
    /// inconsistent identity data).
    pub fn environment_invalid(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_INVALID",
            ErrorCategory::Fingerprint,
            format!("browser environment is invalid: {reason}"),
        )
    }

    /// The stored environment file exists but cannot be read or parsed.
    pub fn environment_data_corrupted(id: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_DATA_CORRUPTED",
            ErrorCategory::Fingerprint,
            format!("profile {id} environment data could not be read"),
        )
    }

    /// The requested environment value is not supported by the current engine
    /// adapter and cannot be honestly represented. Constructor for the
    /// documented `ENVIRONMENT_UNSUPPORTED_VALUE` code; the update surface that
    /// produces it arrives with engine-aware value checks.
    #[allow(dead_code)]
    pub fn environment_unsupported_value(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_UNSUPPORTED_VALUE",
            ErrorCategory::Fingerprint,
            format!("browser environment value is not supported: {reason}"),
        )
    }

    /// The profile has an active runtime, so its environment cannot change.
    /// Identity must never mutate underneath a running browser.
    pub fn environment_locked(id: impl std::fmt::Display) -> Self {
        Self::new(
            "ENVIRONMENT_LOCKED",
            ErrorCategory::Fingerprint,
            format!("profile {id} is running; stop it before changing its environment"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_errors_use_fingerprint_category() {
        let error = KeresError::environment_not_found("profile_1");
        assert_eq!(error.category, ErrorCategory::Fingerprint);
        assert_eq!(error.code, "ENVIRONMENT_NOT_FOUND");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn environment_error_codes_are_stable() {
        assert_eq!(
            KeresError::environment_generation_failed("no seed").code,
            "ENVIRONMENT_GENERATION_FAILED"
        );
        assert_eq!(
            KeresError::environment_invalid("bad locale").code,
            "ENVIRONMENT_INVALID"
        );
        assert_eq!(
            KeresError::environment_data_corrupted("profile_1").code,
            "ENVIRONMENT_DATA_CORRUPTED"
        );
        assert_eq!(
            KeresError::environment_unsupported_value("canvas noise").code,
            "ENVIRONMENT_UNSUPPORTED_VALUE"
        );
        assert_eq!(
            KeresError::environment_locked("profile_1").code,
            "ENVIRONMENT_LOCKED"
        );
    }

    #[test]
    fn environment_locked_is_recoverable() {
        let error = KeresError::environment_locked("profile_1");
        assert!(error.to_dto().recoverable);
    }
}
