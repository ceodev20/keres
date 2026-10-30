//! Human interactive recording IPC.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, State};

use crate::agent::compiler::CompiledTask;
/// Usage slices ride the wire nested (`{ provider, model, usage: { — } }`)
/// via the shared [`crate::agent::model::UsageSlice`] — the same shape agent
/// executions and task attempts use. A previous flat revision
/// (`inputTokens` beside `provider`) crashed the spend line because the UI
/// reads `slice.usage`; the flat shape is gone, not deprecated.
use crate::agent::model::UsageSlice as WireUsageSlice;
use crate::errors::{KeresError, KeresErrorDto};
use crate::human::capture::{
    capture_script, drain_script, extract_preview_script, highlight_script,
};
use crate::human::playback::{playback_recording_with_ai, PlaybackProgress, PlaybackRunOptions};
use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
use crate::state::AppState;

/// Live-replay progress channel. The frontend subscribes BEFORE invoking a
/// replay (no race: the run id is frontend-generated) and filters events by
/// `runId`. Events: `started`, `step`, `healing`, `ai_call`, `ai_answer`,
/// `finished`, `cancelled` — plain-language lines, never tool jargon.
pub const HUMAN_REPLAY_PROGRESS_CHANNEL: &str = "human-replay://progress";

/// Registers this run's stop flag and builds its playback options: progress
/// events ride to the frontend, and the cancel command flips the flag the
/// playback loop polls. Callers MUST remove the flag when playback ends
/// (finished, failed, or stopped) so a stale flag can never stop a later run
/// that reuses a run id.
fn replay_run_options(
    app: &AppHandle,
    cancels: &Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    run_id: Option<String>,
) -> (String, PlaybackRunOptions) {
    let run_id = run_id
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| format!("replay_{}", crate::runtime::model::now_millis()));
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut flags) = cancels.lock() {
        flags.insert(run_id.clone(), Arc::clone(&cancel));
    }
    let emitter = app.clone();
    let event_run_id = run_id.clone();
    let sink: Arc<dyn Fn(PlaybackProgress) + Send + Sync + 'static> =
        Arc::new(move |event: PlaybackProgress| {
            debug_assert_eq!(event.run_id, event_run_id);
            let _ = emitter.emit(HUMAN_REPLAY_PROGRESS_CHANNEL, event);
        });
    (
        run_id.clone(),
        PlaybackRunOptions {
            run_id,
            cancel,
            progress: Some(sink),
            // Manual replays run in the open browser with the user present:
            // a verification challenge pauses the run (up to 10 minutes)
            // for a human to solve it instead of failing the workflow.
            human_wait_secs: 600,
        },
    )
}

/// Removes a run's stop flag. Best-effort: a missing flag just means the run
/// already ended (or never registered).
fn retire_replay_run(cancels: &Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>, run_id: &str) {
    if let Ok(mut flags) = cancels.lock() {
        flags.remove(run_id);
    }
}

#[tauri::command]
#[allow(non_snake_case)]
pub fn human_recording_cancel_replay(
    state: State<'_, AppState>,
    runId: String,
) -> Result<bool, KeresErrorDto> {
    let run_id = runId.trim().to_string();
    if run_id.is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "run_id must not be empty",
        )));
    }
    let flags = state.replay_cancels.lock().map_err(|_| {
        KeresErrorDto::from(KeresError::internal("replay stop registry unavailable"))
    })?;
    match flags.get(&run_id) {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            log::info!("human replay {run_id}: stop requested by the user");
            Ok(true)
        }
        None => Err(KeresErrorDto::from(KeresError::invalid_argument(
            "unknown or already finished replay run",
        ))),
    }
}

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

/// Returns the unified compiled IR for a human recording (step modes +
/// value provenance, same shape as `recording_compiled`). Computed on
/// demand from the recording itself — no persisted artifact, so it can
/// never go stale. Read surface like `human_recording_get`.
#[tauri::command]
pub fn human_recording_compiled(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<CompiledTask, KeresErrorDto> {
    let recording = state
        .human_recordings
        .load(&recording_id)
        .map_err(KeresErrorDto::from)?;
    Ok(recording.to_compiled())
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

/// Authoring-gate result for a Script-step candidate: always `Ok` at the
/// IPC layer (verification is a check, not an action) — `ok: false`
/// carries the honest reason. `output` is the rendered result and `hash`
/// its fingerprint for the step's `verified_output_hash`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptVerifyDto {
    pub ok: bool,
    pub output: Option<String>,
    pub hash: Option<String>,
    pub error: Option<String>,
    pub error_code: Option<String>,
}

/// The #1 authoring error, self-fixing: when a script names a variable
/// that is not in scope, say which names ARE in scope (the verify call
/// carries the live run values, so the list is the truth — the user fixes
/// a typo instead of starting a debugging session). Pure, unit-tested.
fn script_error_with_hint(
    message: String,
    scope_vars: &std::collections::BTreeMap<String, String>,
) -> String {
    if !message.contains("Variable not found") || scope_vars.is_empty() {
        return message;
    }
    let mut names: Vec<&str> = scope_vars.keys().map(|name| name.as_str()).collect();
    names.sort();
    format!("{message}. Available variables: {}", names.join(", "))
}

/// Runs a candidate recipe against live inputs and optionally demands a
/// byte-equal reproduction of `expected` (the Transform-step rule). Only
/// verified scripts should be stored on steps — replay trusts them and
/// costs zero model calls. Blocking I/O (HTTP) runs off the async
/// runtime; the Composio sender is wired here (AppState owns the
/// integration) so authoring can prove delivery scripts end to end.
#[tauri::command]
pub async fn human_script_verify(
    state: State<'_, AppState>,
    source: String,
    vars: Option<HashMap<String, String>>,
    expected: Option<String>,
    seed: Option<u64>,
) -> Result<ScriptVerifyDto, KeresErrorDto> {
    use std::collections::BTreeMap;
    let storage = state.storage.clone();
    let composio = Arc::clone(&state.composio);
    let scope_vars: BTreeMap<String, String> = vars.unwrap_or_default().into_iter().collect();
    tauri::async_runtime::spawn_blocking(move || {
        // The saved-files sandbox — the same tree the Files page browses, so
        // a file a script writes is a file the user can open.
        let files_root = storage.ai_files_dir.clone();
        let sender = script_composio_sender(&composio);
        let ctx = Arc::new(
            crate::human::script::ScriptCtx::new(files_root, seed.unwrap_or(0))
                .with_composio(sender),
        );
        match crate::human::script::verify_script(&source, &scope_vars, ctx, expected.as_deref()) {
            Ok(output) => ScriptVerifyDto {
                hash: Some(crate::human::script::hash_output(&output)),
                output: Some(output),
                ok: true,
                error: None,
                error_code: None,
            },
            Err(error) => ScriptVerifyDto {
                ok: false,
                output: None,
                hash: None,
                error: Some(script_error_with_hint(error.message.clone(), &scope_vars)),
                error_code: Some(error.code.to_string()),
            },
        }
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "script verify task panicked: {error}"
        )))
    })
}

/// Plain-English request for an AI-authored recipe.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptGenerateRequest {
    pub prompt: String,
    #[serde(default)]
    pub variables: HashMap<String, String>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

/// Generation outcome: always `Ok` at IPC (like verify) unless no
/// provider is configured at all — `source` empty + `error` set means
/// every candidate failed and the UI should say so, not spin.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptGenerateDto {
    pub source: String,
    pub syntax_ok: bool,
    pub syntax_error: Option<String>,
    pub provider_used: Option<String>,
    pub error: Option<String>,
    /// True when a draft parsed AND executed cleanly against the provided
    /// run variables — the editor can mark it verified immediately, so
    /// Generate usually finishes in one click.
    #[serde(default)]
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Drafts written across all providers (initial + repairs).
    #[serde(default)]
    pub attempts: u32,
}

/// Drafts per provider: initial attempt plus self-repairs. Truncated or
/// mixed-language drafts (the two observed live failures) get fixed by the
/// model itself instead of landing broken in the editor.
pub(crate) const SCRIPT_GENERATE_MAX_ATTEMPTS: u32 = 3;

/// Repair follow-up: the failed draft plus its exact error, demanding the
/// full corrected script back (never a patch or an explanation). The
/// measured variable AND saved-file catalogs ride along, so a file-cleaning
/// repair keeps the real column names/shapes instead of guessing them.
/// Pure.
fn script_repair_message(
    prompt: &str,
    vars_json: &str,
    files_catalog: &str,
    draft: &str,
    failure: &str,
) -> String {
    format!(
        "Request (plain English): {prompt}\nAvailable run variables (reference by name): {vars_json}\n{}\nSaved files — measured data analysis:\n{files_catalog}\nYour previous draft FAILED with this error:\n{failure}\nPrevious draft:\n{draft}\nReply with ONLY the corrected full Rhai script — no fences, no prose.",
        crate::human::script::var_names_contract(&scope_names_from_json(vars_json))
    )
}

/// Variable names out of the serialized catalog map (best effort, prompt
/// formatting only — never a correctness dependency).
fn scope_names_from_json(vars_json: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(vars_json)
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default()
}

/// Scope guidance for generation. An EMPTY scope is NOT an error: a Script
/// step may legitimately clean a saved file (the "todays_topics.csv" case),
/// and file-based recipes have no run variable to reference. The note tells
/// the model how to proceed instead of blocking the request. Pure,
/// unit-tested.
fn empty_scope_note(scope_vars: &std::collections::BTreeMap<String, String>) -> Option<String> {
    if scope_vars.is_empty() {
        return Some(
            "NO run variables are in scope. Do NOT reference any variable name. This request can still work from the saved files by exact name (e.g. parse_csv(\"data.csv\") or read_document(\"data.xlsx\")). Reply fail(\"need ...\") only when the request needs page data that no saved file holds."
                .to_string(),
        );
    }
    if !scope_vars.values().any(|value| !value.trim().is_empty()) {
        let mut names: Vec<&str> = scope_vars.keys().map(|name| name.as_str()).collect();
        names.sort();
        return Some(format!(
            "All run variables are empty ({}) — they hold no live value yet. If the request works on saved files, read those by name; otherwise open the page and run the extract step once (Play) before proving the script.",
            names.join(", ")
        ));
    }
    None
}

/// Shared Composio sender for script execution (verify gate and the
/// generate-and-prove loop below): delivery scripts prove end to end at
/// authoring instead of failing the first replay.
fn script_composio_sender(
    composio: &Arc<crate::integrations::composio::ComposioManager>,
) -> crate::human::script::ExternalSender {
    let composio = Arc::clone(composio);
    Arc::new(move |tool, args_json| {
        let request = crate::integrations::composio::model::ExecuteRequest {
            tool_slug: tool.to_string(),
            arguments: serde_json::from_str(args_json)
                .map_err(|_| "composio arguments must be a JSON object".to_string())?,
            connected_account_id: None,
        };
        request.validate().map_err(|error| error.message.clone())?;
        let result = composio
            .execute(&request)
            .map_err(|error| error.message.clone())?;
        Ok(crate::integrations::composio::ComposioManager::preview_result(&result))
    })
}

/// Turns the user's plain English into a WORKING script internally:
/// generate ? parse ? execute against the provided run variables ?
/// feed any failure back to the model for repair (up to
/// [`SCRIPT_GENERATE_MAX_ATTEMPTS`] drafts per provider, first verified
/// draft wins). A verified draft carries its output + hash, so the editor
/// marks it verified immediately — Generate usually finishes in one click.
/// An unverified draft still loads for hand-editing (the old behavior),
/// and replay still costs zero tokens either way.
#[tauri::command]
pub async fn human_script_generate(
    state: State<'_, AppState>,
    request: ScriptGenerateRequest,
) -> Result<ScriptGenerateDto, KeresErrorDto> {
    use crate::agent::provider::{ChatMessage, ChatRequest};
    if request.prompt.trim().is_empty() {
        return Err(KeresError::invalid_argument("describe what the script should do").into());
    }
    let providers = state.agents.providers();
    if !providers.status().iter().any(|s| s.configured) {
        return Err(
            KeresError::invalid_argument(crate::human::playback::AI_PROVIDER_REQUIRED_MSG).into(),
        );
    }
    let prompt = request.prompt.trim().to_string();
    let storage = state.storage.clone();
    let composio = Arc::clone(&state.composio);
    tauri::async_runtime::spawn_blocking(move || {
        use std::collections::BTreeMap;
        let candidates = crate::human::playback::ai_provider_candidates(
            &providers.status(),
            request.provider.as_deref(),
            request.model.as_deref(),
        );
        let scope_vars: BTreeMap<String, String> =
            request.variables.into_iter().collect();
        let scope_note = empty_scope_note(&scope_vars).unwrap_or_default();
        let vars_json = crate::human::script::build_var_catalog(&scope_vars);
        let scope_names: Vec<String> = scope_vars.keys().cloned().collect();
        let naming = crate::human::script::var_names_contract(&scope_names);
        let files_root = storage.ai_files_dir.clone();
        // The AI must SEE the real file before writing cleaning code: the
        // catalog carries exact columns, rows, samples and URL path shapes.
        // Unnamed files are sampled only when the scope has no live data, so
        // a page task cannot ship unrelated private documents to the model.
        let sample_unreferenced = scope_vars.values().all(|value| value.trim().is_empty());
        let catalog =
            crate::human::script::build_saved_file_catalog(&files_root, &prompt, sample_unreferenced);
        let files_catalog = catalog.text;
        // File-cleaning repair needs a data hint, not a selector hint.
        let file_work = catalog.measured_files > 0;
        let first_user = format!(
            "Request (plain English): {prompt}\n{scope_note}\nRun variables in scope — their EXACT names plus the real shape of each value:\n{vars_json}\n{naming}\nSaved files — measured data analysis (use the exact names/columns):\n{files_catalog}\nAnalyse this data FIRST, then write the recipe. Reply with ONLY the Rhai script."
        );
        let mut attempts_total = 0u32;
        let mut failures: Vec<String> = Vec::new();
        for (kind, model) in &candidates {
            let (conn, adapter) = match (
                providers.connection_for_run(*kind, model),
                providers.adapter(*kind),
            ) {
                (Ok(conn), Ok(adapter)) => (conn, adapter),
                _ => {
                    failures.push(format!("{} unavailable", kind.display_name()));
                    continue;
                }
            };
            let mut user = first_user.clone();
            let mut system = crate::human::script::SCRIPT_GENERATION_GUIDE.to_string();
            let mut last_failure = String::new();
            // A provider-level refusal (no credit, unreachable, 402/429) is
            // not a draft failure: reporting it as "last draft failed (no
            // reason given)" buried the real blocker in noise (observed live).
            let mut provider_blocked = false;
            for _ in 1..=SCRIPT_GENERATE_MAX_ATTEMPTS {
                attempts_total += 1;
                let response = adapter.complete(
                    &conn,
                    ChatRequest {
                        model: model.clone(),
                        system: system.clone(),
                        messages: vec![ChatMessage::user(user.clone())],
                        tools: Vec::new(),
                        max_tokens: 4000,
                        temperature: Some(0.2),
                        timeout_secs: Some(90),
                    },
                );
                let answer = match response {
                    Ok(answer) => answer,
                    Err(error) => {
                        failures.push(format!("{}: {}", kind.display_name(), error.message));
                        provider_blocked = true;
                        break;
                    }
                };
                let source = crate::human::script::strip_fences(
                    answer.text.as_deref().unwrap_or_default(),
                );
                if source.is_empty() {
                    last_failure = "the model returned no script".to_string();
                    break;
                }
                if let Err(reason) = crate::human::script::check_syntax(&source) {
                    // Parse failure (truncated map literal, C-style loop,
                    // —): show the model its exact error and let it repair.
                    last_failure = format!("parse: {reason}");
                    system = format!(
                        "{}\nREPAIR MODE: the previous draft failed (error given). Fix ONLY what the error names; keep everything else. Reply with ONLY the full corrected script.",
                        crate::human::script::SCRIPT_GENERATION_GUIDE,
                    );
                    user = script_repair_message(&prompt, &vars_json, &files_catalog, &source, &last_failure);
                    continue;
                }
                // Invented variable name (the live script_test failure: the
                // draft said `pageHtml` while scope held `page_source`, so
                // every draft "ran but found nothing"). Caught statically,
                // before the proof, with one precise repair instruction.
                let unknown = crate::human::script::unknown_var_references(&source, &scope_names);
                if !unknown.is_empty() {
                    last_failure = format!(
                        "your script references variable(s) {} that DO NOT EXIST. The only variables that exist are: {}. Use those exact names.",
                        unknown
                            .iter()
                            .map(|name| format!("`{name}`"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        scope_names.join(", ")
                    );
                    system = format!(
                        "{}\nREPAIR MODE: the previous draft failed (error given). Fix ONLY what the error names; keep everything else. Reply with ONLY the full corrected script.",
                        crate::human::script::SCRIPT_GENERATION_GUIDE,
                    );
                    user = script_repair_message(&prompt, &vars_json, &files_catalog, &source, &last_failure);
                    continue;
                }
                // Parsed — now prove it against the live run variables, the
                // same execution the Verify button performs. A draft that
                // runs here is verified on arrival.
                let sender = script_composio_sender(&composio);
                let ctx = Arc::new(
                    crate::human::script::ScriptCtx::new(files_root.clone(), 0)
                        .with_composio(sender),
                );
                match crate::human::script::verify_script(&source, &scope_vars, ctx, None) {
                    Ok(output) => {
                        if crate::human::script::is_empty_result(&output) {
                            // Ran but found nothing: usually a missed
                            // selector or an over-tight filter, so repair it
                            // like any other failure instead of shipping an
                            // empty "verified" draft. A genuinely empty page
                            // exhausts attempts and loads unverified.
                            last_failure = if file_work {
                                "the script ran but produced NOTHING (empty result). If your draft read a saved file: re-read the DATA ANALYSIS in the catalog, use the REAL column names (parse_csv rows are maps: row[\"url\"]), and loosen an over-tight filter — the URL path shapes show which rows are items (\"/:id/slug\") and which are furniture (\"/\", \"/login\", one-segment sections). If it read the page instead, re-check the selector and prefer a broader one. Do not filter on a pattern the samples do not show."
                                    .to_string()
                            } else {
                                "the script ran but found NOTHING (empty result). The selector likely missed: re-check it against the variable previews, prefer broader selectors (e.g. \"a[href]\" over a guessed class), and read element fields directly (link.text, extract_attribute(link, \"href\"))."
                                    .to_string()
                            };
                            system = format!(
                                "{}\nREPAIR MODE: the previous draft failed (error given). Fix ONLY what the error names; keep everything else. Reply with ONLY the full corrected script.",
                                crate::human::script::SCRIPT_GENERATION_GUIDE,
                            );
                            user = script_repair_message(&prompt, &vars_json, &files_catalog, &source, &last_failure);
                            continue;
                        }
                        // Ran and produced rows — but the rows can still
                        // be the page's furniture. The live failure:
                        // "all topics" returned every menu link and the UI
                        // called it Verified. The check is structural (did
                        // the draft sweep every link on a nav-heavy page?),
                        // never cosmetic, so a correct answer is never
                        // blocked.
                        if let Some(reason) =
                            crate::human::script::link_result_problem(&source, &prompt, &scope_vars)
                        {
                            last_failure = reason;
                            system = format!(
                                "{}\nREPAIR MODE: the previous draft failed (error given). Fix ONLY what the error names; keep everything else. Reply with ONLY the full corrected script.",
                                crate::human::script::SCRIPT_GENERATION_GUIDE,
                            );
                            user = script_repair_message(&prompt, &vars_json, &files_catalog, &source, &last_failure);
                            continue;
                        }
                        return ScriptGenerateDto {
                            hash: Some(crate::human::script::hash_output(&output)),
                            output: Some(output),
                            verified: true,
                            source,
                            syntax_ok: true,
                            syntax_error: None,
                            provider_used: Some(kind.display_name().to_string()),
                            error: None,
                            attempts: attempts_total,
                        };
                    }
                    Err(error) => {
                        last_failure = script_error_with_hint(error.message.clone(), &scope_vars);
                        system = format!(
                            "{}\nREPAIR MODE: the previous draft failed (error given). Fix ONLY what the error names; keep everything else. Reply with ONLY the full corrected script.",
                            crate::human::script::SCRIPT_GENERATION_GUIDE,
                        );
                        user = script_repair_message(&prompt, &vars_json, &files_catalog, &source, &last_failure);
                        continue;
                    }
                }
            }
            if !provider_blocked {
                failures.push(format!(
                    "{}: last draft failed ({})",
                    kind.display_name(),
                    if last_failure.is_empty() {
                        "no reason given".to_string()
                    } else {
                        last_failure
                    }
                ));
            }
        }
        ScriptGenerateDto {
            source: String::new(),
            syntax_ok: false,
            syntax_error: None,
            provider_used: None,
            error: Some(format!(
                "no provider produced a working script ({})",
                failures.join("; ")
            )),
            verified: false,
            output: None,
            hash: None,
            attempts: attempts_total,
        }
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!("script generate task panicked: {error}")))
    })
}

/// In-page pause flag: pages drop interactions while set (pausing only stops
/// the drain poll, so without this pause-era clicks land as steps on resume).
#[tauri::command]
pub fn human_recording_pause_script() -> String {
    crate::human::capture::pause_script()
}

/// Clears the pause flag plus any gap-era queue (resume never replays stale).
#[tauri::command]
pub fn human_recording_resume_script() -> String {
    crate::human::capture::resume_script()
}

/// Full capture reset for record-start/stop (no ghost-step leaks between runs).
#[tauri::command]
pub fn human_recording_clear_capture_script() -> String {
    crate::human::capture::clear_capture_script()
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
        .or_else(|| pages.iter().find(drivable))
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
    /// Saved-file names the user attached to this step (workspace names,
    /// not paths). They travel into the model prompt explicitly so preview
    /// and replay work the same files.
    #[serde(default)]
    pub files: Vec<String>,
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
        // Empty output_vars = AI-decides mode: the model names its own
        // answers and every key becomes a saved value (same rules as
        // replay distribution). Declared names keep exact behavior.
        let output_vars = request.output_vars.clone().unwrap_or_default();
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
            // The editor preview is a single step, not a run: no ledger.
            jobs: None,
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
            &request.files,
            &crate::human::playback::PlaybackRunOptions::default(),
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
        // Editor preview preserves the answer (no drop): promotion is the
        // only path allowed to prove the answer unread first.
        let materialized_steps = crate::human::playback::materialization_gate(
            outcome.goto_seq,
            &record_kinds,
            &outcome.actions,
            &output_vars,
            &output,
            false,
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
/// by position, anything else fills the single declared name. Empty names =
/// AI-decides mode: every key of a JSON object becomes a saved value, other
/// answers land in `output`. Pure.
fn distribute_preview_vars(
    output: &str,
    output_vars: &str,
    vars: &mut std::collections::HashMap<String, String>,
) {
    // Distribute into vars
    let trimmed = output.trim().to_string();
    if output_vars.trim().is_empty() {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&trimmed) {
            if let Some(obj) = val.as_object() {
                for (key, value) in obj {
                    let rendered = if value.is_string() {
                        value.as_str().unwrap_or("").to_string()
                    } else {
                        value.to_string().trim_matches('"').to_string()
                    };
                    vars.insert(key.clone(), rendered);
                }
                return;
            }
        }
        vars.insert("output".to_string(), trimmed);
        return;
    }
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

/// Mapped preview: what the mapped variables will actually hold at replay,
/// computed with the same parsers replay uses — what you see is what the
/// run gets. `excerpt` is capped; `total_rows` always counts the whole file.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MappedPreviewResponse {
    pub excerpt: String,
    pub truncated: bool,
    pub total_rows: usize,
    pub bound_vars: Vec<String>,
    /// First value per bound variable (capped) so editors can seed honest
    /// preview values instead of raw file snippets.
    pub sample: std::collections::HashMap<String, String>,
}

/// Shows exactly what mapped variables will hold (same parsers as replay),
/// so the preview is the mapping's proof instead of the raw file. Unmapped
/// columns/keys never appear: users see only the data they set.
#[tauri::command]
#[allow(non_snake_case)]
pub fn human_file_mapped_preview(
    path: String,
    format: Option<String>,
    mode: Option<String>,
    line: Option<usize>,
    mapping: Option<std::collections::HashMap<String, String>>,
    rowVar: Option<String>,
) -> Result<MappedPreviewResponse, KeresErrorDto> {
    use crate::human::playback::{parse_table_content, resolve_json_path_value, resolve_read_path};
    if path.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "file path is empty",
        )));
    }
    let resolved = resolve_read_path(&path);
    let content = std::fs::read_to_string(&resolved).map_err(|_| {
        KeresErrorDto::from(KeresError::invalid_argument(format!(
            "file not found: {path}"
        )))
    })?;
    let format = format.unwrap_or_default().to_lowercase();
    let mode = mode.unwrap_or_else(|| "whole".to_string());
    let mapping = mapping.unwrap_or_default();
    let row_var = rowVar
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "row".to_string());
    // (vars bound in preview order, total rows in the file)
    let mut sections: Vec<(String, Vec<String>)> = Vec::new();
    let total_rows: usize;
    if format == "txt" {
        let lines: Vec<String> = content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        total_rows = lines.len();
        let picked: Vec<String> = match mode.as_str() {
            "first" => lines.first().cloned().into_iter().collect(),
            "last" => lines.last().cloned().into_iter().collect(),
            "nth" => lines
                .get(line.unwrap_or(1).saturating_sub(1))
                .cloned()
                .into_iter()
                .collect(),
            _ => lines.clone(),
        };
        if !picked.is_empty() || mode == "whole" {
            sections.push((row_var, picked));
        }
    } else if format == "json" {
        let val: serde_json::Value =
            serde_json::from_str(&content).unwrap_or(serde_json::Value::Null);
        if mode == "whole" {
            if let Some(arr) = val.as_array() {
                total_rows = arr.len();
                for (json_path, var) in &mapping {
                    if var.is_empty() {
                        continue;
                    }
                    let hits: Vec<String> = arr
                        .iter()
                        .filter_map(|element| resolve_json_path_value(element, json_path))
                        .collect();
                    sections.push((var.clone(), hits));
                }
            } else {
                total_rows = 1;
                for (json_path, var) in &mapping {
                    if var.is_empty() {
                        continue;
                    }
                    let hit = resolve_json_path_value(&val, json_path);
                    sections.push((var.clone(), hit.into_iter().collect()));
                }
            }
        } else {
            let target: serde_json::Value = match (val.clone(), mode.as_str()) {
                (serde_json::Value::Array(arr), "first") => {
                    arr.first().cloned().unwrap_or(serde_json::Value::Null)
                }
                (serde_json::Value::Array(arr), "last") => {
                    arr.last().cloned().unwrap_or(serde_json::Value::Null)
                }
                (serde_json::Value::Array(arr), "nth") => arr
                    .get(line.unwrap_or(1).saturating_sub(1))
                    .cloned()
                    .unwrap_or(serde_json::Value::Null),
                (other, _) => other,
            };
            total_rows = 1;
            for (json_path, var) in &mapping {
                if var.is_empty() {
                    continue;
                }
                let hit = resolve_json_path_value(&target, json_path);
                sections.push((var.clone(), hit.into_iter().collect()));
            }
        }
    } else {
        let (headers, rows) = parse_table_content(&content, &format, &resolved, &mapping);
        total_rows = rows.len();
        if mode == "whole" {
            for (idx, header) in headers.iter().enumerate() {
                if let Some(var) = mapping.get(header) {
                    if var.is_empty() {
                        continue;
                    }
                    let column: Vec<String> = rows
                        .iter()
                        .map(|row| row.get(idx).cloned().unwrap_or_default())
                        .collect();
                    sections.push((var.clone(), column));
                }
            }
        } else {
            let target: Option<Vec<String>> = match mode.as_str() {
                "first" => rows.first().cloned(),
                "last" => rows.last().cloned(),
                "nth" => rows.get(line.unwrap_or(1).saturating_sub(1)).cloned(),
                _ => rows.first().cloned(),
            };
            if let Some(row) = target {
                for (idx, header) in headers.iter().enumerate() {
                    if let Some(var) = mapping.get(header) {
                        if var.is_empty() {
                            continue;
                        }
                        sections
                            .push((var.clone(), vec![row.get(idx).cloned().unwrap_or_default()]));
                    }
                }
            }
        }
    }
    let mut out = String::new();
    let mut bound_vars: Vec<String> = Vec::new();
    for (var, values) in &sections {
        bound_vars.push(var.clone());
        out.push_str(&format!("{} ({} rows)\n", var, values.len()));
        for value in values {
            out.push_str(value);
            out.push('\n');
        }
    }
    if sections.is_empty() {
        out.push_str(
            "No mapped variables yet — map a column or key to a variable to see its data.",
        );
    }
    const EXCERPT_LIMIT: usize = 2000;
    const SAMPLE_LIMIT: usize = 500;
    let truncated = out.chars().count() > EXCERPT_LIMIT;
    let excerpt: String = out.chars().take(EXCERPT_LIMIT).collect();
    let mut sample = std::collections::HashMap::new();
    for (var, values) in &sections {
        if let Some(first) = values.first() {
            sample.insert(var.clone(), first.chars().take(SAMPLE_LIMIT).collect());
        }
    }
    Ok(MappedPreviewResponse {
        excerpt,
        truncated,
        total_rows,
        bound_vars,
        sample,
    })
}

#[derive(Debug, serde::Serialize)]
pub struct StagedUploadResponse {
    pub name: String,
    pub bytes: usize,
}

/// Copies a user-picked file into the AI workspace (`ai_files`) so later
/// workflow steps — including `upload_file` AI calls — can use it by name.
///
/// The frontend's OS picker returns an arbitrary absolute path; the model and
/// the browser must never see that path. Staging copies the bytes into the
/// workspace sandbox (where `list_saved_files` discovers them) and returns
/// only the workspace name. Sanitized names, 25 MB cap, `_2`-style dedup so
/// an existing staged file is never clobbered.
#[tauri::command]
pub fn human_stage_upload_file(
    state: State<'_, AppState>,
    path: String,
) -> Result<StagedUploadResponse, KeresErrorDto> {
    const MAX_UPLOAD_BYTES: u64 = 25 * 1024 * 1024;
    if path.trim().is_empty() {
        return Err(KeresError::invalid_argument("file path is empty").into());
    }
    let src = std::path::PathBuf::from(&path);
    let meta = std::fs::metadata(&src)
        .map_err(|_| KeresError::invalid_argument(format!("file not found: {path}")))?;
    if !meta.is_file() {
        return Err(KeresError::invalid_argument("picked path is not a file").into());
    }
    if meta.len() > MAX_UPLOAD_BYTES {
        return Err(KeresError::invalid_argument(
            "file is larger than 25 MB — uploads are capped at 25 MB",
        )
        .into());
    }
    let (safe_stem, safe_ext) = sanitize_staged_name(&src);
    let dir = state.storage.data_dir.join("ai_files");
    std::fs::create_dir_all(&dir).map_err(|e| {
        KeresError::storage("unable to create AI workspace").with_context(e.to_string())
    })?;
    let candidate = dedup_staged_name(&dir, &safe_stem, &safe_ext)
        .ok_or_else(|| KeresError::storage("workspace is full of staged files"))?;
    let bytes = std::fs::read(&src).map_err(|e| {
        KeresError::storage("unable to read picked file").with_context(e.to_string())
    })?;
    std::fs::write(dir.join(&candidate), &bytes)
        .map_err(|e| KeresError::storage("unable to stage file").with_context(e.to_string()))?;
    Ok(StagedUploadResponse {
        name: candidate,
        bytes: bytes.len(),
    })
}

/// Sanitizes a picked file's name for the AI workspace: safe stem (48 chars)
/// plus a clean extension. Pure, unit-tested.
fn sanitize_staged_name(src: &std::path::Path) -> (String, String) {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = src
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let safe_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe_stem: String = safe_stem.chars().take(48).collect();
    let safe_stem = if safe_stem.trim_matches('_').is_empty() {
        "upload".to_string()
    } else {
        safe_stem
    };
    let safe_ext: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    (safe_stem, safe_ext)
}

/// Picks a non-colliding workspace name (`name_2.ext`, …). Returns `None`
/// past a sane bound instead of looping forever. Pure, unit-tested.
fn dedup_staged_name(dir: &std::path::Path, safe_stem: &str, safe_ext: &str) -> Option<String> {
    let mut candidate = if safe_ext.is_empty() {
        safe_stem.to_string()
    } else {
        format!("{safe_stem}.{safe_ext}")
    };
    if !dir.join(&candidate).exists() {
        return Some(candidate);
    }
    for counter in 2u32..10_000 {
        candidate = if safe_ext.is_empty() {
            format!("{safe_stem}_{counter}")
        } else {
            format!("{safe_stem}_{counter}.{safe_ext}")
        };
        if !dir.join(&candidate).exists() {
            return Some(candidate);
        }
    }
    None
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
    /// The tab the run ended on. The recorder adopts it after a manual
    /// replay so the user keeps working where the flow left off.
    #[serde(default)]
    pub final_page_id: String,
    /// Provider-billed usage per answering model (empty = fully free run).
    #[serde(default)]
    pub usage: Vec<WireUsageSlice>,
    /// Billed cost in micro-dollars; `None` = no known price.
    #[serde(default)]
    pub cost_micro_usd: Option<u64>,
    /// False when approximate (marketplace route or unmeasured calls).
    #[serde(default)]
    pub cost_exact: bool,
    /// AI step seqs with a convertible promotion verdict from this run
    /// ("Save actions as steps"). Empty unless the run fully succeeded.
    #[serde(default)]
    pub promotable_ai_steps: Vec<u32>,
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
        final_page_id: result.final_page_id,
        ai_fixes: result
            .ai_fixes
            .into_iter()
            .map(|f| AiFixDto {
                step_seq: f.step_seq,
                kind: f.kind,
                detail: f.detail,
            })
            .collect(),
        // Already `Vec<model::UsageSlice>` in the nested wire shape —
        // pass through untouched (keeps `unmeasured_calls` for the `~`).
        usage: result.usage,
        cost_micro_usd: result.cost_micro_usd,
        cost_exact: result.cost_exact,
        promotable_ai_steps: result
            .promotables
            .iter()
            .filter(|candidate| candidate.convertible)
            .map(|candidate| candidate.step_seq)
            .collect(),
    }
}

#[tauri::command]
#[allow(non_snake_case)]
pub async fn human_recording_replay(
    app: AppHandle,
    state: State<'_, AppState>,
    recording_id: String,
    profile_id: Option<String>,
    runId: Option<String>,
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
    // Live progress + user stop: the run id arrives from the frontend (which
    // subscribes to progress first), so the user watches each step and can
    // cancel mid-run instead of staring at a spinner.
    let (run_id, options) = replay_run_options(&app, &state.replay_cancels, runId);
    let cancels = state.replay_cancels.clone();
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
            &options,
        )
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("playback panicked: {e}"))))?;
    retire_replay_run(&cancels, &run_id);

    // Stash this run's promotion verdicts for "Save actions as steps".
    // Memory-only (actions die with the session); a failed run carries none.
    if !result.promotables.is_empty() {
        if let Ok(mut stash) = state.promote_stash.lock() {
            stash.insert(recording_id.clone(), result.promotables.clone());
        }
    }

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

/// Promotion preview: verdicts from the latest successful replay of this
/// recording ("Save actions as steps"). A restart, a failed run, or a
/// free replay leaves the stash empty — the command says so instead of
/// promoting a stale plan.
#[tauri::command]
pub async fn human_recording_promote_preview(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<Vec<crate::human::promote::PromotedCandidate>, KeresErrorDto> {
    let stash = state
        .promote_stash
        .lock()
        .map_err(|_| KeresErrorDto::from(KeresError::internal("promotion stash unavailable")))?;
    stash.get(&recording_id).cloned().ok_or_else(|| {
        KeresErrorDto::from(KeresError::invalid_argument(
            "replay this workflow successfully first — promotion reads the run that just proved each action",
        ))
    })
}

/// Applies one AI step's promotion: the original recording is NEVER touched.
/// A copy named "<name> (cached)" replaces that AI step with the verified
/// deterministic steps; replay the copy to confirm a free run. Refuses when
/// a later step still needs the AI's answer (`{{var}}` would dangle).
#[tauri::command]
pub async fn human_recording_promote_apply(
    state: State<'_, AppState>,
    recording_id: String,
    step_seq: u32,
) -> Result<PromotedCopy, KeresErrorDto> {
    let candidate = {
        let stash = state.promote_stash.lock().map_err(|_| {
            KeresErrorDto::from(KeresError::internal("promotion stash unavailable"))
        })?;
        stash
            .get(&recording_id)
            .and_then(|candidates| {
                candidates
                    .iter()
                    .find(|candidate| candidate.step_seq == step_seq)
                    .cloned()
            })
            .ok_or_else(|| {
                KeresErrorDto::from(KeresError::invalid_argument(
                    "no promotion for that step — replay successfully first",
                ))
            })?
    };
    if !candidate.convertible {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(format!(
            "step {step_seq} stays AI-driven: {}",
            candidate.reason
        ))));
    }
    let recording = state
        .human_recordings
        .load(&recording_id)
        .map_err(KeresErrorDto::from)?;
    let ai_step = recording
        .steps
        .iter()
        .find(|step| step.seq == step_seq && matches!(step.kind, HumanStepKind::Ai))
        .ok_or_else(|| {
            KeresErrorDto::from(KeresError::invalid_argument(format!(
                "step {step_seq} is not an AI step anymore"
            )))
        })?;
    // The AI step's answer variables must not dangle: any later step still
    // reading them keeps this step AI-driven.
    let answer_vars: Vec<String> = ai_step
        .variable
        .as_deref()
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    for step in recording.steps.iter().filter(|step| step.seq > step_seq) {
        for field in [&step.value, &step.url, &step.key] {
            if let Some(text) = field.as_deref() {
                for var in &answer_vars {
                    if text.contains(format!("{{{{{var}}}}}").as_str()) {
                        return Err(KeresErrorDto::from(KeresError::invalid_argument(
                            format!(
                                "step {} still reads {{{{{var}}}}}: promote only works when later steps don't need this AI answer",
                                step.seq
                            ),
                        )));
                    }
                }
            }
        }
    }
    let mut steps: Vec<HumanStep> = Vec::new();
    let mut seq = 0u32;
    for step in &recording.steps {
        if step.seq == step_seq {
            let mut prefix: Vec<HumanStep> = Vec::new();
            for promoted in &candidate.steps {
                seq += 1;
                prefix.push(promoted_to_step(promoted, seq, step_seq)?);
            }
            // Residual judgment: the original AI step continues from the
            // prefix end-state and re-decides the remainder live. Without an
            // anchor it would obey its own "visit…" instructions and redo the
            // prefix — so the saved prompt states what already ran and orders
            // continuation from the current page.
            if candidate.residual_ai {
                seq += 1;
                let mut residual = ai_step.clone();
                residual.seq = seq;
                residual.value = Some(anchor_residual_prompt(
                    ai_step.value.as_deref().unwrap_or_default(),
                    &prefix,
                ));
                steps.append(&mut prefix);
                steps.push(residual);
            } else {
                steps.append(&mut prefix);
            }
            continue;
        }
        seq += 1;
        let mut kept = step.clone();
        kept.seq = seq;
        steps.push(kept);
    }
    let mut cached = recording.clone();
    cached.recording_id = crate::runtime::id::next_human_recording_id();
    cached.name = format!("{} (cached)", recording.name);
    cached.updated_at_ms = crate::runtime::model::now_millis();
    cached.steps = steps;
    state
        .human_recordings
        .save(&cached)
        .map_err(KeresErrorDto::from)?;
    // The stash is single-use per replay: a second apply would duplicate the
    // same splice onto a stale recording.
    if let Ok(mut stash) = state.promote_stash.lock() {
        stash.remove(&recording_id);
    }
    Ok(PromotedCopy {
        recording_id: cached.recording_id.clone(),
        name: cached.name.clone(),
        steps: cached.steps.len(),
    })
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotedCopy {
    pub recording_id: String,
    pub name: String,
    pub steps: usize,
}

/// Anchors a residual AI prompt to the cached prefix end-state. The anchor
/// states established facts (steps that ran, with their targets) and orders
/// continuation from the CURRENT page — it never rewrites the user's task,
/// which follows verbatim. Idempotent: an already-anchored prompt is left
/// alone so re-promotion never stacks anchors.
fn anchor_residual_prompt(original: &str, prefix: &[HumanStep]) -> String {
    const MARKER: &str = "[Continuing from cached steps";
    if original.contains(MARKER) {
        return original.to_string();
    }
    let mut done: Vec<String> = Vec::new();
    for (index, step) in prefix.iter().enumerate().take(10) {
        done.push(format!("{}. {}", index + 1, describe_prefix_step(step)));
    }
    if prefix.len() > 10 {
        done.push(format!("…and {} more", prefix.len() - 10));
    }
    // Do-not-revisit list: every destination the prefix already reached.
    // Names beat disclaimers — a model told "don't redo" still re-surveys;
    // a model told "do not navigate to /programming" has nothing to obey
    // except the order.
    let mut visited: Vec<String> = Vec::new();
    for step in prefix.iter() {
        if matches!(
            step.kind,
            HumanStepKind::Navigate | HumanStepKind::TabSwitch | HumanStepKind::TabOpen
        ) {
            if let Some(url) = step.url.as_deref().or(step.value.as_deref()) {
                let short = url.chars().take(100).collect::<String>();
                if !visited.iter().any(|seen| seen == &short) {
                    visited.push(short);
                }
            }
        }
    }
    // Fresh data: variables the prefix just produced. The residual must use
    // these, not re-read the pages they came from.
    let mut fresh: Vec<String> = Vec::new();
    for step in prefix.iter() {
        if matches!(
            step.kind,
            HumanStepKind::Extract | HumanStepKind::Transform | HumanStepKind::SetVariable
        ) {
            if let Some(var) = step.variable.as_deref() {
                if !fresh.iter().any(|seen| seen == var) {
                    fresh.push(var.to_string());
                }
            }
        }
    }
    let mut orders =
        String::from("[You are on the resulting page now. Continue from the CURRENT page state.]");
    if !visited.is_empty() {
        orders.push_str(&format!(
            "\n[Do not navigate to these again — you are already past them: {}]",
            visited.join(", ")
        ));
    }
    if !fresh.is_empty() {
        orders.push_str(&format!(
            "\n[Fresh data already available, use it, do not re-read the pages: {}]",
            fresh
                .iter()
                .map(|var| format!("{{{{{var}}}}}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    format!(
        "{MARKER} — already done, do not redo:]\n{}\n{orders}\n\nTask:\n{original}",
        done.join("\n")
    )
}

/// One functional line per cached prefix step for the residual anchor.
fn describe_prefix_step(step: &HumanStep) -> String {
    let target = step
        .url
        .as_deref()
        .or(step.value.as_deref())
        .or(step.key.as_deref())
        .unwrap_or_default();
    let target = target.chars().take(120).collect::<String>();
    match step.kind {
        HumanStepKind::Navigate => format!("Navigated to {target}"),
        HumanStepKind::Extract => match step.variable.as_deref() {
            Some(var) => format!("Read page content into {{{{{var}}}}}"),
            None => "Read page content".to_string(),
        },
        HumanStepKind::Transform => match step.variable.as_deref() {
            Some(var) => format!("Computed {{{{{var}}}}}"),
            None => "Cleaned a value".to_string(),
        },
        HumanStepKind::Click => "Clicked onward".to_string(),
        HumanStepKind::Fill | HumanStepKind::Type => "Filled a field".to_string(),
        HumanStepKind::Wait => "Waited for load".to_string(),
        _ => format!("Ran {}", format!("{:?}", step.kind).to_ascii_lowercase()),
    }
}

fn promoted_to_step(
    promoted: &crate::human::promote::PromotedStep,
    seq: u32,
    ai_seq: u32,
) -> Result<HumanStep, KeresErrorDto> {
    let kind = match promoted.step.kind.as_str() {
        "navigate" => HumanStepKind::Navigate,
        "click" => HumanStepKind::Click,
        "doubleClick" | "double_click" => HumanStepKind::DoubleClick,
        "fill" => HumanStepKind::Fill,
        "type" => HumanStepKind::Type,
        "press" => HumanStepKind::Press,
        "select" => HumanStepKind::Select,
        "scroll" => HumanStepKind::Scroll,
        "hover" => HumanStepKind::Hover,
        "extract" => HumanStepKind::Extract,
        "wait" => HumanStepKind::Wait,
        "tabOpen" | "tab_open" => HumanStepKind::TabOpen,
        "tabSwitch" | "tab_switch" => HumanStepKind::TabSwitch,
        "tabClose" | "tab_close" => HumanStepKind::TabClose,
        "clipboardCopy" | "clipboard_copy" => HumanStepKind::ClipboardCopy,
        "clipboardPaste" | "clipboard_paste" => HumanStepKind::ClipboardPaste,
        "upload" => HumanStepKind::Upload,
        "screenshot" => HumanStepKind::Screenshot,
        "read" => HumanStepKind::Read,
        "write" => HumanStepKind::Write,
        "setVariable" | "set_variable" => HumanStepKind::SetVariable,
        "transform" => HumanStepKind::Transform,
        other => {
            return Err(KeresErrorDto::from(KeresError::invalid_argument(format!(
                "promoted step kind '{other}' has no replay form — keeping the AI step"
            ))))
        }
    };
    let mut meta = promoted.step.meta.clone().unwrap_or_default();
    meta.insert("promoted".to_string(), format!("ai:{ai_seq}"));
    meta.insert("cache_origin".to_string(), promoted.origin.clone());
    Ok(HumanStep {
        seq,
        kind,
        // Visible provenance in step strips: the cached copy reads as what
        // it is (transport, live re-reads, cleanups) instead of mysterious
        // frozen actions.
        label: Some(format!("Cached — {}", promoted.origin)),
        selector: promoted.step.selector.clone(),
        locator: promoted.step.locator.clone(),
        tag: None,
        role: None,
        name: None,
        text: None,
        value: promoted.step.value.clone(),
        url: promoted.step.url.clone(),
        variable: promoted.step.variable.clone(),
        attribute: promoted.step.attribute.clone(),
        key: promoted.step.key.clone(),
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta,
        transform: promoted.transform.clone(),
        script: None,
        run_recording: None,
    })
}

#[tauri::command]
#[allow(non_snake_case)]
pub async fn human_recording_replay_draft(
    app: AppHandle,
    state: State<'_, AppState>,
    profileId: String,
    steps: Vec<crate::human::recording::HumanStep>,
    name: Option<String>,
    aiFixBudget: Option<u32>,
    runId: Option<String>,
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
    // Same live-progress + stop wiring as saved-recording replay.
    let (run_id, options) = replay_run_options(&app, &state.replay_cancels, runId);
    let cancels = state.replay_cancels.clone();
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
            &options,
        )
    })
    .await
    .map_err(|e| KeresErrorDto::from(KeresError::internal(format!("playback panicked: {e}"))))?;
    retire_replay_run(&cancels, &run_id);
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

// Live record mirroring: copy/paste steps act on the page the moment they
// are added — not only at replay. These commands are the recorder's
// hands, not UI buttons: clipboard content is returned, never logged or
// stored (it routinely holds passwords and tokens, AGENTS.md §22).
/// Reads the OS clipboard text. `None` when empty or unavailable — the
/// caller falls back to the step's baked-in value, exactly like replay.
#[tauri::command]
pub fn human_clipboard_read() -> Option<String> {
    crate::human::playback::read_clipboard().filter(|text| !text.trim().is_empty())
}

/// Writes text to the OS clipboard. Empty writes are refused (mirrors the
/// MCP clipboard tool's contract) so a misclick cannot wipe the clipboard.
#[tauri::command]
pub fn human_clipboard_write(text: String) -> Result<(), KeresErrorDto> {
    if text.trim().is_empty() {
        return Err(KeresError::invalid_argument("nothing to copy — highlight text first").into());
    }
    crate::human::playback::write_clipboard(&text)
        .map_err(|error| KeresError::internal(format!("unable to write clipboard: {error}")).into())
}

/// Resolves a staged workspace file name to the absolute path the browser
/// needs for a live upload mirror. Same resolver replay uses, so record
/// and replay can never disagree about which file attaches.
#[tauri::command]
pub fn human_resolve_upload_path(
    state: State<'_, AppState>,
    name: String,
) -> Result<String, KeresErrorDto> {
    crate::human::playback::resolve_replay_upload_path(Some(&state.storage), &name)
        .map_err(KeresErrorDto::from)
}

/// One live-tab entry for the recorder's working-tab picker: drivable tabs
/// only (browser UI pages can never be automated), most-recently-active
/// first. Single source of truth — the picker never reimplements the
/// privileged-URL rule or the Active-first preference.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTabDto {
    pub page_id: String,
    pub url: String,
    pub title: String,
    pub active: bool,
}

#[tauri::command]
pub fn human_live_tabs(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<LiveTabDto>, KeresErrorDto> {
    let pages = state
        .sessions
        .list_pages(&session_id)
        .map_err(KeresErrorDto::from)?;
    let mut tabs: Vec<LiveTabDto> = pages
        .into_iter()
        .filter(|page| !crate::session::model::is_privileged_page_url(&page.url))
        .map(|page| LiveTabDto {
            page_id: page.page_id.clone(),
            url: page.url.clone(),
            title: page.title.clone(),
            active: page.state == crate::session::model::PageState::Active,
        })
        .collect();
    tabs.sort_by_key(|tab| !tab.active);
    Ok(tabs)
}

#[cfg(test)]
mod tests {
    use super::{
        dedup_staged_name, human_clipboard_write, prefer_live_page_id, preview_page_note,
        sanitize_staged_name, script_error_with_hint,
    };

    #[test]
    fn script_missing_var_error_names_available_vars() {
        use std::collections::BTreeMap;
        let scope: BTreeMap<String, String> = [
            ("pageHtml".to_string(), "<html>".to_string()),
            ("items".to_string(), "[]".to_string()),
        ]
        .into_iter()
        .collect();
        // The exact failure from the Clarence run: invented name + the truth.
        let out = script_error_with_hint(
            "script failed: Variable not found: page_source (line 1, position 27)".to_string(),
            &scope,
        );
        assert!(out.contains("page_source"), "{out}");
        assert!(
            out.contains("Available variables: items, pageHtml"),
            "{out}"
        );
        // Anything else passes through untouched.
        let same = script_error_with_hint("Function not found: frobnicate".to_string(), &scope);
        assert_eq!(same, "Function not found: frobnicate");
        let empty = script_error_with_hint(
            "script failed: Variable not found: x".to_string(),
            &BTreeMap::new(),
        );
        assert!(!empty.contains("Available variables"), "{empty}");
    }

    #[test]
    fn script_repair_message_carries_draft_and_error() {
        use super::script_repair_message;
        let msg = script_repair_message(
            "get topics",
            "{\"page_source\": \"HTML page source (31172 chars) — tag counts: <a=412\"}",
            "DATA ANALYSIS — todays_topics.csv (csv): columns: name, url",
            "for (let i = 0;;) {}",
            "parse: Syntax error",
        );
        assert!(msg.contains("get topics"), "{msg}");
        assert!(msg.contains("for (let i = 0;;) {}"), "{msg}");
        assert!(msg.contains("parse: Syntax error"), "{msg}");
        assert!(msg.contains("ONLY the corrected full Rhai script"), "{msg}");
        // The repair repeats the exact names (the invented-name failure).
        assert!(msg.contains("EXACT variable names"), "{msg}");
        assert!(msg.contains("page_source"), "{msg}");
        // Structural catalog rides along so the repair picks a real selector.
        assert!(msg.contains("tag counts: <a=412"), "{msg}");
        // The saved-file analysis rides along, so file repairs keep the
        // real columns instead of guessing them.
        assert!(msg.contains("todays_topics.csv"), "{msg}");
        assert!(msg.contains("columns: name, url"), "{msg}");
    }

    #[test]
    fn empty_scope_is_a_note_not_a_generation_block() {
        use super::empty_scope_note;
        use std::collections::BTreeMap;
        // No variables at all is legitimate for a saved-file cleaning
        // script — the note explains it instead of refusing generation.
        let err = empty_scope_note(&BTreeMap::new()).expect("note");
        assert!(err.contains("saved files"), "{err}");
        assert!(err.contains("parse_csv"), "{err}");
        assert!(err.contains("Do NOT reference any variable"), "{err}");
        assert!(!err.contains("add an Extract step"), "{err}");
        // The script_test failure: variable exists but holds nothing.
        let scope: BTreeMap<String, String> = [("page_source".to_string(), String::new())]
            .into_iter()
            .collect();
        let err = empty_scope_note(&scope).expect("note");
        assert!(err.contains("page_source"), "{err}");
        assert!(err.contains("Play"), "{err}");
        // Live values pass through silently.
        let scope: BTreeMap<String, String> = [("page_source".to_string(), "<html>".to_string())]
            .into_iter()
            .collect();
        assert!(empty_scope_note(&scope).is_none());
    }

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
    fn residual_anchor_states_prefix_and_never_stacks() {
        use crate::human::recording::{HumanStep, HumanStepKind};
        let step = |kind: HumanStepKind, url: Option<&str>| HumanStep {
            seq: 1,
            kind,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: url.map(str::to_string),
            variable: Some("topics".to_string()),
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        };
        let prefix = vec![
            step(
                HumanStepKind::Navigate,
                Some("https://www.nairaland.com/programming"),
            ),
            step(HumanStepKind::Extract, None),
        ];
        let anchored = super::anchor_residual_prompt("visit the board", &prefix);
        assert!(anchored.contains("do not redo"), "{anchored}");
        assert!(anchored.contains("CURRENT page state"), "{anchored}");
        assert!(
            anchored.contains("https://www.nairaland.com/programming"),
            "{anchored}"
        );
        assert!(anchored.contains("{{topics}}"), "{anchored}");
        // Named orders, not bare disclaimers: visited destinations and
        // fresh variables are listed explicitly.
        assert!(
            anchored.contains("Do not navigate to these again"),
            "{anchored}"
        );
        assert!(
            anchored.contains("Fresh data already available"),
            "{anchored}"
        );
        assert!(anchored.ends_with("visit the board"), "{anchored}");
        // Re-promotion never stacks anchors.
        assert_eq!(super::anchor_residual_prompt(&anchored, &prefix), anchored);
    }

    #[test]
    fn playback_dto_keeps_usage_nested_for_the_spend_line() {
        // Regression: a flat revision (`inputTokens` beside `provider`)
        // crashed the UI spend line (`slice.usage` undefined) and dropped
        // `unmeasured_calls`. The wire shape must stay nested.
        use crate::agent::model::{ModelUsage, UsageSlice};
        use crate::human::playback::HumanPlaybackResult;
        let mut usage = ModelUsage::default();
        usage.note(Some(1000), Some(200));
        usage.note(None, None);
        let result = HumanPlaybackResult {
            completed: 2,
            failed_step: None,
            error: None,
            usage: vec![UsageSlice {
                provider: "anthropic".to_string(),
                model: "claude-sonnet-4-5".to_string(),
                usage,
            }],
            cost_micro_usd: None,
            cost_exact: false,
            variables: std::collections::HashMap::new(),
            ai_fixes: Vec::new(),
            restarts: 0,
            final_page_id: String::new(),
            promotables: Vec::new(),
        };
        let dto = super::to_playback_dto(result, 2);
        let wire = serde_json::to_value(&dto).expect("dto serializes");
        let slice = &wire["usage"][0];
        assert_eq!(slice["provider"], "anthropic");
        assert_eq!(slice["usage"]["inputTokens"], 1000);
        assert_eq!(slice["usage"]["outputTokens"], 200);
        assert_eq!(slice["usage"]["modelCalls"], 2);
        assert_eq!(slice["usage"]["unmeasuredCalls"], 1);
        assert!(slice.get("inputTokens").is_none(), "flat shape is gone");
    }

    #[test]
    fn clipboard_write_rejects_empty_without_touching_the_os_clipboard() {
        // Empty/blank writes never reach arboard: a misclick in the
        // recorder cannot wipe the user's clipboard. (Non-empty writes are
        // deliberately untested — asserting them would clobber the
        // developer's real clipboard.)
        assert!(human_clipboard_write("".to_string()).is_err());
        assert!(human_clipboard_write("   ".to_string()).is_err());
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

    #[test]
    fn staged_names_are_sandbox_safe() {
        use std::path::Path;
        assert_eq!(
            sanitize_staged_name(Path::new("C:\\Users\\me\\My Resume (2026).PDF")),
            ("My_Resume__2026_".to_string(), "pdf".to_string())
        );
        assert_eq!(
            sanitize_staged_name(Path::new("!!!")),
            ("upload".to_string(), String::new())
        );
        assert_eq!(
            sanitize_staged_name(Path::new("archive.tar.gz")),
            ("archive_tar".to_string(), "gz".to_string())
        );
        let long = "a".repeat(100) + ".txt";
        let (stem, _) = sanitize_staged_name(Path::new(&long));
        assert_eq!(stem.len(), 48);
    }

    #[test]
    fn staged_names_dedup_without_clobbering() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            dedup_staged_name(dir.path(), "resume", "pdf").as_deref(),
            Some("resume.pdf")
        );
        std::fs::write(dir.path().join("resume.pdf"), "x").unwrap();
        assert_eq!(
            dedup_staged_name(dir.path(), "resume", "pdf").as_deref(),
            Some("resume_2.pdf")
        );
        std::fs::write(dir.path().join("resume_2.pdf"), "x").unwrap();
        assert_eq!(
            dedup_staged_name(dir.path(), "resume", "pdf").as_deref(),
            Some("resume_3.pdf")
        );
    }
}
