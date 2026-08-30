//! Human interactive recording IPC.

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::human::capture::{capture_script, drain_script, extract_preview_script, highlight_script};
use crate::human::playback::playback_recording;
use crate::human::recording::HumanRecording;
use crate::state::AppState;

#[tauri::command]
pub fn human_recording_list(state: State<'_, AppState>) -> Result<Vec<HumanRecording>, KeresErrorDto> {
    state.human_recordings.list().map_err(Into::into)
}

#[tauri::command]
pub fn human_recording_get(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<HumanRecording, KeresErrorDto> {
    state.human_recordings.load(&recording_id).map_err(Into::into)
}

#[tauri::command]
pub fn human_recording_save(
    state: State<'_, AppState>,
    recording: HumanRecording,
) -> Result<HumanRecording, KeresErrorDto> {
    if recording.steps.is_empty() {
        return Err(KeresError::invalid_argument("recording has no steps").into());
    }
    if recording.name.trim().is_empty() {
        return Err(KeresError::invalid_argument("recording needs a name").into());
    }
    // Validate profile exists
    state
        .profiles
        .get(&recording.profile_id)
        .map_err(|_| KeresError::invalid_argument("profile not found"))?;
    let mut to_save = recording;
    to_save.updated_at_ms = crate::runtime::model::now_millis();
    to_save.duration_ms = to_save
        .steps
        .iter()
        .map(|s| s.meta.get("durationMs").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0))
        .sum();
    to_save.status = "completed".to_string();
    // Re-sequence
    for (i, step) in to_save.steps.iter_mut().enumerate() {
        step.seq = (i + 1) as u32;
    }
    state
        .human_recordings
        .save(&to_save)
        .map_err(KeresErrorDto::from)?;
    Ok(to_save)
}

#[tauri::command]
pub fn human_recording_delete(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<bool, KeresErrorDto> {
    state
        .human_recordings
        .delete(&recording_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn human_recording_capture_script() -> String {
    capture_script()
}

#[tauri::command]
pub fn human_recording_drain_script() -> String {
    drain_script()
}

#[tauri::command]
pub fn human_recording_extract_preview_script(selector: String, attribute: String) -> String {
    extract_preview_script(&selector, &attribute)
}

#[tauri::command]
pub fn human_recording_highlight_script(selector: String) -> String {
    highlight_script(&selector)
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct HumanPlaybackRequest {
    pub recording_id: String,
    pub profile_id: Option<String>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanPlaybackResultDto {
    pub completed: usize,
    pub total: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    pub variables: std::collections::HashMap<String, String>,
}

#[tauri::command]
pub async fn human_recording_replay(
    state: State<'_, AppState>,
    recording_id: String,
    profile_id: Option<String>,
) -> Result<HumanPlaybackResultDto, KeresErrorDto> {
    let recording = state.human_recordings.load(&recording_id).map_err(KeresErrorDto::from)?;
    let profile_id = profile_id.unwrap_or_else(|| recording.profile_id.clone());
    let profile = state.profiles.get(&profile_id).map_err(KeresErrorDto::from)?;

    // Ensure profile is running — launch if needed
    let runtime_id = if let Some(rid) = profile.runtime_id.clone() {
        rid
    } else {
        // Launch synchronously (spawn_blocking)
        let profiles = state.profiles.clone();
        let pid = profile_id.clone();
        tauri::async_runtime::spawn_blocking(move || profiles.launch(&pid))
            .await
            .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("launch task failed: {e}"))))?
            .map_err(KeresErrorDto::from)?;
        // Re-fetch
        let p = state.profiles.get(&profile_id).map_err(KeresErrorDto::from)?;
        p.runtime_id.ok_or_else(|| {
            KeresErrorDto::from(KeresError::internal("profile failed to launch"))
        })?
    };

    // Create a session for playback
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    let runtime_id_clone = runtime_id.clone();
    let sessions_for_create = sessions.clone();

    let session = tauri::async_runtime::spawn_blocking(move || {
        sessions_for_create.create_session(&runtime_id_clone, crate::session::model::SessionOwner::User { id: None })
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("session task failed: {e}"))))?
    .map_err(KeresErrorDto::from)?;

    // Ensure at least one page
    let page_id = {
        let pages = sessions.list_pages(&session.session_id).map_err(KeresErrorDto::from)?;
        if let Some(p) = pages.first() {
            p.page_id.clone()
        } else {
            let p = sessions.create_page(&session.session_id).map_err(KeresErrorDto::from)?;
            p.page_id.clone()
        }
    };

    let total = recording.steps.len();

    let recording_clone = recording.clone();
    let automation_clone = automation.clone();
    let sessions_clone = sessions.clone();
    let session_id_clone = session.session_id.clone();
    let page_id_clone = page_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        playback_recording(
            &recording_clone,
            &automation_clone,
            &sessions_clone,
            &session_id_clone,
            &page_id_clone,
        )
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("playback panicked: {e}"))))?;

    // Close session after playback (best-effort)
    let _ = sessions.close_session(&session.session_id);

    if let Some(step) = result.failed_step {
        Ok(HumanPlaybackResultDto {
            completed: result.completed,
            total,
            failed_step: Some(step),
            error: result.error,
            variables: result.variables,
        })
    } else {
        Ok(HumanPlaybackResultDto {
            completed: result.completed,
            total,
            failed_step: None,
            error: None,
            variables: result.variables,
        })
    }
}
