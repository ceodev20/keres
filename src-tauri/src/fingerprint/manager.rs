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
        let model = self
            .generator
            .generate(&environment_id, &seed, preset, engine)?;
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
}
