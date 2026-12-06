//! Workspace management IPC (Stage 32 desktop surface).
//!
//! The account server owns organizations, workspaces, credits, and
//! availability. These commands are thin authenticated bridges: ids are
//! validated, responses are service metadata only, and tokens never leave
//! the Rust boundary.

use serde_json::Value;
use tauri::State;

use crate::errors::KeresErrorDto;
use crate::state::AppState;

#[tauri::command]
pub fn tenancy_list(state: State<'_, AppState>) -> Result<Value, KeresErrorDto> {
    state.auth.tenancy_list().map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_update_workspace(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    settings: Value,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_update_workspace(&org_id, &workspace_id, settings)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_set_availability(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    availability: Value,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_set_availability(&org_id, &workspace_id, availability)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_create_workspace(
    state: State<'_, AppState>,
    org_id: String,
    name: String,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_create_workspace(&org_id, &name)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_update_workspace_info(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    name: Option<String>,
    status: Option<String>,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_update_workspace_info(&org_id, &workspace_id, name.as_deref(), status.as_deref())
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_client_keys_list(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_client_keys_list(&org_id, &workspace_id)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_client_key_create(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    label: String,
    role: String,
    expires_in_days: Option<u64>,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_client_key_create(
            &org_id,
            &workspace_id,
            &label,
            &role,
            expires_in_days.unwrap_or(14),
        )
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_client_key_revoke(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    key_id: String,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_client_key_revoke(&org_id, &workspace_id, &key_id)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_client_seats_list(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_client_seats_list(&org_id, &workspace_id)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_client_seat_revoke(
    state: State<'_, AppState>,
    org_id: String,
    workspace_id: String,
    seat_id: String,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_client_seat_revoke(&org_id, &workspace_id, &seat_id)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn billing_catalog(state: State<'_, AppState>) -> Result<Value, KeresErrorDto> {
    state.auth.billing_catalog().map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn billing_summary(state: State<'_, AppState>, org_id: String) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .billing_summary(&org_id)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn billing_checkout(
    state: State<'_, AppState>,
    sku: String,
    quantity: Option<u64>,
    org_id: Option<String>,
) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .billing_checkout(&sku, quantity.unwrap_or(1), org_id.as_deref())
        .map(|url| serde_json::json!({ "url": url }))
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn tenancy_credits(state: State<'_, AppState>, org_id: String) -> Result<Value, KeresErrorDto> {
    state
        .auth
        .tenancy_credits(&org_id)
        .map_err(KeresErrorDto::from)
}
