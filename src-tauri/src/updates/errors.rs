//! Structured errors for the updates layer (Stage 17).
//!
//! Update failures must be honest and user-presentable: a failed check or a
//! signature refusal is surfaced, never papered over with a silent fallback
//! (AGENTS.md §48). Messages never include feed URLs with credentials (feeds
//! are unauthenticated by design) and never include artifact contents.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    /// Automatic updates are turned off in Settings (or no feed is available).
    /// This is a user choice, not a malfunction.
    pub fn update_not_configured() -> Self {
        Self::new(
            "UPDATE_NOT_CONFIGURED",
            ErrorCategory::Updates,
            "automatic updates are turned off; enable them in Settings → Updates to check for new versions",
        )
    }

    /// The feed could not be fetched (network, DNS, timeout, HTTP status).
    pub fn update_check_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "UPDATE_CHECK_FAILED",
            ErrorCategory::Updates,
            format!("the update feed could not be reached: {reason}"),
        )
    }

    /// The feed endpoint answered with an HTTP error status. Kept distinct
    /// from transport failures so the manager can tell "no feed published
    /// here" (404 on the built-in mirror) apart from "you appear offline".
    pub fn update_check_http(status: u16) -> Self {
        Self::new(
            "UPDATE_CHECK_HTTP",
            ErrorCategory::Updates,
            format!("the update feed request failed: HTTP {status}"),
        )
    }

    /// The built-in releases mirror holds no feed (public distribution is
    /// disabled — see RELEASE.md §3). This is expected on pre-release builds,
    /// not a malfunction and not a network problem on the user's side.
    pub fn update_feed_unpublished() -> Self {
        Self::new(
            "UPDATE_FEED_UNPUBLISHED",
            ErrorCategory::Updates,
            "no update feed is published yet — you are running a pre-release build, which is up to date by definition. Keres will pick up releases automatically once publishing resumes; a custom feed can be set under Settings → Updates → Advanced",
        )
    }

    /// The feed was fetched but is not a valid update manifest.
    pub fn update_feed_invalid(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "UPDATE_FEED_INVALID",
            ErrorCategory::Updates,
            format!("the update feed is not valid: {reason}"),
        )
    }

    /// A download (feed already validated) failed mid-transfer.
    pub fn update_download_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "UPDATE_DOWNLOAD_FAILED",
            ErrorCategory::Updates,
            format!("the update artifact could not be downloaded: {reason}"),
        )
    }

    /// The minisign signature over the downloaded artifact did not verify
    /// against the committed public key. The artifact is never installed.
    pub fn update_signature_invalid() -> Self {
        Self::new(
            "UPDATE_SIGNATURE_INVALID",
            ErrorCategory::Updates,
            "the update artifact signature does not verify against Keres' release key; the download was discarded",
        )
    }

    /// The artifact exceeded the hard size cap. Treated as hostile input,
    /// not a soft limit.
    pub fn update_artifact_too_large(limit_bytes: u64) -> Self {
        Self::new(
            "UPDATE_ARTIFACT_TOO_LARGE",
            ErrorCategory::Updates,
            format!(
                "the update artifact exceeds the {} MiB safety cap",
                limit_bytes / 1024 / 1024
            ),
        )
    }

    /// Staging or launching the installer failed.
    pub fn update_install_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "UPDATE_INSTALL_FAILED",
            ErrorCategory::Updates,
            format!("the update could not be staged for installation: {reason}"),
        )
    }

    /// An install was requested but there is nothing verified to install.
    pub fn update_nothing_staged() -> Self {
        Self::new(
            "UPDATE_NOTHING_STAGED",
            ErrorCategory::Updates,
            "there is no checked update to install; run an update check first",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_errors_use_updates_category() {
        let error = KeresError::update_signature_invalid();
        assert_eq!(error.category, ErrorCategory::Updates);
        assert_eq!(error.code, "UPDATE_SIGNATURE_INVALID");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn update_error_codes_are_stable() {
        assert_eq!(
            KeresError::update_not_configured().code,
            "UPDATE_NOT_CONFIGURED"
        );
        assert_eq!(
            KeresError::update_check_failed("timeout").code,
            "UPDATE_CHECK_FAILED"
        );
        assert_eq!(KeresError::update_check_http(404).code, "UPDATE_CHECK_HTTP");
        assert_eq!(
            KeresError::update_feed_unpublished().code,
            "UPDATE_FEED_UNPUBLISHED"
        );
        assert_eq!(
            KeresError::update_feed_invalid("bad json").code,
            "UPDATE_FEED_INVALID"
        );
        assert_eq!(
            KeresError::update_download_failed("reset").code,
            "UPDATE_DOWNLOAD_FAILED"
        );
        assert_eq!(
            KeresError::update_artifact_too_large(512 * 1024 * 1024).code,
            "UPDATE_ARTIFACT_TOO_LARGE"
        );
        assert_eq!(
            KeresError::update_install_failed("disk full").code,
            "UPDATE_INSTALL_FAILED"
        );
        assert_eq!(
            KeresError::update_nothing_staged().code,
            "UPDATE_NOTHING_STAGED"
        );
    }
}
