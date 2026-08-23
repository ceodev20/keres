//! Deterministic test-profile factory (vision §51).
//!
//! Lab profiles are built through the *production* generator with fixed
//! seeds, so a matrix cell always measures the same declared identity and any
//! behavior change across runs is a real regression — never a re-rolled
//! identity. Timestamps are pinned to zero for byte-stable serialization.

use crate::fingerprint::generator::EnvironmentGenerator;
use crate::fingerprint::manifest::EnvironmentManifest;
use crate::fingerprint::model::EnvironmentModel;
use crate::profile::model::{ProfileEngine, ProfileEnvironment};
use crate::runtime::model::Engine;

/// Builds the deterministic environment model for one matrix cell.
///
/// The lab always uses the `Standard` preset: no RFP prefs on stock Gecko, no
/// automation disclosure flags, native canvas. Identity masking conformance is
/// measured against exactly what each engine's capability matrix claims for
/// this preset.
pub fn test_model(profile_engine: ProfileEngine, seed: &str) -> EnvironmentModel {
    let environment_id = format!("lab_{}", seed);
    let mut model = EnvironmentGenerator::new()
        .generate(
            &environment_id,
            seed,
            ProfileEnvironment::Standard,
            profile_engine,
        )
        // The generator's Result is a forward contract for patched-runtime
        // restrictions; Standard/Gecko-family generation is representable.
        .expect("lab profile generation is representable");
    model.created_at_ms = 0;
    model.updated_at_ms = 0;
    model
}

/// The launch manifest for one matrix cell.
pub fn test_manifest(engine: Engine, seed: &str) -> EnvironmentManifest {
    EnvironmentManifest::from(&test_model(
        match engine {
            Engine::Chromium => ProfileEngine::Chromium,
            Engine::Gecko => ProfileEngine::Gecko,
            Engine::Camoufox => ProfileEngine::Camoufox,
        },
        seed,
    ))
}

/// Declares a graphics adapter on the manifest (vendor + renderer).
///
/// Stock Chromium/Gecko cannot honor declared WebGL identities (their
/// capability matrices report `Unsupported`), so declaring values there is
/// measured as recorded-only. Camoufox masks WebGL at the C++ layer, so its
/// conformance suite hard-asserts the observed UNMASKED renderer/vendor equal
/// these values — which is why the live runner declares them on every cell.
pub fn with_declared_graphics(mut manifest: EnvironmentManifest) -> EnvironmentManifest {
    manifest.graphics.webgl_vendor = Some("Google Inc. (Intel)".to_string());
    manifest.graphics.webgl_renderer = Some(
        "ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)".to_string(),
    );
    manifest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_and_engine_is_deterministic() {
        let a = test_manifest(Engine::Camoufox, "keres-lab-01");
        let b = test_manifest(Engine::Camoufox, "keres-lab-01");
        assert_eq!(a, b);
    }

    #[test]
    fn camoufox_declares_gecko_family_identity() {
        let manifest = test_manifest(Engine::Camoufox, "s");
        assert_eq!(manifest.browser.family, "gecko");
        assert_eq!(manifest.environment_id, "lab_s");
    }

    #[test]
    fn engines_map_to_their_profile_variants() {
        let chromium = test_manifest(Engine::Chromium, "s");
        assert_eq!(chromium.browser.family, "chromium");
        let gecko = test_manifest(Engine::Gecko, "s");
        assert_eq!(gecko.browser.family, "gecko");
    }

    #[test]
    fn standard_preset_discloses_nothing_and_keeps_native_canvas() {
        let manifest = test_manifest(Engine::Chromium, "s");
        assert!(!manifest.behavior.navigator_webdriver);
        assert_eq!(
            manifest.canvas,
            crate::fingerprint::model::CanvasPolicy::Native
        );
        assert_eq!(manifest.preset, ProfileEnvironment::Standard);
    }

    #[test]
    fn declared_graphics_fill_vendor_and_renderer() {
        let manifest = with_declared_graphics(test_manifest(Engine::Camoufox, "s"));
        assert_eq!(
            manifest.graphics.webgl_vendor.as_deref(),
            Some("Google Inc. (Intel)")
        );
        assert!(manifest
            .graphics
            .webgl_renderer
            .as_deref()
            .unwrap()
            .starts_with("ANGLE (Intel"));
    }

    #[test]
    fn manifests_serialize_stably_for_baselines() {
        let a = serde_json::to_string(&with_declared_graphics(test_manifest(
            Engine::Gecko,
            "keres-lab-01",
        )))
        .unwrap();
        let b = serde_json::to_string(&with_declared_graphics(test_manifest(
            Engine::Gecko,
            "keres-lab-01",
        )))
        .unwrap();
        assert_eq!(a, b);
    }
}
