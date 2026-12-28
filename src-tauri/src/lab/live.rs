//! Live lab gates (test-only).
//!
//! `KERES_TEST_LAB=1` runs the full matrix against every resolvable engine
//! (Chromium CDP, Gecko BiDi, Camoufox BiDi). Without the flag the tests skip
//! loudly and never fake success. Findings at FAIL status fail the gate;
//! Unsupported/ExpectedDifference results do not.

#![cfg(test)]

use crate::lab::model::{LabStatus, Severity};
use crate::lab::report;
use crate::lab::{fixtures, runner};

/// Full matrix: API + identity + network + automation contract + isolation,
/// per engine. This is also where Camoufox conformance evidence is produced
/// (`engines/gecko/camoufox/README.md` §6).
#[test]
fn lab_matrix_runs_against_real_engines_when_enabled() {
    if !crate::lab::lab_enabled() {
        eprintln!(
            "skipping: set {}=1 to run the compatibility lab (engines: chromium, gecko, camoufox)",
            crate::lab::ENV_LAB
        );
        return;
    }

    let server = fixtures::FixtureServer::start().expect("fixture server must start");
    let outcome = runner::run_matrix(&server);
    server.stop();

    let (report, skipped) = match outcome {
        Ok(outcome) => outcome,
        Err(error) => panic!("the lab run itself failed: {error}"),
    };

    // Persist artifacts for humans/CI next to other temp outputs.
    let json_path = std::env::temp_dir().join("keres-lab-report.json");
    let markdown_path = std::env::temp_dir().join("keres-lab-report.md");
    if let Ok(json) = report::render_json(&report) {
        let _ = std::fs::write(&json_path, json);
    }
    let markdown = report::render_markdown(&report);
    let _ = std::fs::write(&markdown_path, &markdown);
    eprintln!("\n{markdown}");
    eprintln!(
        "reports written:\n  {}\n  {}",
        json_path.display(),
        markdown_path.display()
    );
    assert_eq!(
        skipped, 0,
        "lab skipped {skipped} requested engine cell(s); every requested engine must run (set KERES_TEST_LAB_ENGINES explicitly for a single-engine job)"
    );

    // The gate must exist and must not be blocked.
    assert_ne!(
        report.gate,
        Some(crate::lab::model::GateDecision::Blocked),
        "release gate BLOCKED — see the FAIL findings below"
    );

    // Any FAIL-status check is a real regression for this stage's contract.
    let failures: Vec<String> = report
        .suites
        .iter()
        .flat_map(|suite| suite.checks.iter())
        .filter(|check| check.status == LabStatus::Fail)
        .map(|check| {
            format!(
                "{} [{}] {:?} — {}",
                check.test_id,
                check.category,
                check.severity,
                check.detail.as_deref().unwrap_or("")
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "live lab found FAIL checks:\n  - {}",
        failures.join("\n  - ")
    );
}

/// Research harness: opt-in observations of external research pages.
#[test]
fn research_harness_records_observations_when_enabled() {
    if !crate::lab::research_enabled() {
        eprintln!(
            "skipping: set {}=1 (+ {}=url[,url...]) to record detection-research observations",
            crate::lab::ENV_RESEARCH,
            crate::lab::ENV_RESEARCH_URLS
        );
        return;
    }
    let targets = crate::lab::research::urls_from_env();
    if targets.is_empty() {
        eprintln!(
            "skipping: {} is empty; nothing to observe",
            crate::lab::ENV_RESEARCH_URLS
        );
        return;
    }

    let mut observations = Vec::new();
    for (label, url) in &targets {
        let observation = crate::lab::research::observe(label, url);
        eprintln!(
            "[research] {label}: status {:?} bytes {} digest {:?}",
            observation.http_status,
            observation.byte_len,
            observation
                .sha256_hex
                .as_deref()
                .map(|d| &d[..12.min(d.len())])
        );
        observations.push(observation);
    }

    let path = std::env::temp_dir().join("keres-research-observations.json");
    if let Ok(text) = serde_json::to_string_pretty(&observations) {
        let _ = std::fs::write(&path, text);
        eprintln!("[research] observations written: {}", path.display());
    }

    // Observations never gate releases; they only need to be well-formed.
    assert_eq!(observations.len(), targets.len());
}

/// The lab flags are opt-in by default so ordinary CI never launches browsers.
#[test]
fn lab_gates_default_to_off_without_explicit_env() {
    let _lab = crate::engines::common::test_support::EnvGuard::remove(crate::lab::ENV_LAB);
    let _research =
        crate::engines::common::test_support::EnvGuard::remove(crate::lab::ENV_RESEARCH);
    assert!(!crate::lab::lab_enabled());
    assert!(!crate::lab::research_enabled());
    // Severity ordering sanity used by the gate rules.
    assert!(Severity::Critical > Severity::Low);
}
