use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use crate::engines::core::selection::EngineSelector;
use crate::enterprise::LaunchPolicy;
use crate::errors::KeresError;
use crate::fingerprint::manager::EnvironmentManager;
use crate::fingerprint::manifest::EnvironmentManifest;
use crate::network::manager::NetworkManager;
use crate::profile::events::{ProfileEvent, ProfileEventBus};
use crate::profile::model::{
    CreateProfileRequest, ProfileDescriptor, ProfileEngine, ProfileEnvironment, ProfileMetadata,
    ProfileNetwork, ProfileState, UpdateProfileRequest,
};
use crate::profile::repository::ProfileRepository;
use crate::profile::validation;
use crate::runtime::id;
use crate::runtime::manager::RuntimeManager;
use crate::runtime::model::{now_millis, Engine, RuntimeDescriptor};

/// Central service owning profile metadata and lifecycle.
///
/// The manager does **not** control browser processes directly: it delegates
/// launch/stop to the `RuntimeManager`. It enforces the invariants:
///
/// - a profile has exactly one metadata file in its own directory,
/// - a profile has at most one active runtime (locking),
/// - update/delete are refused while a profile is active unless `force`,
/// - a profile can never be bound to an engine at runtime time it does not allow,
/// - every profile has exactly one browser environment, generated at create
///   and regenerated only on explicit request.
pub struct ProfileManager {
    repository: ProfileRepository,
    events: Arc<ProfileEventBus>,
    runtime: Arc<RuntimeManager>,
    selector: Arc<dyn EngineSelector>,
    environments: Arc<EnvironmentManager>,
    network: Arc<NetworkManager>,
    /// Sliding-window budget of auto-restart attempts per profile (Stage 15).
    /// In-memory on purpose: a restart of the app resets the budget, which is
    /// the conservative direction.
    auto_restart_budget: Mutex<HashMap<String, Vec<u64>>>,
    auto_restart_armed: Mutex<bool>,
    /// Profiles with a launch currently in flight. `profile.launch` runs on a
    /// thread pool (one `spawn_blocking` per IPC invoke), so two rapid Launch
    /// clicks could both pass the active-runtime check and spawn two headed
    /// browsers on the same user-data directory — the loser flashes a window
    /// and exits via Chromium's singleton forwarding. Holding the id here for
    /// the whole launch serializes concurrent invokes; the loser gets
    /// `profile_locked` instead of a phantom window.
    launching: Mutex<std::collections::HashSet<String>>,
    /// Enterprise launch-policy gate (Stage 18). `None` by default: the
    /// profile layer never depends on the enterprise module, it only calls
    /// the seam when one is installed. Every launch path — desktop IPC and
    /// MCP-driven alike — passes through here, so policy enforcement cannot
    /// be bypassed by choosing another client.
    launch_gate: RwLock<Option<Arc<dyn LaunchPolicy>>>,
}

/// How often a profile may be auto-restarted before Keres gives up and waits
/// for explicit user action. Conservative defaults; not user-configurable
/// (AGENTS.md §40) to prevent crash-loop thrash.
const AUTO_RESTART_WINDOW_MS: u64 = 60 * 60 * 1000;
const AUTO_RESTART_MAX_ATTEMPTS: usize = 3;

impl ProfileManager {
    pub fn new(
        repository: ProfileRepository,
        events: Arc<ProfileEventBus>,
        runtime: Arc<RuntimeManager>,
        selector: Arc<dyn EngineSelector>,
        environments: Arc<EnvironmentManager>,
        network: Arc<NetworkManager>,
    ) -> Self {
        Self {
            repository,
            events,
            runtime,
            selector,
            environments,
            network,
            auto_restart_budget: Mutex::new(HashMap::new()),
            auto_restart_armed: Mutex::new(false),
            launching: Mutex::new(std::collections::HashSet::new()),
            launch_gate: RwLock::new(None),
        }
    }

    /// Installs the enterprise launch-policy gate (Stage 18). Called once
    /// during app startup; `None` keeps the profile layer fully
    /// enterprise-independent (hermetic tests rely on this).
    pub fn set_launch_policy(&self, gate: Arc<dyn LaunchPolicy>) {
        *self.launch_gate.write().expect("launch gate lock poisoned") = Some(gate);
    }

    /// Cache housekeeping across all managed profiles: reclaims regenerable
    /// browser-data caches (see `profile::housekeeping`). Allowlist-only and
    /// best-effort — user data is never touched. Runs at startup and on
    /// demand through IPC.
    pub fn housekeeping_sweep(&self) -> crate::profile::housekeeping::HousekeepingReport {
        crate::profile::housekeeping::sweep_profile_caches(self.repository.root())
    }

    /// Runs the installed launch-policy gate, if any. Policy refusals are
    /// structured `POLICY_VIOLATION` errors — never silent reroutes.
    fn enforce_launch_policy(&self, profile_id: &str, engine: Engine) -> Result<(), KeresError> {
        match self
            .launch_gate
            .read()
            .expect("launch gate lock poisoned")
            .as_ref()
        {
            Some(gate) => gate.check_launch(profile_id, engine),
            None => Ok(()),
        }
    }

    /// Subscribes to runtime events so opt-in auto-restart can react to a
    /// crashed runtime. Must be called once after construction, exactly like
    /// the session manager's `arm_runtime_monitor`.
    pub fn arm_crash_auto_restart(self: &Arc<Self>) {
        let mut armed = self
            .auto_restart_armed
            .lock()
            .expect("auto restart armed lock poisoned");
        if *armed {
            return;
        }
        *armed = true;
        drop(armed);

        let listener = Arc::clone(self);
        self.runtime.events().subscribe(Box::new(move |event| {
            if let crate::runtime::events::RuntimeEvent::RuntimeCrashed { runtime_id } = event {
                listener.consider_auto_restart(runtime_id);
            }
        }));
    }

    pub fn create(&self, request: &CreateProfileRequest) -> Result<ProfileDescriptor, KeresError> {
        validation::validate_name(&request.name)?;
        if let Some(url) = request.startup_url.as_deref() {
            validation::validate_startup_url(url)?;
        }
        let network = request.network.clone().unwrap_or_default();
        validation::validate_network(&network)?;

        self.repository.ensure_root()?;
        let id = id::next_profile_id();
        let now = now_millis();
        let mut metadata = ProfileMetadata::new(
            id.clone(),
            request.name.trim().to_string(),
            request.engine.unwrap_or_default(),
            request.environment.unwrap_or_default(),
            network,
            request.startup_url.clone(),
            request.headless.unwrap_or(false),
            now,
        );
        metadata.auto_restart = request.auto_restart.unwrap_or(false);
        metadata.chromium_browser = request
            .chromium_browser
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        self.repository.create(&metadata)?;
        if let Err(error) = self.environments.generate_with_os_and_device(
            &id,
            metadata.environment,
            metadata.engine,
            request.appearance.as_deref(),
            request.device.as_deref(),
        ) {
            let _ = self.repository.delete(&id);
            return Err(error);
        }
        self.events.publish(ProfileEvent::Created {
            profile_id: id.clone(),
        });
        log::info!("profile {id} created");
        Ok(self.to_descriptor(&metadata))
    }

    pub fn get(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        let metadata = self.repository.load(id)?;
        if self.repository.browser_data_missing(id) {
            return Err(KeresError::profile_data_missing(id));
        }
        Ok(self.to_descriptor(&metadata))
    }

    pub fn list(&self) -> Vec<ProfileDescriptor> {
        let mut descriptors = Vec::new();
        for (id, result) in self.repository.load_all() {
            match result {
                Ok(metadata) => {
                    let mut descriptor = self.to_descriptor(&metadata);
                    if self.repository.browser_data_missing(&id) {
                        descriptor.status = ProfileState::Error;
                        descriptor.error = Some("PROFILE_DATA_MISSING".to_string());
                    }
                    descriptors.push(descriptor);
                }
                Err(error) => descriptors.push(self.error_descriptor(&id, error.code)),
            }
        }
        // Newest first: the profile a user just created should be the first
        // card they see. Error entries (no metadata → epoch) sort last.
        descriptors.sort_by_key(|d| std::cmp::Reverse(d.created_at_ms));
        descriptors
    }

    pub fn update(
        &self,
        id: &str,
        request: &UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        if self.runtime.profile_has_active_runtime(id) {
            return Err(KeresError::profile_active(id));
        }
        let mut metadata = self.repository.load(id)?;
        if let Some(name) = request.name.as_deref() {
            validation::validate_name(name)?;
            metadata.name = name.trim().to_string();
        }
        if let Some(engine) = request.engine {
            metadata.engine = engine;
        }
        if let Some(environment) = request.environment {
            metadata.environment = environment;
        }
        if let Some(network) = request.network.clone() {
            validation::validate_network(&network)?;
            metadata.network = network;
        }
        if let Some(url) = request.startup_url.as_deref() {
            validation::validate_startup_url(url)?;
            metadata.startup_url = Some(url.trim().to_string());
        }
        if request.clear_startup_url == Some(true) {
            metadata.startup_url = None;
        }
        if let Some(headless) = request.headless {
            metadata.headless = headless;
        }
        if let Some(auto_restart) = request.auto_restart {
            metadata.auto_restart = auto_restart;
        }
        if let Some(browser) = request.chromium_browser.as_deref() {
            metadata.chromium_browser = browser.trim().to_ascii_lowercase();
        }
        metadata.updated_at_ms = now_millis();
        self.repository.save(&metadata)?;
        self.events.publish(ProfileEvent::Updated {
            profile_id: id.to_string(),
        });
        log::info!("profile {id} updated");
        Ok(self.to_descriptor(&metadata))
    }

    pub fn delete(&self, id: &str, force: bool) -> Result<(), KeresError> {
        let active = self.runtime.find_active_runtime_for_profile(id);
        if let Some(active) = active {
            if !force {
                return Err(KeresError::profile_active(id));
            }
            self.runtime.stop_runtime(&active.runtime_id)?;
        }
        if !self.repository.exists(id) {
            return Err(KeresError::profile_not_found(id));
        }
        self.repository.delete(id)?;
        self.environments.delete(id);
        self.events.publish(ProfileEvent::Deleted {
            profile_id: id.to_string(),
        });
        log::info!("profile {id} deleted");
        Ok(())
    }

    /// Launches the profile by creating and starting a runtime bound to it.
    /// The engine preference (including `automatic`) is resolved by the engine
    /// selector; `automatic` picks the best compatible available engine.
    pub fn launch(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launch_with_headless(id, None, false)
    }

    /// Launches without opening the saved startup URL. Used when portable
    /// Cloud login state must be applied before the first navigation.
    pub fn launch_deferred_startup(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launch_with_headless(id, None, true)
    }

    /// Launches a profile with a visible window regardless of the profile's
    /// saved headless preference. Used by the cloud browser, where a headless
    /// process would connect to noVNC as an empty black screen.
    pub fn launch_headed(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launch_with_headless(id, Some(false), false)
    }

    /// Headed launch with no startup URL, so saved login state can be applied
    /// before the cloud browser opens its login page.
    pub fn launch_headed_deferred(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launch_with_headless(id, Some(false), true)
    }

    /// Starts a hidden runtime for background maintenance (for example
    /// applying portable Cloud login state after a pull).
    pub fn launch_headless(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launch_with_headless(id, Some(true), false)
    }

    fn launch_with_headless(
        &self,
        id: &str,
        headless_override: Option<bool>,
        suppress_startup: bool,
    ) -> Result<ProfileDescriptor, KeresError> {
        let metadata = self.repository.load(id)?;
        if self.repository.browser_data_missing(id) {
            return Err(KeresError::profile_data_missing(id));
        }
        // Serialize concurrent launches of the same profile: without this,
        // two rapid invokes both pass the active-runtime check below and
        // spawn two headed browsers on one user-data directory.
        {
            let mut launching = self.launching.lock().expect("launching lock poisoned");
            if !launching.insert(id.to_string()) {
                return Err(KeresError::profile_locked(id));
            }
        }
        let outcome = self.launch_inner(id, &metadata, headless_override, suppress_startup);
        self.launching
            .lock()
            .expect("launching lock poisoned")
            .remove(id);
        outcome
    }

    fn launch_inner(
        &self,
        id: &str,
        metadata: &ProfileMetadata,
        headless_override: Option<bool>,
        suppress_startup: bool,
    ) -> Result<ProfileDescriptor, KeresError> {
        if self.runtime.profile_has_active_runtime(id) {
            return Err(KeresError::profile_locked(id));
        }
        let engine = self.resolve_engine(metadata.engine)?;
        // Compatibility is verified before startup: an incompatible runtime is
        // never launched, and the selector fails explicitly rather than
        // silently switching to another engine.
        self.selector.ensure_launchable(engine)?;
        // Enterprise policy gate (Stage 18): engine allow-list + concurrency
        // caps. Applied after the engine resolves so `automatic` profiles are
        // judged on the engine they would actually launch.
        self.enforce_launch_policy(id, engine)?;
        // Network is resolved for the resolved engine. A profile that requires
        // a proxy can never silently launch direct: resolution fails and the
        // launch is refused (fail-safe, AGENTS.md §51).
        let proxy_url = self.network.resolve_proxy_url(&metadata.network, engine)?;
        let profile_data_dir = self.browser_data_dir(id)?;
        let environment =
            self.environments
                .manifest_for_launch(id, metadata.environment, metadata.engine)?;
        let created = self.runtime.create_runtime_with_browser(
            engine,
            Some(id.to_string()),
            Some(profile_data_dir),
            proxy_url,
            headless_override.unwrap_or(metadata.headless),
            if suppress_startup {
                None
            } else {
                metadata.startup_url.clone()
            },
            Some(environment),
            if engine == Engine::Chromium {
                Some(metadata.chromium_browser.clone())
            } else {
                None
            },
        )?;
        let runtime = self.runtime.start_runtime(&created.runtime_id)?;
        self.publish_runtime_lifecycle(id, &runtime);
        log::info!("profile {id} launched (runtime {})", runtime.runtime_id);
        Ok(self.to_descriptor(metadata))
    }

    /// Stops the profile's active runtime. Idempotent when already stopped.
    pub fn stop(&self, id: &str) -> Result<ProfileDescriptor, KeresError> {
        let metadata = self.repository.load(id)?;
        if let Some(runtime) = self.runtime.find_active_runtime_for_profile(id) {
            self.runtime.stop_runtime(&runtime.runtime_id)?;
            self.events.publish(ProfileEvent::Stopped {
                profile_id: id.to_string(),
            });
            self.events.publish(ProfileEvent::Unlocked {
                profile_id: id.to_string(),
            });
            log::info!("profile {id} stopped");
        }
        Ok(self.to_descriptor(&metadata))
    }

    /// Resolves a profile's browser-data directory — the user-data directory
    /// the browser engine owns. Unknown profiles yield `PROFILE_NOT_FOUND`.
    pub fn browser_data_dir(&self, id: &str) -> Result<std::path::PathBuf, KeresError> {
        if !self.repository.exists(id) {
            return Err(KeresError::profile_not_found(id));
        }
        Ok(self.repository.profile_dir(id)?.join("browser-data"))
    }

    /// The profile's environment manifest (the engine contract). Used by the
    /// runtime-creation command for profile-bound runtimes.
    pub fn environment_manifest(&self, id: &str) -> Result<EnvironmentManifest, KeresError> {
        if !self.repository.exists(id) {
            return Err(KeresError::profile_not_found(id));
        }
        self.environments.manifest(id)
    }

    /// Resolves a profile's engine preference through the engine selector.
    /// Selection never performs I/O; it is a pure decision over the registry.
    fn resolve_engine(&self, engine: ProfileEngine) -> Result<Engine, KeresError> {
        self.selector.resolve(engine)
    }

    // --- Stage 15: opt-in crash recovery ------------------------------------

    /// Reacts to a runtime crash. Restarts the profile's browser only when the
    /// profile explicitly opted in, and only within a conservative hourly
    /// budget. Runs on its own thread so the health monitor never blocks.
    pub(crate) fn consider_auto_restart(self: &Arc<Self>, runtime_id: &str) {
        let profile_id = match self.runtime.get_runtime(runtime_id) {
            Ok(descriptor) => match descriptor.profile_id {
                Some(profile_id) => profile_id,
                None => return, // profile-less runtimes have no policy owner
            },
            Err(_) => return,
        };
        let metadata = match self.repository.load(&profile_id) {
            Ok(metadata) => metadata,
            Err(_) => return,
        };
        if !metadata.auto_restart {
            return;
        }
        if !self.consume_auto_restart_budget(&profile_id) {
            log::warn!(
                "profile {profile_id} exceeded its auto-restart budget; waiting for explicit action"
            );
            self.events.publish(ProfileEvent::AutoRestartExhausted {
                profile_id: profile_id.clone(),
                runtime_id: runtime_id.to_string(),
            });
            return;
        }
        let manager = Arc::clone(self);
        let runtime_id = runtime_id.to_string();
        std::thread::spawn(move || match manager.runtime.recover_runtime(&runtime_id) {
            Ok(descriptor) => {
                log::info!(
                    "profile {} auto-restarted after a crash (runtime {})",
                    profile_id,
                    descriptor.runtime_id
                );
                manager.publish_runtime_lifecycle(&profile_id, &descriptor);
            }
            Err(error) => {
                log::error!("auto-restart of runtime {runtime_id} failed: {error}");
            }
        });
    }

    /// Records an attempt and returns whether the profile still has budget
    /// within the sliding one-hour window.
    fn consume_auto_restart_budget(&self, profile_id: &str) -> bool {
        let now = now_millis();
        let mut budget = self
            .auto_restart_budget
            .lock()
            .expect("auto restart budget lock poisoned");
        let attempts = budget.entry(profile_id.to_string()).or_default();
        attempts.retain(|ms| now.saturating_sub(*ms) < AUTO_RESTART_WINDOW_MS);
        if attempts.len() >= AUTO_RESTART_MAX_ATTEMPTS {
            return false;
        }
        attempts.push(now);
        true
    }

    #[cfg(test)]
    pub fn auto_restart_attempts(&self, profile_id: &str) -> usize {
        self.auto_restart_budget
            .lock()
            .expect("auto restart budget lock poisoned")
            .get(profile_id)
            .map(Vec::len)
            .unwrap_or(0)
    }

    /// Public resolution of an engine preference to the concrete engine the
    /// selector would choose at launch. Used by the network layer to exercise
    /// the same engine path during a network test.
    pub fn resolve_engine_preference(&self, engine: ProfileEngine) -> Result<Engine, KeresError> {
        self.resolve_engine(engine)
    }

    fn publish_runtime_lifecycle(&self, profile_id: &str, runtime: &RuntimeDescriptor) {
        self.events.publish(ProfileEvent::Launched {
            profile_id: profile_id.to_string(),
            runtime_id: runtime.runtime_id.clone(),
        });
        self.events.publish(ProfileEvent::Locked {
            profile_id: profile_id.to_string(),
            runtime_id: runtime.runtime_id.clone(),
        });
    }

    fn to_descriptor(&self, metadata: &ProfileMetadata) -> ProfileDescriptor {
        let (status, runtime_id) = match self.runtime.find_active_runtime_for_profile(&metadata.id)
        {
            Some(runtime) => (
                ProfileState::from_runtime(runtime.state),
                Some(runtime.runtime_id.clone()),
            ),
            None => (ProfileState::Stopped, None),
        };
        let data_dir = self
            .repository
            .profile_dir(&metadata.id)
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        ProfileDescriptor {
            id: metadata.id.clone(),
            name: metadata.name.clone(),
            engine: metadata.engine,
            environment: metadata.environment,
            network: metadata.network.clone(),
            startup_url: metadata.startup_url.clone(),
            headless: metadata.headless,
            auto_restart: metadata.auto_restart,
            chromium_browser: metadata.chromium_browser.clone(),
            status,
            runtime_id,
            error: None,
            data_dir,
            created_at_ms: metadata.created_at_ms,
            updated_at_ms: metadata.updated_at_ms,
        }
    }

    /// Builds a minimal descriptor for a profile whose metadata could not be
    /// read, so it can be shown with an explicit error instead of disappearing.
    fn error_descriptor(&self, id: &str, error_code: &str) -> ProfileDescriptor {
        let data_dir = self
            .repository
            .profile_dir(id)
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        ProfileDescriptor {
            id: id.to_string(),
            name: format!("{id} (unreadable)"),
            engine: ProfileEngine::Automatic,
            environment: ProfileEnvironment::Standard,
            network: ProfileNetwork::default(),
            startup_url: None,
            headless: false,
            auto_restart: false,
            chromium_browser: String::new(),
            status: ProfileState::Error,
            runtime_id: None,
            error: Some(error_code.to_string()),
            data_dir,
            created_at_ms: 0,
            updated_at_ms: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::InMemoryCredentialStore;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    use crate::profile::model::{NetworkMode, ProxyAuth, ProxyConfig, ProxyProtocol};
    use crate::runtime::dummy_provider::DummyProvider;
    use crate::runtime::events::EventBus;
    use crate::runtime::health::HealthMonitor;
    use crate::runtime::model::ResourceLimits;
    use crate::runtime::provider::ProviderRegistry;
    use crate::runtime::registry::RuntimeRegistry;
    use std::time::Duration;

    /// Test selector matching the test environment: `automatic` resolves to
    /// Chromium, matching the `DummyProvider` registration.
    struct StubSelector;

    impl EngineSelector for StubSelector {
        fn resolve(&self, preference: ProfileEngine) -> Result<Engine, KeresError> {
            match preference {
                ProfileEngine::Chromium => Ok(Engine::Chromium),
                ProfileEngine::Gecko => Ok(Engine::Gecko),
                ProfileEngine::Camoufox => Ok(Engine::Camoufox),
                ProfileEngine::Automatic => Ok(Engine::Chromium),
            }
        }

        fn ensure_launchable(&self, _engine: Engine) -> Result<(), KeresError> {
            Ok(())
        }
    }

    fn test_manager() -> (Arc<ProfileManager>, tempfile::TempDir, Arc<ProfileEventBus>) {
        let temp = tempfile::tempdir().unwrap();
        let repository = ProfileRepository::new(temp.path().join("profiles"));
        repository.ensure_root().unwrap();

        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(DummyProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        let runtime = RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            ResourceLimits::default(),
        );

        let profile_events = Arc::new(ProfileEventBus::new());
        let environment_runtime = Arc::clone(&runtime);
        let environments = Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(temp.path().join("profiles")),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        ));
        let network = Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        ));
        let manager = Arc::new(ProfileManager::new(
            repository,
            Arc::clone(&profile_events),
            runtime,
            Arc::new(StubSelector),
            environments,
            network,
        ));
        (manager, temp, profile_events)
    }

    fn create_request(name: &str) -> CreateProfileRequest {
        CreateProfileRequest {
            name: name.to_string(),
            ..Default::default()
        }
    }

    fn subscribe(bus: &Arc<ProfileEventBus>) -> Arc<std::sync::Mutex<Vec<ProfileEvent>>> {
        let received = Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        received
    }

    fn corrupt_metadata(manager: &ProfileManager, id: &str) {
        let path = manager
            .repository
            .profile_dir(id)
            .unwrap()
            .join("metadata")
            .join("profile.json");
        std::fs::write(&path, "garbage{").unwrap();
    }

    #[test]
    fn create_persists_and_returns_descriptor() {
        let (manager, _temp, _bus) = test_manager();
        let descriptor = manager.create(&create_request("Marketing")).unwrap();
        assert!(descriptor.id.starts_with("profile_"));
        assert_eq!(descriptor.name, "Marketing");
        assert_eq!(descriptor.status, ProfileState::Stopped);
        assert_eq!(descriptor.engine, ProfileEngine::Automatic);
        assert_eq!(descriptor.environment, ProfileEnvironment::Standard);
        assert_eq!(descriptor.network.mode, NetworkMode::Direct);
        assert!(!descriptor.headless);
        assert!(manager.get(&descriptor.id).is_ok());
        assert!(manager.get(&descriptor.id).is_ok());
    }

    #[test]
    fn create_applies_explicit_options() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "Proxy profile".to_string(),
            engine: Some(ProfileEngine::Chromium),
            environment: Some(ProfileEnvironment::Private),
            appearance: None,
            device: None,
            network: Some(proxy_network(ProxyProtocol::Socks5, ProxyAuth::None)),
            headless: Some(true),
            startup_url: Some("https://example.com".to_string()),
            auto_restart: None,
                chromium_browser: None,
            };
        let descriptor = manager.create(&request).unwrap();
        assert_eq!(descriptor.engine, ProfileEngine::Chromium);
        assert_eq!(descriptor.environment, ProfileEnvironment::Private);
        assert_eq!(descriptor.network.mode, NetworkMode::Proxy);
        assert_eq!(
            descriptor.network.proxy.as_ref().unwrap().host,
            "proxy.example.com"
        );
        assert!(descriptor.headless);
        assert_eq!(
            descriptor.startup_url.as_deref(),
            Some("https://example.com")
        );
    }

    #[test]
    fn create_with_mobile_device_and_android_pin() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "Phone".to_string(),
            engine: Some(ProfileEngine::Chromium),
            environment: Some(ProfileEnvironment::Standard),
            appearance: Some("android".to_string()),
            device: Some("mobile".to_string()),
            network: None,
            headless: None,
            startup_url: None,
            auto_restart: None,
                chromium_browser: None,
            };
        let descriptor = manager.create(&request).unwrap();
        let environment = manager.environments.get(&descriptor.id).unwrap();
        assert_eq!(environment.os.device_class, "mobile");
        assert_eq!(environment.os.target_os, "android");
        assert!(environment.display.width <= 428);
        let ua = environment.browser.user_agent.unwrap();
        assert!(ua.contains("Android 14") && ua.contains("Mobile"));
    }

    #[test]
    fn create_with_incoherent_device_and_os_fails_without_profile() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "Impossible".to_string(),
            engine: None,
            environment: None,
            appearance: Some("windows".to_string()),
            device: Some("mobile".to_string()),
            network: None,
            headless: None,
            startup_url: None,
            auto_restart: None,
                chromium_browser: None,
            };
        let error = manager.create(&request).unwrap_err();
        assert_eq!(error.code, "ENVIRONMENT_GENERATION_FAILED");
        // The half-created profile is rolled back.
        assert!(manager.list().is_empty());
    }

    #[test]
    fn create_rejects_invalid_input() {
        let (manager, _temp, _bus) = test_manager();
        assert_eq!(
            manager.create(&create_request("  ")).unwrap_err().code,
            "INVALID_PROFILE"
        );
        let bad_url = CreateProfileRequest {
            name: "x".to_string(),
            startup_url: Some("file:///etc/passwd".to_string()),
            ..Default::default()
            };
        assert_eq!(
            manager.create(&bad_url).unwrap_err().code,
            "INVALID_PROFILE"
        );
    }

    #[test]
    fn get_missing_profile_is_not_found() {
        let (manager, _temp, _bus) = test_manager();
        assert_eq!(
            manager.get("profile_missing").unwrap_err().code,
            "PROFILE_NOT_FOUND"
        );
    }

    #[test]
    fn list_returns_sorted_profiles() {
        let (manager, _temp, _bus) = test_manager();
        let _old = manager.create(&create_request("Beta")).unwrap();
        // Guarantee a distinct created_at_ms so ordering is deterministic.
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _new = manager.create(&create_request("Alpha")).unwrap();
        let profiles = manager.list();
        assert_eq!(profiles.len(), 2);
        // Newest first: the just-created profile is the first card.
        let names: Vec<String> = profiles.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, vec!["Alpha", "Beta"]);
    }

    #[test]
    fn list_reports_corrupt_profiles_as_error() {
        let (manager, _temp, _bus) = test_manager();
        let good = manager.create(&create_request("Good")).unwrap();
        let bad = manager.create(&create_request("Bad")).unwrap();
        corrupt_metadata(&manager, &bad.id);
        let profiles = manager.list();
        assert_eq!(profiles.len(), 2);
        let bad_descriptor = profiles.iter().find(|p| p.id == bad.id).unwrap();
        assert_eq!(bad_descriptor.status, ProfileState::Error);
        assert_eq!(
            bad_descriptor.error.as_deref(),
            Some("PROFILE_DATA_CORRUPTED")
        );
        let good_descriptor = profiles.iter().find(|p| p.id == good.id).unwrap();
        assert_eq!(good_descriptor.status, ProfileState::Stopped);
        assert!(good_descriptor.error.is_none());
    }

    #[test]
    fn update_persists_changes() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Marketing")).unwrap();
        let request = UpdateProfileRequest {
            name: Some("Ads".to_string()),
            engine: Some(ProfileEngine::Gecko),
            headless: Some(true),
            ..Default::default()
            };
        let updated = manager.update(&created.id, &request).unwrap();
        assert_eq!(updated.name, "Ads");
        assert_eq!(updated.engine, ProfileEngine::Gecko);
        assert!(updated.headless);
        let reloaded = manager.get(&created.id).unwrap();
        assert_eq!(reloaded.name, "Ads");
    }

    #[test]
    fn update_can_clear_startup_url() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "x".to_string(),
            startup_url: Some("https://example.com".to_string()),
            ..Default::default()
            };
        let created = manager.create(&request).unwrap();
        assert!(created.startup_url.is_some());
        let updated = manager
            .update(
                &created.id,
                &UpdateProfileRequest {
                    clear_startup_url: Some(true),
                    ..Default::default()
            },
            )
            .unwrap();
        assert!(updated.startup_url.is_none());
    }

    #[test]
    fn update_is_refused_while_active() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Marketing")).unwrap();
        manager.launch(&created.id).unwrap();
        let error = manager
            .update(
                &created.id,
                &UpdateProfileRequest {
                    name: Some("Renamed".to_string()),
                    ..Default::default()
            },
            )
            .unwrap_err();
        assert_eq!(error.code, "PROFILE_ACTIVE");
        manager.runtime.shutdown_all();
    }

    #[test]
    fn delete_refuses_while_active_unless_forced() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Marketing")).unwrap();
        manager.launch(&created.id).unwrap();
        assert_eq!(
            manager.delete(&created.id, false).unwrap_err().code,
            "PROFILE_ACTIVE"
        );
        manager.delete(&created.id, true).unwrap();
        assert!(manager.get(&created.id).is_err());
        assert!(
            !manager.runtime.profile_has_active_runtime(&created.id),
            "force delete must stop the runtime"
        );
        manager.runtime.shutdown_all();
    }

    #[test]
    fn delete_removes_only_the_target_profile() {
        let (manager, _temp, _bus) = test_manager();
        let a = manager.create(&create_request("A")).unwrap();
        let b = manager.create(&create_request("B")).unwrap();
        manager.delete(&a.id, false).unwrap();
        assert!(manager.get(&a.id).is_err());
        assert!(manager.get(&b.id).is_ok());
    }

    #[test]
    fn delete_missing_profile_is_not_found() {
        let (manager, _temp, _bus) = test_manager();
        assert_eq!(
            manager.delete("profile_missing", false).unwrap_err().code,
            "PROFILE_NOT_FOUND"
        );
    }

    #[test]
    fn launch_binds_a_runtime_and_stop_releases_it() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Marketing")).unwrap();
        let launched = manager.launch(&created.id).unwrap();
        assert_eq!(launched.status, ProfileState::Running);
        assert!(launched.runtime_id.is_some());
        assert!(manager.runtime.profile_has_active_runtime(&created.id));

        let stopped = manager.stop(&created.id).unwrap();
        assert_eq!(stopped.status, ProfileState::Stopped);
        assert!(stopped.runtime_id.is_none());
        assert!(!manager.runtime.profile_has_active_runtime(&created.id));
        manager.runtime.shutdown_all();
    }

    fn proxy_network(protocol: ProxyProtocol, auth: ProxyAuth) -> ProfileNetwork {
        ProfileNetwork {
            mode: NetworkMode::Proxy,
            proxy: Some(ProxyConfig {
                protocol,
                host: "proxy.example.com".to_string(),
                port: 8080,
                auth,
            }),
            dns_mode: crate::profile::model::DnsMode::Automatic,
        }
    }

    #[test]
    fn launch_applies_proxy_for_chromium() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "Proxied".to_string(),
            engine: Some(ProfileEngine::Chromium),
            network: Some(proxy_network(ProxyProtocol::Socks5, ProxyAuth::None)),
            ..Default::default()
            };
        let created = manager.create(&request).unwrap();
        let launched = manager.launch(&created.id).unwrap();
        let runtime_id = launched.runtime_id.clone().unwrap();
        assert_eq!(
            manager
                .runtime
                .runtime_proxy_url(&runtime_id)
                .unwrap()
                .as_deref(),
            Some("socks5://proxy.example.com:8080")
        );
        manager.runtime.shutdown_all();
    }

    #[test]
    fn launch_refuses_gecko_proxy_authentication() {
        let (manager, _temp, _bus) = test_manager();
        manager
            .network
            .store_credentials(Some("cred_1"), "user", "secret")
            .unwrap();
        let network = proxy_network(
            ProxyProtocol::Http,
            ProxyAuth::Credentials {
                credential_id: "cred_1".to_string(),
            },
        );
        let request = CreateProfileRequest {
            name: "GeckoAuth".to_string(),
            engine: Some(ProfileEngine::Gecko),
            network: Some(network),
            ..Default::default()
            };
        let created = manager.create(&request).unwrap();
        let error = manager.launch(&created.id).unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNSUPPORTED");
        assert!(!manager.runtime.profile_has_active_runtime(&created.id));
    }

    #[test]
    fn launch_refuses_proxy_with_missing_credential() {
        let (manager, _temp, _bus) = test_manager();
        let network = proxy_network(
            ProxyProtocol::Http,
            ProxyAuth::Credentials {
                credential_id: "cred_missing".to_string(),
            },
        );
        let request = CreateProfileRequest {
            name: "MissingCred".to_string(),
            engine: Some(ProfileEngine::Chromium),
            network: Some(network),
            ..Default::default()
            };
        let created = manager.create(&request).unwrap();
        let error = manager.launch(&created.id).unwrap_err();
        assert_eq!(error.code, "NETWORK_CREDENTIAL_NOT_FOUND");
        assert!(!manager.runtime.profile_has_active_runtime(&created.id));
    }

    #[test]
    fn incomplete_proxy_config_is_rejected_at_create() {
        let (manager, _temp, _bus) = test_manager();
        let request = CreateProfileRequest {
            name: "BrokenProxy".to_string(),
            engine: Some(ProfileEngine::Chromium),
            network: Some(ProfileNetwork {
                mode: NetworkMode::Proxy,
                proxy: None,
                dns_mode: crate::profile::model::DnsMode::Automatic,
            }),
            ..Default::default()
            };
        let error = manager.create(&request).unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }

    #[test]
    fn proxy_never_leaks_between_profiles() {
        let (manager, _temp, _bus) = test_manager();
        let proxied = CreateProfileRequest {
            name: "Proxied".to_string(),
            engine: Some(ProfileEngine::Chromium),
            network: Some(proxy_network(ProxyProtocol::Socks5, ProxyAuth::None)),
            ..Default::default()
            };
        let direct = CreateProfileRequest {
            name: "Direct".to_string(),
            engine: Some(ProfileEngine::Chromium),
            network: None,
            ..Default::default()
            };
        let a = manager.create(&proxied).unwrap();
        let b = manager.create(&direct).unwrap();
        let launched_a = manager.launch(&a.id).unwrap();
        let launched_b = manager.launch(&b.id).unwrap();
        assert_eq!(
            manager
                .runtime
                .runtime_proxy_url(launched_a.runtime_id.as_ref().unwrap())
                .unwrap()
                .as_deref(),
            Some("socks5://proxy.example.com:8080")
        );
        assert_eq!(
            manager
                .runtime
                .runtime_proxy_url(launched_b.runtime_id.as_ref().unwrap())
                .unwrap(),
            None
        );
        manager.runtime.shutdown_all();
    }

    #[test]
    fn launching_a_locked_profile_is_rejected() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Marketing")).unwrap();
        manager.launch(&created.id).unwrap();
        let error = manager.launch(&created.id).unwrap_err();
        assert_eq!(error.code, "PROFILE_LOCKED");
        manager.runtime.shutdown_all();
    }

    #[test]
    fn concurrent_launches_of_one_profile_spawn_only_once() {
        // Regression test for the headed double-launch flash: two rapid
        // invokes used to both pass the active-runtime check and spawn two
        // browsers on the same user-data directory (the loser flashes a
        // window and exits via Chromium singleton forwarding). Exactly one
        // launch must win; the rest get PROFILE_LOCKED.
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Racy")).unwrap();
        let profile_id = created.id.clone();
        let outcomes: Vec<_> = std::thread::scope(|scope| {
            (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        manager
                            .launch(&profile_id)
                            .map(|_| ())
                            .map_err(|error| error.code.to_string())
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| handle.join().expect("launch thread panicked"))
                .collect()
        });
        let wins = outcomes.iter().filter(|result| result.is_ok()).count();
        assert_eq!(wins, 1, "expected exactly one winning launch: {outcomes:?}");
        for result in &outcomes {
            if let Err(code) = result {
                assert_eq!(code, "PROFILE_LOCKED");
            }
        }
        manager.runtime.shutdown_all();
    }

    #[test]
    fn automatic_engine_resolves_to_a_provider() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Auto")).unwrap();
        assert_eq!(created.engine, ProfileEngine::Automatic);
        let launched = manager.launch(&created.id).unwrap();
        assert_eq!(launched.status, ProfileState::Running);
        manager.runtime.shutdown_all();
    }

    #[test]
    fn stop_is_idempotent() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Idle")).unwrap();
        let stopped = manager.stop(&created.id).unwrap();
        assert_eq!(stopped.status, ProfileState::Stopped);
    }

    #[test]
    fn auto_restart_budget_allows_three_then_stops() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Budget")).unwrap();
        assert!(manager.consume_auto_restart_budget(&created.id));
        assert!(manager.consume_auto_restart_budget(&created.id));
        assert!(manager.consume_auto_restart_budget(&created.id));
        assert!(!manager.consume_auto_restart_budget(&created.id));
        assert_eq!(manager.auto_restart_attempts(&created.id), 3);
    }

    #[test]
    fn auto_restart_is_ignored_without_opt_in() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("NoAuto")).unwrap();
        manager.launch(&created.id).unwrap();

        // Simulate exactly what the health monitor produces on a crash.
        let runtime = manager
            .runtime
            .find_active_runtime_for_profile(&created.id)
            .unwrap();
        manager.runtime.simulate_crash(&runtime.runtime_id).unwrap();

        manager.consider_auto_restart(&runtime.runtime_id);
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(
            manager.auto_restart_attempts(&created.id),
            0,
            "opt-out profiles must never be auto-restarted"
        );
        manager.runtime.shutdown_all();
    }

    #[test]
    fn opted_in_profile_recovers_after_a_crash() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager
            .create(&CreateProfileRequest {
                name: "AutoRestart".to_string(),
                auto_restart: Some(true),
                ..Default::default()
            })
            .unwrap();
        manager.launch(&created.id).unwrap();
        let runtime_id = manager
            .runtime
            .find_active_runtime_for_profile(&created.id)
            .map(|descriptor| descriptor.runtime_id)
            .unwrap();

        manager.runtime.simulate_crash(&runtime_id).unwrap();
        manager.consider_auto_restart(&runtime_id);

        // The recovery runs on its own thread; the attempt is recorded
        // synchronously but the relaunch lands asynchronously, so wait for
        // the visible outcome rather than the bookkeeping.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let running = manager
                .get(&created.id)
                .map(|descriptor| descriptor.status == ProfileState::Running)
                .unwrap_or(false);
            if running {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "profile never returned to Running after auto-restart"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            manager.auto_restart_attempts(&created.id) > 0,
            "the attempt should have been recorded"
        );
        manager.runtime.shutdown_all();
    }

    #[test]
    fn missing_browser_data_is_reported() {
        let (manager, _temp, _bus) = test_manager();
        let created = manager.create(&create_request("Broken")).unwrap();
        let data_dir = manager
            .repository
            .profile_dir(&created.id)
            .unwrap()
            .join("browser-data");
        std::fs::remove_dir_all(&data_dir).unwrap();
        assert_eq!(
            manager.get(&created.id).unwrap_err().code,
            "PROFILE_DATA_MISSING"
        );
        let descriptor = manager
            .list()
            .into_iter()
            .find(|p| p.id == created.id)
            .unwrap();
        assert_eq!(descriptor.status, ProfileState::Error);
        assert_eq!(descriptor.error.as_deref(), Some("PROFILE_DATA_MISSING"));
    }

    #[test]
    fn create_publishes_event() {
        let (manager, _temp, bus) = test_manager();
        let received = subscribe(&bus);
        let created = manager.create(&create_request("Marketing")).unwrap();
        let events = received.lock().unwrap();
        assert!(events.contains(&ProfileEvent::Created {
            profile_id: created.id.clone()
        }));
    }

    #[test]
    fn lifecycle_publishes_events() {
        let (manager, _temp, bus) = test_manager();
        let received = subscribe(&bus);
        let created = manager.create(&create_request("Marketing")).unwrap();
        let launched = manager.launch(&created.id).unwrap();
        let runtime_id = launched.runtime_id.clone().unwrap();
        manager.stop(&created.id).unwrap();
        manager.delete(&created.id, false).unwrap();

        let events = received.lock().unwrap();
        assert!(events.contains(&ProfileEvent::Launched {
            profile_id: created.id.clone(),
            runtime_id: runtime_id.clone(),
        }));
        assert!(events.contains(&ProfileEvent::Locked {
            profile_id: created.id.clone(),
            runtime_id: runtime_id.clone(),
        }));
        assert!(events.contains(&ProfileEvent::Stopped {
            profile_id: created.id.clone()
        }));
        assert!(events.contains(&ProfileEvent::Unlocked {
            profile_id: created.id.clone()
        }));
        assert!(events.contains(&ProfileEvent::Deleted {
            profile_id: created.id.clone()
        }));
        manager.runtime.shutdown_all();
    }

    #[test]
    fn profiles_survive_manager_recreation() {
        let (manager, temp, _bus) = test_manager();
        let created = manager.create(&create_request("Persistent")).unwrap();
        drop(manager);

        let repository = ProfileRepository::new(temp.path().join("profiles"));
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(DummyProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        let runtime = RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            ResourceLimits::default(),
        );
        let environment_runtime = Arc::clone(&runtime);
        let environments = Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(temp.path().join("profiles")),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        ));
        let network = Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        ));
        let reloaded = ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            runtime,
            Arc::new(StubSelector),
            environments,
            network,
        );
        let descriptor = reloaded.get(&created.id).unwrap();
        assert_eq!(descriptor.name, "Persistent");
        assert_eq!(descriptor.status, ProfileState::Stopped);
    }
}
