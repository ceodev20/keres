//! Automation Gateway IPC commands (Stage 12).
//!
//! Status, configuration, and token lifecycle for the loopback WebSocket
//! surface used by `@keres/playwright`. The bearer token is write-only over
//! this surface: never returned by status/config; an explicit user action
//! (`gateway_reveal_token`) is required to display it.

use serde::Deserialize;
use std::sync::Arc;
use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::gateway_app::GatewayStatusDto;
use crate::state::AppState;

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

#[tauri::command]
pub fn gateway_status(state: State<'_, AppState>) -> Result<GatewayStatusDto, KeresErrorDto> {
    let config = state.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.gateway.status(&config))
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GatewayUpdates {
    pub enabled: Option<bool>,
    pub port: Option<u16>,
}

#[tauri::command]
pub async fn gateway_configure(
    state: State<'_, AppState>,
    updates: GatewayUpdates,
) -> Result<GatewayStatusDto, KeresErrorDto> {
    let settings = {
        let mut config = state.config.write().map_err(|_| lock_poisoned())?;
        if let Some(enabled) = updates.enabled {
            config.gateway.enabled = enabled;
        }
        if let Some(port) = updates.port {
            config.gateway.port = port;
        }
        config.gateway.validate()?;
        state
            .config_manager
            .save(&config)
            .map_err(|error| error.to_dto())?;
        log::info!(
            "gateway configuration updated (enabled={}, port={})",
            config.gateway.enabled,
            config.gateway.port
        );
        config.gateway.clone()
    };

    // Start/stop off the UI thread: binding and keyring warm-up can block.
    let gateway = Arc::clone(&state.gateway);
    let automation_events = state.automation.events();
    let session_events = state.sessions.events();
    tauri::async_runtime::spawn_blocking(move || {
        gateway.apply_settings(&settings, automation_events, session_events)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "gateway apply task panicked: {error}"
        )))
    })?
    .map_err(KeresErrorDto::from)?;

    let config = state.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.gateway.status(&config))
}

/// Rotates the local gateway token. Verification always uses the active
/// token, so rotation invalidates outstanding clients immediately — by design.
#[tauri::command]
pub async fn gateway_rotate_token(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    let tokens = Arc::clone(&state.gateway.tokens);
    tauri::async_runtime::spawn_blocking(move || tokens.rotate())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token rotate task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)?;
    log::info!("gateway token rotated via UI");
    Ok(())
}

/// Reveals the current gateway token. Explicit user action only; the value is
/// shown for copy-paste into `@keres/playwright` configuration.
#[tauri::command]
pub async fn gateway_reveal_token(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    let tokens = Arc::clone(&state.gateway.tokens);
    tauri::async_runtime::spawn_blocking(move || tokens.token())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token reveal task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Toggles developer-access disclosure (raw CDP/BiDi connection details in
/// the Runtimes UI). A disclosure control only — see stage12.md Phase F.
#[tauri::command]
pub async fn dev_access_configure(
    state: State<'_, AppState>,
    show_endpoints: bool,
) -> Result<(), KeresErrorDto> {
    {
        let mut config = state.config.write().map_err(|_| lock_poisoned())?;
        config.developer_access.show_endpoints = show_endpoints;
        state
            .config_manager
            .save(&config)
            .map_err(|error| error.to_dto())?;
    }
    log::info!("developer access disclosure updated (show_endpoints={show_endpoints})");
    Ok(())
}
