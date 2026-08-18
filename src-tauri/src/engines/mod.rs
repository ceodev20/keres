//! Stage 4+ — Browser Engines.
//!
//! Engine providers implement the runtime contract defined in `runtime::provider`.
//! The shared runtime layer never knows how any engine works; it only talks to
//! providers. Chromium (Stage 4) and Gecko (Stage 5) live here, and Stage 6
//! adds the engine-neutral core layer (`core`), the protocol abstraction
//! (`protocol`), and the central [`EngineRegistry`].

pub mod chromium;
pub mod common;
pub mod core;
pub mod errors;
pub mod gecko;
pub mod protocol;

use std::path::PathBuf;

use serde::Serialize;

pub use core::registry::EngineRegistry;

/// Result of a successful managed engine install. Engine-agnostic so the IPC
/// surface stays uniform across providers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInstallResult {
    pub version: String,
    pub executable: String,
    pub downloaded_bytes: u64,
}

/// IPC-safe engine status. Never contains secrets or profile data.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub engine: crate::runtime::model::Engine,
    pub provider: String,
    /// `managed`, `system`, `env`, or `none`.
    pub source: String,
    pub version: Option<String>,
    pub executable: Option<String>,
}

/// Where an engine executable came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeSource {
    Managed,
    System,
    EnvOverride,
}

impl std::fmt::Display for RuntimeSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RuntimeSource::Managed => write!(f, "managed"),
            RuntimeSource::System => write!(f, "system"),
            RuntimeSource::EnvOverride => write!(f, "env"),
        }
    }
}

/// A resolved, versioned engine executable.
#[derive(Debug, Clone)]
pub struct ResolvedExecutable {
    pub path: PathBuf,
    pub version: String,
    pub source: RuntimeSource,
}
