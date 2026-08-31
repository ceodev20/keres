//! Session IPC commands (Stage 9).

use serde::Deserialize;
use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::session::model::{PageModel, SessionDescriptor, SessionOwner, SessionPermissions};
use crate::state::AppState;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionRequest {
    pub runtime_id: String,
    pub owner: SessionOwner,
}

fn validate_session_id(session_id: &str) -> Result<(), KeresErrorDto> {
    if session_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "session_id must not be empty",
        )));
    }
    Ok(())
}

#[tauri::command]
pub async fn session_create(
    state: State<'_, AppState>,
    request: CreateSessionRequest,
) -> Result<SessionDescriptor, KeresErrorDto> {
    if request.runtime_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "runtime_id must not be empty",
        )));
    }
    let sessions = state.sessions.clone();
    let owner = request.owner.clone();
    tauri::async_runtime::spawn_blocking(move || {
        sessions.create_session(&request.runtime_id, owner)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "session create task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub fn session_get(
    state: State<AppState>,
    session_id: String,
) -> Result<SessionDescriptor, KeresErrorDto> {
    validate_session_id(&session_id)?;
    state.sessions.get_session(&session_id).map_err(Into::into)
}

#[tauri::command]
pub fn session_list(state: State<AppState>) -> Result<Vec<SessionDescriptor>, KeresErrorDto> {
    Ok(state.sessions.list_sessions())
}

#[tauri::command]
pub fn session_close(state: State<AppState>, session_id: String) -> Result<(), KeresErrorDto> {
    validate_session_id(&session_id)?;
    state
        .sessions
        .close_session(&session_id)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn session_pages(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<PageModel>, KeresErrorDto> {
    validate_session_id(&session_id)?;
    let sessions = state.sessions.clone();
    tauri::async_runtime::spawn_blocking(move || sessions.list_pages(&session_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "session pages task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn session_create_page(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<PageModel, KeresErrorDto> {
    validate_session_id(&session_id)?;
    let sessions = state.sessions.clone();
    tauri::async_runtime::spawn_blocking(move || sessions.create_page(&session_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "session create page task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn session_close_page(
    state: State<'_, AppState>,
    session_id: String,
    page_id: String,
) -> Result<(), KeresErrorDto> {
    validate_session_id(&session_id)?;
    if page_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "page_id must not be empty",
        )));
    }
    let sessions = state.sessions.clone();
    tauri::async_runtime::spawn_blocking(move || sessions.close_page(&session_id, &page_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "session close page task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn session_activate_page(
    state: State<'_, AppState>,
    session_id: String,
    page_id: String,
) -> Result<(), KeresErrorDto> {
    validate_session_id(&session_id)?;
    if page_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "page_id must not be empty",
        )));
    }
    let sessions = state.sessions.clone();
    tauri::async_runtime::spawn_blocking(move || sessions.activate_page(&session_id, &page_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "session activate page task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Convenience: the default permission boundary for a given owner, exposed so
/// the frontend can preview what a session's owner may do.
#[tauri::command]
pub fn session_permissions_for_owner(
    owner: SessionOwner,
) -> Result<SessionPermissions, KeresErrorDto> {
    Ok(SessionPermissions::for_owner(&owner))
}
