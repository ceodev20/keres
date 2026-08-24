//! Managed Gecko acquisition: download the official Firefox installer and
//! extract it with an administrative MSI install.
//!
//! Mozilla publishes no Windows `.zip` for Firefox; the win64 release tree
//! contains only an NSIS `.exe` setup and an `.msi`. The `.exe` is a system
//! installer (it would write to Program Files and register itself), which is
//! wrong for a per-version managed runtime. Instead:
//!
//! ```text
//! fetch latest version  →  download "<version>.msi"  →  msiexec /a /qn  →  verify firefox.exe  →  manifest
//! ```
//!
//! `msiexec /a` (administrative install) extracts the MSI payload to a
//! `TARGETDIR` of our choosing without elevation, giving Keres a self-contained
//! runtime tree per version. The MSI layout nests the app under a `core`
//! directory, so the executable is located by scanning the extracted tree.
//!
//! Download integrity is verified functionally: a truncated MSI fails the
//! administrative install, a successful install must contain a Firefox
//! executable that reports a version, and `msiexec` is treated as unreliable
//! (exits are checked, never assumed). Mozilla publishes no digest for the
//! release MSI, so Stage 16 records the SHA-256 Keres observed at download
//! time into `manifest.json` (`verifiedAgainst: "self-recorded"`) — tamper
//! evidence for later audits, not verification.
//!
//! Only Windows is supported for managed acquisition. On other platforms
//! system discovery and `KERES_GECKO_PATH` remain the resolution path.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use crate::engines::common::{download::download_to, integrity, process::wait_for_exit};
use crate::engines::gecko::version::detect_version;
use crate::engines::EngineInstallResult;
use crate::errors::KeresError;

/// Mozilla product-details feed reporting the latest stable Firefox version.
pub const FIREFOX_VERSIONS_URL: &str =
    "https://product-details.mozilla.org/1.0/firefox_versions.json";

/// How long `msiexec /a` is allowed to run before it is killed and the install
/// reported failed. A ~100 MB MSI extracts in well under this.
pub const MSI_EXTRACT_TIMEOUT: Duration = Duration::from_secs(300);

/// Exit code 3010 is "success, but a reboot is required" — still a success for
/// an administrative extraction.
const MSI_REBOOT_REQUIRED_EXIT: i32 = 3010;

/// Maximum depth to search for the Firefox root inside an extracted MSI tree.
const MAX_FIND_DEPTH: usize = 4;

#[derive(Debug, Deserialize)]
struct FirefoxVersions {
    #[serde(rename = "LATEST_FIREFOX_VERSION")]
    latest: String,
}

/// The Firefox executable name for the current platform.
pub fn gecko_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "firefox.exe"
    } else {
        "firefox"
    }
}

/// The FTP path Mozilla publishes a given version's Windows MSI at.
pub fn firefox_msi_url(version: &str) -> String {
    format!(
        "https://ftp.mozilla.org/pub/firefox/releases/{version}/win64/en-US/Firefox Setup {version}.msi"
    )
}

/// Fetches the latest stable Firefox version from product-details.
fn fetch_latest_version() -> Result<String, KeresError> {
    let body = ureq::get(FIREFOX_VERSIONS_URL)
        .call()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to reach {FIREFOX_VERSIONS_URL}: {error}"
            ))
        })?
        .into_string()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to read response from {FIREFOX_VERSIONS_URL}: {error}"
            ))
        })?;
    serde_json::from_str::<FirefoxVersions>(&body)
        .map(|versions| versions.latest)
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "invalid version feed from {FIREFOX_VERSIONS_URL}: {error}"
            ))
        })
}

/// The latest stable Firefox version from product-details (Stage 17 engine
/// update check). Read-only.
pub fn latest_stable_version() -> Result<String, KeresError> {
    fetch_latest_version()
}

/// Runs `msiexec /a` to extract the MSI payload into `dest` without elevation.
fn extract_msi(msi_path: &Path, dest: &Path) -> Result<(), KeresError> {
    fs::create_dir_all(dest).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "unable to create {}: {error}",
            dest.display()
        ))
    })?;
    let target_dir = format!("TARGETDIR={}", dest.display());
    let mut command = Command::new("msiexec");
    command.args([
        "/a",
        &msi_path.display().to_string(),
        "/qn",
        "/norestart",
        &target_dir,
    ]);
    log::info!(
        "extracting Firefox installer {} into {}",
        msi_path.display(),
        dest.display()
    );
    let child = command.spawn().map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!("unable to start msiexec: {error}"))
    })?;
    let status = wait_for_exit(child, MSI_EXTRACT_TIMEOUT)?;
    if !status.success() && status.code() != Some(MSI_REBOOT_REQUIRED_EXIT) {
        return Err(KeresError::engine_runtime_verify_failed(format!(
            "msiexec failed to extract {} (exit {:?})",
            msi_path.display(),
            status.code()
        )));
    }
    Ok(())
}

/// Locates the Firefox root inside an extracted MSI tree.
///
/// The administrative layout nests the application (often under a `core`
/// directory), so we scan a bounded depth for a `firefox.exe` whose sibling
/// `browser/omni.ja` identifies a real Firefox root, preferring the shallowest.
pub fn locate_firefox_executable(root: &Path) -> Option<PathBuf> {
    locate_engine_executable(root, gecko_binary_name())
}

/// Locates a Gecko-family runtime root inside an extracted tree by searching
/// for a specific executable whose sibling `browser/omni.ja` identifies a real
/// runtime root, preferring the shallowest match within a bounded depth.
///
/// Camoufox ships its own binary name (`camoufox.exe`), so the search is
/// parameterized rather than hard-coding `firefox.exe`.
pub fn locate_engine_executable(root: &Path, binary: &str) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_FIND_DEPTH {
            continue;
        }
        let executable = dir.join(binary);
        if executable.is_file() && dir.join("browser").join("omni.ja").is_file() {
            if best
                .as_ref()
                .is_none_or(|(best_depth, _)| depth < *best_depth)
            {
                best = Some((depth, executable));
            }
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    best.map(|(_, executable)| executable)
}

/// Finds every installed version directory that contains a Firefox runtime and
/// returns the newest one.
pub fn scan_installed_versions(versions_dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(versions_dir) else {
        return Vec::new();
    };
    let mut installed = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(executable) = locate_firefox_executable(&dir) else {
            continue;
        };
        if let Some(version) = dir.file_name().and_then(|name| name.to_str()) {
            installed.push((version.to_string(), executable));
        }
    }
    installed.sort_by(|a, b| b.0.cmp(&a.0));
    installed
}

/// Performs the full managed install: resolve the latest stable Firefox,
/// download its Windows MSI, extract it, verify the runtime, and record a
/// manifest. Never called from launch paths.
pub fn install_gecko(root: &Path) -> Result<EngineInstallResult, KeresError> {
    if !cfg!(target_os = "windows") {
        return Err(KeresError::engine_runtime_download_failed(
            "managed Gecko installation is only supported on Windows; \
             use a system Firefox or set KERES_GECKO_PATH",
        ));
    }

    let versions_dir = root.join("versions");
    let downloads_dir = root.join("downloads");
    let manifest_path = root.join("manifest.json");

    fs::create_dir_all(&versions_dir).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!(
            "unable to create {}: {error}",
            versions_dir.display()
        ))
    })?;
    fs::create_dir_all(&downloads_dir).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!(
            "unable to create {}: {error}",
            downloads_dir.display()
        ))
    })?;

    let version = fetch_latest_version()?;
    let msi_url = firefox_msi_url(&version);
    let msi_path = downloads_dir.join(format!("firefox-{version}.msi"));
    log::info!("downloading Firefox {version} from {msi_url}");
    let downloaded_bytes = download_to(&msi_url, &msi_path)?;
    // Stage 16 integrity ledger: record what was downloaded (no upstream
    // digest exists to verify against — self-recorded evidence only).
    let artifact_sha256 = integrity::sha256_file(&msi_path)?;

    let final_dir = versions_dir.join(&version);
    if final_dir.exists() {
        fs::remove_dir_all(&final_dir).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to clear {}: {error}",
                final_dir.display()
            ))
        })?;
    }
    extract_msi(&msi_path, &final_dir)?;

    let executable = locate_firefox_executable(&final_dir).ok_or_else(|| {
        KeresError::engine_runtime_verify_failed(format!(
            "extraction did not produce a Firefox runtime in {}",
            final_dir.display()
        ))
    })?;

    let reported = detect_version(&executable).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "installed runtime at {} did not report a version: {error}",
            executable.display()
        ))
    })?;
    if reported != version {
        log::warn!(
            "installed Firefox reports {reported}, expected {version}; continuing with {reported}"
        );
    }

    integrity::write_engine_manifest(
        &manifest_path,
        &version,
        Some(integrity::IntegrityRecord {
            artifact_sha256,
            source_host: integrity::host_of(&msi_url),
            verified_against: integrity::VERIFIED_SELF_RECORDED,
        }),
    )?;

    let _ = fs::remove_file(&msi_path);
    log::info!("Firefox {version} installed at {}", final_dir.display());
    Ok(EngineInstallResult {
        version,
        executable: executable.display().to_string(),
        downloaded_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_name_is_platform_appropriate() {
        assert!(!gecko_binary_name().is_empty());
    }

    #[test]
    fn msi_url_points_at_official_ftp() {
        assert_eq!(
            firefox_msi_url("153.0.4"),
            "https://ftp.mozilla.org/pub/firefox/releases/153.0.4/win64/en-US/Firefox Setup 153.0.4.msi"
        );
    }

    #[test]
    fn parses_latest_version_feed() {
        let body = r#"{"LATEST_FIREFOX_VERSION":"153.0.4"}"#;
        let parsed: FirefoxVersions = serde_json::from_str(body).unwrap();
        assert_eq!(parsed.latest, "153.0.4");
    }

    #[test]
    fn locate_firefox_executable_finds_nested_core_layout() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("153.0.4").join("core");
        fs::create_dir_all(root.join("browser")).unwrap();
        fs::write(root.join(gecko_binary_name()), b"exe").unwrap();
        fs::write(root.join("browser").join("omni.ja"), b"omni").unwrap();
        let located = locate_firefox_executable(&temp.path().join("153.0.4")).unwrap();
        assert_eq!(located, root.join(gecko_binary_name()));
    }

    #[test]
    fn locate_firefox_executable_returns_none_without_browser_omni() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("core");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(gecko_binary_name()), b"exe").unwrap();
        assert!(locate_firefox_executable(temp.path()).is_none());
    }

    #[test]
    fn scan_installed_versions_sorts_newest_first() {
        let temp = tempfile::tempdir().unwrap();
        let versions = temp.path().join("versions");
        for (version, inner) in [("153.0.4", "core"), ("142.0", "")] {
            let dir = versions.join(version).join(inner);
            fs::create_dir_all(dir.join("browser")).unwrap();
            fs::write(dir.join(gecko_binary_name()), b"exe").unwrap();
            fs::write(dir.join("browser").join("omni.ja"), b"omni").unwrap();
        }
        let found = scan_installed_versions(&versions);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "153.0.4");
        assert_eq!(found[1].0, "142.0");
    }

    #[test]
    fn install_on_non_windows_is_structured_error() {
        if cfg!(target_os = "windows") {
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let error = install_gecko(&temp.path().join("gecko")).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_DOWNLOAD_FAILED");
    }
}
