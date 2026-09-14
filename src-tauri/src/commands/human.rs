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

/// Truncated id for logs and user-facing notes: correlatable, useless to replay.
fn short_id(id: &str) -> String {
    let head: String = id.chars().take(6).collect();
    format!("{head}…")
}

/// Picks the page preview falls back to inside one session: the page the
/// user is looking at (Active first — background tabs are usually Ready —
/// then Ready) wins over session order. Browser UI pages (new-tab,
/// settings, …) are never picked: CDP cannot drive them and every op would
/// fail with a confusing session error. Same rule as the AI-step drift
/// guard. Pure, unit-tested.
pub(crate) fn prefer_live_page_id(pages: &[crate::session::model::PageModel]) -> Option<String> {
    use crate::session::model::{is_privileged_page_url, PageState};
    let drivable = |page: &&crate::session::model::PageModel| !is_privileged_page_url(&page.url);
    pages
        .iter()
        .filter(drivable)
        .find(|page| page.state == PageState::Active)
        .or_else(|| {
            pages
                .iter()
                .filter(drivable)
                .find(|page| matches!(page.state, PageState::Ready | PageState::Active))
        })
        .or_else(|| pages.iter().filter(drivable).next())
        .map(|page| page.page_id.clone())
}

/// Self-provisions a recorder session for preview when the profile's browser
/// is running but nothing is attached to it (fresh launch: no session exists
/// until someone creates one). Creates one user-owned session on the
/// profile's active runtime and binds its visible drivable page. Returns
/// `None` when there is no running runtime, no profile in context, no open
/// drivable page, or provisioning fails — the caller then stays honestly
/// page-blind. Never tears anything down; never opens tabs.
fn provision_preview_page(
    runtimes: &crate::runtime::manager::RuntimeManager,
    sessions: &crate::session::manager::SessionManager,
    profile_id: Option<&str>,
) -> Option<(String, String)> {
    let profile_id = profile_id.map(str::trim).filter(|id| !id.is_empty())?;
    let runtime = runtimes.find_active_runtime_for_profile(profile_id)?;
    let session = sessions
        .create_session(
            &runtime.runtime_id,
            crate::session::model::SessionOwner::User { id: None },
        )
        .ok()?;
    let pages = sessions.list_pages(&session.session_id).ok()?;
    let page_id = prefer_live_page_id(&pages)?;
    log::info!(
        "human preview: self-provisioned session on runtime {} (profile had no attached session)",
        runtime.runtime_id
    );
    Some((session.session_id, page_id))
}

/// Fallback page for preview when the editor sends no (or stale) ids but a
/// live browser sits open: the visible page of any Running runtime, skipping
/// closed/failed sessions. Same reuse policy as replay (existing sessions
/// are reused, never torn down) — preview and replay then agree even when
/// the editor and the browser disagree about which page is current.
fn fallback_live_page(
    runtimes: &crate::runtime::manager::RuntimeManager,
    sessions: &crate::session::manager::SessionManager,
) -> Option<(String, String)> {
    let running: Vec<String> = runtimes
        .list_runtimes()
        .into_iter()
        .filter(|runtime| runtime.state == crate::runtime::state::RuntimeState::Running)
        .map(|runtime| runtime.runtime_id)
        .collect();
    for descriptor in sessions.list_sessions() {
        if !running.contains(&descriptor.runtime_id) {
            continue;
        }
        if matches!(
            descriptor.state,
            crate::session::model::SessionState::Closed
                | crate::session::model::SessionState::Failed
        ) {
            continue;
        }
        if let Ok(pages) = sessions.list_pages(&descriptor.session_id) {
            if let Some(page_id) = prefer_live_page_id(&pages) {
                return Some((descriptor.session_id.clone(), page_id));
            }
        }
    }
    None
}

/// Decides whether preview gets page tools, with the concrete reason either
/// way — a bare true/false left users guessing which half was broken (no
/// session from the recorder? session unreachable? page closed?). Pure,
/// unit-tested; ids travel truncated.
pub(crate) fn preview_page_note(
    requested: Option<(&str, &str)>,
    pages: Result<Vec<String>, String>,
) -> (bool, Option<String>) {
    let Some((session_id, page_id)) = requested else {
        return (
            false,
            Some(
                "no usable live page — open a real website page in the profile browser \
                  (a blank new-tab page cannot be driven) and preview again"
                    .to_string(),
            ),
        );
    };
    match pages {
        Err(error) => (
            false,
            Some(format!(
                "could not reach the recorder session {} ({}) — relaunch the profile browser",
                short_id(session_id),
                error.chars().take(120).collect::<String>()
            )),
        ),
        Ok(live) if live.is_empty() => (
            false,
            Some(
                "the recorder session has no open pages — open a page in the profile browser, \
                 then preview again"
                    .to_string(),
            ),
        ),
        Ok(live) if live.iter().any(|id| id == page_id) => (true, None),
        Ok(live) => (
            false,
            Some(format!(
                "that recorder page is not open ({} live) — switch the recorder to an open page",
                live.len()
            )),
        ),
    }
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
    /// Preview-side copy of the step's delete toggle (`meta.allowDestructive`).
    /// Absent (old callers) means off — the safe default travels, not the flag.
    #[serde(default)]
    pub allow_destructive: Option<bool>,
    /// Profile in context (for local-data questions). Absent = machine-wide
    /// counts only.
    #[serde(default)]
    pub profile_id: Option<String>,
    /// Live recorder session + page: when both name a real open page, the
    /// preview gets the same page tools as replay (the user is watching
    /// that browser, so acting there is no surprise). Otherwise preview
    /// stays page-blind and says so.
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub page_id: Option<String>,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiRunResponse {
    pub output: String,
    pub vars: std::collections::HashMap<String, String>,
    /// One entry per connector call the preview made (`kind — detail`),
    /// so the step editor can show what the AI touched. Empty for
    /// text-only answers.
    #[serde(default)]
    pub connector_calls: Vec<String>,
    /// True when the preview named a real open recorder page and offered
    /// page tools. False = page-blind (no live session): the UI says so
    /// instead of letting the model pretend.
    pub page_attached: bool,
    /// Concrete reason when `page_attached` is false (which half failed:
    /// no session from the recorder, session unreachable, page closed).
    /// Absent when attached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_attach_note: Option<String>,
    /// Replay steps materialized from the AI's own browser actions
    /// (navigate/click/fill/press/scroll/switch + one page extract for a
    /// single answer). Present only when conversion is lossless — every call
    /// browser-kind with a stable form, no jumps, answers preserved —
    /// otherwise empty and the run stays AI-driven.
    #[serde(default)]
    pub materialized_steps: Vec<crate::human::playback::MaterializedStep>,
}

/// Runs the AI once against a prompt (with recorder variables substituted) so
/// the user can preview results before committing an AI step. Service and
/// file calls run exactly as they would on replay; page tools run too when
/// the editor names the live recorder page (otherwise preview stays
/// page-blind and says so). Preview and replay share
/// [`crate::human::playback::run_recorder_ai_step`], so a step that works
/// in one works in the other.
#[tauri::command]
pub async fn human_ai_run(
    state: State<'_, AppState>,
    request: AiRunRequest,
) -> Result<AiRunResponse, KeresErrorDto> {
    // Async (never blocking): the model round-trips plus tool calls take
    // seconds, and a sync command would freeze the window ("Not responding").
    // Everything blocking runs on a worker below; only pure validation here.
    if request.prompt.trim().is_empty() {
        return Err(KeresError::invalid_argument("prompt is required").into());
    }
    let providers = state.agents.providers();
    let composio = state.composio.clone();
    let storage = state.storage.clone();
    let automation = state.automation.clone();
    let sessions = state.sessions.clone();
    let runtimes = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Substitute {{var}} placeholders with provided values
        let mut prompt = request.prompt.trim().to_string();
        for (k, v) in &request.variables {
            prompt = prompt.replace(&format!("{{{{{k}}}}}"), v);
        }
        let output_vars_raw = request.output_vars.clone().unwrap_or_default();
        let output_vars = if output_vars_raw.trim().is_empty() {
            "output".to_string()
        } else {
            output_vars_raw
        };
        if !providers.status().iter().any(|s| s.configured) {
            // No provider connected: pause loudly instead of echoing the prompt.
            // An echo looks like a result and silently corrupts the workflow.
            return Err(KeresError::invalid_argument(
                crate::human::playback::AI_PROVIDER_REQUIRED_MSG,
            ));
        }
        let provider_hint =
            crate::human::playback::normalize_provider_hint(request.provider.clone());
        let model_hint = crate::human::playback::normalize_provider_hint(request.model.clone());
        // Preview is user-started, so the step's calls are user-authorized —
        // same standing as on replay. A live recorder page (when the editor
        // names a real open one) unlocks the same page tools as replay;
        // otherwise preview stays page-blind and says exactly why.
        let requested = request
            .session_id
            .as_deref()
            .zip(request.page_id.as_deref());
        let requested_live: Option<(String, String, Result<Vec<String>, String>)> =
            requested.map(|(session_id, page_id)| {
                let live = sessions.list_pages(session_id).map(|pages| {
                    pages
                        .iter()
                        .map(|page| page.page_id.clone())
                        .collect::<Vec<_>>()
                });
                (
                    session_id.to_string(),
                    page_id.to_string(),
                    live.map_err(|e| e.to_string()),
                )
            });
        let requested_valid = matches!(
            &requested_live,
            Some((_session_id, page_id, Ok(live))) if live.iter().any(|id| id == page_id)
        );
        // Editor ids win when valid; otherwise any live page (a running
        // browser the user can see) rather than a page-blind preview; and
        // when nothing is attached at all, self-provision a recorder session
        // on the profile's running browser — a freshly launched profile has
        // no session until something creates one, and the preview must not
        // punish the user for that. Later previews reuse the session via the
        // fallback above (same reuse policy as replay).
        let live_page: Option<(String, String)> = if requested_valid {
            let (session_id, page_id, _) = requested_live.clone().expect("checked");
            Some((session_id, page_id))
        } else {
            fallback_live_page(&runtimes, &sessions).or_else(|| {
                provision_preview_page(&runtimes, &sessions, request.profile_id.as_deref())
            })
        };
        let (page_attached, page_attach_note) = match (&requested_live, &live_page) {
            (_, Some(_)) => (true, None),
            (None, None) => preview_page_note(None, Ok(vec![])),
            (Some((session_id, page_id, live)), None) => {
                let live = match live {
                    Ok(ids) => Ok(ids.clone()),
                    Err(error) => Err(error.clone()),
                };
                preview_page_note(Some((session_id.as_str(), page_id.as_str())), live)
            }
        };
        let ctx = crate::human::playback::RecorderAiContext {
            ai: &providers,
            composio: Some(composio.as_ref()),
            automation: live_page.as_ref().map(|_| &*automation),
            sessions: Some(sessions.as_ref()),
            session_id: live_page
                .as_ref()
                .map(|(session_id, _)| session_id.as_str()),
            page_id: live_page.as_ref().map(|(_, page_id)| page_id.as_str()),
            storage: Some(&storage),
            profile_id: request.profile_id.as_deref(),
        };
        let outcome = crate::human::playback::run_recorder_ai_step(
            &ctx,
            &prompt,
            &output_vars,
            &request.variables,
            provider_hint,
            model_hint,
            0,
            0.2,
            request.allow_destructive.unwrap_or(false),
            None,
        );
        let vars: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        let Some(output) = outcome.text.filter(|text| !text.trim().is_empty()) else {
            // Surface the step's own failure note (which providers failed
            // and how) PLUS the calls it actually made, so the dialog shows
            // the whole story (navigate → snapshot → …) instead of shrugging.
            // Records are text-only excerpts: no secrets, no page content.
            // Per-call cap (not just a total): a 200-char snapshot outcome
            // must not eat the calls after it — the tail is the diagnosis.
            let trace: String = outcome
                .records
                .iter()
                .map(|record| {
                    format!(
                        "{} — {}",
                        record.kind,
                        record.detail.chars().take(100).collect::<String>()
                    )
                })
                .collect::<Vec<_>>()
                .join(" | ")
                .chars()
                .take(1500)
                .collect();
            let reason = outcome
                .error
                .unwrap_or_else(|| "AI returned an empty result".to_string());
            let message = if trace.is_empty() {
                reason
            } else {
                format!("{reason} Calls made: {trace}")
            };
            return Err(KeresError::internal(message));
        };
        let connector_calls = outcome
            .records
            .iter()
            .map(|record| format!("{} — {}", record.kind, record.detail))
            .collect();
        // Step materialization ("Add N steps instead"): lossless-only gate
        // (no jumps, no gaps, answers preserved) — otherwise the run stays
        // AI-driven rather than replaying half a flow.
        let record_kinds: Vec<String> = outcome
            .records
            .iter()
            .map(|record| record.kind.clone())
            .collect();
        let materialized_steps = crate::human::playback::materialization_gate(
            outcome.goto_seq,
            &record_kinds,
            &outcome.actions,
            &output_vars,
            &output,
        );
        Ok((
            output,
            vars,
            connector_calls,
            page_attached,
            page_attach_note,
            output_vars,
            materialized_steps,
        ))
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("preview panicked: {e}"))))?
    .map(
        |(
            output,
            mut vars,
            connector_calls,
            page_attached,
            page_attach_note,
            output_vars,
            materialized_steps,
        )| {
            distribute_preview_vars(&output, &output_vars, &mut vars);
            AiRunResponse {
                output,
                vars,
                connector_calls,
                page_attached,
                page_attach_note,
                materialized_steps,
            }
        },
    )
    .map_err(KeresErrorDto::from)
}

/// Splits preview output across the declared output names (same rules as
/// the recorder's own distribution): JSON objects unwrap by key, CSV splits
/// by position, anything else fills the single declared name. Pure.
fn distribute_preview_vars(
    output: &str,
    output_vars: &str,
    vars: &mut std::collections::HashMap<String, String>,
) {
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
    // "AI decides" steps can reach connected external services (Composio):
    // replay is user-started, so the step's calls are user-authorized.
    let composio = state.composio.clone();
    let storage = state.storage.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        playback_recording_with_ai(
            &recording_clone,
            &automation_clone,
            &sessions_clone,
            &session_id_clone,
            &page_id_clone,
            Some(ai_manager),
            &std::collections::HashMap::new(),
            Some(composio),
            Some(storage),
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
    // Same connector access as saved-recording replay: a draft's "AI
    // decides" steps may use connected external services.
    let composio = state.composio.clone();
    let storage = state.storage.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        playback_recording_with_ai(
            &recording_clone,
            &automation_clone,
            &sessions_clone,
            &session_id_clone,
            &page_id_clone,
            Some(ai_manager),
            &std::collections::HashMap::new(),
            Some(composio),
            Some(storage),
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

#[cfg(test)]
mod tests {
    use super::{prefer_live_page_id, preview_page_note};

    #[test]
    fn page_attach_names_the_failing_half() {
        // No session from the recorder at all.
        let (attached, note) = preview_page_note(None, Ok(vec![]));
        assert!(!attached);
        assert!(note.expect("note").contains("usable live page"));
        // Session unreachable (engine down, id stale, ...).
        let (attached, note) = preview_page_note(
            Some(("sess_abcdef123456", "page_1")),
            Err("SESSION_GONE: unknown session".to_string()),
        );
        assert!(!attached);
        let note = note.expect("note");
        assert!(note.contains("sess_a"));
        assert!(!note.contains("sess_abcdef123456"));
        // Session alive but empty / page closed.
        let (attached, note) = preview_page_note(Some(("s", "p")), Ok(vec![]));
        assert!(!attached);
        assert!(note.expect("note").contains("no open pages"));
        let (attached, note) = preview_page_note(
            Some(("s", "p9")),
            Ok(vec!["p1".to_string(), "p2".to_string()]),
        );
        assert!(!attached);
        assert!(note.expect("note").contains("2 live"));
        // Exact match attaches with no note.
        let (attached, note) = preview_page_note(
            Some(("s", "p2")),
            Ok(vec!["p1".to_string(), "p2".to_string()]),
        );
        assert!(attached);
        assert!(note.is_none());
    }

    #[test]
    fn prefer_live_page_id_chooses_the_visible_tab() {
        use crate::session::model::{PageModel, PageState};
        let page = |id: &str, state: PageState| PageModel {
            page_id: id.to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: format!("https://example.com/{id}"),
            title: id.to_string(),
            state,
            created_at_ms: 0,
        };
        // The visible tab wins over session order, even when it is not
        // first (a hand-opened tab rarely is pages[0]).
        let pages = vec![
            page("blank", PageState::Created),
            page("nairaland", PageState::Active),
            page("other", PageState::Ready),
        ];
        assert_eq!(prefer_live_page_id(&pages).as_deref(), Some("nairaland"));
        // No visible tab: first, like before. None: no pages.
        let pages = vec![page("a", PageState::Loading), page("b", PageState::Created)];
        assert_eq!(prefer_live_page_id(&pages).as_deref(), Some("a"));
        let empty: Vec<PageModel> = vec![];
        assert!(prefer_live_page_id(&empty).is_none());
    }

    #[test]
    fn prefer_live_page_id_skips_privileged_pages() {
        use crate::session::model::{PageModel, PageState};
        let page = |id: &str, url: &str, state: PageState| PageModel {
            page_id: id.to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: url.to_string(),
            title: id.to_string(),
            state,
            created_at_ms: 0,
        };
        // An Active new-tab must NOT win over a Ready website: CDP cannot
        // drive browser UI pages, so parking there fails every op.
        let pages = vec![
            page("nt", "chrome://newtab/", PageState::Active),
            page("site", "https://example.com/", PageState::Ready),
        ];
        assert_eq!(prefer_live_page_id(&pages).as_deref(), Some("site"));
        // Only privileged pages: no usable page (the caller says to open a
        // real page instead of attaching to an undrivable one).
        let pages = vec![page("nt", "chrome://newtab/", PageState::Active)];
        assert!(prefer_live_page_id(&pages).is_none());
    }
}
