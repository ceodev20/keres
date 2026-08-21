//! Structured errors for the session layer (Stage 9).
//!
//! Session failures are recoverable: a session that fails must never crash
//! Keres or its runtime. Errors carry stable codes and the `Session` category
//! so the frontend can map them to clear messages without engine internals.

use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    pub fn session_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_NOT_FOUND",
            ErrorCategory::Session,
            format!("session {id} does not exist"),
        )
    }

    pub fn session_not_ready(id: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_NOT_READY",
            ErrorCategory::Session,
            format!("session {id} is not ready for this operation"),
        )
    }

    pub fn session_already_closed(id: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_ALREADY_CLOSED",
            ErrorCategory::Session,
            format!("session {id} is already closed"),
        )
    }

    pub fn session_start_failed(reason: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_START_FAILED",
            ErrorCategory::Session,
            format!("the browser session could not be started: {reason}"),
        )
    }

    pub fn session_interrupted(id: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_INTERRUPTED",
            ErrorCategory::Session,
            format!("session {id} was interrupted by a runtime failure"),
        )
    }

    /// Forward contract for session recovery (Stage 9 recovery boundaries);
    /// sessions tied to a crashed runtime are not auto-restored in this stage.
    #[allow(dead_code)]
    pub fn session_recovery_failed(
        id: impl std::fmt::Display,
        reason: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "SESSION_RECOVERY_FAILED",
            ErrorCategory::Session,
            format!("session {id} could not be recovered: {reason}"),
        )
    }

    pub fn session_permission_denied(
        owner: impl std::fmt::Display,
        operation: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "SESSION_PERMISSION_DENIED",
            ErrorCategory::Session,
            format!("the {owner} owner is not allowed to {operation}"),
        )
    }

    pub fn session_limit_reached(limit: usize) -> Self {
        Self::new(
            "SESSION_LIMIT_REACHED",
            ErrorCategory::Session,
            format!("the session limit of {limit} was reached"),
        )
    }

    /// A second session was requested for a runtime that already owns one.
    /// BiDi binds a session to its WebSocket; Keres enforces one active session
    /// per runtime in Stage 9 (multiple sessions per runtime arrive with
    /// Playwright-style contexts, Stage 12).
    pub fn session_already_exists(runtime_id: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_ALREADY_EXISTS",
            ErrorCategory::Session,
            format!("runtime {runtime_id} already has an active session"),
        )
    }

    pub fn runtime_unavailable(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_UNAVAILABLE",
            ErrorCategory::Session,
            format!("runtime {id} is not available for a session"),
        )
    }

    /// Forward contract for operation timeouts; the session layer enforces
    /// protocol-level timeouts through the adapter clients.
    #[allow(dead_code)]
    pub fn session_timeout(operation: impl std::fmt::Display) -> Self {
        Self::new(
            "SESSION_TIMEOUT",
            ErrorCategory::Session,
            format!("the session operation {operation} timed out"),
        )
    }

    pub fn page_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PAGE_NOT_FOUND",
            ErrorCategory::Session,
            format!("page {id} does not exist"),
        )
    }

    /// Forward contract: a page reference that belongs to a different session.
    #[allow(dead_code)]
    pub fn page_not_owned(
        session_id: impl std::fmt::Display,
        page_id: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "PAGE_NOT_OWNED",
            ErrorCategory::Session,
            format!("page {page_id} does not belong to session {session_id}"),
        )
    }

    /// Forward contract for operations on an already-closed page.
    #[allow(dead_code)]
    pub fn page_closed(id: impl std::fmt::Display) -> Self {
        Self::new(
            "PAGE_CLOSED",
            ErrorCategory::Session,
            format!("page {id} is already closed"),
        )
    }

    /// Forward contract for engine capability limits (full automation, Stage 10).
    #[allow(dead_code)]
    pub fn capability_unsupported(
        capability: impl std::fmt::Display,
        engine: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "CAPABILITY_UNSUPPORTED",
            ErrorCategory::Session,
            format!("the {engine} engine does not support {capability}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_errors_use_session_category() {
        let error = KeresError::session_not_found("s_1");
        assert_eq!(error.category, ErrorCategory::Session);
        assert_eq!(error.code, "SESSION_NOT_FOUND");
        assert!(error.to_dto().recoverable);
    }

    #[test]
    fn session_error_codes_are_stable() {
        assert_eq!(
            KeresError::session_not_ready("s_1").code,
            "SESSION_NOT_READY"
        );
        assert_eq!(
            KeresError::session_already_closed("s_1").code,
            "SESSION_ALREADY_CLOSED"
        );
        assert_eq!(
            KeresError::session_start_failed("denied").code,
            "SESSION_START_FAILED"
        );
        assert_eq!(
            KeresError::session_interrupted("s_1").code,
            "SESSION_INTERRUPTED"
        );
        assert_eq!(
            KeresError::session_recovery_failed("s_1", "boom").code,
            "SESSION_RECOVERY_FAILED"
        );
        assert_eq!(
            KeresError::session_permission_denied("agent", "close").code,
            "SESSION_PERMISSION_DENIED"
        );
        assert_eq!(
            KeresError::session_limit_reached(8).code,
            "SESSION_LIMIT_REACHED"
        );
        assert_eq!(
            KeresError::session_already_exists("rt_1").code,
            "SESSION_ALREADY_EXISTS"
        );
        assert_eq!(
            KeresError::runtime_unavailable("rt_1").code,
            "RUNTIME_UNAVAILABLE"
        );
        assert_eq!(
            KeresError::session_timeout("navigate").code,
            "SESSION_TIMEOUT"
        );
        assert_eq!(KeresError::page_not_found("page_1").code, "PAGE_NOT_FOUND");
        assert_eq!(
            KeresError::page_not_owned("s_1", "page_1").code,
            "PAGE_NOT_OWNED"
        );
        assert_eq!(KeresError::page_closed("page_1").code, "PAGE_CLOSED");
        assert_eq!(
            KeresError::capability_unsupported("cookies", "gecko").code,
            "CAPABILITY_UNSUPPORTED"
        );
    }

    #[test]
    fn page_ownership_error_carries_context() {
        let error = KeresError::page_not_owned("s_1", "page_1");
        assert!(error.message.contains("s_1"));
        assert!(error.message.contains("page_1"));
    }
}
