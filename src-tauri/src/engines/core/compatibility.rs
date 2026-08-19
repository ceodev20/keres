//! Engine compatibility evaluation (Stage 6).
//!
//! Compatibility is evaluated before runtime startup so an incompatible runtime
//! is never launched. The report is exposed in engine descriptors and is used
//! by engine selection, which must not silently pick an incompatible engine.

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// Minimum supported major versions. These are deliberately conservative and
/// are tracked in `engines/ENGINE_COMPATIBILITY.md`.
pub const MINIMUM_CHROMIUM_MAJOR: u32 = 120;
pub const MINIMUM_GECKO_MAJOR: u32 = 128;
/// Camoufox is a patched Gecko (ESR-based); the same floor applies.
pub const MINIMUM_CAMOUFOX_MAJOR: u32 = 128;

/// A single compatibility problem. `kind` is a stable machine-readable id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityIssue {
    pub kind: String,
    pub message: String,
}

/// Whether a resolved engine runtime is compatible with Keres. Never includes
/// secrets or profile data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityReport {
    pub compatible: bool,
    pub engine: Engine,
    pub required_version: Option<String>,
    pub actual_version: Option<String>,
    pub issues: Vec<CompatibilityIssue>,
}

/// Evaluates engine compatibility from the version reported by a resolved
/// runtime. Pure and testable; does not touch the filesystem or network.
pub struct CompatibilityManager;

impl CompatibilityManager {
    /// Builds a report for an engine whose runtime resolved to `version`
    /// (`None` when no runtime was resolved at all).
    pub fn evaluate(engine: Engine, version: Option<&str>) -> CompatibilityReport {
        let (required, minimum) = match engine {
            Engine::Chromium => ("120", MINIMUM_CHROMIUM_MAJOR),
            Engine::Gecko => ("128", MINIMUM_GECKO_MAJOR),
            Engine::Camoufox => ("128", MINIMUM_CAMOUFOX_MAJOR),
        };
        let mut issues = Vec::new();
        let Some(version) = version else {
            issues.push(CompatibilityIssue {
                kind: "VERSION_UNKNOWN".to_string(),
                message: "no runtime version could be determined".to_string(),
            });
            return CompatibilityReport {
                compatible: false,
                engine,
                required_version: Some(required.to_string()),
                actual_version: None,
                issues,
            };
        };

        match major_of(version) {
            Some(major) if major >= minimum => CompatibilityReport {
                compatible: true,
                engine,
                required_version: Some(required.to_string()),
                actual_version: Some(version.to_string()),
                issues,
            },
            Some(major) => {
                let _ = major;
                issues.push(CompatibilityIssue {
                    kind: "VERSION_TOO_OLD".to_string(),
                    message: format!(
                        "version {version} is older than the supported minimum ({minimum})"
                    ),
                });
                CompatibilityReport {
                    compatible: false,
                    engine,
                    required_version: Some(required.to_string()),
                    actual_version: Some(version.to_string()),
                    issues,
                }
            }
            None => {
                issues.push(CompatibilityIssue {
                    kind: "VERSION_MISMATCH".to_string(),
                    message: format!("version string \"{version}\" could not be parsed"),
                });
                CompatibilityReport {
                    compatible: false,
                    engine,
                    required_version: Some(required.to_string()),
                    actual_version: Some(version.to_string()),
                    issues,
                }
            }
        }
    }

    /// Converts an incompatible report into a structured error. Compatible
    /// reports pass through.
    pub fn ensure_compatible(report: &CompatibilityReport) -> Result<(), KeresError> {
        if report.compatible {
            return Ok(());
        }
        let detail = report
            .issues
            .first()
            .map(|issue| issue.message.as_str())
            .unwrap_or("the runtime is not compatible with Keres");
        Err(KeresError::engine_incompatible(report.engine, detail))
    }
}

/// Extracts the major version from engine version strings, which vary:
///
/// ```text
/// 151.0.7922.138                 -> 151
/// Mozilla Firefox 153.0.4        -> 153
/// 153.0.4                        -> 153
/// Chrome/151.0.7922.138          -> 151
/// ```
fn major_of(version: &str) -> Option<u32> {
    let digits: String = version
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(|character| character.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_major_from_plain_semver() {
        assert_eq!(major_of("151.0.7922.138"), Some(151));
        assert_eq!(major_of("153.0.4"), Some(153));
    }

    #[test]
    fn parses_major_from_prefixed_versions() {
        assert_eq!(major_of("Mozilla Firefox 153.0.4"), Some(153));
        assert_eq!(major_of("Chrome/151.0.7922.138"), Some(151));
    }

    #[test]
    fn unknown_versions_are_incompatible() {
        let report = CompatibilityManager::evaluate(Engine::Chromium, None);
        assert!(!report.compatible);
        assert_eq!(report.issues[0].kind, "VERSION_UNKNOWN");
    }

    #[test]
    fn garbage_versions_are_incompatible() {
        let report = CompatibilityManager::evaluate(Engine::Gecko, Some("not-a-version"));
        assert!(!report.compatible);
        assert_eq!(report.issues[0].kind, "VERSION_MISMATCH");
    }

    #[test]
    fn too_old_versions_are_incompatible() {
        let report = CompatibilityManager::evaluate(Engine::Chromium, Some("110.0.5481.0"));
        assert!(!report.compatible);
        assert_eq!(report.issues[0].kind, "VERSION_TOO_OLD");
    }

    #[test]
    fn supported_versions_are_compatible() {
        let report = CompatibilityManager::evaluate(Engine::Chromium, Some("151.0.7922.138"));
        assert!(report.compatible);
        assert!(report.issues.is_empty());

        let report = CompatibilityManager::evaluate(Engine::Gecko, Some("Mozilla Firefox 153.0.4"));
        assert!(report.compatible);
    }

    #[test]
    fn ensure_compatible_rejects_incompatible_reports() {
        let report = CompatibilityManager::evaluate(Engine::Gecko, Some("100.0"));
        let error = CompatibilityManager::ensure_compatible(&report).unwrap_err();
        assert_eq!(error.code, "ENGINE_INCOMPATIBLE");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn ensure_compatible_accepts_compatible_reports() {
        let report = CompatibilityManager::evaluate(Engine::Gecko, Some("153.0.4"));
        assert!(CompatibilityManager::ensure_compatible(&report).is_ok());
    }

    #[test]
    fn report_serializes_expected_fields() {
        let report = CompatibilityManager::evaluate(Engine::Chromium, Some("120.0.1.0"));
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["compatible"], true);
        assert_eq!(json["engine"], "chromium");
        assert_eq!(json["requiredVersion"], "120");
        assert_eq!(json["actualVersion"], "120.0.1.0");
    }
}
