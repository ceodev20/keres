//! Chromium engine provider implementing the shared runtime contract.
//!
//! The provider is the only place the runtime layer meets Chromium specifics:
//! it resolves an executable, launches the process, and reports its CDP
//! endpoint. Spawning never downloads anything; it only uses runtimes that
//! already exist (installed or discovered).
//!
//! Credentialed SOCKS5 proxies cannot be passed to Chromium directly
//! (`ERR_NO_SUPPORTED_PROXIES`), so the provider bridges them: it starts a
//! local credential-free SOCKS5 endpoint and hands the browser that URL. The
//! bridge lives as long as its runtime and is stopped during cleanup. The
//! shared [`SocksBridgeMap`] is also used by the Gecko engines so all three
//! engines launch credentialed SOCKS5 the same way.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::engines::chromium::capabilities::chromium_capabilities;
use crate::engines::chromium::cdp;
use crate::engines::chromium::launcher::{self, LaunchSpec};
use crate::engines::chromium::manager::ChromiumRuntimeManager;
use crate::engines::common::readiness::AdaptivePoll;
use crate::engines::common::resolution_cache::ResolutionCache;
use crate::errors::KeresError;
use crate::network::socks_bridge::SocksBridgeMap;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig, RuntimeEndpoint};
use crate::runtime::pidfile::{self, PidRecord};
use crate::runtime::process::ManagedProcess;
use crate::runtime::provider::{RuntimeProvider, SpawnedRuntime};

pub struct ChromiumProvider {
    manager: ChromiumRuntimeManager,
    bridges: SocksBridgeMap,
    /// Memoized executable discovery (Stage 15): launches stop re-probing
    /// binaries this process already resolved. Invalidated by engine_install.
    resolution: std::sync::Arc<ResolutionCache>,
}

impl ChromiumProvider {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self {
            manager: ChromiumRuntimeManager::new(runtime_dir),
            bridges: SocksBridgeMap::new(),
            resolution: ResolutionCache::new(Engine::Chromium),
        }
    }

    pub fn manager(&self) -> &ChromiumRuntimeManager {
        &self.manager
    }

    fn resolved_executable(&self) -> Result<crate::engines::ResolvedExecutable, KeresError> {
        self.resolution
            .get_or_resolve(|| self.manager.resolve_executable())
    }

    /// Rewrites a credentialed SOCKS5 proxy URL into a local credential-free
    /// endpoint, starting a bridge for the runtime if needed. Returns the URL
    /// the browser should be launched with. Non-SOCKS5 or credential-free URLs
    /// pass through unchanged.
    fn resolve_launch_proxy(
        &self,
        runtime_id: &str,
        proxy_url: &Option<String>,
    ) -> Result<Option<String>, KeresError> {
        self.bridges.resolve(runtime_id, proxy_url)
    }

    /// Writes the PID record used by the startup orphan sweep (Stage 15).
    fn write_pid_record(&self, config: &RuntimeConfig, pid: u32, exe: &Path) {
        let record = PidRecord::new(
            &config.runtime_id,
            Engine::Chromium,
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

/// In a cloud runner image, any profile-specific Chromium variant resolves to
/// the runtime packaged by the image instead of a desktop-only binary.
fn use_resolved_cloud_browser(cloud_runner: bool, chromium_browser: Option<&str>) -> bool {
    cloud_runner && chromium_browser.is_some_and(|value| !value.trim().is_empty())
}

impl RuntimeProvider for ChromiumProvider {
    fn id(&self) -> &str {
        "chromium"
    }

    fn family(&self) -> Engine {
        Engine::Chromium
    }

    fn version(&self) -> String {
        self.resolved_executable()
            .map(|resolved| resolved.version)
            .unwrap_or_else(|_| "not-installed".to_string())
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        chromium_capabilities()
    }

    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
        let launch_started = Instant::now();
        let cloud_runner = std::env::var_os("KERES_CLOUD_RUNNER").is_some();
        let resolved = match config.chromium_browser.as_deref() {
            // Cloud images ship Keres Chromium only. A profile's desktop
            // browser choice (Edge, Chrome, Brave, ...) is kept on the
            // desktop; cloud runs transparently use the managed runtime.
            Some(_)
                if use_resolved_cloud_browser(cloud_runner, config.chromium_browser.as_deref()) =>
            {
                self.resolved_executable()?
            }
            Some(value) if !value.trim().is_empty() && value != "automatic" => {
                self.manager.resolve_candidate(value)?
            }
            _ => self.resolved_executable()?,
        };
        let resolve_elapsed = launch_started.elapsed();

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
        if let Some(downloads) = config.downloads_dir.as_deref() {
            crate::engines::common::browser_downloads::write_chromium_download_prefs(
                &user_data_dir,
                downloads,
            )
            .map_err(|error| {
                KeresError::engine_startup_failed(format!(
                    "unable to set the Downloads folder: {error}"
                ))
            })?;
        }

        let port = launcher::pick_free_port()?;
        let proxy = self.resolve_launch_proxy(&config.runtime_id, &config.proxy_url)?;
        let prepare_elapsed = launch_started.elapsed() - resolve_elapsed;

        let spec = LaunchSpec {
            executable: resolved.path.clone(),
            user_data_dir: user_data_dir.clone(),
            port,
            headless: config.headless,
            proxy,
            startup_url: config.startup_url.clone(),
            environment: config.environment.clone(),
            // The managed runtime is the Keres-installed Chrome-for-Testing
            // build (ADR-003), which shows a branding banner regular Chrome
            // never shows — suppress it there, and only there.
            chrome_for_testing: resolved.source == crate::engines::RuntimeSource::Managed,
        };
        let spawn_and_readiness_started = Instant::now();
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
        // Polling is adaptive (Stage 15): fast early checks, historical cadence
        // as a cap.
        let startup_timeout = std::env::var("KERES_INTERACTIVE_STARTUP_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(config.resource_limits.startup_timeout_ms);
        let deadline = Instant::now() + Duration::from_millis(startup_timeout);
        let mut poll = AdaptivePoll::new();
        loop {
            if let Some(status) = process.poll() {
                let reason = match status.code() {
                    Some(code) => format!("exit code {code}"),
                    None => status.to_string(),
                };
                log::warn!(
                    "chromium runtime {} exited during startup ({reason}) executable={}",
                    config.runtime_id,
                    resolved.path.display()
                );
                return Err(KeresError::engine_startup_failed(format!(
                    "the browser process exited during startup ({reason}) using {}",
                    resolved.path.display()
                )));
            }
            if cdp::status::is_endpoint_ready(&endpoint) {
                log::info!(
                    "chromium runtime {} ready at {}",
                    config.runtime_id,
                    endpoint.address
                );
                crate::runtime::metrics::global().record_launch(
                    Engine::Chromium,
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

    /// Removes the throwaway user-data directory of a profile-less runtime and
    /// stops any SOCKS5 bridge started for this runtime.
    ///
    /// A force-terminated browser's child processes can still hold file
    /// handles while they shut down, so removal is retried for a short window
    /// before giving up.
    fn cleanup(&self, runtime_id: &str) {
        self.bridges.stop(runtime_id);
        // The PID record must go before the process can be considered cleanly
        // stopped (Stage 15 orphan sweep input).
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
            downloads_dir: None,
            chromium_browser: None,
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
    fn cloud_runner_ignores_desktop_browser_variants() {
        assert!(use_resolved_cloud_browser(true, Some("edge")));
        assert!(use_resolved_cloud_browser(true, Some("chrome")));
        assert!(use_resolved_cloud_browser(true, Some("managed")));
        assert!(!use_resolved_cloud_browser(true, None));
        assert!(!use_resolved_cloud_browser(false, Some("edge")));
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

    #[test]
    fn resolve_proxy_passes_through_without_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.resolve_launch_proxy("rt_1", &None).unwrap(), None);
        assert_eq!(
            provider
                .resolve_launch_proxy("rt_1", &Some("http://proxy.example.com:8080".to_string()))
                .unwrap(),
            Some("http://proxy.example.com:8080".to_string())
        );
        assert_eq!(
            provider
                .resolve_launch_proxy("rt_1", &Some("socks5://proxy.example.com:1080".to_string()))
                .unwrap(),
            Some("socks5://proxy.example.com:1080".to_string())
        );
    }

    #[test]
    fn resolve_proxy_bridges_credentialed_socks5() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        let url = "socks5://user:pass@proxy.example.com:1080".to_string();
        let local = provider
            .resolve_launch_proxy("rt_1", &Some(url))
            .unwrap()
            .expect("a local bridge URL should be produced");
        assert!(
            local.starts_with("socks5://127.0.0.1:"),
            "unexpected local URL: {local}"
        );
        assert_ne!(local, "socks5://user:pass@proxy.example.com:1080");
        // Reusing the same runtime id must reuse the same bridge endpoint.
        let again = provider
            .resolve_launch_proxy(
                "rt_1",
                &Some("socks5://user:pass@proxy.example.com:1080".to_string()),
            )
            .unwrap()
            .unwrap();
        assert_eq!(again, local);
        // A second runtime id gets its own bridge.
        let other = provider
            .resolve_launch_proxy(
                "rt_2",
                &Some("socks5://user:pass@proxy.example.com:1080".to_string()),
            )
            .unwrap()
            .unwrap();
        assert_ne!(other, local);
        provider.cleanup("rt_1");
        provider.cleanup("rt_2");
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

    /// Live cross-engine automation contract over real Chromium CDP.
    #[test]
    fn automation_contract_over_real_chromium() {
        if std::env::var_os("KERES_TEST_CHROMIUM").is_none() {
            eprintln!("skipping: set KERES_TEST_CHROMIUM=1 to run the live automation contract");
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        if provider.version() == "not-installed" {
            eprintln!("skipping: no Chromium runtime resolvable on this machine");
            return;
        }
        let mut config = config("it_automation");
        config.headless = true;
        let mut spawned = provider.spawn(&config).expect("spawn should succeed");
        let endpoint = spawned.endpoint.clone().expect("CDP endpoint discovered");
        crate::engines::common::live_automation::run_automation_contract(
            crate::runtime::model::Engine::Chromium,
            &endpoint,
        )
        .expect("automation contract should pass on Chromium");
        spawned
            .process
            .terminate()
            .expect("terminate should succeed");
        provider.cleanup("it_automation");
    }
}
