//! Reliability & performance gates (Stage 15) — test-only.
//!
//! Env-gated live harnesses following the Stage 13 lab convention:
//!
//! - `KERES_TEST_PERF=1` runs the launch benchmark matrix (`bench`),
//! - `KERES_TEST_SOAK=1` runs the long-run stability soak (`soak`),
//!
//! Both spawn real browser runtimes through the production providers, skip
//! without installed engines, never fake success, and never touch production
//! profiles. Reports are written under `target/perf/`.
#![cfg(test)]

pub(crate) mod bench;
pub(crate) mod soak;
