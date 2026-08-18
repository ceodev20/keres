use crate::errors::{ErrorCategory, KeresError};

impl KeresError {
    pub fn runtime_not_found(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_NOT_FOUND",
            ErrorCategory::Runtime,
            format!("runtime {id} does not exist"),
        )
    }

    pub fn runtime_already_running(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_ALREADY_RUNNING",
            ErrorCategory::Runtime,
            format!("runtime {id} is already running"),
        )
    }

    pub fn runtime_not_ready(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_NOT_READY",
            ErrorCategory::Runtime,
            format!("runtime {id} is not ready"),
        )
    }

    #[allow(dead_code)]
    pub fn runtime_start_failed(
        id: impl std::fmt::Display,
        reason: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "RUNTIME_START_FAILED",
            ErrorCategory::Runtime,
            format!("runtime {id} failed to start: {reason}"),
        )
    }

    #[allow(dead_code)]
    pub fn runtime_stop_failed(id: impl std::fmt::Display, reason: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_STOP_FAILED",
            ErrorCategory::Runtime,
            format!("runtime {id} failed to stop: {reason}"),
        )
    }

    #[allow(dead_code)]
    pub fn runtime_crashed(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_CRASHED",
            ErrorCategory::Runtime,
            format!("runtime {id} has crashed"),
        )
    }

    /// Exercised by engine providers (Stage 4+); unused in release until then.
    #[allow(dead_code)]
    pub fn process_spawn_failed(
        context: impl Into<String>,
        source: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "PROCESS_SPAWN_FAILED",
            ErrorCategory::Process,
            format!("unable to spawn process: {source}"),
        )
        .with_context(context)
    }

    pub fn process_termination_failed(
        id: impl std::fmt::Display,
        source: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "PROCESS_TERMINATION_FAILED",
            ErrorCategory::Process,
            format!("unable to terminate process {id}: {source}"),
        )
    }

    pub fn state_transition_invalid(
        from: impl std::fmt::Display,
        to: impl std::fmt::Display,
    ) -> Self {
        Self::new(
            "STATE_TRANSITION_INVALID",
            ErrorCategory::Runtime,
            format!("invalid runtime state transition {from} -> {to}"),
        )
    }

    pub fn engine_provider_not_found(engine: impl std::fmt::Display) -> Self {
        Self::new(
            "ENGINE_PROVIDER_NOT_FOUND",
            ErrorCategory::Runtime,
            format!("no runtime provider available for engine {engine}"),
        )
    }

    #[allow(dead_code)]
    pub fn runtime_capability_unavailable(capability: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_CAPABILITY_UNAVAILABLE",
            ErrorCategory::Runtime,
            format!("capability {capability} is not available for this runtime"),
        )
    }

    pub fn runtime_endpoint_unavailable(id: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_ENDPOINT_UNAVAILABLE",
            ErrorCategory::Runtime,
            format!("runtime {id} has no endpoint available"),
        )
    }

    pub fn runtime_limit_reached(limit: impl std::fmt::Display) -> Self {
        Self::new(
            "RUNTIME_LIMIT_REACHED",
            ErrorCategory::Runtime,
            format!("runtime resource limit reached: {limit}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_errors_use_runtime_category() {
        let error = KeresError::runtime_not_found("rt_1");
        assert_eq!(error.category, ErrorCategory::Runtime);
        assert_eq!(error.code, "RUNTIME_NOT_FOUND");
    }

    #[test]
    fn process_errors_use_process_category() {
        let error = KeresError::process_spawn_failed("dummy", "not found");
        assert_eq!(error.category, ErrorCategory::Process);
        assert_eq!(error.code, "PROCESS_SPAWN_FAILED");
    }

    #[test]
    fn state_transition_error_is_recoverable() {
        let error = KeresError::state_transition_invalid("Running", "Created");
        assert_eq!(error.code, "STATE_TRANSITION_INVALID");
        assert!(error.to_dto().recoverable);
    }
}
