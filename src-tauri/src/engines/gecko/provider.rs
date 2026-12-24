//! Gecko engine provider implementing the shared runtime contract.
//!
//! The provider is the only place the runtime layer meets Gecko specifics: it
//! resolves an executable, prepares the profile, launches the process, and
//! reports its BiDi endpoint. Spawning never downloads anything; it only uses
//! runtimes that already exist (installed or discovered).
//!
//! Credentialed SOCKS5 proxies are bridged to a local credential-free endpoint
//! (see [`SocksBridgeMap`]) so the browser never receives credentials, then
//! handed to the profile as plain preferences.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::engines::common::readiness::AdaptivePoll;
use crate::engines::common::resolution_cache::ResolutionCache;
use crate::engines::gecko::bidi;
use crate::engines::gecko::capabilities::gecko_capabilities;
use crate::engines::gecko::launcher::{self, LaunchSpec};
use crate::engines::gecko::manager::GeckoRuntimeManager;
use crate::engines::gecko::profile_adapter;
use crate::errors::KeresError;
use crate::network::socks_bridge::SocksBridgeMap;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig, RuntimeEndpoint};
use crate::runtime::pidfile::{self, PidRecord};
use crate::runtime::process::ManagedProcess;
use crate::runtime::provider::{RuntimeProvider, SpawnedRuntime};

pub struct GeckoProvider {
    manager: GeckoRuntimeManager,
    bridges: SocksBridgeMap,
    /// Memoized executable discovery (Stage 15). Invalidated by engine_install.
    resolution: std::sync::Arc<ResolutionCache>,
}

impl GeckoProvider {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self {
            manager: GeckoRuntimeManager::new(runtime_dir),
            bridges: SocksBridgeMap::new(),
            resolution: ResolutionCache::new(Engine::Gecko),
        }
    }

    pub fn manager(&self) -> &GeckoRuntimeManager {
        &self.manager
    }

    fn resolved_executable(&self) -> Result<crate::engines::ResolvedExecutable, KeresError> {
        self.resolution
            .get_or_resolve(|| self.manager.resolve_executable())
    }

    /// Writes the PID record used by the startup orphan sweep (Stage 15).
    fn write_pid_record(&self, config: &RuntimeConfig, pid: u32, exe: &Path) {
        let record = PidRecord::new(
            &config.runtime_id,
            Engine::Gecko,
            config.profile_id.as_deref(),
            pid,
            exe,
        );
        if let Err(error) = pidfile::write(&self.manager.pid_file_dir(), &record) {
            log::warn!(
                "unable to write pid record for runtime {}: {error}",
                config.runtime_id
            );
        }
    }
}

impl RuntimeProvider for GeckoProvider {
    fn id(&self) -> &str {
        "gecko"
    }

    fn family(&self) -> Engine {
        Engine::Gecko
    }

    fn version(&self) -> String {
        self.resolved_executable()
            .map(|resolved| resolved.version)
            .unwrap_or_else(|_| "not-installed".to_string())
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        gecko_capabilities()
    }

    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
        let launch_started = Instant::now();
        let resolved = self.resolved_executable()?;
        let resolve_elapsed = launch_started.elapsed();

        // Profile-bound runtimes use the profile's browser-data directory as
        // the Firefox profile; profile-less runtimes use a throwaway scratch
        // directory.
        let profile_dir = match &config.profile_data_dir {
            Some(dir) => dir.clone(),
            None => self.manager.scratch_dir(&config.runtime_id),
        };
        std::fs::create_dir_all(&profile_dir).map_err(|error| {
            KeresError::engine_startup_failed(format!(
                "unable to create profile directory {}: {error}",
                profile_dir.display()
            ))
        })?;
        // Credentialed SOCKS5 is bridged to a local credential-free endpoint;
        // the browser only ever receives plain proxy preferences.
        let proxy_url = self
            .bridges
            .resolve(&config.runtime_id, &config.proxy_url)?;
        profile_adapter::write_profile_prefs(
            &profile_dir,
            config.environment.as_ref(),
            proxy_url.as_deref(),
        )?;
        if let Some(downloads) = config.downloads_dir.as_deref() {
            crate::engines::common::browser_downloads::append_gecko_download_prefs(
                &profile_dir,
                downloads,
            )
            .map_err(|error| {
                KeresError::engine_startup_failed(format!(
                    "unable to set the Downloads folder: {error}"
                ))
            })?;
        }
        profile_adapter::append_gecko_cloud_mobile_prefs(&profile_dir)?;

        let port = launcher::pick_free_port()?;
        let prepare_elapsed = launch_started.elapsed() - resolve_elapsed;
        let spec = LaunchSpec {
            executable: resolved.path.clone(),
            profile_dir: profile_dir.clone(),
            port,
            headless: config.headless,
            startup_url: config.startup_url.clone(),
        };
        let spawn_and_readiness_started = Instant::now();
        let mut command = launcher::build_launch_command(&spec);
        let mut process =
            ManagedProcess::spawn(format!("gecko-{}", config.runtime_id), &mut command)?;

        let endpoint = RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port,
            address: format!("ws://127.0.0.1:{port}/session"),
        };

        // A process that exits during startup is a launch failure, not a
        // running browser. Readiness means the BiDi debug port answers, with
        // adaptive pacing (Stage 15).
        let startup_timeout = std::env::var("KERES_INTERACTIVE_STARTUP_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(config.resource_limits.startup_timeout_ms);
        let deadline = Instant::now() + Duration::from_millis(startup_timeout);
        let mut poll = AdaptivePoll::new();
        loop {
            if process.poll().is_some() {
                return Err(KeresError::engine_startup_failed(
                    "the browser process exited during startup",
                ));
            }
            if bidi::status::is_endpoint_ready(&endpoint) {
                log::info!(
                    "gecko runtime {} ready at {}",
                    config.runtime_id,
                    endpoint.address
                );
                crate::runtime::metrics::global().record_launch(
                    Engine::Gecko,
                    &resolved.source.to_string(),
                    resolve_elapsed.as_millis() as u64,
                    prepare_elapsed.as_millis() as u64,
                    spawn_and_readiness_started.elapsed().as_millis() as u64,
                );
                self.write_pid_record(config, process.pid, &resolved.path);
                return Ok(SpawnedRuntime {
                    process,
                    endpoint: Some(endpoint),
                });
            }
            if Instant::now() >= deadline {
                return Err(KeresError::engine_startup_timeout(&config.runtime_id));
            }
            poll.sleep();
        }
    }

    /// Removes the throwaway profile directory of a profile-less runtime.
    ///
    /// A force-terminated browser's child processes can still hold file
    /// handles while they shut down, so removal is retried for a short window
    /// before giving up.
    fn cleanup(&self, runtime_id: &str) {
        self.bridges.stop(runtime_id);
        pidfile::remove(&self.manager.pid_file_dir(), runtime_id);
        let scratch = self.manager.scratch_dir(runtime_id);
        if !scratch.is_dir() {
            return;
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            match std::fs::remove_dir_all(&scratch) {
                Ok(()) => return,
                Err(error) => {
                    if !scratch.is_dir() || Instant::now() >= deadline {
                        log::warn!(
                            "unable to remove scratch directory {}: {error}",
                            scratch.display()
                        );
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::model::ResourceLimits;

    fn provider(temp: &tempfile::TempDir) -> GeckoProvider {
        GeckoProvider::new(temp.path().join("runtimes"))
    }

    fn config(runtime_id: &str) -> RuntimeConfig {
        RuntimeConfig {
            runtime_id: runtime_id.to_string(),
            engine: Engine::Gecko,
            profile_id: None,
            profile_data_dir: None,
            proxy_url: None,
            headless: false,
            startup_url: None,
            environment: None,
            downloads_dir: None,
            chromium_browser: None,
            resource_limits: ResourceLimits::default(),
        }
    }

    #[test]
    fn provider_reports_bidi_capabilities() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.id(), "gecko");
        assert_eq!(provider.family(), Engine::Gecko);
        let caps = provider.capabilities();
        assert_eq!(caps.protocol, "bidi");
        assert!(caps.automation);
    }

    #[test]
    fn provider_version_is_not_installed_by_default() {
        // Hermetic: force resolution to fail via the env override so the test
        // does not depend on browsers installed on the machine.
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.version(), "not-installed");
    }

    #[test]
    fn spawn_without_runtime_is_structured_error() {
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        let error = provider.spawn(&config("rt_1")).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn cleanup_removes_scratch_directory() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        let scratch = provider.manager().scratch_dir("rt_1");
        std::fs::create_dir_all(&scratch).unwrap();
        provider.cleanup("rt_1");
        assert!(!scratch.exists());
    }

    #[test]
    fn cleanup_is_idempotent_for_missing_directories() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        provider.cleanup("never_created");
    }

    /// Live end-to-end check: launch a real Firefox headlessly, wait for BiDi
    /// readiness, open a session and list contexts, then stop it and verify the
    /// throwaway profile directory is removed.
    ///
    /// This needs a resolvable runtime (installed, `KERES_GECKO_PATH`, or a
    /// system Firefox) so it is skipped by default. Set `KERES_TEST_GECKO=1`
    /// to enable it.
    #[test]
    fn launches_headless_gecko_and_discovers_bidi_endpoint() {
        if std::env::var_os("KERES_TEST_GECKO").is_none() {
            eprintln!("skipping: set KERES_TEST_GECKO=1 to run the live Gecko integration test");
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        if provider.version() == "not-installed" {
            eprintln!("skipping: no Gecko runtime resolvable on this machine");
            return;
        }

        let mut config = config("it_launch");
        config.headless = true;
        let mut spawned = provider.spawn(&config).expect("spawn should succeed");

        let endpoint = spawned.endpoint.clone().expect("BiDi endpoint discovered");
        assert_eq!(endpoint.protocol, "bidi");
        assert!(spawned.process.is_alive());

        let status = tauri::async_runtime::block_on(bidi::status::probe(&endpoint))
            .expect("BiDi status probe should succeed");
        assert_eq!(status.browser_name, "firefox");
        assert!(!status.browser_version.is_empty());
        assert!(status.user_agent.contains("Firefox"));
        assert!(!status.contexts.is_empty());

        spawned
            .process
            .terminate()
            .expect("terminate should succeed");
        provider.cleanup("it_launch");
        assert!(!provider.manager().scratch_dir("it_launch").exists());
    }

    /// Live cross-engine automation contract over real Gecko BiDi.
    #[test]
    fn automation_contract_over_real_gecko() {
        if std::env::var_os("KERES_TEST_GECKO").is_none() {
            eprintln!("skipping: set KERES_TEST_GECKO=1 to run the live automation contract");
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        if provider.version() == "not-installed" {
            eprintln!("skipping: no Gecko runtime resolvable on this machine");
            return;
        }
        let mut config = config("it_automation");
        config.headless = true;
        let mut spawned = provider.spawn(&config).expect("spawn should succeed");
        let endpoint = spawned.endpoint.clone().expect("BiDi endpoint discovered");
        crate::engines::common::live_automation::run_automation_contract(
            crate::runtime::model::Engine::Gecko,
            &endpoint,
        )
        .expect("automation contract should pass on Gecko");
        spawned
            .process
            .terminate()
            .expect("terminate should succeed");
        provider.cleanup("it_automation");
    }
}
