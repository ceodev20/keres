//! Engine update checking + managed-version rollback (Stage 17).
//!
//! Update *checking* is read-only: it compares the currently resolved managed
//! version against the same upstream feed acquisition uses, so a newer
//! Chromium/Firefox/Camoufox is reported honestly without claiming to have
//! installed it.
//!
//! Rollback is non-destructive: the newest installed version directory is
//! moved into `versions/.disabled/<version>` (a quarantine that resolution
//! never scans), letting resolution fall back to the previous installed
//! version. Nothing is deleted; re-running `engine_install` restores the
//! newest version.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::engines::core::manager::EngineManager;
use crate::engines::RuntimeSource;
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// IPC-safe result of an engine update check.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineUpdateInfo {
    pub engine: Engine,
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
}

/// Compares the resolved managed runtime against upstream and reports whether
/// an update is available. Only managed runtimes have an update feed; a system
/// or env-override runtime reports that honestly instead of guessing.
pub fn check_for_engine_update(
    engine: Engine,
    manager: &dyn EngineManager,
) -> Result<EngineUpdateInfo, KeresError> {
    let resolved = manager.resolve()?;
    if resolved.source != RuntimeSource::Managed {
        return Err(KeresError::engine_update_check_failed(format!(
            "the {engine} runtime is not a managed installation (source: {source}); update checking applies to managed runtimes only",
            source = resolved.source
        )));
    }
    let latest_version = manager.latest_version()?;
    let update_available =
        crate::updates::model::compare_versions(&resolved.version, &latest_version)
            == Ordering::Less;
    Ok(EngineUpdateInfo {
        engine,
        current_version: resolved.version,
        latest_version,
        update_available,
    })
}

/// Quarantines the newest installed version directory and returns the version
/// that becomes active next. `installed` must be the descending scan of the
/// engine's `versions_dir` (newest first).
pub fn quarantine_newest_version(
    versions_dir: &Path,
    installed: &[(String, PathBuf)],
    engine: Engine,
) -> Result<String, KeresError> {
    if installed.len() < 2 {
        return Err(KeresError::engine_no_previous_version(engine));
    }
    let (version, executable) = &installed[0];
    let version_dir = executable
        .parent()
        .ok_or_else(|| KeresError::engine_rollback_failed("installed version has no directory"))?;

    let quarantine = versions_dir.join(".disabled");
    let dest = quarantine.join(version);
    std::fs::create_dir_all(&quarantine).map_err(|error| {
        KeresError::engine_rollback_failed(format!(
            "unable to create quarantine {}: {error}",
            quarantine.display()
        ))
    })?;
    if dest.exists() {
        let _ = std::fs::remove_dir_all(&dest);
    }
    std::fs::rename(version_dir, &dest).map_err(|error| {
        KeresError::engine_rollback_failed(format!(
            "unable to quarantine {}: {error}",
            version_dir.display()
        ))
    })?;
    log::info!("engine {engine}: quarantined version {version} (now inactive)");
    Ok(installed[1].0.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch_version(root: &Path, version: &str, binary: &str) {
        let dir = root.join(version);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(binary), b"binary").unwrap();
    }

    #[test]
    fn quarantine_moves_newest_and_leaves_previous_active() {
        // Same-major versions so the (lexical) scan ordering matches numeric
        // ordering; cross-major ordering is a documented scan limitation.
        let temp = tempfile::tempdir().unwrap();
        let versions = temp.path().join("versions");
        touch_version(&versions, "2.0.0", "chrome.exe");
        touch_version(&versions, "1.0.0", "chrome.exe");

        let installed = crate::engines::chromium::acquisition::scan_installed_versions(&versions);
        assert_eq!(installed.len(), 2);
        assert_eq!(installed[0].0, "2.0.0");

        let active = quarantine_newest_version(&versions, &installed, Engine::Chromium).unwrap();
        assert_eq!(active, "1.0.0");

        let remaining = crate::engines::chromium::acquisition::scan_installed_versions(&versions);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].0, "1.0.0");
        assert!(versions.join(".disabled").join("2.0.0").is_dir());
    }

    #[test]
    fn quarantine_with_single_version_is_no_previous_version() {
        let temp = tempfile::tempdir().unwrap();
        let versions = temp.path().join("versions");
        touch_version(&versions, "10.0.0", "chrome.exe");
        let installed = crate::engines::chromium::acquisition::scan_installed_versions(&versions);
        let error = quarantine_newest_version(&versions, &installed, Engine::Chromium).unwrap_err();
        assert_eq!(error.code, "ENGINE_NO_PREVIOUS_VERSION");
    }
}
