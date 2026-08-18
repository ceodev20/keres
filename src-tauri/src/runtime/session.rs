//! Session foundation for Stage 2.
//!
//! The full session system (lifecycle, ownership, pages, permissions) arrives
//! with Stage 9. This module only establishes the stable session state model
//! so later stages can grow the Session Manager without changing semantics.

use serde::{Deserialize, Serialize};

use crate::runtime::id::next_session_id;

/// A session represents an active automation context inside a running runtime.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    Creating,
    Ready,
    Active,
    Idle,
    Closing,
    Closed,
    Failed,
}

/// Allocates a unique, never-reused session id.
#[allow(dead_code)]
pub fn allocate_session_id() -> String {
    next_session_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ids_are_unique() {
        let a = allocate_session_id();
        let b = allocate_session_id();
        assert_ne!(a, b);
        assert!(a.starts_with("session_"));
    }

    #[test]
    fn session_states_serialize_as_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&SessionState::Active).unwrap(),
            "\"ACTIVE\""
        );
        assert_eq!(
            serde_json::to_string(&SessionState::Failed).unwrap(),
            "\"FAILED\""
        );
    }
}
