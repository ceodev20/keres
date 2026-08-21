use std::sync::{Arc, Mutex};

use crate::errors::KeresError;
use crate::runtime::events::{EventBus, RuntimeEvent};
use crate::runtime::health::HealthMonitor;
use crate::runtime::model::{
    Engine, ResourceLimits, RuntimeCapabilities, RuntimeConfig, RuntimeDescriptor, RuntimeEndpoint,
    RuntimeHealth,
};
use crate::runtime::provider::ProviderRegistry;
use crate::runtime::registry::{Runtime, RuntimeRegistry};
use crate::runtime::state::RuntimeState;

/// Central runtime orchestration service. Owns runtime lifecycle, the registry,
/// provider selection, and health monitoring.
///
/// The manager is engine-agnostic: it never contains Chromium- or Gecko-specific
/// logic. It only knows how to start, stop, and observe runtimes.
pub struct RuntimeManager {
    registry: Arc<RuntimeRegistry>,
    providers: Arc<ProviderRegistry>,
    events: Arc<EventBus>,
    health: Arc<HealthMonitor>,
    health_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    limits: ResourceLimits,
}

impl RuntimeManager {
    pub fn new(
        registry: Arc<RuntimeRegistry>,
        providers: Arc<ProviderRegistry>,
        events: Arc<EventBus>,
        health: Arc<HealthMonitor>,
        limits: ResourceLimits,
    ) -> Arc<Self> {
        Arc::new(Self {
            registry,
            providers,
            events,
            health,
            health_thread: Mutex::new(None),
            limits,
        })
    }

    pub fn start_health_monitor(&self) {
        let health = Arc::clone(&self.health);
        let mut slot = self
            .health_thread
            .lock()
            .expect("health thread lock poisoned");
        if slot.is_none() {
            *slot = Some(std::thread::spawn(move || health.run_forever()));
        }
    }

    /// The runtime event bus. Subscribers observe lifecycle events (created,
    /// started, stopped, crashed, failed). Consumed by the session layer (Stage
    /// 9) to invalidate sessions bound to a runtime that stopped or crashed.
    pub fn events(&self) -> Arc<EventBus> {
        Arc::clone(&self.events)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_runtime(
        &self,
        engine: Engine,
        profile_id: Option<String>,
        profile_data_dir: Option<std::path::PathBuf>,
        proxy_url: Option<String>,
        headless: bool,
        startup_url: Option<String>,
        environment: Option<crate::fingerprint::manifest::EnvironmentManifest>,
    ) -> Result<RuntimeDescriptor, KeresError> {
        crate::runtime::resources::validate(&self.limits)?;

        if self.registry.active_count() >= self.limits.max_concurrent_runtimes {
            return Err(KeresError::runtime_limit_reached(format!(
                "maximum {} concurrent runtimes",
                self.limits.max_concurrent_runtimes
            )));
        }

        if let Some(profile) = profile_id.as_deref() {
            if self.registry.find_active_by_profile(profile).is_some() {
                return Err(KeresError::runtime_already_running(format!(
                    "profile {profile}"
                )));
            }
        }

        // Capabilities and version are discovered from the provider. Without a
        // provider for the requested engine there is nothing to run.
        let provider = self.providers.require(engine)?;
        let capabilities = provider.capabilities();
        let version = provider.version();

        let runtime_id = Runtime::next_runtime_id();
        let runtime = Arc::new(Runtime::new(
            runtime_id.clone(),
            engine,
            provider.id().to_string(),
            version,
            profile_id,
            profile_data_dir,
            proxy_url,
            capabilities,
            self.limits,
            headless,
            startup_url,
            environment,
        ));

        self.registry.register(Arc::clone(&runtime));
        self.events
            .publish(RuntimeEvent::RuntimeCreated { runtime_id, engine });
        log::info!("runtime {} created (engine: {engine})", runtime.id);

        Ok(runtime.snapshot())
    }

    pub fn start_runtime(&self, runtime_id: &str) -> Result<RuntimeDescriptor, KeresError> {
        let runtime = self.runtime(runtime_id)?;

        match runtime.state() {
            RuntimeState::Running => {
                return Err(KeresError::runtime_already_running(runtime_id));
            }
            RuntimeState::Starting | RuntimeState::Stopping => {
                return Err(KeresError::runtime_not_ready(runtime_id));
            }
            _ => {}
        }

        let provider = self.providers.require(runtime.engine)?;
        runtime.set_state(RuntimeState::Starting)?;
        self.events.publish(RuntimeEvent::RuntimeStarting {
            runtime_id: runtime.id.clone(),
        });

        let config = RuntimeConfig {
            runtime_id: runtime.id.clone(),
            engine: runtime.engine,
            profile_id: runtime.profile_id.clone(),
            profile_data_dir: runtime.profile_data_dir.clone(),
            proxy_url: runtime.proxy_url.clone(),
            headless: runtime.headless,
            startup_url: runtime.startup_url.clone(),
            environment: runtime.environment.clone(),
            resource_limits: runtime.limits,
        };

        let spawned = match provider.spawn(&config) {
            Ok(spawned) => spawned,
            Err(error) => {
                let _ = runtime.set_state(RuntimeState::Failed);
                self.events.publish(RuntimeEvent::RuntimeFailed {
                    runtime_id: runtime.id.clone(),
                });
                runtime.update_health(false, false, Some(error.message.clone()));
                provider.cleanup(&runtime.id);
                log::error!("runtime {} failed to start: {}", runtime.id, error.message);
                return Err(error);
            }
        };

        runtime.attach_process(spawned.process);
        runtime.set_endpoint(spawned.endpoint.clone());
        runtime.mark_started();
        runtime.set_state(RuntimeState::Running)?;
        runtime.update_health(true, true, None);
        self.events.publish(RuntimeEvent::RuntimeStarted {
            runtime_id: runtime.id.clone(),
            process_id: runtime.snapshot().process_id.unwrap_or_default(),
            endpoint: spawned.endpoint,
        });
        log::info!("runtime {} started", runtime.id);

        Ok(runtime.snapshot())
    }

    pub fn stop_runtime(&self, runtime_id: &str) -> Result<RuntimeDescriptor, KeresError> {
        let runtime = self.runtime(runtime_id)?;

        match runtime.state() {
            RuntimeState::Running | RuntimeState::Starting => {}
            RuntimeState::Stopped => {
                return Ok(runtime.snapshot());
            }
            RuntimeState::Created => {
                runtime.set_state(RuntimeState::Stopped)?;
                return Ok(runtime.snapshot());
            }
            _ => {
                return Err(KeresError::runtime_not_ready(runtime_id));
            }
        }

        runtime.set_state(RuntimeState::Stopping)?;
        self.events.publish(RuntimeEvent::RuntimeStopping {
            runtime_id: runtime.id.clone(),
        });

        {
            let mut process = runtime.process_mut();
            if let Some(process) = process.as_mut() {
                if let Err(error) = process.terminate() {
                    let _ = runtime.set_state(RuntimeState::Failed);
                    self.events.publish(RuntimeEvent::RuntimeFailed {
                        runtime_id: runtime.id.clone(),
                    });
                    runtime.update_health(false, false, Some(error.message.clone()));
                    if let Some(provider) = self.providers.get(runtime.engine) {
                        provider.cleanup(&runtime.id);
                    }
                    log::error!("runtime {} failed to stop: {}", runtime.id, error.message);
                    return Err(error);
                }
            }
        }

        runtime.detach_process();
        runtime.set_endpoint(None);
        runtime.set_state(RuntimeState::Stopped)?;
        runtime.update_health(false, false, None);
        if let Some(provider) = self.providers.get(runtime.engine) {
            provider.cleanup(&runtime.id);
        }
        self.events.publish(RuntimeEvent::RuntimeStopped {
            runtime_id: runtime.id.clone(),
        });
        log::info!("runtime {} stopped", runtime.id);

        Ok(runtime.snapshot())
    }

    pub fn restart_runtime(&self, runtime_id: &str) -> Result<RuntimeDescriptor, KeresError> {
        let runtime = self.runtime(runtime_id)?;
        self.stop_runtime(runtime_id)?;
        let snapshot = self.start_runtime(runtime_id)?;
        self.events.publish(RuntimeEvent::RuntimeRestarted {
            runtime_id: runtime.id.clone(),
        });
        log::info!("runtime {} restarted", runtime.id);
        Ok(snapshot)
    }

    pub fn get_runtime(&self, runtime_id: &str) -> Result<RuntimeDescriptor, KeresError> {
        Ok(self.runtime(runtime_id)?.snapshot())
    }

    pub fn list_runtimes(&self) -> Vec<RuntimeDescriptor> {
        self.registry
            .list()
            .iter()
            .map(|runtime| runtime.snapshot())
            .collect()
    }

    pub fn get_runtime_health(&self, runtime_id: &str) -> Result<RuntimeHealth, KeresError> {
        Ok(self.runtime(runtime_id)?.health())
    }

    pub fn get_runtime_capabilities(
        &self,
        runtime_id: &str,
    ) -> Result<RuntimeCapabilities, KeresError> {
        Ok(self.runtime(runtime_id)?.capabilities.clone())
    }

    pub fn get_runtime_endpoint(&self, runtime_id: &str) -> Result<RuntimeEndpoint, KeresError> {
        self.runtime(runtime_id)?
            .endpoint()
            .ok_or_else(|| KeresError::runtime_endpoint_unavailable(runtime_id))
    }

    /// The proxy URL the runtime was created with. May transiently embed
    /// credentials for Chromium, so it must never cross an IPC boundary or be
    /// logged. Used by tests and internal diagnostics.
    #[allow(dead_code)]
    pub fn runtime_proxy_url(&self, runtime_id: &str) -> Result<Option<String>, KeresError> {
        Ok(self.runtime(runtime_id)?.proxy_url.clone())
    }

    /// Returns the non-terminal runtime bound to a profile, if any. Used by the
    /// profile layer to enforce one active runtime per profile.
    pub fn find_active_runtime_for_profile(&self, profile_id: &str) -> Option<RuntimeDescriptor> {
        self.registry
            .find_active_by_profile(profile_id)
            .map(|runtime| runtime.snapshot())
    }

    /// True when the profile already has a non-terminal runtime (i.e. it is
    /// locked against updates, deletion, and a second launch).
    pub fn profile_has_active_runtime(&self, profile_id: &str) -> bool {
        self.find_active_runtime_for_profile(profile_id).is_some()
    }

    /// Stops every active runtime and halts the health monitor. Called during
    /// application shutdown so no browser processes are left behind.
    pub fn shutdown_all(&self) {
        log::info!("stopping all runtimes");
        self.health.request_shutdown();
        let active: Vec<String> = self
            .registry
            .list()
            .iter()
            .filter(|runtime| {
                matches!(
                    runtime.state(),
                    RuntimeState::Starting | RuntimeState::Running | RuntimeState::Stopping
                )
            })
            .map(|runtime| runtime.id.clone())
            .collect();
        for runtime_id in active {
            if let Err(error) = self.stop_runtime(&runtime_id) {
                log::error!("failed to stop runtime {runtime_id} on shutdown: {error}");
            }
        }
        if let Some(handle) = self
            .health_thread
            .lock()
            .expect("health thread lock poisoned")
            .take()
        {
            let _ = handle.join();
        }
        log::info!("all runtimes stopped");
    }

    fn runtime(&self, runtime_id: &str) -> Result<Arc<Runtime>, KeresError> {
        self.registry
            .get(runtime_id)
            .ok_or_else(|| KeresError::runtime_not_found(runtime_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::dummy_provider::DummyProvider;
    use std::time::Duration;

    fn test_manager() -> Arc<RuntimeManager> {
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(DummyProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            ResourceLimits::default(),
        )
    }

    #[test]
    fn create_then_start_then_stop() {
        let manager = test_manager();
        let created = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        assert_eq!(created.state, RuntimeState::Created);

        let started = manager.start_runtime(&created.runtime_id).unwrap();
        assert_eq!(started.state, RuntimeState::Running);
        assert!(started.process_id.is_some());

        let stopped = manager.stop_runtime(&created.runtime_id).unwrap();
        assert_eq!(stopped.state, RuntimeState::Stopped);
    }

    #[test]
    fn starting_without_provider_fails_cleanly() {
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        let manager = RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            ResourceLimits::default(),
        );

        let error = manager
            .create_runtime(Engine::Gecko, None, None, None, false, None, None)
            .unwrap_err();
        assert_eq!(error.code, "ENGINE_PROVIDER_NOT_FOUND");
    }

    #[test]
    fn restart_preserves_runtime_id() {
        let manager = test_manager();
        let created = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let restarted = manager.restart_runtime(&created.runtime_id).unwrap();
        assert_eq!(restarted.runtime_id, created.runtime_id);
        assert_eq!(restarted.state, RuntimeState::Running);
        manager.shutdown_all();
    }

    #[test]
    fn duplicate_profile_runtime_is_rejected() {
        let manager = test_manager();
        manager
            .create_runtime(
                Engine::Chromium,
                Some("profile_1".to_string()),
                None,
                None,
                false,
                None,
                None,
            )
            .unwrap();
        let error = manager
            .create_runtime(
                Engine::Chromium,
                Some("profile_1".to_string()),
                None,
                None,
                false,
                None,
                None,
            )
            .unwrap_err();
        assert_eq!(error.code, "RUNTIME_ALREADY_RUNNING");
        manager.shutdown_all();
    }

    #[test]
    fn list_runtimes_reports_multiple_independently() {
        let manager = test_manager();
        let a = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let b = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        manager.start_runtime(&a.runtime_id).unwrap();
        assert_eq!(manager.list_runtimes().len(), 2);
        let states: Vec<RuntimeState> = manager.list_runtimes().iter().map(|r| r.state).collect();
        assert!(states.contains(&RuntimeState::Running));
        assert!(states.contains(&RuntimeState::Created));
        let _ = b;
        manager.shutdown_all();
    }

    #[test]
    fn get_runtime_returns_not_found() {
        let manager = test_manager();
        let error = manager.get_runtime("missing").unwrap_err();
        assert_eq!(error.code, "RUNTIME_NOT_FOUND");
    }

    #[test]
    fn missing_endpoint_is_structured() {
        let manager = test_manager();
        let created = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let error = manager
            .get_runtime_endpoint(&created.runtime_id)
            .unwrap_err();
        assert_eq!(error.code, "RUNTIME_ENDPOINT_UNAVAILABLE");
    }

    #[test]
    fn capabilities_are_discovered_from_provider() {
        let manager = test_manager();
        let created = manager
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let caps = manager
            .get_runtime_capabilities(&created.runtime_id)
            .unwrap();
        assert_eq!(caps.protocol, "dummy");
    }
}
