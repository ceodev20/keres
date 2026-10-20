//! The authoritative browser-environment data model (Stage 7).
//!
//! `EnvironmentModel` is the single persisted representation of a profile's
//! browser identity. It is engine-neutral: it describes a coherent intended
//! environment, and each engine adapter decides which parts it can honestly
//! represent. The model is stored per-profile at `profiles/<id>/environment.json`
//! and never duplicated in another subsystem.

use serde::{Deserialize, Serialize};

use crate::profile::model::ProfileEnvironment;

pub const ENVIRONMENT_SCHEMA_VERSION: u32 = 2;
pub const ENVIRONMENT_GENERATOR_VERSION: u32 = 3;

/// The pinned-OS vocabulary for `OperatingSystem::target_os`. `host` resolves
/// to the machine Keres runs on (legacy behavior); the other values pin the
/// profile's browser signals to that OS on any host (Stage 29 / ADR-035).
/// `android`/`ios` replicate real mobile devices (Stage 30): they require a
/// mobile-class device (see `DEVICE_MOBILE`) so a desktop window can never
/// claim a mobile identity.
pub const TARGET_OS_HOST: &str = "host";
pub const TARGET_OS_WINDOWS: &str = "windows";
pub const TARGET_OS_LINUX: &str = "linux";
pub const TARGET_OS_MACOS: &str = "macos";
pub const TARGET_OS_ANDROID: &str = "android";
pub const TARGET_OS_IOS: &str = "ios";

/// All accepted `target_os` values, in stable order.
pub const TARGET_OSES: &[&str] = &[
    TARGET_OS_HOST,
    TARGET_OS_WINDOWS,
    TARGET_OS_LINUX,
    TARGET_OS_MACOS,
    TARGET_OS_ANDROID,
    TARGET_OS_IOS,
];

/// `true` for the mobile OS pins (phone/tablet operating systems, never a
/// desktop window manager).
pub fn is_mobile_platform(platform: &str) -> bool {
    matches!(platform, TARGET_OS_ANDROID | TARGET_OS_IOS)
}

/// The user-chosen device class vocabulary for `OperatingSystem::device_class`.
/// `desktop`/`laptop` are the legacy seed-drawn classes; `tablet`/`mobile`
/// replicate real portable devices (Stage 30). The class drives the display
/// rows the generator may pick and gates mobile OS pins: `mobile` requires
/// `android`/`ios`, and `android`/`ios` require `mobile`/`tablet`, so a
/// Windows phone or an Android desktop can never be generated.
pub const DEVICE_DESKTOP: &str = "desktop";
pub const DEVICE_LAPTOP: &str = "laptop";
pub const DEVICE_TABLET: &str = "tablet";
pub const DEVICE_MOBILE: &str = "mobile";

/// All accepted device choices, in stable order.
pub const DEVICES: &[&str] = &[DEVICE_DESKTOP, DEVICE_LAPTOP, DEVICE_TABLET, DEVICE_MOBILE];

/// Parses a user-supplied device choice (`--device mobile`, `Device` in
/// creation UI). Accepts the four vocabulary values case-insensitively;
/// anything else is an error the caller surfaces as
/// `ENVIRONMENT_GENERATION_FAILED`.
pub fn parse_device(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_lowercase();
    if DEVICES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "unknown device choice `{raw}` (expected one of: desktop, laptop, tablet, mobile)"
        ))
    }
}

/// Parses a user-supplied OS choice (`--as windows`, `Match this device`).
/// Accepts the vocabulary values case-insensitively; anything else is an
/// error the caller surfaces as `ENVIRONMENT_GENERATION_FAILED`.
pub fn parse_target_os(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_lowercase();
    if TARGET_OSES.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "unknown OS choice `{raw}` (expected one of: host, windows, linux, macos, android, ios)"
        ))
    }
}

fn default_target_os() -> String {
    TARGET_OS_HOST.to_string()
}

/// Current unix timestamp in milliseconds. Local to this module so the
/// fingerprint layer never depends on the runtime layer.
pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// The persisted browser environment for one profile.
///
/// The seed is the single source of determinism. Regeneration produces the same
/// environment for the same seed and generator version; it is not a credential
/// and is stored next to the identity it derives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentModel {
    pub schema_version: u32,
    pub environment_id: String,
    pub seed: String,
    pub generator_version: u32,
    pub preset: ProfileEnvironment,
    pub browser: BrowserIdentity,
    pub os: OperatingSystem,
    pub display: DisplayCharacteristics,
    pub graphics: GraphicsCharacteristics,
    pub canvas: CanvasPolicy,
    pub fonts: FontEnvironment,
    pub locale: LocaleEnvironment,
    pub timezone: String,
    pub hardware: HardwareCharacteristics,
    pub media: MediaEnvironment,
    pub behavior: BehaviorCharacteristics,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// The declared browser identity. `family` and `version` describe the intended
/// browser; `user_agent` is only set when an engine adapter can honor it
/// coherently (patched runtimes). Stock engines keep it `None` and present
/// their real user agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserIdentity {
    pub family: String,
    pub version: String,
    pub user_agent: Option<String>,
}

/// The operating system the environment is coherent with.
///
/// `target_os` is the user's pinned choice (`host` = this machine, the legacy
/// behavior; `windows`/`linux`/`macos` = pinned browser signals that travel
/// with the profile, e.g. a Windows-pinned profile launched headless on a
/// Linux VPS still presents Windows UA/platform signals). `platform` is the
/// effective OS the engines translate; for `host` it mirrors the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatingSystem {
    #[serde(default = "default_target_os")]
    pub target_os: String,
    pub platform: String,
    pub architecture: String,
    pub device_class: String,
}

impl OperatingSystem {
    /// The OS value engines must present. For `host` this is the stored
    /// platform; for a pinned choice it is the choice itself.
    pub fn effective_platform(&self) -> &str {
        if self.target_os == TARGET_OS_HOST {
            &self.platform
        } else {
            &self.target_os
        }
    }
}

/// The `navigator.platform` string a real browser of `platform` reports.
/// Engine-neutral vocabulary shared by the Chromium adapter, the Camoufox
/// masking translation, and the audit (single source, never three copies).
/// Mobile pins report what the real mobile browser reports: Chrome on Android
/// exposes the ARM Linux build string, Safari/Firefox on iOS expose the
/// device family.
pub fn navigator_platform_for(platform: &str) -> &'static str {
    match platform {
        "macos" => "MacIntel",
        "linux" => "Linux x86_64",
        "android" => "Linux armv81",
        "ios" => "iPhone",
        _ => "Win32",
    }
}

/// The `Sec-CH-UA-Platform` Client-Hints value for `platform`. Same sharing
/// contract as [`navigator_platform_for`].
pub fn client_hints_platform_for(platform: &str) -> &'static str {
    match platform {
        "macos" => "macOS",
        "linux" => "Linux",
        "android" => "Android",
        "ios" => "iOS",
        _ => "Windows",
    }
}

/// Coherent user-agent strings per OS for the declared browser
/// family/version. Used only when the user explicitly pins an OS: the value
/// is stored on the model so every host (headed or headless) presents the
/// same string deterministically.
///
/// `device_class` selects the mobile/tablet branches: a `mobile` device on
/// `android`/`ios` presents the real handheld UA (with the `Mobile` token),
/// while `tablet` presents the real tablet UA (tablets omit the `Mobile`
/// token, and iPads browse in desktop mode with a Macintosh UA) — mirroring
/// how those devices actually behave.
pub fn os_user_agent(platform: &str, family: &str, version: &str, device_class: &str) -> String {
    let tablet = device_class == DEVICE_TABLET;
    match (family, platform) {
        ("gecko", "android") if tablet => format!(
            "Mozilla/5.0 (Android 14; Tablet; rv:{version}) Gecko/{version} Firefox/{version}"
        ),
        ("gecko", "android") => format!(
            "Mozilla/5.0 (Android 14; Mobile; rv:{version}) Gecko/{version} Firefox/{version}"
        ),
        ("gecko", "ios") if tablet => format!(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) FxiOS/{version} Safari/605.1.15"
        ),
        ("gecko", "ios") => format!(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) FxiOS/{version} Mobile/15E148 Safari/605.1.15"
        ),
        ("gecko", "windows") => format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:{version}) Gecko/20100101 Firefox/{version}"
        ),
        ("gecko", "macos") => format!(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:{version}) Gecko/20100101 Firefox/{version}"
        ),
        ("gecko", _) => format!(
            "Mozilla/5.0 (X11; Linux x86_64; rv:{version}) Gecko/20100101 Firefox/{version}"
        ),
        (_, "android") if tablet => format!(
            "Mozilla/5.0 (Linux; Android 14; Pixel Tablet) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Safari/537.36"
        ),
        (_, "android") => format!(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Mobile Safari/537.36"
        ),
        (_, "ios") if tablet => format!(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/{version} Mobile/15E148 Safari/604.1"
        ),
        (_, "ios") => format!(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/{version} Mobile/15E148 Safari/604.1"
        ),
        (_, "macos") => format!(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Safari/537.36"
        ),
        (_, "linux") => format!(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Safari/537.36"
        ),
        _ => format!(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Safari/537.36"
        ),
    }
}

/// Screen characteristics. `available_*` must never exceed `width`/`height`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayCharacteristics {
    pub width: u32,
    pub height: u32,
    pub available_width: u32,
    pub available_height: u32,
    pub device_pixel_ratio: f64,
    pub color_depth: u8,
}

/// Graphics adapter identity. `None` means "do not spoof": the engine presents
/// its real WebGL vendor/renderer. Set values require engine-level support and
/// are reported as `Unsupported` by stock adapters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsCharacteristics {
    pub webgl_vendor: Option<String>,
    pub webgl_renderer: Option<String>,
}

/// How canvas fingerprinting surface is handled. `Native` leaves the canvas
/// untouched. `SeededNoise` requires an engine that injects deterministic,
/// seed-derived noise (patched runtimes). `Disabled` blanks canvas reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CanvasPolicy {
    #[default]
    Native,
    SeededNoise,
    Disabled,
}

/// Declared font environment. Used for coherence checks and (in patched
/// runtimes) font enumeration control. Stock engines present their real fonts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FontEnvironment {
    pub families: Vec<String>,
}

/// Locale the environment is coherent with. `language` is the primary
/// language tag (e.g. `en-US`); `preferences` is the accepted-languages list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocaleEnvironment {
    pub language: String,
    pub preferences: Vec<String>,
}

/// Hardware posture used for coherence. `memory_class` is coarse
/// (`low`/`medium`/`high`); exact values would overfit and stale quickly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareCharacteristics {
    pub logical_cores: u32,
    pub memory_class: String,
}

/// Media capability posture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaEnvironment {
    pub audio: bool,
    pub video: bool,
}

/// Behavior flags. `navigator_webdriver` is a reserved declaration slot: no
/// stock engine translates it (Stage 30 retired automation disclosure — see
/// ADR-007 amendment — so the generator always stores `false`). A `true`
/// value can still arrive through an explicit Custom update; the audit then
/// reports it `Unsupported` instead of pretending a stock engine discloses.
/// Patched runtimes may consume the slot in the future.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorCharacteristics {
    pub navigator_webdriver: bool,
}

/// Accepts a stored environment for the current schema version.
///
/// Schema v1 (no `target_os`) migrates to v2 with `target_os = "host"`, which
/// preserves the legacy host-mirrored behavior for every existing profile.
/// Unknown versions are rejected so a downgrade can never silently reinterpret
/// identity data.
pub fn migrate(mut model: EnvironmentModel) -> Result<EnvironmentModel, crate::errors::KeresError> {
    match model.schema_version {
        1 => {
            // v1 files predate `target_os` (serde defaults it to "host" on
            // load); normalize defensively so code-built v1 models agree.
            if model.os.target_os.is_empty() {
                model.os.target_os = default_target_os();
            }
        }
        2 => {}
        other => {
            return Err(crate::errors::KeresError::environment_data_corrupted(
                format!("unsupported schema version {other}"),
            ));
        }
    }
    model.schema_version = ENVIRONMENT_SCHEMA_VERSION;
    Ok(model)
}

/// A coherent sample environment for tests across the crate. Compiled only in
/// test builds.
#[cfg(test)]
pub(crate) fn sample_model() -> EnvironmentModel {
    EnvironmentModel {
        schema_version: ENVIRONMENT_SCHEMA_VERSION,
        environment_id: "environment_1".into(),
        seed: "sample-seed".into(),
        generator_version: ENVIRONMENT_GENERATOR_VERSION,
        preset: ProfileEnvironment::Standard,
        browser: BrowserIdentity {
            family: "chromium".into(),
            version: "149.0.0.0".into(),
            user_agent: None,
        },
        os: OperatingSystem {
            target_os: default_target_os(),
            platform: "windows".into(),
            architecture: "x86_64".into(),
            device_class: "desktop".into(),
        },
        display: DisplayCharacteristics {
            width: 1920,
            height: 1080,
            available_width: 1920,
            available_height: 1040,
            device_pixel_ratio: 1.0,
            color_depth: 24,
        },
        graphics: GraphicsCharacteristics {
            webgl_vendor: None,
            webgl_renderer: None,
        },
        canvas: CanvasPolicy::Native,
        fonts: FontEnvironment {
            families: vec!["Arial".into()],
        },
        locale: LocaleEnvironment {
            language: "en-US".into(),
            preferences: vec!["en-US".into(), "en".into()],
        },
        timezone: "America/New_York".into(),
        hardware: HardwareCharacteristics {
            logical_cores: 8,
            memory_class: "high".into(),
        },
        media: MediaEnvironment {
            audio: true,
            video: true,
        },
        behavior: BehaviorCharacteristics {
            navigator_webdriver: false,
        },
        created_at_ms: 1,
        updated_at_ms: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_round_trips_through_json() {
        let model = sample_model();
        let json = serde_json::to_string(&model).unwrap();
        let decoded: EnvironmentModel = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, model);
    }

    #[test]
    fn json_uses_camel_case_keys() {
        let model = sample_model();
        let value = serde_json::to_value(&model).unwrap();
        assert!(value.get("schemaVersion").is_some());
        assert!(value.get("createdAtMs").is_some());
        assert!(value.get("browser").is_some());
        assert!(value["display"].get("devicePixelRatio").is_some());
    }

    #[test]
    fn migrate_accepts_current_version() {
        let model = sample_model();
        assert_eq!(
            migrate(model).unwrap().schema_version,
            ENVIRONMENT_SCHEMA_VERSION
        );
    }

    #[test]
    fn migrate_rejects_unknown_version() {
        let mut model = sample_model();
        model.schema_version = 999;
        assert!(migrate(model).is_err());
    }

    #[test]
    fn canvas_policy_serializes_lowercase() {
        let value = serde_json::to_value(CanvasPolicy::SeededNoise).unwrap();
        assert_eq!(value, "seedednoise");
    }

    #[test]
    fn parse_target_os_accepts_vocabulary_case_insensitively() {
        assert_eq!(parse_target_os("windows").unwrap(), "windows");
        assert_eq!(parse_target_os(" Windows ").unwrap(), "windows");
        assert_eq!(parse_target_os("HOST").unwrap(), "host");
        assert!(parse_target_os("amiga").is_err());
    }

    #[test]
    fn effective_platform_prefers_the_pin() {
        let mut model = sample_model();
        assert_eq!(model.os.target_os, "host");
        assert_eq!(model.os.effective_platform(), "windows");
        model.os.target_os = "linux".into();
        assert_eq!(model.os.effective_platform(), "linux");
    }

    #[test]
    fn migrate_v1_defaults_target_os_to_host() {
        // v1 files predate the field: old JSON without `targetOs` must load
        // and migrate to the host-mirrored default.
        let legacy = serde_json::json!({
            "schemaVersion": 1,
            "environmentId": "environment_1",
            "seed": "s",
            "generatorVersion": 2,
            "preset": "standard",
            "browser": { "family": "chromium", "version": "149.0.0.0", "userAgent": null },
            "os": { "platform": "windows", "architecture": "x86_64", "deviceClass": "desktop" },
            "display": { "width": 1920, "height": 1080, "availableWidth": 1920, "availableHeight": 1040, "devicePixelRatio": 1.0, "colorDepth": 24 },
            "graphics": { "webglVendor": null, "webglRenderer": null },
            "canvas": "native",
            "fonts": { "families": ["Arial"] },
            "locale": { "language": "en-US", "preferences": ["en-US", "en"] },
            "timezone": "America/New_York",
            "hardware": { "logicalCores": 8, "memoryClass": "high" },
            "media": { "audio": true, "video": true },
            "behavior": { "navigatorWebdriver": false },
            "createdAtMs": 1,
            "updatedAtMs": 1
        });
        let model: EnvironmentModel = serde_json::from_value(legacy).unwrap();
        assert_eq!(model.os.target_os, "host");
        let migrated = migrate(model).unwrap();
        assert_eq!(migrated.schema_version, ENVIRONMENT_SCHEMA_VERSION);
        assert_eq!(migrated.os.target_os, "host");
    }

    #[test]
    fn os_user_agent_is_coherent_per_os() {
        let win = os_user_agent("windows", "chromium", "149.0.0.0", "desktop");
        assert!(win.contains("Windows NT") && win.contains("Chrome/149.0.0.0"));
        let lin = os_user_agent("linux", "chromium", "149.0.0.0", "laptop");
        assert!(lin.contains("Linux x86_64"));
        let mac = os_user_agent("macos", "gecko", "153.0.0", "desktop");
        assert!(mac.contains("Macintosh") && mac.contains("Firefox/153.0.0"));
    }

    #[test]
    fn mobile_user_agents_mirror_real_handhelds() {
        // Android handheld: Chrome Mobile token, ARM platform string.
        let android = os_user_agent("android", "chromium", "149.0.0.0", "mobile");
        assert!(android.contains("Android 14"), "unexpected UA: {android}");
        assert!(android.contains("Mobile"), "unexpected UA: {android}");
        assert!(!android.contains("Windows NT"), "unexpected UA: {android}");
        assert_eq!(navigator_platform_for("android"), "Linux armv81");
        assert_eq!(client_hints_platform_for("android"), "Android");
        // iPhone: CriOS token for Chromium-family, FxiOS for Gecko-family.
        let iphone = os_user_agent("ios", "chromium", "149.0.0.0", "mobile");
        assert!(iphone.contains("iPhone") && iphone.contains("CriOS/149.0.0.0"));
        let fxi = os_user_agent("ios", "gecko", "153.0.0", "mobile");
        assert!(fxi.contains("iPhone") && fxi.contains("FxiOS/153.0.0"));
        assert_eq!(navigator_platform_for("ios"), "iPhone");
        assert_eq!(client_hints_platform_for("ios"), "iOS");
        // Gecko Android carries the Firefox Mobile token.
        let fennec = os_user_agent("android", "gecko", "153.0.0", "mobile");
        assert!(fennec.contains("Android 14; Mobile") && fennec.contains("Firefox/153.0.0"));
    }

    #[test]
    fn tablet_user_agents_mirror_real_tablets() {
        // Tablets omit the Mobile token; iPads browse in desktop mode.
        let android_tab = os_user_agent("android", "chromium", "149.0.0.0", "tablet");
        assert!(
            android_tab.contains("Android 14"),
            "unexpected UA: {android_tab}"
        );
        assert!(
            !android_tab.contains("Mobile"),
            "unexpected UA: {android_tab}"
        );
        let ipad = os_user_agent("ios", "chromium", "149.0.0.0", "tablet");
        assert!(ipad.contains("Macintosh") && ipad.contains("CriOS/149.0.0.0"));
    }

    #[test]
    fn parse_device_accepts_vocabulary_case_insensitively() {
        assert_eq!(parse_device("mobile").unwrap(), "mobile");
        assert_eq!(parse_device(" Tablet ").unwrap(), "tablet");
        assert_eq!(parse_device("LAPTOP").unwrap(), "laptop");
        assert_eq!(parse_device("desktop").unwrap(), "desktop");
        assert!(parse_device("watch").is_err());
    }

    #[test]
    fn mobile_platforms_are_android_and_ios() {
        assert!(is_mobile_platform("android"));
        assert!(is_mobile_platform("ios"));
        assert!(!is_mobile_platform("windows"));
        assert!(!is_mobile_platform("host"));
    }
}
