use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::errors::KeresError;
use crate::fingerprint::manifest::EnvironmentManifest;
use crate::runtime::id;
use crate::runtime::model::{
    Engine, ResourceLimits, RuntimeCapabilities, RuntimeDescriptor, RuntimeEndpoint, RuntimeHealth,
};
use crate::runtime::process::ManagedProcess;
use crate::runtime::state::{transition, RuntimeState};

/// A live runtime: the authoritative in-memory representation of one browser
/// engine process managed by Keres. All fields are individually locked so that
/// unrelated runtimes never block each other.
pub struct Runtime {
    pub id: String,
    pub engine: Engine,
    pub provider_id: String,
    pub version: String,
    pub profile_id: Option<String>,
    pub profile_data_dir: Option<PathBuf>,
    pub proxy_url: Option<String>,
    pub headless: bool,
    pub startup_url: Option<String>,
    pub chromium_browser: Option<String>,
    /// Immutable environment manifest the runtime was created with (Stage 7).
    pub environment: Option<EnvironmentManifest>,
    pub capabilities: RuntimeCapabilities,
    pub limits: ResourceLimits,
    state: Mutex<RuntimeState>,
    process: Mutex<Option<ManagedProcess>>,
    endpoint: Mutex<Option<RuntimeEndpoint>>,
    started_at: Mutex<Option<Instant>>,
    /// Wall-clock duration of the most recent successful start (Stage 15).
    startup_duration_ms: Mutex<Option<u64>>,
    health: Mutex<RuntimeHealth>,
    pub created_at: Instant,
}

impl Runtime {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        engine: Engine,
        provider_id: String,
        version: String,
        profile_id: Option<String>,
        profile_data_dir: Option<PathBuf>,
        proxy_url: Option<String>,
        capabilities: RuntimeCapabilities,
        limits: ResourceLimits,
        headless: bool,
        startup_url: Option<String>,
        environment: Option<EnvironmentManifest>,
        chromium_browser: Option<String>,
    ) -> Self {
        let state = RuntimeState::Created;
        let health = RuntimeHealth {
            process_alive: false,
            endpoint_available: false,
            state,
            last_check_at_ms: None,
            last_error: None,
            uptime_ms: 0,
        };
        Self {
            id,
            engine,
            provider_id,
            version,
            profile_id,
            profile_data_dir,
            proxy_url,
            headless,
            startup_url,
            chromium_browser,
            environment,
            capabilities,
            limits,
            state: Mutex::new(state),
            process: Mutex::new(None),
            endpoint: Mutex::new(None),
            started_at: Mutex::new(None),
            startup_duration_ms: Mutex::new(None),
            health: Mutex::new(health),
            created_at: Instant::now(),
        }
    }

    pub fn state(&self) -> RuntimeState {
        *self.state.lock().expect("runtime state lock poisoned")
    }

    pub fn set_state(&self, to: RuntimeState) -> Result<RuntimeState, KeresError> {
        let mut state = self.state.lock().expect("runtime state lock poisoned");
        let next = transition(*state, to)?;
        *state = next;
        Ok(next)
    }

    #[allow(dead_code)]
    pub fn set_state_unchecked(&self, to: RuntimeState) {
        let mut state = self.state.lock().expect("runtime state lock poisoned");
        *state = to;
    }

    pub fn attach_process(&self, process: ManagedProcess) {
        let mut slot = self.process.lock().expect("runtime process lock poisoned");
        *slot = Some(process);
    }

    pub fn detach_process(&self) {
        let mut slot = self.process.lock().expect("runtime process lock poisoned");
        *slot = None;
    }

    pub fn process_mut(&self) -> std::sync::MutexGuard<'_, Option<ManagedProcess>> {
        self.process.lock().expect("runtime process lock poisoned")
    }

    pub fn set_endpoint(&self, endpoint: Option<RuntimeEndpoint>) {
        let mut slot = self
            .endpoint
            .lock()
            .expect("runtime endpoint lock poisoned");
        *slot = endpoint;
    }

    pub fn endpoint(&self) -> Option<RuntimeEndpoint> {
        self.endpoint
            .lock()
            .expect("runtime endpoint lock poisoned")
            .clone()
    }

    pub fn started_at(&self) -> Option<Instant> {
        *self
            .started_at
            .lock()
            .expect("runtime started_at lock poisoned")
    }

    /// Marks the runtime started and records how long the start took. The
    /// duration is measured by the caller around `provider.spawn` so it covers
    /// resolution, preparation, spawn, and readiness.
    pub fn mark_started(&self, startup_duration_ms: u64) {
        {
            let mut slot = self
                .started_at
                .lock()
                .expect("runtime started_at lock poisoned");
            *slot = Some(Instant::now());
        }
        let mut slot = self
            .startup_duration_ms
            .lock()
            .expect("runtime startup_duration lock poisoned");
        *slot = Some(startup_duration_ms);
    }

    pub fn startup_duration_ms(&self) -> Option<u64> {
        *self
            .startup_duration_ms
            .lock()
            .expect("runtime startup_duration lock poisoned")
    }

    pub fn update_health(
        &self,
        process_alive: bool,
        endpoint_available: bool,
        last_error: Option<String>,
    ) {
        let mut health = self.health.lock().expect("runtime health lock poisoned");
        health.process_alive = process_alive;
        health.state = self.state();
        health.endpoint_available = endpoint_available;
        health.last_error = last_error;
        health.last_check_at_ms = Some(crate::runtime::model::now_millis());
        health.uptime_ms = self
            .started_at()
            .map(|started| started.elapsed().as_millis() as u64)
            .unwrap_or(0);
    }

    pub fn health(&self) -> RuntimeHealth {
        self.health
            .lock()
            .expect("runtime health lock poisoned")
            .clone()
    }

    /// Produces a stable, IPC-safe snapshot of the runtime.
    pub fn snapshot(&self) -> RuntimeDescriptor {
        RuntimeDescriptor {
            runtime_id: self.id.clone(),
            engine: self.engine,
            provider_id: self.provider_id.clone(),
            version: self.version.clone(),
            state: self.state(),
            process_id: self
                .process
                .lock()
                .expect("runtime process lock poisoned")
                .as_ref()
                .map(|process| process.pid),
            endpoint: self.endpoint(),
            started_at_ms: self
                .started_at()
                .map(|started| started.elapsed().as_millis() as u64),
            startup_duration_ms: self.startup_duration_ms(),
            created_at_ms: crate::runtime::model::now_millis()
                .saturating_sub(self.created_at.elapsed().as_millis() as u64),
            capabilities: self.capabilities.clone(),
            health: self.health(),
            profile_id: self.profile_id.clone(),
        }
    }

    pub fn next_runtime_id() -> String {
        id::next_runtime_id()
    }
}

/// Thread-safe in-memory registry of active runtimes.
///
/// The registry is transient: it is not the permanent source of profile data
/// (profiles arrive with Stage 3).
pub struct RuntimeRegistry {
    runtimes: Mutex<HashMap<String, Arc<Runtime>>>,
}

impl RuntimeRegistry {
    pub fn new() -> Self {
        Self {
            runtimes: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(&self, runtime: Arc<Runtime>) {
        self.runtimes
            .lock()
            .expect("runtime registry lock poisoned")
            .insert(runtime.id.clone(), runtime);
    }

    pub fn get(&self, runtime_id: &str) -> Option<Arc<Runtime>> {
        self.runtimes
            .lock()
            .expect("runtime registry lock poisoned")
            .get(runtime_id)
            .cloned()
    }

    pub fn list(&self) -> Vec<Arc<Runtime>> {
        let mut runtimes: Vec<Arc<Runtime>> = self
            .runtimes
            .lock()
            .expect("runtime registry lock poisoned")
            .values()
            .cloned()
            .collect();
        runtimes.sort_by(|a, b| a.id.cmp(&b.id));
        runtimes
    }

    #[allow(dead_code)]
    pub fn remove(&self, runtime_id: &str) {
        self.runtimes
            .lock()
            .expect("runtime registry lock poisoned")
            .remove(runtime_id);
    }

    #[allow(dead_code)]
    pub fn count(&self) -> usize {
        self.runtimes
            .lock()
            .expect("runtime registry lock poisoned")
            .len()
    }

    /// Counts runtimes that are not in a terminal state.
    pub fn active_count(&self) -> usize {
        self.list()
            .into_iter()
            .filter(|runtime| {
                !matches!(
                    runtime.state(),
                    RuntimeState::Stopped | RuntimeState::Crashed | RuntimeState::Failed
                )
            })
            .count()
    }

    /// Finds a runtime bound to the given profile that is not terminal.
    pub fn find_active_by_profile(&self, profile_id: &str) -> Option<Arc<Runtime>> {
        self.list().into_iter().find(|runtime| {
            runtime.profile_id.as_deref() == Some(profile_id)
                && !matches!(
                    runtime.state(),
                    RuntimeState::Stopped | RuntimeState::Crashed | RuntimeState::Failed
                )
        })
    }
}

impl Default for RuntimeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_runtime(id: &str, profile: Option<&str>) -> Arc<Runtime> {
        Arc::new(Runtime::new(
            id.to_string(),
            Engine::Chromium,
            "dummy".to_string(),
            "0.0.0".to_string(),
            profile.map(str::to_string),
            None,
            None,
            RuntimeCapabilities::default(),
            ResourceLimits::default(),
            false,
            None,
            None,
            None,
        ))
    }

    #[test]
    fn registry_registers_and_retrieves() {
        let registry = RuntimeRegistry::new();
        let runtime = test_runtime("rt_1", None);
        registry.register(Arc::clone(&runtime));
        let retrieved = registry.get("rt_1").unwrap();
        assert_eq!(retrieved.id, "rt_1");
    }

    #[test]
    fn registry_lists_sorted() {
        let registry = RuntimeRegistry::new();
        registry.register(test_runtime("rt_b", None));
        registry.register(test_runtime("rt_a", None));
        let ids: Vec<String> = registry.list().iter().map(|r| r.id.clone()).collect();
        assert_eq!(ids, vec!["rt_a".to_string(), "rt_b".to_string()]);
    }

    #[test]
    fn registry_removes() {
        let registry = RuntimeRegistry::new();
        registry.register(test_runtime("rt_1", None));
        registry.remove("rt_1");
        assert!(registry.get("rt_1").is_none());
        assert_eq!(registry.count(), 0);
    }

    #[test]
    fn find_active_by_profile_skips_terminal_states() {
        let registry = RuntimeRegistry::new();
        let stopped = test_runtime("rt_1", Some("profile_1"));
        stopped.set_state_unchecked(RuntimeState::Stopped);
        registry.register(Arc::clone(&stopped));

        let running = test_runtime("rt_2", Some("profile_1"));
        running.set_state_unchecked(RuntimeState::Running);
        registry.register(running);

        let active = registry.find_active_by_profile("profile_1").unwrap();
        assert_eq!(active.id, "rt_2");
    }

    #[test]
    fn runtime_snapshot_reflects_state() {
        let runtime = test_runtime("rt_1", Some("profile_1"));
        runtime.set_state_unchecked(RuntimeState::Running);
        let snapshot = runtime.snapshot();
        assert_eq!(snapshot.runtime_id, "rt_1");
        assert_eq!(snapshot.state, RuntimeState::Running);
        assert_eq!(snapshot.profile_id.as_deref(), Some("profile_1"));
    }

    #[test]
    fn state_transition_is_enforced_on_runtime() {
        let runtime = test_runtime("rt_1", None);
        assert_eq!(
            runtime.set_state(RuntimeState::Starting).unwrap(),
            RuntimeState::Starting
        );
        assert!(runtime.set_state(RuntimeState::Created).is_err());
    }
}
