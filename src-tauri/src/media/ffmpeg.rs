//! Managed FFmpeg acquisition (ADR-099).
//!
//! Keres never bundles FFmpeg in the installer. The first real media render
//! probes an existing managed copy, then a system FFmpeg, and only then lazily
//! downloads a pinned release archive into the shared `tools_dir`. Every
//! download is SHA-256 verified against the manifest before decompression, and
//! the installed binary is probed for the exact filters/encoders the renderer
//! needs. A failed verification or missing capability fails closed.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::engines::common::integrity::sha256_file as hash_file;
use crate::media::process;
use crate::media::{MEDIA_MAX_FFMPEG_BINARY_BYTES, MEDIA_MAX_FFMPEG_DOWNLOAD_BYTES};

/// One pinned FFmpeg binary artifact for a target platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FfmpegArtifact {
    pub platform: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub binary_name: &'static str,
    pub source: &'static str,
}

/// Pinned `ffmpeg-static` release assets. These are immutable release URLs
/// (not a rolling "latest" branch); checksums were recorded from the b6.1.1
/// release assets. Windows/Linux builds are GPLv3; macOS builds are GPL.
pub const FFMPEG_ARTIFACTS: &[FfmpegArtifact] = &[
    FfmpegArtifact {
        platform: "windows-x86_64",
        url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-win32-x64.gz",
        sha256: "8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77",
        version: "6.1.1",
        license: "GPL-3.0",
        binary_name: "ffmpeg.exe",
        source: "ffmpeg-static b6.1.1 (gyan.dev essentials build)",
    },
    FfmpegArtifact {
        platform: "linux-x86_64",
        url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-linux-x64.gz",
        sha256: "bfe8a8fc511530457b528c48d77b5737527b504a3797a9bc4866aeca69c2dffa",
        version: "7.0.2",
        license: "GPL-3.0",
        binary_name: "ffmpeg",
        source: "ffmpeg-static b6.1.1 (johnvansickle static build)",
    },
    FfmpegArtifact {
        platform: "linux-aarch64",
        url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-linux-arm64.gz",
        sha256: "754a678672298bc68156adff58aa7385a592c2b30b1d0ae8750c45c915c4bac0",
        version: "7.0.2",
        license: "GPL-3.0",
        binary_name: "ffmpeg",
        source: "ffmpeg-static b6.1.1 (johnvansickle static build)",
    },
    FfmpegArtifact {
        platform: "macos-x86_64",
        url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-x64.gz",
        sha256: "929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106",
        version: "8.0",
        license: "GPL-3.0",
        binary_name: "ffmpeg",
        source: "ffmpeg-static b6.1.1 (evermeet.cx build)",
    },
    FfmpegArtifact {
        platform: "macos-aarch64",
        url: "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-darwin-arm64.gz",
        sha256: "8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa",
        version: "8.0",
        license: "GPL-3.0",
        binary_name: "ffmpeg",
        source: "ffmpeg-static b6.1.1 (evermeet.cx build)",
    },
];

/// Required FFmpeg filters for captions, transitions, and ducked music.
pub const REQUIRED_FILTERS: &[&str] = &["ass", "xfade", "acrossfade", "sidechaincompress"];
/// Required encoders for the output container.
pub const REQUIRED_ENCODERS: &[&str] = &["libx264", "aac"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegInfo {
    pub version_line: String,
    pub source: String,
}

/// Returns the pinned artifact for the current compile target, if supported.
pub fn artifact_for_current_platform() -> Option<&'static FfmpegArtifact> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    const PLATFORM: &str = "windows-x86_64";
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    const PLATFORM: &str = "linux-x86_64";
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    const PLATFORM: &str = "linux-aarch64";
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    const PLATFORM: &str = "macos-x86_64";
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    const PLATFORM: &str = "macos-aarch64";
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    )))]
    const PLATFORM: &str = "unsupported";
    artifact_for_platform(PLATFORM)
}

pub fn artifact_for_platform(platform: &str) -> Option<&'static FfmpegArtifact> {
    FFMPEG_ARTIFACTS
        .iter()
        .find(|artifact| artifact.platform == platform)
}

fn binary_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

fn managed_path(tools_dir: &Path, artifact: &FfmpegArtifact) -> PathBuf {
    tools_dir
        .join("ffmpeg")
        .join(artifact.version)
        .join(artifact.binary_name)
}

/// Resolves a usable FFmpeg binary: managed verified copy, then a probed
/// system install, then the pinned lazy download. A managed copy that fails to
/// probe is ignored and replaced by a fresh verified download.
pub fn ensure_ffmpeg(tools_dir: &Path) -> Result<PathBuf, String> {
    let artifact = artifact_for_current_platform();
    if let Some(artifact) = artifact {
        let managed = managed_path(tools_dir, artifact);
        if managed.is_file() {
            match probe_ffmpeg(&managed) {
                Ok(info) => {
                    log::debug!(
                        target: "keres::media",
                        "using managed FFmpeg ({})",
                        info.version_line
                    );
                    return Ok(managed);
                }
                Err(error) => {
                    log::warn!(
                        target: "keres::media",
                        "managed FFmpeg failed capability probe: {error}"
                    );
                }
            }
        }
    }

    for system in find_system_ffmpeg() {
        match probe_ffmpeg(&system) {
            Ok(info) => {
                log::info!(
                    target: "keres::media",
                    "using system FFmpeg ({})",
                    info.version_line
                );
                return Ok(system);
            }
            Err(error) => {
                log::warn!(
                    target: "keres::media",
                    "system FFmpeg at {} lacks required media capabilities: {error}",
                    system.display()
                );
            }
        }
    }

    let Some(artifact) = artifact else {
        return Err(
            "FFmpeg is not installed and Keres has no verified download for this platform. Install a full FFmpeg build (with libass, xfade, acrossfade, libx264, aac) and make it available on PATH."
                .to_string(),
        );
    };
    download_and_install(tools_dir, artifact)
}

/// Finds an absolute FFmpeg binary on PATH, skipping relative entries (which
/// on Windows could resolve against the current directory).
fn find_system_ffmpeg() -> Vec<PathBuf> {
    let Some(path) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let name = binary_name();
    let mut candidates = Vec::new();
    for directory in std::env::split_paths(&path) {
        if directory.as_os_str().is_empty() || !directory.is_absolute() {
            continue;
        }
        let candidate = directory.join(name);
        if !candidate.is_file() {
            continue;
        }
        let canonical = candidate.canonicalize().unwrap_or(candidate);
        if canonical.is_file() && !candidates.contains(&canonical) {
            candidates.push(canonical);
        }
    }
    candidates
}

/// Probes version and required filters/encoders. Every invocation is bounded.
pub fn probe_ffmpeg(ffmpeg: &Path) -> Result<FfmpegInfo, String> {
    let timeout = Duration::from_secs(20);
    let version = process::run_capture(
        ffmpeg,
        &["-hide_banner".into(), "-version".into()],
        None,
        timeout,
    )?;
    if !version.success {
        return Err(format!(
            "FFmpeg version probe failed (exit {:?})",
            version.status_code
        ));
    }
    let filters = process::run_capture(
        ffmpeg,
        &["-hide_banner".into(), "-filters".into()],
        None,
        timeout,
    )?;
    if !filters.success {
        return Err("FFmpeg filters probe failed".to_string());
    }
    let encoders = process::run_capture(
        ffmpeg,
        &["-hide_banner".into(), "-encoders".into()],
        None,
        timeout,
    )?;
    if !encoders.success {
        return Err("FFmpeg encoders probe failed".to_string());
    }
    parse_probe(&version.stdout, &filters.stdout, &encoders.stdout)
}

/// Pure parser for the three probe outputs (unit-testable without FFmpeg).
pub fn parse_probe(
    version_out: &str,
    filters_out: &str,
    encoders_out: &str,
) -> Result<FfmpegInfo, String> {
    let version_line = version_out
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("ffmpeg version"))
        .ok_or_else(|| "FFmpeg did not report a version line".to_string())?;
    let missing_filters: Vec<&str> = REQUIRED_FILTERS
        .iter()
        .copied()
        .filter(|name| !has_token(filters_out, name))
        .collect();
    if !missing_filters.is_empty() {
        return Err(format!(
            "FFmpeg is missing required filters (install a full build with libass): {}",
            missing_filters.join(", ")
        ));
    }
    let missing_encoders: Vec<&str> = REQUIRED_ENCODERS
        .iter()
        .copied()
        .filter(|name| !has_token(encoders_out, name))
        .collect();
    if !missing_encoders.is_empty() {
        return Err(format!(
            "FFmpeg is missing required encoders: {}",
            missing_encoders.join(", ")
        ));
    }
    Ok(FfmpegInfo {
        version_line: version_line.chars().take(200).collect(),
        source: "probed".to_string(),
    })
}

fn has_token(output: &str, token: &str) -> bool {
    output
        .lines()
        .any(|line| line.split_whitespace().any(|word| word == token))
}

struct FileLock {
    path: PathBuf,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn acquire_download_lock(tools_dir: &Path) -> Result<FileLock, String> {
    let lock_dir = tools_dir.join("ffmpeg");
    fs::create_dir_all(&lock_dir)
        .map_err(|error| format!("unable to prepare FFmpeg tools folder: {error}"))?;
    let path = lock_dir.join(".download.lock");
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let _ = write!(file, "pid={}", std::process::id());
                return Ok(FileLock { path });
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .map(|age| age > Duration::from_secs(600))
                    .unwrap_or(false);
                if stale {
                    let _ = fs::remove_file(&path);
                    continue;
                }
                if Instant::now() >= deadline {
                    return Err(
                        "another FFmpeg download is still in progress; try again shortly"
                            .to_string(),
                    );
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(error) => {
                return Err(format!("unable to lock FFmpeg install: {error}"));
            }
        }
    }
}

fn download_and_install(tools_dir: &Path, artifact: &FfmpegArtifact) -> Result<PathBuf, String> {
    let _lock = acquire_download_lock(tools_dir)?;

    // Another process may have finished while we waited for the lock.
    let final_path = managed_path(tools_dir, artifact);
    if final_path.is_file() {
        if probe_ffmpeg(&final_path).is_ok() {
            return Ok(final_path);
        }
        let _ = fs::remove_file(&final_path);
    }

    let download_dir = tools_dir.join("ffmpeg");
    fs::create_dir_all(&download_dir)
        .map_err(|error| format!("unable to create FFmpeg tools folder: {error}"))?;
    let part_path = download_dir.join(format!("download-{}.part.gz", artifact.version));
    let gzip_path = download_dir.join(format!("download-{}.gz", artifact.version));

    log::info!(
        target: "keres::media",
        "downloading FFmpeg {} from {}",
        artifact.version,
        artifact.source
    );
    let downloaded = download_to(&part_path, artifact.url, MEDIA_MAX_FFMPEG_DOWNLOAD_BYTES)?;
    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err("FFmpeg download returned no bytes".to_string());
    }
    verify_sha256(&part_path, artifact.sha256)?;
    if gzip_path.exists() {
        let _ = fs::remove_file(&gzip_path);
    }
    fs::rename(&part_path, &gzip_path)
        .map_err(|error| format!("unable to finalize FFmpeg download: {error}"))?;

    let staging_dir = tempfile::Builder::new()
        .prefix("ffmpeg-install-")
        .tempdir_in(&download_dir)
        .map_err(|error| format!("unable to prepare FFmpeg staging folder: {error}"))?;
    let staged_binary = staging_dir.path().join(artifact.binary_name);
    let binary_bytes = decompress_gzip(&gzip_path, &staged_binary, MEDIA_MAX_FFMPEG_BINARY_BYTES)?;
    let _ = fs::remove_file(&gzip_path);
    set_executable(&staged_binary)?;
    let info = probe_ffmpeg(&staged_binary)
        .map_err(|error| format!("downloaded FFmpeg failed capability verification: {error}"))?;

    if let Some(parent) = final_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("unable to create FFmpeg version folder: {error}"))?;
    }
    // Windows cannot rename over an existing file; remove a stale/corrupt copy.
    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&staged_binary, &final_path)
        .map_err(|error| format!("unable to install FFmpeg: {error}"))?;
    let notice = final_path
        .parent()
        .map(|parent| parent.join("NOTICE.txt"))
        .unwrap_or_else(|| download_dir.join("NOTICE.txt"));
    let _ = fs::write(
        &notice,
        format!(
            "Source: {}\nVersion: {}\nLicense: {}\nURL: {}\nSHA-256 (gzip): {}\nBinary bytes: {}\n",
            artifact.source,
            artifact.version,
            artifact.license,
            artifact.url,
            artifact.sha256,
            binary_bytes
        ),
    );
    log::info!(
        target: "keres::media",
        "installed verified FFmpeg {} ({} bytes, {}): {}",
        artifact.version,
        binary_bytes,
        info.version_line,
        final_path.display()
    );
    Ok(final_path)
}

fn download_to(dest: &Path, url: &str, max_bytes: u64) -> Result<u64, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(120))
        .build();
    let response = agent
        .get(url)
        .call()
        .map_err(|error| format!("unable to download FFmpeg from {url}: {error}"))?;
    if let Some(length) = response
        .header("Content-Length")
        .and_then(|value| value.trim().parse::<u64>().ok())
    {
        if length > max_bytes {
            return Err(format!(
                "FFmpeg download exceeds the {max_bytes} byte limit"
            ));
        }
    }
    let mut reader = response.into_reader();
    let mut file = File::create(dest)
        .map_err(|error| format!("unable to create FFmpeg download file: {error}"))?;
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("FFmpeg download interrupted: {error}"))?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > max_bytes {
            let _ = fs::remove_file(dest);
            return Err(format!(
                "FFmpeg download exceeds the {max_bytes} byte limit"
            ));
        }
        file.write_all(&buffer[..read])
            .map_err(|error| format!("unable to write FFmpeg download: {error}"))?;
    }
    file.flush()
        .map_err(|error| format!("unable to finish FFmpeg download: {error}"))?;
    Ok(total)
}

/// Verifies a file against the pinned lowercase SHA-256. Fails closed.
pub fn verify_sha256(path: &Path, expected: &str) -> Result<String, String> {
    let expected = expected.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return Err("FFmpeg manifest has no valid pinned SHA-256".to_string());
    }
    let actual = hash_file(path)
        .map_err(|error| format!("unable to hash FFmpeg download: {}", error.message))?;
    if actual != expected {
        let _ = fs::remove_file(path);
        return Err(format!(
            "FFmpeg download failed SHA-256 verification (expected {expected}, got {actual}); refusing to install"
        ));
    }
    Ok(actual)
}

fn decompress_gzip(source: &Path, dest: &Path, max_bytes: u64) -> Result<u64, String> {
    let file =
        File::open(source).map_err(|error| format!("unable to open FFmpeg archive: {error}"))?;
    let mut decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
    let mut output =
        File::create(dest).map_err(|error| format!("unable to create FFmpeg binary: {error}"))?;
    let mut total = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = decoder
            .read(&mut buffer)
            .map_err(|error| format!("invalid FFmpeg gzip archive: {error}"))?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if total > max_bytes {
            let _ = fs::remove_file(dest);
            return Err(format!("FFmpeg binary exceeds the {max_bytes} byte limit"));
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| format!("unable to write FFmpeg binary: {error}"))?;
    }
    output
        .flush()
        .map_err(|error| format!("unable to finish FFmpeg binary: {error}"))?;
    Ok(total)
}

fn set_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)
            .map_err(|error| format!("unable to read FFmpeg permissions: {error}"))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions)
            .map_err(|error| format!("unable to mark FFmpeg executable: {error}"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_pinned_and_complete() {
        assert!(!FFMPEG_ARTIFACTS.is_empty());
        for artifact in FFMPEG_ARTIFACTS {
            assert!(
                artifact.url.starts_with("https://"),
                "{}",
                artifact.platform
            );
            assert_eq!(artifact.sha256.len(), 64, "{}", artifact.platform);
            assert!(artifact
                .sha256
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()));
            assert!(!artifact.version.is_empty());
            assert!(!artifact.license.is_empty());
            assert!(!artifact.binary_name.is_empty());
            assert!(artifact.url.ends_with(".gz"));
        }
        assert!(artifact_for_platform("linux-x86_64").is_some());
        assert!(artifact_for_platform("plan9-mips").is_none());
    }

    #[test]
    fn probe_parser_requires_filters_and_encoders() {
        let version = "ffmpeg version 6.1.1-essentials_build Copyright (c) 2000-2023\n";
        let filters = "Filters:\n T.. ass V->V Render ASS\n .S. xfade VV->V Crossfade\n ... acrossfade AA->A Cross fade\n ..C sidechaincompress AA->A Sidechain\n";
        let encoders = "Encoders:\n V....D libx264 H.264\n A....D aac AAC\n";
        let info = parse_probe(version, filters, encoders).unwrap();
        assert!(info.version_line.contains("6.1.1"));

        let missing_ass = "Filters:\n .S. xfade VV->V\n";
        let error = parse_probe(version, missing_ass, encoders).unwrap_err();
        assert!(error.contains("ass"), "{error}");
        assert!(error.contains("libass"), "{error}");

        let missing_x264 = "Encoders:\n A....D aac AAC\n";
        let error = parse_probe(version, filters, missing_x264).unwrap_err();
        assert!(error.contains("libx264"), "{error}");

        assert!(parse_probe("not ffmpeg", filters, encoders).is_err());
    }

    #[test]
    fn sha256_verification_fails_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.bin");
        fs::write(&path, b"abc").unwrap();
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(verify_sha256(&path, expected).unwrap(), expected);

        let wrong = "0000000000000000000000000000000000000000000000000000000000000000";
        let error = verify_sha256(&path, wrong).unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        assert!(!path.exists(), "a mismatched download is removed");
        assert!(verify_sha256(&path, "not-a-digest").is_err());
    }

    #[test]
    fn gzip_decompression_is_bounded() {
        use flate2::write::GzEncoder;
        use flate2::Compression;

        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("bin.gz");
        let dest = dir.path().join("bin");
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"hello ffmpeg").unwrap();
        let compressed = encoder.finish().unwrap();
        fs::write(&source, compressed).unwrap();
        let bytes = decompress_gzip(&source, &dest, 1024).unwrap();
        assert_eq!(bytes, 12);
        assert_eq!(fs::read(&dest).unwrap(), b"hello ffmpeg");

        let error = decompress_gzip(&source, &dest, 4).unwrap_err();
        assert!(error.contains("exceeds"), "{error}");
        assert!(!dest.exists());
    }

    #[test]
    fn managed_path_is_versioned_and_global() {
        let artifact = artifact_for_platform("windows-x86_64").unwrap();
        let path = managed_path(Path::new("/tools"), artifact);
        assert_eq!(
            path,
            Path::new("/tools")
                .join("ffmpeg")
                .join("6.1.1")
                .join("ffmpeg.exe")
        );
    }
}
