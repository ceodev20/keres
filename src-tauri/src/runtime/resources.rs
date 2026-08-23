use crate::errors::KeresError;
use crate::runtime::model::ResourceLimits;

/// Validates resource limits before use. Stage 2 establishes the abstraction;
/// quota enforcement beyond concurrency arrives with later stages.
pub fn validate(limits: &ResourceLimits) -> Result<(), KeresError> {
    if limits.max_concurrent_runtimes == 0 {
        return Err(KeresError::configuration(
            "max_concurrent_runtimes must be greater than zero",
        ));
    }
    if limits.startup_timeout_ms == 0 {
        return Err(KeresError::configuration(
            "startup_timeout_ms must be greater than zero",
        ));
    }
    if limits.shutdown_timeout_ms == 0 {
        return Err(KeresError::configuration(
            "shutdown_timeout_ms must be greater than zero",
        ));
    }
    if limits.health_check_interval_ms == 0 {
        return Err(KeresError::configuration(
            "health_check_interval_ms must be greater than zero",
        ));
    }
    if limits.max_concurrent_sessions == 0 {
        return Err(KeresError::configuration(
            "max_concurrent_sessions must be greater than zero",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits_are_valid() {
        assert!(validate(&ResourceLimits::default()).is_ok());
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn zero_concurrency_is_rejected() {
        let mut limits = ResourceLimits::default();
        limits.max_concurrent_runtimes = 0;
        let error = validate(&limits).unwrap_err();
        assert_eq!(error.code, "INVALID_CONFIGURATION");
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn zero_timeouts_are_rejected() {
        let mut limits = ResourceLimits::default();
        limits.shutdown_timeout_ms = 0;
        assert!(validate(&limits).is_err());
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn zero_session_quota_is_rejected() {
        let mut limits = ResourceLimits::default();
        limits.max_concurrent_sessions = 0;
        let error = validate(&limits).unwrap_err();
        assert_eq!(error.code, "INVALID_CONFIGURATION");
    }
}
