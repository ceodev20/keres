//! Reliability & performance metrics commands (Stage 15).
//!
//! The snapshot carries aggregates only — no identifiers, no profile data,
//! nothing sensitive. Everything is measured and kept in-process.

use tauri::State;

use crate::runtime::metrics::MetricsSnapshot;

/// Returns the current in-memory metrics aggregates (launches, operations,
/// health-pass latency).
#[tauri::command]
pub fn metrics_snapshot(_state: State<crate::state::AppState>) -> MetricsSnapshot {
    crate::runtime::metrics::global().snapshot()
}
