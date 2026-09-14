//! The authoritative browser-environment data model (Stage 7).
//!
//! `EnvironmentModel` is the single persisted representation of a profile's
//! browser identity. It is engine-neutral: it describes a coherent intended
//! environment, and each engine adapter decides which parts it can honestly
//! represent. The model is stored per-profile at `profiles/<id>/environment.json`
//! and never duplicated in another subsystem.

use serde::{Deserialize, Serialize};

use crate::profile::model::ProfileEnvironment;

pub const ENVIRONMENT_SCHEMA_VERSION: u32 = 1;
pub const ENVIRONMENT_GENERATOR_VERSION: u32 = 2;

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

/// The operating system the environment is coherent with. Mirrors the host
/// platform (an environment never claims a physical OS the engine does not run
/// on) and is refined with a device class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperatingSystem {
    pub platform: String,
    pub architecture: String,
    pub device_class: String,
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

/// Behavior flags. `navigator_webdriver` is `true` only for automation
/// presets, where honest disclosure is expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorCharacteristics {
    pub navigator_webdriver: bool,
}

/// Accepts a stored environment for the current schema version.
///
/// Future schemas add migration functions here. The migration contract mirrors
/// the profile repository: accept `schema_version == 1` today, reject unknown
/// versions so a downgrade can never silently reinterpret identity data.
pub fn migrate(mut model: EnvironmentModel) -> Result<EnvironmentModel, crate::errors::KeresError> {
    match model.schema_version {
        1 => {}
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
}
