//! Human interactive recording IPC.

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::human::capture::{capture_script, drain_script, extract_preview_script, highlight_script};
use crate::human::playback::{playback_recording, playback_recording_with_ai};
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

#[derive(Debug, serde::Deserialize)]
pub struct AiCleanRequest {
    pub raw_text: String,
    pub prompt: String,
    pub format: String,
}

#[tauri::command]
pub fn human_ai_clean(
    state: State<'_, AppState>,
    request: AiCleanRequest,
) -> Result<String, KeresErrorDto> {
    let raw = request.raw_text.trim().to_string();
    let prompt = request.prompt.trim().to_string();
    if raw.is_empty() {
        return Err(KeresError::invalid_argument("page content is empty").into());
    }
    if prompt.is_empty() {
        return Err(KeresError::invalid_argument("prompt is required").into());
    }
    let format = request.format.to_lowercase();
    if !["json", "csv", "xlsx", "excel", "txt"].contains(&format.as_str()) {
        return Err(KeresError::invalid_argument("format must be json, csv, xlsx, or txt").into());
    }
    let fmt_label = if format == "excel" { "xlsx" } else { format.as_str() };

    // Find first configured provider (AI is optional — fallback to raw if none)
    let status = state.agents.providers().status();
    let configured = status.iter().find(|s| s.configured);
    let Some(cfg) = configured else {
        // No AI configured — return a heuristic formatted fallback so manual flow still works
        // JSON: wrap raw as single-field array; CSV/TXT: raw lines; XLSX: same as CSV
        return Ok(match fmt_label {
            "json" => serde_json::to_string_pretty(&serde_json::json!([{"content": raw}])).unwrap_or(raw),
            "csv" | "xlsx" => {
                // naive csv: one column
                let mut out = String::from("content\n");
                for line in raw.lines() {
                    let escaped = line.replace('"', "\"\"");
                    out.push('"');
                    out.push_str(&escaped);
                    out.push_str("\"\n");
                }
                out
            }
            _ => raw,
        });
    };

    let provider_kind = cfg.provider_id;
    let model = cfg
        .models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let connection = state
        .agents
        .providers()
        .connection_for_run(provider_kind, &model)
        .map_err(KeresErrorDto::from)?;
    let adapter = state
        .agents
        .providers()
        .adapter(provider_kind)
        .map_err(KeresErrorDto::from)?;

    // Cap raw to keep prompt within context
    let capped = if raw.len() > 12000 {
        format!("{}…[truncated {} chars]", &raw[..12000], raw.len() - 12000)
    } else {
        raw
    };

    let system = format!(
        "You are a precise data extractor for Keres Browser. Extract exactly what the user asks from the page content and output ONLY valid {fmt_label} — no markdown, no explanation. For json produce an array of objects; for csv produce header + rows; for xlsx produce csv-compatible text; for txt produce cleaned plain text."
    );
    let user = format!(
        "Page content:\n{capped}\n\nTask: {prompt}\nRequired format: {fmt_label}\nReturn only the {fmt_label}."
    );

    let req = crate::agent::provider::ChatRequest {
        model: model.clone(),
        system,
        messages: vec![crate::agent::provider::ChatMessage::user(user)],
        tools: Vec::new(),
        max_tokens: 4000,
        temperature: Some(0.2),
        timeout_secs: Some(60),
    };

    let resp = adapter.complete(&connection, req).map_err(KeresErrorDto::from)?;
    let mut text = resp.text.unwrap_or_default().trim().to_string();
    // Strip accidental markdown fences
    if text.starts_with("```") {
        if let Some(start) = text.find('\n') {
            text = text[start + 1..].to_string();
        }
        if let Some(end) = text.rfind("```") {
            text = text[..end].to_string();
        }
        text = text.trim().to_string();
    }
    if text.is_empty() {
        return Err(KeresError::internal("AI returned empty result").into());
    }
    Ok(text)
}

#[derive(Debug, serde::Deserialize)]
pub struct SaveExtractRequest {
    pub content: String,
    pub format: String,
    pub filename: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct SaveExtractResponse {
    pub path: String,
    pub bytes: usize,
}

#[tauri::command]
pub fn human_save_extract_file(
    state: State<'_, AppState>,
    request: SaveExtractRequest,
) -> Result<SaveExtractResponse, KeresErrorDto> {
    let content = request.content;
    if content.trim().is_empty() {
        return Err(KeresError::invalid_argument("content is empty").into());
    }
    let format = request.format.to_lowercase();
    let ext = match format.as_str() {
        "json" => "json",
        "csv" => "csv",
        "xlsx" | "excel" => "xlsx",
        "txt" => "txt",
        _ => return Err(KeresError::invalid_argument("format must be json, csv, xlsx, or txt").into()),
    };
    let base = request
        .filename
        .as_deref()
        .unwrap_or("keres-extract")
        .trim();
    let safe_base: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let safe_base = if safe_base.is_empty() {
        "keres-extract".to_string()
    } else {
        safe_base.chars().take(48).collect()
    };
    let dir = state.storage.data_dir.join("extracts");
    std::fs::create_dir_all(&dir)
        .map_err(|e| KeresError::storage("unable to create extracts dir").with_context(e.to_string()))?;
    let stamp = crate::runtime::model::now_millis();
    let filename = format!("{safe_base}_{stamp}.{ext}");
    let path = dir.join(&filename);

    let bytes: Vec<u8> = if ext == "xlsx" {
        // Convert CSV/text to real XLSX via rust_xlsxwriter when AI returned CSV-like text
        // Heuristic: if content looks like CSV (commas/newlines), parse and write; else write as single column
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        let mut row: u32 = 0;
        // Try CSV parse
        let mut csv_ok = false;
        if content.contains(',') || content.contains('\n') {
            let mut rdr = csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_reader(content.as_bytes());
            for rec in rdr.records().flatten() {
                for (col, field) in rec.iter().enumerate() {
                    let _ = sheet.write_string(row, col as u16, field);
                }
                row += 1;
                csv_ok = true;
                if row > 5000 { break; }
            }
        }
        if !csv_ok {
            for (i, line) in content.lines().enumerate().take(5000) {
                let _ = sheet.write_string(i as u32, 0, line);
            }
        }
        // Workbook save writes directly to path
        match workbook.save(&path) {
            Ok(_) => {
                let b = std::fs::read(&path)
                    .map_err(|e| KeresError::storage("xlsx readback failed").with_context(e.to_string()))?;
                return Ok(SaveExtractResponse {
                    path: path.to_string_lossy().to_string(),
                    bytes: b.len(),
                });
            }
            Err(_) => content.into_bytes(),
        }
    } else {
        content.into_bytes()
    };

    // For non-xlsx (or xlsx fallback) write directly
    if !path.exists() {
        std::fs::write(&path, &bytes)
            .map_err(|e| KeresError::storage("unable to write extract file").with_context(e.to_string()))?;
    }
    Ok(SaveExtractResponse {
        path: path.to_string_lossy().to_string(),
        bytes: bytes.len(),
    })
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
    let ai_manager = state.agents.providers();
    let result = tauri::async_runtime::spawn_blocking(move || {
        playback_recording_with_ai(
            &recording_clone,
            &automation_clone,
            &sessions_clone,
            &session_id_clone,
            &page_id_clone,
            Some(ai_manager),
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
