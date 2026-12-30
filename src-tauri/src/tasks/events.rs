//! Task lifecycle events (Stage 23).
//!
//! Emitted on `task://event`. Payloads carry identifiers, statuses, and
//! timestamps only — never goal text, prompts, results, or page content
//! (AGENTS.md §22). Task events and agent execution events stay separate so
//! distributed consumers can subscribe to exactly one level (stage23.md §33).

use std::sync::RwLock;

use serde::Serialize;

use crate::tasks::model::{AttemptStatus, TaskPriority};

pub const TASK_EVENT_CHANNEL: &str = "task://event";

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum TaskEvent {
    // --- task-level lifecycle -------------------------------------------------
    Created {
        task_id: String,
    },
    Updated {
        task_id: String,
        version: u32,
    },
    Deleted {
        task_id: String,
    },
    Validated {
        task_id: String,
    },
    Queued {
        task_id: String,
        priority: TaskPriority,
    },
    /// Dispatch produced a live attempt (task entered RUNNING).
    Started {
        task_id: String,
        attempt_id: String,
        attempt_number: u32,
    },
    Paused {
        task_id: String,
    },
    Resumed {
        task_id: String,
    },
    Cancelling {
        task_id: String,
    },
    Cancelled {
        task_id: String,
    },
    Completed {
        task_id: String,
        attempt_id: String,
    },
    Failed {
        task_id: String,
        attempt_id: String,
        error_code: Option<String>,
    },
    Retrying {
        task_id: String,
        attempt_number: u32,
        next_attempt_number: u32,
        backoff_ms: u64,
    },
    Rearmed {
        task_id: String,
    },

    // --- schedule lifecycle (Stage 24; ids/instants only) --------------------
    ScheduleSet {
        task_id: String,
        next_run_at_ms: Option<u64>,
    },
    ScheduleCleared {
        task_id: String,
    },
    SchedulePaused {
        task_id: String,
    },
    ScheduleResumed {
        task_id: String,
        next_run_at_ms: Option<u64>,
    },
    ScheduleDisabled {
        task_id: String,
    },
    ScheduleEnabled {
        task_id: String,
        next_run_at_ms: Option<u64>,
    },
    /// The scanner created exactly one execution for an occurrence.
    ScheduleTriggered {
        task_id: String,
        occurrence_id: String,
        scheduled_for_ms: u64,
    },
    /// An occurrence passed unexecuted under SKIP (or aged-out recovery).
    ScheduleMissed {
        task_id: String,
        scheduled_for_ms: u64,
    },
    /// A due occurrence was skipped because the task was occupied.
    ScheduleSkipped {
        task_id: String,
        scheduled_for_ms: u64,
    },
    ScheduleExpired {
        task_id: String,
    },

    // --- attempt-level lifecycle (separate vocabulary) ------------------------
    /// Sanitized live replay progress (structural fields only).
    AttemptProgress {
        execution_id: String,
        seq: u64,
        kind: String,
        step_seq: Option<u32>,
        step_index: Option<usize>,
        step_total: Option<usize>,
        ok: Option<bool>,
        summary: String,
    },
    AttemptFinished {
        task_id: String,
        attempt_id: String,
        status: AttemptStatus,
        error_code: Option<String>,
    },

    // --- delivery lifecycle (Stage 25; decoupled from task status) ------------
    /// One channel's delivery reached a terminal state. The task's own
    /// status is unaffected — delivery has its own records and retries
    /// (OUTPUT_ARCHITECTURE §53). Payloads carry identifiers only.
    DeliveryFinished {
        task_id: String,
        attempt_id: String,
        delivery_id: String,
        channel_id: String,
        status: String,
        error_code: Option<String>,
    },
}

pub type TaskEventSubscriber = Box<dyn Fn(&TaskEvent) + Send + Sync>;

/// Fan-out bus mirroring the agent/session event buses. There is no
/// unsubscribe because interface layers own one pump for the app lifetime.
#[derive(Default)]
pub struct TaskEventBus {
    subscribers: RwLock<Vec<TaskEventSubscriber>>,
}

impl TaskEventBus {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, subscriber: TaskEventSubscriber) {
        self.subscribers
            .write()
            .expect("task event subscribers lock")
            .push(subscriber);
    }

    pub fn publish(&self, event: TaskEvent) {
        let subscribers = self
            .subscribers
            .read()
            .expect("task event subscribers lock");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}
