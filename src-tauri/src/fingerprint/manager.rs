//! Environment lifecycle orchestration (Stage 7).
//!
//! `EnvironmentManager` owns:
//!
//! - generation (deterministic, seeded, preset-driven)
//! - persistence (per-profile, atomic)
//! - mutation (explicit, refused while a runtime is active)
//! - validation and audit (honest capability reporting)
//! - the manifest contract handed to engine adapters
//!
//! The profile layer holds the single `EnvironmentManager`; the runtime and
//! engine layers only ever see the immutable manifest.

use std::sync::{Arc, Mutex};

use serde::Deserialize;

use crate::errors::KeresError;
use crate::fingerprint::audit::{build_audit, EnvironmentAudit};
use crate::fingerprint::generator::EnvironmentGenerator;
use crate::fingerprint::history::{EnvironmentEventKind, EnvironmentHistory};
use crate::fingerprint::manifest::{EnvironmentDescriptor, EnvironmentManifest};
use crate::fingerprint::model::now_millis;
use crate::fingerprint::model::{CanvasPolicy, EnvironmentModel};
use crate::fingerprint::repository::EnvironmentRepository;
use crate::fingerprint::seed::generate_seed;
use crate::fingerprint::validator::{validate, ValidationReport};
use crate::profile::model::{ProfileEngine, ProfileEnvironment};
use crate::runtime::model::Engine;

/// `DisplayUpdate` describes which screen values the caller wants to change.
/// Absent fields keep their current values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisplayUpdate {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub device_pixel_ratio: Option<f64>,
}

/// A validated, partial mutation of a stored environment. Absent fields keep
/// their current values; every resulting environment is re-validated before it
/// is persisted.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentUpdateRequest {
    pub locale_language: Option<String>,
    pub locale_preferences: Option<Vec<String>>,
    pub timezone: Option<String>,
    pub display: Option<DisplayUpdate>,
    pub canvas: Option<CanvasPolicy>,
    pub navigator_webdriver: Option<bool>,
}

fn apply_update(model: &mut EnvironmentModel, request: &EnvironmentUpdateRequest) {
    if let Some(language) = &request.locale_language {
        model.locale.language = language.clone();
    }
    if let Some(preferences) = &request.locale_preferences {
        model.locale.preferences = preferences.clone();
    }
    if let Some(timezone) = &request.timezone {
        model.timezone = timezone.clone();
    }
    if let Some(display) = &request.display {
        if let Some(width) = display.width {
            model.display.width = width;
            model.display.available_width = width;
        }
        if let Some(height) = display.height {
            model.display.height = height;
            model.display.available_height = height.saturating_sub(40);
        }
        if let Some(dpr) = display.device_pixel_ratio {
            model.display.device_pixel_ratio = dpr;
        }
    }
    if let Some(canvas) = request.canvas {
        model.canvas = canvas;
    }
    if let Some(webdriver) = request.navigator_webdriver {
        model.behavior.navigator_webdriver = webdriver;
    }
    model.updated_at_ms = now_millis();
}

pub struct EnvironmentManager {
    repository: EnvironmentRepository,
    generator: EnvironmentGenerator,
    active: Box<dyn Fn(&str) -> bool + Send + Sync>,
    history: Arc<Mutex<EnvironmentHistory>>,
}

impl EnvironmentManager {
    pub fn new(
        repository: EnvironmentRepository,
        active: Box<dyn Fn(&str) -> bool + Send + Sync>,
    ) -> Self {
        Self {
            repository,
            generator: EnvironmentGenerator::new(),
            active,
            history: Arc::new(Mutex::new(EnvironmentHistory::default())),
        }
    }

    fn record(&self, profile_id: &str, kind: EnvironmentEventKind, detail: Option<String>) {
        if let Ok(mut history) = self.history.lock() {
            history.record(profile_id, kind, now_millis(), detail);
        }
    }

    fn ensure_unlocked(&self, profile_id: &str) -> Result<(), KeresError> {
        if (self.active)(profile_id) {
            return Err(KeresError::environment_locked(profile_id));
        }
        Ok(())
    }

    /// Generates a brand-new environment for a profile and persists it.
    pub fn generate(
        &self,
        profile_id: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        let seed = generate_seed();
        let environment_id = crate::runtime::id::next_environment_id();
        let model = self
            .generator
            .generate(&environment_id, &seed, preset, engine)?;
        self.validate_persist(profile_id, &model)?;
        self.record(
            profile_id,
            EnvironmentEventKind::Created,
            Some(format!("preset {preset}")),
        );
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Generates with an explicit OS choice AND an explicit device choice
    /// (`--device mobile`, `Device` in creation UI). `None` device keeps the
    /// legacy seed-drawn desktop/laptop class. Used by profile creation.
    pub fn generate_with_os_and_device(
        &self,
        profile_id: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
        target_os: Option<&str>,
        device: Option<&str>,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        let seed = generate_seed();
        let environment_id = crate::runtime::id::next_environment_id();
        let model = self.generator.generate_with_os_and_device(
            &environment_id,
            &seed,
            preset,
            engine,
            target_os,
            device,
        )?;
        self.validate_persist(profile_id, &model)?;
        self.record(
            profile_id,
            EnvironmentEventKind::Created,
            Some(format!(
                "preset {preset} os {} device {}",
                model.os.target_os, model.os.device_class
            )),
        );
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Changes a stopped profile's pinned OS (`Appears as`). Explicit and
    /// refused while the profile has an active runtime: identity must never
    /// mutate underneath a running browser. Regenerates OS-derived values
    /// (platform, fonts, user agent) from the stored seed so the pin stays
    /// deterministic; the device class is preserved, every other value too.
    ///
    /// The pin must stay coherent with the profile's device class: a mobile
    /// OS pin on a desktop device (or vice versa) is refused with a message
    /// that names the required order — change the device first, then the OS.
    /// `engine` is the profile's real engine (not the stored family, which
    /// cannot distinguish Camoufox from stock Gecko) so the Camoufox mobile
    /// refusal applies here exactly as at creation.
    pub fn set_appearance(
        &self,
        profile_id: &str,
        target_os: &str,
        engine: ProfileEngine,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        use crate::fingerprint::model::{
            is_mobile_platform, parse_target_os, DEVICE_MOBILE, DEVICE_TABLET, TARGET_OS_HOST,
        };
        self.ensure_unlocked(profile_id)?;
        let pinned =
            parse_target_os(target_os).map_err(KeresError::environment_generation_failed)?;
        let mut model = self.repository.load(profile_id)?;
        if pinned == model.os.target_os {
            return Ok(EnvironmentDescriptor::from_model(profile_id, &model));
        }
        let pin_is_mobile = is_mobile_platform(&pinned);
        let device_is_handheld =
            model.os.device_class == DEVICE_MOBILE || model.os.device_class == DEVICE_TABLET;
        if pin_is_mobile && !device_is_handheld {
            return Err(KeresError::environment_generation_failed(format!(
                "OS pin `{pinned}` needs device `mobile` or `tablet`; change the device first, then pin the OS"
            )));
        }
        if !pin_is_mobile
            && pinned != TARGET_OS_HOST
            && model.os.device_class == DEVICE_MOBILE
        {
            return Err(KeresError::environment_generation_failed(format!(
                "device `mobile` needs a mobile OS pin (`android`|`ios`); change the device to `tablet` or `desktop` first, then pin `{pinned}`"
            )));
        }
        let previous = model.os.target_os.clone();
        // Re-derive OS-coherent values from the stored seed: same seed +
        // same choice = same environment on any machine. The current device
        // class is preserved so pinning an OS never silently re-rolls a
        // tablet/mobile screen back to a desktop draw.
        let device = model.os.device_class.clone();
        let fresh = self.generator.generate_with_os_and_device(
            &model.environment_id,
            &model.seed,
            model.preset,
            engine,
            Some(&pinned),
            Some(&device),
        )?;
        model.os = fresh.os;
        model.browser.user_agent = fresh.browser.user_agent;
        model.fonts = fresh.fonts;
        if pinned == TARGET_OS_HOST {
            // Unpinning restores the machine mirror for platform only; the
            // rest of the identity (seed, locale, display) is untouched.
            model.os.platform = crate::platform::os().to_string();
        }
        self.validate_persist(profile_id, &model)?;
        self.record(
            profile_id,
            EnvironmentEventKind::Updated,
            Some(format!("appearance {previous} -> {pinned}")),
        );
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Changes a stopped profile's device class (`Device`). Explicit and
    /// refused while the profile has an active runtime, like `set_appearance`.
    /// Re-derives the display rows and the user agent from the stored seed so
    /// the same seed + same device always yields the same screen; every other
    /// value is preserved.
    ///
    /// The device must stay coherent with the pinned OS: `mobile` on a
    /// desktop OS pin (or a desktop device on a mobile pin) is refused — pin
    /// the OS first, then change the device. `engine` is the profile's real
    /// engine so the Camoufox mobile refusal applies here as at creation.
    pub fn set_device(
        &self,
        profile_id: &str,
        device: &str,
        engine: ProfileEngine,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        use crate::fingerprint::model::{
            is_mobile_platform, parse_device, DEVICE_MOBILE, DEVICE_TABLET,
        };
        self.ensure_unlocked(profile_id)?;
        let picked =
            parse_device(device).map_err(KeresError::environment_generation_failed)?;
        let mut model = self.repository.load(profile_id)?;
        if picked == model.os.device_class {
            return Ok(EnvironmentDescriptor::from_model(profile_id, &model));
        }
        let effective = model.os.effective_platform().to_string();
        let mobile_platform = is_mobile_platform(&effective);
        let picked_handheld = picked == DEVICE_MOBILE || picked == DEVICE_TABLET;
        if picked == DEVICE_MOBILE && !mobile_platform {
            return Err(KeresError::environment_generation_failed(format!(
                "device `mobile` needs a mobile OS pin (`android`|`ios`); pin the OS first, then change the device"
            )));
        }
        if mobile_platform && !picked_handheld {
            return Err(KeresError::environment_generation_failed(format!(
                "OS pin `{effective}` needs device `mobile` or `tablet`; change the device to one of those instead of `{picked}`"
            )));
        }
        let previous = model.os.device_class.clone();
        // Re-derive device-coherent values from the stored seed.
        let fresh = self.generator.generate_with_os_and_device(
            &model.environment_id,
            &model.seed,
            model.preset,
            engine,
            Some(&model.os.target_os),
            Some(&picked),
        )?;
        model.os.device_class = fresh.os.device_class;
        model.display = fresh.display;
        model.browser.user_agent = fresh.browser.user_agent;
        self.validate_persist(profile_id, &model)?;
        self.record(
            profile_id,
            EnvironmentEventKind::Updated,
            Some(format!("device {previous} -> {picked}")),
        );
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Regenerates a profile's environment from a fresh seed. Explicit, refused
    /// while the profile has an active runtime.
    pub fn regenerate(
        &self,
        profile_id: &str,
        engine: ProfileEngine,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        self.ensure_unlocked(profile_id)?;
        let previous = self.repository.load(profile_id)?;
        let preset = previous.preset;
        let seed = generate_seed();
        let environment_id = crate::runtime::id::next_environment_id();
        // Regeneration keeps the pinned OS and the device class: a fresh
        // seed must never silently unpin a Windows-appearing profile back to
        // the host, nor re-roll a mobile screen back to a desktop draw.
        let model = self.generator.generate_with_os_and_device(
            &environment_id,
            &seed,
            preset,
            engine,
            Some(&previous.os.target_os),
            Some(&previous.os.device_class),
        )?;
        self.validate_persist(profile_id, &model)?;
        self.record(profile_id, EnvironmentEventKind::Regenerated, None);
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Applies a validated, partial mutation to a stored environment.
    pub fn update(
        &self,
        profile_id: &str,
        request: &EnvironmentUpdateRequest,
    ) -> Result<EnvironmentDescriptor, KeresError> {
        self.ensure_unlocked(profile_id)?;
        let mut model = self.repository.load(profile_id)?;
        apply_update(&mut model, request);
        self.validate_persist(profile_id, &model)?;
        self.record(profile_id, EnvironmentEventKind::Updated, None);
        Ok(EnvironmentDescriptor::from_model(profile_id, &model))
    }

    /// Validates and persists a model. Errors reject the write.
    fn validate_persist(
        &self,
        profile_id: &str,
        model: &EnvironmentModel,
    ) -> Result<(), KeresError> {
        let report = validate(model);
        if !report.valid {
            let messages: Vec<String> = report
                .errors()
                .map(|issue| format!("{}: {}", issue.code, issue.message))
                .collect();
            return Err(KeresError::environment_invalid(messages.join("; ")));
        }
        for issue in report.warnings() {
            log::warn!("environment warning {}: {}", issue.code, issue.message);
        }
        self.repository
            .save(profile_id, model)
            .map_err(|error| error.with_context(format!("profile {profile_id}")))
    }

    /// The stored environment model (used internally and by the launch path).
    pub fn get_model(&self, profile_id: &str) -> Result<EnvironmentModel, KeresError> {
        self.repository.load(profile_id)
    }

    /// IPC-safe descriptor of a profile's environment.
    pub fn get(&self, profile_id: &str) -> Result<EnvironmentDescriptor, KeresError> {
        Ok(EnvironmentDescriptor::from_model(
            profile_id,
            &self.get_model(profile_id)?,
        ))
    }

    /// The engine contract carried into the runtime at launch.
    pub fn manifest(&self, profile_id: &str) -> Result<EnvironmentManifest, KeresError> {
        Ok(EnvironmentManifest::from(&self.get_model(profile_id)?))
    }

    /// The engine contract for a launch, generating one on demand for profiles
    /// created before Stage 7. Identity is never silently changed: a profile
    /// that has no environment has no identity to preserve, so generating one
    /// is the documented migration path rather than a mutation.
    pub fn manifest_for_launch(
        &self,
        profile_id: &str,
        preset: ProfileEnvironment,
        engine: ProfileEngine,
    ) -> Result<EnvironmentManifest, KeresError> {
        match self.manifest(profile_id) {
            Ok(manifest) => Ok(manifest),
            Err(error) if error.code == "ENVIRONMENT_NOT_FOUND" => {
                log::info!("profile {profile_id} has no environment; generating one for launch");
                self.generate(profile_id, preset, engine)?;
                self.manifest(profile_id)
            }
            Err(error) => Err(error),
        }
    }

    /// Validates the stored environment. Diagnostic counterpart to
    /// `validate_model`; not yet wired to IPC (the command validates arbitrary
    /// models), so it is currently exercised by the manager tests.
    #[allow(dead_code)]
    pub fn validate_stored(&self, profile_id: &str) -> Result<ValidationReport, KeresError> {
        Ok(validate(&self.get_model(profile_id)?))
    }

    /// Validates an arbitrary environment model without touching storage.
    pub fn validate_model(&self, model: &EnvironmentModel) -> ValidationReport {
        validate(model)
    }

    /// Audits the stored environment against the resolved engine.
    pub fn audit(
        &self,
        profile_id: &str,
        engine: Option<Engine>,
    ) -> Result<EnvironmentAudit, KeresError> {
        Ok(build_audit(
            profile_id,
            &self.get_model(profile_id)?,
            engine,
        ))
    }

    /// Removes in-memory history when a profile is deleted. The environment
    /// file itself lives inside the profile directory and is removed with it.
    pub fn delete(&self, profile_id: &str) {
        if let Ok(mut history) = self.history.lock() {
            history.clear_profile(profile_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::model::ProfileEnvironment;

    fn test_manager() -> (EnvironmentManager, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        let repository = EnvironmentRepository::new(temp.path().join("profiles"));
        let manager = EnvironmentManager::new(repository, Box::new(|_| false));
        (manager, temp)
    }

    fn locked_manager() -> EnvironmentManager {
        let temp = tempfile::tempdir().unwrap();
        let repository = EnvironmentRepository::new(temp.path().join("profiles"));
        EnvironmentManager::new(repository, Box::new(|_| true))
    }

    #[test]
    fn generate_persists_and_returns_descriptor() {
        let (manager, _temp) = test_manager();
        let descriptor = manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        assert_eq!(descriptor.profile_id, "profile_1");
        assert!(descriptor.environment_id.starts_with("environment_"));
        assert_eq!(manager.get("profile_1").unwrap(), descriptor);
    }

    #[test]
    fn regeneration_produces_a_new_identity() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let first = manager.get_model("profile_1").unwrap();
        let second_descriptor = manager
            .regenerate("profile_1", ProfileEngine::Automatic)
            .unwrap();
        let second = manager.get_model("profile_1").unwrap();
        assert_ne!(first.environment_id, second.environment_id);
        assert_ne!(first.seed, second.seed);
        assert_eq!(second_descriptor.profile_id, "profile_1");
    }

    #[test]
    fn regenerate_is_refused_while_active() {
        let manager = locked_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let error = manager
            .regenerate("profile_1", ProfileEngine::Automatic)
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_LOCKED");
    }

    #[test]
    fn update_is_refused_while_active() {
        let manager = locked_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let error = manager
            .update("profile_1", &EnvironmentUpdateRequest::default())
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_LOCKED");
    }

    #[test]
    fn update_changes_only_requested_fields() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let request = EnvironmentUpdateRequest {
            timezone: Some("Europe/Berlin".into()),
            locale_language: Some("de-DE".into()),
            locale_preferences: Some(vec!["de-DE".into(), "de".into(), "en".into()]),
            ..EnvironmentUpdateRequest::default()
        };
        let descriptor = manager.update("profile_1", &request).unwrap();
        assert_eq!(descriptor.timezone, "Europe/Berlin");
        assert_eq!(descriptor.locale.language, "de-DE");
        assert_eq!(descriptor.locale.preferences.len(), 3);
        assert!(descriptor.updated_at_ms >= descriptor.created_at_ms);
    }

    #[test]
    fn update_rejects_invalid_values() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let request = EnvironmentUpdateRequest {
            locale_language: Some("nonsense".into()),
            ..EnvironmentUpdateRequest::default()
        };
        let error = manager.update("profile_1", &request).unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_INVALID");
    }

    #[test]
    fn display_update_recomputes_available_area() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let request = EnvironmentUpdateRequest {
            display: Some(DisplayUpdate {
                width: Some(2560),
                height: Some(1440),
                ..DisplayUpdate::default()
            }),
            ..EnvironmentUpdateRequest::default()
        };
        let descriptor = manager.update("profile_1", &request).unwrap();
        assert_eq!(descriptor.display.width, 2560);
        assert_eq!(descriptor.display.available_width, 2560);
        assert_eq!(descriptor.display.available_height, 1440 - 40);
    }

    #[test]
    fn manifest_is_available_for_launch() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Private,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let manifest = manager.manifest("profile_1").unwrap();
        assert_eq!(manifest.preset, ProfileEnvironment::Private);
        assert!(manifest.to_json().is_ok());
    }

    #[test]
    fn audit_uses_resolved_engine() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let audit = manager.audit("profile_1", Some(Engine::Chromium)).unwrap();
        assert_eq!(audit.profile_id, "profile_1");
        assert!(!audit.checks.is_empty());
    }

    #[test]
    fn missing_environment_is_not_found() {
        let (manager, _temp) = test_manager();
        assert_eq!(
            manager.get("profile_nope").unwrap_err().code,
            "ENVIRONMENT_NOT_FOUND"
        );
    }

    #[test]
    fn delete_clears_in_memory_history() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        manager.delete("profile_1");
    }

    #[test]
    fn generate_with_device_pins_handheld_screen() {
        let (manager, _temp) = test_manager();
        let descriptor = manager
            .generate_with_os_and_device(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("android"),
                Some("mobile"),
            )
            .unwrap();
        assert_eq!(descriptor.os.device_class, "mobile");
        assert_eq!(descriptor.os.target_os, "android");
        assert!(descriptor.display.width <= 428);
    }

    #[test]
    fn regenerate_preserves_device_and_os_pin() {
        let (manager, _temp) = test_manager();
        manager
            .generate_with_os_and_device(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("android"),
                Some("mobile"),
            )
            .unwrap();
        let descriptor = manager
            .regenerate("profile_1", ProfileEngine::Chromium)
            .unwrap();
        assert_eq!(descriptor.os.device_class, "mobile");
        assert_eq!(descriptor.os.target_os, "android");
    }

    #[test]
    fn set_device_rerolls_screen_from_stored_seed() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let descriptor = manager
            .set_device("profile_1", "tablet", ProfileEngine::Automatic)
            .unwrap();
        assert_eq!(descriptor.os.device_class, "tablet");
        assert!(descriptor.display.width <= 1024);
        // Idempotent: same choice returns the stored descriptor unchanged.
        let again = manager
            .set_device("profile_1", "tablet", ProfileEngine::Automatic)
            .unwrap();
        assert_eq!(again, descriptor);
    }

    #[test]
    fn set_device_mobile_on_desktop_os_is_refused() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let error = manager
            .set_device("profile_1", "mobile", ProfileEngine::Automatic)
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn set_appearance_android_on_desktop_device_is_refused() {
        let (manager, _temp) = test_manager();
        manager
            .generate(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Automatic,
            )
            .unwrap();
        let error = manager
            .set_appearance("profile_1", "android", ProfileEngine::Automatic)
            .unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
    }

    #[test]
    fn set_appearance_preserves_tablet_device() {
        let (manager, _temp) = test_manager();
        manager
            .generate_with_os_and_device(
                "profile_1",
                ProfileEnvironment::Standard,
                ProfileEngine::Chromium,
                Some("windows"),
                Some("tablet"),
            )
            .unwrap();
        // windows -> linux keeps the tablet screen (Surface-style coherence).
        let descriptor = manager
            .set_appearance("profile_1", "linux", ProfileEngine::Chromium)
            .unwrap();
        assert_eq!(descriptor.os.target_os, "linux");
        assert_eq!(descriptor.os.device_class, "tablet");
    }
}
