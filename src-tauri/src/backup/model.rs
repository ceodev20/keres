//! Backup manifest, options, and report models (Stage 30 / ADR-036).
//!
//! The manifest is the only plaintext JSON document at the archive root, even
//! for encrypted backups: it carries everything `verify`/`inspect` need
//! without the password (format, version, scopes, per-file hashes, KDF
//! parameters). File *contents* are what encryption protects.

use serde::{Deserialize, Serialize};

/// Archive marker checked before anything else is trusted.
pub const BACKUP_FORMAT: &str = "kbackup";
/// Only version this build reads and writes.
pub const BACKUP_VERSION: u32 = 1;
/// File extension for workspace backups (`.kprofile` stays single-profile).
pub const BACKUP_EXTENSION: &str = "kbackup";

/// What a workspace item is. Serialized lowercase for stable manifests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupItemKind {
    Profile,
    Agent,
    Task,
    Config,
    Enterprise,
}

impl BackupItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BackupItemKind::Profile => "profile",
            BackupItemKind::Agent => "agent",
            BackupItemKind::Task => "task",
            BackupItemKind::Config => "config",
            BackupItemKind::Enterprise => "enterprise",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.to_ascii_lowercase().as_str() {
            "profile" | "profiles" => Some(BackupItemKind::Profile),
            "agent" | "agents" => Some(BackupItemKind::Agent),
            "task" | "tasks" => Some(BackupItemKind::Task),
            "config" | "configuration" => Some(BackupItemKind::Config),
            "enterprise" | "org" | "policies" => Some(BackupItemKind::Enterprise),
            _ => None,
        }
    }
}

/// A `kind:id` selector (`config` and `enterprise` ignore the id part).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemRef {
    pub kind: BackupItemKind,
    pub id: String,
}

impl ItemRef {
    /// Parses `profile:<id>`, `agent:<id>`, `task:<id>`, bare kind names
    /// (`profiles`, `tasks`, … — kind-wide selection), `config`, or
    /// `enterprise`. Rejects path separators and dotted ids so selectors can
    /// never escape their scope during restore.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let (kind_text, id) = match text.split_once(':') {
            Some((kind, id)) => (kind, id.trim().to_string()),
            // Bare kind name: kind-wide selector (empty id).
            None => (text, String::new()),
        };
        if kind_text.is_empty() {
            return None;
        }
        let kind = BackupItemKind::parse(kind_text)?;
        if id.is_empty() {
            return Some(Self {
                kind,
                id: String::new(),
            });
        }
        match kind {
            BackupItemKind::Config | BackupItemKind::Enterprise => None,
            _ => {
                if id.contains(['/', '\\', '.']) {
                    return None;
                }
                Some(Self { kind, id })
            }
        }
    }
}

/// Which workspace scopes a backup was created with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupScope {
    pub profiles: Vec<String>,
    pub agents: bool,
    pub tasks: bool,
    pub config: bool,
    pub enterprise: bool,
    pub recordings: bool,
}

/// One archived file: integrity anchor for `verify` and restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    /// Forward-slash archive path, e.g. `workspace/profiles/abc/metadata/profile.json`.
    pub path: String,
    /// SHA-256 hex of the stored (ciphertext when encrypted) bytes.
    pub sha256: String,
    /// Plaintext size; used for pre-extraction safety limits.
    pub plain_size: u64,
    /// Present only for encrypted backups: unique 96-bit nonce (base64).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce_b64: Option<String>,
}

/// KDF parameters for encrypted backups (Argon2id, vault-grade cost).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KdfParams {
    pub algorithm: String,
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt_b64: String,
}

/// Root `manifest.json` of every `.kbackup` archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupManifest {
    pub format: String,
    pub version: u32,
    pub backup_id: String,
    pub exported_at_ms: u64,
    pub app_version: String,
    pub encrypted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<KdfParams>,
    pub scope: BackupScope,
    pub files: Vec<FileEntry>,
    /// Credential references swept up by reference only (never secrets):
    /// e.g. `profile:<id>:proxy-credential`. Restoring on any machine
    /// requires re-entering these.
    #[serde(default)]
    pub keyring_refs: Vec<String>,
    /// Archive-relative paths skipped during collection (cache, locks,
    /// logs) so restores can explain size differences honestly.
    #[serde(default)]
    pub skipped: Vec<String>,
}

/// Creation options. `profile_ids = None` means all profiles.
#[derive(Debug, Clone, Default)]
pub struct CreateOptions {
    pub profile_ids: Option<Vec<String>>,
    pub include_agents: bool,
    pub include_tasks: bool,
    pub include_config: bool,
    pub include_enterprise: bool,
    pub include_recordings: bool,
    pub encrypt: bool,
}

impl CreateOptions {
    /// Everything, unencrypted: the "Back up my workspace" default the UI
    /// and CLI offer before progressive disclosure narrows it.
    #[allow(dead_code)]
    pub fn all() -> Self {
        Self {
            profile_ids: None,
            include_agents: true,
            include_tasks: true,
            include_config: true,
            include_enterprise: true,
            include_recordings: false,
            encrypt: false,
        }
    }

    pub fn validate(&self) -> Result<(), crate::errors::KeresError> {
        if self.profile_ids.as_ref().is_some_and(Vec::is_empty) {
            return Err(crate::errors::KeresError::backup_empty_selection());
        }
        if self.profile_ids.is_none()
            && !self.include_agents
            && !self.include_tasks
            && !self.include_config
            && !self.include_enterprise
            && !self.include_recordings
        {
            return Err(crate::errors::KeresError::backup_empty_selection());
        }
        Ok(())
    }
}

/// Restore options. `only`/`exclude` use [`ItemRef`] selectors;
/// empty `only` means everything in the archive.
#[derive(Debug, Clone, Default)]
pub struct RestoreOptions {
    pub only: Vec<ItemRef>,
    pub exclude: Vec<ItemRef>,
    /// Overwrite conflicting live items (confirm-guarded in CLI/IPC).
    /// Replaced items get a restore-point copy first; failures roll back.
    pub replace: bool,
    /// Rename a single restored profile (`--as`): the archive profile id is
    /// remapped to a fresh id with the requested display name.
    pub rename_profile_to: Option<String>,
}

impl RestoreOptions {
    /// True when the item survives the only/exclude filter.
    pub fn keeps(&self, kind: BackupItemKind, id: &str) -> bool {
        if self
            .exclude
            .iter()
            .any(|sel| sel.kind == kind && (sel.id.is_empty() || sel.id == id))
        {
            return false;
        }
        if self.only.is_empty() {
            return true;
        }
        self.only
            .iter()
            .any(|sel| sel.kind == kind && (sel.id.is_empty() || sel.id == id))
    }
}

/// Human-readable pre-restore report (no password needed).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectReport {
    pub backup_id: String,
    pub exported_at_ms: u64,
    pub app_version: String,
    pub encrypted: bool,
    pub profiles: Vec<String>,
    pub agents: bool,
    pub tasks: bool,
    pub config: bool,
    pub enterprise: bool,
    pub recordings: bool,
    pub file_count: usize,
    pub total_plain_bytes: u64,
    pub keyring_refs: Vec<String>,
    pub warnings: Vec<String>,
}

/// Integrity verification outcome.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub backup_id: String,
    pub valid: bool,
    pub file_count: usize,
    pub checked_files: usize,
    pub failures: Vec<String>,
}

/// Post-restore outcome. `needs_reauth` names credential references that
/// travel by reference only and must be re-entered on this machine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub restored_profiles: Vec<String>,
    pub restored_agents: Vec<String>,
    pub restored_tasks: Vec<String>,
    pub restored_config: bool,
    pub restored_enterprise: bool,
    pub skipped_existing: Vec<String>,
    pub needs_reauth: Vec<String>,
}

/// Append-only local history record (`<data>/backups/history.json`).
/// Metadata only — never contents, never secrets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupHistoryEntry {
    pub backup_id: String,
    pub created_at_ms: u64,
    pub app_version: String,
    pub encrypted: bool,
    pub profiles: usize,
    pub files: usize,
    pub total_plain_bytes: u64,
    pub archive_bytes: u64,
    pub archive_sha256: String,
    pub destination: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_ref_parsing_rejects_traversal() {
        assert!(ItemRef::parse("profile:../x").is_none());
        assert!(ItemRef::parse("profile:a/b").is_none());
        assert!(ItemRef::parse("profile:a.b").is_none());
        assert!(ItemRef::parse("config:x").is_none());
        assert!(ItemRef::parse(":aaa").is_none());
        assert!(ItemRef::parse("").is_none());
        let parsed = ItemRef::parse("profile:abc123").unwrap();
        assert_eq!(parsed.kind, BackupItemKind::Profile);
        assert_eq!(parsed.id, "abc123");
        // Bare kinds (and trailing-colon forms) select kind-wide.
        assert!(ItemRef::parse("config").is_some());
        assert!(ItemRef::parse("TASKS").is_some());
        assert_eq!(ItemRef::parse("profile:").unwrap().id, "");
    }

    #[test]
    fn restore_filter_semantics() {
        let only = RestoreOptions {
            only: vec![ItemRef::parse("profile:aaa").unwrap()],
            ..Default::default()
        };
        assert!(only.keeps(BackupItemKind::Profile, "aaa"));
        assert!(!only.keeps(BackupItemKind::Profile, "bbb"));
        assert!(!only.keeps(BackupItemKind::Agent, "aaa"));
        let excluded = RestoreOptions {
            exclude: vec![ItemRef::parse("tasks").unwrap()],
            ..Default::default()
        };
        assert!(!excluded.keeps(BackupItemKind::Task, "anything"));
        assert!(excluded.keeps(BackupItemKind::Agent, "anything"));
    }

    #[test]
    fn empty_selection_is_rejected() {
        assert!(CreateOptions::default().validate().is_err());
        assert!(CreateOptions::all().validate().is_ok());
    }
}
