//! Automation IPC commands (Stage 10).
//!
//! A single typed command (`automation_execute`) carries the full structured
//! operation enum, plus convenience commands for capabilities, dialogs, and
//! cancellation. This keeps the IPC surface small while remaining strictly
//! typed — never a generic stringly-typed executor (AGENTS.md §15).

use serde::Deserialize;
use tauri::State;

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationRequest, DialogInfo};
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationExecuteRequest {
    pub session_id: String,
    pub action_id: Option<String>,
    pub operation: crate::automation::model::AutomationOperation,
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
pub async fn automation_execute(
    state: State<'_, AppState>,
    request: AutomationExecuteRequest,
) -> Result<ActionResult, KeresErrorDto> {
    validate_session_id(&request.session_id)?;
    let automation = state.automation.clone();
    let inner = AutomationRequest {
        session_id: request.session_id,
        action_id: request.action_id,
        operation: request.operation,
    };
    tauri::async_runtime::spawn_blocking(move || automation.execute(inner))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "automation execute task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub fn automation_capabilities(
    state: State<AppState>,
    session_id: String,
) -> Result<AutomationCapabilities, KeresErrorDto> {
    validate_session_id(&session_id)?;
    state
        .automation
        .capabilities(&session_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn automation_open_dialogs(
    state: State<AppState>,
    session_id: String,
) -> Result<Vec<DialogInfo>, KeresErrorDto> {
    validate_session_id(&session_id)?;
    state
        .automation
        .open_dialogs(&session_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn automation_cancel(state: State<AppState>, action_id: String) -> Result<(), KeresErrorDto> {
    if action_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "action_id must not be empty",
        )));
    }
    state.automation.cancel(&action_id).map_err(Into::into)
}
