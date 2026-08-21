//! Session foundation (Stage 2) — superseded by the Stage 9 session module.
//!
//! The authoritative session model, state, and id allocation live in
//! `crate::session::model`. This module exists so the runtime layer keeps a
//! stable, non-circular module boundary for code that predates Stage 9.
