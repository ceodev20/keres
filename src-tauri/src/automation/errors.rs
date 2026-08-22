//! Structured errors for the automation layer (Stage 10).
//!
//! Automation failures are recoverable and carry stable codes under the
//! `Automation` category so consumers (desktop UX, MCP, agents) can map them
//! without engine knowledge. Protocol-level errors from CDP/BiDi are wrapped
//! with operation context; engine capabilities that are absent produce
//! `CAPABILITY_UNSUPPORTED` rather than a silent fallback.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    pub fn invalid_url(url: impl std::fmt::Display) -> Self {
        Self::new(
            "INVALID_URL",
            ErrorCategory::Automation,
            format!("the URL is not valid or not allowed: {url}"),
        )
    }

    pub fn navigation_failed(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "NAVIGATION_FAILED",
            ErrorCategory::Automation,
            format!("navigation failed: {detail}"),
        )
    }

    pub fn navigation_timeout(url: impl std::fmt::Display) -> Self {
        Self::new(
            "NAVIGATION_TIMEOUT",
            ErrorCategory::Automation,
            format!("navigation to {url} timed out"),
        )
    }

    pub fn element_not_found(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "ELEMENT_NOT_FOUND",
            ErrorCategory::Automation,
            format!("no matching element was found: {detail}"),
        )
    }

    pub fn element_not_interactable(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "ELEMENT_NOT_INTERACTABLE",
            ErrorCategory::Automation,
            format!("the element is not interactable: {detail}"),
        )
    }

    pub fn element_stale(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "ELEMENT_STALE",
            ErrorCategory::Automation,
            format!("the element reference is stale: {detail}"),
        )
    }

    pub fn invalid_locator(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "INVALID_LOCATOR",
            ErrorCategory::Automation,
            format!("the locator is not valid: {detail}"),
        )
    }

    pub fn action_timeout(operation: impl std::fmt::Display) -> Self {
        Self::new(
            "ACTION_TIMEOUT",
            ErrorCategory::Automation,
            format!("the automation operation {operation} timed out"),
        )
    }

    pub fn action_cancelled(operation: impl std::fmt::Display) -> Self {
        Self::new(
            "ACTION_CANCELLED",
            ErrorCategory::Automation,
            format!("the automation operation {operation} was cancelled"),
        )
    }

    pub fn action_not_found(action_id: impl std::fmt::Display) -> Self {
        Self::new(
            "ACTION_NOT_FOUND",
            ErrorCategory::Automation,
            format!("no running automation action {action_id} exists"),
        )
    }

    pub fn script_error(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "SCRIPT_ERROR",
            ErrorCategory::Automation,
            format!("the script failed to evaluate: {detail}"),
        )
    }

    /// Forward contract: evaluation timeout surfaced through the manager's
    /// script path.
    #[allow(dead_code)]
    pub fn script_timeout() -> Self {
        Self::new(
            "SCRIPT_TIMEOUT",
            ErrorCategory::Automation,
            "the script evaluation timed out",
        )
    }

    #[allow(dead_code)]
    pub fn frame_not_found(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "FRAME_NOT_FOUND",
            ErrorCategory::Automation,
            format!("the requested frame does not exist: {detail}"),
        )
    }

    #[allow(dead_code)]
    pub fn dialog_unavailable(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "DIALOG_UNAVAILABLE",
            ErrorCategory::Automation,
            format!("no browser dialog is available: {detail}"),
        )
    }

    #[allow(dead_code)]
    pub fn download_failed(detail: impl std::fmt::Display) -> Self {
        Self::new(
            "DOWNLOAD_FAILED",
            ErrorCategory::Automation,
            format!("the download could not be observed: {detail}"),
        )
    }

    pub fn automation_permission_denied(
        owner: impl std::fmt::Display,
        operation: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "AUTOMATION_PERMISSION_DENIED",
            ErrorCategory::Automation,
            format!("the {owner} owner is not allowed to {operation}"),
        )
    }

    pub fn batch_failed(completed: usize, detail: impl std::fmt::Display) -> Self {
        Self::new(
            "BATCH_PARTIAL_FAILURE",
            ErrorCategory::Automation,
            format!("{completed} actions completed before the batch failed: {detail}"),
        )
    }

    /// A requested automation feature is not supported by the engine's
    /// protocol. Deliberately an explicit error: never a silent fallback to
    /// different behavior (AGENTS.md §41/§48, ADR-007).
    pub fn automation_capability_unsupported(
        engine: impl std::fmt::Display,
        capability: impl std::fmt::Display,
        note: Option<&str>,
    ) -> Self {
        let message = match note {
            Some(note) => format!("the {engine} engine does not support {capability}: {note}"),
            None => format!("the {engine} engine does not support {capability}"),
        };
        Self::new("CAPABILITY_UNSUPPORTED", ErrorCategory::Automation, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automation_errors_use_automation_category() {
        let error = KeresError::element_not_found("#missing");
        assert_eq!(error.category, ErrorCategory::Automation);
        assert_eq!(error.code, "ELEMENT_NOT_FOUND");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn automation_error_codes_are_stable() {
        assert_eq!(
            KeresError::invalid_url("javascript:alert(1)").code,
            "INVALID_URL"
        );
        assert_eq!(
            KeresError::navigation_failed("boom").code,
            "NAVIGATION_FAILED"
        );
        assert_eq!(
            KeresError::navigation_timeout("https://x").code,
            "NAVIGATION_TIMEOUT"
        );
        assert_eq!(KeresError::element_not_found("x").code, "ELEMENT_NOT_FOUND");
        assert_eq!(
            KeresError::element_not_interactable("x").code,
            "ELEMENT_NOT_INTERACTABLE"
        );
        assert_eq!(KeresError::element_stale("x").code, "ELEMENT_STALE");
        assert_eq!(KeresError::invalid_locator("x").code, "INVALID_LOCATOR");
        assert_eq!(KeresError::action_timeout("click").code, "ACTION_TIMEOUT");
        assert_eq!(
            KeresError::action_cancelled("click").code,
            "ACTION_CANCELLED"
        );
        assert_eq!(
            KeresError::action_not_found("action_1").code,
            "ACTION_NOT_FOUND"
        );
        assert_eq!(KeresError::script_error("syntax").code, "SCRIPT_ERROR");
        assert_eq!(KeresError::script_timeout().code, "SCRIPT_TIMEOUT");
        assert_eq!(KeresError::frame_not_found("f").code, "FRAME_NOT_FOUND");
        assert_eq!(
            KeresError::dialog_unavailable("none").code,
            "DIALOG_UNAVAILABLE"
        );
        assert_eq!(
            KeresError::download_failed("timeout").code,
            "DOWNLOAD_FAILED"
        );
        assert_eq!(
            KeresError::automation_permission_denied("agent", "click").code,
            "AUTOMATION_PERMISSION_DENIED"
        );
        assert_eq!(
            KeresError::batch_failed(2, "boom").code,
            "BATCH_PARTIAL_FAILURE"
        );
        assert_eq!(
            KeresError::automation_capability_unsupported("gecko", "network", None).code,
            "CAPABILITY_UNSUPPORTED"
        );
        assert_eq!(
            KeresError::automation_capability_unsupported(
                "camoufox",
                "interception",
                Some("deferred")
            )
            .category,
            ErrorCategory::Automation
        );
    }
}
