//! Lab report rendering: machine (JSON) + human (markdown).
//!
//! There is deliberately no composite score anywhere — the report states what
//! was measured, what changed, where, and how badly (vision §43).

use crate::errors::KeresError;
use crate::lab::model::{GateDecision, LabReport, LabStatus, SuiteResult};

/// Machine-readable report: pretty JSON of the whole run.
pub fn render_json(report: &LabReport) -> Result<String, KeresError> {
    serde_json::to_string_pretty(report)
        .map_err(|error| KeresError::internal(format!("report serialization failed: {error}")))
}

fn status_counts(suite: &SuiteResult) -> String {
    let mut pass = 0usize;
    let mut fail = 0usize;
    let mut warning = 0usize;
    let mut unsupported = 0usize;
    let mut expected = 0usize;
    for check in &suite.checks {
        match check.status {
            LabStatus::Pass => pass += 1,
            LabStatus::Fail => fail += 1,
            LabStatus::Warning => warning += 1,
            LabStatus::Unsupported => unsupported += 1,
            LabStatus::ExpectedDifference => expected += 1,
        }
    }
    format!(
        "pass {pass} · fail {fail} · warn {warning} · unsupported {unsupported} · expected-diff {expected}"
    )
}

/// Human-readable markdown report.
pub fn render_markdown(report: &LabReport) -> String {
    let mut out = String::new();
    out.push_str("# Keres Compatibility Lab Report\n\n");
    out.push_str(&format!(
        "Keres {} · {} {} · schema v{}\n\n",
        report.metadata.keres_version,
        report.metadata.os,
        report.metadata.arch,
        report.metadata.schema_version
    ));

    if report.suites.is_empty() {
        out.push_str("_No suites ran._\n");
    }

    for suite in &report.suites {
        out.push_str(&format!(
            "## {} — {} ({})\n\n",
            suite.suite_id, suite.engine, suite.engine_version
        ));
        out.push_str(&format!("{}\n\n", status_counts(suite)));

        let notable: Vec<&crate::lab::model::LabCheck> = suite
            .checks
            .iter()
            .filter(|check| {
                matches!(check.status, LabStatus::Fail | LabStatus::Warning)
                    || check.status == LabStatus::ExpectedDifference
            })
            .collect();

        if notable.is_empty() {
            out.push_str("No findings.\n\n");
        } else {
            out.push_str("| Check | Status | Sev | Detail |\n|---|---|---|---|\n");
            for check in notable {
                out.push_str(&format!(
                    "| `{}` | {:?} | {:?} | {} |\n",
                    check.test_id,
                    check.status,
                    check.severity,
                    check.detail.as_deref().unwrap_or("-").replace('|', "\\|")
                ));
            }
            out.push('\n');
        }
    }

    if !report.regressions.is_empty() {
        out.push_str("## Regressions vs baseline\n\n");
        for regression in &report.regressions {
            out.push_str(&format!(
                "- **{:?}** `{}` on {}: {:?}\n",
                regression.kind, regression.test_id, regression.engine, regression.severity
            ));
            if let Some(detail) = &regression.detail {
                out.push_str(&format!("  - {detail}\n"));
            }
        }
        out.push('\n');
    }

    let gate_line = match report.gate {
        Some(GateDecision::Passed) => "GATE: PASSED".to_string(),
        Some(GateDecision::ReviewRequired) => "GATE: REVIEW REQUIRED".to_string(),
        Some(GateDecision::Blocked) => "GATE: BLOCKED".to_string(),
        None => "GATE: not finalized".to_string(),
    };
    out.push_str(&format!("{gate_line}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::chromium::capabilities::chromium_capability_matrix;
    use crate::lab::collect::Measurements;
    use crate::lab::factory;
    use crate::lab::identity;
    use crate::lab::model::LabRunMetadata;
    use std::collections::BTreeMap;

    fn sample_report() -> LabReport {
        let manifest = factory::test_manifest(crate::runtime::model::Engine::Chromium, "s");
        let m = Measurements {
            navigator: serde_json::json!({"userAgent": "UA Chrome/141", "language": "en-US", "languages": ["en-US","en"], "webdriver": false}),
            screen: serde_json::json!({"width": 1920, "height": 1080, "availWidth": 1920, "availHeight": 1040, "devicePixelRatio": 1.0}),
            intl: serde_json::json!({"timeZone": "America/New_York"}),
            webgl: serde_json::json!({"supported": true}),
            canvas: serde_json::json!({}),
            fonts: serde_json::json!({}),
            media: serde_json::json!({}),
            api: serde_json::json!({}),
            permissions: serde_json::json!({}),
        };
        let checks = identity::analyze(
            crate::runtime::model::Engine::Chromium,
            &chromium_capability_matrix(),
            &manifest,
            &m,
        );
        let mut report = LabReport::new(LabRunMetadata {
            schema_version: crate::lab::LAB_SCHEMA_VERSION,
            keres_version: env!("CARGO_PKG_VERSION").into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            suite_versions: BTreeMap::new(),
        });
        report.ingest(SuiteResult {
            suite_id: "matrix".into(),
            engine: crate::runtime::model::Engine::Chromium,
            engine_version: "141".into(),
            checks,
            started_at_ms: 0,
            duration_ms: 5,
        });
        report.finalize();
        report
    }

    #[test]
    fn json_report_round_trips() {
        let report = sample_report();
        let text = render_json(&report).unwrap();
        let decoded: LabReport = serde_json::from_str(&text).unwrap();
        assert_eq!(decoded, report);
    }

    #[test]
    fn markdown_report_contains_gate_and_counts() {
        let text = render_markdown(&sample_report());
        assert!(text.contains("Keres Compatibility Lab Report"));
        assert!(text.contains("## matrix"));
        assert!(text.contains("unsupported"));
        assert!(text.contains("GATE:"));
    }

    #[test]
    fn blocked_gate_is_explicit_in_markdown() {
        let mut report = sample_report();
        // Force a critical failure into the gate path.
        report.suites[0].checks.insert(
            0,
            crate::lab::model::LabCheck::new(
                "isolation.cookies",
                "isolation",
                LabStatus::Fail,
                crate::lab::model::Severity::Critical,
            ),
        );
        report.finalize();
        let text = render_markdown(&report);
        assert!(text.contains("GATE: BLOCKED"));
        assert!(text.contains("`isolation.cookies`"));
    }
}
