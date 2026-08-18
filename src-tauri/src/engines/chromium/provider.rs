//! Chromium engine provider implementing the shared runtime contract.
//!
//! The provider is the only place the runtime layer meets Chromium specifics:
//! it resolves an executable, launches the process, and reports its CDP
//! endpoint. Spawning never downloads anything; it only uses runtimes that
//! already exist (installed or discovered).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::engines::chromium::capabilities::chromium_capabilities;
use crate::engines::chromium::cdp;
use crate::engines::chromium::launcher::{self, LaunchSpec};
use crate::engines::chromium::manager::ChromiumRuntimeManager;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig, RuntimeEndpoint};
use crate::runtime::process::ManagedProcess;
use crate::runtime::provider::{RuntimeProvider, SpawnedRuntime};

pub struct ChromiumProvider {
    manager: ChromiumRuntimeManager,
}

impl ChromiumProvider {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self {
            manager: ChromiumRuntimeManager::new(runtime_dir),
        }
    }

    pub fn manager(&self) -> &ChromiumRuntimeManager {
        &self.manager
    }
}

impl RuntimeProvider for ChromiumProvider {
    fn id(&self) -> &str {
        "chromium"
    }

    fn family(&self) -> Engine {
        Engine::Chromium
    }

    fn version(&self) -> String {
        self.manager
            .resolve_executable()
            .map(|resolved| resolved.version)
            .unwrap_or_else(|_| "not-installed".to_string())
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        chromium_capabilities()
    }

    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
        let resolved = self.manager.resolve_executable()?;

        // Profile-bound runtimes use the profile's browser-data directory;
        // profile-less runtimes use a throwaway scratch directory.
        let user_data_dir = match &config.profile_data_dir {
            Some(dir) => dir.clone(),
            None => self.manager.scratch_dir(&config.runtime_id),
        };
        std::fs::create_dir_all(&user_data_dir).map_err(|error| {
            KeresError::engine_startup_failed(format!(
                "unable to create user-data directory {}: {error}",
                user_data_dir.display()
            ))
        })?;

        let port = launcher::pick_free_port()?;
        let spec = LaunchSpec {
            executable: resolved.path,
            user_data_dir: user_data_dir.clone(),
            port,
            headless: config.headless,
            proxy: config.proxy_url.clone(),
            startup_url: config.startup_url.clone(),
            environment: config.environment.clone(),
        };
        let mut command = launcher::build_launch_command(&spec);
        let mut process =
            ManagedProcess::spawn(format!("chromium-{}", config.runtime_id), &mut command)?;

        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port,
            address: format!("http://127.0.0.1:{port}"),
        };

        // A process that exits during startup is a launch failure, not a
        // running browser. Readiness means the devtools endpoint answers.
        let deadline =
            Instant::now() + Duration::from_millis(config.resource_limits.startup_timeout_ms);
        loop {
            if process.poll().is_some() {
                return Err(KeresError::engine_startup_failed(
                    "the browser process exited during startup",
                ));
            }
            if cdp::status::is_endpoint_ready(&endpoint) {
                log::info!(
                    "chromium runtime {} ready at {}",
                    config.runtime_id,
                    endpoint.address
                );
                return Ok(SpawnedRuntime {
                    process,
                    endpoint: Some(endpoint),
                });
            }
            if Instant::now() >= deadline {
                return Err(KeresError::engine_startup_timeout(&config.runtime_id));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Removes the throwaway user-data directory of a profile-less runtime.
    ///
    /// A force-terminated browser's child processes can still hold file
    /// handles while they shut down, so removal is retried for a short window
    /// before giving up.
    fn cleanup(&self, runtime_id: &str) {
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

    fn provider(temp: &tempfile::TempDir) -> ChromiumProvider {
        ChromiumProvider::new(temp.path().join("runtimes"))
    }

    fn config(runtime_id: &str) -> RuntimeConfig {
        RuntimeConfig {
            runtime_id: runtime_id.to_string(),
            engine: Engine::Chromium,
            profile_id: None,
            profile_data_dir: None,
            proxy_url: None,
            headless: false,
            startup_url: None,
            environment: None,
            resource_limits: ResourceLimits::default(),
        }
    }

    #[test]
    fn provider_reports_cdp_capabilities() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.id(), "chromium");
        assert_eq!(provider.family(), Engine::Chromium);
        let caps = provider.capabilities();
        assert_eq!(caps.protocol, "cdp");
        assert!(caps.automation);
    }

    #[test]
    fn provider_version_is_not_installed_by_default() {
        // Hermetic: force resolution to fail via the env override so the test
        // does not depend on browsers installed on the machine.
        let _guard = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
        );
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.version(), "not-installed");
    }

    #[test]
    fn spawn_without_runtime_is_structured_error() {
        let _guard = crate::engines::chromium::test_support::EnvGuard::set(
            "KERES_CHROMIUM_PATH",
            "definitely-not-a-real-chrome-binary",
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

    /// Live end-to-end check: launch a real Chromium headlessly, wait for
    /// readiness, query its CDP version over the DevTools WebSocket, stop it,
    /// and verify the throwaway data directory is removed.
    ///
    /// This needs a resolvable runtime (installed, `KERES_CHROMIUM_PATH`, or a
    /// system browser) so it is skipped by default. Set `KERES_TEST_CHROMIUM=1`
    /// to enable it.
    #[test]
    fn launches_headless_chromium_and_discovers_cdp_endpoint() {
        if std::env::var_os("KERES_TEST_CHROMIUM").is_none() {
            eprintln!(
                "skipping: set KERES_TEST_CHROMIUM=1 to run the live Chromium integration test"
            );
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        if provider.version() == "not-installed" {
            eprintln!("skipping: no Chromium runtime resolvable on this machine");
            return;
        }

        let mut config = config("it_launch");
        config.headless = true;
        let mut spawned = provider.spawn(&config).expect("spawn should succeed");

        let endpoint = spawned.endpoint.clone().expect("CDP endpoint discovered");
        assert_eq!(endpoint.protocol, "cdp");
        assert!(spawned.process.is_alive());

        let info = cdp::status::probe_http(&endpoint).expect("version probe should succeed");
        let version = tauri::async_runtime::block_on(
            crate::engines::chromium::cdp::client::get_version(&info.web_socket_debugger_url),
        )
        .expect("Browser.getVersion over CDP should succeed");
        assert!(!version.product.is_empty());

        spawned
            .process
            .terminate()
            .expect("terminate should succeed");
        provider.cleanup("it_launch");
        assert!(!provider.manager().scratch_dir("it_launch").exists());
    }
}
