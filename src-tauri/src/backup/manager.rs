//! Filesystem-level workspace backup engine (Stage 30 / ADR-036).
//!
//! [`BackupManager`] copies workspace trees through a fixed allowlist/denylist
//! filter into a `.kbackup` zip (plus plaintext `manifest.json`), optionally
//! with per-file password encryption. Restore extracts to staging first, so a
//! corrupt archive can never leave a half-restored workspace behind.
//!
//! What travels, by directory inside the archive:
//!
//! ```text
//! manifest.json
//! workspace/profiles/<id>/...      profile dirs (browser caches, locks, logs skipped)
//! workspace/agents/...             whole agents tree (definitions, memory, executions)
//! workspace/tasks/...              task definitions, attempts, deliveries
//! workspace/config/config.json     application configuration
//! workspace/enterprise/*.json      org / resources / policies (audit logs excluded)
//! workspace/recordings/...         opt-in only (large, regenerable)
//! ```
//!
//! What never travels: OS-keyring secrets (proxy credentials, provider keys,
//! connector keys, entitlement seal). Profile JSON keeps `credentialId`
//! references; restore reports them as `needs_reauth`.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::crypto;
use super::model::{
    BackupHistoryEntry, BackupItemKind, BackupManifest, BackupScope, CreateOptions, FileEntry,
    InspectReport, ItemRef, RestoreOptions, RestoreReport, VerifyReport, BACKUP_EXTENSION,
    BACKUP_FORMAT, BACKUP_VERSION,
};
use crate::errors::KeresError;
use crate::profile::repository::is_valid_id_component;
use crate::runtime::model::now_millis;
use crate::storage::{atomic_write, StoragePaths};

/// Safety limits: a backup is a recovery artifact, not an archive bomb.
/// Anything past these fails loudly with `BACKUP_TOO_LARGE` and a hint.
const MAX_FILES: usize = 100_000;
const MAX_FILE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Directory names never collected (regenerable browser caches, crash
/// dumps, local logs). Compared case-sensitively against the single
/// path component.
const SKIP_DIRS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "ShaderCache",
    "Crashpad",
    "logs",
    "tmp",
    ".tmp",
    "Crash Reports",
];

/// Files that are never live state: locks, sockets, temp files, logs.
fn skip_file(name: &str) -> bool {
    name.ends_with(".lock")
        || name.ends_with(".tmp")
        || name.ends_with(".swp")
        || name.ends_with(".log")
        || name == "LOG"
        || name.starts_with("LOG.")
        || name == "SingletonLock"
        || name == "SingletonSocket"
        || name == "SingletonCookie"
        || name == "LOCK"
}

/// Files that must survive filtering even if a future skip rule would catch
/// them. Checked against the file name only.
fn keep_file(name: &str) -> bool {
    matches!(
        name,
        "profile.json"
            | "environment.json"
            | "agent.json"
            | "task.json"
            | "config.json"
            | "org.json"
            | "resources.json"
            | "policies.json"
            | "providers.json"
            | "manifest.json"
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Strips a UTF-8 BOM: workspace definition files (`agent.json`,
/// `profile.json`, `task.json`) are also touched by editors that prepend
/// one, and the live stores already accept them — restore validation must
/// accept exactly what the live app accepts, or healthy items fail restore
/// with a misleading "is invalid" error.
fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        &bytes[3..]
    } else {
        bytes
    }
}

/// Streams any reader through SHA-256 in 1 MiB chunks so multi-gigabyte
/// payloads never sit in RAM twice (the finished-archive fingerprint and
/// `verify` both use this — see `create_workspace`).
fn sha256_reader(reader: impl Read) -> Result<String, KeresError> {
    let mut reader = reader;
    let mut digest = Sha256::new();
    let mut chunk = vec![0u8; 1024 * 1024];
    loop {
        let read = reader.read(&mut chunk).map_err(|error| {
            KeresError::storage("unable to hash backup data").with_context(error.to_string())
        })?;
        if read == 0 {
            break;
        }
        digest.update(&chunk[..read]);
    }
    Ok(digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// One collected file: archive path (forward slashes) + source path.
struct Collected {
    archive_path: String,
    fs_path: PathBuf,
    size: u64,
}

/// Free/anonymous accounts may create at most this many local backups over
/// the lifetime of the install. Counting creations (not retained files)
/// closes the "back up 3, delete them, create 3 more profiles" loophole.
pub const FREE_BACKUP_LIMIT: u32 = 3;
const BACKUP_LEDGER: &str = "backup_ledger.json";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BackupLedger {
    #[serde(default = "default_ledger_version")]
    schema_version: u32,
    #[serde(default)]
    created: u32,
}

fn default_ledger_version() -> u32 {
    1
}
pub struct BackupManager {
    storage: StoragePaths,
}

impl BackupManager {
    pub fn new(storage: StoragePaths) -> Self {
        Self { storage }
    }

    fn backups_dir(&self) -> PathBuf {
        self.storage.data_dir.join("backups")
    }

    fn history_file(&self) -> PathBuf {
        self.backups_dir().join("history.json")
    }

    // --- create ----------------------------------------------------------

    /// Creates a workspace backup at `dest`.
    ///
    /// `live_profile_ids` lists profiles with an active runtime (provided by
    /// the caller from its profile manager); backing those up would capture
    /// torn browser state, so creation refuses with `PROFILE_ACTIVE`.
    /// `password` is required when `options.encrypt` is set and must be
    /// `None` otherwise.
    pub fn create_workspace(
        &self,
        dest: &Path,
        options: &CreateOptions,
        live_profile_ids: &[String],
        password: Option<&str>,
    ) -> Result<BackupHistoryEntry, KeresError> {
        self.create_workspace_inner(dest, options, live_profile_ids, password, true)
    }

    /// Engine-internal staging (cloud upload scratch): skips the user-facing
    /// destination guard. That guard exists to stop users from backing up
    /// into a folder the backup itself collects (self-inclusion) — an
    /// engine-created temp file that is uploaded and deleted immediately
    /// cannot self-include, and it lives outside every collected scope.
    #[cfg(test)]
    pub(crate) fn create_workspace_staging(
        &self,
        dest: &Path,
        options: &CreateOptions,
        live_profile_ids: &[String],
        password: Option<&str>,
    ) -> Result<BackupHistoryEntry, KeresError> {
        self.create_workspace_inner(dest, options, live_profile_ids, password, false)
    }

    fn create_workspace_inner(
        &self,
        dest: &Path,
        options: &CreateOptions,
        live_profile_ids: &[String],
        password: Option<&str>,
        check_destination: bool,
    ) -> Result<BackupHistoryEntry, KeresError> {
        options.validate()?;
        if options.encrypt && password.is_none() {
            return Err(KeresError::backup_password_unavailable());
        }
        if check_destination {
            self.check_destination(dest)?;
        }

        // Resolve the profile selection against what is actually on disk.
        let profile_ids = self.resolve_profiles(options.profile_ids.as_deref())?;
        for id in &profile_ids {
            if live_profile_ids.iter().any(|live| live == id) {
                return Err(KeresError::profile_active(id.clone()).with_context(
                    "stop the profile first — live browser data cannot be backed up consistently",
                ));
            }
        }

        let mut collected: Vec<Collected> = Vec::new();
        let mut skipped: Vec<String> = Vec::new();
        let mut keyring_refs: Vec<String> = Vec::new();

        for id in &profile_ids {
            let src = self.storage.profiles_dir.join(id);
            if !src.is_dir() {
                return Err(KeresError::storage(format!(
                    "profile data for `{id}` is missing"
                )));
            }
            self.collect_tree(
                &src,
                &format!("workspace/profiles/{id}"),
                &mut collected,
                &mut skipped,
            )?;
            keyring_refs.extend(self.scan_keyring_refs(&src, &format!("profile:{id}")));
        }
        if options.include_agents {
            self.collect_tree(
                &self.storage.agents_dir,
                "workspace/agents",
                &mut collected,
                &mut skipped,
            )?;
        }
        if options.include_tasks {
            self.collect_tree(
                &self.storage.tasks_dir,
                "workspace/tasks",
                &mut collected,
                &mut skipped,
            )?;
        }
        if options.include_config && self.storage.config_file.is_file() {
            let bytes = std::fs::read(&self.storage.config_file).map_err(|error| {
                KeresError::storage("unable to read configuration").with_context(error.to_string())
            })?;
            collected.push(Collected {
                archive_path: "workspace/config/config.json".to_string(),
                fs_path: self.storage.config_file.clone(),
                size: bytes.len() as u64,
            });
        }
        if options.include_enterprise {
            let enterprise_dir = self.storage.data_dir.join("enterprise");
            for name in ["org.json", "resources.json", "policies.json"] {
                let src = enterprise_dir.join(name);
                if src.is_file() {
                    let size = src.metadata().map(|m| m.len()).unwrap_or(0);
                    collected.push(Collected {
                        archive_path: format!("workspace/enterprise/{name}"),
                        fs_path: src,
                        size,
                    });
                }
            }
        }
        if options.include_recordings {
            self.collect_tree(
                &self.storage.recordings_dir,
                "workspace/recordings",
                &mut collected,
                &mut skipped,
            )?;
        }

        if collected.is_empty() {
            return Err(KeresError::backup_empty_selection());
        }
        if collected.len() > MAX_FILES {
            return Err(KeresError::backup_too_large(format!(
                "selection holds {} files (limit {MAX_FILES}); narrow the selection",
                collected.len()
            )));
        }
        let total_plain: u64 = collected.iter().map(|c| c.size).sum();
        if total_plain > MAX_TOTAL_BYTES {
            return Err(KeresError::backup_too_large(
                "selection exceeds 4 GiB; exclude recordings or browser caches",
            ));
        }
        // Fail fast on damaged definitions: a backup containing an
        // unparseable profile/task/agent definition can never restore (the
        // restore-side validator rejects it), so shipping the archive would
        // be a false promise. The error names the exact file and the fix.
        Self::validate_collected(&collected)?;

        let backup_id = Self::new_backup_id();
        let (kdf, key) = if options.encrypt {
            let password = password.expect("checked above");
            let (kdf, salt) = crypto::fresh_kdf()?;
            let key = crypto::derive_key(
                password.as_bytes(),
                &salt,
                kdf.m_cost_kib,
                kdf.t_cost,
                kdf.p_cost,
            )
            .map_err(|_| KeresError::backup_corrupted("key derivation failed"))?;
            (Some(kdf), Some(key))
        } else {
            (None, None)
        };

        // Build the zip at a temp sibling, then atomically move it into place
        // so a failed backup never leaves a partial file at the destination.
        let staging = dest.with_extension("kbackup.tmp");
        if let Some(parent) = dest.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| KeresError::backup_destination_invalid(error.to_string()))?;
            }
        }
        let manifest = self.write_archive(
            &staging,
            &backup_id,
            options,
            &profile_ids,
            collected,
            &skipped,
            &keyring_refs,
            kdf.as_ref(),
            key.as_ref(),
        )?;
        if dest.exists() {
            std::fs::remove_file(dest)
                .map_err(|error| KeresError::backup_destination_invalid(error.to_string()))?;
        }
        std::fs::rename(&staging, dest).map_err(|error| {
            let _ = std::fs::remove_file(&staging);
            KeresError::backup_destination_invalid(error.to_string())
        })?;

        let archive_bytes = dest.metadata().map(|m| m.len()).unwrap_or(0);
        // Stream the fingerprint: the archive can be gigabytes, and loading
        // it whole into RAM just to hash it page-thrashes small machines —
        // the visible symptom is the app going "Not responding" mid-backup.
        let archive_sha256 = sha256_reader(std::fs::File::open(dest).map_err(|error| {
            KeresError::storage("unable to read finished backup").with_context(error.to_string())
        })?)?;
        let entry = BackupHistoryEntry {
            backup_id: manifest.backup_id,
            created_at_ms: manifest.exported_at_ms,
            app_version: manifest.app_version,
            encrypted: manifest.encrypted,
            profiles: profile_ids.len(),
            files: manifest.files.len(),
            total_plain_bytes: total_plain,
            archive_bytes,
            archive_sha256,
            destination: dest.display().to_string(),
        };
        self.record_history(&entry)?;
        Ok(entry)
    }

    // --- inspect / verify -------------------------------------------------

    fn open_manifest(
        archive: &Path,
    ) -> Result<(zip::ZipArchive<std::fs::File>, BackupManifest), KeresError> {
        let source = std::fs::File::open(archive)
            .map_err(|_| KeresError::backup_not_found(archive.display().to_string()))?;
        let mut zip = zip::ZipArchive::new(source)
            .map_err(|_| KeresError::backup_corrupted("not a readable backup archive"))?;
        let manifest: BackupManifest = {
            let mut entry = zip.by_name("manifest.json").map_err(|_| {
                KeresError::backup_corrupted("not a Keres workspace backup (manifest.json missing)")
            })?;
            if entry.size() > 16 * 1024 * 1024 {
                return Err(KeresError::backup_corrupted("backup manifest is oversized"));
            }
            let mut text = String::new();
            entry.read_to_string(&mut text).map_err(|error| {
                KeresError::backup_corrupted("unreadable backup manifest")
                    .with_context(error.to_string())
            })?;
            serde_json::from_str(&text)
                .map_err(|_| KeresError::backup_corrupted("backup manifest is invalid"))?
        };
        if manifest.format != BACKUP_FORMAT {
            return Err(KeresError::backup_corrupted("not a Keres workspace backup"));
        }
        if manifest.version != BACKUP_VERSION {
            return Err(KeresError::backup_version_unsupported(manifest.version));
        }
        Ok((zip, manifest))
    }

    /// Human-readable pre-restore report. Never needs the password.
    pub fn inspect(&self, archive: &Path) -> Result<InspectReport, KeresError> {
        let (_zip, manifest) = Self::open_manifest(archive)?;
        let mut profiles: Vec<String> = manifest
            .files
            .iter()
            .filter_map(|f| {
                f.path
                    .strip_prefix("workspace/profiles/")
                    .and_then(|rest| rest.split('/').next())
                    .map(str::to_string)
            })
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        profiles.sort();
        let has = |prefix: &str| manifest.files.iter().any(|f| f.path.starts_with(prefix));
        let total_plain_bytes = manifest.files.iter().map(|f| f.plain_size).sum();
        let mut warnings = Vec::new();
        if manifest.app_version != env!("CARGO_PKG_VERSION") {
            warnings.push(format!(
                "created by Keres {}; forward migration is applied automatically where supported",
                manifest.app_version
            ));
        }
        if manifest.encrypted {
            warnings.push(
                "encrypted — the password is required to restore, but not to inspect".to_string(),
            );
        }
        if !manifest.keyring_refs.is_empty() {
            warnings.push(format!(
                "{} credential reference(s) travel by reference only and must be re-entered after restore",
                manifest.keyring_refs.len()
            ));
        }
        if !manifest.skipped.is_empty() {
            warnings.push(format!(
                "{} cache/lock/log file(s) were excluded at backup time and regenerate automatically",
                manifest.skipped.len()
            ));
        }
        Ok(InspectReport {
            backup_id: manifest.backup_id,
            exported_at_ms: manifest.exported_at_ms,
            app_version: manifest.app_version,
            encrypted: manifest.encrypted,
            profiles,
            agents: has("workspace/agents/"),
            tasks: has("workspace/tasks/"),
            config: has("workspace/config/"),
            enterprise: has("workspace/enterprise/"),
            recordings: has("workspace/recordings/"),
            file_count: manifest.files.len(),
            total_plain_bytes,
            keyring_refs: manifest.keyring_refs,
            warnings,
        })
    }

    /// Recomputes every stored hash. Detects accidental corruption and
    /// tampering without the password (hashes cover ciphertext).
    pub fn verify(&self, archive: &Path) -> Result<VerifyReport, KeresError> {
        let (mut zip, manifest) = Self::open_manifest(archive)?;
        if manifest.files.len() > MAX_FILES {
            return Err(KeresError::backup_corrupted(
                "backup file index is oversized",
            ));
        }
        if manifest.files.iter().map(|f| f.plain_size).sum::<u64>() > MAX_TOTAL_BYTES {
            return Err(KeresError::backup_corrupted(
                "backup declares more data than the safety limits allow",
            ));
        }
        if manifest.encrypted && manifest.kdf.is_none() {
            return Err(KeresError::backup_corrupted(
                "encrypted backup has no KDF parameters",
            ));
        }
        let mut failures = Vec::new();
        let mut checked = 0;
        for file in &manifest.files {
            if file.plain_size > MAX_FILE_BYTES {
                failures.push(format!(
                    "{}: declared size exceeds the per-file limit",
                    file.path
                ));
                continue;
            }
            match zip.by_name(&file.path) {
                Ok(entry) => {
                    if entry.size() > MAX_FILE_BYTES + 64 {
                        failures.push(format!("{}: stored entry is oversized", file.path));
                        continue;
                    }
                    match sha256_reader(entry) {
                        Ok(actual) => {
                            checked += 1;
                            if actual != file.sha256 {
                                failures.push(format!("{}: hash mismatch", file.path));
                            }
                            if manifest.encrypted && file.nonce_b64.is_none() {
                                failures
                                    .push(format!("{}: encrypted entry has no nonce", file.path));
                            }
                        }
                        Err(error) => failures.push(format!("{}: unreadable ({error})", file.path)),
                    }
                }
                Err(_) => failures.push(format!("{}: missing from archive", file.path)),
            }
        }
        Ok(VerifyReport {
            backup_id: manifest.backup_id,
            valid: failures.is_empty(),
            file_count: manifest.files.len(),
            checked_files: checked,
            failures,
        })
    }

    // --- restore ----------------------------------------------------------

    /// Restores the selected items. Encrypted backups require `password`.
    /// Extraction always lands in staging first; live data is touched only
    /// after every selected file validates, and conflicts never overwrite
    /// unless `options.replace` is set (with restore-point rollback).
    pub fn restore(
        &self,
        archive: &Path,
        options: &RestoreOptions,
        password: Option<&str>,
    ) -> Result<RestoreReport, KeresError> {
        let (mut zip, manifest) = Self::open_manifest(archive)?;
        let key: Option<[u8; 32]> = if manifest.encrypted {
            let password = password.ok_or_else(KeresError::backup_password_unavailable)?;
            let kdf = manifest.kdf.as_ref().ok_or_else(|| {
                KeresError::backup_corrupted("encrypted backup has no KDF parameters")
            })?;
            let salt = crypto::open_kdf(kdf)?;
            Some(
                crypto::derive_key(
                    password.as_bytes(),
                    &salt,
                    kdf.m_cost_kib,
                    kdf.t_cost,
                    kdf.p_cost,
                )
                .map_err(|_| KeresError::backup_decrypt_failed())?,
            )
        } else {
            None
        };

        // Partition the manifest through the only/exclude filter.
        let wanted: Vec<&FileEntry> = manifest
            .files
            .iter()
            .filter(|f| match split_workspace_path(&f.path) {
                Some((kind, id)) => options.keeps(kind, &id),
                None => false,
            })
            .collect();
        if wanted.is_empty() {
            return Err(KeresError::backup_empty_selection());
        }

        // Stage everything before touching live data.
        let staging = self
            .storage
            .temp_dir
            .join(format!("kbackup-{}", manifest.backup_id));
        if staging.exists() {
            std::fs::remove_dir_all(&staging).ok();
        }
        std::fs::create_dir_all(&staging).map_err(|error| {
            KeresError::storage("restore failed").with_context(error.to_string())
        })?;
        let staged_root = staging.join("workspace");
        let fail = |reason: String| {
            std::fs::remove_dir_all(&staging).ok();
            KeresError::backup_corrupted(reason)
        };
        for file in &wanted {
            let mut entry = zip
                .by_name(&file.path)
                .map_err(|_| fail(format!("{} is missing from the archive", file.path)))?;
            if entry.size() > MAX_FILE_BYTES + 64 {
                return Err(fail(format!("{} is oversized", file.path)));
            }
            let mut stored = Vec::new();
            entry
                .read_to_end(&mut stored)
                .map_err(|error| fail(format!("{} is unreadable: {error}", file.path)))?;
            if sha256_hex(&stored) != file.sha256 {
                return Err(fail(format!("{} failed its integrity check", file.path)));
            }
            let plain = match (&key, &file.nonce_b64) {
                (Some(key), Some(nonce)) => {
                    crypto::decrypt_file(key, nonce, &stored).inspect_err(|_| {
                        let _ = std::fs::remove_dir_all(&staging);
                    })?
                }
                (Some(_), None) => {
                    return Err(fail(format!("{} has no decryption nonce", file.path)));
                }
                (None, _) => stored,
            };
            if plain.len() as u64 > MAX_FILE_BYTES {
                return Err(fail(format!("{} exceeds the per-file limit", file.path)));
            }
            let relative = file
                .path
                .strip_prefix("workspace/")
                .ok_or_else(|| fail(format!("{} escapes the workspace scope", file.path)))?;
            let dest = staged_root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            if !dest.starts_with(&staged_root) {
                return Err(fail(format!("{} is an unsafe path", file.path)));
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| fail(format!("staging failed: {error}")))?;
            }
            std::fs::write(&dest, &plain)
                .map_err(|error| fail(format!("staging failed: {error}")))?;
        }

        // Structural validation on staged data (never touches live state).
        self.validate_staged(&staged_root, &wanted)?;

        // Profile rename (`--as`): exactly one profile selected, remapped to a
        // fresh id with the requested display name.
        let mut id_remap: std::collections::HashMap<String, String> = Default::default();
        if let Some(new_name) = options.rename_profile_to.as_deref() {
            let mut selected: Vec<String> = wanted
                .iter()
                .filter_map(|f| {
                    f.path
                        .strip_prefix("workspace/profiles/")
                        .and_then(|rest| rest.split('/').next())
                        .map(str::to_string)
                })
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            selected.sort();
            if selected.len() != 1 {
                std::fs::remove_dir_all(&staging).ok();
                return Err(KeresError::invalid_argument(
                    "--as renames exactly one profile; select a single profile to rename",
                ));
            }
            let old_id = selected.remove(0);
            let new_id = Self::remap_profile_id(new_name);
            self.rename_staged_profile(&staged_root, &old_id, &new_id, new_name)?;
            id_remap.insert(old_id, new_id);
        }

        // Activate: move staged items into the live workspace with
        // conflict handling + restore-point rollback.
        let points = self
            .storage
            .temp_dir
            .join(format!("kbackup-points-{}", manifest.backup_id));
        if points.exists() {
            std::fs::remove_dir_all(&points).ok();
        }
        let report = self.activate_staged(
            &staged_root,
            &wanted,
            &id_remap,
            options,
            &points,
            &manifest,
        )?;
        std::fs::remove_dir_all(&staging).ok();
        std::fs::remove_dir_all(&points).ok();
        Ok(report)
    }

    // --- history ----------------------------------------------------------

    fn ledger_file(&self) -> std::path::PathBuf {
        self.storage.data_dir.join(BACKUP_LEDGER)
    }

    /// Number of backups this install has ever created. Missing ledger = 0;
    /// a corrupt ledger fails closed so it cannot be used to reset the cap.
    pub fn created_count(&self) -> Result<u32, KeresError> {
        let path = self.ledger_file();
        if !path.is_file() {
            return Ok(0);
        }
        let bytes = std::fs::read(&path).map_err(|error| {
            KeresError::storage("unable to read backup usage").with_context(error.to_string())
        })?;
        let ledger: BackupLedger = serde_json::from_slice(strip_bom(&bytes))
            .map_err(|_| KeresError::backup_corrupted("backup usage ledger is invalid"))?;
        Ok(ledger.created)
    }

    /// Records one successful backup creation. Called after the archive lands.
    pub fn record_creation(&self) -> Result<u32, KeresError> {
        let created = self.created_count()?.saturating_add(1);
        let ledger = BackupLedger {
            schema_version: 1,
            created,
        };
        let bytes = serde_json::to_vec_pretty(&ledger).map_err(|error| {
            KeresError::internal(format!("backup usage ledger failed: {error}"))
        })?;
        atomic_write(&self.ledger_file(), &bytes)?;
        Ok(created)
    }

    /// Releases a reservation made before a backup that failed. Never below 0.
    pub fn release_creation(&self) -> Result<u32, KeresError> {
        let created = self.created_count()?.saturating_sub(1);
        let ledger = BackupLedger {
            schema_version: 1,
            created,
        };
        let bytes = serde_json::to_vec_pretty(&ledger).map_err(|error| {
            KeresError::internal(format!("backup usage ledger failed: {error}"))
        })?;
        atomic_write(&self.ledger_file(), &bytes)?;
        Ok(created)
    }

    /// Free and anonymous users may create at most [`FREE_BACKUP_LIMIT`]
    /// local backups over the install's lifetime. Pro is unlimited.
    pub fn check_free_backup_allowed(&self, is_pro: bool) -> Result<(), KeresError> {
        if is_pro {
            return Ok(());
        }
        // Existing installs may predate the ledger: count retained history as
        // a floor so a user with three old backups cannot add three more.
        let history = self
            .list_history()
            .map(|entries| entries.len() as u32)
            .unwrap_or(0);
        if self.created_count()?.max(history) >= FREE_BACKUP_LIMIT {
            return Err(KeresError::new(
                "BACKUP_LIMIT_REACHED",
                crate::errors::ErrorCategory::Storage,
                format!(
                    "Free backups are limited to {FREE_BACKUP_LIMIT} per install. Upgrade to Pro for unlimited local backups.",
                ),
            ));
        }
        Ok(())
    }
    pub fn list_history(&self) -> Result<Vec<BackupHistoryEntry>, KeresError> {
        if !self.history_file().is_file() {
            return Ok(Vec::new());
        }
        let bytes = std::fs::read(self.history_file()).map_err(|error| {
            KeresError::storage("unable to read backup history").with_context(error.to_string())
        })?;
        serde_json::from_slice::<Vec<BackupHistoryEntry>>(&bytes)
            .map_err(|_| KeresError::backup_corrupted("backup history is invalid"))
    }

    fn record_history(&self, entry: &BackupHistoryEntry) -> Result<(), KeresError> {
        let mut history = self.list_history().unwrap_or_default();
        history.push(entry.clone());
        // Keep the log bounded: last 200 entries survive.
        if history.len() > 200 {
            history.drain(0..history.len() - 200);
        }
        let bytes = serde_json::to_vec_pretty(&history)
            .map_err(|error| KeresError::internal(format!("backup history failed: {error}")))?;
        atomic_write(&self.history_file(), &bytes)
    }

    // --- internals ---------------------------------------------------------

    fn check_destination(&self, dest: &Path) -> Result<(), KeresError> {
        let text = dest.display().to_string();
        if text.is_empty() {
            return Err(KeresError::backup_destination_invalid("empty path"));
        }
        // Refuse destinations inside the live workspace: a backup must be a
        // separate artifact, never a directory the backup itself collects.
        for guarded in [
            &self.storage.profiles_dir,
            &self.storage.agents_dir,
            &self.storage.tasks_dir,
            &self.storage.temp_dir,
            &self.storage.runtime_dir,
            &self.storage.cache_dir,
        ] {
            if dest.starts_with(guarded) {
                return Err(KeresError::backup_destination_invalid(
                    "inside the live Keres workspace — choose a folder outside it (Documents, an external drive, …)",
                ));
            }
        }
        Ok(())
    }

    /// A definition file Keres itself can no longer read. The item is already
    /// lost to the live app (its store skips it), so the message says exactly
    /// which folder to remove — then the backup can proceed.
    fn damaged_definition(kind: &str, id: &str, path: &Path, detail: &str) -> KeresError {
        KeresError::backup_corrupted(format!(
            "{kind} `{id}` saved data is damaged ({detail}) — Keres can no longer read {}, so no backup containing it could ever restore. Remove the broken folder ({}) and back up again",
            path.display(),
            path.parent()
                .map(|parent| parent.display().to_string())
                .unwrap_or_else(|| path.display().to_string()),
        ))
    }

    /// Pre-archive structural check over the collected definition files.
    /// Mirrors `validate_staged` (BOM-tolerant, id-must-match-directory) so a
    /// backup that restores is the only kind of backup we produce.
    fn validate_collected(collected: &[Collected]) -> Result<(), KeresError> {
        for item in collected {
            let components: Vec<&str> = item.archive_path.split('/').collect();
            let (kind, id) = match components.as_slice() {
                ["workspace", "profiles", id, "metadata", "profile.json"] => ("profile", *id),
                ["workspace", "tasks", id, "task.json"] => ("task", *id),
                ["workspace", "agents", id, "agent.json"] => ("agent", *id),
                _ => continue,
            };
            let bytes = std::fs::read(&item.fs_path).map_err(|error| {
                Self::damaged_definition(kind, id, &item.fs_path, &error.to_string())
            })?;
            let value: serde_json::Value =
                serde_json::from_slice(strip_bom(&bytes)).map_err(|error| {
                    Self::damaged_definition(kind, id, &item.fs_path, &error.to_string())
                })?;
            if value.get("id").and_then(|v| v.as_str()) != Some(id) {
                return Err(Self::damaged_definition(
                    kind,
                    id,
                    &item.fs_path,
                    "embedded id does not match its folder",
                ));
            }
        }
        Ok(())
    }

    fn resolve_profiles(&self, selected: Option<&[String]>) -> Result<Vec<String>, KeresError> {
        let mut ids: Vec<String> = Vec::new();
        if let Some(selected) = selected {
            for id in selected {
                if !is_valid_id_component(id) {
                    return Err(KeresError::invalid_argument(format!(
                        "invalid profile id `{id}`"
                    )));
                }
                if !self.storage.profiles_dir.join(id).is_dir() {
                    return Err(KeresError::backup_not_found(format!("profile `{id}`")));
                }
                ids.push(id.clone());
            }
        } else {
            let entries = std::fs::read_dir(&self.storage.profiles_dir).map_err(|error| {
                KeresError::storage("unable to list profiles").with_context(error.to_string())
            })?;
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        if is_valid_id_component(name) {
                            ids.push(name.to_string());
                        }
                    }
                }
            }
            ids.sort();
        }
        Ok(ids)
    }

    fn collect_tree(
        &self,
        src_root: &Path,
        archive_prefix: &str,
        out: &mut Vec<Collected>,
        skipped: &mut Vec<String>,
    ) -> Result<(), KeresError> {
        if !src_root.is_dir() {
            return Ok(());
        }
        let mut stack = vec![src_root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let entries = std::fs::read_dir(&dir).map_err(|error| {
                KeresError::storage("backup collection failed").with_context(error.to_string())
            })?;
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                let relative = path
                    .strip_prefix(src_root)
                    .map_err(|error| KeresError::internal(format!("backup path error: {error}")))?;
                let archive_path = format!(
                    "{archive_prefix}/{}",
                    relative.display().to_string().replace('\\', "/")
                );
                if path.is_dir() {
                    if SKIP_DIRS.contains(&name.as_str()) {
                        skipped.push(archive_path);
                        continue;
                    }
                    stack.push(path);
                } else {
                    if !keep_file(&name) && skip_file(&name) {
                        skipped.push(archive_path);
                        continue;
                    }
                    let size = path.metadata().map(|m| m.len()).unwrap_or(0);
                    if size > MAX_FILE_BYTES {
                        return Err(KeresError::backup_too_large(format!(
                            "{archive_path} exceeds the 1 GiB per-file limit"
                        )));
                    }
                    out.push(Collected {
                        archive_path,
                        fs_path: path,
                        size,
                    });
                }
            }
        }
        Ok(())
    }

    /// Sweeps profile metadata for `credentialId` references (key names only,
    /// values are opaque ids): these travel by reference and need re-entry
    /// after restore. Never reads file contents beyond JSON parsing.
    fn scan_keyring_refs(&self, profile_dir: &Path, scope: &str) -> Vec<String> {
        let metadata = profile_dir.join("metadata").join("profile.json");
        let text = match std::fs::read_to_string(&metadata) {
            Ok(text) => text,
            Err(_) => return Vec::new(),
        };
        let value: serde_json::Value = match serde_json::from_slice(strip_bom(text.as_bytes())) {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        let mut refs = Vec::new();
        let mut stack = vec![value];
        while let Some(value) = stack.pop() {
            match value {
                serde_json::Value::Object(map) => {
                    for (key, val) in map {
                        if key == "credentialId" {
                            refs.push(format!("{scope}:proxy-credential"));
                        } else {
                            stack.push(val);
                        }
                    }
                }
                serde_json::Value::Array(items) => stack.extend(items),
                _ => {}
            }
        }
        refs.sort();
        refs.dedup();
        refs
    }

    #[allow(clippy::too_many_arguments)]
    fn write_archive(
        &self,
        staging: &Path,
        backup_id: &str,
        options: &CreateOptions,
        profile_ids: &[String],
        collected: Vec<Collected>,
        skipped: &[String],
        keyring_refs: &[String],
        kdf: Option<&super::model::KdfParams>,
        key: Option<&[u8; 32]>,
    ) -> Result<BackupManifest, KeresError> {
        let file = std::fs::File::create(staging)
            .map_err(|error| KeresError::backup_destination_invalid(error.to_string()))?;
        let mut zip = zip::ZipWriter::new(file);
        let zip_options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let mut files: Vec<FileEntry> = Vec::with_capacity(collected.len());
        for item in &collected {
            let bytes = std::fs::read(&item.fs_path).map_err(|error| {
                KeresError::storage("backup collection failed").with_context(error.to_string())
            })?;
            let (stored, nonce_b64) = match key {
                Some(key) => {
                    let (nonce, ciphertext) = crypto::encrypt_file(key, &bytes)?;
                    (ciphertext, Some(nonce))
                }
                None => (bytes, None),
            };
            let plain_size = item.size;
            files.push(FileEntry {
                path: item.archive_path.clone(),
                sha256: sha256_hex(&stored),
                plain_size,
                nonce_b64,
            });
            zip.start_file(&item.archive_path, zip_options)
                .map_err(|error| {
                    KeresError::storage("backup failed").with_context(error.to_string())
                })?;
            zip.write_all(&stored).map_err(|error| {
                KeresError::storage("backup failed").with_context(error.to_string())
            })?;
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let mut refs = keyring_refs.to_vec();
        refs.sort();
        let mut skipped_list = skipped.to_vec();
        skipped_list.sort();
        let manifest = BackupManifest {
            format: BACKUP_FORMAT.to_string(),
            version: BACKUP_VERSION,
            backup_id: backup_id.to_string(),
            exported_at_ms: now_millis(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            encrypted: key.is_some(),
            kdf: kdf.cloned(),
            scope: BackupScope {
                profiles: profile_ids.to_vec(),
                agents: options.include_agents,
                tasks: options.include_tasks,
                config: options.include_config,
                enterprise: options.include_enterprise,
                recordings: options.include_recordings,
            },
            files,
            keyring_refs: refs,
            skipped: skipped_list,
        };
        let manifest_text = serde_json::to_string_pretty(&manifest)
            .map_err(|error| KeresError::internal(format!("backup manifest failed: {error}")))?;
        zip.start_file("manifest.json", zip_options)
            .map_err(|error| {
                KeresError::storage("backup failed").with_context(error.to_string())
            })?;
        zip.write_all(manifest_text.as_bytes()).map_err(|error| {
            KeresError::storage("backup failed").with_context(error.to_string())
        })?;
        zip.finish().map_err(|error| {
            KeresError::storage("backup failed").with_context(error.to_string())
        })?;
        Ok(manifest)
    }

    /// Structural validation of staged data: every restored profile/task/agent
    /// definition must parse and its embedded id must match its directory.
    fn validate_staged(&self, staged_root: &Path, wanted: &[&FileEntry]) -> Result<(), KeresError> {
        let mut checked_profiles = HashSet::new();
        let mut checked_tasks = HashSet::new();
        let mut checked_agents = HashSet::new();
        for file in wanted {
            let relative = file.path.strip_prefix("workspace/").unwrap_or(&file.path);
            let staged = staged_root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            let components: Vec<&str> = relative.split('/').collect();
            match components.as_slice() {
                ["profiles", id, "metadata", "profile.json"] => {
                    if !checked_profiles.insert((*id).to_string()) {
                        continue;
                    }
                    let text = std::fs::read_to_string(&staged).map_err(|error| {
                        KeresError::restore_validation_failed(format!(
                            "profile `{id}` metadata is unreadable ({error})"
                        ))
                    })?;
                    let value: serde_json::Value =
                        serde_json::from_slice(strip_bom(text.as_bytes())).map_err(|error| {
                            KeresError::restore_validation_failed(format!(
                                "profile `{id}` metadata is invalid ({error})"
                            ))
                        })?;
                    if value.get("id").and_then(|v| v.as_str()) != Some(*id) {
                        return Err(KeresError::restore_validation_failed(format!(
                            "profile `{id}` metadata does not match its directory"
                        )));
                    }
                }
                ["tasks", id, "task.json"] => {
                    if !checked_tasks.insert((*id).to_string()) {
                        continue;
                    }
                    let text = std::fs::read_to_string(&staged).map_err(|error| {
                        KeresError::restore_validation_failed(format!(
                            "task `{id}` is unreadable ({error})"
                        ))
                    })?;
                    let value: serde_json::Value =
                        serde_json::from_slice(strip_bom(text.as_bytes())).map_err(|error| {
                            KeresError::restore_validation_failed(format!(
                                "task `{id}` is invalid ({error})"
                            ))
                        })?;
                    if value.get("id").and_then(|v| v.as_str()) != Some(*id) {
                        return Err(KeresError::restore_validation_failed(format!(
                            "task `{id}` does not match its directory"
                        )));
                    }
                }
                ["agents", id, "agent.json"] => {
                    if !checked_agents.insert((*id).to_string()) {
                        continue;
                    }
                    let text = std::fs::read_to_string(&staged).map_err(|error| {
                        KeresError::restore_validation_failed(format!(
                            "agent `{id}` is unreadable ({error})"
                        ))
                    })?;
                    let value: serde_json::Value =
                        serde_json::from_slice(strip_bom(text.as_bytes())).map_err(|error| {
                            KeresError::restore_validation_failed(format!(
                                "agent `{id}` is invalid ({error})"
                            ))
                        })?;
                    if value.get("id").and_then(|v| v.as_str()) != Some(*id) {
                        return Err(KeresError::restore_validation_failed(format!(
                            "agent `{id}` does not match its directory"
                        )));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn remap_profile_id(new_name: &str) -> String {
        let mut base: String = new_name
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_lowercase() || c.is_ascii_digit() {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        base.truncate(40);
        let base = base.trim_matches('_').to_string();
        let base = if base.is_empty() {
            "profile".to_string()
        } else {
            base
        };
        let suffix = now_millis() % 36_36_36;
        format!("{base}_{suffix:05}").chars().take(64).collect()
    }

    fn rename_staged_profile(
        &self,
        staged_root: &Path,
        old_id: &str,
        new_id: &str,
        new_name: &str,
    ) -> Result<(), KeresError> {
        if !is_valid_id_component(new_id) {
            return Err(KeresError::invalid_argument(
                "generated profile id is invalid",
            ));
        }
        let old_dir = staged_root.join("profiles").join(old_id);
        let new_dir = staged_root.join("profiles").join(new_id);
        std::fs::rename(&old_dir, &new_dir).map_err(|error| {
            KeresError::storage("restore rename failed").with_context(error.to_string())
        })?;
        // Patch the staged metadata in place: id + display name + fresh
        // timestamps. Everything else (engine, environment, network refs)
        // travels unchanged.
        let metadata_path = new_dir.join("metadata").join("profile.json");
        let text = std::fs::read_to_string(&metadata_path).map_err(|error| {
            KeresError::storage("restore rename failed").with_context(error.to_string())
        })?;
        let mut value: serde_json::Value = serde_json::from_slice(strip_bom(text.as_bytes()))
            .map_err(|error| KeresError::restore_validation_failed(error.to_string()))?;
        if let Some(map) = value.as_object_mut() {
            map.insert(
                "id".to_string(),
                serde_json::Value::String(new_id.to_string()),
            );
            map.insert(
                "name".to_string(),
                serde_json::Value::String(new_name.to_string()),
            );
            let now = serde_json::Value::from(now_millis());
            map.insert("updatedAtMs".to_string(), now.clone());
            map.insert("createdAtMs".to_string(), now);
        }
        let patched = serde_json::to_vec_pretty(&value)
            .map_err(|error| KeresError::internal(format!("restore rename failed: {error}")))?;
        atomic_write(&metadata_path, &patched)
    }

    /// Moves staged items into the live workspace. Returns the report and
    /// leaves restore-point copies behind on failure so the caller (or a
    /// retry) can recover; success cleans them up.
    #[allow(clippy::too_many_arguments)]
    fn activate_staged(
        &self,
        staged_root: &Path,
        wanted: &[&FileEntry],
        id_remap: &std::collections::HashMap<String, String>,
        options: &RestoreOptions,
        points: &Path,
        manifest: &BackupManifest,
    ) -> Result<RestoreReport, KeresError> {
        // Group staged files by top-level workspace item.
        let mut items: Vec<(BackupItemKind, String, Vec<&FileEntry>)> = Vec::new();
        for file in wanted {
            if let Some((kind, mut id)) = split_workspace_path(&file.path) {
                if kind == BackupItemKind::Profile {
                    if let Some(remapped) = id_remap.get(&id) {
                        id = remapped.clone();
                    }
                }
                match items.iter_mut().find(|(k, i, _)| *k == kind && *i == id) {
                    Some((_, _, files)) => files.push(*file),
                    None => items.push((kind, id, vec![*file])),
                }
            }
        }

        let mut report = RestoreReport {
            restored_profiles: Vec::new(),
            restored_agents: Vec::new(),
            restored_tasks: Vec::new(),
            restored_config: false,
            restored_enterprise: false,
            skipped_existing: Vec::new(),
            needs_reauth: manifest.keyring_refs.clone(),
        };
        // Placements for rollback: (live_path, point_path_or_none).
        let mut placed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
        let rollback = |placed: &[(PathBuf, Option<PathBuf>)]| {
            for (live, point) in placed.iter().rev() {
                match point {
                    Some(point) => {
                        let _ = std::fs::remove_dir_all(live);
                        let _ = std::fs::remove_file(live);
                        let _ = move_path(point, live);
                    }
                    None => {
                        let _ = std::fs::remove_dir_all(live);
                        let _ = std::fs::remove_file(live);
                    }
                }
            }
        };

        for (kind, id, files) in &items {
            let (live_dir, _) = self.item_paths(*kind, id, staged_root, id_remap);
            let exists = live_dir.exists();
            if exists && !options.replace {
                report
                    .skipped_existing
                    .push(format!("{}:{}", kind.as_str(), display_id(kind, id)));
                continue;
            }
            if exists {
                let point = points.join(live_dir_name(kind, id));
                if let Some(parent) = point.parent() {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        rollback(&placed);
                        KeresError::storage("restore failed").with_context(error.to_string())
                    })?;
                }
                if move_path(&live_dir, &point).is_err() {
                    rollback(&placed);
                    return Err(KeresError::storage(format!(
                        "restore failed: unable to stage a restore point for {}:{}",
                        kind.as_str(),
                        display_id(kind, id)
                    )));
                }
                placed.push((live_dir.clone(), Some(point)));
            } else {
                placed.push((live_dir.clone(), None));
            }
            // Move each staged file into place.
            for file in files {
                let relative = file.path.strip_prefix("workspace/").unwrap_or(&file.path);
                let mut staged =
                    staged_root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
                // Apply the profile rename to staged source paths.
                if *kind == BackupItemKind::Profile {
                    for (old, new) in id_remap {
                        let marker =
                            format!("profiles{sep}{old}{sep}", sep = std::path::MAIN_SEPARATOR);
                        if let Some(rest) = staged.to_string_lossy().find(&marker) {
                            let prefix = staged.to_string_lossy()[..rest].to_string();
                            let suffix =
                                staged.to_string_lossy()[rest + marker.len()..].to_string();
                            staged = PathBuf::from(format!(
                                "{prefix}profiles{sep}{new}{sep}{suffix}",
                                sep = std::path::MAIN_SEPARATOR
                            ));
                        }
                    }
                }
                let mut live = self
                    .storage
                    .data_dir
                    .join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
                if *kind == BackupItemKind::Profile {
                    for (old, new) in id_remap {
                        let marker = format!("profiles{sep}{old}", sep = std::path::MAIN_SEPARATOR);
                        let live_text = live.to_string_lossy().to_string();
                        if live_text.contains(&marker) {
                            live = PathBuf::from(live_text.replacen(
                                &marker,
                                &format!("profiles{}{}", std::path::MAIN_SEPARATOR, new),
                                1,
                            ));
                        }
                    }
                }
                if let Some(parent) = live.parent() {
                    if std::fs::create_dir_all(parent).is_err() {
                        rollback(&placed);
                        return Err(KeresError::storage(
                            "restore failed: unable to prepare destination",
                        ));
                    }
                }
                let _ = std::fs::remove_file(&live);
                if std::fs::rename(&staged, &live).is_err() {
                    // Cross-device or locked fallback: copy + remove.
                    if std::fs::copy(&staged, &live).is_err() {
                        rollback(&placed);
                        return Err(KeresError::storage(format!(
                            "restore failed while placing {}",
                            file.path
                        )));
                    }
                    let _ = std::fs::remove_file(&staged);
                }
            }
            if *kind == BackupItemKind::Profile {
                // A backup carries FILES, so a profile that was created but
                // never launched (its `browser-data/` is empty) comes back
                // without that directory — and the profile manager reads
                // that as "the data directory is missing", i.e. a corrupt
                // restore. Materialize the canonical profile shape so an
                // empty-but-valid profile restores as empty-but-valid.
                let profile_dir = self.storage.profiles_dir.join(id);
                for sub in ["metadata", "browser-data", "extensions", "state"] {
                    if std::fs::create_dir_all(profile_dir.join(sub)).is_err() {
                        rollback(&placed);
                        return Err(KeresError::storage(format!(
                            "restore failed: unable to prepare the profile directory for {id}"
                        )));
                    }
                }
            }
            match kind {
                BackupItemKind::Profile => report.restored_profiles.push(id.clone()),
                BackupItemKind::Agent => report.restored_agents.push(id.clone()),
                BackupItemKind::Task => report.restored_tasks.push(id.clone()),
                BackupItemKind::Config => report.restored_config = true,
                BackupItemKind::Enterprise => report.restored_enterprise = true,
            }
        }
        report.restored_profiles.sort();
        report.restored_agents.sort();
        report.restored_tasks.sort();
        report.skipped_existing.sort();
        report.needs_reauth.sort();
        report.needs_reauth.dedup();
        Ok(report)
    }

    /// Live + staged root paths for one workspace item.
    fn item_paths(
        &self,
        kind: BackupItemKind,
        id: &str,
        staged_root: &Path,
        id_remap: &std::collections::HashMap<String, String>,
    ) -> (PathBuf, PathBuf) {
        match kind {
            BackupItemKind::Profile => {
                // Staged dir may carry the pre-rename id; resolve it back.
                let staged_id = id_remap
                    .iter()
                    .find(|(_, new)| *new == id)
                    .map(|(old, _)| old.as_str())
                    .unwrap_or(id);
                (
                    self.storage.profiles_dir.join(id),
                    staged_root.join("profiles").join(staged_id),
                )
            }
            BackupItemKind::Agent => (
                self.storage.agents_dir.join(id),
                staged_root.join("agents").join(id),
            ),
            BackupItemKind::Task => (
                self.storage.tasks_dir.join(id),
                staged_root.join("tasks").join(id),
            ),
            BackupItemKind::Config => (
                self.storage.config_file.clone(),
                staged_root.join("config").join("config.json"),
            ),
            BackupItemKind::Enterprise => (
                self.storage.data_dir.join("enterprise"),
                staged_root.join("enterprise"),
            ),
        }
    }

    fn new_backup_id() -> String {
        let mut bytes = [0u8; 3];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
        format!(
            "bk_{}_{:02x}{:02x}{:02x}",
            now_millis(),
            bytes[0],
            bytes[1],
            bytes[2]
        )
    }
}

/// Splits `workspace/<scope>/...` into its item kind + id. `config.json` and
/// enterprise files report an empty id; anything outside the known scopes
/// (including bare `manifest.json`) returns `None` and is never restored.
fn split_workspace_path(path: &str) -> Option<(BackupItemKind, String)> {
    let rest = path.strip_prefix("workspace/")?;
    let mut parts = rest.split('/');
    match parts.next()? {
        "profiles" => {
            let id = parts.next()?;
            if !is_valid_id_component(id) {
                return None;
            }
            Some((BackupItemKind::Profile, id.to_string()))
        }
        "agents" => {
            // `agents/providers.json` is workspace-level (empty id); agent
            // dirs carry the id in the second component.
            match parts.next()? {
                "providers.json" => Some((BackupItemKind::Agent, String::new())),
                id => {
                    if !is_valid_id_component(id) {
                        return None;
                    }
                    Some((BackupItemKind::Agent, id.to_string()))
                }
            }
        }
        "tasks" => {
            let id = parts.next()?;
            if !is_valid_id_component(id) {
                return None;
            }
            Some((BackupItemKind::Task, id.to_string()))
        }
        "config" => Some((BackupItemKind::Config, String::new())),
        "enterprise" => Some((BackupItemKind::Enterprise, String::new())),
        "recordings" => None,
        _ => None,
    }
}

fn display_id(kind: &BackupItemKind, id: &str) -> String {
    if id.is_empty() {
        kind.as_str().to_string()
    } else {
        id.to_string()
    }
}

fn live_dir_name(kind: &BackupItemKind, id: &str) -> String {
    if id.is_empty() {
        kind.as_str().to_string()
    } else {
        format!("{}_{}", kind.as_str(), id)
    }
}

fn move_path(from: &Path, to: &Path) -> Result<(), ()> {
    std::fs::rename(from, to).map_err(|_| ())
}

/// Parses a comma/space-separated `--only`/`--exclude` selector list.
pub fn parse_selector_list(raw: Option<&str>) -> Result<Vec<ItemRef>, KeresError> {
    let mut out = Vec::new();
    if let Some(raw) = raw {
        for part in raw.split([',', ' ']) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            match ItemRef::parse(part) {
                Some(item) => out.push(item),
                None => {
                    return Err(KeresError::invalid_argument(format!(
                        "invalid backup selector `{part}` (expected kind:id, e.g. profile:abc, task:xyz, config)"
                    )));
                }
            }
        }
    }
    Ok(out)
}

/// Ensures a `.kbackup` destination suffix (never double-appends).
pub fn ensure_extension(path: &str) -> String {
    if path.ends_with(&format!(".{BACKUP_EXTENSION}")) || path.ends_with(".zip") {
        path.to_string()
    } else {
        format!("{path}.{BACKUP_EXTENSION}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::StoragePaths;

    fn test_storage() -> (tempfile::TempDir, StoragePaths) {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().to_path_buf();
        let storage = StoragePaths::from_base(
            base.join("data"),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );
        storage.ensure_dirs().unwrap();
        (tmp, storage)
    }

    fn seed_profile(storage: &StoragePaths, id: &str, credential: bool) {
        let dir = storage.profiles_dir.join(id).join("metadata");
        std::fs::create_dir_all(&dir).unwrap();
        let network = if credential {
            serde_json::json!({"proxy": {"auth": {"type": "credentials", "credentialId": "cred_1"}}})
        } else {
            serde_json::json!({"proxy": {"auth": {"type": "none"}}})
        };
        let metadata = serde_json::json!({
            "schemaVersion": 1, "id": id, "name": format!("Name {id}"),
            "network": network,
        });
        std::fs::write(
            dir.join("profile.json"),
            serde_json::to_vec(&metadata).unwrap(),
        )
        .unwrap();
        // Cache + lock files must be skipped.
        let cache = storage
            .profiles_dir
            .join(id)
            .join("browser-data")
            .join("Cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("data.bin"), b"cache-bytes").unwrap();
        std::fs::write(storage.profiles_dir.join(id).join("SingletonLock"), b"lock").unwrap();
    }

    fn seed_task(storage: &StoragePaths, id: &str) {
        let dir = storage.tasks_dir.join(id);
        std::fs::create_dir_all(dir.join("attempts")).unwrap();
        let task = serde_json::json!({"id": id, "name": id, "status": "READY"});
        std::fs::write(dir.join("task.json"), serde_json::to_vec(&task).unwrap()).unwrap();
    }

    fn seed_agent(storage: &StoragePaths, id: &str, prefix_bom: bool) {
        let dir = storage.agents_dir.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        // Minimal but shape-faithful definition: the restore validator only
        // needs parseable JSON with a matching top-level id.
        let mut bytes = serde_json::to_vec(&serde_json::json!({
            "id": id, "name": id, "profileId": "alpha",
            "providerId": "openai", "model": "gpt-4o",
            "permissionPreset": "standard",
            "limits": {}, "createdAtMs": 1, "updatedAtMs": 1, "schemaVersion": 1,
        }))
        .unwrap();
        if prefix_bom {
            // Editors (and PowerShell redirections) prepend a UTF-8 BOM; the
            // live agent store accepts it, so backup/restore must too.
            let mut bom = vec![0xEF, 0xBB, 0xBF];
            bom.append(&mut bytes);
            bytes = bom;
        }
        std::fs::write(dir.join("agent.json"), &bytes).unwrap();
    }

    fn dest_outside(storage: &StoragePaths, name: &str) -> PathBuf {
        // Sibling of the data dir: outside every guarded workspace root,
        // like a user picking Documents or an external drive.
        let dir = storage
            .data_dir
            .parent()
            .map(|p| p.join("external"))
            .unwrap_or_else(|| storage.temp_dir.join("external"));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn round_trip_full_workspace_unencrypted() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "alpha", true);
        seed_task(&storage, "task_a");
        std::fs::write(&storage.config_file, b"{\"a\":1}").unwrap();
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "full.kbackup");
        let entry = manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();
        assert_eq!(entry.profiles, 1);
        assert!(entry.files > 0);

        let inspect = manager.inspect(&dest).unwrap();
        assert_eq!(inspect.profiles, vec!["alpha".to_string()]);
        assert!(inspect.tasks);
        assert_eq!(
            inspect.keyring_refs,
            vec!["profile:alpha:proxy-credential".to_string()]
        );
        assert!(inspect.warnings.iter().any(|w| w.contains("credential")));

        let verify = manager.verify(&dest).unwrap();
        assert!(verify.valid);
        assert!(verify.failures.is_empty());

        // Restore onto a fresh workspace: everything comes back except the
        // skipped cache/lock files.
        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        let report = restorer
            .restore(&dest, &RestoreOptions::default(), None)
            .unwrap();
        assert_eq!(report.restored_profiles, vec!["alpha".to_string()]);
        assert_eq!(report.restored_tasks, vec!["task_a".to_string()]);
        assert!(report.restored_config);
        assert!(!restorer
            .storage
            .profiles_dir
            .join("alpha")
            .join("SingletonLock")
            .exists());
        assert!(!restorer
            .storage
            .profiles_dir
            .join("alpha")
            .join("browser-data")
            .join("Cache")
            .exists());
        assert!(restorer
            .storage
            .profiles_dir
            .join("alpha")
            .join("metadata")
            .join("profile.json")
            .is_file());
    }

    #[test]
    fn a_profile_that_was_never_launched_still_restores() {
        // A backup carries FILES. A profile created but never launched has an
        // EMPTY browser-data directory, so nothing of it is collected and
        // the restored profile would come back without its data directory —
        // which the profile manager reads as a corrupt restore (and the CLI
        // then deletes every restored profile). Found live: a two-machine
        // A remote-storage restore failed with "profile … has metadata but its browser
        // data directory is missing".
        let (_tmp, storage) = test_storage();
        // A profile with metadata but NO browser data (never launched).
        let dir = storage.profiles_dir.join("fresh").join("metadata");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("profile.json"),
            serde_json::to_vec(&serde_json::json!({
                "schemaVersion": 1, "id": "fresh", "name": "Fresh",
                "network": {"proxy": {"auth": {"type": "none"}}},
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::create_dir_all(storage.profiles_dir.join("fresh").join("browser-data")).unwrap();

        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "fresh.kbackup");
        manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();

        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        let report = restorer
            .restore(&dest, &RestoreOptions::default(), None)
            .unwrap();
        assert_eq!(report.restored_profiles, vec!["fresh".to_string()]);
        // The canonical profile shape is back, so the profile manager no
        // longer reads it as a missing data directory.
        for sub in ["metadata", "browser-data", "extensions", "state"] {
            assert!(
                restorer
                    .storage
                    .profiles_dir
                    .join("fresh")
                    .join(sub)
                    .is_dir(),
                "{sub} must exist after the restore"
            );
        }
    }

    #[test]
    fn encrypted_round_trip_needs_password() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "beta", false);
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "enc.kbackup");
        let options = CreateOptions {
            encrypt: true,
            ..CreateOptions::all()
        };
        assert!(manager
            .create_workspace(&dest, &options, &[], None)
            .is_err());
        manager
            .create_workspace(&dest, &options, &[], Some("s3cret"))
            .unwrap();

        // Inspect + verify work without the password; restore refuses.
        assert!(manager.inspect(&dest).unwrap().encrypted);
        assert!(manager.verify(&dest).unwrap().valid);
        assert_eq!(
            manager
                .restore(&dest, &RestoreOptions::default(), None)
                .unwrap_err()
                .code,
            "BACKUP_PASSWORD_UNAVAILABLE"
        );
        assert_eq!(
            manager
                .restore(&dest, &RestoreOptions::default(), Some("wrong"))
                .unwrap_err()
                .code,
            "BACKUP_DECRYPT_FAILED"
        );
        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        let report = restorer
            .restore(&dest, &RestoreOptions::default(), Some("s3cret"))
            .unwrap();
        assert_eq!(report.restored_profiles, vec!["beta".to_string()]);
    }

    #[test]
    fn live_profiles_refuse_creation_and_destinations_inside_workspace_fail() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "live", false);
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "x.kbackup");
        let error = manager
            .create_workspace(&dest, &CreateOptions::all(), &["live".to_string()], None)
            .unwrap_err();
        assert_eq!(error.code, "PROFILE_ACTIVE");
        let inside = manager.storage.profiles_dir.join("evil.kbackup");
        let error = manager
            .create_workspace(&inside, &CreateOptions::all(), &[], None)
            .unwrap_err();
        assert_eq!(error.code, "BACKUP_DESTINATION_INVALID");
    }

    #[test]
    fn restore_conflicts_skip_by_default_and_replace_overwrites() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "same", false);
        seed_task(&storage, "task_a");
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "c.kbackup");
        manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();

        let (_tmp2, fresh) = test_storage();
        seed_profile(&fresh, "same", false);
        std::fs::write(
            fresh
                .profiles_dir
                .join("same")
                .join("metadata")
                .join("extra.txt"),
            b"live-marker",
        )
        .unwrap();
        let restorer = BackupManager::new(fresh);
        let report = restorer
            .restore(&dest, &RestoreOptions::default(), None)
            .unwrap();
        assert!(report.skipped_existing.iter().any(|s| s.contains("same")));
        // Live file untouched.
        assert!(restorer
            .storage
            .profiles_dir
            .join("same")
            .join("metadata")
            .join("extra.txt")
            .is_file());

        let replace = RestoreOptions {
            replace: true,
            ..Default::default()
        };
        let report = restorer.restore(&dest, &replace, None).unwrap();
        assert!(report.restored_profiles.contains(&"same".to_string()));
        assert!(!restorer
            .storage
            .profiles_dir
            .join("same")
            .join("metadata")
            .join("extra.txt")
            .exists());
    }

    #[test]
    fn selective_restore_and_rename() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "aaa", false);
        seed_profile(&storage, "bbb", false);
        seed_task(&storage, "task_a");
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "s.kbackup");
        manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();

        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        let options = RestoreOptions {
            only: vec![ItemRef::parse("profile:aaa").unwrap()],
            ..Default::default()
        };
        let report = restorer.restore(&dest, &options, None).unwrap();
        assert_eq!(report.restored_profiles, vec!["aaa".to_string()]);
        assert!(!restorer.storage.profiles_dir.join("bbb").exists());

        let renamed = RestoreOptions {
            only: vec![ItemRef::parse("profile:bbb").unwrap()],
            rename_profile_to: Some("Bee Copy".to_string()),
            ..Default::default()
        };
        let mut report = restorer.restore(&dest, &renamed, None).unwrap();
        assert_eq!(report.restored_profiles.len(), 1);
        let new_id = report.restored_profiles.remove(0);
        assert_ne!(new_id, "bbb");
        let metadata: serde_json::Value = serde_json::from_slice(
            &std::fs::read(
                restorer
                    .storage
                    .profiles_dir
                    .join(&new_id)
                    .join("metadata")
                    .join("profile.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(metadata["id"], new_id);
        assert_eq!(metadata["name"], "Bee Copy");
    }

    #[test]
    fn tampered_archive_fails_verification_and_never_touches_live_data() {
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "gamma", false);
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "t.kbackup");
        manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();

        // Corrupt a byte in the middle of the archive: the zip central
        // directory or a stored file breaks, so restore must refuse before
        // touching live data.
        let tampered = dest_outside(&manager.storage, "tampered.kbackup");
        let mut corrupted = std::fs::read(&dest).unwrap();
        let mid = corrupted.len() / 2;
        corrupted[mid] ^= 0xFF;
        std::fs::write(&tampered, &corrupted).unwrap();

        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        assert!(restorer.verify(&tampered).is_err() || !restorer.verify(&tampered).unwrap().valid);
        assert!(restorer
            .restore(&tampered, &RestoreOptions::default(), None)
            .is_err());
        assert!(!restorer.storage.profiles_dir.join("gamma").exists());
    }

    #[test]
    fn bom_prefixed_agent_round_trips() {
        // Regression: a UTF-8 BOM in agent.json (PowerShell/editor artifact)
        // made restore reject a healthy agent with "is invalid" while the
        // live app read it fine. Backup and restore must agree with the
        // live stores.
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "alpha", false);
        seed_agent(&storage, "agent_bom", true);
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "bom.kbackup");
        manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap();
        assert!(manager.verify(&dest).unwrap().valid);

        let (_tmp2, fresh) = test_storage();
        let restorer = BackupManager::new(fresh);
        let report = restorer
            .restore(&dest, &RestoreOptions::default(), None)
            .unwrap();
        assert_eq!(report.restored_agents, vec!["agent_bom".to_string()]);
    }

    #[test]
    fn damaged_definition_fails_backup_with_actionable_error() {
        // A genuinely torn definition must fail at backup time — naming the
        // item and the fix — instead of producing an archive that can never
        // restore.
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "alpha", false);
        let dir = storage.agents_dir.join("agent_torn");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("agent.json"), b"{torn").unwrap();
        let manager = BackupManager::new(storage);
        let dest = dest_outside(&manager.storage, "torn.kbackup");
        let error = manager
            .create_workspace(&dest, &CreateOptions::all(), &[], None)
            .unwrap_err();
        assert_eq!(error.code, "BACKUP_CORRUPTED");
        assert!(error.message.contains("agent_torn"), "{}", error.message);
        assert!(!dest.exists());
    }

    #[test]
    fn internal_staging_accepts_temp_dir_while_user_guard_holds() {
        // The cloud upload path stages its scratch `.kbackup` under the
        // storage temp dir: engine-internal staging must allow it, while the
        // user-facing guard still refuses workspace-internal destinations.
        let (_tmp, storage) = test_storage();
        seed_profile(&storage, "alpha", false);
        let manager = BackupManager::new(storage);
        let staged = manager.storage.temp_dir.join("upload-scratch.kbackup");
        assert!(
            manager
                .create_workspace(&staged, &CreateOptions::all(), &[], None)
                .unwrap_err()
                .code
                == "BACKUP_DESTINATION_INVALID"
        );
        manager
            .create_workspace_staging(&staged, &CreateOptions::all(), &[], None)
            .unwrap();
        assert!(staged.is_file());
    }

    #[test]
    fn selector_list_parsing() {
        let list = parse_selector_list(Some("profile:aaa, task:bbb config")).unwrap();
        assert_eq!(list.len(), 3);
        assert!(parse_selector_list(Some("profile:../x")).is_err());
        assert!(parse_selector_list(None).unwrap().is_empty());
    }
}
