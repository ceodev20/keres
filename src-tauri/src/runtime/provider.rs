use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig, RuntimeEndpoint};
use crate::runtime::process::ManagedProcess;

/// The result of a provider spawning a runtime process.
#[derive(Debug)]
pub struct SpawnedRuntime {
    pub process: ManagedProcess,
    pub endpoint: Option<RuntimeEndpoint>,
}

/// Abstraction over browser engine providers. Stage 2 defines the contract;
/// concrete providers (Chromium, Gecko) are implemented in later stages.
///
/// The shared runtime layer must never know engine-specific flags, protocols,
/// or behaviors. It only knows: "start this runtime" and "what is its endpoint".
pub trait RuntimeProvider: Send + Sync {
    fn id(&self) -> &str;

    /// Used when a provider registers (dev provider in debug builds); the
    /// registry key is the engine family.
    #[allow(dead_code)]
    fn family(&self) -> Engine;
    fn version(&self) -> String;
    fn capabilities(&self) -> RuntimeCapabilities;
    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError>;

    /// Called when a runtime reaches a terminal state so the provider can
    /// release provider-owned resources (e.g. throwaway scratch directories).
    /// The default is a no-op; providers opt in.
    fn cleanup(&self, _runtime_id: &str) {}
}

pub type SharedProvider = Arc<dyn RuntimeProvider>;

/// Thread-safe registry of available providers, keyed by engine family.
pub struct ProviderRegistry {
    providers: Mutex<HashMap<Engine, SharedProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self {
            providers: Mutex::new(HashMap::new()),
        }
    }

    /// Registers a provider. In release builds no provider is registered until
    /// engine providers exist (Stage 4+).
    #[allow(dead_code)]
    pub fn register(&self, provider: SharedProvider) {
        let mut providers = self
            .providers
            .lock()
            .expect("provider registry lock poisoned");
        providers.insert(provider.family(), provider);
    }

    pub fn get(&self, engine: Engine) -> Option<SharedProvider> {
        let providers = self
            .providers
            .lock()
            .expect("provider registry lock poisoned");
        providers.get(&engine).cloned()
    }

    #[allow(dead_code)]
    pub fn list(&self) -> Vec<Engine> {
        let providers = self
            .providers
            .lock()
            .expect("provider registry lock poisoned");
        let mut engines: Vec<Engine> = providers.keys().copied().collect();
        engines.sort_by_key(|engine| engine.to_string());
        engines
    }

    /// Returns a provider or a structured `ENGINE_PROVIDER_NOT_FOUND` error.
    pub fn require(&self, engine: Engine) -> Result<SharedProvider, KeresError> {
        self.get(engine)
            .ok_or_else(|| KeresError::engine_provider_not_found(engine))
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestProvider {
        engine: Engine,
    }

    impl RuntimeProvider for TestProvider {
        fn id(&self) -> &str {
            "test"
        }
        fn family(&self) -> Engine {
            self.engine
        }
        fn version(&self) -> String {
            "0.0.0".to_string()
        }
        fn capabilities(&self) -> RuntimeCapabilities {
            RuntimeCapabilities::default()
        }
        fn spawn(&self, _config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
            Err(KeresError::internal("not implemented in tests"))
        }
    }

    #[test]
    fn registry_returns_provider_by_engine() {
        let registry = ProviderRegistry::new();
        registry.register(Arc::new(TestProvider {
            engine: Engine::Chromium,
        }));
        let provider = registry.require(Engine::Chromium).unwrap();
        assert_eq!(provider.family(), Engine::Chromium);
    }

    #[test]
    fn registry_returns_not_found_for_missing_engine() {
        let registry = ProviderRegistry::new();
        let result = registry.require(Engine::Gecko);
        assert!(result.is_err());
        let error = result.err().unwrap();
        assert_eq!(error.code, "ENGINE_PROVIDER_NOT_FOUND");
    }

    #[test]
    fn registry_lists_registered_engines() {
        let registry = ProviderRegistry::new();
        registry.register(Arc::new(TestProvider {
            engine: Engine::Chromium,
        }));
        registry.register(Arc::new(TestProvider {
            engine: Engine::Gecko,
        }));
        let engines = registry.list();
        assert_eq!(engines.len(), 2);
        assert!(engines.contains(&Engine::Chromium));
        assert!(engines.contains(&Engine::Gecko));
    }
}
