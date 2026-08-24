//! Gecko runtime discovery and status.
//!
//! The manager owns the gecko runtime directory layout:
//!
//! ```text
//! <runtime_dir>/gecko/
//! ├── manifest.json        (written by the installer; Stage 5 acquisition)
//! ├── downloads/           (verified MSI installers, transient)
//! ├── versions/<version>/  (installed runtime trees)
//! └── scratch/<runtime_id>/ (throwaway profile dirs for profile-less runtimes)
//! ```
//!
//! Resolution order is explicit and never guesses:
//!
//! 1. `KERES_GECKO_PATH` environment override (for development/testing),
//! 2. a managed installation under `versions/` (Stage 5 acquisition),
//! 3. a discovered system Firefox.
//!
//! Managed acquisition is Windows-only; on other platforms system discovery
//! and `KERES_GECKO_PATH` are the resolution path.

use std::path::{Path, PathBuf};

use crate::engines::gecko::acquisition;
use crate::engines::gecko::version::detect_version;
use crate::engines::{EngineInstallResult, EngineStatus, ResolvedExecutable, RuntimeSource};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

#[derive(Clone)]
pub struct GeckoRuntimeManager {
    runtime_dir: PathBuf,
}

impl GeckoRuntimeManager {
    pub fn new(runtime_dir: PathBuf) -> Self {
        Self { runtime_dir }
    }

    /// The root directory under which the gecko runtime layout lives.
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    /// Root of the managed gecko installation tree.
    pub fn gecko_root(&self) -> PathBuf {
        self.runtime_dir().join("gecko")
    }

    /// Directory holding installed runtime versions.
    pub fn versions_dir(&self) -> PathBuf {
        self.gecko_root().join("versions")
    }

    /// Throwaway profile directory for a profile-less runtime. Cleaned up by
    /// the provider once the runtime stops.
    pub fn scratch_dir(&self, runtime_id: &str) -> PathBuf {
        self.gecko_root().join("scratch").join(runtime_id)
    }

    /// Directory holding the PID records of spawned runtimes (Stage 15 orphan
    /// sweep). Lives beside the per-runtime scratch directories.
    pub fn pid_file_dir(&self) -> PathBuf {
        self.gecko_root().join("scratch")
    }

    /// Best-effort IPC-safe status for the frontend.
    pub fn status(&self) -> EngineStatus {
        match self.resolve_executable() {
            Ok(resolved) => EngineStatus {
                engine: Engine::Gecko,
                provider: "gecko".to_string(),
                source: resolved.source.to_string(),
                version: Some(resolved.version),
                executable: Some(resolved.path.display().to_string()),
            },
            Err(_) => EngineStatus {
                engine: Engine::Gecko,
                provider: "gecko".to_string(),
                source: "none".to_string(),
                version: None,
                executable: None,
            },
        }
    }

    /// Resolves an executable following the documented order: environment
    /// override, managed installation, then a discovered system browser.
    pub fn resolve_executable(&self) -> Result<ResolvedExecutable, KeresError> {
        if let Some(path) = std::env::var_os("KERES_GECKO_PATH") {
            let path = PathBuf::from(path);
            if !path.is_file() {
                return Err(KeresError::engine_runtime_unavailable(format!(
                    "KERES_GECKO_PATH points to {} which is not a file",
                    path.display()
                )));
            }
            let version = detect_version(&path)?;
            return Ok(ResolvedExecutable {
                path,
                version,
                source: RuntimeSource::EnvOverride,
            });
        }

        if let Some(resolved) = self.discover_managed() {
            return Ok(resolved);
        }

        if let Some(resolved) = self.discover_system() {
            return Ok(resolved);
        }

        Err(KeresError::engine_runtime_unavailable(
            "no Gecko runtime is installed and no Firefox was found on this system; \
             run engine_install or set KERES_GECKO_PATH",
        ))
    }

    /// Finds the newest installed managed runtime whose executable exists.
    fn discover_managed(&self) -> Option<ResolvedExecutable> {
        let versions = acquisition::scan_installed_versions(&self.versions_dir());
        let (reported, executable) = versions.into_iter().next()?;
        let version = detect_version(&executable).unwrap_or(reported);
        Some(ResolvedExecutable {
            path: executable,
            version,
            source: RuntimeSource::Managed,
        })
    }

    /// Installs (or upgrades to) the latest stable Firefox runtime. Explicit,
    /// user-triggered, and off the UI thread. Windows-only.
    pub fn install(&self) -> Result<EngineInstallResult, KeresError> {
        acquisition::install_gecko(&self.gecko_root())
    }

    /// The latest stable Firefox version from product-details (Stage 17
    /// update check).
    pub fn latest_version(&self) -> Result<String, KeresError> {
        acquisition::latest_stable_version()
    }

    /// Rolls the managed runtime back to the previous installed version by
    /// quarantining the newest (non-destructive).
    pub fn rollback(&self) -> Result<String, KeresError> {
        let installed = acquisition::scan_installed_versions(&self.versions_dir());
        crate::engines::common::updates::quarantine_newest_version(
            &self.versions_dir(),
            &installed,
            Engine::Gecko,
        )
    }

    /// Searches well-known system locations for a Firefox browser.
    fn discover_system(&self) -> Option<ResolvedExecutable> {
        for candidate in system_firefox_candidates() {
            if candidate.is_file() {
                if let Ok(version) = detect_version(&candidate) {
                    return Some(ResolvedExecutable {
                        path: candidate,
                        version,
                        source: RuntimeSource::System,
                    });
                }
            }
        }
        None
    }
}

/// Well-known Firefox locations, most likely first.
fn system_firefox_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    #[cfg(target_os = "windows")]
    {
        use std::env;
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(local)
                    .join("Mozilla Firefox")
                    .join("firefox.exe"),
            );
        }
        for var in ["PROGRAMFILES", "PROGRAMFILES(X86)"] {
            if let Some(program_files) = env::var_os(var) {
                candidates.push(
                    PathBuf::from(program_files)
                        .join("Mozilla Firefox")
                        .join("firefox.exe"),
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from(
            "/Applications/Firefox.app/Contents/MacOS/firefox",
        ));
    }

    #[cfg(target_os = "linux")]
    {
        for name in ["firefox", "firefox-esr"] {
            candidates.push(PathBuf::from("/usr/bin").join(name));
            candidates.push(PathBuf::from("/usr/local/bin").join(name));
        }
    }

    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_manager() -> (GeckoRuntimeManager, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        (GeckoRuntimeManager::new(temp.path().join("runtimes")), temp)
    }

    #[test]
    fn runtime_dir_is_nested_under_root() {
        let (manager, _temp) = temp_manager();
        assert_eq!(
            manager.versions_dir(),
            manager.runtime_dir().join("gecko").join("versions")
        );
    }

    #[test]
    fn scratch_dir_is_scoped_to_runtime_id() {
        let (manager, _temp) = temp_manager();
        assert_eq!(
            manager.scratch_dir("rt_1"),
            manager
                .runtime_dir()
                .join("gecko")
                .join("scratch")
                .join("rt_1")
        );
    }

    #[test]
    fn status_reports_none_when_nothing_resolvable() {
        // Force resolution to fail deterministically: the env override is
        // consulted before system discovery, so pointing it at a missing
        // binary makes this hermetic regardless of installed browsers.
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let (manager, _temp) = temp_manager();
        let status = manager.status();
        assert_eq!(status.engine, Engine::Gecko);
        assert_eq!(status.provider, "gecko");
        assert_eq!(status.source, "none");
    }

    #[test]
    fn resolve_without_runtime_is_structured_error() {
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "definitely-not-a-real-firefox-binary",
        );
        let (manager, _temp) = temp_manager();
        let error = manager.resolve_executable().unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
    }

    #[test]
    fn env_override_that_is_not_a_file_is_rejected() {
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_GECKO_PATH",
            "C:\\definitely\\not\\a\\file",
        );
        let (manager, _temp) = temp_manager();
        let error = manager.resolve_executable().unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
    }

    #[test]
    fn system_candidates_are_never_empty() {
        assert!(!system_firefox_candidates().is_empty());
    }
}
