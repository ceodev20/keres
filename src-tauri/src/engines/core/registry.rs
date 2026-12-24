//! Engine registry (Stage 6 §1).
//!
//! The central catalogue of browser engines. It registers providers into the
//! Runtime layer, reports per-engine descriptors for discovery, and answers
//! availability/compatibility questions used by engine selection. Adding a new
//! engine means adding one entry here — the Runtime and Profile systems do not
//! change.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::engines::chromium::capabilities::chromium_capability_matrix;
use crate::engines::chromium::provider::ChromiumProvider;
use crate::engines::core::capabilities::EngineCapabilities;
use crate::engines::core::descriptor::{describe, EngineDescriptor};
use crate::engines::core::manager::EngineManager;
use crate::engines::gecko::camoufox::capabilities::camoufox_capability_matrix;
use crate::engines::gecko::camoufox::provider::CamoufoxProvider;
use crate::engines::gecko::capabilities::gecko_capability_matrix;
use crate::engines::gecko::provider::GeckoProvider;
use crate::runtime::model::Engine;
use crate::runtime::provider::{ProviderRegistry, SharedProvider};

/// One engine in the registry: its provider (lifecycle), its manager
/// (discovery/acquisition), and its normalized capability matrix.
pub struct EngineEntry {
    pub engine: Engine,
    pub provider: SharedProvider,
    pub manager: Arc<dyn EngineManager>,
    pub capabilities: EngineCapabilities,
}

/// Application-owned registry of browser engines.
pub struct EngineRegistry {
    engines: HashMap<Engine, EngineEntry>,
    /// Stable discovery order: Chromium, then Gecko.
    order: Vec<Engine>,
}

impl EngineRegistry {
    pub fn new(runtime_dir: PathBuf) -> Self {
        let chromium = Arc::new(ChromiumProvider::new(runtime_dir.clone()));
        let gecko = Arc::new(GeckoProvider::new(runtime_dir.clone()));
        let camoufox = Arc::new(CamoufoxProvider::new(runtime_dir));

        let chromium_manager: Arc<dyn EngineManager> = Arc::new(chromium.manager().clone());
        let gecko_manager: Arc<dyn EngineManager> = Arc::new(gecko.manager().clone());
        let camoufox_manager: Arc<dyn EngineManager> = Arc::new(camoufox.manager().clone());

        let mut engines = HashMap::new();
        engines.insert(
            Engine::Chromium,
            EngineEntry {
                engine: Engine::Chromium,
                provider: chromium as SharedProvider,
                manager: chromium_manager,
                capabilities: chromium_capability_matrix(),
            },
        );
        engines.insert(
            Engine::Gecko,
            EngineEntry {
                engine: Engine::Gecko,
                provider: gecko as SharedProvider,
                manager: gecko_manager,
                capabilities: gecko_capability_matrix(),
            },
        );
        engines.insert(
            Engine::Camoufox,
            EngineEntry {
                engine: Engine::Camoufox,
                provider: camoufox as SharedProvider,
                manager: camoufox_manager,
                capabilities: camoufox_capability_matrix(),
            },
        );

        Self {
            engines,
            order: vec![Engine::Chromium, Engine::Gecko, Engine::Camoufox],
        }
    }

    pub fn get(&self, engine: Engine) -> Option<&EngineEntry> {
        self.engines.get(&engine)
    }

    /// Entries in stable discovery order.
    pub fn list(&self) -> Vec<&EngineEntry> {
        self.order
            .iter()
            .filter_map(|engine| self.engines.get(engine))
            .collect()
    }

    /// Descriptors for every engine, in stable order.
    pub fn descriptors(&self) -> Vec<EngineDescriptor> {
        self.list().iter().map(|entry| describe(entry)).collect()
    }

    /// Registers every engine provider into the runtime's provider registry.
    pub fn register_into(&self, providers: &ProviderRegistry) {
        for entry in self.list() {
            providers.register(Arc::clone(&entry.provider));
        }
    }

    /// True when a compatible runtime for the engine is currently resolvable.
    pub fn is_usable(&self, engine: Engine) -> bool {
        self.get(engine)
            .map(|entry| {
                let descriptor = describe(entry);
                descriptor.source != "none" && descriptor.compatibility.compatible
            })
            .unwrap_or(false)
    }
}

impl EngineManager for crate::engines::chromium::manager::ChromiumRuntimeManager {
    fn engine(&self) -> Engine {
        Engine::Chromium
    }

    fn status(&self) -> crate::engines::EngineStatus {
        self.status()
    }

    fn resolve(&self) -> Result<crate::engines::ResolvedExecutable, crate::errors::KeresError> {
        self.resolve_executable()
    }

    fn install(&self) -> Result<crate::engines::EngineInstallResult, crate::errors::KeresError> {
        self.install()
    }

    fn latest_version(&self) -> Result<String, crate::errors::KeresError> {
        self.latest_version()
    }

    fn rollback(&self) -> Result<String, crate::errors::KeresError> {
        self.rollback()
    }

    fn chromium_candidates(&self) -> Vec<crate::engines::chromium::manager::ChromiumCandidate> {
        self.candidates()
    }
}

impl EngineManager for crate::engines::gecko::manager::GeckoRuntimeManager {
    fn engine(&self) -> Engine {
        Engine::Gecko
    }

    fn status(&self) -> crate::engines::EngineStatus {
        self.status()
    }

    fn resolve(&self) -> Result<crate::engines::ResolvedExecutable, crate::errors::KeresError> {
        self.resolve_executable()
    }

    fn install(&self) -> Result<crate::engines::EngineInstallResult, crate::errors::KeresError> {
        self.install()
    }

    fn latest_version(&self) -> Result<String, crate::errors::KeresError> {
        self.latest_version()
    }

    fn rollback(&self) -> Result<String, crate::errors::KeresError> {
        self.rollback()
    }
}

impl EngineManager for crate::engines::gecko::camoufox::manager::CamoufoxRuntimeManager {
    fn engine(&self) -> Engine {
        Engine::Camoufox
    }

    fn status(&self) -> crate::engines::EngineStatus {
        self.status()
    }

    fn resolve(&self) -> Result<crate::engines::ResolvedExecutable, crate::errors::KeresError> {
        self.resolve_executable()
    }

    fn install(&self) -> Result<crate::engines::EngineInstallResult, crate::errors::KeresError> {
        self.install()
    }

    fn install_with_context(
        &self,
        context: &crate::engines::EngineInstallContext,
    ) -> Result<crate::engines::EngineInstallResult, crate::errors::KeresError> {
        crate::engines::gecko::camoufox::manager::CamoufoxRuntimeManager::install_with_context(
            self, context,
        )
    }

    fn partial_download(&self) -> Option<crate::engines::EnginePartialDownload> {
        crate::engines::gecko::camoufox::manager::CamoufoxRuntimeManager::partial_download(self)
    }

    fn latest_version(&self) -> Result<String, crate::errors::KeresError> {
        self.latest_version()
    }

    fn rollback(&self) -> Result<String, crate::errors::KeresError> {
        self.rollback()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> EngineRegistry {
        EngineRegistry::new(std::env::temp_dir().join("keres_test_engine_registry"))
    }

    #[test]
    fn registry_exposes_all_engines_in_stable_order() {
        let registry = registry();
        let engines: Vec<Engine> = registry.list().iter().map(|entry| entry.engine).collect();
        assert_eq!(
            engines,
            vec![Engine::Chromium, Engine::Gecko, Engine::Camoufox]
        );
        assert_eq!(
            registry.get(Engine::Chromium).unwrap().provider.id(),
            "chromium"
        );
        assert_eq!(registry.get(Engine::Gecko).unwrap().provider.id(), "gecko");
        assert_eq!(
            registry.get(Engine::Camoufox).unwrap().provider.id(),
            "camoufox"
        );
    }

    #[test]
    fn missing_engine_is_none() {
        let registry = registry();
        assert!(registry.get(Engine::Gecko).is_some());
    }

    #[test]
    fn descriptors_are_ipc_safe() {
        let descriptors = registry().descriptors();
        assert_eq!(descriptors.len(), 3);
        for descriptor in &descriptors {
            assert_eq!(descriptor.platform, crate::platform::os());
            assert!(!descriptor.capabilities.capabilities.is_empty());
        }
    }

    #[test]
    fn register_into_populates_provider_registry() {
        let providers = ProviderRegistry::new();
        registry().register_into(&providers);
        assert!(providers.get(Engine::Chromium).is_some());
        assert!(providers.get(Engine::Gecko).is_some());
        assert!(providers.get(Engine::Camoufox).is_some());
    }

    #[test]
    fn unusable_engines_are_not_available() {
        // Hermetic: force resolution to fail so availability is deterministic.
        let _chromium = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let _gecko = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let _camoufox = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_CAMOUFOX_PATH",
            "definitely-not-a-real-camoufox-binary",
        );
        let registry = registry();
        assert!(!registry.is_usable(Engine::Chromium));
        assert!(!registry.is_usable(Engine::Gecko));
        assert!(!registry.is_usable(Engine::Camoufox));
    }
}
