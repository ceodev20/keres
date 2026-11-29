//! Managed Camoufox acquisition: download, verify, extract (Stage 7A).
//!
//! Camoufox publishes self-contained platform `.zip` archives on GitHub
//! releases, e.g. `camoufox-152.0.4-beta.28-win.x86_64.zip`. Each asset
//! carries a `sha256` digest in the release API, so download integrity is
//! verified against it (stronger than CRC-32 alone).
//!
//! Stage 16 made verification **fail-closed**: a release asset without a
//! usable `sha256:` digest is refused — the install never proceeds on an
//! unverified download (AGENTS.md §51). The verified digest and source host
//! are recorded in `manifest.json` through the shared integrity ledger.
//!
//! ```text
//! fetch latest release  →  match platform asset  →  require digest  →  download zip  →  verify sha256  →  extract  →  verify runtime  →  manifest
//! ```
//!
//! Nothing here runs at browser-launch time; launching only resolves already
//! installed runtimes.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::engines::common::{archive, download::download_to, integrity};
use crate::engines::gecko::acquisition::locate_engine_executable;
use crate::engines::EngineInstallResult;
use crate::errors::KeresError;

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

/// The latest Camoufox release version from the GitHub feed (Stage 17 engine
/// update check). Read-only.
pub fn latest_release_version() -> Result<String, KeresError> {
    Ok(version_from_tag(&fetch_latest_release()?.tag_name))
}

/// Parses a `sha256:<hex>` digest string into the lowercase hex value.
/// Anything that is not a well-formed 64-character SHA-256 hex string is
/// treated as *no digest* (Stage 16 fail-closed policy).
fn digest_hex(digest: &str) -> Option<String> {
    let hex = digest.strip_prefix("sha256:").map(str::trim)?;
    if hex.len() != 64 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(hex.to_ascii_lowercase())
}

/// Verifies a downloaded archive against the release's published digest.
///
/// Fail-closed (Stage 16): a missing or malformed digest is a hard error —
/// an unverified download never reaches extraction.
fn verify_sha256(path: &Path, digest: &str) -> Result<String, KeresError> {
    let expected = digest_hex(digest).ok_or_else(|| {
        KeresError::engine_runtime_verify_failed(format!(
            "release asset published no usable sha256 digest; refusing unverified download {}",
            path.display()
        ))
    })?;
    let actual = crate::engines::common::integrity::sha256_file(path)?;
    if actual != expected {
        return Err(KeresError::engine_runtime_verify_failed(format!(
            "sha256 mismatch for {}: expected {expected}, got {actual}",
            path.display()
        )));
    }
    Ok(actual)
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

/// Zip archives do not carry Unix execute bits, so the extracted Camoufox
/// binary would otherwise fail with `PROCESS_SPAWN_FAILED` on Linux.
fn make_executable(_path: &Path) -> Result<(), KeresError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(_path)
            .map_err(|error| {
                KeresError::engine_runtime_verify_failed(format!(
                    "unable to inspect {}: {error}",
                    _path.display()
                ))
            })?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(_path, permissions).map_err(|error| {
            KeresError::engine_runtime_verify_failed(format!(
                "unable to make {} executable: {error}",
                _path.display()
            ))
        })?;
    }
    Ok(())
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
    // Fail-closed (Stage 16): refuse the install before downloading anything
    // when the release publishes no digest to verify against.
    let digest = asset.digest.as_deref().ok_or_else(|| {
        KeresError::engine_runtime_download_failed(format!(
            "Camoufox release {} publishes no sha256 digest for {platform}; \
             refusing an unverified install",
            release.tag_name
        ))
    })?;

    let zip_path = downloads_dir.join(format!("{version}.zip"));
    log::info!(
        "downloading Camoufox {version} ({platform}) from {}",
        asset.browser_download_url
    );
    let downloaded_bytes = download_to(&asset.browser_download_url, &zip_path)?;
    let verified_sha256 = verify_sha256(&zip_path, digest)?;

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
    make_executable(&executable)?;

    integrity::write_engine_manifest(
        &manifest_path,
        &version,
        Some(integrity::IntegrityRecord {
            artifact_sha256: verified_sha256,
            source_host: integrity::host_of(&asset.browser_download_url),
            verified_against: integrity::VERIFIED_AGAINST_RELEASE,
        }),
    )?;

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
    use sha2::{Digest, Sha256};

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
        assert_eq!(digest_hex("sha256:AB12cd").as_deref(), None);
        let full = format!("sha256:{}", "a".repeat(64));
        assert_eq!(digest_hex(&full).as_deref(), Some("a".repeat(64).as_str()));
    }

    #[test]
    fn digest_hex_rejects_malformed_shapes() {
        // Only a well-formed 64-hex-char SHA-256 counts as a usable digest.
        assert!(digest_hex("").is_none());
        assert!(digest_hex("sha256:").is_none());
        assert!(digest_hex("sha1:abcd").is_none());
        assert!(digest_hex(&format!("sha256:{}", "g".repeat(64))).is_none());
        assert!(digest_hex(&format!("sha256:{}", "a".repeat(63))).is_none());
        assert!(digest_hex(&format!("sha256:{}", "a".repeat(65))).is_none());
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

    #[cfg(unix)]
    #[test]
    fn make_executable_sets_unix_execute_bits() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("camoufox");
        fs::write(&file, b"payload").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        make_executable(&file).unwrap();
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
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
        let verified = verify_sha256(&file, &format!("sha256:{actual}")).unwrap();
        assert_eq!(verified, actual);
    }

    #[test]
    fn sha256_verification_fails_closed_without_digest() {
        // Stage 16: a release asset without a digest is a hard error, never a
        // skipped check — an unverified download must not be installable.
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.zip");
        fs::write(&file, b"payload").unwrap();
        let error = verify_sha256(&file, "").unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_VERIFY_FAILED");
    }

    #[test]
    fn sha256_verification_fails_closed_on_malformed_digest() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("a.zip");
        fs::write(&file, b"payload").unwrap();
        for malformed in ["", "sha1:abcd", "md5:abcd", "sha256:"] {
            let error = verify_sha256(&file, malformed).unwrap_err();
            assert_eq!(
                error.code, "ENGINE_RUNTIME_VERIFY_FAILED",
                "digest {malformed:?} must be refused"
            );
        }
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
