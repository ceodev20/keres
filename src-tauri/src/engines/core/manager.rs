//! Engine manager contract (Stage 6).
//!
//! An engine manager owns a single engine's runtime discovery and acquisition:
//! status reporting, executable resolution, and managed installation. Providers
//! own lifecycle; managers own "is there a runtime and how do I get one".
//! Keeping this behind a trait means a future engine (and the test-only mock)
//! plugs in without touching the registry or shared layers.

use crate::engines::{
    EngineInstallContext, EngineInstallResult, EnginePartialDownload, EngineStatus,
    ResolvedExecutable,
};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// Engine-scoped runtime management. Implementations are stateless and safe to
/// share; they never hold a lock across a blocking operation.
pub trait EngineManager: Send + Sync {
    /// The engine family this manager serves. Part of the contract; not yet
    /// invoked by production paths (the registry is per-engine already).
    #[allow(dead_code)]
    fn engine(&self) -> Engine;

    /// Best-effort IPC-safe status (never raises).
    fn status(&self) -> EngineStatus;

    /// Resolves an executable for this engine, or a structured
    /// `ENGINE_RUNTIME_UNAVAILABLE` error describing how to proceed. Providers
    /// currently call their own resolution; this is the trait-level contract.
    #[allow(dead_code)]
    fn resolve(&self) -> Result<ResolvedExecutable, KeresError>;

    /// Installs (or upgrades) the managed runtime for this engine. Blocking;
    /// callers run it off the UI thread.
    fn install(&self) -> Result<EngineInstallResult, KeresError>;

    /// Installs with cooperative progress and pause controls. Engines that do
    /// not report progress fall back to the plain install path.
    fn install_with_context(
        &self,
        _context: &EngineInstallContext,
    ) -> Result<EngineInstallResult, KeresError> {
        self.install()
    }

    /// Reports a resumable partial download, when one exists.
    fn partial_download(&self) -> Option<EnginePartialDownload> {
        None
    }

    fn chromium_candidates(&self) -> Vec<crate::engines::chromium::manager::ChromiumCandidate> {
        Vec::new()
    }

    /// The latest upstream version from this engine's acquisition feed
    /// (Stage 17 update check). Read-only; engines without a feed return a
    /// structured error rather than guessing.
    fn latest_version(&self) -> Result<String, KeresError> {
        Err(KeresError::engine_update_check_failed(
            "this engine has no update feed",
        ))
    }

    /// Rolls the managed runtime back to the previously installed version by
    /// quarantining the newest version directory (non-destructive).
    fn rollback(&self) -> Result<String, KeresError> {
        Err(KeresError::engine_rollback_failed(
            "this engine does not support managed rollback",
        ))
    }
}
