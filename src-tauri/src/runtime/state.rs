use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

/// Explicit runtime lifecycle states. Failure states are first-class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RuntimeState {
    Created,
    Starting,
    Running,
    Stopping,
    Stopped,
    Failed,
    Crashed,
}

impl std::fmt::Display for RuntimeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            serde_json::to_string(self).unwrap_or_else(|_| "UNKNOWN".to_string())
        )
    }
}

/// Valid transitions for the runtime state machine.
///
/// ```text
/// Created ──► Starting ──► Running ──► Stopping ──► Stopped
///                 │            │
///                 ▼            ▼
///               Failed      Crashed
///
/// Failed/Crashed ──► Stopped   (cleanup)
/// Created ──► Stopped          (aborted before start)
/// ```
fn is_valid_transition(from: RuntimeState, to: RuntimeState) -> bool {
    use RuntimeState::{Crashed, Created, Failed, Running, Starting, Stopped, Stopping};
    matches!(
        (from, to),
        (Created, Starting)
            | (Created, Stopped)
            | (Starting, Running)
            | (Starting, Failed)
            | (Running, Stopping)
            | (Running, Crashed)
            | (Stopping, Stopped)
            | (Stopping, Failed)
            | (Crashed, Stopped)
            | (Failed, Stopped)
            | (Stopped, Starting)
    )
}

#[allow(dead_code)]
pub fn allowed_targets(from: RuntimeState) -> Vec<RuntimeState> {
    use RuntimeState::{Crashed, Created, Failed, Running, Starting, Stopped, Stopping};
    [
        Created, Starting, Running, Stopping, Stopped, Failed, Crashed,
    ]
    .into_iter()
    .filter(|to| is_valid_transition(from, *to))
    .collect()
}

/// Applies a state transition, rejecting invalid transitions with a
/// structured error.
pub fn transition(from: RuntimeState, to: RuntimeState) -> Result<RuntimeState, KeresError> {
    if is_valid_transition(from, to) {
        Ok(to)
    } else {
        Err(KeresError::state_transition_invalid(from, to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RuntimeState::{Crashed, Created, Failed, Running, Starting, Stopped, Stopping};

    #[test]
    fn happy_path_transitions_are_valid() {
        assert_eq!(transition(Created, Starting).unwrap(), Starting);
        assert_eq!(transition(Starting, Running).unwrap(), Running);
        assert_eq!(transition(Running, Stopping).unwrap(), Stopping);
        assert_eq!(transition(Stopping, Stopped).unwrap(), Stopped);
    }

    #[test]
    fn failure_transitions_are_valid() {
        assert_eq!(transition(Starting, Failed).unwrap(), Failed);
        assert_eq!(transition(Running, Crashed).unwrap(), Crashed);
    }

    #[test]
    fn cleanup_from_failure_states_is_valid() {
        assert_eq!(transition(Crashed, Stopped).unwrap(), Stopped);
        assert_eq!(transition(Failed, Stopped).unwrap(), Stopped);
        assert_eq!(transition(Created, Stopped).unwrap(), Stopped);
    }

    #[test]
    fn restart_is_valid_from_stopped() {
        assert_eq!(transition(Stopped, Starting).unwrap(), Starting);
    }

    #[test]
    fn invalid_transitions_are_rejected() {
        for (from, to) in [
            (Running, Created),
            (Running, Starting),
            (Stopped, Stopped),
            (Created, Running),
            (Failed, Running),
        ] {
            assert!(
                transition(from, to).is_err(),
                "expected {from} -> {to} to be rejected"
            );
        }
    }

    #[test]
    fn invalid_transition_returns_structured_error() {
        let error = transition(Running, Created).unwrap_err();
        assert_eq!(error.code, "STATE_TRANSITION_INVALID");
        assert_eq!(error.category, crate::errors::ErrorCategory::Runtime);
    }

    #[test]
    fn allowed_targets_contains_expected_set() {
        let targets = allowed_targets(Running);
        assert!(targets.contains(&Stopping));
        assert!(targets.contains(&Crashed));
        assert_eq!(targets.len(), 2);
    }

    #[test]
    fn states_serialize_as_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&RuntimeState::Starting).unwrap(),
            "\"STARTING\""
        );
        assert_eq!(
            serde_json::to_string(&RuntimeState::Crashed).unwrap(),
            "\"CRASHED\""
        );
        assert_eq!(
            serde_json::to_string(&RuntimeState::Stopped).unwrap(),
            "\"STOPPED\""
        );
    }
}
