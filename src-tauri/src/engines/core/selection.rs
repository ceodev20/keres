//! Engine selection (Stage 6 §6).
//!
//! Resolves a profile's engine preference to a concrete engine. Explicit
//! preferences are honored — Keres never silently switches an engine a user
//! chose. `Automatic` picks the best compatible, available engine following a
//! documented preference order (Chromium, then Gecko).
//!
//! Selection is a pure decision over the registry; it performs no I/O beyond
//! what the registry's managers already report.

use std::sync::Arc;

use crate::engines::core::compatibility::CompatibilityManager;
use crate::engines::core::registry::EngineRegistry;
use crate::errors::KeresError;
use crate::profile::model::ProfileEngine;
use crate::runtime::model::Engine;

/// Engine-selection contract used by the Profile layer.
pub trait EngineSelector: Send + Sync {
    /// Resolves a profile engine preference to a concrete engine.
    fn resolve(&self, preference: ProfileEngine) -> Result<Engine, KeresError>;

    /// Verifies a resolved engine can actually launch: its runtime must be
    /// resolvable and compatible. Called before startup so an incompatible
    /// runtime is never launched.
    fn ensure_launchable(&self, engine: Engine) -> Result<(), KeresError>;
}

/// The production selector, backed by the engine registry.
pub struct RegistrySelector {
    registry: Arc<EngineRegistry>,
}

impl RegistrySelector {
    pub fn new(registry: Arc<EngineRegistry>) -> Self {
        Self { registry }
    }
}

impl EngineSelector for RegistrySelector {
    fn resolve(&self, preference: ProfileEngine) -> Result<Engine, KeresError> {
        match preference {
            ProfileEngine::Chromium => Ok(Engine::Chromium),
            ProfileEngine::Gecko => Ok(Engine::Gecko),
            ProfileEngine::Camoufox => Ok(Engine::Camoufox),
            ProfileEngine::Automatic => {
                // Preference order for automatic selection. Only compatible,
                // currently resolvable engines are considered; the first match
                // wins, so users do not have to know what is installed.
                for engine in [Engine::Chromium, Engine::Gecko] {
                    if self.registry.is_usable(engine) {
                        return Ok(engine);
                    }
                }
                Err(KeresError::engine_runtime_unavailable(
                    "automatic engine selection found no compatible runtime; \
                     install a browser runtime or choose an engine explicitly",
                ))
            }
        }
    }

    fn ensure_launchable(&self, engine: Engine) -> Result<(), KeresError> {
        let entry = self
            .registry
            .get(engine)
            .ok_or_else(|| KeresError::engine_provider_not_found(engine))?;
        let status = entry.manager.status();
        let report = CompatibilityManager::evaluate(engine, status.version.as_deref());
        CompatibilityManager::ensure_compatible(&report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::core::registry::EngineRegistry;

    fn selector() -> RegistrySelector {
        RegistrySelector::new(Arc::new(EngineRegistry::new(
            std::env::temp_dir().join("keres_test_engine_selection"),
        )))
    }

    #[test]
    fn explicit_engines_resolve_directly() {
        let selector = selector();
        assert_eq!(
            selector.resolve(ProfileEngine::Chromium).unwrap(),
            Engine::Chromium
        );
        assert_eq!(
            selector.resolve(ProfileEngine::Gecko).unwrap(),
            Engine::Gecko
        );
        assert_eq!(
            selector.resolve(ProfileEngine::Camoufox).unwrap(),
            Engine::Camoufox
        );
    }

    #[test]
    fn automatic_never_picks_an_unavailable_engine() {
        // Hermetic: nothing is resolvable, so automatic must fail with a
        // structured error rather than guess.
        let _chromium = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let _gecko = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let selector = selector();
        let error = selector.resolve(ProfileEngine::Automatic).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
    }

    #[test]
    fn explicit_engine_is_not_switched() {
        let selector = selector();
        let engine = selector.resolve(ProfileEngine::Gecko).unwrap();
        assert_eq!(engine, Engine::Gecko);
    }

    #[test]
    fn ensure_launchable_rejects_unresolvable_engines() {
        let _chromium = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let _gecko = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let selector = selector();
        let error = selector.ensure_launchable(Engine::Chromium).unwrap_err();
        assert_eq!(error.code, "ENGINE_INCOMPATIBLE");
    }
}
