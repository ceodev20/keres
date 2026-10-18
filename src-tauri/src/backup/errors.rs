//! Structured errors for workspace backups (Stage 30 / ADR-036).
//!
//! Backup failures are recoverable and carry the `Storage` category. Messages
//! are deliberately coarse: decrypt failures never distinguish a wrong
//! password from tampering, and no message ever contains file contents,
//! passwords, or credential material.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// The backup file is missing, unreadable, or not a Keres backup.
    pub fn backup_not_found(what: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_NOT_FOUND",
            ErrorCategory::Storage,
            format!("backup {what} could not be found or read"),
        )
    }

    /// Integrity, schema, or structural validation failed. Live workspace data
    /// is always left untouched — the failure happens before activation.
    pub fn backup_corrupted(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_CORRUPTED",
            ErrorCategory::Storage,
            format!("the backup is corrupt or invalid: {reason}"),
        )
    }

    /// The backup was written by a newer Keres that this build cannot read.
    pub fn backup_version_unsupported(version: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_VERSION_UNSUPPORTED",
            ErrorCategory::Storage,
            format!("backup version {version} is not supported by this Keres version"),
        )
    }

    /// The destination cannot be used (not writable, inside the live
    /// workspace, or otherwise unsafe).
    pub fn backup_destination_invalid(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_DESTINATION_INVALID",
            ErrorCategory::Storage,
            format!("the backup destination cannot be used: {reason}"),
        )
    }

    /// A restore target already exists and neither `--replace` nor `--as`
    /// resolved the conflict. The Stage 30 engine skips by default (reported
    /// in `skipped_existing`); this code is the typed contract for callers
    /// that treat conflicts as hard failures.
    #[allow(dead_code)]
    pub fn backup_conflict(what: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_CONFLICT",
            ErrorCategory::Storage,
            format!("restore conflict: {what}"),
        )
    }

    /// The workspace selection exceeds the archive safety limits.
    pub fn backup_too_large(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "BACKUP_TOO_LARGE",
            ErrorCategory::Storage,
            format!("the backup exceeds the safety limits: {detail}"),
        )
    }

    /// Wrong password OR modified backup (indistinguishable by design).
    pub fn backup_decrypt_failed() -> Self {
        Self::new(
            "BACKUP_DECRYPT_FAILED",
            ErrorCategory::Storage,
            "the backup password is incorrect or the backup was modified",
        )
    }

    /// An encrypted backup needs a password and none could be obtained.
    pub fn backup_password_unavailable() -> Self {
        Self::new(
            "BACKUP_PASSWORD_UNAVAILABLE",
            ErrorCategory::Storage,
            "this backup is encrypted (type the password at the prompt or set KERES_BACKUP_PASSWORD)",
        )
    }

    /// A restored item failed structural validation after extraction. The
    /// offending item is removed again; the pre-existing workspace is
    /// preserved.
    pub fn restore_validation_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "RESTORE_VALIDATION_FAILED",
            ErrorCategory::Storage,
            format!("a restored item failed validation: {reason}"),
        )
    }

    /// Nothing in the workspace matched the requested backup selection.
    pub fn backup_empty_selection() -> Self {
        Self::new(
            "BACKUP_EMPTY_SELECTION",
            ErrorCategory::Storage,
            "nothing matched the requested backup selection",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_errors_use_storage_category() {
        for error in [
            KeresError::backup_not_found("x"),
            KeresError::backup_corrupted("x"),
            KeresError::backup_version_unsupported(99),
            KeresError::backup_destination_invalid("x"),
            KeresError::backup_conflict("x"),
            KeresError::backup_too_large("x"),
            KeresError::backup_decrypt_failed(),
            KeresError::backup_password_unavailable(),
            KeresError::restore_validation_failed("x"),
            KeresError::backup_empty_selection(),
        ] {
            assert_eq!(error.category, ErrorCategory::Storage);
            assert!(error.to_dto().recoverable);
            for needle in ["cookie", "password=", "token", "secret="] {
                assert!(
                    !error.message.to_lowercase().contains(needle),
                    "message leaks: {}",
                    error.message
                );
            }
        }
    }
}
