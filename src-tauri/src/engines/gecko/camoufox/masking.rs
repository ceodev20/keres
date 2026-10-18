//! Camoufox masking config translation (Stage 7A).
//!
//! Camoufox reads a flat, namespace-keyed JSON document from the `CAMOU_CONFIG`
//! environment variable (see `launcher.rs` for chunking). The document's keys
//! are versioned by Camoufox and are documented at
//! `https://camoufox.com/fingerprint/`.
//!
//! Only fields from the Keres `EnvironmentManifest` that map 1:1 to a Camoufox
//! key are translated. Anything without a coherent equivalent is left to
//! Camoufox's own fingerprint synthesis rather than guessed, so the masking
//! document never contradicts itself (AGENTS.md §23).

use serde_json::{json, Map, Value};

use crate::errors::KeresError;
use crate::fingerprint::manifest::EnvironmentManifest;

/// Builds the compact `CAMOU_CONFIG` JSON document for an environment manifest.
pub fn masking_config(manifest: &EnvironmentManifest) -> Result<String, KeresError> {
    let mut config = Map::new();

    let display = &manifest.display;
    insert(&mut config, "screen.width", json!(display.width));
    insert(&mut config, "screen.height", json!(display.height));
    insert(
        &mut config,
        "screen.availWidth",
        json!(display.available_width),
    );
    insert(
        &mut config,
        "screen.availHeight",
        json!(display.available_height),
    );
    insert(&mut config, "screen.colorDepth", json!(display.color_depth));

    let locale = &manifest.locale;
    let (language, region) = split_language_region(&locale.language);
    insert(&mut config, "navigator.language", json!(locale.language));
    insert(
        &mut config,
        "navigator.languages",
        json!(locale.preferences),
    );
    insert(&mut config, "locale:language", json!(language));
    if let Some(region) = region {
        insert(&mut config, "locale:region", json!(region));
    }
    insert(
        &mut config,
        "locale:all",
        json!(locale.preferences.join(", ")),
    );

    insert(&mut config, "timezone", json!(manifest.timezone));
    insert(
        &mut config,
        "navigator.platform",
        json!(navigator_platform(manifest.os.effective_platform())),
    );
    insert(
        &mut config,
        "navigator.hardwareConcurrency",
        json!(manifest.hardware.logical_cores),
    );
    insert(&mut config, "os", json!(manifest.os.effective_platform()));

    if !manifest.fonts.families.is_empty() {
        insert(&mut config, "fonts", json!(manifest.fonts.families));
    }

    // Media device posture: a `true` flag keeps one device enumerable, `false`
    // removes it. `enabled` is always on so the posture actually applies
    // instead of silently falling back to host devices.
    insert(&mut config, "mediaDevices:enabled", json!(true));
    insert(
        &mut config,
        "mediaDevices:micros",
        json!(if manifest.media.audio { 1 } else { 0 }),
    );
    insert(
        &mut config,
        "mediaDevices:webcams",
        json!(if manifest.media.video { 1 } else { 0 }),
    );

    if let Some(renderer) = &manifest.graphics.webgl_renderer {
        insert(&mut config, "webGl:renderer", json!(renderer));
    }
    if let Some(vendor) = &manifest.graphics.webgl_vendor {
        insert(&mut config, "webGl:vendor", json!(vendor));
    }

    serde_json::to_string(&Value::Object(config)).map_err(|error| {
        KeresError::internal(format!("failed to serialize masking config: {error}"))
    })
}

fn insert(config: &mut Map<String, Value>, key: &str, value: Value) {
    config.insert(key.to_string(), value);
}

/// Splits a language tag into its language and optional region parts.
/// `"en-US"` -> `("en", Some("US"))`; `"en"` -> `("en", None)`.
fn split_language_region(tag: &str) -> (String, Option<String>) {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or(tag).to_string();
    let region = parts
        .next()
        .filter(|part| !part.is_empty())
        .map(String::from);
    (language, region)
}

/// Maps the manifest's effective OS platform to the `navigator.platform`
/// string a real browser of that OS reports. Single vocabulary lives in
/// `fingerprint::model`; this stays as the Camoufox-namespace call site.
fn navigator_platform(platform: &str) -> String {
    crate::fingerprint::model::navigator_platform_for(platform).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::manifest::EnvironmentManifest;
    use crate::fingerprint::model::sample_model;

    fn manifest() -> EnvironmentManifest {
        EnvironmentManifest::from(&sample_model())
    }

    #[test]
    fn config_uses_camoufox_namespace_keys() {
        let config: Value = serde_json::from_str(&masking_config(&manifest()).unwrap()).unwrap();
        assert_eq!(config["screen.width"], 1920);
        assert_eq!(config["screen.height"], 1080);
        assert_eq!(config["screen.availHeight"], 1040);
        assert_eq!(config["screen.colorDepth"], 24);
        assert_eq!(config["navigator.language"], "en-US");
        assert_eq!(config["locale:language"], "en");
        assert_eq!(config["locale:region"], "US");
        assert_eq!(config["locale:all"], "en-US, en");
        assert_eq!(config["timezone"], "America/New_York");
        assert_eq!(config["navigator.platform"], "Win32");
        assert_eq!(config["navigator.hardwareConcurrency"], 8);
        assert_eq!(config["os"], "windows");
        assert_eq!(config["fonts"][0], "Arial");
    }

    #[test]
    fn enabled_media_maps_to_single_devices() {
        let config: Value = serde_json::from_str(&masking_config(&manifest()).unwrap()).unwrap();
        assert_eq!(config["mediaDevices:enabled"], true);
        assert_eq!(config["mediaDevices:micros"], 1);
        assert_eq!(config["mediaDevices:webcams"], 1);
    }

    #[test]
    fn disabled_media_removes_devices() {
        let mut manifest = manifest();
        manifest.media.audio = false;
        manifest.media.video = false;
        let config: Value = serde_json::from_str(&masking_config(&manifest).unwrap()).unwrap();
        assert_eq!(config["mediaDevices:micros"], 0);
        assert_eq!(config["mediaDevices:webcams"], 0);
    }

    #[test]
    fn declared_graphics_are_translated() {
        let mut manifest = manifest();
        manifest.graphics.webgl_vendor = Some("NVIDIA Corporation".into());
        manifest.graphics.webgl_renderer = Some("NVIDIA GeForce GTX 980".into());
        let config: Value = serde_json::from_str(&masking_config(&manifest).unwrap()).unwrap();
        assert_eq!(config["webGl:vendor"], "NVIDIA Corporation");
        assert_eq!(config["webGl:renderer"], "NVIDIA GeForce GTX 980");
    }

    #[test]
    fn empty_graphics_are_omitted() {
        let config: Value = serde_json::from_str(&masking_config(&manifest()).unwrap()).unwrap();
        assert!(config.get("webGl:vendor").is_none());
        assert!(config.get("webGl:renderer").is_none());
    }

    #[test]
    fn split_language_region_handles_tags() {
        assert_eq!(
            split_language_region("en-US"),
            ("en".into(), Some("US".into()))
        );
        assert_eq!(split_language_region("en"), ("en".into(), None));
        assert_eq!(
            split_language_region("zh-CN"),
            ("zh".into(), Some("CN".into()))
        );
    }

    #[test]
    fn navigator_platform_maps_known_platforms() {
        assert_eq!(navigator_platform("windows"), "Win32");
        assert_eq!(navigator_platform("macos"), "MacIntel");
        assert_eq!(navigator_platform("linux"), "Linux x86_64");
    }

    #[test]
    fn pinned_windows_manifest_masks_as_windows_on_any_host() {
        // The VPS case: a Windows-pinned profile translated on a Linux
        // machine must still emit Windows signals. The manifest carries the
        // pin, so translation never consults the host.
        let mut model = sample_model();
        model.os.target_os = "windows".into();
        model.os.platform = "windows".into();
        let manifest = EnvironmentManifest::from(&model);
        let config: Value = serde_json::from_str(&masking_config(&manifest).unwrap()).unwrap();
        assert_eq!(config["os"], "windows");
        assert_eq!(config["navigator.platform"], "Win32");
    }

    #[test]
    fn pinned_linux_manifest_masks_as_linux() {
        let mut model = sample_model();
        model.os.target_os = "linux".into();
        model.os.platform = "linux".into();
        let manifest = EnvironmentManifest::from(&model);
        let config: Value = serde_json::from_str(&masking_config(&manifest).unwrap()).unwrap();
        assert_eq!(config["os"], "linux");
        assert_eq!(config["navigator.platform"], "Linux x86_64");
    }
}
