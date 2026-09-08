//! Human interactive recording IPC.

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::human::capture::{
    capture_script, drain_script, extract_preview_script, highlight_script,
};
use crate::human::playback::playback_recording_with_ai;
use crate::human::recording::HumanRecording;
use crate::state::AppState;

#[tauri::command]
pub fn human_recording_list(
    state: State<'_, AppState>,
) -> Result<Vec<HumanRecording>, KeresErrorDto> {
    state.human_recordings.list().map_err(Into::into)
}

#[tauri::command]
pub fn human_recording_get(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<HumanRecording, KeresErrorDto> {
    state
        .human_recordings
        .load(&recording_id)
        .map_err(Into::into)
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
        .map(|s| {
            s.meta
                .get("durationMs")
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0)
        })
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
    let fmt_label = if format == "excel" {
        "xlsx"
    } else {
        format.as_str()
    };

    // Find first configured provider (AI is optional — fallback to raw if none)
    let status = state.agents.providers().status();
    let configured = status.iter().find(|s| s.configured);
    let Some(cfg) = configured else {
        // No AI configured — return a heuristic formatted fallback so manual flow still works
        // JSON: wrap raw as single-field array; CSV/TXT: raw lines; XLSX: same as CSV
        return Ok(match fmt_label {
            "json" => {
                serde_json::to_string_pretty(&serde_json::json!([{"content": raw}])).unwrap_or(raw)
            }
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

    let resp = adapter
        .complete(&connection, req)
        .map_err(KeresErrorDto::from)?;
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
        _ => {
            return Err(
                KeresError::invalid_argument("format must be json, csv, xlsx, or txt").into(),
            )
        }
    };
    let base = request
        .filename
        .as_deref()
        .unwrap_or("keres-extract")
        .trim();
    let safe_base: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_base = if safe_base.is_empty() {
        "keres-extract".to_string()
    } else {
        safe_base.chars().take(48).collect()
    };
    let dir = state.storage.data_dir.join("extracts");
    std::fs::create_dir_all(&dir).map_err(|e| {
        KeresError::storage("unable to create extracts dir").with_context(e.to_string())
    })?;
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
                if row > 5000 {
                    break;
                }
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
                let b = std::fs::read(&path).map_err(|e| {
                    KeresError::storage("xlsx readback failed").with_context(e.to_string())
                })?;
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
        std::fs::write(&path, &bytes).map_err(|e| {
            KeresError::storage("unable to write extract file").with_context(e.to_string())
        })?;
    }
    Ok(SaveExtractResponse {
        path: path.to_string_lossy().to_string(),
        bytes: bytes.len(),
    })
}

#[derive(Debug, serde::Deserialize)]
pub struct AiRunRequest {
    pub prompt: String,
    /// Variable name -> value, substituted into {{var}} placeholders.
    #[serde(default)]
    pub variables: std::collections::HashMap<String, String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    /// Comma-separated output variable names (for distribution hints).
    pub output_vars: Option<String>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRunResponse {
    pub output: String,
    pub vars: std::collections::HashMap<String, String>,
}

/// Runs the AI once against a prompt (with recorder variables substituted) so
/// the user can preview results before committing an AI step. Never writes.
#[tauri::command]
pub fn human_ai_run(
    state: State<'_, AppState>,
    request: AiRunRequest,
) -> Result<AiRunResponse, KeresErrorDto> {
    let prompt_raw = request.prompt.trim().to_string();
    if prompt_raw.is_empty() {
        return Err(KeresError::invalid_argument("prompt is required").into());
    }
    // Substitute {{var}} placeholders with provided values
    let mut prompt = prompt_raw.clone();
    for (k, v) in &request.variables {
        prompt = prompt.replace(&format!("{{{{{k}}}}}"), v);
    }
    let output_vars_raw = request.output_vars.clone().unwrap_or_default();
    let output_vars = if output_vars_raw.trim().is_empty() {
        "output".to_string()
    } else {
        output_vars_raw
    };
    let status = state.agents.providers().status();
    let provider_hint = crate::human::playback::normalize_provider_hint(request.provider.clone());
    let model_hint = crate::human::playback::normalize_provider_hint(request.model.clone());
    let chosen = provider_hint
        .as_ref()
        .and_then(|id| {
            status
                .iter()
                .find(|s| s.provider_id.as_str() == id.as_str() && s.configured)
                .cloned()
        })
        .or_else(|| status.iter().find(|s| s.configured).cloned());

    let mut vars: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    let Some(cfg) = chosen else {
        // No provider connected: pause loudly instead of echoing the prompt.
        // An echo looks like a result and silently corrupts the workflow.
        return Err(
            KeresError::invalid_argument(crate::human::playback::AI_PROVIDER_REQUIRED_MSG).into(),
        );
    };
    let model = model_hint.unwrap_or_else(|| {
        cfg.models
            .first()
            .map(|m| m.id.clone())
            .unwrap_or_else(|| "gpt-4o-mini".to_string())
    });
    let conn = state
        .agents
        .providers()
        .connection_for_run(cfg.provider_id, &model)
        .map_err(|e| {
            KeresErrorDto::from(KeresError::internal(format!(
                "could not connect to the AI provider: {}",
                e.message
            )))
        })?;
    let adapter = state
        .agents
        .providers()
        .adapter(cfg.provider_id)
        .map_err(KeresErrorDto::from)?;
    let system = "You are a helper for Keres recorder. Respond ONLY with the requested value(s). If asked for multiple variables, return a JSON object mapping names to values. No markdown.";
    let user = format!("Variables available: {}\nTask: {}\nIf multiple outputs requested ({}), return JSON like {{\"var1\":\"value1\"}}. Otherwise return just the value.",
        serde_json::to_string(&request.variables).unwrap_or_else(|_| "{}".to_string()),
        prompt,
        if output_vars.is_empty() { "one" } else { output_vars.as_str() });
    let req = crate::agent::provider::ChatRequest {
        model: model.clone(),
        system: system.to_string(),
        messages: vec![crate::agent::provider::ChatMessage::user(user)],
        tools: Vec::new(),
        max_tokens: 2000,
        temperature: Some(0.2),
        timeout_secs: Some(45),
    };
    let resp = adapter.complete(&conn, req).map_err(|e| {
        KeresErrorDto::from(KeresError::internal(format!(
            "AI call failed: {}",
            e.message
        )))
    })?;
    let mut output = resp.text.unwrap_or_default().trim().to_string();
    if output.starts_with("```") {
        if let Some(start) = output.find('\n') {
            output = output[start + 1..].to_string();
        }
        if let Some(end) = output.rfind("```") {
            output = output[..end].to_string();
        }
        output = output.trim().to_string();
    }
    if output.is_empty() {
        return Err(KeresError::internal("AI returned an empty result").into());
    }

    // Distribute into vars
    let trimmed = output.trim().to_string();
    if output_vars.contains(',') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&trimmed) {
            if let Some(obj) = val.as_object() {
                for name in output_vars
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    if let Some(v) = obj.get(name) {
                        let sv = if v.is_string() {
                            v.as_str().unwrap_or("").to_string()
                        } else {
                            v.to_string().trim_matches('"').to_string()
                        };
                        vars.insert(name.to_string(), sv);
                    }
                }
            }
        }
        if vars.is_empty() {
            let parts: Vec<&str> = trimmed.split(',').collect();
            for (i, name) in output_vars.split(',').map(|s| s.trim()).enumerate() {
                if let Some(p) = parts.get(i) {
                    vars.insert(name.to_string(), p.trim().trim_matches('"').to_string());
                }
            }
        }
    } else {
        let name = output_vars.trim();
        let value = if let Ok(val) = serde_json::from_str::<serde_json::Value>(&trimmed) {
            if let Some(obj) = val.as_object() {
                if let Some(v) = obj.get(name).and_then(|x| x.as_str()) {
                    v.to_string()
                } else if obj.len() == 1 {
                    obj.values()
                        .next()
                        .and_then(|x| x.as_str())
                        .unwrap_or(&trimmed)
                        .to_string()
                } else {
                    trimmed.clone()
                }
            } else {
                trimmed.clone()
            }
        } else {
            trimmed.clone()
        };
        if !name.is_empty() {
            vars.insert(name.to_string(), value);
        }
    }

    Ok(AiRunResponse { output, vars })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreviewResponse {
    pub path: String,
    pub name: String,
    pub format: String,
    pub content: String,
}

/// Reads a user-picked file so the recorder can detect columns (csv/xlsx) or
/// keys (json) and show a preview. txt/csv/json read text; xlsx reads the
/// first sheet as CSV-like text via calamine.
#[tauri::command]
pub fn human_file_preview(path: String) -> Result<FilePreviewResponse, KeresErrorDto> {
    if path.trim().is_empty() {
        return Err(KeresError::invalid_argument("file path is empty").into());
    }
    let pb = std::path::PathBuf::from(&path);
    if !pb.exists() {
        return Err(KeresError::invalid_argument(format!("file not found: {path}")).into());
    }
    let name = pb
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.clone());
    let ext = pb
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let format = match ext.as_str() {
        "csv" => "csv",
        "json" => "json",
        "xlsx" | "xls" => "xlsx",
        _ => "txt",
    };

    let content = if format == "xlsx" {
        // Read first sheet (up to a bounded range) as CSV-ish text
        use calamine::Reader;
        let mut out = String::new();
        if let Ok(mut workbook) = calamine::open_workbook_auto(&pb) {
            if let Some(Ok(range)) = workbook.worksheet_range_at(0) {
                for (r_idx, row) in range.rows().enumerate().take(200) {
                    let line: Vec<String> = row.iter().map(|c| c.to_string()).collect();
                    out.push_str(&line.join(","));
                    out.push('\n');
                    if r_idx > 100 {
                        break;
                    }
                }
            }
        }
        out
    } else {
        std::fs::read_to_string(&pb).unwrap_or_default()
    };
    let capped: String = content.chars().take(30_000).collect();
    Ok(FilePreviewResponse {
        path,
        name,
        format: format.to_string(),
        content: capped,
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiFixDto {
    pub step_seq: u32,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanPlaybackResultDto {
    pub completed: usize,
    pub total: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    pub variables: std::collections::HashMap<String, String>,
    /// Where AI (or a resilience option) intervened: repaired selectors and
    /// skipped optional steps. Empty for runs that needed no help.
    #[serde(default)]
    pub ai_fixes: Vec<AiFixDto>,
    /// How many times the run restarted from step 1.
    #[serde(default)]
    pub restarts: usize,
}

fn to_playback_dto(
    result: crate::human::playback::HumanPlaybackResult,
    total: usize,
) -> HumanPlaybackResultDto {
    HumanPlaybackResultDto {
        completed: result.completed,
        total,
        failed_step: result.failed_step,
        error: result.error,
        variables: result.variables,
        restarts: result.restarts,
        ai_fixes: result
            .ai_fixes
            .into_iter()
            .map(|f| AiFixDto {
                step_seq: f.step_seq,
                kind: f.kind,
                detail: f.detail,
            })
            .collect(),
    }
}

#[tauri::command]
pub async fn human_recording_replay(
    state: State<'_, AppState>,
    recording_id: String,
    profile_id: Option<String>,
) -> Result<HumanPlaybackResultDto, KeresErrorDto> {
    log::info!("human replay: loading recording {recording_id}");
    let recording = state
        .human_recordings
        .load(&recording_id)
        .map_err(KeresErrorDto::from)?;
    let profile_id = profile_id.unwrap_or_else(|| recording.profile_id.clone());
    let profile = state
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    log::info!(
        "human replay: recording '{}' ({} steps), profile {}",
        recording.name,
        recording.steps.len(),
        profile_id
    );

    // Validate that the recording has steps to replay
    if recording.steps.is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "recording has no steps to replay",
        )));
    }

    // Ensure profile is running — launch if needed
    let runtime_id = if let Some(rid) = profile.runtime_id.clone() {
        log::info!("human replay: profile already running (runtime {rid})");
        rid
    } else {
        log::info!("human replay: launching profile {profile_id} ...");
        // Launch synchronously (spawn_blocking)
        let profiles = state.profiles.clone();
        let pid = profile_id.clone();
        tauri::async_runtime::spawn_blocking(move || profiles.launch(&pid))
            .await
            .map_err(|e| {
                KeresErrorDto::from(KeresError::internal(format!("launch task failed: {e}")))
            })?
            .map_err(KeresErrorDto::from)?;
        // Re-fetch
        let p = state
            .profiles
            .get(&profile_id)
            .map_err(KeresErrorDto::from)?;
        p.runtime_id
            .ok_or_else(|| KeresErrorDto::from(KeresError::internal("profile failed to launch")))?
    };

    // Reuse an existing active session for this runtime when one is already open
    // (e.g. the recorder's session), instead of always creating a new one. The
    // runtime allows a single active session, so creating a second one fails with
    // "already has an active session". Playback only closes a session it created.
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    let runtime_id_clone = runtime_id.clone();
    let sessions_for_lookup = sessions.clone();
    let (session, owns_session) = tauri::async_runtime::spawn_blocking(
        move || -> Result<(crate::session::model::SessionDescriptor, bool), KeresError> {
            let existing = sessions_for_lookup.list_sessions().into_iter().find(|s| {
                s.runtime_id == runtime_id_clone
                    && !matches!(
                        s.state,
                        crate::session::model::SessionState::Closed
                            | crate::session::model::SessionState::Failed
                    )
            });
            if let Some(existing) = existing {
                log::info!(
                    "human replay: reusing existing session {}",
                    existing.session_id
                );
                return Ok((existing, false));
            }
            log::info!("human replay: creating new session for runtime {runtime_id_clone}");
            let created = sessions_for_lookup.create_session(
                &runtime_id_clone,
                crate::session::model::SessionOwner::User { id: None },
            )?;
            Ok((created, true))
        },
    )
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("session task failed: {e}"))))?
    .map_err(KeresErrorDto::from)?;

    // Ensure at least one page. This resolves pages over the live protocol
    // connection (a blocking CDP/BiDi round-trip), so it must run on a blocking
    // worker — never directly on the async runtime thread (the CDP client's
    // `command()` explicitly forbids that and it deadlocks the runtime, leaving
    // playback stuck before the first step).
    let session_id_for_pages = session.session_id.clone();
    let sessions_for_pages = sessions.clone();
    let page_id = tauri::async_runtime::spawn_blocking(move || -> Result<String, KeresError> {
        let pages = sessions_for_pages.list_pages(&session_id_for_pages)?;
        if let Some(p) = pages.first() {
            return Ok(p.page_id.clone());
        }
        let p = sessions_for_pages.create_page(&session_id_for_pages)?;
        Ok(p.page_id.clone())
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("page task failed: {e}"))))?
    .map_err(KeresErrorDto::from)?;
    log::info!(
        "human replay: session {} page {} starting playback",
        session.session_id,
        page_id
    );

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
            &std::collections::HashMap::new(),
        )
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("playback panicked: {e}"))))?;

    // Close the session after playback only if we created it — never tear down
    // a pre-existing session (e.g. the recorder's) that the caller still owns.
    // Runs on a blocking worker: `close` does a blocking channel send.
    if owns_session {
        let sessions_for_close = sessions.clone();
        let session_id_for_close = session.session_id.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = sessions_for_close.close_session(&session_id_for_close);
        })
        .await
        .ok();
    }

    if let Some(step) = result.failed_step {
        log::info!(
            "human replay: finished completed={} failed_step={} error={:?} assists={}",
            result.completed,
            step,
            result.error,
            result.ai_fixes.len()
        );
        Ok(to_playback_dto(result, total))
    } else {
        log::info!(
            "human replay: finished completed={}/{} OK assists={}",
            result.completed,
            total,
            result.ai_fixes.len()
        );
        Ok(to_playback_dto(result, total))
    }
}

#[tauri::command]
#[allow(non_snake_case)]
pub async fn human_recording_replay_draft(
    state: State<'_, AppState>,
    profileId: String,
    steps: Vec<crate::human::recording::HumanStep>,
    name: Option<String>,
    aiFixBudget: Option<u32>,
) -> Result<HumanPlaybackResultDto, KeresErrorDto> {
    let profile_id = profileId;
    log::info!(
        "human draft replay: profile {} ({} steps)",
        profile_id,
        steps.len()
    );
    if steps.is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "no steps to replay",
        )));
    }
    let profile = state
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    let draft_name = name.unwrap_or_else(|| "draft-play".to_string());
    let mut recording = crate::human::recording::HumanRecording {
        recording_id: format!("hrec_draft_{}", crate::runtime::model::now_millis()),
        name: draft_name,
        profile_id: profile_id.clone(),
        engine: None,
        status: "completed".to_string(),
        schema_version: 2,
        created_at_ms: crate::runtime::model::now_millis(),
        updated_at_ms: crate::runtime::model::now_millis(),
        duration_ms: 0,
        ai_fix_budget: aiFixBudget,
        warnings: Vec::new(),
        steps: steps
            .into_iter()
            .enumerate()
            .map(|(i, mut s)| {
                s.seq = (i + 1) as u32;
                s
            })
            .collect(),
    };
    for (i, step) in recording.steps.iter_mut().enumerate() {
        step.seq = (i + 1) as u32;
    }
    let runtime_id = if let Some(rid) = profile.runtime_id.clone() {
        log::info!("human draft replay: profile already running (runtime {rid})");
        rid
    } else {
        log::info!("human draft replay: launching profile {profile_id} ...");
        let profiles = state.profiles.clone();
        let pid = profile_id.clone();
        tauri::async_runtime::spawn_blocking(move || profiles.launch(&pid))
            .await
            .map_err(|e| {
                KeresErrorDto::from(KeresError::internal(format!("launch task failed: {e}")))
            })?
            .map_err(KeresErrorDto::from)?;
        let p = state
            .profiles
            .get(&profile_id)
            .map_err(KeresErrorDto::from)?;
        p.runtime_id
            .ok_or_else(|| KeresErrorDto::from(KeresError::internal("profile failed to launch")))?
    };
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    let runtime_id_clone = runtime_id.clone();
    let sessions_for_lookup = sessions.clone();
    let (session, owns_session) = tauri::async_runtime::spawn_blocking(
        move || -> Result<(crate::session::model::SessionDescriptor, bool), KeresError> {
            let existing = sessions_for_lookup.list_sessions().into_iter().find(|s| {
                s.runtime_id == runtime_id_clone
                    && !matches!(
                        s.state,
                        crate::session::model::SessionState::Closed
                            | crate::session::model::SessionState::Failed
                    )
            });
            if let Some(existing) = existing {
                log::info!(
                    "human draft replay: reusing existing session {}",
                    existing.session_id
                );
                return Ok((existing, false));
            }
            log::info!("human draft replay: creating new session for runtime {runtime_id_clone}");
            let created = sessions_for_lookup.create_session(
                &runtime_id_clone,
                crate::session::model::SessionOwner::User { id: None },
            )?;
            Ok((created, true))
        },
    )
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("session task failed: {e}"))))?
    .map_err(KeresErrorDto::from)?;
    let session_id_for_pages = session.session_id.clone();
    let sessions_for_pages = sessions.clone();
    let page_id = tauri::async_runtime::spawn_blocking(move || -> Result<String, KeresError> {
        let pages = sessions_for_pages.list_pages(&session_id_for_pages)?;
        if let Some(p) = pages.first() {
            return Ok(p.page_id.clone());
        }
        let p = sessions_for_pages.create_page(&session_id_for_pages)?;
        Ok(p.page_id.clone())
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("page task failed: {e}"))))?
    .map_err(KeresErrorDto::from)?;
    log::info!(
        "human draft replay: session {} page {} starting playback",
        session.session_id,
        page_id
    );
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
            &std::collections::HashMap::new(),
        )
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("playback panicked: {e}"))))?;
    if owns_session {
        let sessions_for_close = sessions.clone();
        let session_id_for_close = session.session_id.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = sessions_for_close.close_session(&session_id_for_close);
        })
        .await
        .ok();
    }
    if let Some(step) = result.failed_step {
        log::info!(
            "human draft replay: finished completed={} failed_step={} error={:?} assists={}",
            result.completed,
            step,
            result.error,
            result.ai_fixes.len()
        );
        Ok(to_playback_dto(result, total))
    } else {
        log::info!(
            "human draft replay: finished completed={}/{} OK assists={}",
            result.completed,
            total,
            result.ai_fixes.len()
        );
        Ok(to_playback_dto(result, total))
    }
}
