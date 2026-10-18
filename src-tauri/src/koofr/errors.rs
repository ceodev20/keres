//! Structured errors for Koofr backup sync.
//!
//! Failures are recoverable. Auth problems use the `Security` category (like
//! the Keres account errors); connectivity/transfer problems use `Network`.
//! Messages never contain emails, passwords, tokens, or file contents —
//! and the app password is explicitly distinguished from the login password
//! because mixing those up is the most common support issue.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// No Koofr account is connected on this machine.
    pub fn koofr_not_connected() -> Self {
        Self::new(
            "KOOFR_NOT_CONNECTED",
            ErrorCategory::Security,
            "no Koofr account is connected; connect one under Settings → Backup sync to use Koofr storage",
        )
    }

    /// The email or app password was rejected (401/403/404 on the WebDAV
    /// root). Points at the fix: app passwords are generated in the Koofr
    /// web app and are not the login password.
    pub fn koofr_auth_failed() -> Self {
        Self::new(
            "KOOFR_AUTH_FAILED",
            ErrorCategory::Security,
            "Koofr rejected the credentials — check the email address and generate a fresh app password in the Koofr web app (it is not your Koofr login password)",
        )
    }

    /// The account details themselves are malformed (bad email, empty
    /// password). Never echoes the offending values.
    pub fn koofr_invalid_account() -> Self {
        Self::new(
            "KOOFR_INVALID_ACCOUNT",
            ErrorCategory::Security,
            "the Koofr account details are not valid — use your Koofr email address and a non-empty app password",
        )
    }

    /// Transport-level failure (DNS, TLS, timeout, unreachable host).
    pub fn koofr_connection_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "KOOFR_CONNECTION_FAILED",
            ErrorCategory::Network,
            format!("Koofr could not be reached: {reason}"),
        )
    }

    /// A transfer failed mid-flight (PUT/GET/PROPFIND/MKCOL refused or
    /// unreadable for non-auth reasons).
    pub fn koofr_transfer_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "KOOFR_TRANSFER_FAILED",
            ErrorCategory::Network,
            format!("the Koofr transfer failed: {reason}"),
        )
    }

    /// The named remote file does not exist. The name is echoed back (it is
    /// a Keres-generated backup id, never user secrets).
    pub fn koofr_file_not_found(name: impl std::fmt::Display) -> Self {
        Self::new(
            "KOOFR_FILE_NOT_FOUND",
            ErrorCategory::Network,
            format!("{name} does not exist in Koofr storage"),
        )
    }

    /// The file exceeds the transfer safety cap.
    pub fn koofr_too_large(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "KOOFR_TOO_LARGE",
            ErrorCategory::Network,
            format!("the file exceeds the Koofr transfer limits: {detail}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn koofr_errors_use_expected_categories() {
        assert_eq!(
            KeresError::koofr_not_connected().category,
            ErrorCategory::Security
        );
        assert_eq!(
            KeresError::koofr_auth_failed().category,
            ErrorCategory::Security
        );
        assert_eq!(
            KeresError::koofr_connection_failed("x").category,
            ErrorCategory::Network
        );
        assert_eq!(
            KeresError::koofr_transfer_failed("x").category,
            ErrorCategory::Network
        );
        assert_eq!(
            KeresError::koofr_file_not_found("bk_1.kbackup").category,
            ErrorCategory::Network
        );
        for error in [
            KeresError::koofr_not_connected(),
            KeresError::koofr_auth_failed(),
            KeresError::koofr_invalid_account(),
            KeresError::koofr_connection_failed("timeout"),
            KeresError::koofr_transfer_failed("reset"),
        ] {
            assert!(error.to_dto().recoverable);
            for needle in ["password=", "token", "secret="] {
                assert!(
                    !error.message.to_lowercase().contains(needle),
                    "message leaks: {}",
                    error.message
                );
            }
        }
    }

    #[test]
    fn koofr_error_codes_are_stable() {
        assert_eq!(
            KeresError::koofr_not_connected().code,
            "KOOFR_NOT_CONNECTED"
        );
        assert_eq!(KeresError::koofr_auth_failed().code, "KOOFR_AUTH_FAILED");
        assert_eq!(
            KeresError::koofr_invalid_account().code,
            "KOOFR_INVALID_ACCOUNT"
        );
        assert_eq!(
            KeresError::koofr_connection_failed("x").code,
            "KOOFR_CONNECTION_FAILED"
        );
        assert_eq!(
            KeresError::koofr_transfer_failed("x").code,
            "KOOFR_TRANSFER_FAILED"
        );
        assert_eq!(
            KeresError::koofr_file_not_found("x").code,
            "KOOFR_FILE_NOT_FOUND"
        );
        assert_eq!(KeresError::koofr_too_large("x").code, "KOOFR_TOO_LARGE");
    }
}
