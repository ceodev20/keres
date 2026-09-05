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
    let compiled = state.compiled.clone();
    let enterprise = state.enterprise.clone();
    // Authorize against the SOURCE agent (a registered resource). Recordings
    // themselves are never registered in the enterprise resource registry, so
    // a Recording-scoped gate fails with UnknownResource ("does not exist").
    let recording = recordings
        .load(&recording_id)
        .map_err(KeresErrorDto::from)?;
    enterprise
        .enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Agent, &recording.agent_id)),
        )
        .map_err(KeresErrorDto::from)?;
    recordings
        .delete(&recording_id)
        .map_err(KeresErrorDto::from)?;
    compiled.delete(&recording_id).map_err(KeresErrorDto::from)
}

/// Replays a compiled recording LLM-free in a background worker.
#[tauri::command]
pub async fn recording_replay(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<ExecutionDescriptor, KeresErrorDto> {
    let service = state.agents.clone();
    let recordings = state.recordings.clone();
    let enterprise = state.enterprise.clone();
    log::info!("recording_replay requested for '{recording_id}'");
    tauri::async_runtime::spawn_blocking(move || {
        // Authorize against the source agent (a registered resource): the
        // replay executes under that agent's profile + permission model, so
        // AgentExecute on that agent is the correct gate (mirrors agent_run).
        let recording = recordings.load(&recording_id)?;
        enterprise.enforce_local(
            Permission::AgentExecute,
            Some((&ResourceKind::Agent, &recording.agent_id)),
        )?;
        let result = service.runtime.playback(&recording_id, None);
        match &result {
            Ok(descriptor) => log::info!(
                "recording_replay accepted: exec={}",
                descriptor.execution_id
            ),
            Err(error) => {
                log::error!(
                    "recording_replay refused: code={} message={}",
                    error.code,
                    error.message
                )
            }
        }
        result
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "recording replay task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
