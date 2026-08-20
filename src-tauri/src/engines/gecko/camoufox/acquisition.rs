//! Managed Camoufox acquisition: download, verify, extract (Stage 7A).
//!
//! Camoufox publishes self-contained platform `.zip` archives on GitHub
//! releases, e.g. `camoufox-152.0.4-beta.28-win.x86_64.zip`. Each asset
//! carries a `sha256` digest in the release API, so download integrity is
//! verified against it (stronger than CRC-32 alone).
//!
//! ```text
//! fetch latest release  →  match platform asset  →  download zip  →  verify sha256  →  extract  →  verify runtime  →  manifest
//! ```
//!
//! Nothing here runs at browser-launch time; launching only resolves already
//! installed runtimes.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::engines::common::archive;
use crate::engines::common::download::download_to;
use crate::engines::gecko::acquisition::locate_engine_executable;
use crate::engines::EngineInstallResult;
use crate::errors::KeresError;
use crate::runtime::model::now_millis;

/// The Camoufox executable name for the current platform. Camoufox ships its
/// own binary (`camoufox.exe` on Windows, `camoufox` elsewhere) rather than
/// `firefox.exe`, so runtime discovery must search for it explicitly.
pub fn camoufox_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "camoufox.exe"
    } else {
        "camoufox"
    }
}

/// The latest public release of the Camoufox browser (daijro/camoufox).
pub const CAMOUFOX_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/daijro/camoufox/releases/latest";

/// GitHub requires an identifying User-Agent on its API.
pub const GITHUB_USER_AGENT: &str = "keres-browser/0.1 (engine acquisition)";

/// Version prefix on release tags (`v152.0.4-beta.28` -> `152.0.4-beta.28`).
pub const CAMOUFOX_TAG_PREFIX: &str = "v";

/// The asset platform token for the current target, matching Camoufox release
/// naming (`win.x86_64`, `win.i686`, `lin.x86_64`, `lin.arm64`, `mac.x86_64`,
/// `mac.arm64`).
pub fn camoufox_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        if cfg!(target_arch = "x86_64") {
            "win.x86_64"
        } else {
            "win.i686"
        }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "mac.arm64"
        } else {
            "mac.x86_64"
        }
    } else if cfg!(target_os = "linux") {
        if cfg!(target_arch = "aarch64") {
            "lin.arm64"
        } else {
            "lin.x86_64"
        }
    } else {
        "unknown"
    }
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// Extracts the version from a release tag (`v152.0.4-beta.28` ->
/// `152.0.4-beta.28`). Returns the tag as-is when no prefix is present.
fn version_from_tag(tag: &str) -> String {
    tag.strip_prefix(CAMOUFOX_TAG_PREFIX)
        .unwrap_or(tag)
        .to_string()
}

/// Fetches and decodes the latest Camoufox release.
fn fetch_latest_release() -> Result<GitHubRelease, KeresError> {
    let body = ureq::get(CAMOUFOX_LATEST_RELEASE_URL)
        .set("User-Agent", GITHUB_USER_AGENT)
        .call()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to reach {CAMOUFOX_LATEST_RELEASE_URL}: {error}"
            ))
        })?
        .into_string()
        .map_err(|error| {
            KeresError::engine_runtime_download_failed(format!(
                "unable to read response from {CAMOUFOX_LATEST_RELEASE_URL}: {error}"
            ))
        })?;
    serde_json::from_str(&body).map_err(|error| {
        KeresError::engine_runtime_download_failed(format!(
            "invalid release feed from {CAMOUFOX_LATEST_RELEASE_URL}: {error}"
        ))
    })
}

/// Parses a `sha256:<hex>` digest string into the lowercase hex value.
fn digest_hex(digest: &str) -> Option<String> {
    digest
        .strip_prefix("sha256:")
        .map(|hex| hex.trim().to_ascii_lowercase())
}

/// Verifies a downloaded archive against the release's published digest.
/// A missing digest skips the check (functional verification still applies).
fn verify_sha256(path: &Path, digest: &str) -> Result<(), KeresError> {
    let Some(expected) = digest_hex(digest) else {
        log::warn!(
            "release asset has no sha256 digest; skipping digest check for {}",
            path.display()
        );
        return Ok(());
    };
    let bytes = fs::read(path).map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "unable to read downloaded archive {}: {error}",
            path.display()
        ))
    })?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if actual != expected {
        return Err(KeresError::engine_runtime_verify_failed(format!(
            "sha256 mismatch for {}: expected {expected}, got {actual}",
            path.display()
        )));
    }
    Ok(())
}

/// Finds every installed version directory that contains a Camoufox runtime
/// and returns the newest one.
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
        let Some(executable) = locate_engine_executable(&dir, camoufox_binary_name()) else {
            continue;
        };
        if let Some(version) = dir.file_name().and_then(|name| name.to_str()) {
            installed.push((version.to_string(), executable));
        }
    }
    installed.sort_by(|a, b| b.0.cmp(&a.0));
    installed
}

/// Performs the full managed install: resolve the latest Camoufox release,
/// download its platform archive, verify the sha256 digest, extract it, verify
/// the runtime, and record a manifest. Never called from launch paths.
pub fn install_camoufox(root: &Path) -> Result<EngineInstallResult, KeresError> {
    let platform = camoufox_platform();
    if platform == "unknown" {
        return Err(KeresError::engine_runtime_download_failed(
            "managed Camoufox installation is not supported on this platform",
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

    let release = fetch_latest_release()?;
    let version = version_from_tag(&release.tag_name);
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name.contains(platform) && asset.name.ends_with(".zip"))
        .ok_or_else(|| {
            KeresError::engine_runtime_download_failed(format!(
                "no Camoufox release asset for platform {platform} in {}",
                release.tag_name
            ))
        })?;

    let zip_path = downloads_dir.join(format!("{version}.zip"));
    log::info!(
        "downloading Camoufox {version} ({platform}) from {}",
        asset.browser_download_url
    );
    let downloaded_bytes = download_to(&asset.browser_download_url, &zip_path)?;
    if let Some(digest) = &asset.digest {
        verify_sha256(&zip_path, digest)?;
    }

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

    let executable =
        locate_engine_executable(&final_dir, camoufox_binary_name()).ok_or_else(|| {
            KeresError::engine_runtime_verify_failed(format!(
                "extraction did not produce a Camoufox runtime in {}",
                final_dir.display()
            ))
        })?;

    let manifest_json = serde_json::json!({
        "version": version,
        "installed_at_ms": now_millis(),
    });
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest_json).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to serialize manifest: {error}"
            ))
        })?,
    )
    .map_err(|error| {
        KeresError::engine_runtime_verify_failed(format!(
            "unable to write {}: {error}",
            manifest_path.display()
        ))
    })?;

    let _ = fs::remove_file(&zip_path);
    log::info!("Camoufox {version} installed at {}", final_dir.display());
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
    fn platform_token_is_known() {
        assert!(matches!(
            camoufox_platform(),
            "win.x86_64" | "win.i686" | "lin.x86_64" | "lin.arm64" | "mac.x86_64" | "mac.arm64"
        ));
    }

    #[test]
    fn version_strips_release_tag_prefix() {
        assert_eq!(version_from_tag("v152.0.4-beta.28"), "152.0.4-beta.28");
        assert_eq!(version_from_tag("152.0.4-beta.28"), "152.0.4-beta.28");
    }

    #[test]
    fn digest_hex_parses_sha256_prefix() {
        assert_eq!(digest_hex("sha256:AB12cd").as_deref(), Some("ab12cd"));
        assert_eq!(digest_hex("sha1:abcd"), None);
    }

    #[test]
    fn parses_release_with_digests() {
        let body = r#"{
            "tag_name": "v152.0.4-beta.28",
            "assets": [
                {
                    "name": "camoufox-152.0.4-beta.28-win.x86_64.zip",
                    "browser_download_url": "https://example.com/win.zip",
                    "digest": "sha256:386fc2f41139685f9a1a9cef0d024bc041d899c315ea538d561171b5b282e57d"
                }
            ]
        }"#;
        let release: GitHubRelease = serde_json::from_str(body).unwrap();
        assert_eq!(release.tag_name, "v152.0.4-beta.28");
        assert_eq!(
            release.assets[0].name,
            "camoufox-152.0.4-beta.28-win.x86_64.zip"
        );
        assert_eq!(
            release.assets[0].digest.as_deref(),
            Some("sha256:386fc2f41139685f9a1a9cef0d024bc041d899c315ea538d561171b5b282e57d")
        );
    }

    #[test]
    fn sha256_verification_rejects_mismatched_digest() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.zip");
        fs::write(&file, b"payload").unwrap();
        let error = verify_sha256(
            &file,
            "sha256:0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
    }

    #[test]
    fn sha256_verification_accepts_matching_digest() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.zip");
        fs::write(&file, b"payload").unwrap();
        let actual = format!("{:x}", Sha256::digest(b"payload"));
        verify_sha256(&file, &format!("sha256:{actual}")).unwrap();
    }

    #[test]
    fn sha256_verification_skips_without_digest() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.zip");
        fs::write(&file, b"payload").unwrap();
        verify_sha256(&file, "").unwrap();
    }

    #[test]
    fn scan_installed_versions_missing_dir_is_empty() {
        let temp = tempfile::tempdir().unwrap();
        assert!(scan_installed_versions(&temp.path().join("missing")).is_empty());
    }

    #[test]
    fn binary_name_is_platform_appropriate() {
        assert!(!camoufox_binary_name().is_empty());
        assert_ne!(
            camoufox_binary_name(),
            crate::engines::gecko::acquisition::gecko_binary_name()
        );
    }

    #[test]
    fn locate_finds_camoufox_binary_not_firefox() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("152.0.4-beta.28");
        fs::create_dir_all(root.join("browser")).unwrap();
        fs::write(root.join("camoufox.exe"), b"exe").unwrap();
        fs::write(root.join("browser").join("omni.ja"), b"omni").unwrap();
        let located = locate_engine_executable(&root, camoufox_binary_name()).unwrap();
        assert_eq!(located, root.join(camoufox_binary_name()));
        // A tree with only firefox.exe is not a Camoufox runtime.
        fs::write(root.join("firefox.exe"), b"exe").unwrap();
        fs::remove_file(root.join("camoufox.exe")).unwrap();
        assert!(locate_engine_executable(&root, camoufox_binary_name()).is_none());
    }
}
