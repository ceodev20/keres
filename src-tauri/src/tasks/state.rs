//! Task lifecycle state machine (Stage 23 + Stage 24 scheduler).
//!
//! Mirrors [`crate::agent::state`]: a total transition table pinned
//! exhaustively by test. Invalid transitions are refused by callers — never
//! silently coerced (stage23.md §6: COMPLETED → RUNNING must not occur
//! directly; re-arming goes through READY and creates a fresh attempt).
//!
//! Stage 24 adds SCHEDULED (an active schedule owns future runs), DISABLED
//! (schedule off, definition retained) and EXPIRED (schedule exhausted).
//! A finished scheduled occurrence returns to SCHEDULED — never a direct
//! terminal→RUNNING edge; manual tasks keep the explicit re-arm path.

use crate::tasks::model::TaskStatus;

/// Every legal transition between task statuses. Deliberately total: adding
/// a status without updating this table is a compile-visible review point.
pub fn can_transition(from: TaskStatus, to: TaskStatus) -> bool {
    use TaskStatus::*;
    match from {
        Draft => matches!(to, Ready),
        Ready => matches!(to, Queued | Draft | Cancelling | Scheduled),
        // A scheduled task idles here between occurrences; manual runs and
        // due triggers both leave via QUEUED. Clearing/disable/expiry are
        // the other exits — never direct execution.
        Scheduled => matches!(to, Queued | Ready | Disabled | Expired | Cancelling),
        Disabled => matches!(to, Scheduled | Ready),
        Expired => matches!(to, Ready),
        // QUEUED → FAILED/RETRYING: synchronous dispatch refusal (agent gone,
        // provider error) lands before RUNNING ever begins. RUNNING/PAUSED →
        // RETRYING: the intermediate FAILED verdict lives on the ATTEMPT
        // record; the task-level state carries the retry wait.
        // QUEUED → SCHEDULED: a scheduled manual dequeue before dispatch.
        Queued => matches!(
            to,
            Running | Ready | Scheduled | Cancelling | Failed | Retrying
        ),
        // Paused → Completed/Failed: the attempt can finish while the user
        // holds a pause; the outcome is still recorded honestly.
        // RUNNING → SCHEDULED: a finished scheduled occurrence re-arms
        // through the schedule instead of a terminal state.
        Running => matches!(
            to,
            Paused | Cancelling | Completed | Failed | Retrying | Scheduled
        ),
        Paused => matches!(
            to,
            Running | Cancelling | Completed | Failed | Retrying | Scheduled
        ),
        // CANCELLING → SCHEDULED: cancelling a scheduled occurrence returns
        // the task to its schedule; manual tasks end at CANCELLED.
        Cancelling => matches!(to, Cancelled | Scheduled),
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
        for terminal in [Completed, Failed, Cancelled, Expired] {
            assert!(!can_transition(terminal, Running));
            assert!(!can_transition(terminal, Queued));
            assert!(can_transition(terminal, Ready), "{terminal:?} re-arms");
        }
    }

    #[test]
    fn schedule_states_follow_the_stage_24_contract() {
        // Attach / detach / switch off / exhaust.
        assert!(can_transition(Ready, Scheduled));
        assert!(can_transition(Scheduled, Ready));
        assert!(can_transition(Scheduled, Disabled));
        assert!(can_transition(Disabled, Scheduled));
        assert!(can_transition(Scheduled, Expired));
        // Occurrences and manual runs leave through the queue…
        assert!(can_transition(Scheduled, Queued));
        assert!(can_transition(Queued, Scheduled)); // dequeue before dispatch
                                                    // …and finished scheduled work returns to the schedule.
        assert!(can_transition(Running, Scheduled));
        assert!(can_transition(Paused, Scheduled));
        assert!(can_transition(Cancelling, Scheduled));
        // Manual-task paths are unchanged.
        assert!(can_transition(Cancelling, Cancelled));
        assert!(!can_transition(Scheduled, Running)); // never direct
        assert!(!can_transition(Disabled, Queued)); // enable first
        assert!(!can_transition(Expired, Scheduled)); // re-arm via Ready
    }

    #[test]
    fn invalid_transitions_are_refused() {
        let all = [
            Draft, Ready, Scheduled, Disabled, Expired, Queued, Running, Paused, Cancelling,
            Retrying, Completed, Failed, Cancelled,
        ];
        for from in all {
            for to in all {
                let legal = match from {
                    Draft => matches!(to, Ready),
                    Ready => matches!(to, Queued | Draft | Cancelling | Scheduled),
                    Scheduled => matches!(to, Queued | Ready | Disabled | Expired | Cancelling),
                    Disabled => matches!(to, Scheduled | Ready),
                    Expired => matches!(to, Ready),
                    Queued => matches!(
                        to,
                        Running | Ready | Scheduled | Cancelling | Failed | Retrying
                    ),
                    Running => matches!(
                        to,
                        Paused | Cancelling | Completed | Failed | Retrying | Scheduled
                    ),
                    Paused => matches!(
                        to,
                        Running | Cancelling | Completed | Failed | Retrying | Scheduled
                    ),
                    Cancelling => matches!(to, Cancelled | Scheduled),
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
