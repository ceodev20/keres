//! Tauri IPC facade for the shared workflow authoring service (ADR-100).
//! The desktop Task Studio and MCP tools operate on the same backend drafts;
//! these commands let the UI load drafts and keep its edits in sync.

use serde_json::{json, Value};
use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

fn call(state: &AppState, method: &str, args: Value) -> Result<Value, KeresErrorDto> {
    let workspace = state.workspace();
    workspace
        .authoring
        .dispatch(method, args)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn workflow_authoring_draft_list(state: State<'_, AppState>) -> Result<Value, KeresErrorDto> {
    call(&state, "workflow_draft_list", json!({}))
}

#[tauri::command]
pub fn workflow_authoring_draft_get(
    state: State<'_, AppState>,
    draft_id: String,
) -> Result<Value, KeresErrorDto> {
    call(&state, "workflow_draft_get", json!({ "draftId": draft_id }))
}

#[tauri::command]
pub fn workflow_authoring_draft_update_steps(
    state: State<'_, AppState>,
    draft_id: String,
    expected_revision: Option<u64>,
    steps: Vec<crate::human::recording::HumanStep>,
) -> Result<Value, KeresErrorDto> {
    call(
        &state,
        "workflow_draft_update",
        json!({
            "draftId": draft_id,
            "expectedRevision": expected_revision,
            "steps": steps,
        }),
    )
}

#[tauri::command]
pub fn workflow_authoring_capture_control(
    state: State<'_, AppState>,
    draft_id: String,
    action: String,
) -> Result<Value, KeresErrorDto> {
    let method = match action.as_str() {
        "pause" => "workflow_capture_pause",
        "resume" => "workflow_capture_resume",
        "stop" => "workflow_capture_stop",
        other => {
            return Err(KeresErrorDto::from(KeresError::invalid_argument(format!(
                "unknown capture action '{other}'"
            ))))
        }
    };
    call(&state, method, json!({ "draftId": draft_id }))
}

#[tauri::command]
pub fn workflow_authoring_draft_update(
    state: State<'_, AppState>,
    draft_id: String,
    expected_revision: Option<u64>,
    patch: Value,
) -> Result<Value, KeresErrorDto> {
    let mut args = patch;
    if let Some(object) = args.as_object_mut() {
        object.insert("draftId".to_string(), json!(draft_id));
        if let Some(revision) = expected_revision {
            object.insert("expectedRevision".to_string(), json!(revision));
        }
    }
    call(&state, "workflow_draft_update", args)
}
