//! The environment manifest — the engine contract (Stage 7).
//!
//! `EnvironmentManifest` is a read-only, engine-consumable projection of
//! `EnvironmentModel`. It is what travels inside `RuntimeConfig` and what the
//! engine adapters translate into launch arguments / profile preferences. It
//! excludes nothing the engines need, but deliberately carries only the values
//! that are safe to pass outside the profile layer.
//!
//! A patched runtime (Camoufox-style) can consume the same manifest, so the
//! engine contract stays engine-neutral even when the runtime is not.

use serde::{Deserialize, Serialize};

use crate::fingerprint::model::{
    BehaviorCharacteristics, BrowserIdentity, CanvasPolicy, DisplayCharacteristics,
    EnvironmentModel, FontEnvironment, GraphicsCharacteristics, HardwareCharacteristics,
    LocaleEnvironment, MediaEnvironment, OperatingSystem,
};
use crate::profile::model::ProfileEnvironment;

/// The serialized contract handed to engine adapters at launch. Versioned so a
/// patched runtime can detect (and reject) contracts it does not understand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentManifest {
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
}

impl From<&EnvironmentModel> for EnvironmentManifest {
    fn from(model: &EnvironmentModel) -> Self {
        Self {
            schema_version: model.schema_version,
            environment_id: model.environment_id.clone(),
            seed: model.seed.clone(),
            generator_version: model.generator_version,
            preset: model.preset,
            browser: model.browser.clone(),
            os: model.os.clone(),
            display: model.display,
            graphics: model.graphics.clone(),
            canvas: model.canvas,
            fonts: model.fonts.clone(),
            locale: model.locale.clone(),
            timezone: model.timezone.clone(),
            hardware: model.hardware.clone(),
            media: model.media,
            behavior: model.behavior,
        }
    }
}

impl EnvironmentManifest {
    /// Serializes the manifest as the compact JSON contract for patched
    /// runtimes (the MaskConfig-style payload). Not yet consumed by a launched
    /// process (stock engines translate the typed struct); it is the contract a
    /// Camoufox-style runtime will receive (see `ADR-006`).
    #[allow(dead_code)]
    pub fn to_json(&self) -> Result<String, crate::errors::KeresError> {
        serde_json::to_string(self).map_err(|error| {
            crate::errors::KeresError::internal(format!(
                "failed to serialize environment manifest: {error}"
            ))
        })
    }
}

/// A compact, IPC-safe view of a profile's environment for the frontend. Does
/// not include the seed: identity data should not be shipped to the UI
/// wholesale.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDescriptor {
    pub profile_id: String,
    pub environment_id: String,
    pub preset: ProfileEnvironment,
    pub generator_version: u32,
    pub browser: BrowserIdentity,
    pub os: OperatingSystem,
    pub display: DisplayCharacteristics,
    pub locale: LocaleEnvironment,
    pub timezone: String,
    pub hardware: HardwareCharacteristics,
    pub media: MediaEnvironment,
    pub canvas: CanvasPolicy,
    pub behavior: BehaviorCharacteristics,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl EnvironmentDescriptor {
    pub fn from_model(profile_id: &str, model: &EnvironmentModel) -> Self {
        Self {
            profile_id: profile_id.to_string(),
            environment_id: model.environment_id.clone(),
            preset: model.preset,
            generator_version: model.generator_version,
            browser: model.browser.clone(),
            os: model.os.clone(),
            display: model.display,
            locale: model.locale.clone(),
            timezone: model.timezone.clone(),
            hardware: model.hardware.clone(),
            media: model.media,
            canvas: model.canvas,
            behavior: model.behavior,
            created_at_ms: model.created_at_ms,
            updated_at_ms: model.updated_at_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::model::{
        sample_model, ENVIRONMENT_GENERATOR_VERSION, ENVIRONMENT_SCHEMA_VERSION,
    };

    #[test]
    fn manifest_round_trips_through_json() {
        let manifest = EnvironmentManifest::from(&sample_model());
        let json = manifest.to_json().unwrap();
        let decoded: EnvironmentManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, manifest);
    }

    #[test]
    fn manifest_is_stamped_with_versions() {
        let manifest = EnvironmentManifest::from(&sample_model());
        assert_eq!(manifest.schema_version, ENVIRONMENT_SCHEMA_VERSION);
        assert_eq!(manifest.generator_version, ENVIRONMENT_GENERATOR_VERSION);
    }

    #[test]
    fn descriptor_excludes_seed() {
        let descriptor = EnvironmentDescriptor::from_model("profile_1", &sample_model());
        let json = serde_json::to_value(&descriptor).unwrap();
        assert!(json.get("seed").is_none());
        assert_eq!(json["profileId"], "profile_1");
        assert_eq!(json["environmentId"], "environment_1");
    }
}
