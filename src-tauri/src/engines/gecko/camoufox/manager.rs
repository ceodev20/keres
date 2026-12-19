//! Camoufox runtime discovery and status (Stage 7A).
//!
//! The manager owns the camoufox runtime directory layout:
//!
//! ```text
//! <runtime_dir>/gecko/camoufox/
//! ├── manifest.json        (written by the installer; managed acquisition)
//! ├── downloads/           (verified archives, transient)
//! ├── versions/<version>/  (installed runtime trees)
//! └── scratch/<runtime_id>/ (throwaway profile dirs for profile-less runtimes)
//! ```
//!
//! Resolution order is explicit and never guesses:
//!
//! 1. `KERES_CAMOUFOX_PATH` environment override (for development/testing),
//! 2. a managed installation under `versions/` (Stage 7A acquisition).
//!
//! Camoufox is never a system browser, so there is no system discovery step.
//! An explicitly requested Camoufox runtime that cannot be resolved is a hard
//! `ENGINE_VARIANT_UNAVAILABLE` error — never a silent stock fallback.

use std::path::{Path, PathBuf};

use crate::engines::gecko::camoufox::acquisition;
use crate::engines::gecko::version::detect_version;
use crate::engines::{
    EngineInstallContext, EngineInstallResult, EnginePartialDownload, EngineStatus,
    ResolvedExecutable, RuntimeSource,
};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

#[derive(Clone)]
pub struct CamoufoxRuntimeManager {
    runtime_dir: PathBuf,
}

impl CamoufoxRuntimeManager {
    pub fn new(runtime_dir: PathBuf) -> Self {
        let manager = Self { runtime_dir };
        acquisition::cleanup_stale_artifacts(&manager.camoufox_root());
        manager
    }

    /// The root directory under which the gecko runtime layout lives.
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    /// Root of the managed camoufox installation tree, nested under gecko.
    pub fn camoufox_root(&self) -> PathBuf {
        self.runtime_dir().join("gecko").join("camoufox")
    }

    /// Directory holding installed runtime versions.
    pub fn versions_dir(&self) -> PathBuf {
        self.camoufox_root().join("versions")
    }

    /// Throwaway profile directory for a profile-less runtime. Cleaned up by
    /// the provider once the runtime stops.
    pub fn scratch_dir(&self, runtime_id: &str) -> PathBuf {
        self.camoufox_root().join("scratch").join(runtime_id)
    }

    /// Directory holding the PID records of spawned runtimes (Stage 15 orphan
    /// sweep). Lives beside the per-runtime scratch directories.
    pub fn pid_file_dir(&self) -> PathBuf {
        self.camoufox_root().join("scratch")
    }

    /// Best-effort IPC-safe status for the frontend.
    pub fn status(&self) -> EngineStatus {
        match self.resolve_executable() {
            Ok(resolved) => EngineStatus {
                engine: Engine::Camoufox,
                provider: "camoufox".to_string(),
                source: resolved.source.to_string(),
                version: Some(resolved.version),
                executable: Some(resolved.path.display().to_string()),
            },
            Err(_) => EngineStatus {
                engine: Engine::Camoufox,
                provider: "camoufox".to_string(),
                source: "none".to_string(),
                version: None,
                executable: None,
            },
        }
    }

    /// Resolves an executable following the documented order: environment
    /// override, then a managed installation.
    pub fn resolve_executable(&self) -> Result<ResolvedExecutable, KeresError> {
        if let Some(path) = std::env::var_os("KERES_CAMOUFOX_PATH") {
            let path = PathBuf::from(path);
            if !path.is_file() {
                return Err(KeresError::engine_runtime_unavailable(format!(
                    "KERES_CAMOUFOX_PATH points to {} which is not a file",
                    path.display()
                )));
            }
            let version = std::env::var("KERES_CAMOUFOX_VERSION")
                .ok()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .map(Ok)
                .unwrap_or_else(|| detect_version(&path))?;
            return Ok(ResolvedExecutable {
                path,
                version,
                source: RuntimeSource::EnvOverride,
            });
        }

        if let Some(resolved) = self.discover_managed() {
            return Ok(resolved);
        }

        Err(KeresError::engine_variant_unavailable("camoufox"))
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

    /// Installs (or upgrades to) the latest Camoufox runtime. Explicit,
    /// user-triggered, and off the UI thread.
    pub fn install(&self) -> Result<EngineInstallResult, KeresError> {
        acquisition::install_camoufox(&self.camoufox_root())
    }

    pub fn install_with_context(
        &self,
        context: &EngineInstallContext,
    ) -> Result<EngineInstallResult, KeresError> {
        acquisition::install_camoufox_with_context(&self.camoufox_root(), Some(context))
    }

    pub fn partial_download(&self) -> Option<EnginePartialDownload> {
        acquisition::partial_download(&self.camoufox_root())
    }

    /// The latest Camoufox release version from the GitHub feed (Stage 17
    /// update check).
    pub fn latest_version(&self) -> Result<String, KeresError> {
        acquisition::latest_release_version()
    }

    /// Rolls the managed runtime back to the previous installed version by
    /// quarantining the newest (non-destructive).
    pub fn rollback(&self) -> Result<String, KeresError> {
        let installed = acquisition::scan_installed_versions(&self.versions_dir());
        crate::engines::common::updates::quarantine_newest_version(
            &self.versions_dir(),
            &installed,
            Engine::Camoufox,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_manager() -> (CamoufoxRuntimeManager, tempfile::TempDir) {
        let temp = tempfile::tempdir().unwrap();
        (
            CamoufoxRuntimeManager::new(temp.path().join("runtimes")),
            temp,
        )
    }

    #[test]
    fn runtime_dir_is_nested_under_gecko() {
        let (manager, _temp) = temp_manager();
        assert_eq!(
            manager.versions_dir(),
            manager
                .runtime_dir()
                .join("gecko")
                .join("camoufox")
                .join("versions")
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
                .join("camoufox")
                .join("scratch")
                .join("rt_1")
        );
    }

    #[test]
    fn status_reports_none_when_nothing_resolvable() {
        // Force resolution to fail deterministically via the env override so
        // the test does not depend on installed runtimes.
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_CAMOUFOX_PATH",
            "definitely-not-a-real-camoufox-binary",
        );
        let (manager, _temp) = temp_manager();
        let status = manager.status();
        assert_eq!(status.engine, Engine::Camoufox);
        assert_eq!(status.provider, "camoufox");
        assert_eq!(status.source, "none");
    }

    #[test]
    fn resolve_without_runtime_is_variant_unavailable() {
        // Camoufox has no system-discovery fallback, so a fresh (empty)
        // runtime directory is hermetic: resolution fails with the variant
        // error rather than silently picking another engine. The guard is
        // required even though this test never SETS the variable: sibling
        // tests force the override to an invalid path, and without holding
        // the env lock this test could observe their transient value under
        // parallel scheduling (ENGINE_RUNTIME_UNAVAILABLE instead).
        let _guard = crate::engines::gecko::test_support::EnvGuard::remove("KERES_CAMOUFOX_PATH");
        let (manager, _temp) = temp_manager();
        let error = manager.resolve_executable().unwrap_err();
        assert_eq!(error.code, "ENGINE_VARIANT_UNAVAILABLE");
        assert_eq!(error.category, crate::errors::ErrorCategory::Engine);
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn env_override_that_is_not_a_file_is_rejected() {
        let _guard = crate::engines::gecko::test_support::EnvGuard::set(
            "KERES_CAMOUFOX_PATH",
            "C:\\definitely\\not\\a\\file",
        );
        let (manager, _temp) = temp_manager();
        let error = manager.resolve_executable().unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_UNAVAILABLE");
    }
}
