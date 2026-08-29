//! Recording IPC commands (recording/playback stage).
//!
//! List/get/delete are read surfaces over the compiled task recordings;
//! replay starts an LLM-free execution through the agent runtime's `playback`
//! entry (same running-map + ExecutionRecord persistence as agent runs, so
//! the task system and the UI poll completions identically).

use tauri::State;

use crate::agent::recording::TaskRecording;
use crate::agent::runtime::ExecutionDescriptor;
use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

#[tauri::command]
pub fn recording_list(state: State<'_, AppState>) -> Result<Vec<TaskRecording>, KeresErrorDto> {
    state.recordings.list().map_err(Into::into)
}

#[tauri::command]
pub fn recording_get(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<TaskRecording, KeresErrorDto> {
    state.recordings.load(&recording_id).map_err(Into::into)
}

#[tauri::command]
pub fn recording_delete(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<bool, KeresErrorDto> {
    let recordings = state.recordings.clone();
    let enterprise = state.enterprise.clone();
    let id = recording_id.clone();
    enterprise
        .enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Recording, &id)),
        )
        .map_err(KeresErrorDto::from)?;
    recordings.delete(&recording_id).map_err(Into::into)
}

/// Replays a compiled recording LLM-free in a background worker.
#[tauri::command]
pub async fn recording_replay(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<ExecutionDescriptor, KeresErrorDto> {
    let service = state.agents.clone();
    let enterprise = state.enterprise.clone();
    let id = recording_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Recording, &id)),
        )?;
        service.runtime.playback(&recording_id, None)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "recording replay task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
