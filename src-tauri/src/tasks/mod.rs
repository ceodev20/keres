//! Task system (Stages 23-24) - the durable unit of work.
//!
//! A task describes WHAT should happen (goal + agent + constraints); it never
//! describes WHERE it executes or WHICH authority applies. Dispatch goes
//! through the existing agent runtime; permissions stay exactly where
//! Stage 22 put them. Stage 24 adds WHEN: one embedded schedule per task,
//! evaluated by a pure scanner that queues idempotent occurrences through
//! the same queue manual runs use. Contracts:
//!
//! - Vision/plan: `stages/stage23.md`
//! - Architecture: `docs/agent/TASK_ARCHITECTURE.md`
//! - Scheduler: `docs/agent/SCHEDULER_ARCHITECTURE.md`
//! - Decision records: `decisions/ADR-024-task-system.md`,
//!   `decisions/ADR-029-scheduler.md`

pub mod alert;
pub mod delivery;
pub mod events;
#[cfg(test)]
mod live;
pub mod local_triggers;
pub mod manager;
pub mod model;
pub mod runner;
pub mod schedule;
pub mod schedule_engine;
pub mod scheduler;
pub mod state;
pub mod store;
pub mod trace;
pub mod validation;

pub use events::{TaskEvent, TASK_EVENT_CHANNEL};
pub use manager::TaskManager;
