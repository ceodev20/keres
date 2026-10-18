//! Single-profile (`.kprofile`) restore engine.
//!
//! Extracted from the Stage 28 CLI so the Desktop (IPC) and the headless CLI
//! share one implementation: staging-first extraction, zip-slip guards,
//! Stage 30 integrity-ledger verification, encrypted-vault structural
//! validation, manager validation with rollback, and ownership adoption.
//! Creation (`backup_create_for`) stays CLI-side; workspace archives live in
//! `manager.rs`.
//!
//! Wire compatibility: v1 (no vault) and v2 (encrypted `session.vault`)
//! restore identically; `integrity.json` is verified when the manifest
//! advertises it and skipped otherwise. Older Keres builds ignore the
//! unknown ledger entry, so new files stay readable backwards.

use std::collections::HashMap;
use std::io::{Read, Write};

use serde::Serialize;

use crate::enterprise::EnterpriseManager;
use crate::errors::KeresError;
use crate::fingerprint::manager::EnvironmentManager;
use crate::profile::manager::ProfileManager;
use crate::storage::StoragePaths;

pub const KPROFILE_FORMAT: &str = "kprofile";
pub const KPROFILE_VERSION: u32 = 1;
pub const KPROFILE_VERSION_VAULT: u32 = 2;

/// What travels with a restored login vault (counts stay unknown until the
/// password decrypts it at inject time).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SingleVaultInfo {
    pub vault_profile: String,
    pub vault_target_os: String,
    pub vault_engine: String,
    pub warnings: Vec<String>,
}

/// Outcome of a single-profile restore.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SingleRestoreReport {
    pub profile_id: String,
    pub profile_name: String,
    pub vault: Option<SingleVaultInfo>,
}

/// Minimal archive screening: format + headline fields, no extraction.
/// Drives UI routing (workspace vs single-profile flow) and CLI dispatch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPeek {
    pub format: String,
    pub backup_id: Option<String>,
    pub profile_name: Option<String>,
    pub profile_id: Option<String>,
    pub encrypted: bool,
    pub has_vault: bool,
    pub integrity: bool,
}

fn read_manifest_text(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<String, KeresError> {
    let mut entry = archive.by_name("manifest.json").map_err(|_| {
        KeresError::profile_data_corrupted("not a Keres backup (manifest.json missing)")
    })?;
    if entry.size() > 16 * 1024 * 1024 {
        return Err(KeresError::profile_data_corrupted(
            "backup manifest is oversized",
        ));
    }
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|error| {
        KeresError::profile_data_corrupted("unreadable backup").with_context(error.to_string())
    })?;
    Ok(text)
}

/// Reads only `manifest.json` from any Keres archive (`.kprofile` or
/// `.kbackup`). Missing files surface as `BACKUP_NOT_FOUND`; anything
/// unparsable is `PROFILE_DATA_CORRUPTED`, never a panic.
pub fn peek_archive(file: &str) -> Result<BackupPeek, KeresError> {
    let source = std::fs::File::open(file)
        .map_err(|_| KeresError::backup_not_found(format!("backup file `{file}` not found")))?;
    let mut archive = zip::ZipArchive::new(source)
        .map_err(|_| KeresError::profile_data_corrupted(file.to_string()))?;
    let text = read_manifest_text(&mut archive)?;
    let manifest: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| KeresError::profile_data_corrupted("backup manifest is invalid"))?;
    let format = manifest
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let bool_at = |key: &str| manifest.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let str_at = |key: &str| {
        manifest
            .get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    Ok(BackupPeek {
        backup_id: str_at("backupId").or_else(|| str_at("profileId")),
        profile_name: str_at("profileName"),
        profile_id: str_at("profileId"),
        encrypted: bool_at("encrypted"),
        has_vault: bool_at("hasVault"),
        integrity: bool_at("integrity"),
        format,
    })
}

/// Loads the Stage 30 `integrity.json` ledger when the manifest advertises
/// it. `None` means "legacy export, skip hash checks".
fn load_integrity(
    archive: &mut zip::ZipArchive<std::fs::File>,
    advertised: bool,
) -> Result<Option<HashMap<String, String>>, KeresError> {
    if !advertised {
        return Ok(None);
    }
    let mut entry = archive.by_name("integrity.json").map_err(|_| {
        KeresError::profile_data_corrupted("backup advertises integrity data but has none")
    })?;
    if entry.size() > 16 * 1024 * 1024 {
        return Err(KeresError::profile_data_corrupted(
            "backup integrity data is oversized",
        ));
    }
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|error| {
        KeresError::profile_data_corrupted("unreadable backup integrity data")
            .with_context(error.to_string())
    })?;
    let ledger: serde_json::Value = serde_json::from_str(&text)
        .map_err(|_| KeresError::profile_data_corrupted("backup integrity data is invalid"))?;
    let mut map = HashMap::new();
    if let Some(files) = ledger.get("files").and_then(|v| v.as_array()) {
        for file in files {
            if let (Some(path), Some(sha)) = (
                file.get("path").and_then(|v| v.as_str()),
                file.get("sha256").and_then(|v| v.as_str()),
            ) {
                map.insert(path.to_string(), sha.to_string());
            }
        }
    }
    if map.is_empty() {
        return Err(KeresError::profile_data_corrupted(
            "backup integrity data is empty",
        ));
    }
    Ok(Some(map))
}

/// Streams one archive entry to disk while hashing it. On mismatch the
/// staging directory is removed and restore aborts — live data is never
/// touched. Entries without a ledger line (directories, manifests) skip
/// the check.
fn copy_with_integrity(
    entry: &mut zip::read::ZipFile<'_>,
    out: &mut std::fs::File,
    integrity: Option<&HashMap<String, String>>,
    name: &str,
    staging: &std::path::Path,
) -> Result<(), KeresError> {
    use sha2::Digest as _;
    let Some(expected) = integrity.and_then(|map| map.get(name)) else {
        std::io::copy(entry, out).map_err(|error| {
            KeresError::storage("restore failed").with_context(error.to_string())
        })?;
        return Ok(());
    };
    let mut hasher = sha2::Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = entry.read(&mut buffer).map_err(|error| {
            KeresError::profile_data_corrupted("unreadable backup").with_context(error.to_string())
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        out.write_all(&buffer[..read]).map_err(|error| {
            KeresError::storage("restore failed").with_context(error.to_string())
        })?;
    }
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if &actual != expected {
        std::fs::remove_dir_all(staging).ok();
        return Err(KeresError::profile_data_corrupted(format!(
            "backup integrity check failed for {name}"
        )));
    }
    Ok(())
}

/// Restores one `.kprofile` archive into the live profiles directory.
///
/// `rename_to` sets the display name after a successful restore (the
/// `--as` flow). An existing target profile is a hard error — callers that
/// want overwrite semantics must delete first and confirm with the user.
pub fn restore_single_profile(
    storage: &StoragePaths,
    profiles: &ProfileManager,
    enterprise: &EnterpriseManager,
    environments: &EnvironmentManager,
    file: &str,
    rename_to: Option<&str>,
) -> Result<SingleRestoreReport, KeresError> {
    let source = std::fs::File::open(file)
        .map_err(|_| KeresError::backup_not_found(format!("backup file `{file}` not found")))?;
    let mut archive = zip::ZipArchive::new(source)
        .map_err(|_| KeresError::profile_data_corrupted(file.to_string()))?;
    let manifest: serde_json::Value = {
        let text = read_manifest_text(&mut archive)?;
        serde_json::from_str(&text)
            .map_err(|_| KeresError::profile_data_corrupted("backup manifest is invalid"))?
    };
    if manifest.get("format").and_then(|f| f.as_str()) != Some(KPROFILE_FORMAT) {
        return Err(KeresError::profile_data_corrupted(
            "not a Keres profile backup",
        ));
    }
    let manifest_version = manifest
        .get("version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if manifest_version != u64::from(KPROFILE_VERSION)
        && manifest_version != u64::from(KPROFILE_VERSION_VAULT)
    {
        return Err(KeresError::profile_data_corrupted(
            "backup version is not supported by this Keres version",
        ));
    }
    let profile_id = manifest
        .get("profileId")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if !crate::profile::repository::is_valid_id_component(profile_id) {
        return Err(KeresError::profile_data_corrupted(
            "backup carries an invalid profile id",
        ));
    }
    let target = storage.profiles_dir.join(profile_id);
    if target.exists() {
        return Err(KeresError::invalid_argument(format!(
            "profile `{profile_id}` already exists here — delete it first or restore on another machine"
        )));
    }
    // Extract to a staging directory first so a corrupt archive can never
    // leave a half-restored profile behind.
    let staging = storage.temp_dir.join(format!("restore-{profile_id}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).ok();
    }
    std::fs::create_dir_all(&staging)
        .map_err(|error| KeresError::storage("restore failed").with_context(error.to_string()))?;
    let staged_target = staging.join(profile_id);
    let integrity = load_integrity(
        &mut archive,
        manifest
            .get("integrity")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    )?;
    // A v2 vault (if present) is staged into the profile's state dir. The
    // name is fixed, so no zip-slip surface exists; size is capped before
    // buffering so hostile archives fail fast.
    let mut staged_vault: Option<std::path::PathBuf> = None;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| {
            KeresError::profile_data_corrupted("unreadable backup").with_context(error.to_string())
        })?;
        let name = entry.name().to_string();
        if name == "session.vault" {
            if entry.size() > 64 * 1024 * 1024 {
                std::fs::remove_dir_all(&staging).ok();
                return Err(KeresError::profile_data_corrupted(
                    "backup vault is oversized",
                ));
            }
            let dest = staged_target.join("state").join("session.vault");
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    KeresError::storage("restore failed").with_context(error.to_string())
                })?;
            }
            let mut out = std::fs::File::create(&dest).map_err(|error| {
                KeresError::storage("restore failed").with_context(error.to_string())
            })?;
            copy_with_integrity(&mut entry, &mut out, integrity.as_ref(), &name, &staging)?;
            staged_vault = Some(dest);
            continue;
        }
        let Some(relative) = name.strip_prefix("profile/") else {
            continue;
        };
        if relative.is_empty() {
            continue;
        }
        // Zip-slip guard: only relative paths inside the profile directory.
        let dest = staged_target.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        if !dest.starts_with(&staged_target) {
            std::fs::remove_dir_all(&staging).ok();
            return Err(KeresError::profile_data_corrupted(
                "backup contains an unsafe path",
            ));
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|error| {
                KeresError::storage("restore failed").with_context(error.to_string())
            })?;
        } else {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    KeresError::storage("restore failed").with_context(error.to_string())
                })?;
            }
            let mut out = std::fs::File::create(&dest).map_err(|error| {
                KeresError::storage("restore failed").with_context(error.to_string())
            })?;
            copy_with_integrity(&mut entry, &mut out, integrity.as_ref(), &name, &staging)?;
        }
    }
    let metadata = staged_target.join("metadata").join("profile.json");
    if !metadata.is_file() {
        std::fs::remove_dir_all(&staging).ok();
        return Err(KeresError::profile_data_corrupted(
            "backup has no profile metadata",
        ));
    }
    // A staged vault is validated structurally (format + version) without
    // the password: corruption must fail restore, not first launch.
    let mut restored_vault: Option<crate::session_vault::VaultFile> = None;
    if let Some(vault_path) = staged_vault.as_ref() {
        let text = std::fs::read_to_string(vault_path).map_err(|error| {
            let _ = std::fs::remove_dir_all(&staging);
            KeresError::profile_data_corrupted("unreadable backup vault")
                .with_context(error.to_string())
        })?;
        match crate::session_vault::inspect_vault_text(&text) {
            Ok(vault) => {
                restored_vault = Some(vault);
            }
            Err(error) => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(error);
            }
        }
    }
    std::fs::rename(&staged_target, &target).map_err(|error| {
        let _ = std::fs::remove_dir_all(&staging);
        KeresError::storage("restore failed").with_context(error.to_string())
    })?;
    std::fs::remove_dir_all(&staging).ok();
    // Validate through the real manager; roll back on failure.
    match profiles.get(profile_id) {
        Ok(mut descriptor) => {
            if let Some(new_name) = rename_to {
                if let Ok(updated) = profiles.update(
                    profile_id,
                    &crate::profile::model::UpdateProfileRequest {
                        name: Some(new_name.to_string()),
                        ..Default::default()
                    },
                ) {
                    descriptor = updated;
                }
            }
            let _ = enterprise.adopt_profiles(&[profile_id.to_string()]);
            // When logins travel with the restore, report what the vault
            // holds and what may still rechallenge on this machine (counts
            // stay unknown until the password decrypts it at inject time).
            let vault = restored_vault.as_ref().map(|vault| {
                let target = environments.get_model(profile_id).ok().map(|env| {
                    crate::session_vault::ReportTarget {
                        target_os: env.os.target_os.clone(),
                        engine: descriptor.engine.to_string(),
                        headless: descriptor.headless,
                        host_os: crate::platform::os().to_string(),
                    }
                });
                SingleVaultInfo {
                    vault_profile: vault.profile_id.clone(),
                    vault_target_os: vault.target_os.clone(),
                    vault_engine: vault.engine.clone(),
                    warnings: target
                        .map(|target| {
                            crate::session_vault::compatibility_report(vault, &target).warnings
                        })
                        .unwrap_or_default(),
                }
            });
            Ok(SingleRestoreReport {
                profile_id: descriptor.id,
                profile_name: descriptor.name,
                vault,
            })
        }
        Err(error) => {
            std::fs::remove_dir_all(&target).ok();
            Err(error)
        }
    }
}
