//! Core lab suites beyond identity: browser API compatibility (vision §60),
//! network reachability (§31), and profile isolation (§29–30).
//!
//! Isolation is the release-blocking suite: a cookie that crosses profiles is
//! a CRITICAL failure and blocks the gate.

use serde_json::Value;

use crate::lab::collect::Measurements;
use crate::lab::model::{LabCheck, LabStatus, Severity};

/// Browser web-platform presence. Truly universal APIs failing is a real
/// failure; engine-variable surfaces degrade to Unsupported instead of
/// pretending every engine must match.
pub fn api_checks(m: &Measurements) -> Vec<LabCheck> {
    let mut checks = Vec::new();

    let ua_present = m
        .str(&m.navigator, "userAgent")
        .map(|ua| !ua.is_empty())
        .unwrap_or(false);
    checks.push(
        LabCheck::new(
            "api.navigator.present",
            "api",
            if ua_present {
                LabStatus::Pass
            } else {
                LabStatus::Fail
            },
            Severity::High,
        )
        .with_observed(serde_json::json!(m
            .str(&m.navigator, "userAgent")
            .unwrap_or_default())),
    );

    let scripting_ok = Measurements::boolean(&m.api, "promise").unwrap_or(false)
        && Measurements::boolean(&m.api, "mutationObserver").unwrap_or(false)
        && Measurements::boolean(&m.api, "json").unwrap_or(false);
    checks.push(
        LabCheck::new(
            "api.scripting.basics",
            "api",
            if scripting_ok {
                LabStatus::Pass
            } else {
                LabStatus::Fail
            },
            Severity::Medium,
        )
        .with_observed(serde_json::json!({
            "promise": m.api.get("promise").cloned().unwrap_or(Value::Null),
            "mutationObserver": m.api.get("mutationObserver").cloned().unwrap_or(Value::Null),
            "json": m.api.get("json").cloned().unwrap_or(Value::Null),
        })),
    );

    for (test_id, field) in [
        ("api.storage.local", "storageLocal"),
        ("api.storage.session", "storageSession"),
    ] {
        let ok = Measurements::boolean(&m.api, field).unwrap_or(false);
        checks.push(LabCheck::new(
            test_id,
            "api",
            if ok { LabStatus::Pass } else { LabStatus::Fail },
            Severity::Medium,
        ));
    }

    let timezone_resolves = m
        .str(&m.intl, "timeZone")
        .map(|tz| !tz.is_empty())
        .unwrap_or(false);
    checks.push(
        LabCheck::new(
            "api.intl.timezone_resolves",
            "api",
            if timezone_resolves {
                LabStatus::Pass
            } else {
                LabStatus::Fail
            },
            Severity::Medium,
        )
        .with_observed(serde_json::json!(m
            .str(&m.intl, "timeZone")
            .unwrap_or_default())),
    );

    checks.push(canvas_context_check(m));
    checks.push(webgl_context_check(m));

    let rtc = Measurements::boolean(&m.api, "rtc").unwrap_or(false);
    checks.push(
        LabCheck::new(
            "api.webrtc.present",
            "api",
            if rtc {
                LabStatus::Pass
            } else {
                LabStatus::Unsupported
            },
            Severity::Info,
        )
        .with_detail(
            "RTCPeerConnection presence; behavior measurement arrives with dedicated WebRTC suites",
        ),
    );

    match Measurements::boolean(&m.permissions, "ok") {
        Some(true) => checks.push(LabCheck::new(
            "api.permissions.query",
            "api",
            LabStatus::Pass,
            Severity::Info,
        )),
        Some(false) => checks.push(
            LabCheck::new(
                "api.permissions.query",
                "api",
                LabStatus::Unsupported,
                Severity::Low,
            )
            .with_detail("the engine rejected the query shape or requires a prompt flow"),
        ),
        None => checks.push(
            LabCheck::new(
                "api.permissions.query",
                "api",
                LabStatus::Unsupported,
                Severity::Low,
            )
            .with_detail("permissions API unavailable on this page/engine"),
        ),
    }

    checks
}

fn canvas_context_check(m: &Measurements) -> LabCheck {
    let supported = Measurements::boolean(&m.canvas, "supported").unwrap_or(false);
    if !supported {
        return LabCheck::new(
            "api.canvas.context",
            "api",
            LabStatus::Unsupported,
            Severity::Low,
        )
        .with_detail("canvas 2D context unavailable in this environment")
        .with_observed(m.canvas.clone());
    }
    LabCheck::new(
        "api.canvas.context",
        "api",
        LabStatus::Pass,
        Severity::Medium,
    )
    .with_observed(serde_json::json!({
        "stable": m.canvas.get("stable").cloned().unwrap_or(Value::Null),
        "hash": m.canvas.get("hash").cloned().unwrap_or(Value::Null),
    }))
}

fn webgl_context_check(m: &Measurements) -> LabCheck {
    let supported = Measurements::boolean(&m.webgl, "supported").unwrap_or(false);
    if !supported {
        // Headless/GPU-less environments legitimately lack WebGL; recorded,
        // never failed.
        return LabCheck::new(
            "api.webgl.context",
            "api",
            LabStatus::Unsupported,
            Severity::Low,
        )
        .with_detail("WebGL context unavailable (headless software rendering variance)")
        .with_observed(m.webgl.clone());
    }
    LabCheck::new(
        "api.webgl.context",
        "api",
        LabStatus::Pass,
        Severity::Medium,
    )
    .with_observed(serde_json::json!({
        "vendor": m.webgl.get("vendor").cloned().unwrap_or(Value::Null),
        "unmaskedRenderer": m.webgl.get("unmaskedRenderer").cloned().unwrap_or(Value::Null),
    }))
}

/// In-browser fetch reachability of the fixture origin (vision §31): the page
/// can actually load content through whatever network path the runtime uses.
pub fn network_check(fetch_result: &Value) -> LabCheck {
    let base = LabCheck::new(
        "network.fixture.fetch",
        "network",
        LabStatus::Fail,
        Severity::Medium,
    );
    match (
        fetch_result.get("ok").and_then(Value::as_bool),
        fetch_result.get("error"),
    ) {
        (Some(true), _) => base.passing().with_observed(fetch_result.clone()),
        _ => base.with_detail(format!("fixture fetch failed: {fetch_result}")),
    }
}

/// Cross-profile cookie isolation (vision §30). `cookie_a` proves the fixture
/// set the value in runtime A; runtime B's cookie jar must not contain it.
pub fn isolation_check(
    name: &str,
    value: &str,
    cookie_a: Option<&str>,
    cookie_b: &str,
) -> LabCheck {
    let leaked_marker = format!("{name}={value}");
    let check = |status, detail: String| {
        LabCheck::new("isolation.cookies", "isolation", status, Severity::Critical)
            .with_detail(detail)
            .with_expected(serde_json::json!(format!(
                "runtime B must not contain {leaked_marker}"
            )))
            .with_observed(serde_json::json!(cookie_b))
    };
    match cookie_a {
        Some(a) if a.contains(&leaked_marker) => {
            if cookie_b.contains(&leaked_marker) {
                check(
                    LabStatus::Fail,
                    "COOKIE LEAKED ACROSS PROFILES — release-blocking".to_string(),
                )
            } else {
                check(LabStatus::Pass, "runtime B does not see runtime A's cookie".to_string())
            }
        }
        Some(a) => check(
            LabStatus::Warning,
            format!("runtime A never received the fixture cookie (jar was `{a}`); the isolation result is inconclusive"),
        ),
        None => check(
            LabStatus::Warning,
            "runtime A produced no readable cookie jar; the isolation result is inconclusive"
                .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measurements(api: Value, canvas: Value, webgl: Value) -> Measurements {
        Measurements {
            navigator: serde_json::json!({"userAgent": "UA/1.0"}),
            screen: Value::Null,
            intl: serde_json::json!({"timeZone": "America/New_York"}),
            webgl,
            canvas,
            fonts: Value::Null,
            media: Value::Null,
            api,
            permissions: serde_json::json!({"ok": true}),
        }
    }

    fn healthy() -> Measurements {
        measurements(
            serde_json::json!({
                "promise": true,
                "mutationObserver": true,
                "json": true,
                "storageLocal": true,
                "storageSession": true,
                "rtc": true
            }),
            serde_json::json!({"supported": true, "hash": "ab", "stable": true}),
            serde_json::json!({"supported": true, "vendor": "V", "unmaskedRenderer": "R"}),
        )
    }

    #[test]
    fn healthy_page_passes_every_api_check() {
        let checks = api_checks(&healthy());
        assert!(!checks.is_empty());
        for check in &checks {
            assert_eq!(
                check.status,
                LabStatus::Pass,
                "{} should pass",
                check.test_id
            );
        }
    }

    #[test]
    fn broken_storage_fails_at_medium() {
        let mut broken = healthy();
        broken.api["storageLocal"] = serde_json::json!(false);
        let checks = api_checks(&broken);
        let storage = checks
            .iter()
            .find(|c| c.test_id == "api.storage.local")
            .unwrap();
        assert_eq!(storage.status, LabStatus::Fail);
        assert_eq!(storage.severity, Severity::Medium);
    }

    #[test]
    fn missing_webgl_is_unsupported_not_failed() {
        let mut no_webgl = healthy();
        no_webgl.webgl = serde_json::json!({"supported": false});
        let checks = api_checks(&no_webgl);
        let webgl = checks
            .iter()
            .find(|c| c.test_id == "api.webgl.context")
            .unwrap();
        assert_eq!(webgl.status, LabStatus::Unsupported);
    }

    #[test]
    fn missing_user_agent_is_high_failure() {
        let mut empty = healthy();
        empty.navigator["userAgent"] = serde_json::json!("");
        let checks = api_checks(&empty);
        let navigator = checks
            .iter()
            .find(|c| c.test_id == "api.navigator.present")
            .unwrap();
        assert_eq!(navigator.status, LabStatus::Fail);
        assert_eq!(navigator.severity, Severity::High);
    }

    #[test]
    fn successful_fetch_passes_and_failures_carry_detail() {
        let pass = network_check(&serde_json::json!({"ok": true, "status": 200, "bytes": 42}));
        assert_eq!(pass.status, LabStatus::Pass);

        let fail = network_check(&serde_json::json!({"ok": false, "error": "refused"}));
        assert_eq!(fail.status, LabStatus::Fail);
        assert_eq!(fail.severity, Severity::Medium);
        assert!(fail.detail.unwrap().contains("refused"));
    }

    #[test]
    fn cross_profile_cookie_leak_is_critical_failure() {
        let leak = isolation_check(
            "keres_lab",
            "iso1",
            Some("keres_lab=iso1"),
            "keres_lab=iso1",
        );
        assert_eq!(leak.status, LabStatus::Fail);
        assert_eq!(leak.severity, Severity::Critical);
        assert!(leak.detail.as_deref().unwrap().contains("LEAKED"));

        let clean = isolation_check("keres_lab", "iso1", Some("keres_lab=iso1"), "");
        assert_eq!(clean.status, LabStatus::Pass);
        assert_eq!(clean.severity, Severity::Critical);

        let inconclusive = isolation_check("keres_lab", "iso1", Some(""), "other=1");
        assert_eq!(inconclusive.status, LabStatus::Warning);

        let unreadable = isolation_check("keres_lab", "iso1", None, "");
        assert_eq!(unreadable.status, LabStatus::Warning);
    }

    #[test]
    fn gate_blocks_when_isolation_leaks_into_a_report() {
        use crate::lab::model::{GateDecision, LabReport, LabRunMetadata};
        let mut report = LabReport::new(LabRunMetadata {
            schema_version: 1,
            keres_version: "0".into(),
            os: "t".into(),
            arch: "t".into(),
            suite_versions: Default::default(),
        });
        report.ingest(crate::lab::model::SuiteResult {
            suite_id: "matrix.isolation".into(),
            engine: crate::runtime::model::Engine::Chromium,
            engine_version: "1".into(),
            checks: vec![isolation_check("k", "v", Some("k=v"), "k=v")],
            started_at_ms: 0,
            duration_ms: 0,
        });
        assert_eq!(report.compute_gate(), GateDecision::Blocked);
    }
}
