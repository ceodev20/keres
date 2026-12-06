use serde::Deserialize;
use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::runtime::{
    Engine, RuntimeCapabilities, RuntimeDescriptor, RuntimeEndpoint, RuntimeHealth,
};
use crate::state::AppState;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRuntimeRequest {
    pub engine: Engine,
    pub profile_id: Option<String>,
    pub headless: bool,
    pub startup_url: Option<String>,
}

fn validate_create(request: &CreateRuntimeRequest) -> Result<(), KeresErrorDto> {
    if let Some(profile) = request.profile_id.as_deref() {
        if profile.trim().is_empty() {
            return Err(KeresErrorDto::from(
                crate::errors::KeresError::invalid_argument("profile_id must not be empty"),
            ));
        }
    }
    if let Some(url) = request.startup_url.as_deref() {
        if url.trim().is_empty() {
            return Err(KeresErrorDto::from(
                crate::errors::KeresError::invalid_argument("startup_url must not be empty"),
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn runtime_create(
    state: State<AppState>,
    request: CreateRuntimeRequest,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    // Suspension is enforced at the RuntimeManager floor (ADR-041 D2g),
    // which every spawning path funnels through — no per-command check.
    validate_create(&request)?;
    let mut profile_data_dir = None;
    let mut environment = None;
    let mut proxy_url = None;
    if let Some(profile_id) = &request.profile_id {
        let descriptor = state
            .workspace()
            .profiles
            .get(profile_id)
            .map_err(KeresErrorDto::from)?;
        // Resolve the profile's network for the requested engine. A profile
        // that requires a proxy is never launched direct: resolution fails and
        // the runtime is not created (fail-safe).
        proxy_url = state
            .network
            .resolve_proxy_url(&descriptor.network, request.engine)
            .map_err(KeresErrorDto::from)?;
        profile_data_dir = Some(
            state
                .workspace()
                .profiles
                .browser_data_dir(profile_id)
                .map_err(KeresErrorDto::from)?,
        );
        environment = Some(
            state
                .workspace()
                .profiles
                .environment_manifest(profile_id)
                .map_err(KeresErrorDto::from)?,
        );
    }
    state
        .runtime
        .create_runtime(
            request.engine,
            request.profile_id,
            profile_data_dir,
            proxy_url,
            request.headless,
            request.startup_url,
            environment,
        )
        .map_err(Into::into)
}

#[tauri::command]
pub async fn runtime_start(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "runtime_id must not be empty",
        )));
    }
    // Suspension is enforced at the RuntimeManager floor (ADR-041 D2g).
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || runtime.start_runtime(&runtime_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "runtime start task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn runtime_stop(
    state: State<AppState>,
    runtime_id: String,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "runtime_id must not be empty",
        )));
    }
    state.runtime.stop_runtime(&runtime_id).map_err(Into::into)
}

#[tauri::command]
pub async fn runtime_restart(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "runtime_id must not be empty",
        )));
    }
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || runtime.restart_runtime(&runtime_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "runtime restart task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}

/// Recovers a crashed or failed runtime: cleans leftovers and starts a fresh
/// browser process. Never restores sessions (Stage 15 policy).
#[tauri::command]
pub async fn runtime_recover(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "runtime_id must not be empty",
        )));
    }
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || runtime.recover_runtime(&runtime_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "runtime recover task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn runtime_get(
    state: State<AppState>,
    runtime_id: String,
) -> Result<RuntimeDescriptor, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    state.runtime.get_runtime(&runtime_id).map_err(Into::into)
}

#[tauri::command]
pub fn runtime_list(state: State<AppState>) -> Result<Vec<RuntimeDescriptor>, KeresErrorDto> {
    Ok(state.runtime.list_runtimes())
}

#[tauri::command]
pub fn runtime_health(
    state: State<AppState>,
    runtime_id: String,
) -> Result<RuntimeHealth, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    state
        .runtime
        .get_runtime_health(&runtime_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn runtime_capabilities(
    state: State<AppState>,
    runtime_id: String,
) -> Result<RuntimeCapabilities, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    state
        .runtime
        .get_runtime_capabilities(&runtime_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn runtime_endpoint(
    state: State<AppState>,
    runtime_id: String,
) -> Result<RuntimeEndpoint, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    state
        .runtime
        .get_runtime_endpoint(&runtime_id)
        .map_err(Into::into)
}

/// Probes a live browser over its automation protocol (CDP for Chromium, BiDi
/// for Gecko) and returns a normalized status snapshot. Proves the automation
/// endpoint is live, not just the process. Routed through the protocol adapter
/// so callers never depend on CDP or BiDi shapes directly. Runs off the async
/// runtime (blocking HTTP/WS probe) via `spawn_blocking`.
#[tauri::command]
pub async fn runtime_cdp_status(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<crate::engines::protocol::ProtocolStatus, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    let endpoint = state
        .runtime
        .get_runtime_endpoint(&runtime_id)
        .map_err(KeresErrorDto::from)?;
    let adapter = crate::engines::protocol::adapter_for(Engine::Chromium);
    tauri::async_runtime::spawn_blocking(move || adapter.probe_status(&endpoint))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "cdp status task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}

/// Probes a live Gecko browser over WebDriver BiDi and returns a normalized
/// status snapshot, including its top-level browsing contexts. Routed through
/// the protocol adapter so callers never depend on BiDi shapes directly. Runs
/// off the async runtime via `spawn_blocking`.
#[tauri::command]
pub async fn runtime_bidi_status(
    state: State<'_, AppState>,
    runtime_id: String,
) -> Result<crate::engines::protocol::ProtocolStatus, KeresErrorDto> {
    if runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("runtime_id must not be empty"),
        ));
    }
    let endpoint = state
        .runtime
        .get_runtime_endpoint(&runtime_id)
        .map_err(KeresErrorDto::from)?;
    let adapter = crate::engines::protocol::adapter_for(Engine::Gecko);
    tauri::async_runtime::spawn_blocking(move || adapter.probe_status(&endpoint))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "bidi status task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}
