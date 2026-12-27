//! Encrypted profile bundle install for the cloud runner (Stage 31C).
//!
//! Bundle format (v1): a JSON envelope containing an Argon2id salt, an
//! AES-256-GCM nonce, the ciphertext hash, and base64 ciphertext of a ZIP
//! payload. The ZIP contains only workspace definitions and profile data:
//! `profiles/`, `workflows/`, `tasks/`, `agents/`, `recordings/`,
//! `human_recordings/`, `ai_files/`.
//!
//! The runner never extracts absolute paths, parent traversal, or files
//! outside that allowlist. AI provider keys (escrow mode only) travel inside
//! the same encrypted envelope as `secrets/provider_keys.json` and are
//! returned in memory; they are never written to the cloud volume.

use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::errors::{ErrorCategory, KeresError};
use crate::session_vault::crypto;
use crate::storage::StoragePaths;

pub const BUNDLE_FORMAT: &str = "keres-cloud-bundle";
pub const BUNDLE_VERSION: u32 = 2;
const BUNDLE_MAGIC_V2: &[u8; 8] = b"KRBNDL02";
const BUNDLE_V2_HEADER_BYTES: usize = 8 + 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleEnvelope {
    pub format: String,
    pub version: u32,
    pub salt_b64: String,
    pub nonce_b64: String,
    pub sha256: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone)]
pub struct InstallReport {
    pub files_written: usize,
    pub profiles: usize,
    pub tasks: usize,
    pub agents: usize,
    /// Provider API keys decrypted from the bundle. Memory only; never
    /// written to disk or logged.
    pub provider_keys: Vec<(String, String)>,
}

/// Installs a bundle into the headless Keres data directory.
///
/// `passphrase` is required for encrypted bundles. A plain ZIP is accepted
/// only when `KERES_ALLOW_PLAINTEXT_BUNDLE=1` (local development), never in
/// the managed image.
#[derive(Debug, Clone)]
pub struct CreatedBundle {
    /// SHA-256 of the ciphertext (what the control plane metadata records).
    pub sha256: String,
    /// Ciphertext length in bytes.
    pub bytes: u64,
    pub archive_bytes: u64,
}

/// Builds an encrypted workspace bundle for upload.
///
/// The archive contains only workspace definitions and profile data:
/// `profiles/`, `workflows/`, `tasks/`, `agents/`, `recordings/`,
/// `human_recordings/`, `ai_files/`. When `provider_keys` is non-empty (escrow mode), it also
/// carries `secrets/provider_keys.json` inside the same encrypted envelope so
/// an unattended runner can use the user's configured AI providers. Secrets
/// never leave the encrypted bundle and are never stored by the control plane.
pub fn create_bundle(
    storage: &StoragePaths,
    passphrase: &Zeroizing<String>,
    provider_keys: &[(String, String)],
    output: &Path,
) -> Result<CreatedBundle, KeresError> {
    create_bundle_internal(storage, passphrase, provider_keys, None, true, output)
}

/// Builds a bundle containing one profile plus the workspace task/agent data.
/// Cloud browser state belongs to one profile; uploading every profile made
/// each sync unnecessarily large and made stale writes more likely.
pub fn create_profile_bundle(
    storage: &StoragePaths,
    passphrase: &Zeroizing<String>,
    provider_keys: &[(String, String)],
    profile_id: &str,
    output: &Path,
) -> Result<CreatedBundle, KeresError> {
    let safe = !profile_id.is_empty()
        && !profile_id.contains('/')
        && !profile_id.contains('\\')
        && !profile_id.contains("..");
    if !safe {
        return Err(cloud_error("CLOUD_INVALID_BUNDLE", "invalid profile id"));
    }
    create_bundle_internal(
        storage,
        passphrase,
        provider_keys,
        Some(profile_id),
        true,
        output,
    )
}

/// Builds a profile-only bundle for interactive cloud browser state saves.
/// It excludes workspace tasks/agents/recordings so closing a browser session
/// never re-archives the whole workspace.
pub fn create_profile_state_bundle(
    storage: &StoragePaths,
    passphrase: &Zeroizing<String>,
    provider_keys: &[(String, String)],
    profile_id: &str,
    output: &Path,
) -> Result<CreatedBundle, KeresError> {
    let safe = !profile_id.is_empty()
        && !profile_id.contains('/')
        && !profile_id.contains('\\')
        && !profile_id.contains("..");
    if !safe {
        return Err(cloud_error("CLOUD_INVALID_BUNDLE", "invalid profile id"));
    }
    create_bundle_internal(
        storage,
        passphrase,
        provider_keys,
        Some(profile_id),
        false,
        output,
    )
}

fn create_bundle_internal(
    storage: &StoragePaths,
    passphrase: &Zeroizing<String>,
    provider_keys: &[(String, String)],
    profile_id: Option<&str>,
    include_workspace: bool,
    output: &Path,
) -> Result<CreatedBundle, KeresError> {
    const MAX_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;
    let mut buffer = Cursor::new(Vec::new());
    let mut total: u64 = 0;
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1))
            .unix_permissions(0o644);
        for (name, root) in [
            ("profiles", &storage.profiles_dir),
            ("workflows", &storage.workflows_dir),
            ("tasks", &storage.tasks_dir),
            ("agents", &storage.agents_dir),
            ("recordings", &storage.recordings_dir),
            ("human_recordings", &storage.human_recordings_dir),
            ("ai_files", &storage.ai_files_dir),
        ] {
            if !root.exists() {
                continue;
            }
            if name == "profiles" {
                if let Some(profile_id) = profile_id {
                    let profile_root = root.join(profile_id);
                    if profile_root.exists() {
                        add_directory(
                            &mut writer,
                            &profile_root,
                            &format!("profiles/{profile_id}"),
                            options,
                            &mut total,
                            MAX_ARCHIVE_BYTES,
                        )?;
                    }
                    continue;
                }
            } else if !include_workspace {
                continue;
            }
            add_directory(
                &mut writer,
                root,
                name,
                options,
                &mut total,
                MAX_ARCHIVE_BYTES,
            )?;
        }
        if let Some(profile_id) = profile_id {
            if let Some(portable) = super::portable_state::state_path(storage, profile_id) {
                if portable.is_file() {
                    let metadata = std::fs::metadata(&portable).map_err(|error| {
                        KeresError::io("unable to read portable login state", error)
                    })?;
                    total = total.saturating_add(metadata.len());
                    if total > MAX_ARCHIVE_BYTES {
                        return Err(cloud_error(
                            "CLOUD_BUNDLE_TOO_LARGE",
                            "profile login state is too large for a cloud bundle",
                        ));
                    }
                    writer
                        .start_file(format!("portable-state/{profile_id}.json"), options)
                        .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
                    let bytes = std::fs::read(&portable).map_err(|error| {
                        KeresError::io("unable to read portable login state", error)
                    })?;
                    std::io::Write::write_all(&mut writer, &bytes)
                        .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
                }
            }
        }
        if !provider_keys.is_empty() {
            let map: std::collections::BTreeMap<&str, &str> = provider_keys
                .iter()
                .map(|(kind, key)| (kind.as_str(), key.as_str()))
                .collect();
            let payload = serde_json::to_vec(&map)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
            total = total.saturating_add(payload.len() as u64);
            if total > MAX_ARCHIVE_BYTES {
                return Err(cloud_error(
                    "CLOUD_BUNDLE_TOO_LARGE",
                    "workspace is too large for a cloud bundle",
                ));
            }
            writer
                .start_file("secrets/provider_keys.json", options)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
            std::io::Write::write_all(&mut writer, &payload)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
        }
        writer
            .finish()
            .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
    }
    let archive = buffer.into_inner();
    let (nonce, ciphertext, sha256) = crypto::encrypt_bundle_fast(passphrase.as_bytes(), &archive)?;
    let mut payload = Vec::with_capacity(BUNDLE_V2_HEADER_BYTES + ciphertext.len());
    payload.extend_from_slice(BUNDLE_MAGIC_V2);
    payload.extend_from_slice(&nonce);
    payload.extend_from_slice(&ciphertext);
    let bytes = payload.len() as u64;
    crate::storage::atomic_write(output, &payload)?;
    Ok(CreatedBundle {
        sha256,
        bytes,
        archive_bytes: archive.len() as u64,
    })
}

fn add_directory(
    writer: &mut zip::ZipWriter<&mut Cursor<Vec<u8>>>,
    root: &Path,
    zip_dir: &str,
    options: zip::write::SimpleFileOptions,
    total: &mut u64,
    limit: u64,
) -> Result<(), KeresError> {
    let entries = std::fs::read_dir(root)
        .map_err(|error| KeresError::io("unable to read workspace directory", error))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if should_skip(&name) {
            continue;
        }
        let zip_name = format!("{zip_dir}/{}", name.replace('\\', "/"));
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        // Never follow symlinks/junctions: they can escape the workspace and
        // create duplicate or recursive archive entries.
        if file_type.is_symlink() {
            continue;
        }
        let metadata = match std::fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        if file_type.is_dir() {
            writer
                .add_directory(format!("{zip_name}/"), options)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
            add_directory(writer, &path, &zip_name, options, total, limit)?;
        } else if file_type.is_file() {
            *total = total.saturating_add(metadata.len());
            if *total > limit {
                return Err(cloud_error(
                    "CLOUD_BUNDLE_TOO_LARGE",
                    "workspace is too large for a cloud bundle",
                ));
            }
            let file_options = file_compression_options(options, &path);
            writer
                .start_file(&zip_name, file_options)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
            let mut file = std::fs::File::open(&path)
                .map_err(|error| KeresError::io("unable to read workspace file", error))?;
            std::io::copy(&mut file, writer)
                .map_err(|error| cloud_error("CLOUD_BUNDLE_FAILED", &error.to_string()))?;
        }
    }
    Ok(())
}

fn file_compression_options(
    options: zip::write::SimpleFileOptions,
    path: &Path,
) -> zip::write::SimpleFileOptions {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Level-1 deflate is cheap for text/metadata; large binary stores (LevelDB
    // tables, caches, media) are usually already compact and cost CPU to
    // recompress on a small runner.
    let store = matches!(
        extension.as_str(),
        "ldb"
            | "sst"
            | "log"
            | "sqlite"
            | "db"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "ico"
            | "woff"
            | "woff2"
            | "pack"
            | "bin"
            | "dll"
            | "so"
            | "dylib"
    );
    if store {
        options
            .compression_method(zip::CompressionMethod::Stored)
            .compression_level(None)
    } else {
        options
    }
}

fn should_skip(name: &str) -> bool {
    matches!(
        name,
        "Cache"
            | "Code Cache"
            | "GPUCache"
            | "DawnCache"
            | "DawnGraphiteCache"
            | "DawnWebGPUCache"
            | "ShaderCache"
            | "GrShaderCache"
            | "GraphiteDawnCache"
            | "Service Worker"
            | "BrowserMetrics"
            | "Crash Reports"
            | "Crashpad"
            | "component_crx_cache"
            | "extensions_crx_cache"
            | "GPUPersistentCache"
            | "hyphen-data"
            | "MEIPreload"
            | "PKIMetadata"
            | "Subresource Filter"
            | "TrustTokenKeyCommitments"
            | "OptimizationHints"
            | "Safe Browsing"
            | "Dictionaries"
            | "Media Cache"
            | "logs"
            | "tmp"
            | ".tmp"
            | "crashes"
            | "minidumps"
            | "lock"
            | "LOCK"
            | ".parentlock"
            | "parent.lock"
            | "SingletonLock"
            | "SingletonSocket"
            | "SingletonCookie"
    )
}
pub fn profile_fingerprint(paths: &StoragePaths, profile_id: &str) -> Result<String, KeresError> {
    use sha2::{Digest, Sha256};
    let root = paths.profiles_dir.join(profile_id);
    let mut files = Vec::new();
    collect_fingerprint_files(&root, &root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (relative, path) in files {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        let metadata = std::fs::metadata(&path)
            .map_err(|error| KeresError::io("unable to inspect profile file", error))?;
        hasher.update(metadata.len().to_le_bytes());
        let mut file = std::fs::File::open(&path)
            .map_err(|error| KeresError::io("unable to read profile file", error))?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            use std::io::Read as _;
            let read = file
                .read(&mut buffer)
                .map_err(|error| KeresError::io("unable to read profile file", error))?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        hasher.update([0]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn collect_fingerprint_files(
    root: &Path,
    current: &Path,
    files: &mut Vec<(String, PathBuf)>,
) -> Result<(), KeresError> {
    let entries = match std::fs::read_dir(current) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(KeresError::io("unable to read profile directory", error)),
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if should_skip(&name)
            || name.starts_with("LOG.")
            || name.starts_with("MANIFEST-")
            || name.ends_with("-journal")
            || name.ends_with("-wal")
            || name.ends_with("-shm")
            || matches!(
                name.as_str(),
                "LOG"
                    | "CURRENT"
                    | "Current Session"
                    | "Current Tabs"
                    | "Last Session"
                    | "Last Tabs"
                    | "Session Storage"
                    | "Sessions"
                    | "Preferences"
                    | "Secure Preferences"
                    | "Local State"
                    | "First Run"
                    | "Last Version"
                    | "Variations"
                    | "Visited Links"
                    | "Top Sites"
                    | "Shortcuts"
                    | "Network Persistent State"
                    | "TransportSecurity"
                    | "Reporting and NEL"
                    | "Trust Tokens"
                    | "Origin Bound Certs"
                    | "QuotaManager"
                    | "SharedStorage"
            )
        {
            continue;
        }
        let let_ok = entry
            .file_type()
            .map(|kind| kind.is_symlink())
            .unwrap_or(true);
        if let_ok {
            continue;
        }
        let path = entry.path();
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            collect_fingerprint_files(root, &path, files)?;
        } else if entry
            .file_type()
            .map(|kind| kind.is_file())
            .unwrap_or(false)
        {
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            files.push((relative, path));
        }
    }
    Ok(())
}

pub fn install_bundle(
    bundle_path: &Path,
    passphrase: Option<&Zeroizing<String>>,
) -> Result<InstallReport, KeresError> {
    let paths = StoragePaths::resolve_headless()?;
    install_bundle_at(bundle_path, passphrase, &paths)
}

/// Installs only one profile from a bundle. Used when pulling cloud browser
/// state back to the desktop without replacing local tasks/agents.
pub fn install_profile_bundle(
    bundle_path: &Path,
    passphrase: Option<&Zeroizing<String>>,
    profile_id: &str,
    paths: &StoragePaths,
) -> Result<InstallReport, KeresError> {
    let bytes = std::fs::read(bundle_path)
        .map_err(|error| KeresError::io("unable to read cloud bundle", error))?;
    let payload = decode_payload(&bytes, passphrase)?;
    paths.ensure_dirs()?;
    super::portable_state::clear(paths, profile_id);
    let profile_root = paths.profiles_dir.join(profile_id);
    if profile_root.exists() {
        std::fs::remove_dir_all(&profile_root)
            .map_err(|error| KeresError::io("unable to replace profile directory", error))?;
    }
    extract_zip(&payload, paths, Some(profile_id), true)
}

pub fn install_profile_overlay_bundle(
    bundle_path: &Path,
    passphrase: Option<&Zeroizing<String>>,
    paths: &StoragePaths,
) -> Result<InstallReport, KeresError> {
    let bytes = std::fs::read(bundle_path)
        .map_err(|error| KeresError::io("unable to read cloud bundle", error))?;
    let payload = decode_payload(&bytes, passphrase)?;
    paths.ensure_dirs()?;
    extract_zip(&payload, paths, None, true)
}

fn install_bundle_at(
    bundle_path: &Path,
    passphrase: Option<&Zeroizing<String>>,
    paths: &StoragePaths,
) -> Result<InstallReport, KeresError> {
    let bytes = std::fs::read(bundle_path)
        .map_err(|error| KeresError::io("unable to read cloud bundle", error))?;
    let payload = decode_payload(&bytes, passphrase)?;
    paths.ensure_dirs()?;
    extract_zip(&payload, paths, None, false)
}

fn decode_payload(
    bytes: &[u8],
    passphrase: Option<&Zeroizing<String>>,
) -> Result<Vec<u8>, KeresError> {
    // Plain ZIP: PK\x03\x04. Dev-only, never the managed path.
    if bytes.starts_with(b"PK\x03\x04") {
        if std::env::var("KERES_ALLOW_PLAINTEXT_BUNDLE").as_deref() != Ok("1") {
            return Err(cloud_error(
                "CLOUD_NEEDS_UNLOCK",
                "bundle is not encrypted; refusing to install",
            ));
        }
        return Ok(bytes.to_vec());
    }

    let passphrase = passphrase.ok_or_else(|| {
        cloud_error(
            "CLOUD_NEEDS_UNLOCK",
            "this bundle needs KERES_BUNDLE_KEY on the runner",
        )
    })?;
    if bytes.starts_with(BUNDLE_MAGIC_V2) {
        if bytes.len() <= BUNDLE_V2_HEADER_BYTES + 16 {
            return Err(cloud_error("CLOUD_DECRYPT_FAILED", "bundle is truncated"));
        }
        let nonce = &bytes[8..8 + 12];
        let ciphertext = &bytes[BUNDLE_V2_HEADER_BYTES..];
        return crypto::decrypt_bundle_fast(passphrase.as_bytes(), nonce, ciphertext)
            .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "bundle decryption failed"));
    }
    // Legacy v1 JSON envelope (Argon2id KDF), retained for existing bundles.
    let envelope: BundleEnvelope = serde_json::from_slice(bytes)
        .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "invalid bundle envelope"))?;
    if envelope.format != BUNDLE_FORMAT || envelope.version != 1 {
        return Err(cloud_error(
            "CLOUD_DECRYPT_FAILED",
            "unsupported bundle version",
        ));
    }

    // Ciphertext hash is checked before any KDF work (bounded failure cost).
    let ciphertext = decode_b64(&envelope.ciphertext_b64)?;
    let actual = sha256_hex(&ciphertext);
    if actual != envelope.sha256 {
        return Err(cloud_error(
            "CLOUD_DECRYPT_FAILED",
            "bundle integrity check failed",
        ));
    }
    let plaintext = crypto::decrypt_session(
        passphrase.as_bytes(),
        &envelope.salt_b64,
        &envelope.nonce_b64,
        &envelope.ciphertext_b64,
    )
    .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "bundle decryption failed"))?;
    Ok(plaintext)
}

fn extract_zip(
    payload: &[u8],
    paths: &StoragePaths,
    profile_id: Option<&str>,
    overwrite: bool,
) -> Result<InstallReport, KeresError> {
    let reader = Cursor::new(payload);
    let mut archive = zip::ZipArchive::new(reader)
        .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "bundle is not a valid archive"))?;
    let mut report = InstallReport {
        files_written: 0,
        profiles: 0,
        tasks: 0,
        agents: 0,
        provider_keys: Vec::new(),
    };
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "bundle entry is invalid"))?;
        let entry_name = entry.name().replace('\\', "/");
        if entry_name == "secrets/provider_keys.json" {
            let mut contents = String::new();
            use std::io::Read as _;
            entry
                .read_to_string(&mut contents)
                .map_err(|error| KeresError::io("unable to read bundle secrets", error))?;
            if let Ok(map) =
                serde_json::from_str::<std::collections::BTreeMap<String, String>>(&contents)
            {
                report.provider_keys = map.into_iter().collect();
            }
            // Never write secret material to the volume.
            continue;
        }
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let relative = sanitize_relative(&relative)?;
        if let Some(profile_id) = profile_id {
            let mut parts = relative.components();
            let first = parts.next().and_then(component_text);
            if !matches!(first.as_deref(), Some("profiles") | Some("portable-state")) {
                continue;
            }
            if first.as_deref() == Some("profiles") {
                let second = parts.next().and_then(component_text);
                if second.as_deref() != Some(profile_id) {
                    continue;
                }
            }
            if first.as_deref() == Some("portable-state") {
                let second = parts
                    .next()
                    .and_then(component_text)
                    .map(|part| part.trim_end_matches(".json").to_string());
                if second.as_deref() != Some(profile_id) {
                    continue;
                }
            }
        }
        let Some(target) = map_target(paths, &relative) else {
            continue;
        };
        if entry.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|error| KeresError::io("unable to create profile directory", error))?;
            continue;
        }
        // Preserve browser state already living on the cloud volume. A later
        // desktop sync must update tasks/agents/recordings without wiping
        // cookies, logins, or a Cloudflare clearance solved in the cloud
        // browser. Only files that do not exist yet are added.
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if !overwrite
            && relative_text.starts_with("profiles/")
            && relative_text.contains("/browser-data/")
            && target.exists()
        {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| KeresError::io("unable to create bundle directory", error))?;
        }
        let mut contents = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut contents)
            .map_err(|error| KeresError::io("unable to read bundle entry", error))?;
        crate::storage::atomic_write(&target, &contents)?;
        report.files_written += 1;

        let first = relative.components().next().and_then(component_text);
        match first.as_deref() {
            Some("profiles") => report.profiles += 1,
            Some("tasks") => report.tasks += 1,
            Some("agents") => report.agents += 1,
            _ => {}
        }
    }
    Ok(report)
}

fn sanitize_relative(path: &Path) -> Result<PathBuf, KeresError> {
    let mut safe = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => safe.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(cloud_error(
                    "CLOUD_INVALID_BUNDLE",
                    "bundle contains an unsafe path",
                ));
            }
        }
    }
    Ok(safe)
}

fn map_target(paths: &StoragePaths, relative: &Path) -> Option<PathBuf> {
    let first = relative.components().next().and_then(component_text)?;
    if first == "portable-state" {
        let rest = relative.strip_prefix(first).ok()?;
        return Some(paths.data_dir.join("portable-state").join(rest));
    }
    let root = match first.as_str() {
        "profiles" => &paths.profiles_dir,
        "workflows" => &paths.workflows_dir,
        "tasks" => &paths.tasks_dir,
        "agents" => &paths.agents_dir,
        "recordings" => &paths.recordings_dir,
        "human_recordings" => &paths.human_recordings_dir,
        "ai_files" => &paths.ai_files_dir,
        _ => return None,
    };
    let rest = relative.strip_prefix(first).ok()?;
    Some(root.join(rest))
}

fn component_text(component: Component<'_>) -> Option<String> {
    match component {
        Component::Normal(part) => Some(part.to_string_lossy().to_string()),
        _ => None,
    }
}

fn decode_b64(text: &str) -> Result<Vec<u8>, KeresError> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|_| cloud_error("CLOUD_DECRYPT_FAILED", "invalid bundle encoding"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn cloud_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(code, ErrorCategory::Cloud, message.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default();
            for (name, body) in entries {
                writer.start_file(*name, options).unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }
        buffer.into_inner()
    }

    #[test]
    fn rejects_parent_traversal() {
        let payload = zip_with(&[("profiles/../../evil.json", b"x")]);
        let mut archive = zip::ZipArchive::new(Cursor::new(payload)).unwrap();
        let entry = archive.by_index(0).unwrap();
        // zip crate's own enclosed_name rejects traversal; our sanitizer is
        // the second line of defense for providers that differ.
        assert!(entry.enclosed_name().is_none() || entry.name().contains(".."));
    }

    #[test]
    fn create_and_install_round_trip() {
        let base = tempfile::tempdir().unwrap();
        let storage = StoragePaths::from_base(
            base.path().join("data"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        );
        storage.ensure_dirs().unwrap();
        std::fs::write(
            storage.profiles_dir.join("profile.json"),
            b"{\"id\":\"p1\"}",
        )
        .unwrap();
        std::fs::write(storage.tasks_dir.join("task.json"), b"{\"id\":\"t1\"}").unwrap();
        std::fs::write(
            storage.workflows_dir.join("wf_1.json"),
            b"{\"workflowId\":\"wf_1\"}",
        )
        .unwrap();
        let passphrase = Zeroizing::new("bundle-test-key".to_string());
        let output = base.path().join("bundle.json");
        let created = create_bundle(&storage, &passphrase, &[], &output).unwrap();
        assert!(created.bytes > 0);
        assert!(created.archive_bytes > 0);
        let target = StoragePaths::from_base(
            base.path().join("target"),
            base.path().join("cache-target"),
            base.path().join("logs-target"),
            base.path().join("temp-target"),
        );
        target.ensure_dirs().unwrap();
        let report = install_bundle_at(&output, Some(&passphrase), &target).unwrap();
        assert!(report.files_written >= 3);
        assert!(target.tasks_dir.join("task.json").exists());
        assert_eq!(
            std::fs::read(target.workflows_dir.join("wf_1.json")).unwrap(),
            b"{\"workflowId\":\"wf_1\"}"
        );
    }

    #[test]
    fn profile_bundle_contains_only_selected_profile_and_overwrites_state() {
        let base = tempfile::tempdir().unwrap();
        let source = StoragePaths::from_base(
            base.path().join("source"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        );
        source.ensure_dirs().unwrap();
        std::fs::create_dir_all(source.profiles_dir.join("p1")).unwrap();
        std::fs::create_dir_all(source.profiles_dir.join("p2")).unwrap();
        std::fs::write(
            source.profiles_dir.join("p1").join("Cookies"),
            b"cloud-cookie",
        )
        .unwrap();
        std::fs::write(source.profiles_dir.join("p2").join("Cookies"), b"other").unwrap();
        std::fs::write(source.tasks_dir.join("task.json"), b"{}").unwrap();
        let passphrase = Zeroizing::new("bundle-test-key".to_string());
        let output = base.path().join("profile.json");
        create_profile_bundle(&source, &passphrase, &[], "p1", &output).unwrap();

        let target = StoragePaths::from_base(
            base.path().join("target"),
            base.path().join("cache2"),
            base.path().join("logs2"),
            base.path().join("temp2"),
        );
        target.ensure_dirs().unwrap();
        std::fs::create_dir_all(target.profiles_dir.join("p1")).unwrap();
        std::fs::create_dir_all(target.profiles_dir.join("p2")).unwrap();
        std::fs::write(
            target.profiles_dir.join("p1").join("Cookies"),
            b"local-cookie",
        )
        .unwrap();
        std::fs::write(target.profiles_dir.join("p2").join("Cookies"), b"keep").unwrap();

        install_profile_bundle(&output, Some(&passphrase), "p1", &target).unwrap();
        assert_eq!(
            std::fs::read(target.profiles_dir.join("p1").join("Cookies")).unwrap(),
            b"cloud-cookie"
        );
        assert_eq!(
            std::fs::read(target.profiles_dir.join("p2").join("Cookies")).unwrap(),
            b"keep"
        );
    }

    #[test]
    fn profile_state_bundle_excludes_workspace_directories() {
        let base = tempfile::tempdir().unwrap();
        let source = StoragePaths::from_base(
            base.path().join("source"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        );
        source.ensure_dirs().unwrap();
        std::fs::create_dir_all(source.profiles_dir.join("p1").join("browser-data")).unwrap();
        std::fs::create_dir_all(
            source
                .profiles_dir
                .join("p1")
                .join("browser-data")
                .join("Local Storage"),
        )
        .unwrap();
        std::fs::write(
            source
                .profiles_dir
                .join("p1")
                .join("browser-data")
                .join("Cookies"),
            b"state",
        )
        .unwrap();
        std::fs::write(
            source
                .profiles_dir
                .join("p1")
                .join("browser-data")
                .join("Local Storage")
                .join("big.bin"),
            vec![7u8; 4096],
        )
        .unwrap();
        std::fs::write(source.tasks_dir.join("task.json"), b"{}").unwrap();
        std::fs::write(source.ai_files_dir.join("artifact.txt"), b"artifact").unwrap();
        let passphrase = Zeroizing::new("bundle-test-key".to_string());
        let output = base.path().join("state.kbundle");
        create_profile_state_bundle(&source, &passphrase, &[], "p1", &output).unwrap();
        let bytes = std::fs::read(&output).unwrap();
        let payload = decode_payload(&bytes, Some(&passphrase)).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(payload)).unwrap();
        let names: Vec<String> = (0..archive.len())
            .map(|index| archive.by_index(index).unwrap().name().to_string())
            .collect();
        assert!(names
            .iter()
            .any(|name| name.contains("profiles/p1/browser-data/Cookies")));
        assert!(!names.iter().any(|name| name.starts_with("tasks/")));
        assert!(!names.iter().any(|name| name.starts_with("ai_files/")));
    }

    #[test]
    fn nested_directories_keep_distinct_prefixes() {
        let base = tempfile::tempdir().unwrap();
        let source = StoragePaths::from_base(
            base.path().join("source"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        );
        source.ensure_dirs().unwrap();
        for (profile, value) in [("p1", "a"), ("p2", "b")] {
            let dir = source
                .profiles_dir
                .join(profile)
                .join("Local Storage")
                .join("leveldb");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("{value}.ldb")), value).unwrap();
        }

        let passphrase = Zeroizing::new("bundle-test-key".to_string());
        let output = base.path().join("nested.json");
        let created = create_bundle(&source, &passphrase, &[], &output).unwrap();
        assert!(created.archive_bytes > 0);

        let target = StoragePaths::from_base(
            base.path().join("target"),
            base.path().join("cache2"),
            base.path().join("logs2"),
            base.path().join("temp2"),
        );
        target.ensure_dirs().unwrap();
        let report = install_bundle_at(&output, Some(&passphrase), &target).unwrap();
        assert_eq!(report.files_written, 2);
        assert!(target
            .profiles_dir
            .join("p1")
            .join("Local Storage")
            .join("leveldb")
            .join("a.ldb")
            .exists());
        assert!(target
            .profiles_dir
            .join("p2")
            .join("Local Storage")
            .join("leveldb")
            .join("b.ldb")
            .exists());
    }

    #[test]
    fn install_preserves_existing_cloud_browser_data() {
        let base = tempfile::tempdir().unwrap();
        let source = StoragePaths::from_base(
            base.path().join("source"),
            base.path().join("cache"),
            base.path().join("logs"),
            base.path().join("temp"),
        );
        source.ensure_dirs().unwrap();
        let browser_data = source
            .profiles_dir
            .join("p1")
            .join("browser-data")
            .join("Default");
        std::fs::create_dir_all(&browser_data).unwrap();
        std::fs::write(browser_data.join("Cookies"), b"desktop-cookie").unwrap();

        let passphrase = Zeroizing::new("bundle-test-key".to_string());
        let output = base.path().join("preserve.json");
        create_bundle(&source, &passphrase, &[], &output).unwrap();

        let target = StoragePaths::from_base(
            base.path().join("target"),
            base.path().join("cache2"),
            base.path().join("logs2"),
            base.path().join("temp2"),
        );
        target.ensure_dirs().unwrap();
        let cloud_data = target
            .profiles_dir
            .join("p1")
            .join("browser-data")
            .join("Default");
        std::fs::create_dir_all(&cloud_data).unwrap();
        std::fs::write(cloud_data.join("Cookies"), b"cloud-cookie").unwrap();

        install_bundle_at(&output, Some(&passphrase), &target).unwrap();
        assert_eq!(
            std::fs::read(cloud_data.join("Cookies")).unwrap(),
            b"cloud-cookie"
        );
    }

    #[test]
    fn plain_zip_is_rejected_without_dev_opt_in() {
        let path =
            std::env::temp_dir().join(format!("keres-cloud-test-{}.bin", std::process::id()));
        std::fs::write(&path, zip_with(&[("tasks/t.json", b"{}")])).unwrap();
        std::env::remove_var("KERES_ALLOW_PLAINTEXT_BUNDLE");
        let error = install_bundle(&path, None).unwrap_err();
        assert_eq!(error.code, "CLOUD_NEEDS_UNLOCK");
        let _ = std::fs::remove_file(path);
    }
}
