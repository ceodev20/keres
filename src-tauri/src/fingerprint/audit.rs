//! Environment audit (Stage 7).
//!
//! An audit answers "is this profile's declared identity coherent, and can the
//! resolved engine actually represent it?" Coherence problems are warnings;
//! capabilities that only a patched runtime can honor are reported as
//! `Unsupported` rather than silently claimed. The audit is engine-neutral and
//! is the honest counterpart to the capability matrix.

use serde::{Deserialize, Serialize};

use crate::fingerprint::model::{CanvasPolicy, EnvironmentModel, TARGET_OS_HOST};
use crate::runtime::model::Engine;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditStatus {
    Consistent,
    Warning,
    Unsupported,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditCheck {
    pub name: String,
    pub status: AuditStatus,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentAudit {
    pub profile_id: String,
    pub environment_id: String,
    pub generated_at_ms: u64,
    pub checks: Vec<AuditCheck>,
}

fn check(name: &str, status: AuditStatus, detail: Option<String>) -> AuditCheck {
    AuditCheck {
        name: name.to_string(),
        status,
        detail,
    }
}

/// Builds the audit for a stored environment. `engine` is the resolved engine
/// at launch time; when `None`, family checks are reported as `Unknown`.
pub fn build_audit(
    profile_id: &str,
    model: &EnvironmentModel,
    engine: Option<Engine>,
) -> EnvironmentAudit {
    let mut checks = Vec::new();

    checks.push(check(
        "schema",
        if model.schema_version == crate::fingerprint::model::ENVIRONMENT_SCHEMA_VERSION {
            AuditStatus::Consistent
        } else {
            AuditStatus::Unknown
        },
        Some(format!("schema_version={}", model.schema_version)),
    ));

    let family_status = match (engine, model.browser.family.as_str()) {
        (Some(Engine::Chromium), "chromium")
        | (Some(Engine::Gecko), "gecko")
        | (Some(Engine::Camoufox), "gecko") => AuditStatus::Consistent,
        (Some(_actual), _) => AuditStatus::Warning,
        (None, "chromium") | (None, "gecko") => AuditStatus::Consistent,
        (None, _) => AuditStatus::Unknown,
    };
    checks.push(check(
        "browser_identity",
        family_status,
        Some(format!(
            "declared {} {}; {}",
            model.browser.family,
            model.browser.version,
            match engine {
                Some(actual) => format!("resolved engine is {actual}"),
                None => "engine not resolved".to_string(),
            }
        )),
    ));

    checks.push(check(
        "locale",
        AuditStatus::Consistent,
        Some(model.locale.language.clone()),
    ));

    // Pinned OS (ADR-035): `host` mirrors the machine (Consistent); a pinned
    // foreign OS is a deliberate portability choice (Warning = visible, not an
    // error). The detail states the exact signals engines must present so the
    // audit doubles as the disguise contract.
    use crate::fingerprint::model::client_hints_platform_for;
    use crate::fingerprint::model::navigator_platform_for;
    let manifest = crate::fingerprint::manifest::EnvironmentManifest::from(model);
    let (os_status, os_detail) = if model.os.target_os == TARGET_OS_HOST {
        (
            AuditStatus::Consistent,
            format!(
                "mirrors this machine ({}; {}; {})",
                manifest.os.platform,
                navigator_platform_for(manifest.os.effective_platform()),
                client_hints_platform_for(manifest.os.effective_platform())
            ),
        )
    } else {
        (
            AuditStatus::Warning,
            format!(
                "pinned to {} ({}; {}; UA synthesized); host is {}",
                manifest.os.target_os,
                navigator_platform_for(manifest.os.effective_platform()),
                client_hints_platform_for(manifest.os.effective_platform()),
                crate::platform::os()
            ),
        )
    };
    checks.push(check("operating_system", os_status, Some(os_detail)));

    checks.push(check(
        "timezone",
        AuditStatus::Consistent,
        Some(model.timezone.clone()),
    ));

    let coherent_display = model.display.available_width <= model.display.width
        && model.display.available_height <= model.display.height;
    checks.push(check(
        "display",
        if coherent_display {
            AuditStatus::Consistent
        } else {
            AuditStatus::Warning
        },
        Some(format!(
            "{} ({}x{} @{})",
            model.os.device_class,
            model.display.width,
            model.display.height,
            model.display.device_pixel_ratio
        )),
    ));

    checks.push(check(
        "hardware",
        AuditStatus::Consistent,
        Some(format!(
            "{} cores, {} memory",
            model.hardware.logical_cores, model.hardware.memory_class
        )),
    ));

    let canvas_status = match model.canvas {
        CanvasPolicy::Native => AuditStatus::Consistent,
        _ => AuditStatus::Unsupported,
    };
    checks.push(check(
        "canvas",
        canvas_status,
        if model.canvas == CanvasPolicy::Native {
            None
        } else {
            Some("requires a patched runtime (engine-level canvas control)".to_string())
        },
    ));

    let graphics_spoofed =
        model.graphics.webgl_vendor.is_some() || model.graphics.webgl_renderer.is_some();
    checks.push(check(
        "graphics",
        if graphics_spoofed {
            AuditStatus::Unsupported
        } else {
            AuditStatus::Consistent
        },
        if graphics_spoofed {
            Some("requires a patched runtime (engine-level WebGL control)".to_string())
        } else {
            None
        },
    ));

    let private_fonts = model.fonts.families.len() <= 6;
    checks.push(check(
        "fonts",
        if private_fonts {
            AuditStatus::Unsupported
        } else {
            AuditStatus::Consistent
        },
        if private_fonts {
            Some("font enumeration control requires a patched runtime".to_string())
        } else {
            None
        },
    ));

    checks.push(check(
        "media",
        if model.media.audio && model.media.video {
            AuditStatus::Consistent
        } else {
            AuditStatus::Unsupported
        },
        if model.media.audio && model.media.video {
            Some("device media is presented; no engine-level media control".to_string())
        } else {
            Some("declared media capability cannot be represented by a stock engine".to_string())
        },
    ));

    // Behavior (Stage 30, ADR-007 amendment): Keres no longer declares
    // automation to websites on any stock engine — disclosure required the
    // `--enable-automation` testing infobar, and Keres ships a clean browser.
    // A stored `true` (legacy Automation environments, explicit Custom
    // overrides) is reported `Unsupported`: no stock engine can present it
    // without the infobar. `false` is the normal-browser value.
    let declared_webdriver = model.behavior.navigator_webdriver;
    let behavior_status = if declared_webdriver {
        AuditStatus::Unsupported
    } else {
        match engine {
            Some(Engine::Gecko) | Some(Engine::Camoufox) => AuditStatus::Unsupported,
            _ => AuditStatus::Consistent,
        }
    };
    checks.push(check(
        "behavior",
        behavior_status,
        Some(format!(
            "navigator.webdriver={} {}",
            model.behavior.navigator_webdriver,
            match engine {
                Some(Engine::Chromium) if !declared_webdriver =>
                    "(clean browser: disclosure retired, stock Chromium presents false)".to_string(),
                Some(Engine::Chromium) =>
                    "(automation disclosure retired: presenting true needs the testing infobar)".to_string(),
                Some(Engine::Gecko) => {
                    "(not maskable on stock Gecko while BiDi is active)".to_string()
                }
                Some(Engine::Camoufox) => {
                    "(Camoufox always masks navigator.webdriver; disclosure not representable)"
                        .to_string()
                }
                None if !declared_webdriver => "(engine not resolved)".to_string(),
                None =>
                    "(automation disclosure retired: presenting true needs the testing infobar)".to_string(),
            }
        )),
    ));

    EnvironmentAudit {
        profile_id: profile_id.to_string(),
        environment_id: model.environment_id.clone(),
        generated_at_ms: model.created_at_ms,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::sample_model;

    #[test]
    fn standard_environment_is_mostly_consistent() {
        let audit = build_audit("profile_1", &sample_model(), Some(Engine::Chromium));
        assert!(audit
            .checks
            .iter()
            .all(|check| check.status != AuditStatus::Warning));
        assert!(audit
            .checks
            .iter()
            .any(|check| check.status == AuditStatus::Consistent));
        assert_eq!(audit.profile_id, "profile_1");
    }

    #[test]
    fn family_mismatch_is_a_warning() {
        let audit = build_audit("profile_1", &sample_model(), Some(Engine::Gecko));
        let identity = audit
            .checks
            .iter()
            .find(|check| check.name == "browser_identity")
            .unwrap();
        assert_eq!(identity.status, AuditStatus::Warning);
    }

    #[test]
    fn engine_not_resolved_is_unknown_family_only() {
        let audit = build_audit("profile_1", &sample_model(), None);
        let identity = audit
            .checks
            .iter()
            .find(|check| check.name == "browser_identity")
            .unwrap();
        assert_eq!(identity.status, AuditStatus::Consistent);
    }

    #[test]
    fn seeded_canvas_is_reported_unsupported() {
        let mut model = sample_model();
        model.canvas = CanvasPolicy::SeededNoise;
        let audit = build_audit("profile_1", &model, None);
        let canvas = audit
            .checks
            .iter()
            .find(|check| check.name == "canvas")
            .unwrap();
        assert_eq!(canvas.status, AuditStatus::Unsupported);
    }

    #[test]
    fn spoofed_graphics_is_reported_unsupported() {
        let mut model = sample_model();
        model.graphics.webgl_vendor = Some("NVIDIA".into());
        let audit = build_audit("profile_1", &model, None);
        let graphics = audit
            .checks
            .iter()
            .find(|check| check.name == "graphics")
            .unwrap();
        assert_eq!(graphics.status, AuditStatus::Unsupported);
    }

    #[test]
    fn incoherent_display_is_a_warning() {
        let mut model = sample_model();
        model.display.available_width = model.display.width + 10;
        let audit = build_audit("profile_1", &model, None);
        let display = audit
            .checks
            .iter()
            .find(|check| check.name == "display")
            .unwrap();
        assert_eq!(display.status, AuditStatus::Warning);
    }

    #[test]
    fn behavior_is_honest_per_engine() {
        let chromium = build_audit("profile_1", &sample_model(), Some(Engine::Chromium));
        let chromium_behavior = chromium
            .checks
            .iter()
            .find(|check| check.name == "behavior")
            .unwrap();
        assert_eq!(chromium_behavior.status, AuditStatus::Consistent);

        let gecko = build_audit("profile_1", &sample_model(), Some(Engine::Gecko));
        let gecko_behavior = gecko
            .checks
            .iter()
            .find(|check| check.name == "behavior")
            .unwrap();
        assert_eq!(gecko_behavior.status, AuditStatus::Unsupported);
    }

    #[test]
    fn declared_disclosure_is_unsupported_on_chromium() {
        // A stored `true` (legacy Automation env, Custom override) cannot be
        // presented without the testing infobar — reported, never claimed.
        let mut model = sample_model();
        model.behavior.navigator_webdriver = true;
        let audit = build_audit("profile_1", &model, Some(Engine::Chromium));
        let behavior = audit
            .checks
            .iter()
            .find(|check| check.name == "behavior")
            .unwrap();
        assert_eq!(behavior.status, AuditStatus::Unsupported);
    }

    #[test]
    fn disabled_media_is_reported_unsupported() {
        let mut model = sample_model();
        model.media.audio = false;
        let audit = build_audit("profile_1", &model, None);
        let media = audit
            .checks
            .iter()
            .find(|check| check.name == "media")
            .unwrap();
        assert_eq!(media.status, AuditStatus::Unsupported);
    }
}
