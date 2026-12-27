//! Scheduler scan evaluation (Stage 24).
//!
//! Pure eligibility logic: given a task definition and `now`, decide whether
//! the schedule is due, missed, blocked by overlap, or exhausted. The
//! `TaskManager` applies the outcome (queue entries, persistence, events).
//! Keeping the decision pure makes every timing behavior a deterministic
//! unit test with fixed timestamps.
//!
//! Invariants honored (SCHEDULER_ARCHITECTURE §183):
//! prior occurrences never flood (`max_catch_up`, RUN_ONE default),
//! overlap follows the task policy (v1: SKIP), missed behavior is explicit,
//! manual runs never shift `next_run_at`.

use crate::tasks::model::TaskDefinition;
use crate::tasks::schedule::{occurrence_id, MissedRunPolicy, Schedule, ScheduledOccurrence};
use crate::tasks::schedule_engine::next_occurrence;

/// Catch-up re-runs older than this are treated as SKIP: re-running a week-old
/// autonomous browser task is surprising, never helpful.
pub const MAX_CATCH_UP_AGE_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// What the scanner decided for one task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanAction {
    /// Nothing to do (not due, paused, no schedule, wrong state).
    Idle,
    /// Due within grace and the task is free: create exactly one execution.
    Trigger(ScheduledOccurrence),
    /// Due but the task is occupied: skip this occurrence (overlap SKIP).
    OverlapSkipped,
    /// Missed past grace under SKIP: record MISSED, move on.
    MissedSkipped,
    /// Missed past grace under RUN_ON_RECOVERY: one catch-up execution.
    CaughtUp(ScheduledOccurrence),
    /// No future occurrence exists: the schedule is exhausted.
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOutcome {
    pub action: ScanAction,
    /// The `next_run_at_ms` to persist afterwards (`None` → expire).
    pub next_run_at_ms: Option<u64>,
    /// The occurrence this decision is about (triggered / skipped / missed).
    pub related_ms: Option<u64>,
}

/// Evaluates one task's schedule. `occupied` reports whether the task
/// currently holds a queued or live attempt (the manager owns that truth).
pub fn evaluate(
    definition: &TaskDefinition,
    schedule: &Schedule,
    now_ms: u64,
    occupied: bool,
) -> ScanOutcome {
    if schedule.paused {
        return idle(schedule.next_run_at_ms);
    }

    // Eligibility window start: before it, nothing is due.
    if let Some(start) = schedule.start_at_ms {
        if now_ms < start {
            let next = next_occurrence(schedule, start.saturating_sub(1));
            return idle(next);
        }
    }

    // Resolve the due instant: persisted cursor, else compute from now.
    let due = match schedule.next_run_at_ms {
        Some(next) => next,
        None => match next_occurrence(schedule, now_ms) {
            Some(next) => return idle(Some(next)),
            None => {
                return ScanOutcome {
                    action: ScanAction::Expired,
                    next_run_at_ms: None,
                    related_ms: None,
                }
            }
        },
    };

    // A stale cursor past the window end (e.g. edited end date) expires the
    // schedule instead of firing a dead occurrence.
    if schedule.end_at_ms.is_some_and(|end| due > end) {
        return ScanOutcome {
            action: ScanAction::Expired,
            next_run_at_ms: None,
            related_ms: None,
        };
    }

    if due > now_ms {
        return idle(Some(due));
    }

    // Occupancy wins over lateness: a still-running task never gains a
    // concurrent occurrence, not even a catch-up one (overlap SKIP, §68).
    if occupied {
        let advanced = next_occurrence(schedule, now_ms);
        return ScanOutcome {
            action: ScanAction::OverlapSkipped,
            next_run_at_ms: advanced,
            related_ms: Some(due),
        };
    }

    let late_by = now_ms.saturating_sub(due);
    if late_by > schedule.misfire_grace_ms {
        return apply_missed(definition, schedule, due, now_ms);
    }

    ScanOutcome {
        action: ScanAction::Trigger(occurrence(definition, due)),
        next_run_at_ms: next_occurrence(schedule, due),
        related_ms: Some(due),
    }
}

fn apply_missed(
    definition: &TaskDefinition,
    schedule: &Schedule,
    due: u64,
    now_ms: u64,
) -> ScanOutcome {
    let advanced = next_occurrence(schedule, now_ms);
    match schedule.missed_policy {
        MissedRunPolicy::Skip => ScanOutcome {
            action: ScanAction::MissedSkipped,
            next_run_at_ms: advanced,
            related_ms: Some(due),
        },
        MissedRunPolicy::RunOnRecovery => {
            let age = now_ms.saturating_sub(due);
            if age <= MAX_CATCH_UP_AGE_MS {
                // RUN_ONE: fire the missed slot once, then jump past now so a
                // long outage never queues a flood (§63–65).
                ScanOutcome {
                    action: ScanAction::CaughtUp(occurrence(definition, due)),
                    next_run_at_ms: advanced,
                    related_ms: Some(due),
                }
            } else {
                ScanOutcome {
                    action: ScanAction::MissedSkipped,
                    next_run_at_ms: advanced,
                    related_ms: Some(due),
                }
            }
        }
    }
}

fn occurrence(definition: &TaskDefinition, due: u64) -> ScheduledOccurrence {
    ScheduledOccurrence {
        scheduled_for_ms: due,
        occurrence_id: occurrence_id(&definition.id, due),
    }
}

fn idle(next_run_at_ms: Option<u64>) -> ScanOutcome {
    ScanOutcome {
        action: ScanAction::Idle,
        next_run_at_ms,
        related_ms: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::model::{
        ExecutionTarget, OutputPolicy, TaskConstraints, TaskPriority, TaskRetryPolicy, TaskStatus,
        TASK_SCHEMA_VERSION,
    };
    use crate::tasks::schedule::{
        MonthDayPolicy, ScheduleKind, MAX_CATCH_UP_DEFAULT, MISFIRE_GRACE_MS_DEFAULT,
        SCHEDULE_SCHEMA_VERSION,
    };

    use crate::tasks::schedule_engine::utc_midnight_ms;

    /// 2026-08-20T00:00Z (Thursday). Derived, never hand-computed.
    const AUG20: u64 = utc_midnight_ms(2026, 8, 20);
    fn lagos(hour: u8, minute: u8) -> u64 {
        AUG20 + hour as u64 * 3_600_000 + minute as u64 * 60_000 - 3_600_000
    }

    fn task() -> TaskDefinition {
        TaskDefinition {
            id: "task_sched".to_string(),
            name: "Daily".into(),
            description: String::new(),
            agent_id: "agent_1".into(),
            goal: "g".into(),
            instructions: String::new(),
            priority: TaskPriority::Normal,
            output_policy: OutputPolicy::SaveResult,
            delivery: None,
            execution_target: ExecutionTarget::Auto,
            cloud_copy_of: None,
            workflow_id: None,
            workflow_revision: None,
            constraints: TaskConstraints::default(),
            retry: TaskRetryPolicy::default(),
            depends_on: vec![],
            recording_id: None,
            schedule: None,
            watches: Vec::new(),
            deprecated_schedule_id: None,
            status: TaskStatus::Scheduled,
            version: 1,
            created_at_ms: 1,
            updated_at_ms: 1,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        }
    }

    fn daily() -> Schedule {
        Schedule {
            kind: ScheduleKind::Daily,
            timezone: "Africa/Lagos".into(),
            utc_offset_minutes: 60,
            run_at_ms: None,
            hour: Some(9),
            minute: Some(0),
            days_of_week: vec![],
            day_of_month: None,
            month_policy: MonthDayPolicy::Skip,
            interval_ms: None,
            anchor_ms: None,
            cron_expr: None,
            start_at_ms: None,
            end_at_ms: None,
            missed_policy: MissedRunPolicy::Skip,
            misfire_grace_ms: MISFIRE_GRACE_MS_DEFAULT,
            max_catch_up: MAX_CATCH_UP_DEFAULT,
            paused: false,
            next_run_at_ms: Some(lagos(9, 0)),
            last_triggered_at_ms: None,
            last_occurrence_id: None,
            pending_occurrence: None,
            trigger_count: 0,
            schema_version: SCHEDULE_SCHEMA_VERSION,
        }
    }

    #[test]
    fn future_schedule_is_idle() {
        let outcome = evaluate(&task(), &daily(), lagos(8, 0), false);
        assert_eq!(outcome.action, ScanAction::Idle);
        assert_eq!(outcome.next_run_at_ms, Some(lagos(9, 0)));
    }

    #[test]
    fn due_schedule_triggers_exactly_one_occurrence() {
        let outcome = evaluate(&task(), &daily(), lagos(9, 0) + 3_000, false);
        match outcome.action {
            ScanAction::Trigger(occ) => {
                assert_eq!(occ.scheduled_for_ms, lagos(9, 0));
                assert_eq!(occ.occurrence_id, format!("task_sched:{:013}", lagos(9, 0)));
            }
            other => panic!("expected trigger, got {other:?}"),
        }
        assert_eq!(outcome.next_run_at_ms, Some(lagos(9, 0) + 86_400_000));
    }

    #[test]
    fn occupied_task_skips_overlap_and_advances() {
        let outcome = evaluate(&task(), &daily(), lagos(9, 0) + 3_000, true);
        assert_eq!(outcome.action, ScanAction::OverlapSkipped);
        assert_eq!(outcome.next_run_at_ms, Some(lagos(9, 0) + 86_400_000));
    }

    #[test]
    fn missed_skip_records_and_moves_on() {
        let outcome = evaluate(&task(), &daily(), lagos(12, 0), false);
        assert_eq!(outcome.action, ScanAction::MissedSkipped);
        assert_eq!(outcome.next_run_at_ms, Some(lagos(9, 0) + 86_400_000));
    }

    #[test]
    fn missed_run_on_recovery_fires_once_then_jumps_past_now() {
        let mut schedule = daily();
        schedule.missed_policy = MissedRunPolicy::RunOnRecovery;
        let outcome = evaluate(&task(), &schedule, lagos(12, 0), false);
        match outcome.action {
            ScanAction::CaughtUp(occ) => assert_eq!(occ.scheduled_for_ms, lagos(9, 0)),
            other => panic!("expected catch-up, got {other:?}"),
        }
        // RUN_ONE: no flood of intermediate occurrences.
        assert_eq!(outcome.next_run_at_ms, Some(lagos(9, 0) + 86_400_000));
    }

    #[test]
    fn ancient_missed_run_is_not_resurrected() {
        let mut schedule = daily();
        schedule.missed_policy = MissedRunPolicy::RunOnRecovery;
        let outcome = evaluate(&task(), &schedule, lagos(9, 0) + 30 * 86_400_000, false);
        assert_eq!(outcome.action, ScanAction::MissedSkipped);
    }

    #[test]
    fn paused_schedules_are_ignored() {
        let mut schedule = daily();
        schedule.paused = true;
        let outcome = evaluate(&task(), &schedule, lagos(12, 0), false);
        assert_eq!(outcome.action, ScanAction::Idle);
    }

    #[test]
    fn exhausted_window_expires() {
        let mut schedule = daily();
        schedule.end_at_ms = Some(lagos(8, 0));
        schedule.next_run_at_ms = Some(lagos(9, 0));
        let outcome = evaluate(&task(), &schedule, lagos(9, 0) + 1, false);
        // The persisted cursor itself sits past the window end.
        assert_eq!(outcome.action, ScanAction::Expired);
        assert_eq!(outcome.next_run_at_ms, None);
    }
}
