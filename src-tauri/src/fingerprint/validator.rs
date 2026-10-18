//! Environment validation (Stage 7).
//!
//! Validation enforces structural rules (must never reject) and coherence
//! rules (should not drift silently). It runs on generate, on update, and can
//! be invoked over IPC. Errors block persistence; warnings are surfaced in the
//! audit so identity problems stay visible instead of being quietly accepted.

use crate::fingerprint::generator::locale_region_hint;
use crate::fingerprint::model::{
    is_mobile_platform, CanvasPolicy, DisplayCharacteristics, EnvironmentModel, DEVICES,
    TARGET_OSES,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationIssue {
    pub severity: Severity,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationReport {
    pub valid: bool,
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    pub fn valid() -> Self {
        Self {
            valid: true,
            issues: Vec::new(),
        }
    }

    pub fn push(&mut self, severity: Severity, code: &'static str, message: impl Into<String>) {
        if severity == Severity::Error {
            self.valid = false;
        }
        self.issues.push(ValidationIssue {
            severity,
            code: code.to_string(),
            message: message.into(),
        });
    }

    pub fn errors(&self) -> impl Iterator<Item = &ValidationIssue> {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &ValidationIssue> {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
    }
}

/// `IANA`-style timezone like `Europe/Berlin` or `Asia/Kolkata`.
fn is_valid_timezone(timezone: &str) -> bool {
    if timezone.is_empty() || timezone == "UTC" || timezone == "Etc/UTC" {
        return true;
    }
    let mut parts = timezone.split('/');
    let region = parts.next().unwrap_or("");
    let city = parts.next().unwrap_or("");
    let trailing = parts.next();
    !region.is_empty()
        && !city.is_empty()
        && trailing.is_none()
        && region.chars().all(|c| c.is_ascii_alphabetic())
        && city
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `BCP-47`-ish language tag like `en-US`, `de`, `zh-CN`.
fn is_valid_language(language: &str) -> bool {
    if language.is_empty() {
        return false;
    }
    let mut parts = language.split('-');
    let primary = parts.next().unwrap_or("");
    primary.len() == 2
        && primary.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
}

fn validate_display(display: &DisplayCharacteristics, issues: &mut ValidationReport) {
    if display.width == 0 || display.height == 0 {
        issues.push(
            Severity::Error,
            "ENV_INVALID_DISPLAY",
            "screen width and height must be non-zero",
        );
    }
    if display.available_width > display.width || display.available_height > display.height {
        issues.push(
            Severity::Error,
            "ENV_INVALID_DISPLAY",
            "available area cannot exceed the full screen",
        );
    }
    if display.device_pixel_ratio <= 0.0 {
        issues.push(
            Severity::Error,
            "ENV_INVALID_DISPLAY",
            "device pixel ratio must be positive",
        );
    }
    if display.device_pixel_ratio > 4.0 {
        issues.push(
            Severity::Warning,
            "ENV_UNUSUAL_DISPLAY",
            "device pixel ratio above 4.0 is unusual",
        );
    }
    if !matches!(display.color_depth, 16 | 24 | 32 | 48) {
        issues.push(
            Severity::Warning,
            "ENV_UNUSUAL_DISPLAY",
            format!("unusual color depth {}", display.color_depth),
        );
    }
}

/// Validates a full environment model. Errors mean the model must not be
/// persisted; warnings mean the identity drifts from a coherent baseline.
pub fn validate(model: &EnvironmentModel) -> ValidationReport {
    let mut issues = ValidationReport::valid();

    if !model.environment_id.starts_with("environment_") {
        issues.push(
            Severity::Error,
            "ENV_INVALID_ID",
            "environment id must use the environment_ prefix",
        );
    }

    // Pinned OS (ADR-035): the choice must be known vocabulary. A pin that
    // differs from the machine is a visible warning (portability intent), not
    // an error — the engines translate it deterministically.
    if !TARGET_OSES.contains(&model.os.target_os.as_str()) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_OS",
            format!("unknown OS choice {}", model.os.target_os),
        );
    } else if model.os.target_os != "host" && model.os.target_os != model.os.platform {
        issues.push(
            Severity::Warning,
            "ENV_WARN_OS_INCOHERENT",
            format!(
                "OS choice {} disagrees with the stored platform {}",
                model.os.target_os, model.os.platform
            ),
        );
    } else if model.os.target_os != "host" && model.os.target_os != crate::platform::os() {
        issues.push(
            Severity::Warning,
            "ENV_WARN_OS_PINNED",
            format!(
                "browser environment is pinned to {} on a {} machine; sites see the pinned OS",
                model.os.target_os,
                crate::platform::os()
            ),
        );
    }
    if !matches!(
        model.os.platform.as_str(),
        "windows" | "linux" | "macos" | "android" | "ios"
    ) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_OS",
            format!("unsupported platform {}", model.os.platform),
        );
    }

    // Device class (Stage 30): unknown vocabulary is an error; a class the
    // generator could never produce with the pinned OS is an error too — the
    // generator refuses these combinations, and the validator is the
    // defense-in-depth backstop for hand-built models.
    if !DEVICES.contains(&model.os.device_class.as_str()) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_DEVICE",
            format!("unknown device class {}", model.os.device_class),
        );
    } else {
        let mobile_os = is_mobile_platform(model.os.effective_platform());
        let handheld =
            model.os.device_class == "mobile" || model.os.device_class == "tablet";
        if model.os.device_class == "mobile" && !mobile_os {
            issues.push(
                Severity::Error,
                "ENV_INCOHERENT_DEVICE",
                format!(
                    "device `mobile` needs a mobile OS pin, found `{}`",
                    model.os.target_os
                ),
            );
        } else if mobile_os && !handheld {
            issues.push(
                Severity::Error,
                "ENV_INCOHERENT_DEVICE",
                format!(
                    "OS pin `{}` needs device `mobile` or `tablet`, found `{}`",
                    model.os.target_os, model.os.device_class
                ),
            );
        }
    }

    if !matches!(model.browser.family.as_str(), "chromium" | "gecko") {
        issues.push(
            Severity::Error,
            "ENV_INVALID_BROWSER_FAMILY",
            format!("unsupported browser family {}", model.browser.family),
        );
    }

    if !is_valid_language(&model.locale.language) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_LOCALE",
            format!("invalid language tag {}", model.locale.language),
        );
    }
    if model.locale.preferences.is_empty() {
        issues.push(
            Severity::Error,
            "ENV_INVALID_LOCALE",
            "accepted languages must not be empty",
        );
    }
    for preference in &model.locale.preferences {
        if !is_valid_language(preference) {
            issues.push(
                Severity::Error,
                "ENV_INVALID_LOCALE",
                format!("invalid accepted language {preference}"),
            );
        }
    }

    if !is_valid_timezone(&model.timezone) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_TIMEZONE",
            format!("invalid timezone {}", model.timezone),
        );
    }

    // Coherence: the timezone region should agree with the locale region.
    if let Some(expected_region) = locale_region_hint(&model.locale.language) {
        if let Some(actual_region) = model.timezone.split('/').next() {
            if actual_region != expected_region {
                issues.push(
                    Severity::Warning,
                    "ENV_WARN_LOCALE_TIMEZONE",
                    format!(
                        "locale {} is unusual for the {} timezone region",
                        model.locale.language, actual_region
                    ),
                );
            }
        }
    }

    validate_display(&model.display, &mut issues);

    if model.hardware.logical_cores == 0 {
        issues.push(
            Severity::Error,
            "ENV_INVALID_HARDWARE",
            "logical cores must be non-zero",
        );
    }
    if model.hardware.logical_cores > 64 {
        issues.push(
            Severity::Warning,
            "ENV_UNUSUAL_HARDWARE",
            "more than 64 logical cores is unusual",
        );
    }
    if !matches!(
        model.hardware.memory_class.as_str(),
        "low" | "medium" | "high"
    ) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_HARDWARE",
            format!("unknown memory class {}", model.hardware.memory_class),
        );
    }

    if model.fonts.families.is_empty() {
        issues.push(Severity::Warning, "ENV_EMPTY_FONTS", "font list is empty");
    }
    if model.fonts.families.iter().any(|font| font.is_empty()) {
        issues.push(
            Severity::Error,
            "ENV_INVALID_FONTS",
            "font families must not be empty",
        );
    }

    if model.canvas == CanvasPolicy::SeededNoise
        && model.graphics.webgl_vendor.is_some()
        && model.graphics.webgl_renderer.is_none()
    {
        issues.push(
            Severity::Warning,
            "ENV_INCONSISTENT_GRAPHICS",
            "a WebGL vendor without a renderer is incoherent",
        );
    }

    if !model.media.audio && !model.media.video {
        issues.push(
            Severity::Warning,
            "ENV_DISABLED_MEDIA",
            "both audio and video capabilities are disabled; a browser with no media input is unusual",
        );
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::sample_model;
    use crate::fingerprint::model::{
        DisplayCharacteristics, FontEnvironment, HardwareCharacteristics,
    };

    #[test]
    fn sample_model_is_valid() {
        let report = validate(&sample_model());
        assert!(report.valid, "{:?}", report.issues);
        assert!(report.issues.is_empty());
    }

    #[test]
    fn empty_language_is_an_error() {
        let mut model = sample_model();
        model.locale.language.clear();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.code == "ENV_INVALID_LOCALE" && issue.severity == Severity::Error));
    }

    #[test]
    fn invalid_timezone_is_an_error() {
        let mut model = sample_model();
        model.timezone = "NotATimezone".into();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.code == "ENV_INVALID_TIMEZONE"));
    }

    #[test]
    fn valid_timezones_pass() {
        let mut model = sample_model();
        for tz in ["Europe/Berlin", "Asia/Kolkata", "Australia/Sydney", "UTC"] {
            model.timezone = tz.into();
            let report = validate(&model);
            assert!(
                report
                    .errors()
                    .all(|issue| issue.code != "ENV_INVALID_TIMEZONE"),
                "{tz} should be valid"
            );
        }
    }

    #[test]
    fn incoherent_locale_timezone_is_a_warning() {
        let mut model = sample_model();
        model.locale.language = "ja-JP".into();
        model.locale.preferences = vec!["ja-JP".into(), "ja".into()];
        model.timezone = "America/New_York".into();
        let report = validate(&model);
        assert!(report.valid);
        assert!(report
            .warnings()
            .any(|issue| issue.code == "ENV_WARN_LOCALE_TIMEZONE"));
    }

    #[test]
    fn zero_screen_is_an_error() {
        let mut model = sample_model();
        model.display = DisplayCharacteristics {
            width: 0,
            height: 0,
            available_width: 0,
            available_height: 0,
            device_pixel_ratio: 1.0,
            color_depth: 24,
        };
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .issues
            .iter()
            .any(|issue| issue.code == "ENV_INVALID_DISPLAY"));
    }

    #[test]
    fn available_area_beyond_screen_is_an_error() {
        let mut model = sample_model();
        model.display.available_width = model.display.width + 100;
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn empty_fonts_is_a_warning() {
        let mut model = sample_model();
        model.fonts = FontEnvironment {
            families: Vec::new(),
        };
        let report = validate(&model);
        assert!(report.valid);
        assert!(report
            .warnings()
            .any(|issue| issue.code == "ENV_EMPTY_FONTS"));
    }

    #[test]
    fn zero_cores_is_an_error() {
        let mut model = sample_model();
        model.hardware = HardwareCharacteristics {
            logical_cores: 0,
            memory_class: "medium".into(),
        };
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn unknown_memory_class_is_an_error() {
        let mut model = sample_model();
        model.hardware.memory_class = "quantum".into();
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn unsupported_browser_family_is_an_error() {
        let mut model = sample_model();
        model.browser.family = "safari".into();
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn empty_preferences_is_an_error() {
        let mut model = sample_model();
        model.locale.preferences.clear();
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn non_prefixed_environment_id_is_an_error() {
        let mut model = sample_model();
        model.environment_id = "custom_id".into();
        let report = validate(&model);
        assert!(!report.valid);
    }

    #[test]
    fn disabled_media_is_a_warning() {
        let mut model = sample_model();
        model.media.audio = false;
        model.media.video = false;
        let report = validate(&model);
        assert!(report.valid);
        assert!(report
            .warnings()
            .any(|issue| issue.code == "ENV_DISABLED_MEDIA"));
    }

    #[test]
    fn unknown_target_os_is_an_error() {
        let mut model = sample_model();
        model.os.target_os = "amiga".into();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report.errors().any(|issue| issue.code == "ENV_INVALID_OS"));
    }

    #[test]
    fn pinned_foreign_os_is_a_visible_warning() {
        // Pin to whichever real OS is NOT this machine so the test is
        // host-independent.
        let foreign = if crate::platform::os() == "windows" {
            "linux"
        } else {
            "windows"
        };
        let mut model = sample_model();
        model.os.target_os = foreign.into();
        model.os.platform = foreign.into();
        let report = validate(&model);
        assert!(report.valid);
        assert!(report
            .warnings()
            .any(|issue| issue.code == "ENV_WARN_OS_PINNED"));
    }

    #[test]
    fn incoherent_pin_vs_platform_is_a_warning() {
        let mut model = sample_model();
        model.os.target_os = "windows".into();
        model.os.platform = "linux".into();
        let report = validate(&model);
        assert!(report.valid);
        assert!(report
            .warnings()
            .any(|issue| issue.code == "ENV_WARN_OS_INCOHERENT"));
    }

    #[test]
    fn unknown_device_class_is_an_error() {
        let mut model = sample_model();
        model.os.device_class = "watch".into();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .errors()
            .any(|issue| issue.code == "ENV_INVALID_DEVICE"));
    }

    #[test]
    fn mobile_device_on_desktop_os_is_an_error() {
        let mut model = sample_model();
        model.os.device_class = "mobile".into();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .errors()
            .any(|issue| issue.code == "ENV_INCOHERENT_DEVICE"));
    }

    #[test]
    fn desktop_device_on_mobile_pin_is_an_error() {
        let mut model = sample_model();
        model.os.target_os = "android".into();
        model.os.platform = "android".into();
        let report = validate(&model);
        assert!(!report.valid);
        assert!(report
            .errors()
            .any(|issue| issue.code == "ENV_INCOHERENT_DEVICE"));
    }

    #[test]
    fn mobile_android_model_is_valid() {
        let mut model = sample_model();
        model.os.target_os = "android".into();
        model.os.platform = "android".into();
        model.os.device_class = "mobile".into();
        model.display.width = 390;
        model.display.height = 844;
        model.display.available_width = 390;
        model.display.available_height = 804;
        model.display.device_pixel_ratio = 3.0;
        let report = validate(&model);
        assert!(report.valid, "{:?}", report.issues);
    }
}
