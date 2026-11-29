//! Workspace backup & restore (Stage 30 / ADR-036).
//!
//! A `.kbackup` file preserves a recoverable snapshot of the user's Keres
//! workspace — profiles, agents, tasks (with schedules), configuration, and
//! enterprise policy documents — in a single user-owned archive. Keres never
//! uploads it anywhere and the backend never sees it (local-first,
//! AGENTS.md §7; STAGES.md data-ownership model).
//!
//! Design notes:
//!
//! - Filesystem-level core: the manager copies directory trees through an
//!   allowlist/denylist filter, so create/verify/restore work identically for
//!   the Desktop (IPC), the headless CLI, and unit tests. Manager-level
//!   validation (e.g. `profiles.get`) stays with the callers, mirroring the
//!   existing `.kprofile` split between `BackupManager` and CLI executors.
//! - Secrets never enter the archive: profile JSON carries only
//!   `credentialId` references, provider/connector keys live in the OS
//!   keyring, and restore reports what needs re-authentication.
//! - Optional password encryption reuses the vault KDF/cipher construction
//!   (Argon2id → AES-256-GCM) per file, so memory stays bounded to one file
//!   at a time and `verify` works without the password.
//! - Backup is not sync: this module keeps devices aligned with no one; it
//!   preserves recoverable historical state (STAGES.md Stage 30 boundary).

pub mod crypto;
pub mod errors;
pub mod manager;
pub mod model;
pub mod password;
pub mod single;

pub use manager::{ensure_extension, parse_selector_list, BackupManager, FREE_BACKUP_LIMIT};
pub use model::{
    BackupHistoryEntry, CreateOptions, InspectReport, RestoreOptions, RestoreReport, VerifyReport,
    BACKUP_FORMAT,
};
pub use single::{
    peek_archive, restore_single_profile, BackupPeek, SingleRestoreReport, KPROFILE_FORMAT,
};
