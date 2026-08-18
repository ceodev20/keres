use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    pub fn profile_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_NOT_FOUND",
            ErrorCategory::Profile,
            format!("profile {id} does not exist"),
        )
    }

    pub fn profile_active(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_ACTIVE",
            ErrorCategory::Profile,
            format!("profile {id} must be stopped before this operation"),
        )
    }

    pub fn profile_locked(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_LOCKED",
            ErrorCategory::Profile,
            format!("profile {id} already has an active runtime"),
        )
    }

    pub fn profile_data_missing(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_DATA_MISSING",
            ErrorCategory::Profile,
            format!("profile {id} has metadata but its browser data directory is missing"),
        )
    }

    pub fn profile_data_corrupted(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PROFILE_DATA_CORRUPTED",
            ErrorCategory::Profile,
            format!("profile {id} metadata could not be read"),
        )
    }

    pub fn invalid_profile(message: impl Into<String>) -> Self {
        Self::new("INVALID_PROFILE", ErrorCategory::Profile, message)
    }

    /// Forward contract for free-form engine input (e.g. MCP in later stages);
    /// typed IPC already constrains the engine enum.
    #[allow(dead_code)]
    pub fn invalid_engine(engine: impl std::fmt::Display) -> Self {
        Self::new(
            "INVALID_ENGINE",
            ErrorCategory::Profile,
            format!("invalid profile engine {engine}"),
        )
    }

    /// Forward contract for future network constraints (Stage 8).
    #[allow(dead_code)]
    pub fn invalid_network(message: impl Into<String>) -> Self {
        Self::new("INVALID_NETWORK", ErrorCategory::Profile, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_errors_use_profile_category() {
        let error = KeresError::profile_not_found("profile_1");
        assert_eq!(error.category, ErrorCategory::Profile);
        assert_eq!(error.code, "PROFILE_NOT_FOUND");
    }

    #[test]
    fn profile_active_error_is_recoverable() {
        let error = KeresError::profile_active("profile_1");
        assert_eq!(error.code, "PROFILE_ACTIVE");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn profile_locked_error_is_recoverable() {
        let error = KeresError::profile_locked("profile_1");
        assert_eq!(error.code, "PROFILE_LOCKED");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn data_errors_are_recoverable() {
        assert_eq!(
            KeresError::profile_data_missing("p").code,
            "PROFILE_DATA_MISSING"
        );
        assert_eq!(
            KeresError::profile_data_corrupted("p").code,
            "PROFILE_DATA_CORRUPTED"
        );
    }

    #[test]
    fn validation_errors_are_recoverable() {
        assert_eq!(
            KeresError::invalid_profile("bad name").code,
            "INVALID_PROFILE"
        );
        assert_eq!(KeresError::invalid_engine("x").code, "INVALID_ENGINE");
        assert_eq!(KeresError::invalid_network("bad").code, "INVALID_NETWORK");
    }
}
