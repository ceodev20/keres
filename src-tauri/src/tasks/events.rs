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

    // --- attempt-level lifecycle (separate vocabulary) ------------------------
    AttemptFinished {
        task_id: String,
        attempt_id: String,
        status: AttemptStatus,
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
