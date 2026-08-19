//! Camoufox engine provider implementing the shared runtime contract
//! (Stage 7A).
//!
//! The provider mirrors the Gecko provider (same launch flags, same BiDi
//! readiness gate, same scratch cleanup) with three variant differences:
//!
//! - resolution goes through the Camoufox manager (no system discovery),
//! - the profile gets only the base Gecko preferences — never the stock
//!   environment prefs, which would fight Camoufox's own C++-level masking,
//! - the environment manifest is delivered as the `CAMOU_CONFIG` masking
//!   document at launch.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::engines::gecko::bidi;
use crate::engines::gecko::camoufox::capabilities::camoufox_capabilities;
use crate::engines::gecko::camoufox::launcher::{self, CamoufoxLaunchSpec};
use crate::engines::gecko::camoufox::manager::CamoufoxRuntimeManager;
use crate::engines::gecko::camoufox::masking;
use crate::engines::gecko::profile_adapter;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig, RuntimeEndpoint};
use crate::runtime::process::ManagedProcess;
use crate::runtime::provider::{RuntimeProvider, SpawnedRuntime};

pub struct CamoufoxProvider {
    manager: CamoufoxRuntimeManager,
}

impl CamoufoxProvider {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self {
            manager: CamoufoxRuntimeManager::new(runtime_dir),
        }
    }

    pub fn manager(&self) -> &CamoufoxRuntimeManager {
        &self.manager
    }
}

impl RuntimeProvider for CamoufoxProvider {
    fn id(&self) -> &str {
        "camoufox"
    }

    fn family(&self) -> Engine {
        Engine::Camoufox
    }

    fn version(&self) -> String {
        self.manager
            .resolve_executable()
            .map(|resolved| resolved.version)
            .unwrap_or_else(|_| "not-installed".to_string())
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        camoufox_capabilities()
    }

    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
        let resolved = self.manager.resolve_executable()?;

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
        // Base Gecko prefs only: stock environment prefs would fight the
        // C++-level masking, which is the whole point of the variant.
        profile_adapter::write_profile_prefs(&profile_dir, None)?;

        let masking_config = match config.environment.as_ref() {
            Some(manifest) => masking::masking_config(manifest)?,
            None => "{}".to_string(),
        };

        let port = launcher::pick_free_port()?;
        let spec = CamoufoxLaunchSpec {
            executable: resolved.path,
            profile_dir: profile_dir.clone(),
            port,
            headless: config.headless,
            startup_url: config.startup_url.clone(),
            masking_config,
        };
        let mut command = launcher::build_launch_command(&spec);
        let mut process =
            ManagedProcess::spawn(format!("camoufox-{}", config.runtime_id), &mut command)?;

        let endpoint = RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port,
            address: format!("ws://127.0.0.1:{port}/session"),
        };

        // A process that exits during startup is a launch failure, not a
        // running browser. Readiness means the BiDi debug port answers.
        let deadline =
            Instant::now() + Duration::from_millis(config.resource_limits.startup_timeout_ms);
        loop {
            if process.poll().is_some() {
                return Err(KeresError::engine_startup_failed(
                    "the browser process exited during startup",
                ));
            }
            if bidi::status::is_endpoint_ready(&endpoint) {
                log::info!(
                    "camoufox runtime {} ready at {}",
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

    /// Removes the throwaway profile directory of a profile-less runtime,
    /// retrying briefly while a force-terminated browser's children release
    /// their file handles.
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

    fn provider(temp: &tempfile::TempDir) -> CamoufoxProvider {
        CamoufoxProvider::new(temp.path().join("runtimes"))
    }

    fn config(runtime_id: &str) -> RuntimeConfig {
        RuntimeConfig {
            runtime_id: runtime_id.to_string(),
            engine: Engine::Camoufox,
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
    fn provider_reports_bidi_capabilities() {
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.id(), "camoufox");
        assert_eq!(provider.family(), Engine::Camoufox);
        let caps = provider.capabilities();
        assert_eq!(caps.protocol, "bidi");
        assert!(caps.automation);
    }

    #[test]
    fn provider_version_is_not_installed_by_default() {
        // Hermetic: force resolution to fail via the env override so the test
        // does not depend on installed runtimes.
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_CAMOUFOX_PATH",
            "definitely-not-a-real-camoufox-binary",
        );
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        assert_eq!(provider.version(), "not-installed");
    }

    #[test]
    fn spawn_without_runtime_is_variant_unavailable() {
        // Camoufox has no system-discovery fallback, so a fresh (empty)
        // runtime directory is hermetic: spawn fails with the variant error
        // rather than silently downgrading to stock Gecko.
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        let error = provider.spawn(&config("rt_1")).unwrap_err();
        assert_eq!(error.code, "ENGINE_VARIANT_UNAVAILABLE");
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

    /// Live end-to-end check: launch a real Camoufox headlessly, wait for BiDi
    /// readiness, then stop it and verify the throwaway profile directory is
    /// removed.
    ///
    /// This needs a resolvable Camoufox runtime (`KERES_CAMOUFOX_PATH` or a
    /// managed installation) so it is skipped by default. Set
    /// `KERES_TEST_CAMOUFOX=1` to enable it.
    #[test]
    fn launches_headless_camoufox_and_discovers_bidi_endpoint() {
        if std::env::var_os("KERES_TEST_CAMOUFOX").is_none() {
            eprintln!(
                "skipping: set KERES_TEST_CAMOUFOX=1 to run the live Camoufox integration test"
            );
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let provider = provider(&temp);
        if provider.version() == "not-installed" {
            eprintln!("skipping: no Camoufox runtime resolvable on this machine");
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
        assert!(!status.contexts.is_empty());

        spawned
            .process
            .terminate()
            .expect("terminate should succeed");
        provider.cleanup("it_launch");
        assert!(!provider.manager().scratch_dir("it_launch").exists());
    }
}
