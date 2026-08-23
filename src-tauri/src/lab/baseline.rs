//! Baseline storage and regression analysis (vision §13–14, §40–42).
//!
//! A baseline is one suite's checks recorded against a known-accepted run.
//! Baselines diff *values*, not just statuses, so "the same PASS with a
//! different WebGL renderer" is still visible. Files are named
//! `<suite_id>.<engine>.json` inside a directory the caller owns.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::lab::errors;
use crate::lab::model::{LabCheck, LabStatus, Regression, RegressionKind, Severity, SuiteResult};
use crate::runtime::model::Engine;

/// The baseline file contract version.
pub const BASELINE_SCHEMA_VERSION: u32 = 1;

/// One stored suite result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaselineRecord {
    pub schema_version: u32,
    /// The Keres version that produced the baseline.
    pub keres_version: String,
    pub engine_version: String,
    pub checks: Vec<LabCheck>,
}

/// Directory-backed baseline store.
pub struct BaselineStore {
    dir: PathBuf,
}

impl BaselineStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, suite_id: &str, engine: Engine) -> PathBuf {
        self.dir.join(format!("{suite_id}.{}.json", engine))
    }

    /// Persists a suite result as the new accepted baseline (atomic write).
    pub fn save(&self, result: &SuiteResult) -> Result<PathBuf, KeresError> {
        std::fs::create_dir_all(&self.dir).map_err(|error| {
            KeresError::storage(format!(
                "unable to create baseline directory {}: {error}",
                self.dir.display()
            ))
        })?;
        let record = BaselineRecord {
            schema_version: BASELINE_SCHEMA_VERSION,
            keres_version: env!("CARGO_PKG_VERSION").to_string(),
            engine_version: result.engine_version.clone(),
            checks: result.checks.clone(),
        };
        let contents = serde_json::to_vec_pretty(&record).map_err(|error| {
            KeresError::internal(format!("baseline serialization failed: {error}"))
        })?;
        let path = self.path(&result.suite_id, result.engine);
        crate::storage::atomic_write(&path, &contents)?;
        Ok(path)
    }

    /// Loads the stored baseline for a suite+engine. Missing files surface
    /// `LAB_BASELINE_NOT_FOUND`; unreadable ones `LAB_BASELINE_CORRUPTED`.
    pub fn load(&self, suite_id: &str, engine: Engine) -> Result<BaselineRecord, KeresError> {
        let path = self.path(suite_id, engine);
        if !path.exists() {
            return Err(errors::baseline_not_found(path.display()));
        }
        let raw = std::fs::read(&path)
            .map_err(|error| errors::baseline_corrupted(path.display(), error))?;
        serde_json::from_slice::<BaselineRecord>(&raw)
            .map_err(|error| errors::baseline_corrupted(path.display(), error))
    }

    /// Loads-or-saves: first runs record their baseline; later runs diff
    /// against it. Returns the regressions found (empty on first save).
    pub fn load_or_save(&self, current: &SuiteResult) -> Result<Vec<Regression>, KeresError> {
        match self.load(&current.suite_id, current.engine) {
            Ok(baseline) => {
                if baseline.schema_version != BASELINE_SCHEMA_VERSION {
                    return Err(errors::baseline_corrupted(
                        self.dir
                            .join(format!("{}.{}.json", current.suite_id, current.engine))
                            .display(),
                        format!("unsupported baseline schema {}", baseline.schema_version),
                    ));
                }
                let baseline_suite = SuiteResult {
                    suite_id: current.suite_id.clone(),
                    engine: current.engine,
                    engine_version: baseline.engine_version.clone(),
                    checks: baseline.checks.clone(),
                    started_at_ms: 0,
                    duration_ms: 0,
                };
                Ok(diff(current, &baseline_suite))
            }
            Err(error) if error.code == "LAB_BASELINE_NOT_FOUND" => {
                self.save(current)?;
                Ok(Vec::new())
            }
            Err(error) => Err(error),
        }
    }
}

fn severity_for_downgrade(check: &LabCheck) -> Severity {
    match check.category.as_str() {
        // Profile isolation and security regressions always block releases
        // (vision §56).
        "isolation" | "security" => Severity::Critical,
        _ => Severity::High,
    }
}

fn value_changed_severity(category: &str) -> Severity {
    match category {
        // Config-derived identity values must be stable across runs of the
        // same seed; changes there mean behavior changed.
        "identity" => Severity::Medium,
        _ => Severity::Low,
    }
}

fn observed_changed(a: &LabCheck, b: &LabCheck) -> bool {
    match (&a.observed, &b.observed) {
        (Some(current), Some(baseline)) => current != baseline,
        _ => false,
    }
}

/// Diffs the current suite against its accepted baseline.
///
/// Rules:
/// - Pass → Fail: regression; Critical for isolation/security categories,
///   High otherwise.
/// - Pass → Warning: Low-severity drift worth surfacing.
/// - Same status but changed `observed` value: ValueChanged (Medium for
///   identity surfaces — config-derived values must be stable).
/// - Checks present in the baseline but missing now: coverage loss (Low).
pub fn diff(current: &SuiteResult, baseline: &SuiteResult) -> Vec<Regression> {
    let mut regressions = Vec::new();

    for check in &current.checks {
        let Some(previous) = baseline
            .checks
            .iter()
            .find(|candidate| candidate.test_id == check.test_id)
        else {
            regressions.push(Regression {
                kind: RegressionKind::MissingFromBaseline,
                suite_id: current.suite_id.clone(),
                engine: current.engine,
                test_id: check.test_id.clone(),
                severity: Severity::Low,
                detail: Some("check has no baseline entry".to_string()),
                expected: None,
                observed: None,
            });
            continue;
        };

        match (previous.status, check.status) {
            (LabStatus::Pass | LabStatus::ExpectedDifference, LabStatus::Fail) => {
                regressions.push(Regression {
                    kind: RegressionKind::StatusDowngrade,
                    suite_id: current.suite_id.clone(),
                    engine: current.engine,
                    test_id: check.test_id.clone(),
                    severity: severity_for_downgrade(check),
                    detail: check
                        .detail
                        .clone()
                        .or_else(|| Some("status downgraded to FAIL".to_string())),
                    expected: previous.expected.clone(),
                    observed: check.observed.clone(),
                });
            }
            (
                LabStatus::Pass | LabStatus::Unsupported | LabStatus::ExpectedDifference,
                LabStatus::Warning,
            ) => {
                regressions.push(Regression {
                    kind: RegressionKind::StatusDowngrade,
                    suite_id: current.suite_id.clone(),
                    engine: current.engine,
                    test_id: check.test_id.clone(),
                    severity: Severity::Low,
                    detail: check
                        .detail
                        .clone()
                        .or_else(|| Some("status downgraded to WARNING".to_string())),
                    expected: previous.expected.clone(),
                    observed: check.observed.clone(),
                });
            }
            _ => {}
        }

        if previous.status == check.status && observed_changed(check, previous) {
            regressions.push(Regression {
                kind: RegressionKind::ValueChanged,
                suite_id: current.suite_id.clone(),
                engine: current.engine,
                test_id: check.test_id.clone(),
                severity: value_changed_severity(&check.category),
                detail: Some("observed value drifted without a status change".to_string()),
                expected: previous.observed.clone(),
                observed: check.observed.clone(),
            });
        }
    }

    for previous in &baseline.checks {
        if !current
            .checks
            .iter()
            .any(|check| check.test_id == previous.test_id)
        {
            regressions.push(Regression {
                kind: RegressionKind::MissingFromBaseline,
                suite_id: current.suite_id.clone(),
                engine: current.engine,
                test_id: previous.test_id.clone(),
                severity: Severity::Low,
                detail: Some("baselined check no longer produced by this suite".to_string()),
                expected: None,
                observed: None,
            });
        }
    }

    regressions
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn suite(engine: Engine, checks: Vec<LabCheck>) -> SuiteResult {
        SuiteResult {
            suite_id: "matrix".into(),
            engine,
            engine_version: "1".into(),
            checks,
            started_at_ms: 0,
            duration_ms: 0,
        }
    }

    fn pass(id: &str, category: &str, observed: Value) -> LabCheck {
        LabCheck::new(id, category, LabStatus::Pass, Severity::Info).with_observed(observed)
    }

    #[test]
    fn pass_to_fail_is_high_and_critical_for_isolation() {
        let baseline = suite(
            Engine::Chromium,
            vec![
                pass("a", "identity", json!(1)),
                pass("iso", "isolation", json!(true)),
            ],
        );
        let mut current_checks = vec![
            pass("a", "identity", json!(1)),
            pass("iso", "isolation", json!(true)),
        ];
        current_checks[1].status = LabStatus::Fail;
        let current = suite(Engine::Chromium, current_checks);

        let regressions = diff(&current, &baseline);
        assert_eq!(regressions.len(), 1);
        assert_eq!(regressions[0].kind, RegressionKind::StatusDowngrade);
        assert_eq!(regressions[0].severity, Severity::Critical);

        // The identity-category downgrade is High instead.
        let mut other = baseline.checks.clone();
        other[0].status = LabStatus::Fail;
        let regressions = diff(&suite(Engine::Chromium, other), &baseline);
        assert_eq!(regressions.len(), 1);
        assert_eq!(regressions[0].severity, Severity::High);
    }

    #[test]
    fn value_drift_without_status_change_is_detected() {
        let baseline = suite(
            Engine::Camoufox,
            vec![pass(
                "identity.graphics.renderer",
                "identity",
                json!("GPU-A"),
            )],
        );
        let current = suite(
            Engine::Camoufox,
            vec![pass(
                "identity.graphics.renderer",
                "identity",
                json!("GPU-B"),
            )],
        );
        let regressions = diff(&current, &baseline);
        assert_eq!(regressions.len(), 1);
        assert_eq!(regressions[0].kind, RegressionKind::ValueChanged);
        assert_eq!(regressions[0].severity, Severity::Medium);
        assert_eq!(regressions[0].expected.as_ref().unwrap(), "GPU-A");
        assert_eq!(regressions[0].observed.as_ref().unwrap(), "GPU-B");
    }

    #[test]
    fn host_derived_drift_is_low_severity() {
        let baseline = suite(
            Engine::Gecko,
            vec![pass("api.canvas.hash", "api", json!("x1"))],
        );
        let current = suite(
            Engine::Gecko,
            vec![pass("api.canvas.hash", "api", json!("y2"))],
        );
        let regressions = diff(&current, &baseline);
        assert_eq!(regressions[0].severity, Severity::Low);
    }

    #[test]
    fn missing_and_removed_entries_are_reported_low() {
        let baseline = suite(
            Engine::Chromium,
            vec![
                pass("old", "api", json!(())),
                pass("kept", "api", json!(())),
            ],
        );
        let current = suite(
            Engine::Chromium,
            vec![
                pass("kept", "api", json!(())),
                pass("new", "api", json!(())),
            ],
        );
        let regressions = diff(&current, &baseline);
        let kinds: Vec<(RegressionKind, String)> = regressions
            .iter()
            .map(|r| (r.kind, r.test_id.clone()))
            .collect();
        assert!(kinds.contains(&(RegressionKind::MissingFromBaseline, "new".to_string())));
        assert!(kinds.contains(&(RegressionKind::MissingFromBaseline, "old".to_string())));
        for regression in &regressions {
            assert_eq!(regression.severity, Severity::Low);
        }
    }

    #[test]
    fn identical_suites_produce_no_regressions() {
        let checks = vec![pass("a", "identity", json!({"k": 1}))];
        let baseline = suite(Engine::Camoufox, checks.clone());
        assert!(diff(&suite(Engine::Camoufox, checks), &baseline).is_empty());
    }

    #[test]
    fn store_round_trips_and_flags_missing_files() {
        let temp = tempfile::tempdir().unwrap();
        let store = BaselineStore::new(temp.path());
        let error = store.load("matrix", Engine::Chromium).unwrap_err();
        assert_eq!(error.code, "LAB_BASELINE_NOT_FOUND");

        let original = suite(Engine::Chromium, vec![pass("a", "identity", json!(7))]);
        store.save(&original).unwrap();
        let loaded = store.load("matrix", Engine::Chromium).unwrap();
        assert_eq!(loaded.schema_version, BASELINE_SCHEMA_VERSION);
        assert_eq!(loaded.checks, original.checks);
        assert_eq!(loaded.engine_version, "1");
    }

    #[test]
    fn corrupted_baseline_surfaces_lab_error() {
        let temp = tempfile::tempdir().unwrap();
        let store = BaselineStore::new(temp.path());
        let path = temp.path().join("matrix.camoufox.json");
        std::fs::write(&path, b"{ not json").unwrap();
        let error = store.load("matrix", Engine::Camoufox).unwrap_err();
        assert_eq!(error.code, "LAB_BASELINE_CORRUPTED");
    }

    #[test]
    fn load_or_save_first_records_then_diffs() {
        let temp = tempfile::tempdir().unwrap();
        let store = BaselineStore::new(temp.path());
        let first = suite(Engine::Gecko, vec![pass("a", "api", json!("v1"))]);
        assert!(store.load_or_save(&first).unwrap().is_empty());

        let second = suite(Engine::Gecko, vec![pass("a", "api", json!("v2"))]);
        let regressions = store.load_or_save(&second).unwrap();
        assert_eq!(regressions.len(), 1);
        assert_eq!(regressions[0].kind, RegressionKind::ValueChanged);

        // Saving again resets the accepted baseline.
        store.save(&second).unwrap();
        assert!(store.load_or_save(&second).unwrap().is_empty());
    }

    #[test]
    fn record_serializes_with_camel_case_fields() {
        let record = BaselineRecord {
            schema_version: 1,
            keres_version: "0.1.0".into(),
            engine_version: "141".into(),
            checks: Vec::new(),
        };
        let json = serde_json::to_value(&record).unwrap();
        assert!(json.get("keresVersion").is_some());
        assert!(json.get("engineVersion").is_some());
    }
}
