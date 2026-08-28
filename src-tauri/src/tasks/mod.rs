//! Task system (Stage 23) — the durable unit of work.
//!
//! A task describes WHAT should happen (goal + agent + constraints); it never
//! describes WHERE it executes or WHICH authority applies. Dispatch goes
//! through the existing agent runtime; permissions stay exactly where
//! Stage 22 put them. Contracts:
//!
//! - Vision/plan: `stages/stage23.md`
//! - Architecture: `docs/agent/TASK_ARCHITECTURE.md`
//! - Decision record: `decisions/ADR-024-task-system.md`

pub mod events;
#[cfg(test)]
mod live;
pub mod manager;
pub mod model;
pub mod runner;
pub mod state;
pub mod store;
pub mod validation;

pub use events::{TaskEvent, TASK_EVENT_CHANNEL};
pub use manager::TaskManager;
