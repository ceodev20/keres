//! Compatibility & Detection Lab (Stage 13).
//!
//! The lab measures what Keres' browsers actually do — browser API
//! compatibility, declared-vs-observed identity conformance, profile
//! isolation, and automation behavior — across Chromium, Gecko, and Camoufox
//! through the same session/automation contracts production uses.
//!
//! «The lab does not make Keres invisible. It makes Keres measurable.»
//!
//! Boundary rules:
//!
//! - The lab is a consumer of Stages 4–12 contracts; nothing in the runtime
//!   depends on the lab.
//! - It never touches production profiles: measurements run against factory
//! - generated environments on throwaway scratch runtimes.
//! - Live measurement requires real engines and is env-gated; hermetic logic
//!   (analysis, baselines, reports) is always unit-tested. Tests never fake
//!   success.
//!
//! The entire module is test-only (`live_automation.rs` precedent): it never
//! ships in the production binary.

#![cfg(test)]

pub mod baseline;
pub mod collect;
pub mod errors;
pub mod factory;
pub mod fixtures;
pub mod identity;
pub mod live;
pub mod matrix;
pub mod model;
pub mod probes;
pub mod report;
pub mod research;
pub mod runner;
pub mod suites;

/// The version of the lab's own data contracts (checks, baselines, reports).
pub const LAB_SCHEMA_VERSION: u32 = 1;

/// Master gate for live measurement runs against real engines.
pub const ENV_LAB: &str = "KERES_TEST_LAB";

/// Optional comma-separated engine filter for the live matrix
/// (`chromium,gecko,camoufox`).
pub const ENV_LAB_ENGINES: &str = "KERES_TEST_LAB_ENGINES";

/// Gate for the detection research harness (external observation probes).
pub const ENV_RESEARCH: &str = "KERES_TEST_RESEARCH";

/// Comma-separated URLs probed by the research harness.
pub const ENV_RESEARCH_URLS: &str = "KERES_TEST_RESEARCH_URLS";

/// Whether the live lab runner should execute (requires an explicit opt-in).
pub fn lab_enabled() -> bool {
    std::env::var_os(ENV_LAB).is_some()
}

/// Whether the detection research harness should run.
pub fn research_enabled() -> bool {
    std::env::var_os(ENV_RESEARCH).is_some()
}
