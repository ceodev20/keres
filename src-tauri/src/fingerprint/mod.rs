//! Fingerprint architecture — browser environments (Stage 7).
//!
//! This module owns the authoritative per-profile browser identity model:
//! deterministic generation, persistence, validation, audit, and the manifest
//! contract consumed by engine adapters.
//!
//! Boundaries:
//!
//! - Engine-specific translation lives in the engine modules
//!   (`engines/chromium/environment.rs`, `engines/gecko/environment.rs`), never
//!   here.
//! - The runtime carries the immutable manifest (`EnvironmentManifest`); it
//!   never mutates identity.
//! - No anti-detection claims, no fake capabilities: the audit reports what a
//!   stock engine can honestly represent and flags the rest.

pub mod audit;
pub mod errors;
pub mod generator;
pub mod history;
pub mod manager;
pub mod manifest;
pub mod model;
pub mod repository;
pub mod seed;
pub mod validator;
