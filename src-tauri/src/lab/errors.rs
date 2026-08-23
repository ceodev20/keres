//! Lab-specific structured errors (`ErrorCategory::Lab`).
//!
//! The lab is developer tooling, so its errors are few and precise: a missing
//! or unreadable baseline, and an engine that cannot be resolved for a live
//! run. Everything else in the lab is expressed as check results, not errors.

use crate::errors::{ErrorCategory, KeresError};

/// No baseline file exists for the requested engine/suite.
pub fn baseline_not_found(path: impl std::fmt::Display) -> KeresError {
    KeresError::new(
        "LAB_BASELINE_NOT_FOUND",
        ErrorCategory::Lab,
        format!("no baseline recorded at {path}"),
    )
}

/// A baseline file exists but cannot be parsed (schema drift or corruption).
pub fn baseline_corrupted(
    path: impl std::fmt::Display,
    reason: impl std::fmt::Display,
) -> KeresError {
    KeresError::new(
        "LAB_BASELINE_CORRUPTED",
        ErrorCategory::Lab,
        format!("baseline at {path} could not be read: {reason}"),
    )
}

/// A live measurement was requested but the engine runtime cannot be resolved.
/// Never silently skipped when explicitly required.
pub fn engine_unavailable(
    engine: impl std::fmt::Display,
    reason: impl std::fmt::Display,
) -> KeresError {
    KeresError::new(
        "LAB_ENGINE_UNAVAILABLE",
        ErrorCategory::Lab,
        format!("{engine} runtime unavailable: {reason}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_errors_carry_the_lab_category() {
        let error = baseline_not_found("/tmp/baseline.json");
        assert_eq!(error.code, "LAB_BASELINE_NOT_FOUND");
        assert_eq!(error.category, ErrorCategory::Lab);
        assert_eq!(error.category.to_string(), "LAB");

        let corrupted = baseline_corrupted("b.json", "unexpected token");
        assert_eq!(corrupted.code, "LAB_BASELINE_CORRUPTED");
        assert_eq!(corrupted.category, ErrorCategory::Lab);

        let unavailable = engine_unavailable("camoufox", "not installed");
        assert_eq!(unavailable.code, "LAB_ENGINE_UNAVAILABLE");
        assert_eq!(unavailable.category, ErrorCategory::Lab);
    }
}
