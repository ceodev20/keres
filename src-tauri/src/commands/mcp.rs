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
use crate::enterprise::{AuditResult, Permission};
use crate::errors::{KeresError, KeresErrorDto};
use crate::mcp_app::McpStatusDto;
use crate::state::AppState;

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

#[tauri::command]
pub fn mcp_status(state: State<'_, AppState>) -> Result<McpStatusDto, KeresErrorDto> {
    let workspace = state.workspace();
    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.mcp.status(&config))
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct McpUpdates {
    pub enabled: Option<bool>,
    pub port: Option<u16>,
    pub preset: Option<McpAccessPreset>,
    pub workflow_authoring: Option<bool>,
}

#[tauri::command]
pub async fn mcp_configure(
    state: State<'_, AppState>,
    updates: McpUpdates,
) -> Result<McpStatusDto, KeresErrorDto> {
    // Enterprise guard (Stage 18): AI-access configuration is security
    // administration. Async work cannot run inside the synchronous
    // `guarded` wrapper, so enforcement + audit are applied explicitly.
    if let Err(error) = state
        .workspace()
        .enterprise
        .enforce_local(Permission::SecurityManage, None)
    {
        state.workspace().enterprise.record_event(
            "security.mcp_configure",
            None,
            None,
            AuditResult::Denied,
            Some(error.message.clone()),
        );
        return Err(error.into());
    }
    match apply_mcp_updates(state.inner(), &updates).await {
        Ok(status) => {
            state.workspace().enterprise.record_event(
                "security.mcp_configure",
                None,
                None,
                AuditResult::Allowed,
                None,
            );
            Ok(status)
        }
        Err(error) => {
            state.workspace().enterprise.record_event(
                "security.mcp_configure",
                None,
                None,
                AuditResult::Failed,
                Some(error.message.clone()),
            );
            Err(error.into())
        }
    }
}

/// Applies MCP settings + propagates the preset to the gateway. Split out of
/// the command body so it can run inside the enterprise `guarded` wrapper.
async fn apply_mcp_updates(
    state: &AppState,
    updates: &McpUpdates,
) -> Result<McpStatusDto, KeresError> {
    let workspace = state.workspace();
    let before = serde_json::to_value(&*workspace.config.read().map_err(|_| lock_poisoned())?)
        .map_err(|error| KeresError::internal(error.to_string()))?;
    let settings = {
        let mut config = workspace.config.write().map_err(|_| lock_poisoned())?;
        if let Some(enabled) = updates.enabled {
            config.mcp.enabled = enabled;
        }
        if let Some(port) = updates.port {
            config.mcp.port = port;
        }
        if let Some(preset) = updates.preset {
            config.mcp.default_preset = preset;
        }
        if let Some(workflow_authoring) = updates.workflow_authoring {
            config.mcp.workflow_authoring = workflow_authoring;
        }
        config.mcp.validate()?;
        let after = serde_json::to_value(&*config)
            .map_err(|error| KeresError::internal(error.to_string()))?;
        workspace.enterprise.check_config_change(&before, &after)?;
        workspace.config_manager.save(&config)?;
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
        .map_err(|error| KeresError::internal(format!("mcp apply task panicked: {error}")))??;

    // One user choice governs both local automation interfaces (Stage 12):
    // keep the gateway's authorization in sync with the preset.
    state.gateway.core.set_preset(settings.default_preset);

    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.mcp.status(&config))
}

/// Rotates the local bearer token. Verification always uses the active token,
/// so rotation invalidates outstanding clients immediately - by design.
#[tauri::command]
pub async fn mcp_rotate_token(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    guard_security_action(state.inner(), "security.mcp_rotate_token")
        .map_err(KeresErrorDto::from)?;
    let tokens = Arc::clone(&state.mcp.tokens);
    // rotate() yields the new token material: discard it here. The audit
    // event records THAT rotation happened - never any token value.
    let result: Result<(), KeresErrorDto> =
        tauri::async_runtime::spawn_blocking(move || tokens.rotate().map(|_rotated_token| ()))
            .await
            .map_err(|error| {
                KeresErrorDto::from(KeresError::internal(format!(
                    "token rotate task panicked: {error}"
                )))
            })?
            .map_err(KeresErrorDto::from);
    audit_outcome(state.inner(), "security.mcp_rotate_token", &result);
    if result.is_ok() {
        log::info!("mcp token rotated via UI");
    }
    result
}

/// Reveals the current bearer token. Explicit user action only; the value is
/// shown in the UI for copy-paste into HTTP-based MCP clients.
#[tauri::command]
pub async fn mcp_reveal_token(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    guard_security_action(state.inner(), "security.mcp_reveal_token")
        .map_err(KeresErrorDto::from)?;
    let tokens = Arc::clone(&state.mcp.tokens);
    let result = tauri::async_runtime::spawn_blocking(move || tokens.token())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token reveal task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from);
    audit_outcome(state.inner(), "security.mcp_reveal_token", &result);
    // The audit event records THAT a reveal happened - never the value.
    result
}

/// Enterprise enforcement for security-manage actions (fail closed).
fn guard_security_action(state: &AppState, action: &'static str) -> Result<(), KeresError> {
    match state
        .workspace()
        .enterprise
        .enforce_local(crate::enterprise::Permission::SecurityManage, None)
    {
        Ok(()) => Ok(()),
        Err(error) => {
            state.workspace().enterprise.record_event(
                action,
                None,
                None,
                crate::enterprise::AuditResult::Denied,
                Some(error.message.clone()),
            );
            Err(error)
        }
    }
}

/// Records the outcome of an already-enforced async action. The error's
/// message is metadata (it never contains secrets by repo convention).
fn audit_outcome<T>(state: &AppState, action: &'static str, result: &Result<T, KeresErrorDto>) {
    let (audit_result, detail) = match result {
        Ok(_) => (crate::enterprise::AuditResult::Allowed, None),
        Err(error) => (
            crate::enterprise::AuditResult::Failed,
            Some(error.message.clone()),
        ),
    };
    state
        .workspace()
        .enterprise
        .record_event(action, None, None, audit_result, detail);
}
