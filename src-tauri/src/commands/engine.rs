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
    // Enterprise guard (Stage 18): engine runtimes are organization-managed
    // resources; installing one is an EngineManage action.
    state
        .workspace()
        .enterprise
        .enforce_local(crate::enterprise::Permission::EngineManage, None)
        .map_err(KeresErrorDto::from)?;
    // ADR-038 D1/D2: installing Camoufox is always new — Pro only. (A present
    // runtime keeps launching via the launch gate, which grandfathers it.)
    if engine == Engine::Camoufox {
        state
            .auth
            .require_feature(crate::auth::Feature::Camoufox)
            .map_err(KeresErrorDto::from)?;
    }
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

/// Checks whether a newer managed runtime for `engine` exists upstream
/// (Stage 17). Read-only; only meaningful for managed installations — a
/// system/env-override runtime reports that honestly instead of guessing.
#[tauri::command]
pub async fn engine_update_check(
    state: State<'_, AppState>,
    engine: Engine,
) -> Result<crate::engines::common::updates::EngineUpdateInfo, KeresErrorDto> {
    let manager = state
        .engines
        .get(engine)
        .ok_or_else(|| KeresError::engine_provider_not_found(engine))?
        .manager
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::engines::common::updates::check_for_engine_update(engine, &*manager)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "engine update check task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Rolls a managed engine runtime back to its previous installed version by
/// quarantining the newest (Stage 17; non-destructive).
#[tauri::command]
pub async fn engine_rollback(
    state: State<'_, AppState>,
    engine: Engine,
) -> Result<String, KeresErrorDto> {
    state
        .workspace()
        .enterprise
        .enforce_local(crate::enterprise::Permission::EngineManage, None)
        .map_err(KeresErrorDto::from)?;
    let manager = state
        .engines
        .get(engine)
        .ok_or_else(|| KeresError::engine_provider_not_found(engine))?
        .manager
        .clone();
    tauri::async_runtime::spawn_blocking(move || manager.rollback())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "engine rollback task panicked: {error}"
            )))
        })?
        .inspect(|_active| {
            crate::engines::common::resolution_cache::ResolutionCache::invalidate_engine(engine);
        })
        .map_err(Into::into)
}
