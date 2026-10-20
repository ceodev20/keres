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

/// macOS production installer: the feed artifact is a signed `.app.tar.gz`.
/// Extracts it, swaps the new bundle over the running one (current moved
/// aside first, restored on failure), and reopens the app — the caller
/// exits the old process right after, same as Windows hands off to MSI.
/// System `tar` extracts (present on every macOS); no new dependencies.
#[cfg(target_os = "macos")]
#[derive(Default)]
pub struct MacInstaller;

#[cfg(target_os = "macos")]
impl Installer for MacInstaller {
    fn install(&self, staged: &Path) -> Result<(), KeresError> {
        let current_exe = std::env::current_exe()
            .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        let current_bundle = current_bundle_from_exe(&current_exe).ok_or_else(|| {
            KeresError::update_install_failed(
                "could not locate the running Keres.app bundle".to_string(),
            )
        })?;
        let workdir = staged.parent().ok_or_else(|| {
            KeresError::update_install_failed("staged path has no parent".to_string())
        })?;
        let extract_dir = workdir.join(format!(
            ".extract-{}",
            current_bundle
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "app".to_string())
        ));
        if extract_dir.exists() {
            std::fs::remove_dir_all(&extract_dir)
                .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        }
        std::fs::create_dir_all(&extract_dir)
            .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        extract_tar_gz(staged, &extract_dir)?;
        let new_bundle = find_app_bundle(&extract_dir).ok_or_else(|| {
            KeresError::update_install_failed("update archive contains no .app bundle".to_string())
        })?;
        let backup = current_bundle.with_extension("bak");
        if backup.exists() {
            std::fs::remove_dir_all(&backup)
                .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        }
        std::fs::rename(&current_bundle, &backup)
            .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        if let Err(error) = std::fs::rename(&new_bundle, &current_bundle) {
            let _ = std::fs::rename(&backup, &current_bundle);
            return Err(KeresError::update_install_failed(error.to_string()));
        }
        let _ = std::fs::remove_dir_all(&backup);
        let _ = std::fs::remove_dir_all(&extract_dir);
        Command::new("open")
            .arg(&current_bundle)
            .spawn()
            .map_err(|error| {
                KeresError::update_install_failed(format!("could not relaunch Keres: {error}"))
            })?;
        Ok(())
    }
}

/// Linux production installer: the feed artifact is a signed
/// `.AppImage.tar.gz`. When running from an AppImage (the `APPIMAGE` env
/// var names the mounted file), swaps the file, marks it executable, and
/// relaunches — the caller exits the old process right after. Package
/// installs (`/usr/bin/keres` from .deb) are refused with guidance: the
/// package manager owns those files, so the update flows through apt.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub struct LinuxInstaller;

#[cfg(target_os = "linux")]
impl Installer for LinuxInstaller {
    fn install(&self, staged: &Path) -> Result<(), KeresError> {
        let current_exe = std::env::current_exe()
            .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        let appimage_env = std::env::var("APPIMAGE").ok();
        let target = appimage_replace_target(&current_exe, appimage_env.as_deref()).ok_or_else(|| {
            KeresError::update_install_failed(
                "Keres was installed via the system package manager — update it with your package manager (e.g. `sudo apt upgrade keres`) instead of in-app updates".to_string(),
            )
        })?;
        let workdir = staged.parent().ok_or_else(|| {
            KeresError::update_install_failed("staged path has no parent".to_string())
        })?;
        let extract_dir = workdir.join(".extract-appimage");
        if extract_dir.exists() {
            std::fs::remove_dir_all(&extract_dir)
                .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        }
        std::fs::create_dir_all(&extract_dir)
            .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        extract_tar_gz(staged, &extract_dir)?;
        let new_image = find_appimage(&extract_dir).ok_or_else(|| {
            KeresError::update_install_failed("update archive contains no AppImage".to_string())
        })?;
        let backup = target.with_extension("bak");
        if backup.exists() {
            std::fs::remove_file(&backup)
                .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        }
        if target.exists() {
            std::fs::rename(&target, &backup)
                .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
        }
        if let Err(error) = std::fs::copy(&new_image, &target).and_then(|_| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut permissions = std::fs::metadata(&target)?.permissions();
                permissions.set_mode(0o755);
                std::fs::set_permissions(&target, permissions)
            }
            #[cfg(not(unix))]
            {
                Ok(())
            }
        }) {
            if backup.exists() {
                let _ = std::fs::rename(&backup, &target);
            }
            return Err(KeresError::update_install_failed(error.to_string()));
        }
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::remove_dir_all(&extract_dir);
        Command::new(&target).spawn().map_err(|error| {
            KeresError::update_install_failed(format!("could not relaunch Keres: {error}"))
        })?;
        Ok(())
    }
}

/// Extracts a `.tar.gz` with system `tar` (present on macOS and Linux by
/// default — zero new dependencies by design, AGENTS.md §26).
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<(), KeresError> {
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
    if !status.success() {
        return Err(KeresError::update_install_failed(format!(
            "could not extract update archive (tar exited {status})"
        )));
    }
    Ok(())
}

/// Finds the `.app` bundle inside an extracted update (Tauri ships exactly
/// one top-level bundle). Pure and unit-tested; the installer only moves
/// what this returns.
#[cfg(target_os = "macos")]
pub fn find_app_bundle(dir: &Path) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir() && path.extension().is_some_and(|ext| ext == "app"))
        .collect();
    entries.sort();
    entries.into_iter().next()
}

/// Finds the AppImage inside an extracted update. Pure and unit-tested.
#[cfg(target_os = "linux")]
pub fn find_appimage(dir: &Path) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(".AppImage"))
        })
        .collect();
    entries.sort();
    entries.into_iter().next()
}

/// Resolves `/…/Keres.app/Contents/MacOS/keres` to `/…/Keres.app`.
/// Anything else (a dev binary, a bare executable) is not an installed
/// bundle — returns `None` rather than guessing. Pure and unit-tested.
#[cfg(target_os = "macos")]
pub fn current_bundle_from_exe(exe: &Path) -> Option<PathBuf> {
    let mut current = exe.parent()?;
    loop {
        if current.extension().is_some_and(|ext| ext == "app") {
            return Some(current.to_path_buf());
        }
        current = current.parent()?;
    }
}

/// Replacement target for AppImage updates: the mounted AppImage file when
/// running from one (`APPIMAGE` env), else the current executable when it
/// already is an AppImage file. Package installs return `None` (the
/// package manager owns those files). Pure and unit-tested.
#[cfg(target_os = "linux")]
pub fn appimage_replace_target(current_exe: &Path, appimage_env: Option<&str>) -> Option<PathBuf> {
    if let Some(mounted) = appimage_env.filter(|v| !v.trim().is_empty()) {
        return Some(PathBuf::from(mounted));
    }
    if current_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".AppImage"))
    {
        return Some(current_exe.to_path_buf());
    }
    None
}

/// Stages verified bytes into `staging_dir` with a deterministic name derived
/// from the content hash. Returns the staged path.
pub fn stage_artifact(
    staging_dir: &Path,
    bytes: &[u8],
    sha256_hex: &str,
    extension: &str,
) -> Result<PathBuf, KeresError> {
    std::fs::create_dir_all(staging_dir)
        .map_err(|error| KeresError::update_install_failed(error.to_string()))?;
    // Deterministic name: same artifact always stages to the same file, so
    // interrupted runs cannot accumulate unbounded copies.
    let safe_ext: String = extension
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
        .take(16)
        .collect();
    let safe_ext = safe_ext.trim_matches('.');
    let file_name = if safe_ext.is_empty() {
        format!("keres-update-{sha256_hex}")
    } else {
        format!("keres-update-{sha256_hex}.{safe_ext}")
    };
    let staged = staging_dir.join(file_name);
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

/// Derives the staging extension from an artifact URL (`.../Keres_0.2_x64.msi`
/// → `msi`, `...app.tar.gz` → `tar.gz`). Unknown suffixes stage extensionless
/// — installers that care about the kind sniff content, never the name.
pub fn staging_extension_for_url(url: &str) -> &str {
    let lower = url.to_ascii_lowercase();
    if lower.ends_with(".tar.gz") {
        "tar.gz"
    } else if lower.ends_with(".msi") {
        "msi"
    } else if lower.ends_with(".exe") {
        "exe"
    } else if lower.ends_with(".dmg") {
        "dmg"
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_is_deterministic_and_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let hash = "ab".repeat(32);
        let path = stage_artifact(dir.path(), b"payload", &hash, "tar.gz").unwrap();
        assert!(path.exists());
        assert!(path.extension().is_some());
        assert_eq!(std::fs::read(&path).unwrap(), b"payload");
        // Same content → same name (overwrite in place).
        let again = stage_artifact(dir.path(), b"payload", &hash, "tar.gz").unwrap();
        assert_eq!(path, again);
        // Temp leftovers never persist.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn staging_extension_comes_from_the_artifact_url() {
        assert_eq!(
            staging_extension_for_url("https://m.example/Keres_0.2_x64.msi"),
            "msi"
        );
        assert_eq!(
            staging_extension_for_url("https://m.example/Keres_0.2_universal.app.tar.gz"),
            "tar.gz"
        );
        assert_eq!(
            staging_extension_for_url("https://m.example/Keres_0.2_amd64.AppImage.tar.gz"),
            "tar.gz"
        );
        assert_eq!(
            staging_extension_for_url("https://m.example/latest.json"),
            ""
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn bundle_discovery_finds_the_single_app() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_app_bundle(dir.path()).is_none());
        std::fs::create_dir_all(dir.path().join("Keres.app").join("Contents")).unwrap();
        std::fs::create_dir_all(dir.path().join("noise")).unwrap();
        assert_eq!(
            find_app_bundle(dir.path()).unwrap(),
            dir.path().join("Keres.app")
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn appimage_discovery_finds_the_single_image() {
        let dir = tempfile::tempdir().unwrap();
        assert!(find_appimage(dir.path()).is_none());
        std::fs::write(dir.path().join("Keres_0.2_amd64.AppImage"), b"x").unwrap();
        assert_eq!(
            find_appimage(dir.path()).unwrap(),
            dir.path().join("Keres_0.2_amd64.AppImage")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn current_bundle_resolution_never_guesses() {
        assert_eq!(
            current_bundle_from_exe(Path::new("/Applications/Keres.app/Contents/MacOS/keres")),
            Some(PathBuf::from("/Applications/Keres.app"))
        );
        assert_eq!(current_bundle_from_exe(Path::new("/usr/bin/keres")), None);
        assert_eq!(current_bundle_from_exe(Path::new("keres")), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn appimage_target_prefers_the_mount_then_the_file() {
        assert_eq!(
            appimage_replace_target(
                Path::new("/usr/bin/keres"),
                Some("/tmp/.mount_KeresAbC123/Keres.AppImage")
            ),
            Some(PathBuf::from("/tmp/.mount_KeresAbC123/Keres.AppImage"))
        );
        assert_eq!(
            appimage_replace_target(Path::new("/home/u/Keres.AppImage"), None),
            Some(PathBuf::from("/home/u/Keres.AppImage"))
        );
        // Package installs: the package manager owns the files.
        assert_eq!(
            appimage_replace_target(Path::new("/usr/bin/keres"), None),
            None
        );
        assert_eq!(
            appimage_replace_target(Path::new("/usr/bin/keres"), Some("  ")),
            None
        );
    }
}
