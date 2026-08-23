use tauri::State;

use crate::engines::core::descriptor::EngineDescriptor;
use crate::engines::core::diagnostics::{
    engine_diagnostics as build_engine_diagnostics, EngineDiagnostics,
};
use crate::engines::EngineInstallResult;
use crate::engines::EngineStatus;
use crate::errors::{KeresError, KeresErrorDto};
use crate::runtime::model::Engine;
use crate::state::AppState;

/// Reports whether a runtime for the requested engine is currently available
/// and where it came from. Never initiates a download.
#[tauri::command]
pub fn engine_status(
    state: State<AppState>,
    engine: Engine,
) -> Result<EngineStatus, KeresErrorDto> {
    let entry = state
        .engines
        .get(engine)
        .ok_or_else(|| KeresError::engine_provider_not_found(engine))?;
    Ok(entry.manager.status())
}

/// Discovers every engine: installation state, capabilities, and compatibility.
/// Batch discovery for the engine overview screen.
#[tauri::command]
pub fn engine_discover(state: State<AppState>) -> Vec<EngineDescriptor> {
    state.engines.descriptors()
}

/// Standardized diagnostics for one engine, for the diagnostics screen.
#[tauri::command]
pub fn engine_diagnostics(
    state: State<AppState>,
    engine: Engine,
) -> Result<EngineDiagnostics, KeresErrorDto> {
    let entry = state
        .engines
        .get(engine)
        .ok_or_else(|| KeresError::engine_provider_not_found(engine))?;
    Ok(build_engine_diagnostics(entry))
}

/// Installs the managed runtime for the requested engine (downloads, verifies,
/// extracts). Runs off the UI thread because it can take a long time.
#[tauri::command]
pub async fn engine_install(
    state: State<'_, AppState>,
    engine: Engine,
) -> Result<EngineInstallResult, KeresErrorDto> {
    let entry = state
        .engines
        .get(engine)
        .ok_or_else(|| KeresError::engine_provider_not_found(engine))?
        .manager
        .clone();
    tauri::async_runtime::spawn_blocking(move || entry.install())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "engine install task panicked: {error}"
            )))
        })?
        // A fresh install invalidates every memoized executable resolution for
        // this engine (Stage 15): the next launch must see the new version.
        .inspect(|_| {
            crate::engines::common::resolution_cache::ResolutionCache::invalidate_engine(engine);
        })
        .map_err(Into::into)
}
