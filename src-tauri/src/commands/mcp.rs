//! MCP IPC commands (Stage 11).
//!
//! Status, configuration, and token lifecycle for the local MCP server. The
//! bearer token is write-only over this surface: it is never returned by
//! status/config calls; an explicit user action (`mcp_reveal_token`) is
//! required to display it.

use serde::Deserialize;
use std::sync::Arc;
use tauri::State;

use crate::config::McpAccessPreset;
use crate::errors::{KeresError, KeresErrorDto};
use crate::mcp_app::McpStatusDto;
use crate::state::AppState;

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

#[tauri::command]
pub fn mcp_status(state: State<'_, AppState>) -> Result<McpStatusDto, KeresErrorDto> {
    let config = state.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.mcp.status(&config))
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct McpUpdates {
    pub enabled: Option<bool>,
    pub port: Option<u16>,
    pub preset: Option<McpAccessPreset>,
}

#[tauri::command]
pub async fn mcp_configure(
    state: State<'_, AppState>,
    updates: McpUpdates,
) -> Result<McpStatusDto, KeresErrorDto> {
    let settings = {
        let mut config = state.config.write().map_err(|_| lock_poisoned())?;
        if let Some(enabled) = updates.enabled {
            config.mcp.enabled = enabled;
        }
        if let Some(port) = updates.port {
            config.mcp.port = port;
        }
        if let Some(preset) = updates.preset {
            config.mcp.default_preset = preset;
        }
        config.mcp.validate()?;
        state
            .config_manager
            .save(&config)
            .map_err(|error| error.to_dto())?;
        log::info!(
            "mcp configuration updated (enabled={}, port={}, preset={})",
            config.mcp.enabled,
            config.mcp.port,
            config.mcp.default_preset.as_str()
        );
        config.mcp.clone()
    };

    // Start/stop off the UI thread: binding and keyring warm-up can block.
    let mcp = Arc::clone(&state.mcp);
    let apply_settings = settings.clone();
    tauri::async_runtime::spawn_blocking(move || mcp.apply_settings(&apply_settings))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "mcp apply task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)?;

    // One user choice governs both local automation interfaces (Stage 12):
    // keep the gateway's authorization in sync with the preset.
    state.gateway.core.set_preset(settings.default_preset);

    let config = state.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.mcp.status(&config))
}

/// Rotates the local bearer token. Verification always uses the active token,
/// so rotation invalidates outstanding clients immediately — by design.
#[tauri::command]
pub async fn mcp_rotate_token(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    let tokens = Arc::clone(&state.mcp.tokens);
    tauri::async_runtime::spawn_blocking(move || tokens.rotate())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token rotate task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)?;
    log::info!("mcp token rotated via UI");
    Ok(())
}

/// Reveals the current bearer token. Explicit user action only; the value is
/// shown in the UI for copy-paste into HTTP-based MCP clients.
#[tauri::command]
pub async fn mcp_reveal_token(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    let tokens = Arc::clone(&state.mcp.tokens);
    tauri::async_runtime::spawn_blocking(move || tokens.token())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token reveal task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}
