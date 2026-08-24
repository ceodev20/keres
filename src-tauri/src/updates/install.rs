//! Update staging + platform installation (Stage 17).
//!
//! Verified artifacts are staged under `<cache>/updates/` before anything
//! executes. `Installer` is the hermetic seam: the production implementation
//! launches the platform installer detached (the app exits right after so
//! MSI/NSIS can replace files); tests inject a recording fake and never
//! execute anything.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::errors::KeresError;

pub trait Installer: Send + Sync {
    /// Launches installation of the staged artifact. Returns after spawn —
    /// not after the installer finishes.
    fn install(&self, staged: &Path) -> Result<(), KeresError>;
}

/// Windows production installer: MSI via msiexec (passive UI), NSIS via /S.
#[derive(Default)]
pub struct WindowsInstaller;

impl Installer for WindowsInstaller {
    fn install(&self, staged: &Path) -> Result<(), KeresError> {
        let path = staged.to_string_lossy().to_string();
        let mut command = if path.to_ascii_lowercase().ends_with(".msi") {
            let mut c = Command::new("msiexec");
            c.arg("/i").arg(&path).arg("/passive").arg("/norestart");
            c
        } else {
            // NSIS installers built by Tauri accept /S for silent mode.
            let mut c = Command::new(&path);
            c.arg("/S");
            c
        };
        command.spawn().map_err(|error| {
            KeresError::update_install_failed(format!("could not launch installer: {error}"))
        })?;
        Ok(())
    }
}

/// Stages verified bytes into `staging_dir` with a deterministic name derived
/// from the content hash. Returns the staged path.
pub fn stage_artifact(
    staging_dir: &Path,
    bytes: &[u8],
    sha256_hex: &str,
) -> Result<PathBuf, KeresError> {
    std::fs::create_dir_all(staging_dir)
        .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
    // Deterministic name: same artifact always stages to the same file, so
    // interrupted runs cannot accumulate unbounded copies.
    let extension = "zip";
    let staged = staging_dir.join(format!("keres-update-{sha256_hex}.{extension}"));
    let temp = staging_dir.join(format!(
        ".tmp-{}",
        crate::updates::model::hex(sha256_hex.as_bytes())
    ));
    std::fs::write(&temp, bytes)
        .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
    std::fs::rename(&temp, &staged)
        .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
    Ok(staged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_is_deterministic_and_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let hash = "ab".repeat(32);
        let path = stage_artifact(dir.path(), b"payload", &hash).unwrap();
        assert!(path.exists());
        assert_eq!(std::fs::read(&path).unwrap(), b"payload");
        // Same content → same name (overwrite in place).
        let again = stage_artifact(dir.path(), b"payload", &hash).unwrap();
        assert_eq!(path, again);
        // Temp leftovers never persist.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
