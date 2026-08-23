//! Lab data model: checks, suites, reports, gates, and regressions.
//!
//! Five statuses (not a boolean pass/fail) so legitimate engine differences
//! are never counted as bugs, and honest limitations are first-class results
//! (vision §39). Every check records what was expected and what was observed
//! so baselines can diff values, not just statuses.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runtime::model::Engine;

/// The version of the lab's data contracts, stamped on reports and baselines.
pub const LAB_SCHEMA_VERSION: u32 = 1;

/// Outcome of one lab check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabStatus {
    /// Measured behavior matches the declared/expected behavior.
    Pass,
    /// Measured behavior contradicts the declared contract.
    Fail,
    /// Tolerated deviation worth surfacing (partial capability mismatch).
    Warning,
    /// The engine honestly does not represent this surface; recorded only.
    Unsupported,
    /// A documented, accepted difference between engines or from stock
    /// behavior. Never counts as a bug (e.g. stock Gecko's forced
    /// `navigator.webdriver=true` under BiDi).
    ExpectedDifference,
}

/// How much a failing check matters for the release gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

/// One measurement assertion. `observed` always carries the raw measured value
/// (even for non-Pass outcomes) because that value is the baseline material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabCheck {
    pub test_id: String,
    /// Check family: `api`, `identity`, `isolation`, `network`, `automation`.
    pub category: String,
    pub status: LabStatus,
    pub severity: Severity,
    pub detail: Option<String>,
    pub expected: Option<Value>,
    pub observed: Option<Value>,
}

impl LabCheck {
    pub fn new(
        test_id: impl Into<String>,
        category: impl Into<String>,
        status: LabStatus,
        severity: Severity,
    ) -> Self {
        Self {
            test_id: test_id.into(),
            category: category.into(),
            status,
            severity,
            detail: None,
            expected: None,
            observed: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn with_expected(mut self, expected: Value) -> Self {
        self.expected = normalize_value(expected);
        self
    }

    pub fn with_observed(mut self, observed: Value) -> Self {
        self.observed = normalize_value(observed);
        self
    }

    /// Flips a freshly built check into a Pass while keeping any
    /// expected/observed payload attached (used by builders that decide the
    /// status last).
    pub fn passing(mut self) -> Self {
        self.status = LabStatus::Pass;
        self.severity = Severity::Info;
        self
    }
}

/// Normalizes an attached payload so JSON round-trips are stable:
/// `Some(Value::Null)` serializes to `null` but deserializes back as `None`
/// (the Option<Value> asymmetry), so nulls are folded into None at
/// construction.
fn normalize_value(value: Value) -> Option<Value> {
    match value {
        Value::Null => None,
        other => Some(other),
    }
}

/// Results of one suite against one engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuiteResult {
    pub suite_id: String,
    pub engine: Engine,
    pub engine_version: String,
    pub checks: Vec<LabCheck>,
    pub started_at_ms: u64,
    pub duration_ms: u64,
}

/// Run metadata identifying where a report was produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabRunMetadata {
    pub schema_version: u32,
    pub keres_version: String,
    pub os: String,
    pub arch: String,
    /// Suite id → suite format version, so baseline diffs know when a suite
    /// itself changed shape.
    pub suite_versions: BTreeMap<String, u32>,
}

/// Kinds of baseline regression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RegressionKind {
    /// The current run has no entry the baseline recorded.
    MissingFromBaseline,
    /// A previously passing check now fails.
    StatusDowngrade,
    /// A recorded observed value changed without a status change.
    ValueChanged,
}

/// One detected difference between a run and its accepted baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Regression {
    pub kind: RegressionKind,
    pub suite_id: String,
    pub engine: Engine,
    pub test_id: String,
    pub severity: Severity,
    pub detail: Option<String>,
    pub expected: Option<Value>,
    pub observed: Option<Value>,
}

/// Release-gate decision derived from a finished report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GateDecision {
    Passed,
    ReviewRequired,
    Blocked,
}

/// The complete artifact of one lab run: machine-consumable and human-readable
/// through [`crate::lab::report`]. There is deliberately no composite score —
/// only concrete per-test measurements.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabReport {
    pub metadata: LabRunMetadata,
    pub suites: Vec<SuiteResult>,
    pub regressions: Vec<Regression>,
    pub gate: Option<GateDecision>,
}

impl LabReport {
    pub fn new(metadata: LabRunMetadata) -> Self {
        Self {
            metadata,
            suites: Vec::new(),
            regressions: Vec::new(),
            gate: None,
        }
    }

    /// Adds one suite result to the report.
    pub fn ingest(&mut self, suite: SuiteResult) {
        self.suites.push(suite);
    }

    /// Attaches regression-analysis output (baseline diffing).
    pub fn set_regressions(&mut self, regressions: Vec<Regression>) {
        self.regressions = regressions;
    }

    /// Counts of checks by status across all suites.
    pub fn count_by_status(&self, status: LabStatus) -> usize {
        self.suites
            .iter()
            .flat_map(|suite| suite.checks.iter())
            .filter(|check| check.status == status)
            .count()
    }

    /// Derives the release-gate decision:
    ///
    /// - any FAIL at CRITICAL severity ⇒ BLOCKED (profile isolation, security)
    /// - any other FAIL, or a WARNING at MEDIUM+ ⇒ REVIEW_REQUIRED
    /// - otherwise ⇒ PASSED
    pub fn compute_gate(&self) -> GateDecision {
        let mut blocked = false;
        let mut review = false;
        for check in self.suites.iter().flat_map(|suite| suite.checks.iter()) {
            match (check.status, check.severity) {
                (LabStatus::Fail, Severity::Critical) => blocked = true,
                (LabStatus::Fail, _) => review = true,
                (LabStatus::Warning, severity) if severity >= Severity::Medium => review = true,
                _ => {}
            }
        }
        if blocked {
            GateDecision::Blocked
        } else if review {
            GateDecision::ReviewRequired
        } else {
            GateDecision::Passed
        }
    }

    /// Freezes the gate decision onto the report.
    pub fn finalize(&mut self) -> GateDecision {
        let gate = self.compute_gate();
        self.gate = Some(gate);
        gate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> LabRunMetadata {
        LabRunMetadata {
            schema_version: LAB_SCHEMA_VERSION,
            keres_version: "0.1.0".into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            suite_versions: BTreeMap::new(),
        }
    }

    fn check(status: LabStatus, severity: Severity) -> LabCheck {
        LabCheck::new("t", "identity", status, severity)
    }

    fn suite(checks: Vec<LabCheck>) -> SuiteResult {
        SuiteResult {
            suite_id: "identity.core".into(),
            engine: Engine::Chromium,
            engine_version: "141".into(),
            checks,
            started_at_ms: 1,
            duration_ms: 2,
        }
    }

    #[test]
    fn statuses_and_severities_serialize_lowercase() {
        assert_eq!(
            serde_json::to_value(LabStatus::ExpectedDifference).unwrap(),
            "expecteddifference"
        );
        assert_eq!(
            serde_json::to_value(Severity::Critical).unwrap(),
            "critical"
        );
    }

    #[test]
    fn check_records_expected_and_observed() {
        let check = check(LabStatus::Fail, Severity::High)
            .with_expected(serde_json::json!("America/New_York"))
            .with_observed(serde_json::json!("Europe/Berlin"))
            .with_detail("timezone mismatch");
        assert_eq!(check.expected.as_ref().unwrap(), "America/New_York");
        assert_eq!(check.observed.as_ref().unwrap(), "Europe/Berlin");
    }

    #[test]
    fn null_payloads_fold_to_none_and_round_trip() {
        // Option<Value> asymmetry guard: Some(Value::Null) serializes to
        // `null`, which would deserialize back as None. Normalization at
        // construction keeps checks stable across a JSON round-trip.
        let original = check(LabStatus::Unsupported, Severity::Info)
            .with_expected(serde_json::Value::Null)
            .with_observed(serde_json::json!({"nested": null}));
        assert_eq!(original.expected, None);
        let json = serde_json::to_string(&original).unwrap();
        let decoded: LabCheck = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn gate_blocks_only_on_critical_failures() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![check(LabStatus::Fail, Severity::Critical)]));
        assert_eq!(report.compute_gate(), GateDecision::Blocked);
    }

    #[test]
    fn gate_requires_review_for_non_critical_failures() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![check(LabStatus::Fail, Severity::Medium)]));
        assert_eq!(report.compute_gate(), GateDecision::ReviewRequired);
    }

    #[test]
    fn gate_requires_review_for_medium_warnings() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![check(LabStatus::Warning, Severity::Medium)]));
        assert_eq!(report.compute_gate(), GateDecision::ReviewRequired);

        let mut tolerant = LabReport::new(metadata());
        tolerant.ingest(suite(vec![check(LabStatus::Warning, Severity::Low)]));
        assert_eq!(tolerant.compute_gate(), GateDecision::Passed);
    }

    #[test]
    fn gate_passes_when_nothing_fails() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![
            check(LabStatus::Pass, Severity::Info),
            check(LabStatus::Unsupported, Severity::Info),
            check(LabStatus::ExpectedDifference, Severity::Low),
        ]));
        assert_eq!(report.finalize(), GateDecision::Passed);
        assert_eq!(report.gate, Some(GateDecision::Passed));
    }

    #[test]
    fn counts_aggregate_across_suites() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![check(LabStatus::Pass, Severity::Info)]));
        report.ingest(suite(vec![
            check(LabStatus::Pass, Severity::Info),
            check(LabStatus::Unsupported, Severity::Info),
        ]));
        assert_eq!(report.count_by_status(LabStatus::Pass), 2);
        assert_eq!(report.count_by_status(LabStatus::Unsupported), 1);
    }

    #[test]
    fn report_round_trips_through_json() {
        let mut report = LabReport::new(metadata());
        report.ingest(suite(vec![check(LabStatus::Pass, Severity::Info)]));
        report.set_regressions(vec![Regression {
            kind: RegressionKind::ValueChanged,
            suite_id: "identity.core".into(),
            engine: Engine::Chromium,
            test_id: "identity.webgl.renderer".into(),
            severity: Severity::Medium,
            detail: Some("renderer changed".into()),
            expected: Some(serde_json::json!("A")),
            observed: Some(serde_json::json!("B")),
        }]);
        report.finalize();
        let json = serde_json::to_string(&report).unwrap();
        let decoded: LabReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, report);
    }
}
