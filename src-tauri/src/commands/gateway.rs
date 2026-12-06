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
    let workspace = state.workspace();
    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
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
    // Enterprise guard (Stage 18): AI-access configuration. The async work
    // cannot run inside the synchronous `guarded` wrapper, so enforcement
    // and audit are applied explicitly (same pattern as mcp_configure).
    if let Err(error) = state
        .workspace()
        .enterprise
        .enforce_local(crate::enterprise::Permission::SecurityManage, None)
    {
        state.workspace().enterprise.record_event(
            "security.gateway_configure",
            None,
            None,
            crate::enterprise::AuditResult::Denied,
            Some(error.message.clone()),
        );
        return Err(error.into());
    }
    let result = apply_gateway_updates(state.inner(), &updates)
        .await
        .map_err(KeresErrorDto::from);
    audit_outcome(state.inner(), "security.gateway_configure", &result);
    result
}

/// Applies gateway settings. Split out of the command body for the
/// enforce-then-audit pattern.
async fn apply_gateway_updates(
    state: &AppState,
    updates: &GatewayUpdates,
) -> Result<GatewayStatusDto, KeresError> {
    let workspace = state.workspace();
    let before = serde_json::to_value(&*workspace.config.read().map_err(|_| lock_poisoned())?)
        .map_err(|error| KeresError::internal(error.to_string()))?;
    let settings = {
        let mut config = workspace.config.write().map_err(|_| lock_poisoned())?;
        if let Some(enabled) = updates.enabled {
            config.gateway.enabled = enabled;
        }
        if let Some(port) = updates.port {
            config.gateway.port = port;
        }
        config.gateway.validate()?;
        let after = serde_json::to_value(&*config)
            .map_err(|error| KeresError::internal(error.to_string()))?;
        workspace.enterprise.check_config_change(&before, &after)?;
        workspace.config_manager.save(&config)?;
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
    .map_err(|error| KeresError::internal(format!("gateway apply task panicked: {error}")))??;

    let workspace = state.workspace();
    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
    Ok(state.gateway.status(&config))
}

/// Rotates the local gateway token. Verification always uses the active
/// token, so rotation invalidates outstanding clients immediately - by design.
#[tauri::command]
pub async fn gateway_rotate_token(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    guard_security_action(state.inner(), "security.gateway_rotate_token")
        .map_err(KeresErrorDto::from)?;
    let tokens = Arc::clone(&state.gateway.tokens);
    // rotate() yields the new token material: discard it here (never
    // returned over IPC, never logged, never audited).
    let result: Result<(), KeresErrorDto> =
        tauri::async_runtime::spawn_blocking(move || tokens.rotate().map(|_rotated_token| ()))
            .await
            .map_err(|error| {
                KeresErrorDto::from(KeresError::internal(format!(
                    "token rotate task panicked: {error}"
                )))
            })?
            .map_err(KeresErrorDto::from);
    audit_outcome(state.inner(), "security.gateway_rotate_token", &result);
    if result.is_ok() {
        log::info!("gateway token rotated via UI");
    }
    result
}

/// Reveals the current gateway token. Explicit user action only; the value is
/// shown for copy-paste into `@keres/playwright` configuration.
#[tauri::command]
pub async fn gateway_reveal_token(state: State<'_, AppState>) -> Result<String, KeresErrorDto> {
    guard_security_action(state.inner(), "security.gateway_reveal_token")
        .map_err(KeresErrorDto::from)?;
    let tokens = Arc::clone(&state.gateway.tokens);
    let result = tauri::async_runtime::spawn_blocking(move || tokens.token())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "token reveal task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from);
    audit_outcome(state.inner(), "security.gateway_reveal_token", &result);
    result
}

/// Toggles developer surfaces (ADR-070) and/or raw CDP/BiDi endpoint
/// disclosure. A disclosure control only - see stage12.md Phase F and
/// ADR-070. Both fields are optional so older frontends keep working.
#[tauri::command]
pub async fn dev_access_configure(
    state: State<'_, AppState>,
    show_endpoints: Option<bool>,
    developer_mode: Option<bool>,
) -> Result<(), KeresErrorDto> {
    guard_security_action(state.inner(), "security.dev_access").map_err(KeresErrorDto::from)?;
    let workspace = state.workspace();
    let result = (|| {
        {
            let mut config = workspace.config.write().map_err(|_| lock_poisoned())?;
            if let Some(show_endpoints) = show_endpoints {
                config.developer_access.show_endpoints = show_endpoints;
            }
            if let Some(developer_mode) = developer_mode {
                config.developer_access.developer_mode = developer_mode;
            }
            workspace
                .config_manager
                .save(&config)
                .map_err(|error| error.to_dto())?;
        }
        log::info!(
            "developer access updated (show_endpoints={:?}, developer_mode={:?})",
            show_endpoints,
            developer_mode
        );
        Ok(())
    })();
    audit_outcome(state.inner(), "security.dev_access", &result);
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
