//! Managed Chromium acquisition: download, verify, extract.
//!
//! Chrome for Testing publishes self-contained, redistributable Chromium
//! builds for every platform as `.zip` archives. Acquisition is two-phase and
//! explicit:
//!
//! ```text
//! download zip  →  extract to versions/<version>/ (CRC-32 verified)  →  manifest
//! ```
//!
//! Chrome for Testing stopped publishing SHA-256 digests in its JSON API, so
//! download integrity is verified functionally instead: the `zip` crate
//! validates each entry's CRC-32 while extracting, a corrupted archive fails
//! extraction with `ENGINE_RUNTIME_VERIFY_FAILED`, and a successful install
//! must contain the Chromium executable.
//!
//! Stage 16 added the shared integrity ledger: the SHA-256 Keres observed at
//! download time is recorded into `manifest.json` (`verifiedAgainst:
//! "self-recorded"`). Upstream publishes no digest to check against, so this
//! is tamper *evidence* for later audits, not verification — stated honestly.
//!
//! Nothing here runs at browser-launch time. Launching only resolves already
//! installed runtimes; it never blocks on a download.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::engines::common::{archive, download::download_to, integrity};
use crate::engines::EngineInstallResult;
use crate::errors::KeresError;

/// Chrome for Testing "last known good" manifest. Only the `Stable` channel is
/// used; a version-pinned release is not needed because acquisition is an
/// explicit, user-visible action.
pub const CFT_LAST_KNOWN_GOOD_URL: &str =
    "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";

#[derive(Debug, Deserialize)]
struct CftLastKnownGood {
    channels: CftChannels,
}

#[derive(Debug, Deserialize)]
struct CftChannels {
    #[serde(rename = "Stable")]
    stable: CftChannel,
}

#[derive(Debug, Deserialize)]
struct CftChannel {
    version: String,
    downloads: CftDownloads,
}

#[derive(Debug, Deserialize)]
struct CftDownloads {
    chrome: Vec<CftArtifact>,
}

#[derive(Debug, Deserialize)]
struct CftArtifact {
    platform: String,
    url: String,
}

/// The Chrome for Testing platform token for the current target.
pub fn cft_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "win64"
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "mac-arm64"
        } else {
            "mac-x64"
        }
    } else if cfg!(target_os = "linux") {
        "linux64"
    } else {
        "unknown"
    }
}

/// The Chromium executable name for the current platform.
pub fn chromium_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "chrome.exe"
    } else {
        "chrome"
    }
}

/// Fetches and decodes the Chrome for Testing manifest.
fn fetch_cft_manifest() -> Result<CftLastKnownGood, KeresError> {
    let body = ureq::get(CFT_LAST_KNOWN_GOOD_URL)
        .call()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to reach {CFT_LAST_KNOWN_GOOD_URL}: {error}"
            ))
        })?
        .into_string()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to read response from {CFT_LAST_KNOWN_GOOD_URL}: {error}"
            ))
        })?;
    serde_json::from_str(&body).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!(
            "invalid manifest from {CFT_LAST_KNOWN_GOOD_URL}: {error}"
        ))
    })
}

/// The latest stable Chrome for Testing version from the upstream feed
/// (Stage 17 engine update check). Read-only.
pub fn latest_stable_version() -> Result<String, KeresError> {
    Ok(fetch_cft_manifest()?.channels.stable.version)
}

/// Finds every installed version directory that contains a Chromium binary and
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
        let executable = dir.join(chromium_binary_name());
        if !executable.is_file() {
            continue;
        }
        if let Some(version) = dir.file_name().and_then(|name| name.to_str()) {
            installed.push((version.to_string(), executable));
        }
    }
    installed.sort_by(|a, b| b.0.cmp(&a.0));
    installed
}

/// Performs the full managed install: resolve latest stable, download, extract
/// (CRC-32 verified), flatten, and record a manifest. Never called from launch
/// paths.
pub fn install_chromium(root: &Path) -> Result<EngineInstallResult, KeresError> {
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

    let manifest = fetch_cft_manifest()?;
    let version = manifest.channels.stable.version.clone();
    let platform = cft_platform();
    let artifact = manifest
        .channels
        .stable
        .downloads
        .chrome
        .iter()
        .find(|artifact| artifact.platform == platform)
        .ok_or_else(|| {
            KeresError::engine_runtime_download_failed(format!(
                "no Chrome for Testing artifact for platform {platform}"
            ))
        })?;

    let zip_path = downloads_dir.join(format!("{version}.zip"));
    log::info!(
        "downloading Chromium {version} ({platform}) from {}",
        artifact.url
    );
    let downloaded_bytes = download_to(&artifact.url, &zip_path)?;
    // Stage 16 integrity ledger: record what was downloaded (no upstream
    // digest exists to verify against — self-recorded evidence only).
    let artifact_sha256 = integrity::sha256_file(&zip_path)?;

    let final_dir = versions_dir.join(&version);
    if final_dir.exists() {
        fs::remove_dir_all(&final_dir).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to clear {}: {error}",
                final_dir.display()
            ))
        })?;
    }
    let staging = root.join(".staging").join(&version);
    if staging.exists() {
        let _ = fs::remove_dir_all(&staging);
    }
    archive::extract_zip(&zip_path, &staging)?;
    archive::flatten_single_root(&staging, &final_dir)?;
    let _ = fs::remove_dir_all(&staging);

    let executable = final_dir.join(chromium_binary_name());
    if !executable.is_file() {
        return Err(KeresError::engine_runtime_verify_failed(format!(
            "installed runtime is missing {}",
            executable.display()
        )));
    }

    integrity::write_engine_manifest(
        &manifest_path,
        &version,
        Some(integrity::IntegrityRecord {
            artifact_sha256,
            source_host: integrity::host_of(&artifact.url),
            verified_against: integrity::VERIFIED_SELF_RECORDED,
        }),
    )?;

    let _ = fs::remove_file(&zip_path);
    log::info!("Chromium {version} installed at {}", final_dir.display());
    Ok(EngineInstallResult {
        version,
        executable: executable.display().to_string(),
        downloaded_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(zip_path: &Path, files: &[(&str, &[u8])]) {
        let file = std::fs::File::create(zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, contents) in files {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn platform_token_is_known() {
        assert!(matches!(
            cft_platform(),
            "win64" | "mac-arm64" | "mac-x64" | "linux64"
        ));
    }

    #[test]
    fn binary_name_is_platform_appropriate() {
        assert!(!chromium_binary_name().is_empty());
    }

    #[test]
    fn parses_manifest_without_sha256_digests() {
        // Chrome for Testing no longer publishes sha256 digests in its JSON
        // API; artifacts carry only `platform` and `url`.
        let body = r#"{
            "channels": {
                "Stable": {
                    "version": "152.0.7977.42",
                    "downloads": {
                        "chrome": [
                            {"platform": "win64", "url": "https://example.com/chrome-win64.zip"}
                        ]
                    }
                }
            }
        }"#;
        let manifest: CftLastKnownGood = serde_json::from_str(body).unwrap();
        assert_eq!(manifest.channels.stable.version, "152.0.7977.42");
        assert_eq!(manifest.channels.stable.downloads.chrome.len(), 1);
        assert_eq!(
            manifest.channels.stable.downloads.chrome[0].platform,
            "win64"
        );
    }

    #[test]
    fn truncated_zip_is_rejected() {
        // A download that stops early (or otherwise loses bytes) must fail
        // extraction instead of producing a partial runtime.
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("trunc.zip");
        make_zip(&zip_path, &[("dir/file.txt", b"payload")]);
        let bytes = std::fs::read(&zip_path).unwrap();
        std::fs::write(&zip_path, &bytes[..bytes.len() - 10]).unwrap();

        let error = archive::extract_zip(&zip_path, &temp.path().join("out")).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
    }

    #[test]
    fn extract_zip_writes_files() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("a.zip");
        make_zip(&zip_path, &[("dir/file.txt", b"payload")]);
        let dest = temp.path().join("out");
        archive::extract_zip(&zip_path, &dest).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("dir").join("file.txt")).unwrap(),
            "payload"
        );
    }

    #[test]
    fn extract_zip_rejects_path_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let zip_path = temp.path().join("evil.zip");
        make_zip(&zip_path, &[("../evil.txt", b"bad")]);
        let dest = temp.path().join("out");
        let error = archive::extract_zip(&zip_path, &dest).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
        assert!(!temp.path().join("evil.txt").exists());
    }

    #[test]
    fn scan_installed_versions_finds_newest() {
        let temp = tempfile::tempdir().unwrap();
        let versions = temp.path().join("versions");
        std::fs::create_dir_all(&versions).unwrap();
        std::fs::create_dir_all(versions.join("140.0.1")).unwrap();
        std::fs::write(versions.join("140.0.1").join("chrome.exe"), b"exe").unwrap();
        std::fs::create_dir_all(versions.join("141.0.2")).unwrap();
        std::fs::write(versions.join("141.0.2").join("chrome.exe"), b"exe").unwrap();
        std::fs::create_dir_all(versions.join("no-binary")).unwrap();

        let found = scan_installed_versions(&versions);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "141.0.2");
        assert_eq!(found[1].0, "140.0.1");
    }

    #[test]
    fn scan_installed_versions_missing_dir_is_empty() {
        let temp = tempfile::tempdir().unwrap();
        assert!(scan_installed_versions(&temp.path().join("missing")).is_empty());
    }
}
