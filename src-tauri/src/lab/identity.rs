//! Declared-vs-observed identity analysis (vision §16, §7).
//!
//! The analyzer answers one question per surface: does the browser actually
//! present what the profile declares it should? Assertion strength is driven
//! by the engine's own honest capability matrix:
//!
//! - `Supported` ⇒ a mismatch FAILS (the engine promised this).
//! - `Partial`/`VersionDependent` ⇒ a mismatch WARNs at Low severity.
//! - `Unsupported` ⇒ recorded as Unsupported; the values still feed baselines.
//!
//! Documented engine realities are expressed as ExpectedDifference results,
//! never hidden and never counted as bugs.

use serde_json::{json, Value};

use crate::engines::core::capabilities::{
    CapabilitySupport, EngineCapabilities, CAP_FINGERPRINT_BEHAVIOR,
    CAP_FINGERPRINT_BROWSER_IDENTITY, CAP_FINGERPRINT_DISPLAY, CAP_FINGERPRINT_GRAPHICS,
    CAP_FINGERPRINT_LOCALE, CAP_FINGERPRINT_MEDIA, CAP_FINGERPRINT_TIMEZONE,
};
use crate::fingerprint::manifest::EnvironmentManifest;
use crate::lab::collect::Measurements;
use crate::lab::model::{LabCheck, LabStatus, Severity};
use crate::runtime::model::Engine;

/// The suite id produced by [`analyze`].
pub const SUITE_CATEGORY: &str = "identity";

/// Builds one check from a capability level and an equality comparison.
///
/// `expected`/`observed` are always attached so baselines can diff values even
/// when the status is informational.
fn conformance(
    test_id: &str,
    level: CapabilitySupport,
    matches: bool,
    expected: Value,
    observed: Value,
    note: Option<&str>,
) -> LabCheck {
    let (status, severity) = match level {
        CapabilitySupport::Supported => {
            if matches {
                (LabStatus::Pass, Severity::Medium)
            } else {
                (LabStatus::Fail, Severity::Medium)
            }
        }
        CapabilitySupport::Partial | CapabilitySupport::VersionDependent => {
            if matches {
                (LabStatus::Pass, Severity::Info)
            } else {
                (LabStatus::Warning, Severity::Low)
            }
        }
        CapabilitySupport::Unsupported => (LabStatus::Unsupported, Severity::Info),
    };
    let mut check = LabCheck::new(test_id, SUITE_CATEGORY, status, severity)
        .with_expected(expected)
        .with_observed(observed);
    if let Some(note) = note {
        check = check.with_detail(note);
    }
    check
}

/// Maps a manifest OS platform to the `navigator.platform` string a real
/// browser on that OS reports. Mirrors `camoufox::masking::navigator_platform`
/// (kept in sync by tests there and here via shared expectations).
fn navigator_platform(platform: &str) -> &str {
    match platform {
        "windows" => "Win32",
        "macos" => "MacIntel",
        "linux" => "Linux x86_64",
        other => other,
    }
}

/// Family tokens each engine's user agent may present. Stock engines present
/// their real UA; the patched variant re-brands as "Camoufox" (observed live:
/// `... rv:152.0) Gecko/20100101 Camoufox/152.0.4-beta.28`) while keeping the
/// Gecko tokens, so either marker proves the family.
fn family_tokens(engine: Engine) -> &'static [&'static str] {
    match engine {
        Engine::Chromium => &["Chrome"],
        Engine::Gecko => &["Firefox"],
        Engine::Camoufox => &["Firefox", "Camoufox"],
    }
}

fn approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Analyzes one page's measurements against the declared manifest.
pub fn analyze(
    engine: Engine,
    capabilities: &EngineCapabilities,
    manifest: &EnvironmentManifest,
    m: &Measurements,
) -> Vec<LabCheck> {
    let mut checks = Vec::new();

    // --- locale -------------------------------------------------------------
    let language_level = capabilities.level(CAP_FINGERPRINT_LOCALE);
    let expected_language = json!(manifest
        .locale
        .preferences
        .first()
        .cloned()
        .unwrap_or_default());
    let observed_language = json!(m.str(&m.navigator, "language").unwrap_or_default());
    checks.push(conformance(
        "identity.locale.language",
        language_level,
        observed_language == expected_language,
        expected_language.clone(),
        observed_language,
        None,
    ));

    let expected_languages = json!(manifest.locale.preferences);
    let observed_languages = json!(m.navigator.get("languages").cloned().unwrap_or(Value::Null));
    checks.push(conformance(
        "identity.locale.languages",
        language_level,
        observed_languages == expected_languages,
        expected_languages,
        observed_languages,
        None,
    ));

    // --- timezone -----------------------------------------------------------
    let timezone_level = capabilities.level(CAP_FINGERPRINT_TIMEZONE);
    let expected_timezone = json!(manifest.timezone);
    let observed_timezone = json!(m.str(&m.intl, "timeZone").unwrap_or_default());
    checks.push(conformance(
        "identity.timezone",
        timezone_level,
        observed_timezone == expected_timezone,
        expected_timezone,
        observed_timezone,
        None,
    ));

    // --- display ------------------------------------------------------------
    let display_level = capabilities.level(CAP_FINGERPRINT_DISPLAY);
    let expected_dimensions = json!({
        "width": manifest.display.width,
        "height": manifest.display.height,
        "availWidth": manifest.display.available_width,
        "availHeight": manifest.display.available_height,
    });
    let observed_dimensions = json!({
        "width": Measurements::number(&m.screen, "width"),
        "height": Measurements::number(&m.screen, "height"),
        "availWidth": Measurements::number(&m.screen, "availWidth"),
        "availHeight": Measurements::number(&m.screen, "availHeight"),
    });
    let dimensions_match = ["width", "height", "availWidth", "availHeight"]
        .iter()
        .all(|field| {
            match (
                expected_dimensions.get(*field).and_then(Value::as_u64),
                observed_dimensions.get(*field).and_then(Value::as_f64),
            ) {
                (Some(expected), Some(observed)) => approx(observed, expected as f64),
                _ => false,
            }
        });
    checks.push(conformance(
        "identity.screen.dimensions",
        display_level,
        dimensions_match,
        expected_dimensions,
        observed_dimensions,
        Some("stock engines map window metrics to host displays; only masked runtimes promise exact screen values"),
    ));

    let dpr_expected = json!(manifest.display.device_pixel_ratio);
    let dpr_observed = json!(Measurements::number(&m.screen, "devicePixelRatio"));
    // Camoufox special case: the CAMOU_CONFIG contract has no 1:1
    // devicePixelRatio key (see `camoufox/masking.rs`), so a declared ratio is
    // not currently deliverable even though display masking is Supported. An
    // observed mismatch is therefore a documented translation gap, not a
    // variant regression; the values still feed baselines.
    if engine == Engine::Camoufox {
        checks.push(
            LabCheck::new(
                "identity.screen.pixel_ratio",
                SUITE_CATEGORY,
                LabStatus::ExpectedDifference,
                Severity::Low,
            )
            .with_expected(dpr_expected)
            .with_observed(dpr_observed)
            .with_detail("CAMOU_CONFIG has no devicePixelRatio key; declared ratio not currently deliverable"),
        );
    } else {
        let dpr_match = match (dpr_expected.as_f64(), dpr_observed.as_f64()) {
            (Some(expected), Some(observed)) => approx(observed, expected),
            _ => false,
        };
        checks.push(conformance(
            "identity.screen.pixel_ratio",
            display_level,
            dpr_match,
            dpr_expected,
            dpr_observed,
            None,
        ));
    }

    // --- browser identity ---------------------------------------------------
    let identity_level = capabilities.level(CAP_FINGERPRINT_BROWSER_IDENTITY);

    let ua_observed = json!(m.str(&m.navigator, "userAgent").unwrap_or_default());
    let ua_contains_family = m
        .str(&m.navigator, "userAgent")
        .map(|ua| family_tokens(engine).iter().any(|token| ua.contains(token)))
        .unwrap_or(false);
    checks.push(conformance(
        "identity.browser.family_ua",
        identity_level,
        ua_contains_family,
        json!(family_tokens(engine)),
        ua_observed,
        None,
    ));

    let platform_expected = json!(navigator_platform(&manifest.os.platform));
    let platform_observed = json!(m.str(&m.navigator, "platform").unwrap_or_default());
    checks.push(conformance(
        "identity.browser.platform",
        identity_level,
        platform_observed == platform_expected,
        platform_expected,
        platform_observed,
        Some("the generator mirrors the host OS, so stock engines are expected to agree"),
    ));

    // --- graphics (WebGL) ---------------------------------------------------
    let graphics_level = capabilities.level(CAP_FINGERPRINT_GRAPHICS);
    for (field, cap_test_id) in [
        ("webgl_renderer", "identity.graphics.renderer"),
        ("webgl_vendor", "identity.graphics.vendor"),
    ] {
        let declared = match field {
            "webgl_renderer" => &manifest.graphics.webgl_renderer,
            _ => &manifest.graphics.webgl_vendor,
        };
        let unmasked_field = match field {
            "webgl_renderer" => "unmaskedRenderer",
            _ => "unmaskedVendor",
        };
        match declared {
            None => checks.push(
                LabCheck::new(
                    cap_test_id,
                    SUITE_CATEGORY,
                    LabStatus::Unsupported,
                    Severity::Info,
                )
                .with_detail(
                    "no adapter declared in the manifest; observed value recorded for baselines",
                )
                .with_observed(json!(m
                    .webgl
                    .get(unmasked_field)
                    .cloned()
                    .unwrap_or(Value::Null))),
            ),
            Some(declared) => {
                let observed = json!(m.webgl.get(unmasked_field).cloned().unwrap_or(Value::Null));
                let matches = observed.as_str() == Some(declared.as_str());
                checks.push(conformance(
                    cap_test_id,
                    graphics_level,
                    matches,
                    json!(declared),
                    observed,
                    Some("declared adapters require engine-level WebGL masking"),
                ));
            }
        }
    }

    // --- media devices ------------------------------------------------------
    let media_level = capabilities.level(CAP_FINGERPRINT_MEDIA);
    let expected_media = json!({
        "audioinput": if manifest.media.audio { 1 } else { 0 },
        "videoinput": if manifest.media.video { 1 } else { 0 },
    });
    let observed_media = json!({
        "audioinput": m.media.get("audioinput").cloned().unwrap_or(Value::Null),
        "videoinput": m.media.get("videoinput").cloned().unwrap_or(Value::Null),
    });
    let media_matches = ["audioinput", "videoinput"].iter().all(|field| {
        match (
            expected_media.get(*field).and_then(Value::as_i64),
            observed_media.get(*field).and_then(Value::as_i64),
        ) {
            (Some(expected), Some(observed)) => expected == observed,
            _ => false,
        }
    });
    checks.push(conformance(
        "identity.media.devices",
        media_level,
        media_matches,
        expected_media,
        observed_media,
        Some("mediaDevices count masking is a patched-runtime surface"),
    ));

    // --- behavior (navigator.webdriver) -------------------------------------
    checks.push(webdriver_check(engine, capabilities, manifest, m));

    // --- canvas + fonts: measured for baselines, asserted nowhere yet -------
    checks.push(LabCheck::new(
        "identity.canvas.fingerprint",
        SUITE_CATEGORY,
        LabStatus::Unsupported,
        Severity::Info,
    )
    .with_detail("canvas rendering recorded for baseline comparison; hard assertions deferred because host GPU/font stacks vary")
    .with_observed(m.canvas.clone()));

    checks.push(
        LabCheck::new(
            "identity.fonts.availability",
            SUITE_CATEGORY,
            LabStatus::Unsupported,
            Severity::Info,
        )
        .with_detail(format!(
            "{} families declared; width-probed availability recorded for baseline comparison",
            manifest.fonts.families.len()
        ))
        .with_expected(json!(manifest.fonts.families))
        .with_observed(m.fonts.clone()),
    );

    // Fonts stay recorded-only this stage (CAP_FINGERPRINT_FONTS drives no
    // hard assertions yet); behavior is handled explicitly in webdriver_check.

    checks
}

/// The webdriver honesty check encodes each engine's documented reality:
///
/// - Chromium presents `false` on a clean launch; a stored `true`
///   declaration (legacy Automation environments, Custom overrides) is a
///   retired difference — disclosure needs `--enable-automation`, which
///   summons the testing infobar Keres never shows (ADR-007 amendment).
/// - Stock Gecko under BiDi always reports `true` (the RemoteAgent forces it);
///   a `false` declaration therefore lands as ExpectedDifference (ADR-007).
/// - Camoufox always reports `false`; that is its documented limitation
///   (`fingerprint.behavior` Unsupported), so a `false` observation passes and
///   a `true` observation is a variant regression (Fail High).
fn webdriver_check(
    engine: Engine,
    capabilities: &EngineCapabilities,
    manifest: &EnvironmentManifest,
    m: &Measurements,
) -> LabCheck {
    let declared = manifest.behavior.navigator_webdriver;
    let observed = Measurements::boolean(&m.navigator, "webdriver");
    let behavior_note = capabilities.level(CAP_FINGERPRINT_BEHAVIOR);
    let test_id = "identity.behavior.webdriver";
    let observed_value = json!(observed);

    let base = LabCheck::new(test_id, SUITE_CATEGORY, LabStatus::Fail, Severity::Medium)
        .with_expected(json!(declared))
        .with_observed(observed_value.clone());

    match (engine, observed, declared) {
        (_, Some(actual), declared) if actual == declared => base
            .passing()
            .with_detail(detail_for_match(engine, behavior_note)),
        (Engine::Chromium, Some(false), true) => LabCheck::new(
            test_id,
            SUITE_CATEGORY,
            LabStatus::ExpectedDifference,
            Severity::Low,
        )
        .with_expected(json!(true))
        .with_observed(observed_value)
        .with_detail("automation disclosure retired: Keres never passes --enable-automation so the testing infobar never appears; stock Chromium presents false (ADR-007 amendment)"),
        (Engine::Gecko, Some(true), false) => LabCheck::new(
            test_id,
            SUITE_CATEGORY,
            LabStatus::ExpectedDifference,
            Severity::Low,
        )
        .with_expected(json!(false))
        .with_observed(observed_value)
        .with_detail("stock Gecko forces navigator.webdriver=true under WebDriver BiDi (documented automation signal, ADR-007)"),
        (Engine::Camoufox, Some(true), _) => LabCheck::new(
            test_id,
            SUITE_CATEGORY,
            LabStatus::Fail,
            Severity::High,
        )
        .with_expected(json!(false))
        .with_observed(observed_value)
        .with_detail("Camoufox must always present navigator.webdriver=false; true means the variant masking regressed"),
        (Engine::Camoufox, Some(false), true) => LabCheck::new(
            test_id,
            SUITE_CATEGORY,
            LabStatus::ExpectedDifference,
            Severity::Low,
        )
        .with_expected(json!(true))
        .with_observed(observed_value)
        .with_detail("Camoufox cannot disclose automation (capability unsupported); declaration not representable"),
        (_, observed, declared) => base.with_detail(format!(
            "webdriver mismatch: declared {declared}, observed {:?}",
            observed
        )),
    }
}

fn detail_for_match(engine: Engine, behavior_note: CapabilitySupport) -> String {
    match engine {
        Engine::Chromium => "observed value matches the declared disclosure".to_string(),
        Engine::Gecko => format!("observed value matches the declaration ({behavior_note:?})"),
        Engine::Camoufox => "C++-level masking keeps webdriver=false even over BiDi".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::chromium::capabilities::chromium_capability_matrix;
    use crate::engines::gecko::camoufox::capabilities::camoufox_capability_matrix;
    use crate::engines::gecko::capabilities::gecko_capability_matrix;
    use crate::lab::factory;

    fn measurements(
        navigator: Value,
        intl: Value,
        screen: Value,
        webgl: Value,
        media: Value,
    ) -> Measurements {
        Measurements {
            navigator,
            screen,
            intl,
            webgl,
            canvas: json!({"supported": true, "hash": "abc", "stable": true}),
            fonts: json!({"available": ["Arial"]}),
            media,
            api: json!({}),
            permissions: json!({}),
        }
    }

    const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
    const FIREFOX_UA: &str =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0";

    /// Builds measurements that *agree with the manifest by construction*, so
    /// the hermetic tests stay independent of the generating host (display
    /// rows, locale packs, and core counts all mirror the machine otherwise).
    fn agreeing_measurements(manifest: &EnvironmentManifest, user_agent: &str) -> Measurements {
        measurements(
            json!({
                "userAgent": user_agent,
                "platform": navigator_platform(&manifest.os.platform),
                "language": manifest.locale.preferences.first().cloned().unwrap_or_default(),
                "languages": manifest.locale.preferences,
                "hardwareConcurrency": manifest.hardware.logical_cores,
                "deviceMemory": null,
                "maxTouchPoints": 0,
                "webdriver": false
            }),
            json!({"locale": manifest.locale.language, "timeZone": manifest.timezone}),
            json!({
                "width": manifest.display.width,
                "height": manifest.display.height,
                "availWidth": manifest.display.available_width,
                "availHeight": manifest.display.available_height,
                "colorDepth": manifest.display.color_depth,
                "devicePixelRatio": manifest.display.device_pixel_ratio
            }),
            json!({"supported": true, "vendor": "Google Inc.", "renderer": "ANGLE", "unmaskedVendor": "Google Inc. (Intel)", "unmaskedRenderer": "ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)"}),
            json!({"audioinput": if manifest.media.audio {1} else {0}, "videoinput": if manifest.media.video {1} else {0}, "audiooutput": 2}),
        )
    }

    fn status_of<'a>(checks: &'a [LabCheck], test_id: &str) -> &'a LabCheck {
        checks
            .iter()
            .find(|check| check.test_id == test_id)
            .unwrap_or_else(|| panic!("missing check {test_id}"))
    }

    #[test]
    fn chromium_conformance_passes_when_host_matches_declaration() {
        let manifest = factory::test_manifest(Engine::Chromium, "keres-lab-01");
        let caps = chromium_capability_matrix();
        let m = agreeing_measurements(&manifest, CHROME_UA);
        let checks = analyze(Engine::Chromium, &caps, &manifest, &m);

        assert_eq!(
            status_of(&checks, "identity.locale.language").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&checks, "identity.browser.family_ua").status,
            LabStatus::Pass
        );
        // Timezone/display are Partial on stock Chromium: matching values pass.
        assert_eq!(
            status_of(&checks, "identity.timezone").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&checks, "identity.screen.dimensions").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&checks, "identity.screen.pixel_ratio").status,
            LabStatus::Pass
        );
        // Media/webGL masking is unsupported on stock Chromium: recorded only.
        assert_eq!(
            status_of(&checks, "identity.media.devices").status,
            LabStatus::Unsupported
        );
        assert_eq!(
            status_of(&checks, "identity.graphics.renderer").status,
            LabStatus::Unsupported
        );
        // Plain-launch Chromium reports webdriver=false like the declaration.
        assert_eq!(
            status_of(&checks, "identity.behavior.webdriver").status,
            LabStatus::Pass
        );
        // Canvas/fonts are recorded-only.
        assert_eq!(
            status_of(&checks, "identity.canvas.fingerprint").status,
            LabStatus::Unsupported
        );
    }

    #[test]
    fn supported_surface_mismatch_is_a_failure() {
        let manifest = factory::test_manifest(Engine::Chromium, "keres-lab-01");
        let mut wrong_locale = agreeing_measurements(&manifest, CHROME_UA);
        wrong_locale.navigator["language"] = json!("de-DE");
        let checks = analyze(
            Engine::Chromium,
            &chromium_capability_matrix(),
            &manifest,
            &wrong_locale,
        );
        let check = status_of(&checks, "identity.locale.language");
        assert_eq!(check.status, LabStatus::Fail);
        assert_eq!(check.severity, Severity::Medium);
        assert_eq!(check.observed.as_ref().unwrap(), "de-DE");
    }

    #[test]
    fn partial_surface_mismatch_is_only_a_low_warning() {
        // Stock Gecko's timezone capability is Partial: a mismatch warns at
        // Low severity instead of failing.
        let manifest = factory::test_manifest(Engine::Gecko, "keres-lab-01");
        let mut wrong_tz = agreeing_measurements(&manifest, FIREFOX_UA);
        wrong_tz.intl["timeZone"] = json!("Europe/Berlin");
        let checks = analyze(
            Engine::Gecko,
            &gecko_capability_matrix(),
            &manifest,
            &wrong_tz,
        );
        let check = status_of(&checks, "identity.timezone");
        assert_eq!(check.status, LabStatus::Warning);
        assert_eq!(check.severity, Severity::Low);
        assert_ne!(check.expected.as_ref().unwrap(), "Europe/Berlin");
    }

    #[test]
    fn camoufox_masking_conformance_is_hard_asserted() {
        let manifest = factory::with_declared_graphics(factory::test_manifest(
            Engine::Camoufox,
            "keres-lab-01",
        ));
        let mut masked = agreeing_measurements(&manifest, FIREFOX_UA);
        masked.webgl["unmaskedVendor"] = json!("Google Inc. (Intel)");
        masked.webgl["unmaskedRenderer"] =
            json!("ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)");

        let passing = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &masked,
        );
        assert_eq!(
            status_of(&passing, "identity.screen.dimensions").status,
            LabStatus::Pass
        );
        // Declared devicePixelRatio is not deliverable through CAMOU_CONFIG:
        // documented translation gap, never a failure.
        assert_eq!(
            status_of(&passing, "identity.screen.pixel_ratio").status,
            LabStatus::ExpectedDifference
        );
        assert_eq!(
            status_of(&passing, "identity.timezone").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&passing, "identity.graphics.renderer").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&passing, "identity.graphics.vendor").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&passing, "identity.media.devices").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&passing, "identity.behavior.webdriver").status,
            LabStatus::Pass
        );
        assert_eq!(
            status_of(&passing, "identity.behavior.webdriver")
                .detail
                .as_deref(),
            Some("C++-level masking keeps webdriver=false even over BiDi")
        );

        // A renderer drift on Camoufox is a real failure, not a warning.
        masked.webgl["unmaskedRenderer"] = json!("ANGLE (something else)");
        let drifted = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &masked,
        );
        let check = status_of(&drifted, "identity.graphics.renderer");
        assert_eq!(check.status, LabStatus::Fail);
        assert_eq!(check.severity, Severity::Medium);
    }

    #[test]
    fn stock_gecko_webdriver_true_is_an_expected_difference() {
        let manifest = factory::test_manifest(Engine::Gecko, "keres-lab-01");
        let mut gecko_page = agreeing_measurements(&manifest, FIREFOX_UA);
        gecko_page.navigator["webdriver"] = json!(true);

        let checks = analyze(
            Engine::Gecko,
            &gecko_capability_matrix(),
            &manifest,
            &gecko_page,
        );
        let check = status_of(&checks, "identity.behavior.webdriver");
        assert_eq!(check.status, LabStatus::ExpectedDifference);
        assert_eq!(check.severity, Severity::Low);
        assert!(check.detail.as_deref().unwrap().contains("BiDi"));
    }

    #[test]
    fn camoufox_webdriver_true_is_a_variant_regression() {
        let manifest = factory::test_manifest(Engine::Camoufox, "keres-lab-01");
        let mut leaked = agreeing_measurements(&manifest, FIREFOX_UA);
        leaked.navigator["webdriver"] = json!(true);

        let checks = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &leaked,
        );
        let check = status_of(&checks, "identity.behavior.webdriver");
        assert_eq!(check.status, LabStatus::Fail);
        assert_eq!(check.severity, Severity::High);
    }

    #[test]
    fn camoufox_cannot_disclose_automation_even_when_declared() {
        // An automation-preset manifest declares webdriver=true, but Camoufox
        // always presents false: honest limitation, ExpectedDifference.
        let mut manifest = factory::test_manifest(Engine::Camoufox, "keres-lab-01");
        manifest.behavior.navigator_webdriver = true;
        let m = agreeing_measurements(&manifest, FIREFOX_UA);
        let checks = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &m,
        );
        let check = status_of(&checks, "identity.behavior.webdriver");
        assert_eq!(check.status, LabStatus::ExpectedDifference);
    }

    #[test]
    fn chromium_declared_disclosure_is_a_retired_difference() {
        // A stored `true` declaration on stock Chromium observes `false`
        // (clean launch, no testing infobar): retired difference, never a
        // failure — the launch is exactly what Keres promises.
        let mut manifest = factory::test_manifest(Engine::Chromium, "keres-lab-01");
        manifest.behavior.navigator_webdriver = true;
        let m = agreeing_measurements(&manifest, CHROME_UA);
        let checks = analyze(
            Engine::Chromium,
            &chromium_capability_matrix(),
            &manifest,
            &m,
        );
        let check = status_of(&checks, "identity.behavior.webdriver");
        assert_eq!(check.status, LabStatus::ExpectedDifference);
        assert_eq!(check.severity, Severity::Low);
        assert!(check.detail.as_deref().unwrap().contains("infobar"));
    }

    #[test]
    fn undeclared_graphics_are_recorded_not_judged() {
        let manifest = factory::test_manifest(Engine::Camoufox, "keres-lab-01");
        let m = agreeing_measurements(&manifest, FIREFOX_UA);
        let checks = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &m,
        );
        assert_eq!(
            status_of(&checks, "identity.graphics.renderer").status,
            LabStatus::Unsupported
        );
        assert_eq!(
            status_of(&checks, "identity.graphics.renderer")
                .observed
                .as_ref()
                .unwrap(),
            "ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)"
        );
    }

    #[test]
    fn every_identity_check_is_present_for_every_engine() {
        for (engine, caps) in [
            (Engine::Chromium, chromium_capability_matrix()),
            (Engine::Gecko, gecko_capability_matrix()),
            (Engine::Camoufox, camoufox_capability_matrix()),
        ] {
            let manifest = factory::test_manifest(engine, "keres-lab-01");
            let ua = match engine {
                Engine::Chromium => CHROME_UA,
                _ => FIREFOX_UA,
            };
            let m = agreeing_measurements(&manifest, ua);
            let checks = analyze(engine, &caps, &manifest, &m);
            let ids: Vec<&str> = checks.iter().map(|c| c.test_id.as_str()).collect();
            for expected in [
                "identity.locale.language",
                "identity.locale.languages",
                "identity.timezone",
                "identity.screen.dimensions",
                "identity.screen.pixel_ratio",
                "identity.browser.family_ua",
                "identity.browser.platform",
                "identity.graphics.renderer",
                "identity.graphics.vendor",
                "identity.media.devices",
                "identity.behavior.webdriver",
                "identity.canvas.fingerprint",
                "identity.fonts.availability",
            ] {
                assert!(ids.contains(&expected), "{engine} missing {expected}");
            }
        }
    }

    #[test]
    fn firefox_ua_on_chromium_cell_fails_family_check() {
        let manifest = factory::test_manifest(Engine::Chromium, "keres-lab-01");
        let mut swapped = agreeing_measurements(&manifest, CHROME_UA);
        swapped.navigator["userAgent"] = json!("Mozilla/5.0 Gecko Firefox/153.0");
        let checks = analyze(
            Engine::Chromium,
            &chromium_capability_matrix(),
            &manifest,
            &swapped,
        );
        assert_eq!(
            status_of(&checks, "identity.browser.family_ua").status,
            LabStatus::Fail
        );
    }

    #[test]
    fn camoufox_branded_user_agent_passes_family_check() {
        // Observed live: the variant re-brands its UA as Camoufox while
        // keeping the Gecko tokens. Either marker proves the family.
        let manifest = factory::test_manifest(Engine::Camoufox, "keres-lab-01");
        let mut branded = agreeing_measurements(&manifest, FIREFOX_UA);
        branded.navigator["userAgent"] = json!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:152.0) Gecko/20100101 Camoufox/152.0.4-beta.28"
        );
        let checks = analyze(
            Engine::Camoufox,
            &camoufox_capability_matrix(),
            &manifest,
            &branded,
        );
        assert_eq!(
            status_of(&checks, "identity.browser.family_ua").status,
            LabStatus::Pass
        );
    }
}
