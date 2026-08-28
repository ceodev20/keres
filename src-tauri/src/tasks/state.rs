//! Task lifecycle state machine (Stage 23).
//!
//! Mirrors [`crate::agent::state`]: a total transition table pinned
//! exhaustively by test. Invalid transitions are refused by callers — never
//! silently coerced (stage23.md §6: COMPLETED → RUNNING must not occur
//! directly; re-arming goes through READY and creates a fresh attempt).
//!
//! Stage 24 will extend this vocabulary with DISABLED/SCHEDULED/EXPIRED as
//! scheduling semantics arrive (ADR-024 D3).

use crate::tasks::model::TaskStatus;

/// Every legal transition between task statuses. Deliberately total: adding
/// a status without updating this table is a compile-visible review point.
pub fn can_transition(from: TaskStatus, to: TaskStatus) -> bool {
    use TaskStatus::*;
    match from {
        Draft => matches!(to, Ready),
        Ready => matches!(to, Queued | Draft | Cancelling),
        // QUEUED → FAILED/RETRYING: synchronous dispatch refusal (agent gone,
        // provider error) lands before RUNNING ever begins. RUNNING/PAUSED →
        // RETRYING: the intermediate FAILED verdict lives on the ATTEMPT
        // record; the task-level state carries the retry wait.
        Queued => matches!(to, Running | Ready | Cancelling | Failed | Retrying),
        // Paused → Completed/Failed: the attempt can finish while the user
        // holds a pause; the outcome is still recorded honestly.
        Running => matches!(to, Paused | Cancelling | Completed | Failed | Retrying),
        Paused => matches!(to, Running | Cancelling | Completed | Failed | Retrying),
        Cancelling => matches!(to, Cancelled),
        // Cancellation may arrive while a retry backoff is pending.
        Retrying => matches!(to, Queued | Cancelling),
        // Terminal states re-open only through the explicit re-arm path.
        Completed | Failed | Cancelled => matches!(to, Ready),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::model::TaskStatus::*;

    #[test]
    fn forward_happy_path_is_legal() {
        assert!(can_transition(Draft, Ready));
        assert!(can_transition(Ready, Queued));
        assert!(can_transition(Queued, Running));
        assert!(can_transition(Running, Completed));
    }

    #[test]
    fn failure_retry_and_cancel_paths_are_legal() {
        assert!(can_transition(Running, Failed));
        assert!(can_transition(Running, Paused));
        assert!(can_transition(Paused, Running));
        assert!(can_transition(Running, Cancelling));
        assert!(can_transition(Queued, Cancelling));
        assert!(can_transition(Cancelling, Cancelled));
        assert!(can_transition(Retrying, Queued));
        assert!(can_transition(Queued, Ready)); // dequeue before dispatch
    }

    #[test]
    fn terminal_states_only_reopen_through_rearm() {
        for terminal in [Completed, Failed, Cancelled] {
            assert!(!can_transition(terminal, Running));
            assert!(!can_transition(terminal, Queued));
            assert!(can_transition(terminal, Ready), "{terminal:?} re-arms");
        }
    }

    #[test]
    fn invalid_transitions_are_refused() {
        let all = [
            Draft, Ready, Queued, Running, Paused, Cancelling, Retrying, Completed, Failed,
            Cancelled,
        ];
        for from in all {
            for to in all {
                let legal = match from {
                    Draft => matches!(to, Ready),
                    Ready => matches!(to, Queued | Draft | Cancelling),
                    Queued => matches!(to, Running | Ready | Cancelling | Failed | Retrying),
                    Running => matches!(to, Paused | Cancelling | Completed | Failed | Retrying),
                    Paused => matches!(to, Running | Cancelling | Completed | Failed | Retrying),
                    Cancelling => matches!(to, Cancelled),
                    Retrying => matches!(to, Queued | Cancelling),
                    Completed | Failed | Cancelled => matches!(to, Ready),
                };
                assert_eq!(can_transition(from, to), legal, "{from:?} -> {to:?}");
            }
        }
        // Spot-check the exact refusal the stage doc demands.
        assert!(!can_transition(Completed, Running));
        assert!(!can_transition(Running, Queued));
        assert!(!can_transition(Draft, Running));
    }
}
