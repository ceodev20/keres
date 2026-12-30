//! Human playback — interprets a `HumanRecording` through the same
//! `AutomationManager` seam as agent replay. Variables (`{{Name}}`) are live
//! extracts; conditions are polled waits (not a workflow engine).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use calamine::Reader;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{
    ActionResult, AutomationOperation, ElementTarget, Locator, WaitForSelectorState,
};
use crate::errors::KeresError;
use crate::integrations::composio::ComposioManager;
use crate::session::manager::SessionManager;

/// How long an interaction step waits for its target element to appear before
/// giving up. Human-recorded flows navigate to SPAs whose DOM mounts after the
/// `load` event, so a click that fires immediately after `tab_open`/`navigate`
/// would otherwise fail with `ELEMENT_NOT_FOUND`. The wait mirrors Playwright's
/// auto-wait: bounded, engine-neutral, and non-fatal when the element truly is
/// absent (the underlying action then reports its own error). A generous bound
/// also lets anti-bot challenge pages (e.g. Cloudflare "Just a moment") auto-
/// resolve in a real browser before the interaction runs.
const AUTO_WAIT_TIMEOUT_MS: u64 = 30_000;
/// Short wait for the alternate locator form, only used when the primary
/// form never attached. Bounded so a doubly-stale step cannot stall a run.
const ALT_WAIT_TIMEOUT_MS: u64 = 5_000;

use super::recording::{
    ConditionOperator, ConditionSource, DynamicTarget, HumanRecording, HumanStep, HumanStepKind,
    OnStuck, StepResilience, DEFAULT_AI_FIX_BUDGET,
};
use crate::agent::model::{ModelUsage, UsageSlice};
use crate::agent::pricing;

/// Billed usage accumulated across the providers one run (or step) touches.
/// Keyed by (provider wire id, model id) so each slice prices correctly.
#[derive(Default)]
struct UsageLog {
    map: HashMap<(String, String), ModelUsage>,
}

impl UsageLog {
    fn note(
        &mut self,
        provider: crate::agent::model::ProviderKind,
        model: &str,
        input: Option<u64>,
        output: Option<u64>,
    ) {
        self.map
            .entry((provider.as_str().to_string(), model.to_string()))
            .or_default()
            .note(input, output);
    }

    fn merge(&mut self, slices: &[UsageSlice]) {
        for slice in slices {
            let entry = self
                .map
                .entry((slice.provider.clone(), slice.model.clone()))
                .or_default();
            entry.input_tokens = entry.input_tokens.saturating_add(slice.usage.input_tokens);
            entry.output_tokens = entry
                .output_tokens
                .saturating_add(slice.usage.output_tokens);
            entry.model_calls = entry.model_calls.saturating_add(slice.usage.model_calls);
            entry.unmeasured_calls = entry
                .unmeasured_calls
                .saturating_add(slice.usage.unmeasured_calls);
        }
    }

    fn slices(&self) -> Vec<UsageSlice> {
        let mut slices: Vec<UsageSlice> = self
            .map
            .iter()
            .map(|((provider, model), usage)| UsageSlice {
                provider: provider.clone(),
                model: model.clone(),
                usage: usage.clone(),
            })
            .collect();
        slices.sort_by(|a, b| (&a.provider, &a.model).cmp(&(&b.provider, &b.model)));
        slices
    }
}

/// One place AI (or a resilience option) intervened during a replay. Surfaced
/// in run history so users see exactly where the run deviated from the script.
/// `kind` is `"repaired"` (AI found a new selector) or `"skipped"` (an
/// optional step whose target wasn't on the page).
#[derive(Debug, Clone)]
pub struct AiFixRecord {
    pub step_seq: u32,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct HumanPlaybackResult {
    pub completed: usize,
    pub failed_step: Option<u32>,
    pub error: Option<String>,
    /// Provider-billed usage per answering model (empty = fully free run).
    pub usage: Vec<UsageSlice>,
    /// Post-replay promotion verdicts per AI step ("Save actions as
    /// steps"). Empty unless the run fully succeeded.
    pub promotables: Vec<crate::human::promote::PromotedCandidate>,
    /// Billed cost in micro-dollars; `None` = a slice has no known price.
    pub cost_micro_usd: Option<u64>,
    /// False when approximate (marketplace route or unmeasured calls).
    pub cost_exact: bool,
    pub variables: HashMap<String, String>,
    /// Interventions applied during this replay (AI repairs + optional skips).
    pub ai_fixes: Vec<AiFixRecord>,
    /// How many times the run restarted from step 1 (top-level restart
    /// steps and If then-do restarts). Surfaced so a restart-heavy run is
    /// visible instead of looking like a single clean pass.
    pub restarts: usize,
    /// The tab the run ended on. The recorder adopts it after a manual
    /// replay so the user keeps working where the flow left off — no
    /// tab-switch step needed just to continue recording.
    pub final_page_id: String,
    /// Non-fatal issues worth surfacing (for example a Keres alert reached
    /// some destinations but not all). Never contains page contents/secrets.
    pub warnings: Vec<String>,
}

/// Set when the user stops a replay mid-run. The run ends loudly with this
/// message (never silently) so a stopped run is distinguishable from a
/// failure — the frontend matches on it for the "Stopped" state.
pub const REPLAY_STOPPED_MSG: &str = "Replay stopped by the user.";

pub(crate) const MAX_SUB_FLOW_DEPTH: usize = 3;

/// Refuses the step kinds a sub-flow (RunRecording target) may not
/// contain: repeat blocks and restart steer the top-level loop, conditions
/// and AI steps are evaluated by the main loop with its managers, and tab
/// steps register in the main loop's tab registry. Sub-flows run linear
/// page/data work on the current page — anything else fails here with the
/// fix named, before a single sub-step runs. Pure, unit-tested.
pub(crate) fn validate_sub_flow_steps(
    sub: &crate::human::recording::HumanRecording,
    name: &str,
) -> Result<(), KeresError> {
    for step in &sub.steps {
        let what = match step.kind {
            crate::human::recording::HumanStepKind::Loop
            | crate::human::recording::HumanStepKind::EndLoop => Some("repeat blocks"),
            crate::human::recording::HumanStepKind::Restart => Some("restart"),
            crate::human::recording::HumanStepKind::If => Some("conditions"),
            crate::human::recording::HumanStepKind::Ai => Some("AI steps"),
            crate::human::recording::HumanStepKind::App => Some("app actions"),
            crate::human::recording::HumanStepKind::Http => Some("HTTP requests"),
            crate::human::recording::HumanStepKind::TabOpen
            | crate::human::recording::HumanStepKind::TabSwitch
            | crate::human::recording::HumanStepKind::TabClose => Some("tab steps"),
            _ => None,
        };
        if let Some(what) = what {
            return Err(KeresError::invalid_argument(format!(
                "“{name}” uses {what} (step {}) — sub-flows run linear steps on the current page; move {what} into the main flow",
                step.seq,
            )));
        }
    }
    Ok(())
}

/// One live progress event from a replay run. Emitted through the run's
/// progress sink (the Tauri command layer forwards these to the frontend's
/// `human-replay://progress` channel) so the user watches each step and AI
/// action instead of staring at a spinner. `event` is one of `started`,
/// `step`, `ai_call`, `ai_answer`, `finished`, `cancelled`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackProgress {
    pub run_id: String,
    pub event: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_seq: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_total: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
}

/// Receiver for [`PlaybackProgress`] events. A plain callback (not a Tauri
/// handle) so playback stays testable without an app — the command layer
/// wraps it with `app.emit(...)`.
pub type PlaybackProgressSink = Arc<dyn Fn(PlaybackProgress) + Send + Sync + 'static>;

/// Per-run controls for [`playback_recording_with_ai`]: who the progress
/// events belong to, how the user stops the run, and where the events go.
/// Default = silent, unstoppable, no human waits (unit tests, MCP, step
/// preview).
pub struct PlaybackRunOptions {
    pub run_id: String,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    pub progress: Option<PlaybackProgressSink>,
    /// How long a run may pause for a human to solve a verification
    /// challenge in the open browser (0 = disabled). Manual replays run
    /// headed with the user present; scheduled runs get a short window in
    /// case someone is at the machine; headless API contexts get none.
    pub human_wait_secs: u64,
    /// Optional Keres alert delivery for Notify steps.
    pub alert_sink: Option<Arc<dyn crate::tasks::alert::KeresAlertSink>>,
    /// Optional capability envelope (ADR-100) enforced before each step runs.
    pub authority: Option<crate::workflows::authority::WorkflowAuthority>,
}

impl Default for PlaybackRunOptions {
    fn default() -> Self {
        Self {
            run_id: String::new(),
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            progress: None,
            human_wait_secs: 0,
            alert_sink: None,
            authority: None,
        }
    }
}

impl PlaybackRunOptions {
    fn emit(
        &self,
        event: &str,
        message: String,
        step: Option<&HumanStep>,
        index: Option<usize>,
        total: Option<usize>,
        ok: Option<bool>,
    ) {
        let Some(sink) = self.progress.as_ref() else {
            return;
        };
        if self.run_id.is_empty() {
            return;
        }
        sink(PlaybackProgress {
            run_id: self.run_id.clone(),
            event: event.to_string(),
            message,
            step_seq: step.map(|s| s.seq),
            step_index: index,
            step_total: total,
            ok,
        });
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(std::sync::atomic::Ordering::SeqCst)
    }
}

static PAUSED_RUNS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::OnceLock::new();

fn paused_runs() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    PAUSED_RUNS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Pause or resume a running replay at its next safe step boundary.
pub fn set_run_paused(run_id: &str, paused: bool) {
    if let Ok(mut set) = paused_runs().lock() {
        if paused {
            set.insert(run_id.to_string());
        } else {
            set.remove(run_id);
        }
    }
}

pub fn run_is_paused(run_id: &str) -> bool {
    paused_runs()
        .lock()
        .map(|set| set.contains(run_id))
        .unwrap_or(false)
}

/// Page-read snippet for whole-page extracts: visible text by default,
/// full document HTML when the step asks for `html`. The HTML form is the
/// page-source-to-variable bridge — Script parse_html/extract_* work on it
/// (e.g. topic names + hrefs into a CSV). Both capped so a variable never
/// becomes a multi-megabyte dump (15k text, 500k HTML). Pure, unit-tested.
/// Text includes same-origin frame documents a reader actually sees;
/// cross-origin frames are skipped, never fabricated.
pub(crate) fn page_read_script(want_html: bool) -> String {
    if want_html {
        r#"(() => { try { return (document.documentElement.outerHTML || "").slice(0,8388608); } catch (_) { return ""; } })()"#.to_string()
    } else {
        r#"(() => { let text = (document.body.innerText || document.documentElement.innerText || ""); try { for (const f of Array.from(document.querySelectorAll("iframe,frame"))) { try { const d = f.contentDocument; if (d && d.body) { const t = (d.body.innerText || d.body.textContent || "").trim(); if (t) text += "\n" + t; } } catch (_) {} } } catch (_) {} return text.slice(0,15000); })()"#.to_string()
    }
}

/// True when the visible page is an anti-bot interstitial, not the content
/// the recording asked for. Cloudflare rotates wording; these are the stable
/// phrases its challenge documents use. Pure, unit-tested.
fn looks_like_bot_challenge(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "performing security verification",
        "just a moment",
        "enable javascript and cookies to continue",
        "checking your browser before accessing",
        "verifying you are human",
        "sorry, you have been blocked",
        "attention required",
        "access denied",
        "checking if the site connection is secure",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

/// Waits (bounded) for an anti-bot challenge to clear before a whole-page
/// extract reads HTML. `tab_open` returns on the challenge document's load
/// event, so without this the Script step receives the Cloudflare page and
/// writes a header-only CSV while reporting success.
fn wait_for_page_content(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    timeout: Duration,
) {
    let deadline = Instant::now() + timeout;
    loop {
        let probe = automation.execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script: r#"(() => (document.title || "") + "\n" + ((document.body && document.body.innerText) || ""))()"#.to_string(),
            },
        });
        let readable = probe
            .ok()
            .filter(|result| result.status == crate::automation::model::ActionStatus::Completed)
            .and_then(|result| result.data)
            .and_then(|data| data.as_str().map(str::to_string))
            .map(|text| !text.trim().is_empty() && !looks_like_bot_challenge(&text))
            .unwrap_or(false);
        if readable || Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Shortens a value for user-facing progress messages: one line, capped,
/// never leaking multi-kilobyte page dumps into the replay log. Pure.
fn progress_snippet(value: &str, limit: usize) -> String {
    let one_line: String = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= limit {
        return one_line;
    }
    format!("{}…", one_line.chars().take(limit).collect::<String>())
}

/// Runs one engine operation for replay paths, honoring the run's Stop
/// flag when present: waits poll against it, so Stop interrupts in-flight
/// waits instead of going dead until the timeout. `None` behaves exactly
/// like `AutomationManager::execute` (previews, MCP, tests).
fn exec_automation(
    automation: &AutomationManager,
    session_id: &str,
    operation: AutomationOperation,
    run_opts: Option<&PlaybackRunOptions>,
) -> Result<ActionResult, KeresError> {
    let request = crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation,
    };
    match run_opts {
        Some(run) => automation.execute_with_cancel(request, &run.cancel),
        None => automation.execute(request),
    }
}

/// Plain-language description of a step for the live replay log. Uses the
/// step's own label first (what the user named it), then a kind-specific
/// line — never internal kind names or selectors. Pure, unit-tested.
pub(crate) fn describe_step_for_user(step: &HumanStep) -> String {
    if let Some(label) = step
        .label
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        return progress_snippet(label, 90);
    }
    let short = |v: Option<&String>| v.map(|s| progress_snippet(s, 60)).filter(|s| !s.is_empty());
    match step.kind {
        HumanStepKind::Navigate | HumanStepKind::TabOpen => match short(step.url.as_ref()) {
            Some(url) => format!("Opening {url}"),
            None => "Opening a page".to_string(),
        },
        HumanStepKind::Click => match short(step.name.as_ref().or(step.text.as_ref())) {
            Some(target) => format!("Clicking “{target}”"),
            None => "Clicking".to_string(),
        },
        HumanStepKind::DoubleClick => "Double-clicking".to_string(),
        HumanStepKind::Fill | HumanStepKind::Type => {
            match short(step.name.as_ref().or(step.text.as_ref())) {
                Some(target) => format!("Typing into “{target}”"),
                None => "Typing".to_string(),
            }
        }
        HumanStepKind::Press => match short(step.key.as_ref()) {
            Some(key) => format!("Pressing {key}"),
            None => "Pressing a key".to_string(),
        },
        HumanStepKind::Select => "Choosing from a dropdown".to_string(),
        HumanStepKind::Scroll => "Scrolling the page".to_string(),
        HumanStepKind::Hover => "Hovering".to_string(),
        HumanStepKind::Extract => {
            let what = if step.attribute.as_deref() == Some("html") {
                "page HTML"
            } else {
                "page content"
            };
            match short(step.variable.as_ref()) {
                Some(var) => format!("Reading {what} into “{var}”"),
                None => format!("Reading {what}"),
            }
        }
        HumanStepKind::Wait => "Waiting for the page".to_string(),
        HumanStepKind::If => "Checking a condition".to_string(),
        HumanStepKind::TabSwitch => "Switching tabs".to_string(),
        HumanStepKind::TabClose => "Closing a tab".to_string(),
        HumanStepKind::ClipboardCopy => {
            let what = match step
                .meta
                .get("copySource")
                .map(|s| s.as_str())
                .unwrap_or("element")
            {
                "selection" => "highlighted text",
                "page" => "the page",
                _ => "the picked text",
            };
            match step.variable.as_ref().filter(|n| !n.trim().is_empty()) {
                Some(n) => format!("Copying {what} (also saving “{n}”)"),
                None => format!("Copying {what} to the clipboard"),
            }
        }
        HumanStepKind::ClipboardPaste => {
            match step
                .meta
                .get("pasteDest")
                .map(|s| s.as_str())
                .unwrap_or("focused")
            {
                "variable" => match step.variable.as_ref().filter(|n| !n.trim().is_empty()) {
                    Some(n) => format!("Saving the clipboard into “{n}”"),
                    None => "Saving the clipboard into a value".to_string(),
                },
                "element" => "Pasting into the picked field".to_string(),
                _ => "Pasting into the focused field".to_string(),
            }
        }
        HumanStepKind::Upload => "Uploading a file".to_string(),
        HumanStepKind::Screenshot => "Taking a screenshot".to_string(),
        HumanStepKind::Ai => "AI is deciding what to do".to_string(),
        HumanStepKind::App => {
            let slug = step
                .meta
                .get("toolSlug")
                .map(String::as_str)
                .unwrap_or("an app");
            format!("Using {slug}")
        }
        HumanStepKind::Read => "Reading into a variable".to_string(),
        HumanStepKind::Write => "Saving to a file".to_string(),
        HumanStepKind::Delete => {
            let base = step
                .meta
                .get("filePath")
                .or_else(|| step.meta.get("fileName"))
                .map(|p| p.replace('\\', "/"))
                .and_then(|p| p.rsplit('/').next().map(str::to_string))
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| "file".to_string());
            match step.meta.get("mode").map(|s| s.as_str()).unwrap_or("whole") {
                "first" => format!("Deleting the first line of {base}"),
                "last" => format!("Deleting the last line of {base}"),
                "nth" => format!(
                    "Deleting line {} of {base}",
                    step.meta.get("line").map(|s| s.as_str()).unwrap_or("?")
                ),
                _ => format!("Deleting {base}"),
            }
        }
        HumanStepKind::SetVariable => "Setting a value".to_string(),
        HumanStepKind::Transform => match step.variable.as_deref() {
            Some(var) => format!("Cleaning up for {{{{{var}}}}}"),
            None => "Cleaning up a value".to_string(),
        },
        HumanStepKind::Script => match step.variable.as_deref() {
            Some(var) => format!("Running a script for {{{{{var}}}}}"),
            None => "Running a script".to_string(),
        },
        HumanStepKind::Http => "Calling an API".to_string(),
        HumanStepKind::Notify => "Sending an alert".to_string(),
        HumanStepKind::RunRecording => {
            let name = step
                .run_recording
                .as_ref()
                .map(|s| s.recording_name.as_str())
                .or_else(|| step.meta.get("recordingName").map(|s| s.as_str()))
                .unwrap_or("saved flow");
            format!("Running the “{name}” flow")
        }
        HumanStepKind::Restart => "Restarting from the first step".to_string(),
        HumanStepKind::Loop => describe_loop_for_user(step),
        HumanStepKind::EndLoop => "Ending a repeat block".to_string(),
    }
}

/// Fallback success sniff for text-only tool outcomes (storage, files,
/// connectors — browser/tab calls carry the exact flag instead). Covers both
/// render shapes: browser actions render "done." (period) while connector
/// executes render "done:" (colon) — the colon-only check once misread every
/// successful navigate as failed while the browser had actually moved.
/// Scrape reads return content directly (JSON bulk, text, href, outerHTML, or
/// honest "(none)"): all are successful answers, not failures. Pure,
/// unit-tested.
pub(crate) fn outcome_looks_ok(outcome: &str) -> bool {
    outcome.starts_with("done.")
        || outcome.starts_with("done:")
        || outcome.starts_with("Available")
        || outcome.starts_with("URL:")
        || outcome.starts_with("Saved on this machine:")
        || outcome.starts_with("saved '")
        || outcome.starts_with("workspace files:")
        || outcome == "deleted."
        || outcome == "(none)"
        || outcome.starts_with('[')
        || outcome.starts_with('{')
        || outcome.starts_with('<')
        || outcome.starts_with("uploaded")
        || outcome.starts_with("loaded.")
        || outcome.starts_with("screenshot taken")
}

/// Detects a final answer that claims a service write happened. Used only
/// when every write in the step failed: an honest "couldn't send" answer is
/// allowed through, while "the report was sent" is rejected instead of
/// presenting a false success. Pure, unit-tested.
pub(crate) fn answer_claims_service_success(answer: &str) -> bool {
    let lower = answer.to_ascii_lowercase();
    const NEGATIVE: &[&str] = &[
        "not sent",
        "wasn't sent",
        "was not sent",
        "could not",
        "couldn't",
        "unable to",
        "did not",
        "didn't",
        "failed to",
        "no email",
        "not successfully",
        "not created",
        "not saved",
        "not posted",
        "not uploaded",
        "not scheduled",
    ];
    if NEGATIVE.iter().any(|phrase| lower.contains(phrase)) {
        return false;
    }
    // Structured answers are common for AI-decides steps: catch both the
    // success flag and its explicit false counterpart.
    let compact: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if [
        "\"email_sent\":false",
        "\"sent\":false",
        "\"success\":false",
        "\"successful\":false",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
    {
        return false;
    }
    if [
        "\"email_sent\":true",
        "\"sent\":true",
        "\"success\":true",
        "\"successful\":true",
    ]
    .iter()
    .any(|needle| compact.contains(needle))
    {
        return true;
    }
    const SUCCESS: &[&str] = &[
        "was sent",
        "has been sent",
        "email sent",
        "successfully",
        "delivered",
        "was created",
        "has been created",
        "was saved",
        "has been saved",
        "was posted",
        "has been posted",
        "was uploaded",
        "has been uploaded",
        "was scheduled",
        "has been scheduled",
    ];
    SUCCESS.iter().any(|phrase| lower.contains(phrase))
}

/// Live-log line for a service write: the action slug plus the service's own
/// receipt (spreadsheet id, updated range/cells, or the error). A
/// "successful" write of zero cells must read as suspicious live, not as a
/// confirmed save — the outcome snippet is the evidence. Capped; the receipt
/// is service metadata, not page content. Pure, unit-tested.
pub(crate) fn describe_service_write_for_user(args: &serde_json::Value, outcome: &str) -> String {
    let slug = args
        .get("tool_slug")
        .and_then(|value| value.as_str())
        .filter(|slug| !slug.trim().is_empty())
        .unwrap_or("service");
    format!("Saving via {slug} → {}", progress_snippet(outcome, 150))
}

/// Plain-language line for a Repeat step in the live replay log: row-mode
/// names the file, count-mode the times, while-mode the shape. Pure.
pub(crate) fn describe_loop_for_user(step: &HumanStep) -> String {
    if step.meta.get("loopMode").map(|s| s.as_str()) == Some("rows") {
        let base = step
            .meta
            .get("filePath")
            .map(|p| p.replace('\\', "/"))
            .and_then(|p| p.rsplit('/').next().map(str::to_string))
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "file".to_string());
        return format!("Repeating for each row in {base}");
    }
    if let Some(times) = step
        .meta
        .get("times")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return format!("Repeating {times} times");
    }
    if step.condition.is_some() {
        return "Repeating while the condition holds".to_string();
    }
    "Starting a repeat block".to_string()
}

/// Plain-language line for one AI tool call in the live replay log. Names
/// what the AI did (looked, opened, read, saved, ran) without tool jargon;
/// failures stay visible so a struggling run reads as struggling. Pure.
pub(crate) fn describe_ai_call_for_user(kind: &str, tool: &str, ok: bool) -> String {
    let doing = match tool {
        "snapshot" => "Looking at the page",
        "navigate" => "Opening a page",
        "click" => "Clicking",
        "fill" | "type" => "Typing",
        "press_key" => "Pressing a key",
        "scroll" => "Scrolling",
        "hover" => "Hovering",
        "select_option" => "Choosing from a dropdown",
        "get_text" => "Reading text from the page",
        "get_attribute" => "Reading a link from the page",
        "get_html" => "Reading the page structure",
        "evaluate" => "Reading data from the page",
        "wait_for_load" => "Waiting for the page to load",
        "screenshot" => "Taking a screenshot",
        "upload_file" => "Uploading a file",
        "list_tabs" | "switch_tab" => "Checking open tabs",
        "composio_list_tools" => "Looking up connected services",
        "composio_get_tool" => "Reading a service action's inputs",
        "composio_execute" => "Saving to a connected service",
        _ if kind == "files" => "Working with saved files",
        _ if kind == "data" => "Checking saved data",
        _ => "Working",
    };
    if ok {
        doing.to_string()
    } else {
        format!("{doing} — didn't work, trying something else")
    }
}

/// Shown when an AI step or AI repair cannot run — no provider connected, the
/// call failed, or the run's repair budget is spent. Replay pauses with this
/// message instead of inventing data: a loud stop is always better than a
/// silent fabricated value.
pub const AI_PROVIDER_REQUIRED_MSG: &str = "This step needs an AI decision, but no AI provider is connected. Connect one under Workflows → AI providers, then replay.";

/// Normalizes a provider/model hint from the UI. The recorder's "Auto" option
/// arrives as an empty or `"auto"` string — not as a missing key — and must
/// resolve to "no preference" (first configured provider / its first model).
/// Without this, `Some("")` skips the `unwrap_or_else` fallback and the
/// literal `""`/`"auto"` is sent to the provider API, which rejects it while
/// a concrete choice works fine.
pub fn normalize_provider_hint(hint: Option<String>) -> Option<String> {
    hint.map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("auto"))
}

/// Effective per-run cap on scoped AI fixes. `None` (recordings saved before
/// budgets existed, including every draft) gets the default; `Some(0)`
/// disables AI repairs for the whole run.
pub fn effective_ai_fix_budget(recording: &HumanRecording) -> u32 {
    recording.ai_fix_budget.unwrap_or(DEFAULT_AI_FIX_BUDGET)
}

/// Tool names the recorder's "AI decides" step may call. Mirrors the agent
/// catalog (`agent::tools`) so the recorder and the agent see the same
/// external actions; the recorder passes only these two, never browser or
/// workspace tools (replay owns the browser already).
pub(crate) const RECORDER_LIST_TOOLS_TOOL: &str = "composio_list_tools";
pub(crate) const RECORDER_GET_TOOL_TOOL: &str = "composio_get_tool";
pub(crate) const RECORDER_EXECUTE_TOOL: &str = "composio_execute";
/// Model turns per AI step. A login-class flow needs ~6 dependent calls
/// (see → click → see → fill → fill → submit → confirm → answer), and a
/// cautious model spends one call per turn — 4 turns only succeeded when the
/// model batched nearly perfectly (observed live: ~1 run in 20). A top-N
/// detail scrape (list + one visit per item, e.g. nairaland top-10 posters)
/// needs ~22 calls; observed live, a model doing one visit per turn burned
/// all 8 turns on 3 topics and never answered. A later live run with generic
/// guidance explored more (boards, then /recent, one syntax slip it
/// self-corrected) and died at 12 turns holding detail JSONs with authors —
/// 14 calls over 12 rounds. The next class of trace: ~20 calls over 16
/// rounds reaching page ~6 of 10 (one rejected blob-answer correctly
/// refused, one failed read survived mid-run) with ~8 calls still needed
/// for the last pages plus the service write and answer. 28 turns fit that
/// class at a one-call-per-turn pace with retry headroom. Safe to raise:
/// success exits early so typical cost is unchanged, and genuinely stuck
/// runs now die at ~3 consecutive dead redirects via the stuck streak —
/// the round cap binds only runs that keep making novel calls, which is
/// exactly what a 10-page scrape looks like.
const RECORDER_CONNECTOR_ROUNDS: usize = 28;
/// Automatic extension when 28 turns aren't enough: each chunk grants this
/// many more while the run keeps making genuinely new calls (see
/// `should_extend_budget`), so 100-page jobs scale themselves and small
/// jobs never notice. Bounded by [`RECORDER_CONNECTOR_MAX_ROUNDS`].
const RECORDER_CONNECTOR_EXTENSION: usize = 28;
/// Absolute turn ceiling per provider attempt (~200 rounds ≈ 220 calls ≈
/// 100 detail pages at the observed pace). Past it the run stops with
/// split-shape advice instead of burning unbounded provider time.
const RECORDER_CONNECTOR_MAX_ROUNDS: usize = 196;
/// New distinct call keys required since the last chunk boundary to earn
/// another extension. Looping runs trip the stuck streak long before this
/// matters; only sustained variety extends.
const EXTENSION_MIN_NEW_KEYS: usize = 10;
/// Past this many stored messages the request window compacts: the opening
/// instruction plus an auto-composed progress ledger plus the recent tail.
/// Context stays bounded on marathon runs; small runs never compact.
const HISTORY_COMPACT_AFTER: usize = 30;
/// Recent messages kept verbatim after compaction (~5–7 exchanges).
const HISTORY_KEEP_TAIL: usize = 20;

/// Tool specs offered to the model inside an "AI decides" step. Empty when
/// no integration key is saved — the step then behaves exactly as before
/// (pure text answer), so unconfigured setups never see phantom tools.
pub(crate) fn recorder_connector_tools(
    composio: Option<&ComposioManager>,
) -> Vec<crate::agent::provider::ToolSpec> {
    let usable = composio.is_some_and(|manager| manager.has_api_key());
    if !usable {
        return Vec::new();
    }
    vec![
        crate::agent::provider::ToolSpec {
            name: RECORDER_LIST_TOOLS_TOOL.to_string(),
            description: "List external services and actions available through Keres integrations (Slack, email, CRM, …). Read-only discovery: use it to find the right action, then read its inputs with composio_get_tool before calling composio_execute.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "toolkit": {"type": "string", "description": "Service filter, e.g. 'slack', 'gmail', 'apify' — always filter: unfiltered lists are a random sample of thousands"},
                    "limit": {"type": "integer", "description": "Max actions to list (1-200; big services like Apify have 100+ actions, so use 200 with the toolkit filter before concluding an action is missing)"}
                }
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_GET_TOOL_TOOL.to_string(),
            description: "Read one action's exact inputs (required + optional, with types and formats) before executing it. The list shows names only — this shows what to actually pass.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "tool_slug": {"type": "string", "description": "Action slug from composio_list_tools, e.g. 'SLACK_SEND_MESSAGE'"}
                },
                "required": ["tool_slug"]
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_EXECUTE_TOOL.to_string(),
            description: "Perform ONE action in an external service through Keres integrations (e.g. send a Slack message). Read its inputs with composio_get_tool first. For file/attachment inputs, pass a saved file name (see list_saved_files); Keres uploads it and fills the provider's s3key/mimetype. The replay was started by the user, so this step's actions are user-authorized.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "tool_slug": {"type": "string", "description": "Action slug from composio_list_tools, e.g. 'SLACK_SEND_MESSAGE'"},
                    "arguments": {"type": "object", "description": "Action inputs as a JSON object, shaped per composio_get_tool. For a file input, pass the saved file name or {name, ...}; Keres stages it automatically."},
                    "connected_account_id": {"type": "string", "description": "Optional specific connected account; omit to use the default"}
                },
                "required": ["tool_slug", "arguments"]
            }),
        },
    ]
}

/// Runs one model-supplied connector call against the integration boundary.
/// Pure dispatch over [`ComposioManager`]: validation errors and provider
/// failures come back as text the model can react to, never as a replay
/// crash. Every call is recorded by the caller in `ai_fixes` (slug + outcome
/// only — arguments may carry message text, so they stay out of history).
///
/// `allow_destructive` is the step's own delete toggle: delete-class actions
/// run only when the user ticked it. Reads and ordinary writes always run —
/// authorship plus pressing Run is the consent; this flag is the single
/// structural line against model-misread deletions.
/// Renders JSON with object keys sorted (recursively), so two argument
/// objects that differ only in key order compare equal. Arrays keep their
/// order (element order is meaning). Pure, unit-tested.
fn canonical_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let pairs: Vec<String> = keys
                .iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        canonical_json_string(key),
                        canonical_json(&map[*key])
                    )
                })
                .collect();
            format!("{{{}}}", pairs.join(","))
        }
        serde_json::Value::Array(items) => {
            let rendered: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", rendered.join(","))
        }
        _ => serde_json::to_string(value).unwrap_or_default(),
    }
}

/// JSON-quotes a string for canonical rendering.
fn canonical_json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("{text:?}"))
}

/// Marker stamped on a connector outcome served from the per-step memo.
/// The loop strips it before computing history keys (see
/// [`connector_history_key_source`]), so a repeat compares equal to the
/// original call: it produced nothing new, so it must not reset the stuck
/// guard or earn budget extension. Without this, cache hits fund the very
/// wandering the cache was built to stop (observed live: every `[reused]`
/// line read as fresh progress).
pub(crate) const CONNECTOR_REUSE_MARKER: &str = "[reused — not re-executed] ";

/// Suggests listed action slugs for a misspelled or invented one
/// ("APIFY_GET_RUN" → "APIFY_GET_RUN_DATASET_ITEMS"): substring match
/// either direction, case-insensitive, capped. The model composes slug
/// names from memory (observed live: APIFY_ACTOR_TASK_RUN_SYNC_GET_DATASET_ITEMS,
/// APIFY_GET_RUN, APIFY_DATASET_GET_ITEMS — none exist, each burned a full
/// turn); a concrete hint beats another guess. Pure, unit-tested.
fn suggest_action_slugs(attempted: &str, candidates: &[String]) -> Vec<String> {
    const MAX_SUGGESTIONS: usize = 3;
    const TOKEN_OVERLAP_MIN: f64 = 0.5;
    let needle = attempted.trim().to_uppercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut picked: Vec<String> = candidates
        .iter()
        .filter(|candidate| {
            let haystack = candidate.to_uppercase();
            haystack.contains(&needle) || needle.contains(&haystack)
        })
        .take(MAX_SUGGESTIONS)
        .cloned()
        .collect();
    // Second tier: token overlap for reordered inventions
    // ("APIFY_ACTOR_TASK_RUN_SYNC_GET_DATASET_ITEMS" shares 7/8 tokens
    // with the real "APIFY_RUN_ACTOR_SYNC_GET_DATASET_ITEMS" but no
    // substring). Fills remaining slots, best overlap first.
    if picked.len() < MAX_SUGGESTIONS {
        let needle_tokens: Vec<&str> = needle.split('_').collect();
        let mut scored: Vec<(String, f64)> = candidates
            .iter()
            .filter(|candidate| !picked.iter().any(|name| name == *candidate))
            .filter_map(|candidate| {
                let upper = candidate.to_uppercase();
                let hay_tokens: Vec<&str> = upper.split('_').collect();
                let shared = needle_tokens
                    .iter()
                    .filter(|token| hay_tokens.contains(token))
                    .count();
                let scale = needle_tokens.len().max(hay_tokens.len()).max(1) as f64;
                let overlap = shared as f64 / scale;
                if overlap >= TOKEN_OVERLAP_MIN {
                    Some((candidate.clone(), overlap))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        for (name, _) in scored {
            if picked.len() >= MAX_SUGGESTIONS {
                break;
            }
            picked.push(name);
        }
    }
    picked
}

/// Lists the attempted slug's own toolkit and returns close matches for
/// it. Toolkit guess is the slug's first segment ("APIFY_X" → "apify");
/// one free list lookup, only on misses. A failed lookup degrades to no
/// hints rather than a second error.
fn suggest_action_slugs_for(manager: &ComposioManager, attempted: &str) -> Vec<String> {
    let toolkit = attempted
        .split('_')
        .next()
        .map(|segment| segment.to_lowercase())
        .unwrap_or_default();
    if toolkit.is_empty() {
        return Vec::new();
    }
    manager
        .list_tools(Some(&toolkit), 200)
        .map(|tools| {
            let names: Vec<String> = tools.iter().map(|tool| tool.slug.clone()).collect();
            suggest_action_slugs(attempted, &names)
        })
        .unwrap_or_default()
}

/// Whether a lookup error means "no such action" (worth suggesting
/// alternatives for) as opposed to a transport/auth failure (worth
/// retrying unchanged). Pure, unit-tested.
fn connector_lookup_missed(error: &KeresError) -> bool {
    error.code == "CONNECTOR_NOT_FOUND"
        || error.message.to_lowercase().contains("not found")
        || error.message.to_lowercase().contains("does not exist")
}

/// Whether a successful outcome carries an explicitly EMPTY collection
/// (`items: []`, `count: 0`, Composio's `noResults: true` …). Conservative
/// by design: only unambiguous emptiness markers match — an empty-data
/// object (`data: {}`) or a truncated page does NOT count, so genuine
/// receipts (deletes, creates, confirmations) never misread as empty.
/// Empty successes are diagnosed, never budgeted: the query matched
/// nothing, so no progress was consumed. Pure, unit-tested.
fn connector_outcome_is_empty(outcome: &str) -> bool {
    const EMPTY_MARKERS: &[&str] = &[
        "\"items\": []",
        "\"items\":[]",
        "\"results\": []",
        "\"results\":[]",
        "\"records\": []",
        "\"rows\": []",
        "\"entries\": []",
        "\"data\": []",
        "\"count\": 0",
        "\"total\": 0",
        "\"noResults\": true",
        "\"noResults\":true",
    ];
    EMPTY_MARKERS.iter().any(|marker| outcome.contains(marker))
}

/// Strips volatile Composio envelope metadata (`"log_id": "…"`) from text.
/// Every execution mints a fresh log id, so two byte-identical answers
/// compare different and each re-run reads as novelty — observed live:
/// three empty scraper results differing ONLY in log_id funded two budget
/// extensions. Log ids are observability metadata, never decision input.
/// Byte-index scanning is UTF-8 safe (only ASCII delimiters are matched).
/// Pure, unit-tested.
fn strip_volatile_envelope(text: &str) -> String {
    fn cut_span(out: &str) -> Option<(usize, usize)> {
        let start = out.find("\"log_id\"")?;
        let colon = out[start + 8..].find(':')?;
        let mut idx = start + 8 + colon + 1;
        let bytes = out.as_bytes();
        while idx < out.len() && (bytes[idx] == b' ' || bytes[idx] == b'\t') {
            idx += 1;
        }
        if idx >= out.len() || bytes[idx] != b'"' {
            return None;
        }
        idx += 1;
        let mut end = idx;
        while end < out.len() && bytes[end] != b'"' {
            if bytes[end] == b'\\' {
                end += 1;
            }
            end += 1;
        }
        if end >= out.len() {
            return None;
        }
        end += 1;
        let mut cut = end;
        while cut < out.len() && (bytes[cut] == b' ' || bytes[cut] == b'\t') {
            cut += 1;
        }
        if cut < out.len() && bytes[cut] == b',' {
            return Some((start, cut + 1));
        }
        let mut head = start;
        while head > 0 && (bytes[head - 1] == b' ' || bytes[head - 1] == b'\t') {
            head -= 1;
        }
        if head > 0 && bytes[head - 1] == b',' {
            return Some((head - 1, end));
        }
        Some((start, end))
    }

    let mut out = text.to_string();
    while let Some((from, to)) = cut_span(&out) {
        out.replace_range(from..to, "");
    }
    out
}

/// Strips the duration receipt (`done: [8.2s] …`) for history keys: timing
/// jitter is observability, not progress — two identical answers seconds
/// apart must compare equal, or every re-run reads as novelty. Only the
/// exact `done: [<number>s]` shape is stripped; anything else passes
/// through untouched. Pure, unit-tested.
fn strip_duration_receipt(text: &str) -> String {
    let Some(rest) = text.strip_prefix("done: [") else {
        return text.to_string();
    };
    let Some(close) = rest.find(']') else {
        return text.to_string();
    };
    let numeric = rest[..close].strip_suffix('s').unwrap_or("");
    if numeric.is_empty() || !numeric.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return text.to_string();
    }
    if rest[close + 1..].starts_with(' ') {
        format!("done: {}", &rest[close + 2..])
    } else {
        text.to_string()
    }
}

/// History-key source for a tool outcome: memo-served repeats reconstruct
/// the original call's outcome, volatile envelope ids and duration receipts
/// are stripped, so repeats collapse onto one key — repetition reads as
/// repetition, not variety. Anything else passes through untouched. Pure,
/// unit-tested.
fn connector_history_key_source(outcome: &str) -> String {
    let base = match outcome.strip_prefix("done: ") {
        Some(rest) => match rest.strip_prefix(CONNECTOR_REUSE_MARKER) {
            Some(payload) => format!("done: {payload}"),
            None => outcome.to_string(),
        },
        None => outcome.to_string(),
    };
    strip_duration_receipt(&strip_volatile_envelope(&base))
}

/// Whether a connector failure is DETERMINISTIC — retrying it unchanged can
/// never succeed, so re-executing only burns turns and network time.
/// This mirrors `connector_invalid_request`'s own contract ("Retrying
/// without changes will not help"): validation rejections, catalog misses,
/// structural refusals, and service-side "invalid"s. Transport failures
/// ("action failed: …timeout…", "could not reach…") are NEVER deterministic
/// — those always re-execute. Successes never reach here (the success cache
/// is checked first), so a payload merely MENTIONING "invalid" stays cached
/// as the success it is. Pure, unit-tested.
fn connector_failure_is_deterministic(outcome: &str) -> bool {
    outcome.starts_with("invalid action request:")
        || outcome.starts_with("action lookup failed:")
        || outcome.contains("delete-type action")
        || outcome.starts_with("refused:")
        || outcome.to_lowercase().contains("invalid")
}

/// Whether a connector outcome is worth serving again from cache. Only
/// successes are cached: a failed or refused call retried with the same
/// arguments may still succeed (transient errors, a toggled permission), so
/// those ALWAYS re-execute — unless deterministic (see
/// [`connector_failure_is_deterministic`]), which serve verbatim from the
/// dead-set instead. Pure, unit-tested.
fn connector_outcome_cacheable(tool: &str, outcome: &str) -> bool {
    if tool == RECORDER_EXECUTE_TOOL {
        return outcome.starts_with("done:");
    }
    if tool == RECORDER_LIST_TOOLS_TOOL || tool == RECORDER_GET_TOOL_TOOL {
        return !(outcome.starts_with("action lookup failed:")
            || outcome.starts_with("connector tools are not available:")
            || outcome.starts_with("name the action to read")
            || outcome.starts_with("unknown connector action"));
    }
    false
}

/// Per-AI-step memo for connector calls: an identical call (same tool, same
/// arguments) is served from cache, never re-executed. Observed live: a
/// scraper step re-ran a pay-per-event actor four times and left a partial
/// sheet, then died by the stuck guard — repeats inside one step are retries
/// of an already-answered question, not fresh intent, and on paid or
/// side-effecting services each repeat costs real money or writes duplicate
/// rows. The memo lives next to `tool_history`, so the next step starts
/// uncached and genuine re-polling still works across steps.
/// Successful runs of ONE action allowed per AI step. The background-job
/// rule, enforced for every service equally: one call runs one job and
/// returns its whole result set, so the 4th success of the same action in
/// one step is never new work — it is a per-record retry, a tweaked-query
/// re-run, or a "just to be sure" duplicate, each costing money or minutes
/// on job services. Deliberately narrow so ordinary multi-entity work is
/// untouched: only SUCCESSES count (failures retry freely against flaky
/// backends), cache hits never count (nothing executed), and different
/// actions never interact (email 5 people via 5 different calls is fine —
/// the 4th success of the SAME send is where it stops and reports). The
/// refusal is byte-stable (no counters in the text) so repeats collapse
/// onto one history key and the stuck guard terminates the run instead of
/// funding it.
const EXECUTE_SUCCESSES_PER_SLUG_PER_STEP: usize = 3;

/// EMPTY successes allowed per AI step, all actions combined. Empties are
/// free on most job platforms (no results = no charge) so they rightly skip
/// the money budgets — but they still cost turns and minutes, and a run
/// chasing data across a dozen actions can burn them unboundedly (observed
/// live: 15 executes, most empty, 210s, no answer). Six failed queries is
/// enough signal to stop and replan; the refusal routes to answering with
/// what is held. Byte-stable, like the other refusals.
const MAX_EMPTY_EXECUTES_PER_STEP: usize = 6;

/// Action slugs shaped like background jobs (runners, scrapers, searches,
/// crawlers, queries, exports): one call runs one job whose cost and time
/// scale with result size. Observed live: three default-scoped 50-result
/// Reddit runs ($0.12 each) for a 5-record ask — the model never set a size
/// limit because nothing required it to. Conservative edges documented in
/// `call_arguments_set_scope`; the escape hatch keeps agency. Pure,
/// unit-tested.
fn is_job_like_slug(slug: &str) -> bool {
    const JOB_MARKERS: &[&str] = &[
        "RUN", "SCRAPE", "SEARCH", "CRAWL", "QUERY", "EXPORT", "EXTRACT", "DISCOVER", "HARVEST",
        // Collection fetches: `*_DATASET_ITEMS` and run/workflow lists return
        // the whole collection when unscoped (observed live: three unbounded
        // dataset fetches). Single-entity lookups (`GET_ACTOR`,
        // `GET_SHEET_NAMES`) carry none of these markers and stay free.
        "ITEMS", "LIST",
    ];
    let upper = slug.to_uppercase();
    JOB_MARKERS.iter().any(|marker| upper.contains(marker))
}

/// Deliberate-unbounded escape hatch: the model passes
/// `"__keres_unbounded_ok": true` (top level) when the platform genuinely
/// offers no size control. The key is stripped before the request leaves
/// (services never see it) and its presence in our logs keeps unbounded
/// runs a visible choice, never a default.
const UNBOUNDED_OK_KEY: &str = "__keres_unbounded_ok";

/// Whether call arguments scope the result size: a limit-ish key anywhere
/// in the object tree, an explicitly enumerated target list (exact URLs /
/// IDs / usernames — enumeration IS deliberate scope), or the
/// deliberate-unbounded hatch. Heuristic on purpose — actor vocabularies
/// vary (`limit`, `maxItems`, `resultsLimit`, `pageSize`, `take`, `top` …)
/// — biased toward precision over recall: a missed vocabulary only costs
/// the hatch turn, while a false pass would re-open unbounded spend.
/// Category selectors (`subreddit`, `searchTerms`, `query`, `keyword`) do
/// NOT pass alone — a category without a limit is unbounded. Exact `top` /
/// `first` (bare words like `country` must not smuggle `count` through).
/// Pure, unit-tested.
fn call_arguments_set_scope(args: &serde_json::Value) -> bool {
    /// Exact-item selectors: enumerating the targets IS the scope decision
    /// (5 URLs in, ≤5 results out — no limit key needed). Category
    /// selectors (subreddit, query, search terms) are deliberately absent:
    /// a category without a limit is unbounded.
    const EXACT_SCOPE_KEYS: &[&str] =
        &["starturls", "urls", "links", "ids", "usernames", "handles"];
    fn walk(value: &serde_json::Value, found: &mut bool) {
        if *found {
            return;
        }
        match value {
            serde_json::Value::Object(map) => {
                for (key, val) in map {
                    let key = key.to_lowercase();
                    let compact: String = key.chars().filter(|c| *c != '_' && *c != '-').collect();
                    if EXACT_SCOPE_KEYS.contains(&compact.as_str()) {
                        let enumerated = match val {
                            serde_json::Value::Array(items) => !items.is_empty(),
                            serde_json::Value::String(text) => !text.trim().is_empty(),
                            _ => false,
                        };
                        if enumerated {
                            *found = true;
                            return;
                        }
                    }
                    if key == UNBOUNDED_OK_KEY && val.as_bool().unwrap_or(false) {
                        *found = true;
                        return;
                    }
                    if key.contains("limit")
                        || key.contains("max")
                        || key.contains("take")
                        || key == "top"
                        || key == "first"
                        || key.contains("pagesize")
                        || key.contains("page_size")
                        || key.contains("perpage")
                        || key.contains("per_page")
                        || key.contains("results")
                            && (key.contains("limit")
                                || key.contains("max")
                                || key.contains("want"))
                        || key.contains("numberof")
                        || key.contains("number_of")
                        || (key.contains("count") && !key.contains("country"))
                        || key.contains("size")
                            && (key.contains("page")
                                || key.contains("batch")
                                || key.contains("result"))
                    {
                        *found = true;
                        return;
                    }
                    walk(val, found);
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, found);
                }
            }
            _ => {}
        }
    }
    let mut found = false;
    walk(args, &mut found);
    found
}

/// Removes the deliberate-unbounded hatch key (top level only) before the
/// arguments travel to the service — services must never see our control
/// plane. Pure, unit-tested.
fn strip_unbounded_hatch(args: &serde_json::Value) -> serde_json::Value {
    match args.as_object() {
        Some(map) if map.contains_key(UNBOUNDED_OK_KEY) => {
            let mut cleaned = map.clone();
            cleaned.remove(UNBOUNDED_OK_KEY);
            serde_json::Value::Object(cleaned)
        }
        _ => args.clone(),
    }
}

/// Our own connector tool names, tolerated with surrounding typos
/// (observed live: `comcomposio_execute` after a provider failover served
/// a weaker model). A call name containing the exact tool name MEANS that
/// tool — routed before the unknown-action arm. Never applied to service
/// slugs (those still fail honestly with Did-you-mean). Pure, unit-tested.
fn normalize_recorder_tool_name(name: &str) -> &str {
    if name.contains(RECORDER_EXECUTE_TOOL) {
        RECORDER_EXECUTE_TOOL
    } else if name.contains(RECORDER_GET_TOOL_TOOL) {
        RECORDER_GET_TOOL_TOOL
    } else if name.contains(RECORDER_LIST_TOOLS_TOOL) {
        RECORDER_LIST_TOOLS_TOOL
    } else {
        name
    }
}

/// Successful JOB actions (non-empty) allowed per AI step, all job actions
/// combined. The backstop against cross-action wandering: each fresh slug
/// carries its own per-slug budget, so without a total a run can spend
/// 3 paid calls on each of a dozen actions (observed live: ~$0.87 across
/// one step). Counts ONLY job-like actions (the scope vocabulary — runners,
/// scrapers, searches, collection fetches: the calls that cost money and
/// minutes). Free metadata reads (actor/store/sheet lookups) never consume
/// it — observed live: a run that spent its whole budget on free lookups
/// and had none left for the sheet write it was asked to do. Twelve covers
/// every legitimate single step several times over (a scrape-then-save
/// needs ~4 job calls); empties, failures, and cache hits never count.
/// Byte-stable refusal, like the per-slug one.
const MAX_EXECUTES_PER_STEP: usize = 12;

/// Job calls already paid for during ONE replay run, shared across its AI
/// steps. The per-step memo deliberately resets between steps so genuine
/// re-polling keeps working, but that left paid jobs re-runnable: a step that
/// ends without an answer hands the next step a fresh budget, and re-running
/// the same actor with the same input is a duplicate charge, not progress
/// (observed live: the same $0.40 job listed five times in one run). Only
/// JOB-shaped executes are recorded — a read re-listed after a write must
/// still see the write, so nothing else is cached here. `Arc<Mutex<..>>`
/// because playback runs on a blocking thread while the UI reads status.
#[derive(Default, Clone)]
pub(crate) struct RunJobLedger {
    paid: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
}

impl RunJobLedger {
    fn get(&self, key: &str) -> Option<String> {
        self.paid.lock().ok()?.get(key).cloned()
    }

    fn record(&self, key: String, outcome: String) {
        if let Ok(mut paid) = self.paid.lock() {
            paid.insert(key, outcome);
        }
    }
}

#[derive(Default)]
pub(crate) struct ConnectorCallMemo {
    seen: HashMap<String, String>,
    /// Deterministic failures by call key: identical retries can never heal
    /// (validation, catalog misses, structural refusals), so they serve the
    /// stored outcome verbatim — no network, no turn burn — and collapse
    /// onto one history key like any repeat. Per step, like everything here.
    dead: HashMap<String, String>,
    exec_counts: HashMap<String, usize>,
    exec_total: usize,
    empty_total: usize,
    /// Run-wide paid-job ledger (see [`RunJobLedger`]). `None` in unit tests
    /// and in the standalone step preview, where there is no run to share
    /// across.
    jobs: Option<RunJobLedger>,
}

impl ConnectorCallMemo {
    /// A step memo with no run ledger: unit tests and the standalone step
    /// preview behave exactly as before.
    fn with_jobs(jobs: Option<RunJobLedger>) -> Self {
        Self {
            jobs,
            ..Self::default()
        }
    }

    fn memo_key(
        call: &crate::agent::provider::NormalizedToolCall,
        allow_destructive: bool,
    ) -> String {
        // The delete permission rides the key: a refusal under allow=false
        // must never serve (or shadow) the same call under allow=true.
        // Reticking the toggle starts a fresh step (fresh memo) in
        // production; the key still carries the flag so no caller can alias
        // the two states within one memo.
        format!(
            "{}|{}|{}",
            call.name,
            canonical_json(&call.arguments),
            allow_destructive
        )
    }

    /// Action slug for the success cap, normalized (empty when the call
    /// names none — validation refuses those before any counting).
    fn exec_slug(call: &crate::agent::provider::NormalizedToolCall) -> String {
        call.arguments
            .get("tool_slug")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_uppercase()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn execute(
        &mut self,
        composio: Option<&ComposioManager>,
        call: &crate::agent::provider::NormalizedToolCall,
        allow_destructive: bool,
    ) -> String {
        self.execute_with_storage(composio, None, call, allow_destructive)
    }

    pub(crate) fn execute_with_storage(
        &mut self,
        composio: Option<&ComposioManager>,
        storage: Option<&crate::storage::StoragePaths>,
        call: &crate::agent::provider::NormalizedToolCall,
        allow_destructive: bool,
    ) -> String {
        let key = Self::memo_key(call, allow_destructive);
        if let Some(prior) = self.seen.get(&key) {
            let payload = prior.strip_prefix("done: ").unwrap_or(prior.as_str());
            return format!("done: {CONNECTOR_REUSE_MARKER}{payload}");
        }
        // Already paid for earlier in this RUN (a previous AI step): serving it
        // is the difference between one charge for a job and one charge per
        // step. Jobs only — a read must never be answered from a pre-write
        // snapshot.
        let job_paid = self
            .jobs
            .as_ref()
            .filter(|_| {
                normalize_recorder_tool_name(&call.name) == RECORDER_EXECUTE_TOOL
                    && is_job_like_slug(&Self::exec_slug(call))
            })
            .and_then(|jobs| jobs.get(&key));
        if let Some(prior) = job_paid {
            let payload = prior.strip_prefix("done: ").unwrap_or(prior.as_str());
            return format!("done: {CONNECTOR_REUSE_MARKER}{payload}");
        }
        // Deterministic failures serve verbatim: same call, same verdict —
        // no network, no turn burn. Byte-identical text collapses history
        // keys, so the stuck guard terminates the retry loop instead of
        // funding it (observed live: one bad STORE_GET shape retried 4
        // times, ~15s each, identical verdict).
        if let Some(prior) = self.dead.get(&key) {
            return prior.clone();
        }
        // Route on the typo-tolerant name so misspelled calls neither
        // bypass the budgets nor fail when the intent is obvious.
        let routed = normalize_recorder_tool_name(&call.name);
        if routed == RECORDER_EXECUTE_TOOL {
            // Empty-query backstop: empties skip the money budgets (no
            // results = no charge) but still cost turns and minutes —
            // observed live: a dozen empty runs across slugs, 210s, no
            // answer. Six failed queries is enough signal to stop FETCHING.
            // Reads and writes bypass: blocking the input-schema read or
            // the save would prevent the very recovery the refusal asks
            // for (observed live: the definition read refused, the run
            // never learned the right input shape).
            if self.empty_total >= MAX_EMPTY_EXECUTES_PER_STEP
                && is_job_like_slug(&Self::exec_slug(call))
            {
                return format!(
                    "refused: {MAX_EMPTY_EXECUTES_PER_STEP} service queries already came back empty in this step — the inputs are wrong, not the budget. Read the input schema (composio_get_tool) and fix ONE thing (actor id? query field? limit?), or answer with what you hold."
                );
            }
            // Total backstop first: cross-action wandering spends a fresh
            // per-slug budget on every new slug. Refuse BEFORE executing —
            // after refusal the model uses what it holds or answers, and
            // the next step starts fresh.
            if self.exec_total >= MAX_EXECUTES_PER_STEP {
                return format!(
                    "refused: this step already ran {MAX_EXECUTES_PER_STEP} service actions successfully — answer with what you hold. If more work is genuinely needed, say so in your answer and the next step continues."
                );
            }
            // Same action succeeding over and over in one step is the
            // per-record anti-pattern (observed live: one scraper job
            // re-run with tweaked queries until the user hit Stop).
            let slug = Self::exec_slug(call);
            if !slug.is_empty()
                && self.exec_counts.get(&slug).copied().unwrap_or(0)
                    >= EXECUTE_SUCCESSES_PER_SLUG_PER_STEP
            {
                return format!(
                    "refused: {slug} already succeeded {EXECUTE_SUCCESSES_PER_SLUG_PER_STEP} times in this step — use the results you hold, or answer. If more runs are genuinely needed, say so in your answer and the next step continues."
                );
            }
            // Scope-check ("AI in charge"): job-like actions refuse to run
            // unbounded. Observed live: three default-scoped 50-result jobs
            // for a 5-record ask — nothing required a size, so no size was
            // set. The refusal names the repair (and the deliberate hatch);
            // stable text, never cached, never executed.
            if is_job_like_slug(&slug) && !call_arguments_set_scope(&call.arguments) {
                return format!(
                    "refused: {slug} runs a background job with no result-size limit set — unbounded jobs cost money and time. Read its schema (composio_get_tool) for the size inputs (limit/maxItems/resultsLimit/…) and set one scoped to the task (e.g. 5 records → limit 5). If the platform truly offers no size control, pass `\"{UNBOUNDED_OK_KEY}\": true` deliberately."
                );
            }
        }
        let outcome = execute_recorder_connector_tool_with_storage(
            composio,
            storage,
            call,
            allow_destructive,
        );
        // Dead-set AFTER budgets (a refused call is already final) but
        // keyed the same: the next identical attempt serves this text with
        // zero work. Successes never land here (checked first above).
        if !connector_outcome_cacheable(routed, &outcome)
            && connector_failure_is_deterministic(&outcome)
        {
            self.dead.insert(key, outcome.clone());
            return outcome;
        }
        if connector_outcome_cacheable(routed, &outcome) {
            if routed == RECORDER_EXECUTE_TOOL {
                if connector_outcome_is_empty(&outcome) {
                    // Empty successes diagnose, they don't spend: the query
                    // matched nothing, so no progress was consumed — but the
                    // empty budget bounds the turn cost.
                    self.empty_total += 1;
                } else {
                    let slug = Self::exec_slug(call);
                    if !slug.is_empty() {
                        *self.exec_counts.entry(slug.clone()).or_insert(0) += 1;
                        // The money budget counts job actions only: free
                        // metadata reads must never starve the writes the
                        // task was asked to do.
                        if is_job_like_slug(&slug) {
                            self.exec_total += 1;
                            // Paid once per run, not once per step.
                            if let Some(jobs) = self.jobs.as_ref() {
                                jobs.record(key.clone(), outcome.clone());
                            }
                        }
                    }
                }
            }
            self.seen.insert(key, outcome.clone());
        }
        outcome
    }
}

/// Guidance for the recorder's AI step on using connected external services
/// (ANY service — scrapers, sheets, Slack, email, CRM). Five rules, sync
/// first: one blocking job call returns the whole result as JSON, so there
/// is no async dance to choreograph and no backend state to track. Unit-
/// tested for presence of every load-bearing phrase.
pub(crate) fn recorder_connector_guidance() -> &'static str {
    " You can use the user's connected external services (Slack, email, CRM, … — any connected app, not just email): call composio_list_tools with the service filter and limit 200 to discover the right action (big services have 100+ actions — an unfiltered or short list proves nothing), then composio_get_tool to read that action's exact inputs (required AND formats), then composio_execute to run it. Never invent inputs: read them first. For a file/attachment input (marked 'file'), pass the saved file name exactly as list_saved_files shows it - Keres uploads it and fills the provider's s3key/mimetype; never invent s3key. Only conclude an action is missing after a filtered limit-200 list. Work like an engineer across EVERY service you touch — collect first, write once, verify counts: (1) One job, one call — prefer SYNC actions: one call runs the whole job and returns all data as JSON, so there is nothing to observe mid-run. Never one call per expected item: set the task's number once (5 records → limit 5). Scope every job before running (unscoped jobs are refused): limit/maxItems/resultsLimit, or enumerate exact targets (URLs/IDs); control spend with result-COUNT limits, never with price caps below the platform's minimums. One deliberate right-sized process beats blind defaults; only pass \"__keres_unbounded_ok\": true with no size control. Empty results are diagnosis (wrong id? too-narrow query? limit zero?) — fix the QUERY, not the runner, never blindly re-run. A returned run/job id is for async fallback only (poll status/result with it, at most 3 checks, never re-run the starter): remember, Run ids are pointers, and pointers are only needed when no SYNC action exists. (2) Reads before writes: hold the FULL set (follow pages to done or a stated limit), then ONE batch write covering the full range — never one write call per record. Reconcile counts (fetched-N vs written-N must match; fix and rewrite on truncation, never leave partial saves silent); the receipt IS the confirmation. (3) STOP rule: the moment the result set is held AND the write returns its receipt, STOP calling tools and answer (URLs + counts). No verification re-reads, no catalog browsing after the receipt. A write is confirmed ONLY by a successful composio_execute receipt for it - a failed or refused call means it did NOT happen; never claim sent/saved/created/posted unless that receipt exists. (4) Repeat discipline: identical calls are NOT re-run inside this step (cached) — a retry with the same arguments cannot give a new answer; validation/shape failures never heal (change the input or move on), transport failures may retry once. Fresh data across steps (each step starts uncached). Slug grounding: call ONLY listed slugs, character-for-character — follow Did-you-mean, never guess; Shape your arguments as a JSON OBJECT, never a bare string or array. Prefer actions over browsing service dashboards. (5) No bespoke action is not a dead end: use the GENERIC runner — find the worker in the platform's STORE, CATALOG, SEARCH, or LIST actions (social posts live on their platform's actor, never a Google search), read its input schema, run once with worker id + full input."
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn execute_recorder_connector_tool(
    composio: Option<&ComposioManager>,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
) -> String {
    execute_recorder_connector_tool_with_storage(composio, None, call, allow_destructive)
}

pub(crate) fn execute_recorder_connector_tool_with_storage(
    composio: Option<&ComposioManager>,
    storage: Option<&crate::storage::StoragePaths>,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
) -> String {
    let Some(manager) = composio else {
        return "connector tools are not available: no integration key is saved.".to_string();
    };
    // Typo-tolerant routing for our own tool names (see
    // `normalize_recorder_tool_name`); service slugs still match exactly.
    let routed = normalize_recorder_tool_name(&call.name);
    if routed == RECORDER_LIST_TOOLS_TOOL {
        let toolkit = call
            .arguments
            .get("toolkit")
            .and_then(|value| value.as_str())
            .filter(|value| !value.trim().is_empty());
        // Big services outgrew the old 50-cap: Apify ships 113 actions, so
        // a 50-cut hid the actor-run tools and the model concluded "no
        // scraping action exists" after listing twice. Filtered lists go to
        // 200 (the whole toolkit); unfiltered stays 50 (a random global
        // sample is exploration, not evidence).
        let limit = call
            .arguments
            .get("limit")
            .and_then(|value| value.as_u64())
            .map(|value| value.clamp(1, 200) as usize)
            .unwrap_or(if toolkit.is_some() { 200 } else { 50 });
        return match manager.list_tools(toolkit, limit) {
            // Uniform "done:" success shape (like executes): the memo
            // serves repeats byte-reconstructable, so a repeat compares
            // equal to the original and reads as repetition, not novelty.
            Ok(tools) => format!("done: {}", recorder_tool_list_preview(&tools)),
            Err(error) => format!("action lookup failed: {error}"),
        };
    }
    if routed == RECORDER_GET_TOOL_TOOL {
        let slug = call
            .arguments
            .get("tool_slug")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim();
        if slug.is_empty() {
            return "name the action to read (tool_slug from composio_list_tools).".to_string();
        }
        return match manager.get_tool(slug) {
            Ok(tool) => format!("done: {}", recorder_tool_schema_preview(&tool)),
            Err(error) => {
                // Invented slugs burn a full turn each (observed live:
                // three guessed Apify names, none real). On a miss, answer
                // with close listed names so the next call is grounded —
                // one free list lookup, never another guess.
                if connector_lookup_missed(&error) {
                    let hints = suggest_action_slugs_for(manager, slug);
                    if !hints.is_empty() {
                        return format!(
                              "action lookup failed: {error}. Did you mean: {}? Call ONLY slugs printed by composio_list_tools, copied exactly.",
                              hints.join(", ")
                          );
                    }
                }
                format!("action lookup failed: {error}")
            }
        };
    }
    if routed == RECORDER_EXECUTE_TOOL {
        let obj = match call.arguments.as_object() {
            Some(obj) => obj,
            None => return "tool arguments must be a JSON object.".to_string(),
        };
        // Shape coercion: weak models pass a bare string (or array) where
        // an object belongs (observed live: an action called with invalid
        // args 4 times right after its schema was read). A JSON-object
        // string is parsed and used; anything else fails WITH the repair
        // named and an example — never a bare "invalid".
        let arguments = match obj.get("arguments") {
              None | Some(serde_json::Value::Null) => serde_json::Value::Object(Default::default()),
              Some(owned @ serde_json::Value::Object(_)) => strip_unbounded_hatch(owned),
              Some(serde_json::Value::String(text)) => {
                  match serde_json::from_str::<serde_json::Value>(text) {
                      Ok(parsed @ serde_json::Value::Object(_)) => strip_unbounded_hatch(&parsed),
                      _ => return "invalid action request: tool arguments must be a JSON object like {\"search\": \"reddit\"}, not a bare string — wrap the value in named fields from the action's schema.".to_string(),
                  }
              }
              _ => return "invalid action request: tool arguments must be a JSON object like {\"search\": \"reddit\"} — check the action's schema for the exact field names.".to_string(),
          };
        let mut request = crate::integrations::composio::ExecuteRequest {
            tool_slug: obj
                .get("tool_slug")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
            // Our control-plane keys never travel to the service.
            arguments,
            connected_account_id: obj
                .get("connected_account_id")
                .and_then(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string),
        };
        if let Err(error) = request.validate() {
            // The empty-slug fumble (observed live: an execute with no tool
            // name right before answering without saving) gets its fix
            // inline — the reminder names the exact repair.
            if request.tool_slug.trim().is_empty() {
                return format!(
                      "invalid action request: {error} Every composio_execute needs tool_slug copied character-for-character from composio_list_tools."
                  );
            }
            return format!("invalid action request: {error}");
        }
        // Structural delete line (conservative slug heuristic — a
        // write-class tool with destructive *effects* cannot be caught
        // this way, which the docs say plainly rather than oversell).
        if !allow_destructive
            && crate::integrations::composio::ToolActionClass::classify_slug(&request.tool_slug)
                == crate::integrations::composio::ToolActionClass::Destructive
        {
            return format!(
                "{} is a delete-type action, and this step doesn't allow those. Tick 'Allow this step to delete things' in the AI step to permit it.",
                request.tool_slug
            );
        }
        // `FileUploadable` inputs are the one shape Composio cannot take
        // from a local path: stage workspace files first and inject the
        // returned {name, mimetype, s3key}. Any failure is a clear local
        // refusal, never a provider call with an invented key.
        if let Some(storage) = storage {
            if let Err(error) = attach_saved_files(manager, storage, &mut request) {
                return format!("attachment upload failed: {error}");
            }
        }
        // Duration receipt: the model sees what each call COST in time
        // ("done: [8.2s] ..."), so a background job that takes seconds per
        // run reads as expensive before the model considers re-running it.
        // Service-agnostic cost-awareness: no per-service knowledge, just
        // the truth about the last call. The "[Ns]" sits after "done:"
        // (outcome checks key on that prefix) and travels into the memo,
        // so repeats reconstruct the identical receipt.
        let started = std::time::Instant::now();
        let outcome = manager.execute(&request);
        let elapsed = started.elapsed().as_secs_f32();
        return match outcome {
            Ok(result) if result.successful => {
                let receipt = format!(
                    "done: [{elapsed:.1}s] {}",
                    ComposioManager::preview_result(&result)
                );
                // Empty collections wear a success code (observed live:
                // three `items: []` scrapes, each "done"). Tag them at the
                // moment of return so the model diagnoses instead of
                // re-running — and the memo exempts them from budgets.
                if connector_outcome_is_empty(&receipt) {
                    format!("{receipt} [empty result — the query matched nothing; diagnose ONE thing (wrong id? too-narrow query? limit zero?) and change it, or report. Do not re-run unchanged.]")
                } else {
                    receipt
                }
            }
            Ok(result) => {
                let message = with_reconnect_hint(
                    &result.error.unwrap_or_else(|| "unknown error".to_string()),
                );
                let lowered = message.to_lowercase();
                if lowered.contains("not found") || lowered.contains("does not exist") {
                    let hints = suggest_action_slugs_for(manager, &request.tool_slug);
                    if !hints.is_empty() {
                        return format!(
                              "the service reported a failure: {message}. Did you mean: {}? Call ONLY slugs printed by composio_list_tools, copied exactly.",
                              hints.join(", ")
                          );
                    }
                }
                format!("the service reported a failure: {message}")
            }
            Err(error) => {
                let message = with_reconnect_hint(&error.to_string());
                if message.to_lowercase().contains("not found")
                    || message.to_lowercase().contains("does not exist")
                {
                    let hints = suggest_action_slugs_for(manager, &request.tool_slug);
                    if !hints.is_empty() {
                        return format!(
                              "action failed: {message}. Did you mean: {}? Call ONLY slugs printed by composio_list_tools, copied exactly.",
                              hints.join(", ")
                          );
                    }
                }
                format!("action failed: {message}")
            }
        };
    }
    format!(
        "unknown connector action '{}': only composio_list_tools, composio_get_tool, and composio_execute exist.",
        call.name
    )
}

/// True when a schema node declares Composio's `file_uploadable` marker,
/// including the object/array `anyOf` shape Gmail uses. Pure, unit-tested.
pub(crate) fn schema_is_file_uploadable(schema: &serde_json::Value) -> bool {
    if schema
        .get("file_uploadable")
        .and_then(|value| value.as_bool())
        == Some(true)
    {
        return true;
    }
    for key in ["anyOf", "oneOf", "allOf"] {
        if schema
            .get(key)
            .and_then(|value| value.as_array())
            .is_some_and(|items| items.iter().any(schema_is_file_uploadable))
        {
            return true;
        }
    }
    schema.get("items").is_some_and(schema_is_file_uploadable)
}

/// Stage every workspace file passed into a `file_uploadable` input and
/// replace it with the `{name, mimetype, s3key}` object the service expects.
/// The model never has to know an S3 key; it passes the saved file name.
fn attach_saved_files(
    manager: &ComposioManager,
    storage: &crate::storage::StoragePaths,
    request: &mut crate::integrations::composio::ExecuteRequest,
) -> Result<usize, String> {
    if !value_mentions_saved_file(storage, &request.arguments) {
        return Ok(0);
    }
    let tool = manager.get_tool(&request.tool_slug).map_err(|error| {
        format!(
            "could not read {} inputs to stage its file: {error}",
            request.tool_slug
        )
    })?;
    let properties = tool
        .input_schema
        .get("properties")
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    let tool_slug = request.tool_slug.clone();
    let arguments = request
        .arguments
        .as_object_mut()
        .ok_or_else(|| "tool arguments must be a JSON object".to_string())?;
    let mut uploaded = 0usize;
    for (name, schema) in &properties {
        if !schema_is_file_uploadable(schema) {
            continue;
        }
        let Some(value) = arguments.get_mut(name) else {
            continue;
        };
        let original = value.clone();
        let replacement = upload_attachment_value(manager, storage, &tool_slug, value)?;
        if replacement != original {
            *value = replacement;
            uploaded += 1;
        }
    }
    Ok(uploaded)
}

/// Walk arguments for something that looks like a saved file (a plain
/// filename, or an incomplete `{name,...}` attachment object). This gate
/// avoids an extra schema request on every ordinary action call.
fn value_mentions_saved_file(
    storage: &crate::storage::StoragePaths,
    value: &serde_json::Value,
) -> bool {
    match value {
        serde_json::Value::String(raw) => {
            !raw.trim().is_empty() && resolve_recorder_upload_path(storage, raw).is_ok()
        }
        serde_json::Value::Array(items) => items
            .iter()
            .any(|item| value_mentions_saved_file(storage, item)),
        serde_json::Value::Object(map) => {
            let staged = map
                .get("s3key")
                .and_then(|value| value.as_str())
                .is_some_and(|value| !value.trim().is_empty());
            if staged {
                return false;
            }
            if let Some(name) = map
                .get("name")
                .or_else(|| map.get("filename"))
                .and_then(|value| value.as_str())
            {
                return !name.trim().is_empty();
            }
            map.values()
                .any(|item| value_mentions_saved_file(storage, item))
        }
        _ => false,
    }
}

fn upload_attachment_value(
    manager: &ComposioManager,
    storage: &crate::storage::StoragePaths,
    tool_slug: &str,
    value: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    match value {
        serde_json::Value::String(raw) => upload_saved_file(manager, storage, tool_slug, raw),
        serde_json::Value::Array(items) => {
            let mut uploaded = Vec::with_capacity(items.len());
            for item in items {
                uploaded.push(upload_attachment_value(manager, storage, tool_slug, item)?);
            }
            Ok(serde_json::Value::Array(uploaded))
        }
        serde_json::Value::Object(map) => {
            let staged = map
                .get("s3key")
                .and_then(|value| value.as_str())
                .is_some_and(|value| !value.trim().is_empty());
            if staged {
                return Ok(value.clone());
            }
            let raw = map
                .get("name")
                .or_else(|| map.get("filename"))
                .and_then(|value| value.as_str())
                .ok_or_else(|| {
                    "an attachment needs a saved file name (call list_saved_files first)"
                        .to_string()
                })?;
            upload_saved_file(manager, storage, tool_slug, raw)
        }
        serde_json::Value::Null => Ok(serde_json::Value::Null),
        _ => Err("an attachment must be a saved file name or a file object".to_string()),
    }
}

fn upload_saved_file(
    manager: &ComposioManager,
    storage: &crate::storage::StoragePaths,
    tool_slug: &str,
    raw: &str,
) -> Result<serde_json::Value, String> {
    let absolute = resolve_recorder_upload_path(storage, raw)?;
    let path = std::path::Path::new(&absolute);
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "the attachment has no usable file name".to_string())?;
    let metadata =
        std::fs::metadata(path).map_err(|_| format!("could not read saved file '{filename}'"))?;
    if metadata.len() > crate::integrations::composio::client::MAX_UPLOAD_BYTES as u64 {
        return Err(format!(
            "'{filename}' is too large to attach (max {} MB)",
            crate::integrations::composio::client::MAX_UPLOAD_BYTES / (1024 * 1024)
        ));
    }
    let bytes =
        std::fs::read(path).map_err(|_| format!("could not read saved file '{filename}'"))?;
    let mimetype = upload_mimetype(filename);
    let uploaded = manager
        .upload_file(tool_slug, filename, mimetype, &bytes)
        .map_err(|error| format!("could not upload '{filename}': {error}"))?;
    Ok(uploaded.as_attachment())
}

fn upload_mimetype(filename: &str) -> &'static str {
    let extension = filename
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "txt" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Browser tools the recorder's AI step may call wherever a live page
/// exists — full replay, and preview once a page is attached (explicit
/// editor ids or the live fallback). Same names, specs, and argument shapes
/// as the agent catalog (built from it, never forked). Page tools execute
/// straight through the automation manager; tab tools route to the session
/// manager exactly like the agent runtime (they never become automation
/// operations). Replay/preview runs are user-started, so calls are
/// user-authorized exactly like the clicks around them.
pub(crate) const RECORDER_BROWSER_TOOLS: &[&str] = &[
    "snapshot",
    "click",
    "fill",
    "press_key",
    "scroll",
    "navigate",
    "list_tabs",
    "switch_tab",
    // Scraping set: snapshot shows text+href inline, but full scraping needs
    // reads + bulk extraction. get_* are Safe (no script permission);
    // evaluate runs page JS for top-N list extraction (user-authorized
    // replay/preview, same standing as clicks).
    "get_text",
    "get_attribute",
    "get_html",
    "evaluate",
    // Complex-scraping set: dynamic pages (wait_for_load), hover menus
    // (hover), filter/sort dropdowns (select_option), visual fallback
    // (screenshot, sparingly — DOM reads first).
    "wait_for_load",
    "hover",
    "select_option",
    "screenshot",
    // Form-file set: <input type="file"> uploads from the AI workspace
    // (sandboxed like list/read/write_saved_file — never arbitrary disk).
    "upload_file",
];

/// Specs for the replay-only browser tools, derived from the agent catalog
/// so the model learns one tool language everywhere. Pure, unit-tested.
pub(crate) fn recorder_browser_tools() -> Vec<crate::agent::provider::ToolSpec> {
    RECORDER_BROWSER_TOOLS
        .iter()
        .filter_map(|name| {
            crate::agent::tools::find(name).map(|tool| crate::agent::provider::ToolSpec {
                name: tool.name.to_string(),
                description: if tool.name == "list_tabs" || tool.name == "switch_tab" {
                    format!("{} (this run's session)", tool.description)
                } else if tool.name == "screenshot" {
                    format!(
                        "{} Use sparingly for visual confirmation only — DOM reads (snapshot/get_text/evaluate) come first. (acts on the replay's current page only)",
                        tool.description
                    )
                } else if tool.name == "wait_for_load" {
                    format!(
                        "{} Use after navigate/click when content loads dynamically (SPA, lazy lists) before snapshot/reads. (acts on the replay's current page only)",
                        tool.description
                    )
                } else if tool.name == "upload_file" {
                    format!(
                        "{} Pass {{\"target\": {{\"ref\": \"el_..\"}}}} — the snapshot's [el_..] id WITHOUT brackets — plus \"path\" naming a file from list_saved_files (workspace only, e.g. {{\"target\": {{\"ref\": \"el_..\"}}, \"path\": \"resume.pdf\"}}). Never invent paths. (acts on the replay's current page only)",
                        tool.description
                    )
                } else if tool.name == "click"
                    || tool.name == "fill"
                    || tool.name == "press_key"
                    || tool.name == "get_text"
                    || tool.name == "get_attribute"
                    || tool.name == "get_html"
                    || tool.name == "hover"
                    || tool.name == "select_option"
                {
                    format!(
                        "{} Pass {{\"target\": {{\"ref\": \"el_..\"}}}} — the snapshot's [el_..] id WITHOUT brackets. (acts on the replay's current page only)",
                        tool.description
                    )
                } else if tool.name == "evaluate" {
                    format!(
                        "{} For scraping lists: return JSON only as an EXPRESSION (never a bare `return`; statements need an IIFE), e.g. Array.from(document.querySelectorAll('a')).slice(0,10).map(a=>({{text:a.innerText.trim(),href:a.href}})). (acts on the replay's current page only)",
                        tool.description
                    )
                } else {
                    format!(
                        "{} (acts on the replay's current page only)",
                        tool.description
                    )
                },
                parameters: tool.parameters.clone(),
            })
        })
        .collect()
}

/// One AI-performed browser action captured for step materialization: the
/// tool name, its raw arguments, and — for element actions — the STABLE
/// locator resolved at call time. Refs are ephemeral (they die with the
/// session), so only resolved actions convert into replay steps; observers
/// (snapshot, list_tabs) and unresolved calls become skippable markers.
#[derive(Debug, Clone)]
pub(crate) struct RecorderAction {
    pub tool: String,
    pub arguments: serde_json::Value,
    pub locator: Option<Locator>,
    /// Tab URL at switch time (`switch_tab` only): page ids are ephemeral,
    /// but replay resolves tabs by URL hint.
    pub tab_url: Option<String>,
    pub succeeded: bool,
}

/// Element target inside AI call arguments, in every shape models send:
/// `{target:{ref}}`, `{target:"el_.."}`, flattened `{ref}`, or a CSS
/// selector in the same slots. Bracket-wrapped refs (`[el_..]`, copied
/// verbatim from snapshots) unwrap. Pure, unit-tested.
enum AiTarget {
    Ref(String),
    Css(String),
}

fn ai_action_target(args: &serde_json::Value) -> Option<AiTarget> {
    fn ref_of(value: &str) -> Option<AiTarget> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return None;
        }
        let unwrapped = trimmed
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .map(str::trim)
            .filter(|inner| inner.starts_with("el_"))
            .unwrap_or(trimmed);
        if unwrapped.starts_with("el_") {
            Some(AiTarget::Ref(unwrapped.to_string()))
        } else {
            Some(AiTarget::Css(unwrapped.to_string()))
        }
    }
    fn obj_ref(obj: &serde_json::Map<String, serde_json::Value>) -> Option<AiTarget> {
        for key in [
            "ref",
            "ref_id",
            "refId",
            "element_id",
            "elementId",
            "element",
        ] {
            if let Some(target) = obj.get(key).and_then(|v| v.as_str()).and_then(ref_of) {
                return Some(target);
            }
        }
        for key in ["selector", "css", "css_selector"] {
            if let Some(selector) = obj
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(AiTarget::Css(selector.to_string()));
            }
        }
        None
    }
    let obj = args.as_object()?;
    if let Some(target) = obj.get("target") {
        if let Some(nested) = target.as_object() {
            if let Some(found) = obj_ref(nested) {
                return Some(found);
            }
        }
        if let Some(text) = target.as_str() {
            if let Some(found) = ref_of(text) {
                return Some(found);
            }
        }
    }
    obj_ref(obj)
}

/// Runs one model-supplied browser call against the live page. Outcomes come
/// back as text the model can react to, never a replay crash — plus ALWAYS
/// an action marker (success with stable form, observer, or failure) so step
/// materialization can prove completeness instead of assuming it.
pub(crate) fn execute_recorder_browser_tool(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    call: &crate::agent::provider::NormalizedToolCall,
) -> (String, RecorderAction) {
    let marker = |succeeded: bool| RecorderAction {
        tool: call.name.clone(),
        arguments: call.arguments.clone(),
        locator: None,
        tab_url: None,
        succeeded,
    };
    let operation = match crate::agent::tools::build_operation(&call.name, page_id, &call.arguments)
    {
        Ok(operation) => operation,
        Err(error) => return (format!("browser action refused: {error}"), marker(false)),
    };
    let result = automation.execute(crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation,
    });
    match result {
        Err(error) => (format!("browser action failed: {error}"), marker(false)),
        Ok(outcome) => {
            let completed = outcome.status == crate::automation::model::ActionStatus::Completed;
            if completed {
                if recorder_step_settles(&call.name) {
                    settle_recorder_page(automation, session_id, page_id);
                }
                let action = capture_recorder_action(automation, session_id, page_id, call);
                (
                    render_recorder_browser_outcome(&call.name, &outcome),
                    action,
                )
            } else {
                (
                    render_recorder_browser_outcome(&call.name, &outcome),
                    marker(false),
                )
            }
        }
    }
}

/// Runs one model-supplied `upload_file` call with the workspace sandbox
/// enforced BEFORE the browser sees a path. Resolves aliases (`path`,
/// `files[0]`, `file`, `filename`, `value`) to a workspace file, refuses
/// escapes/missing files with model-actionable text, and rewrites the call
/// to the absolute path `build_operation` needs. Outcomes come back as text
/// the model can react to, never a replay crash — plus always an action
/// marker so step materialization stays lossless-only.
pub(crate) fn execute_recorder_upload_tool(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    storage: Option<&crate::storage::StoragePaths>,
    call: &crate::agent::provider::NormalizedToolCall,
) -> (String, RecorderAction) {
    let marker = |succeeded: bool| RecorderAction {
        tool: call.name.clone(),
        arguments: call.arguments.clone(),
        locator: None,
        tab_url: None,
        succeeded,
    };
    let Some(storage) = storage else {
        return (
            "saved files are not available in this run — cannot pick an upload file.".to_string(),
            marker(false),
        );
    };
    let Some(raw) = upload_path_arg(&call.arguments) else {
        return (
            "upload needs a file: call list_saved_files first, then pass {\"target\": {\"ref\": \"el_..\"}, \"path\": \"name.ext\"}."
                .to_string(),
            marker(false),
        );
    };
    let abs = match resolve_recorder_upload_path(storage, &raw) {
        Ok(abs) => abs,
        Err(refused) => return (refused, marker(false)),
    };
    let mut rewritten = call.arguments.clone();
    if let Some(obj) = rewritten.as_object_mut() {
        obj.insert("path".to_string(), serde_json::Value::String(abs));
        obj.remove("files");
        obj.remove("file");
        obj.remove("filename");
        obj.remove("value");
    }
    let resolved_call = crate::agent::provider::NormalizedToolCall {
        id: call.id.clone(),
        name: call.name.clone(),
        arguments: rewritten,
        thought_signature: None,
    };
    let (text, mut action) =
        execute_recorder_browser_tool(automation, session_id, page_id, &resolved_call);
    // The rewritten absolute path is what replay needs; keep the tool name
    // so materialization routes to the upload step.
    action.tool = call.name.clone();
    (text, action)
}

/// Captures a COMPLETED browser call for step materialization — always a
/// marker, so completeness is provable. Element actions resolve their ref to
/// the stable locator now (later the ref is dead); unresolved ones stay
/// markers with `succeeded: false` and block conversion. Observers
/// (snapshot + scraping reads) are markers the converter skips.
fn capture_recorder_action(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    call: &crate::agent::provider::NormalizedToolCall,
) -> RecorderAction {
    let marker = |succeeded: bool| RecorderAction {
        tool: call.name.clone(),
        arguments: call.arguments.clone(),
        locator: None,
        tab_url: None,
        succeeded,
    };
    match call.name.as_str() {
        "navigate" | "scroll" | "snapshot" | "get_text" | "get_attribute" | "get_html"
        | "evaluate" | "wait_for_load" | "screenshot" => marker(true),
        "click" | "fill" | "press_key" | "hover" | "select_option" | "upload_file" => {
            let locator = match ai_action_target(&call.arguments) {
                Some(AiTarget::Ref(ref_id)) => {
                    automation.resolve_ref_locator(session_id, page_id, &ref_id)
                }
                Some(AiTarget::Css(selector)) => Some(Locator::Css { selector }),
                None => None,
            };
            match locator {
                Some(locator) => RecorderAction {
                    locator: Some(locator),
                    ..marker(true)
                },
                None => marker(false),
            }
        }
        _ => marker(false),
    }
}

/// A replay step materialized from one AI-performed action: the frontend
/// step-kind name (`navigate`, `click`, …, `tabSwitch`) plus exactly the
/// fields replay reads (replay prefers `locator`, falls back to `selector`).
/// JSON-clean for the preview response, where the editor maps each onto a
/// draft step. `Extract` with `meta.scope = "page"` and no target reads
/// whole-page text — the same semantics as the hand-built page extract step.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializedStep {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locator: Option<Locator>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<std::collections::BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
}

/// Decides whether an AI run converts into replay steps ("Add N steps
/// instead") and builds them. Lossless-only, checked in order: no jumps
/// (branching needs the brain); every call browser-kind with a captured
/// action (no silent gaps — a model call the executor never saw blocks);
/// every action converted; steps non-empty; and the answer preserved
/// (single output var → page extract appended; empty answer → nothing to
/// lose; multi-value answers stay AI-driven). `allow_answer_drop` is ONLY
/// for post-replay promotion, where the caller has already proven no later
/// step reads the answer — the editor preview always passes false.
/// Anything else returns empty and the run stays AI-driven rather than
/// replaying half a flow. Pure, unit-tested.
pub(crate) fn materialization_gate(
    goto_seq: Option<u32>,
    record_kinds: &[String],
    actions: &[RecorderAction],
    output_vars: &str,
    answer: &str,
    allow_answer_drop: bool,
) -> Vec<MaterializedStep> {
    if goto_seq.is_some() {
        return Vec::new();
    }
    let browser_records = record_kinds
        .iter()
        .filter(|kind| kind.as_str() == "browser")
        .count();
    if actions.len() != browser_records {
        return Vec::new();
    }
    let var_names: Vec<&str> = output_vars
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    let single = var_names.len() == 1;
    let answered = !answer.trim().is_empty();
    if !single && answered && !allow_answer_drop {
        return Vec::new();
    }
    let answer_var = if single && answered {
        Some(var_names[0])
    } else {
        None
    };
    let (steps, complete) = materialize_ai_actions(actions, answer_var);
    // An extract with no demonstrated actions converts nothing real (the
    // value's provenance is unknown) — require at least one action step.
    if complete && !steps.is_empty() && steps.iter().any(|step| step.kind != "extract") {
        steps
    } else {
        Vec::new()
    }
}

/// Converts captured AI actions into replay steps. Returns the steps plus
/// whether conversion is COMPLETE: every non-observer action must have
/// succeeded with a stable form, otherwise the run stays AI-driven rather
/// than replaying half a flow. Observers (snapshot, list_tabs) need no step
/// and never block. `answer_var` (one output var + real answer text, decided
/// by the caller) appends a page-scope Extract so the value flow survives
/// without the model. Pure, unit-tested.
pub(crate) fn materialize_ai_actions(
    actions: &[RecorderAction],
    answer_var: Option<&str>,
) -> (Vec<MaterializedStep>, bool) {
    fn str_arg(args: &serde_json::Value, key: &str) -> Option<String> {
        args.get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
    fn int_arg(args: &serde_json::Value, key: &str) -> Option<i64> {
        args.get(key).and_then(|v| v.as_i64())
    }
    fn selector_of(locator: &Option<Locator>) -> Option<String> {
        match locator {
            Some(Locator::Css { selector }) => Some(selector.clone()),
            _ => None,
        }
    }
    fn blank(kind: &str) -> MaterializedStep {
        MaterializedStep {
            kind: kind.to_string(),
            url: None,
            selector: None,
            locator: None,
            value: None,
            key: None,
            meta: None,
            variable: None,
            attribute: None,
        }
    }
    // Every converted action emits a step — even verbatim repeats. A repeat
    // is usually iteration, not stutter (five "next page" clicks reach page
    // six; collapsing them to one would replay a different run). Repeating
    // an idempotent action (navigate to the same URL) is harmless, while
    // dropping a real iteration is silently wrong — so nothing collapses.
    let mut steps: Vec<MaterializedStep> = Vec::new();
    let mut complete = true;
    let mut emit = |step: MaterializedStep| {
        steps.push(step);
    };
    for action in actions {
        if !action.succeeded {
            complete = false;
            continue;
        }
        match action.tool.as_str() {
            "snapshot" | "list_tabs" | "get_text" | "get_attribute" | "get_html" | "evaluate"
            | "wait_for_load" => {}
            "navigate" => match str_arg(&action.arguments, "url") {
                Some(url) => emit(MaterializedStep {
                    url: Some(url),
                    ..blank("navigate")
                }),
                None => complete = false,
            },
            "click" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    ..blank("click")
                }),
                None => complete = false,
            },
            "fill" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    value: str_arg(&action.arguments, "value"),
                    ..blank("fill")
                }),
                None => complete = false,
            },
            "press_key" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    key: str_arg(&action.arguments, "key").or_else(|| Some("Enter".to_string())),
                    ..blank("press")
                }),
                None => complete = false,
            },
            "hover" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    ..blank("hover")
                }),
                None => complete = false,
            },
            "select_option" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    value: str_arg(&action.arguments, "value")
                        .or_else(|| str_arg(&action.arguments, "label")),
                    ..blank("select")
                }),
                None => complete = false,
            },
            "screenshot" => emit(MaterializedStep {
                ..blank("screenshot")
            }),
            "upload_file" => match &action.locator {
                Some(locator) => emit(MaterializedStep {
                    selector: selector_of(&Some(locator.clone())),
                    locator: Some(locator.clone()),
                    value: str_arg(&action.arguments, "path"),
                    ..blank("upload")
                }),
                None => complete = false,
            },
            "scroll" => {
                let x = int_arg(&action.arguments, "x").unwrap_or(0);
                let y = int_arg(&action.arguments, "y").unwrap_or(400);
                let mut meta = std::collections::BTreeMap::new();
                meta.insert("x".to_string(), x.to_string());
                emit(MaterializedStep {
                    value: Some(y.to_string()),
                    meta: Some(meta),
                    ..blank("scroll")
                });
            }
            "switch_tab" => match &action.tab_url {
                Some(url) if !url.trim().is_empty() => emit(MaterializedStep {
                    value: Some(url.clone()),
                    ..blank("tabSwitch")
                }),
                _ => complete = false,
            },
            _ => complete = false,
        }
    }
    if let Some(var) = answer_var.map(str::trim).filter(|v| !v.is_empty()) {
        let mut meta = std::collections::BTreeMap::new();
        meta.insert("scope".to_string(), "page".to_string());
        emit(MaterializedStep {
            variable: Some(var.to_string()),
            attribute: Some("text".to_string()),
            meta: Some(meta),
            ..blank("extract")
        });
    }
    (steps, complete)
}

/// Page-changing recorder actions settle before the model observes again:
/// best-effort wait-for-load (like the agent's `settle_after_navigate`), so
/// the next snapshot sees the NEW page, not the old one mid-unload. Without
/// this every click-navigation is a coin flip and the model burns turns
/// re-observing. Already-loaded pages resolve at once; failures are ignored
/// (the next snapshot reports reality either way). Gate is pure,
/// unit-tested.
pub(crate) fn recorder_step_settles(tool_name: &str) -> bool {
    matches!(tool_name, "navigate" | "click" | "press_key")
}

fn settle_recorder_page(automation: &AutomationManager, session_id: &str, page_id: &str) {
    let Ok(mut wait) =
        crate::agent::tools::build_operation("wait_for_load", page_id, &serde_json::json!({}))
    else {
        return;
    };
    if let AutomationOperation::WaitForLoadState { timeout_ms, .. } = &mut wait {
        *timeout_ms = Some(10_000);
    }
    let _ = automation.execute(crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: wait,
    });
}

/// Renders one finished browser action for the model. A non-Completed
/// outcome carries the REAL failure (code + message) — reporting "empty"
/// there once hid a failed snapshot behind a shrug and left users guessing
/// whether the page was blank or the tool was broken. Pure, unit-tested.
pub(crate) fn render_recorder_browser_outcome(
    tool_name: &str,
    outcome: &crate::automation::model::ActionResult,
) -> String {
    if outcome.status != crate::automation::model::ActionStatus::Completed {
        return recorder_browser_failure(outcome);
    }
    if tool_name == "snapshot" {
        return render_recorder_snapshot(&outcome.data);
    }
    if matches!(
        tool_name,
        "get_text" | "get_attribute" | "get_html" | "evaluate"
    ) {
        return render_recorder_scrape_value(&outcome.data);
    }
    if tool_name == "screenshot" {
        return render_recorder_screenshot_summary(&outcome.data);
    }
    if tool_name == "wait_for_load" {
        return "loaded.".to_string();
    }
    if tool_name == "upload_file" {
        return "uploaded file.".to_string();
    }
    "done.".to_string()
}

/// Short visual confirmation for screenshots: dimensions + format, never the
/// base64 payload (it would flood the model's context). Pure, unit-tested.
fn render_recorder_screenshot_summary(data: &Option<serde_json::Value>) -> String {
    let Some(data) = data.as_ref() else {
        return "screenshot taken.".to_string();
    };
    let width = data.get("width").and_then(|v| v.as_u64());
    let height = data.get("height").and_then(|v| v.as_u64());
    match (width, height) {
        (Some(w), Some(h)) => format!("screenshot taken ({w}x{h})."),
        _ => "screenshot taken.".to_string(),
    }
}

/// Renders scraped values for the model: null/empty becomes `(none)` so the
/// model tries another target instead of stalling; strings pass through
/// truncated; JSON (evaluate bulk extraction) compacts to bounded text.
/// Pure, unit-tested.
fn render_recorder_scrape_value(data: &Option<serde_json::Value>) -> String {
    let Some(data) = data.as_ref() else {
        return "(none)".to_string();
    };
    match data {
        serde_json::Value::Null => "(none)".to_string(),
        serde_json::Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                "(none)".to_string()
            } else {
                trimmed.chars().take(4000).collect()
            }
        }
        other => {
            let rendered = serde_json::to_string(other).unwrap_or_default();
            if rendered.trim().is_empty() || rendered == "null" {
                "(none)".to_string()
            } else {
                rendered.chars().take(4000).collect()
            }
        }
    }
}

/// One-line failure for a browser action: status plus the pipeline's own
/// error code and message (truncated, never secrets — error DTOs carry no
/// page content). Pure, unit-tested.
fn recorder_browser_failure(outcome: &crate::automation::model::ActionResult) -> String {
    let detail = outcome
        .error
        .as_ref()
        .map(|error| {
            let message: String = error.message.chars().take(200).collect();
            format!("{}: {message}", error.code)
        })
        .unwrap_or_else(|| "no detail".to_string());
    format!("browser action reported {:?} ({detail})", outcome.status)
}

/// Runs one model-supplied TAB call against this run's session (the agent
/// runtime routes these to the session manager, never the automation
/// pipeline — same here). Returns the outcome text plus the page id later
/// page tools must act on: `switch_tab` moves it, everything else keeps it.
/// Outcomes are text the model can react to, never a replay crash.
pub(crate) fn execute_recorder_tab_tool(
    sessions: &SessionManager,
    session_id: &str,
    call: &crate::agent::provider::NormalizedToolCall,
    current_page_id: &str,
) -> (String, String) {
    let keep = current_page_id.to_string();
    match call.name.as_str() {
        "list_tabs" => match sessions.list_pages(session_id) {
            Err(error) => (format!("could not list tabs: {error}"), keep),
            Ok(pages) => (render_recorder_tabs(&pages), keep),
        },
        "switch_tab" => {
            let Some(target) = switch_tab_target(call) else {
                return (
                    "switch_tab needs a pageId from list_tabs.".to_string(),
                    keep,
                );
            };
            match sessions.list_pages(session_id) {
                Err(error) => (format!("could not list tabs: {error}"), keep),
                Ok(pages) => match pages.iter().find(|page| page.page_id == target) {
                    None => (dead_tab_note(&target, &pages), keep),
                    Some(page) => (
                        format!(
                            "now on tab {} ({} — {}). Later page tools act on it.",
                            page.page_id,
                            if page.title.trim().is_empty() {
                                "(no title)".to_string()
                            } else {
                                page.title.chars().take(80).collect()
                            },
                            page.url.chars().take(120).collect::<String>()
                        ),
                        page.page_id.clone(),
                    ),
                },
            }
        }
        other => (
            format!("unknown tab action '{other}': only list_tabs and switch_tab exist."),
            keep,
        ),
    }
}

/// Reads the `pageId` argument of a `switch_tab` call: trimmed, never blank.
/// Pure, unit-tested.
fn switch_tab_target(call: &crate::agent::provider::NormalizedToolCall) -> Option<String> {
    call.arguments
        .get("pageId")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Session-drift choice: the user may close or add tabs by hand mid-run. When
/// the tracked page is gone — or alive but undrivable (blank new-tab pages
/// can never run actions) — move to the visible drivable page (Active first,
/// then Ready; privileged UI pages are never picked) and say so. Returns the
/// new page id plus the note for the model; `None` means stay (tracked page
/// alive and drivable, or nothing drivable live). Pure, unit-tested.
fn retarget_ai_page(
    pages: &[crate::session::model::PageModel],
    current_page_id: &str,
) -> Option<(String, String)> {
    use crate::session::model::{is_privileged_page_url, PageState};
    let drivable = |page: &&crate::session::model::PageModel| !is_privileged_page_url(&page.url);
    if let Some(current) = pages.iter().find(|page| page.page_id == current_page_id) {
        if drivable(&current) {
            return None;
        }
    }
    let next = pages
        .iter()
        .filter(drivable)
        .find(|page| page.state == PageState::Active)
        .or_else(|| {
            pages
                .iter()
                .filter(drivable)
                .find(|page| matches!(page.state, PageState::Ready | PageState::Active))
        })
        .or_else(|| pages.iter().find(drivable))?;
    let title: String = if next.title.trim().is_empty() {
        "(no title)".to_string()
    } else {
        next.title.chars().take(80).collect()
    };
    let url: String = next.url.chars().take(120).collect();
    Some((
        next.page_id.clone(),
        format!(
            "Note: the tab you were on is closed or cannot be driven (blank new-tab pages can't run actions). You are now on tab {} ({title} — {url}). Snapshot it before acting — never use refs from the old tab.",
            next.page_id
        ),
    ))
}

/// Explains a dead tab id with the LIVE set, so the model retargets instead
/// of dying on a stale id (tab ids are ephemeral). Pure, unit-tested.
fn dead_tab_note(target: &str, pages: &[crate::session::model::PageModel]) -> String {
    let live: Vec<String> = pages
        .iter()
        .map(|page| {
            format!(
                "{} ({})",
                page.page_id,
                page.url.chars().take(80).collect::<String>()
            )
        })
        .collect();
    format!(
        "tab '{target}' is not open. Live tabs now: {}. Call list_tabs and use a live page id.",
        if live.is_empty() {
            "none".to_string()
        } else {
            live.join(", ")
        }
    )
}

/// Renders the session's open tabs for the model: count first (so "how many
/// tabs" answers directly), then one line per tab with the id `switch_tab`
/// needs. Pure, unit-tested.
fn render_recorder_tabs(pages: &[crate::session::model::PageModel]) -> String {
    if pages.is_empty() {
        return "no open tabs in this session.".to_string();
    }
    let mut lines = vec![format!(
        "{} open tab{}:",
        pages.len(),
        if pages.len() == 1 { "" } else { "s" }
    )];
    for page in pages {
        lines.push(format!(
            "{} — {} ({})",
            page.page_id,
            if page.title.trim().is_empty() {
                "(no title)"
            } else {
                page.title.as_str()
            },
            page.url
        ));
    }
    lines.join("\n")
}

/// Renders a snapshot for the model via the agent's own renderer
/// ([`crate::agent::runtime::render_snapshot`]) — interactive-first, document
/// order, bounded. Refs are immediately usable in click/fill/press_key calls.
/// The recorder once had its own weaker copy (reverse order, no control
/// prioritization) that buried primary actions on big pages, so the model
/// scrolled past them and burned its turns. Never fork this again.
/// Pure, unit-tested.
fn render_recorder_snapshot(data: &Option<serde_json::Value>) -> String {
    let Some(data) = data.as_ref() else {
        return "the page snapshot came back empty.".to_string();
    };
    let snapshot: Result<crate::automation::model::PageSnapshot, _> =
        serde_json::from_value(data.clone());
    let Ok(snapshot) = snapshot else {
        return "the page snapshot was unreadable.".to_string();
    };
    crate::agent::runtime::render_snapshot(&snapshot)
}

/// Name of the local-data tool: read-only counts over Keres' own storage
/// (recordings, tasks, profile files). Works in preview and replay — no
/// page, no services needed.
pub(crate) const RECORDER_STORAGE_TOOL: &str = "storage_summary";

/// Spec for the local-data tool. Pure, unit-tested.
pub(crate) fn recorder_storage_tool() -> crate::agent::provider::ToolSpec {
    crate::agent::provider::ToolSpec {
        name: RECORDER_STORAGE_TOOL.to_string(),
        description: "Read-only counts over this machine's saved Keres data: workflow recordings, agent recordings, task files, and (when a profile is in context) that profile's saved files. Use it for questions about what is stored locally.".to_string(),
        parameters: serde_json::json!({
            "type": "object",
            "properties": {}
        }),
    }
}

/// Counts saved JSON data files under Keres storage: workflow recordings,
/// agent recordings, task files, plus the in-context profile's files when
/// known. Names and counts only — never paths or contents. Pure over the
/// filesystem (no network), unit-tested with temp dirs.
pub(crate) fn recorder_storage_summary(
    storage: &crate::storage::StoragePaths,
    profile_id: Option<&str>,
) -> String {
    fn count_json(dir: &std::path::Path, depth: u8, budget: &mut usize) -> usize {
        if depth == 0 || *budget == 0 {
            return 0;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(_) => return 0,
        };
        let mut count = 0usize;
        for entry in entries.flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            let path = entry.path();
            if path.is_dir() {
                count += count_json(&path, depth - 1, budget);
            } else if path.extension().is_some_and(|ext| ext == "json") {
                count += 1;
            }
        }
        count
    }
    let mut budget = 20_000usize;
    let workflows = count_json(&storage.human_recordings_dir, 1, &mut budget);
    let agent_recordings = count_json(&storage.recordings_dir, 1, &mut budget);
    let task_files = count_json(&storage.tasks_dir, 3, &mut budget);
    let mut summary = format!(
        "Saved on this machine: {workflows} workflow recording(s), {agent_recordings} agent recording(s), {task_files} task file(s)."
    );
    if let Some(profile) = profile_id.map(str::trim).filter(|id| !id.is_empty()) {
        let dir = storage.profiles_dir.join(profile);
        let files = count_json(&dir, 3, &mut budget);
        summary.push_str(&format!(
            " Profile '{profile}' holds {files} saved file(s)."
        ));
    }
    let workspace = ai_files_dir(storage);
    let saved = list_ai_files(&workspace);
    if saved.is_empty() {
        summary.push_str(" The AI file workspace is empty.");
    } else {
        summary.push_str(&format!(" AI workspace files: {}.", saved.join(", ")));
    }
    summary
}

/// Directory every AI-step file tool is sandboxed to: reads, writes, lists,
/// and deletes all stay inside it. Created on first write.
fn ai_files_dir(storage: &crate::storage::StoragePaths) -> std::path::PathBuf {
    storage.ai_files_dir.clone()
}

fn safe_screenshot_name(raw: &str) -> String {
    let mut out: String = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    while out.contains("..") {
        out = out.replace("..", ".");
    }
    let out = out.trim_matches('.').trim_matches('-').to_string();
    if out.is_empty() {
        "screenshot".to_string()
    } else {
        out.chars().take(80).collect()
    }
}

/// Decode a screenshot payload and write it into the ONE saved-files
/// workspace. Returns the workspace-relative path the user can browse.
fn save_recorder_screenshot(
    storage: &crate::storage::StoragePaths,
    step: &HumanStep,
    data: &crate::automation::model::ScreenshotData,
) -> Result<String, KeresError> {
    use base64::Engine;
    const MAX_BYTES: usize = 25 * 1024 * 1024;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.base64.as_bytes())
        .map_err(|_| KeresError::internal("screenshot payload was not valid base64"))?;
    if bytes.len() > MAX_BYTES {
        return Err(KeresError::invalid_argument(
            "screenshot is larger than the 25 MB saved-files limit",
        ));
    }
    let ext = match data.format {
        crate::automation::model::ScreenshotFormat::Png => "png",
        crate::automation::model::ScreenshotFormat::Jpeg => "jpg",
    };
    let folder = safe_screenshot_name(
        step.meta
            .get("recordingName")
            .or_else(|| step.meta.get("recording"))
            .map(String::as_str)
            .unwrap_or("recordings"),
    );
    let raw_name = step
        .meta
        .get("fileName")
        .or_else(|| step.meta.get("name"))
        .or(step.variable.as_ref())
        .map(String::as_str)
        .unwrap_or("");
    let stem = if raw_name.is_empty() {
        format!("step-{}", step.seq)
    } else {
        safe_screenshot_name(raw_name)
    };
    let rel = format!("screenshots/{folder}/{stem}.{ext}");
    let target = storage.ai_files_dir.join(&rel);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            KeresError::storage(format!("unable to create screenshot folder: {error}"))
        })?;
    }
    crate::storage::atomic_write(&target, &bytes).map_err(|error| {
        KeresError::storage(format!("unable to save screenshot: {}", error.message))
    })?;
    log::info!(
        "human playback: screenshot step {} saved {} bytes to {}",
        step.seq,
        bytes.len(),
        rel
    );
    Ok(rel)
}

/// Filenames (bounded) inside the workspace. Missing dir = empty, never an
/// error — a fresh workspace simply has nothing yet.
fn list_ai_files(dir: &std::path::Path) -> Vec<String> {
    fn walk(
        root: &std::path::Path,
        current: &std::path::Path,
        depth: usize,
        out: &mut Vec<String>,
    ) {
        if depth > 3 || out.len() >= 100 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(current) else {
            return;
        };
        let mut items: Vec<_> = entries.flatten().collect();
        items.sort_by_key(|entry| entry.file_name());
        for entry in items {
            if out.len() >= 100 {
                break;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(metadata) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let relative = relative.to_string_lossy().replace('\\', "/");
            if metadata.is_dir() {
                if crate::agent::workspace::resolve_sandboxed(root, &relative).is_ok() {
                    walk(root, &path, depth + 1, out);
                }
            } else if metadata.is_file()
                && crate::agent::workspace::resolve_existing_file(root, &relative).is_ok()
            {
                out.push(relative);
            }
        }
    }
    let mut names = Vec::new();
    walk(dir, dir, 0, &mut names);
    names.sort();
    names.truncate(100);
    names
}

/// Resolves a user/model-supplied name inside the workspace. Absolute paths
/// and `..` escapes are refused — the workspace is the whole world for
/// these tools.
fn resolve_ai_file(dir: &std::path::Path, name: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 160 {
        return Err("give a file name (up to 160 characters)".to_string());
    }
    crate::agent::workspace::resolve_sandboxed(dir, trimmed).map_err(|error| error.message)
}

/// Resolves a model-supplied upload path to an absolute file the BROWSER may
/// read. Workspace-first sandbox (same world as list/read/write_saved_file):
/// bare names resolve inside the AI workspace; absolute paths are accepted
/// ONLY when they stay inside the workspace. Everything must exist and be a
/// file — the browser reads it, so fail fast and honestly instead of sending
/// a dead path (mirrors `browser_upload`'s absolute + must-exist contract,
/// tightened to the workspace). Errors name the fix (list first, no
/// guessing). Pure over the filesystem, unit-tested with temp dirs.
pub(crate) fn resolve_recorder_upload_path(
    storage: &crate::storage::StoragePaths,
    raw: &str,
) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(
            "upload needs a file: call list_saved_files first, then pass {\"path\": \"name.ext\"}."
                .to_string(),
        );
    }
    if trimmed.len() > 512 {
        return Err("file path is too long (up to 512 characters)".to_string());
    }
    let dir = ai_files_dir(storage);
    let requested = std::path::Path::new(trimmed);
    // Bare workspace names go through the same `..`-proof resolver as the
    // file tools; absolute paths must canonicalize inside the workspace.
    if requested.is_absolute() {
        let canonical_file =
            crate::agent::workspace::resolve_legacy_workspace_path(&dir, trimmed, true).map_err(
                |_| {
                    "uploads stay inside the AI workspace — call list_saved_files and use one of those names."
                        .to_string()
                },
            )?;
        return Ok(canonical_file.to_string_lossy().to_string());
    }
    let resolved = crate::agent::workspace::resolve_existing_file(&dir, trimmed)
        .map_err(|_| {
            let saved = list_ai_files(&dir);
            if saved.is_empty() {
                format!(
                    "workspace file '{trimmed}' does not exist and the AI workspace is empty - write it with write_saved_file first."
                )
            } else {
                format!(
                    "workspace file '{trimmed}' does not exist - first run list_saved_files for the real names."
                )
            }
        })?;
    Ok(resolved.to_string_lossy().to_string())
}

/// Reads the file argument of an `upload_file` call in every shape models
/// send: `path`, `files[0]`, `file`, `filename`, or `value`. Pure,
/// unit-tested.
fn upload_path_arg(args: &serde_json::Value) -> Option<String> {
    let obj = args.as_object()?;
    if let Some(path) = obj.get("path").and_then(|v| v.as_str()) {
        if !path.trim().is_empty() {
            return Some(path.to_string());
        }
    }
    for key in ["filename", "file", "value"] {
        if let Some(path) = obj.get(key).and_then(|v| v.as_str()) {
            if !path.trim().is_empty() {
                return Some(path.to_string());
            }
        }
    }
    if let Some(files) = obj.get("files").and_then(|v| v.as_array()) {
        for entry in files {
            if let Some(path) = entry.as_str() {
                if !path.trim().is_empty() {
                    return Some(path.to_string());
                }
            }
        }
    }
    None
}

/// Resolves a hand-built Upload step's file for replay. Absolute paths keep
/// working (back-compat with recordings authored before the workspace), but
/// must exist; bare names resolve inside the AI workspace (where Choose
/// file… stages picks). Refusals name the fix instead of surfacing the
/// engine's bare "paths must be absolute". Pure over the filesystem,
/// unit-tested.
pub(crate) fn resolve_replay_upload_path(
    storage: Option<&crate::storage::StoragePaths>,
    raw: &str,
) -> Result<String, KeresError> {
    use crate::errors::ErrorCategory;
    let invalid =
        |message: String| KeresError::new("IPC_INVALID_ARGUMENT", ErrorCategory::Agent, message);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid(
            "upload step has no file — pick one with Choose file…".to_string(),
        ));
    }
    let Some(storage) = storage else {
        return Err(invalid(
            "cannot resolve the upload file without workspace storage".to_string(),
        ));
    };
    let dir = ai_files_dir(storage);
    let resolved = crate::agent::workspace::resolve_legacy_workspace_path(&dir, trimmed, true)
        .map_err(|error| invalid(error.message))?;
    Ok(resolved.to_string_lossy().to_string())
}

pub(crate) const RECORDER_LIST_FILES_TOOL: &str = "list_saved_files";
pub(crate) const RECORDER_READ_FILE_TOOL: &str = "read_saved_file";
pub(crate) const RECORDER_WRITE_FILE_TOOL: &str = "write_saved_file";
pub(crate) const RECORDER_DELETE_FILE_TOOL: &str = "delete_saved_file";
pub(crate) const RECORDER_WAIT_DOWNLOAD_TOOL: &str = "wait_for_download";

/// Specs for the workspace file tools. Reads/writes/list always run;
/// delete obeys the step's delete toggle at dispatch. Pure, unit-tested.
pub(crate) fn recorder_file_tools() -> Vec<crate::agent::provider::ToolSpec> {
    vec![
        crate::agent::provider::ToolSpec {
            name: RECORDER_LIST_FILES_TOOL.to_string(),
            description: "List files in the AI workspace, including Downloads/... (relative paths; shared with later steps). Call before reading — never guess file names.".to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_WAIT_DOWNLOAD_TOOL.to_string(),
            description: "After clicking a page download, wait for the new completed file to appear in the workspace Downloads folder. Optional filenameContains and timeoutMs; returns the workspace-relative path to read with read_saved_file.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filenameContains": {"type": "string", "description": "Optional part of the downloaded file name."},
                    "timeoutMs": {"type": "integer", "minimum": 1000, "maximum": 30000}
                }
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_READ_FILE_TOOL.to_string(),
            description: "Read a workspace file: text directly, documents (PDF/DOCX/XLSX/CSV/JSON/HTML...) through the local parser, or images through local OCR. Returns a bounded excerpt. Use the exact relative path from list_saved_files/wait_for_download.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"filename": {"type": "string", "description": "Workspace-relative file path"}},
                "required": ["filename"]
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_WRITE_FILE_TOOL.to_string(),
            description: "Save text to the AI workspace (later workflow steps read it by name). Use it when asked to save, export, or keep a result.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "filename": {"type": "string", "description": "File name, e.g. 'summary.txt'"},
                    "content": {"type": "string", "description": "Full text content"}
                },
                "required": ["filename", "content"]
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_DELETE_FILE_TOOL.to_string(),
            description: "Delete a workspace file. Only works when the step allows deletions.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"filename": {"type": "string"}},
                "required": ["filename"]
            }),
        },
    ]
}

/// Runs one model-supplied file call inside the workspace sandbox.
/// Outcomes are text the model can react to, never a crash. Pure over the
/// filesystem (no network).
#[cfg(test)]
pub(crate) fn execute_recorder_file_tool(
    storage: &crate::storage::StoragePaths,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
) -> String {
    execute_recorder_file_tool_since(storage, call, allow_destructive, 0)
}

pub(crate) fn execute_recorder_file_tool_since(
    storage: &crate::storage::StoragePaths,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
    download_since_ms: u64,
) -> String {
    const MAX_READ_CHARS: usize = 100_000;
    const MAX_WRITE_BYTES: usize = 1_000_000;
    let dir = ai_files_dir(storage);
    let filename = |call: &crate::agent::provider::NormalizedToolCall| {
        call.arguments
            .get("filename")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string()
    };
    if call.name == RECORDER_LIST_FILES_TOOL {
        let saved = list_ai_files(&dir);
        return if saved.is_empty() {
            "the AI workspace is empty — nothing saved yet.".to_string()
        } else {
            format!("workspace files: {}", saved.join(", "))
        };
    }
    if call.name == RECORDER_READ_FILE_TOOL {
        let name = filename(call);
        return match crate::agent::workspace::read_workspace_text(&dir, &name, MAX_READ_CHARS) {
            Ok((kind, text)) => {
                if text.trim().is_empty() {
                    format!("the {kind} file '{name}' has no readable text.")
                } else {
                    format!("[{kind}] {text}")
                }
            }
            Err(error) => format!("cannot read that file: {}.", error.message),
        };
    }
    if call.name == RECORDER_WAIT_DOWNLOAD_TOOL {
        let filename_contains = call
            .arguments
            .get("filenameContains")
            .and_then(|value| value.as_str());
        let timeout_ms = call
            .arguments
            .get("timeoutMs")
            .and_then(|value| value.as_u64())
            .unwrap_or(10_000)
            .clamp(1_000, 30_000);
        return match crate::agent::workspace::wait_for_download(
            &dir,
            download_since_ms,
            filename_contains,
            std::time::Duration::from_millis(timeout_ms),
        ) {
            Ok(file) => format!(
                "downloaded '{}' ({} bytes) - read it with read_saved_file.",
                file.relative_path, file.size
            ),
            Err(reason) => format!("wait_for_download: {reason}."),
        };
    }
    if call.name == RECORDER_WRITE_FILE_TOOL {
        let content = call
            .arguments
            .get("content")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let path = match resolve_ai_file(&dir, &filename(call)) {
            Ok(path) => path,
            Err(hint) => return format!("cannot save that file: {hint}."),
        };
        if content.len() > MAX_WRITE_BYTES {
            return format!("cannot save that file: content exceeds {MAX_WRITE_BYTES} bytes.");
        }
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return "cannot save that file: workspace unavailable.".to_string();
            }
        }
        return match std::fs::write(&path, content) {
            Ok(()) => format!(
                "saved '{}' ({} bytes) — later steps read it by that name.",
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("file"),
                content.len()
            ),
            Err(_) => "cannot save that file: workspace unavailable.".to_string(),
        };
    }
    if call.name == RECORDER_DELETE_FILE_TOOL {
        if !allow_destructive {
            return "deleting files needs the step's delete permission — tick 'Allow this step to delete things' in the AI step to permit it.".to_string();
        }
        let path = match resolve_ai_file(&dir, &filename(call)) {
            Ok(path) => path,
            Err(hint) => return format!("cannot delete that file: {hint}."),
        };
        return match std::fs::remove_file(&path) {
            Ok(()) => "deleted.".to_string(),
            Err(_) => "cannot delete that file: no such workspace file.".to_string(),
        };
    }
    format!("unknown file action '{}'.", call.name)
}

/// Auth-shaped failures name the fix: an expired/revoked service connection
/// is the #1 real-world cause (Gmail refresh tokens lapse), and a bare
/// error code makes the model paraphrase into "unable to connect". Pure,
/// unit-tested.
fn with_reconnect_hint(detail: &str) -> String {
    let lower = detail.to_ascii_lowercase();
    let auth_shaped = [
        "auth",
        "expir",
        "revok",
        "reconnect",
        "re-connect",
        "login",
        "consent",
    ]
    .iter()
    .any(|marker| lower.contains(marker));
    if auth_shaped {
        format!(
            "{detail} (Fix: the service connection probably expired — reconnect it in Settings → External integrations, then replay.)"
        )
    } else {
        detail.to_string()
    }
}

/// Names the services the model may actually act on, from live account
/// state — so "any connected app" means exactly the connected ones, and the
/// model asks the user to connect the rest instead of failing opaquely or
/// hallucinating access. Only usable (ACTIVE, enabled) accounts count;
/// names only, never ids or tokens. Pure, unit-tested.
pub(crate) fn connected_services_line(
    accounts: &[crate::integrations::composio::ConnectedAccount],
) -> Option<String> {
    let mut toolkits: Vec<String> = accounts
        .iter()
        .filter(|account| account.is_usable())
        .map(|account| account.toolkit.to_ascii_lowercase())
        .filter(|toolkit| !toolkit.is_empty())
        .collect();
    toolkits.sort();
    toolkits.dedup();
    if toolkits.is_empty() {
        return None;
    }
    Some(format!(
        " Connected services you can act on right now: {}. Anything else is not connected — do not try it; tell the user to connect it in Settings → External integrations first.",
        toolkits.join(", ")
    ))
}

/// Model-facing rendering of a discovered action catalog: slug, side-effect
/// class, REQUIRED input names, and a short description — bounded so
/// discovery cannot flood context. Required names matter: without them the
/// model guesses arguments (or concludes the action is unusable) instead of
/// calling it. Only names travel, never values or schemas.
fn recorder_tool_list_preview(tools: &[crate::integrations::composio::ToolInfo]) -> String {
    const LIMIT: usize = 200;
    let mut lines = vec![format!(
        "Available external actions ({} shown):",
        tools.len().min(LIMIT)
    )];
    for tool in tools.iter().take(LIMIT) {
        let description: String = tool.description.chars().take(120).collect();
        let required = tool
            .input_schema
            .get("required")
            .and_then(|value| value.as_array())
            .map(|names| {
                names
                    .iter()
                    .filter_map(|name| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .filter(|names| !names.is_empty())
            .map(|names| {
                let short: String = names.chars().take(80).collect();
                format!(" needs({short})")
            })
            .unwrap_or_default();
        lines.push(format!(
            "- {} [{}]{}: {}",
            tool.slug,
            tool.action_class.as_str(),
            required,
            description
        ));
    }
    if tools.len() > LIMIT {
        lines.push(format!("… {} more", tools.len() - LIMIT));
    }
    lines.join("\n")
}

/// Model-facing rendering of ONE action's inputs: required params with
/// types and formats, then optional ones — everything the model needs to
/// shape `arguments` without guessing. The list shows names only; actors
/// and scrapers die on invented inputs (wrong actorId formats, missing
/// input objects), so this is the bridge between "I found the action" and
/// "I called it correctly". Bounded: descriptions truncate, optional
/// params cap, values never travel (schemas only describe).
fn recorder_tool_schema_preview(tool: &crate::integrations::composio::ToolInfo) -> String {
    const MAX_OPTIONAL: usize = 15;
    let description: String = tool.description.chars().take(200).collect();
    let empty_map = serde_json::Map::new();
    let properties = tool
        .input_schema
        .get("properties")
        .and_then(|value| value.as_object())
        .unwrap_or(&empty_map);
    let required: Vec<&str> = tool
        .input_schema
        .get("required")
        .and_then(|value| value.as_array())
        .map(|names| {
            names
                .iter()
                .filter_map(|name| name.as_str())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    fn param_line(name: &str, schema: &serde_json::Value) -> String {
        let uploadable = schema_is_file_uploadable(schema);
        let kind = if uploadable {
            "file"
        } else {
            schema
                .get("type")
                .and_then(|value| value.as_str())
                .unwrap_or("?")
        };
        let hint: String = schema
            .get("description")
            .and_then(|value| value.as_str())
            .map(|text| text.chars().take(100).collect())
            .unwrap_or_default();
        let line = if hint.is_empty() {
            format!("- {name} ({kind})")
        } else {
            format!("- {name} ({kind}): {hint}")
        };
        if uploadable {
            format!("{line} [pass a saved file name - Keres uploads it]")
        } else {
            line
        }
    }
    let mut lines = vec![format!(
        "{} [{}]: {}",
        tool.slug,
        tool.action_class.as_str(),
        description
    )];
    let mut needs: Vec<String> = Vec::new();
    for name in &required {
        let line = properties
            .get(*name)
            .map(|schema| param_line(name, schema))
            .unwrap_or_else(|| format!("- {name}"));
        needs.push(line);
    }
    if needs.is_empty() {
        lines.push("needs: (none — call with {})".to_string());
    } else {
        lines.push("needs:".to_string());
        lines.extend(needs);
    }
    let optional: Vec<(&String, &serde_json::Value)> = properties
        .iter()
        .filter(|(name, _)| !required.contains(&name.as_str()))
        .take(MAX_OPTIONAL + 1)
        .collect();
    if !optional.is_empty() {
        lines.push("optional:".to_string());
        for (name, schema) in optional.iter().take(MAX_OPTIONAL) {
            lines.push(param_line(name, schema));
        }
        if optional.len() > MAX_OPTIONAL {
            lines.push(format!(
                "… {} more optional inputs (pass only what the task needs)",
                properties.len() - required.len() - MAX_OPTIONAL
            ));
        }
    }
    lines.join("\n")
}

/// Readable, redacted flow context for an AI subtask. Completed/current/later
/// markers and human labels only: never selectors, secret values, or page data.
/// Pure, unit-tested.
fn flow_overview(steps: &[HumanStep], current_seq: u32) -> String {
    steps
        .iter()
        .map(|step| {
            let status = if step.seq < current_seq {
                "[done]"
            } else if step.seq == current_seq {
                "[current]"
            } else {
                "[next]"
            };
            let label = describe_step_for_user(step);
            let output = step
                .variable
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| format!(" -> {{{{{value}}}}}"))
                .unwrap_or_default();
            format!("{status} {}. {label}{output}", step.seq)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Strips one markdown fence pair from model output. Pure, unit-tested.
fn strip_code_fences(text: &str) -> String {
    let mut cleaned = text.trim().to_string();
    if cleaned.starts_with("```") {
        if let Some(start) = cleaned.find('\n') {
            cleaned = cleaned[start + 1..].to_string();
        }
        if let Some(end) = cleaned.rfind("```") {
            cleaned = cleaned[..end].to_string();
        }
        cleaned = cleaned.trim().to_string();
    }
    cleaned
}

/// What the model can reach inside one "AI decides" step. Lifetimes keep
/// every handle borrowed: the callers (playback loop, preview command)
/// own the managers. `automation` (+ session/page) exists only at replay —
/// preview has no page, so browser tools are withheld there rather than
/// offered and hallucinated.
pub(crate) struct RecorderAiContext<'a> {
    pub ai: &'a crate::agent::manager::AiProviderManager,
    pub composio: Option<&'a ComposioManager>,
    pub automation: Option<&'a AutomationManager>,
    pub sessions: Option<&'a SessionManager>,
    pub session_id: Option<&'a str>,
    pub page_id: Option<&'a str>,
    pub storage: Option<&'a crate::storage::StoragePaths>,
    pub profile_id: Option<&'a str>,
    /// Paid job calls from earlier steps of the SAME run, so an identical job
    /// is never charged twice across a multi-step replay. `None` for the
    /// standalone step preview (no run to share).
    pub jobs: Option<&'a RunJobLedger>,
    /// Download files at/after this run will not appear mid-step from older
    /// activity; wait_for_download uses it as the lower time bound.
    pub download_since_ms: u64,
}

/// Outcome of one "AI decides" step: answer text (for `{{vars}}`), one
/// history record per tool call, an optional jump target when the model
/// answered with a goto directive instead of values, and — when there is no
/// answer — the honest reason (which providers were tried and how each
/// failed). Callers surface `error`, never a generic "no provider".
/// `actions` captures every browser call (success, observer, or failure
/// marker) so step materialization can prove completeness.
pub(crate) struct RecorderAiOutcome {
    pub text: Option<String>,
    pub records: Vec<AiFixRecord>,
    pub goto_seq: Option<u32>,
    pub error: Option<String>,
    pub actions: Vec<RecorderAction>,
    /// Billed usage for every model call this step made, per answering model.
    pub usage: Vec<UsageSlice>,
}

/// Outcome-aware repetition nudge for the AI run loop. `history` holds one
/// `(tool_name, shortened outcome + distinguishing args)` per call made so
/// far this step.
/// A model that repeats a dead action must be redirected, not left to burn
/// the turn budget: two identical results from the same tool, or three calls
/// to one tool with no answer, each name the escape. Site-agnostic — this is
/// what makes a first run intelligent on pages the prompt never mentions.
/// Pure, unit-tested.
pub(crate) fn repeat_nudge(history: &[(String, String)]) -> Option<String> {
    if history.len() >= 2 {
        let (second_last_tool, second_last_out) = &history[history.len() - 2];
        let (last_tool, last_out) = &history[history.len() - 1];
        if last_tool == second_last_tool && !last_out.is_empty() && last_out == second_last_out {
            return Some(format!(
                "Note: the last two `{last_tool}` calls in this run returned the identical result. That approach is exhausted — switch tools (per-element reads → one page-level `evaluate` returning JSON, or re-observe with `snapshot`) or answer with what is already held. Do not call `{last_tool}` the same way again."
            ));
        }
    }
    if history.len() >= 3 {
        let start = history.len() - 3;
        if history[start..]
            .iter()
            .all(|(tool, _)| tool == &history[start].0)
        {
            let tool = &history[start].0;
            return Some(format!(
                "Note: three `{tool}` calls in a row with no answer yet. Step back: make the single most informative next call (usually one `evaluate` returning JSON for everything still missing), then answer. Do not keep calling `{tool}`."
            ));
        }
    }
    None
}

/// Shortens a tool outcome for repetition comparison (boilerplate prefixes
/// still compare equal, which is exactly the loop to catch). Pure.
fn outcome_key(outcome: &str) -> String {
    outcome.trim().chars().take(160).collect()
}

/// Consecutive ineffective repetition nudges before the run stops early
/// instead of burning the remaining rounds. A model that can recover does
/// so within one or two redirects (observed live); three in a row with no
/// genuinely new call means the step is stuck.
const STUCK_STREAK_LIMIT: usize = 3;

/// Advances the stuck-streak counter: a fired nudge deepens it, any
/// genuinely new call key resets it, a quiet round holds it. Pure,
/// unit-tested.
fn streak_after(fired: bool, saw_new_key: bool, current: usize) -> usize {
    if saw_new_key {
        0
    } else if fired {
        current + 1
    } else {
        current
    }
}

/// Distinct (tool, key) pairs in the run's call history: the novelty meter
/// behind budget extensions. Pure.
fn history_distinct_keys(history: &[(String, String)]) -> usize {
    let mut seen: Vec<&(String, String)> = Vec::new();
    for entry in history {
        if !seen.contains(&entry) {
            seen.push(entry);
        }
    }
    seen.len()
}

/// Whether a chunk boundary earns another extension: sustained variety
/// since the last boundary, not a loop wearing a disguise. Pure,
/// unit-tested.
fn should_extend_budget(distinct_now: usize, distinct_at_boundary: usize) -> bool {
    distinct_now >= distinct_at_boundary.saturating_add(EXTENSION_MIN_NEW_KEYS)
}

/// Auto-composed progress ledger for history compaction: call counts per
/// tool, pages opened (navigated URLs, capped), service saves. Best-effort
/// summary — the recent tail keeps full detail, so imprecision here only
/// costs elegance, never correctness. Pure, unit-tested.
pub(crate) fn build_progress_ledger(history: &[(String, String)]) -> String {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut pages: Vec<&str> = Vec::new();
    for (tool, key) in history {
        *counts.entry(tool.as_str()).or_insert(0) += 1;
        if tool == "navigate" {
            if let Some(url) = key
                .split(" | ")
                .last()
                .map(str::trim)
                .filter(|u| !u.is_empty() && *u != "done." && u.contains("://"))
            {
                if !pages.contains(&url) {
                    pages.push(url);
                }
            }
        }
    }
    let mut kinds: Vec<(&str, usize)> = counts.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let counts_text = kinds
        .iter()
        .take(6)
        .map(|(tool, n)| format!("{tool}×{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let shown: Vec<&str> = pages.iter().take(12).cloned().collect();
    let mut line = format!(
        "Earlier progress this run (condensed — old page text dropped to save context; keep building on it, do not redo it): {} tool calls ({})",
        history.len(),
        if counts_text.is_empty() {
            "none yet".to_string()
        } else {
            counts_text
        }
    );
    if !shown.is_empty() {
        line.push_str(&format!(
            ". Pages opened ({}): {}",
            pages.len(),
            shown.join(", ")
        ));
        if pages.len() > shown.len() {
            line.push_str(&format!(" (+{} more)", pages.len() - shown.len()));
        }
    }
    line
}

/// Compaction window over stored messages: no compaction below the
/// threshold; otherwise keep the opening instruction plus the recent tail,
/// with the tail start backed off past leading tool-results so no provider
/// ever receives an orphaned tool message (strict adapters 400 on those).
/// Returns (compact?, tail_start). Pure, unit-tested.
pub(crate) fn compaction_window(
    messages: &[crate::agent::provider::ChatMessage],
    keep_tail: usize,
) -> (bool, usize) {
    if messages.len() <= HISTORY_COMPACT_AFTER {
        return (false, 0);
    }
    let mut start = messages.len().saturating_sub(keep_tail).max(1);
    while start < messages.len()
        && messages[start].role == crate::agent::provider::ChatRole::ToolResult
    {
        start += 1;
    }
    (true, start.min(messages.len()))
}

/// Distinguishing argument hint for repetition comparison: two `navigate`
/// calls to different topic URLs both return "done." — without the URL in
/// the key the guard misfires on legitimate multi-page work and tells the
/// model to stop navigating. Same-tool/same-target/same-outcome still
/// compares equal (the loop to catch). Capped; argument shapes vary by
/// model, so several key spellings are accepted. Pure, unit-tested.
fn history_arg_hint(args: &serde_json::Value) -> String {
    let obj = match args.as_object() {
        Some(obj) => obj,
        None => return String::new(),
    };
    if let Some(url) = obj.get("url").and_then(|v| v.as_str()) {
        return url.trim().chars().take(80).collect();
    }
    if let Some(slug) = obj.get("tool_slug").and_then(|v| v.as_str()) {
        return slug.trim().chars().take(80).collect();
    }
    for key in ["ref", "ref_id", "refId", "selector", "css", "path", "name"] {
        if let Some(value) = obj.get(key).and_then(|v| v.as_str()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.chars().take(80).collect();
            }
        }
    }
    if let Some(target) = obj.get("target") {
        let rendered = serde_json::to_string(target).unwrap_or_default();
        if !rendered.is_empty() {
            return rendered.chars().take(80).collect();
        }
    }
    String::new()
}

/// Detects a tool call leaked as answer text (`<dots_function_call>` /
/// `<invoke>` envelopes some small models emit instead of using the tool
/// channel). Accepting one as the step's answer stores garbage in the output
/// variable and reports a false success — observed live: a run that visited
/// every topic then "answered" with a navigate blob and never wrote the
/// sheet. Conservative on purpose: a genuine scraped value mentioning these
/// markers would need the full envelope, not a stray word. Pure,
/// unit-tested.
pub(crate) fn is_tool_call_blob(text: &str) -> bool {
    text.contains("<dots_function_call") || (text.contains("<invoke") && text.contains("</invoke>"))
}

/// Drops the step's own output tokens (`{{output}}`) from an AI instruction
/// before the model sees it. The editor used to append them (and old
/// recordings still carry them); a future answer has no value while its
/// step runs, so the token can only mislead — the model once used it as a
/// spreadsheet id. Names the model needs (inputs, format examples) are
/// untouched. Pure, unit-tested.
pub(crate) fn strip_own_output_tokens(prompt: &str, var_names: &str) -> String {
    let own: Vec<String> = var_names
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if own.is_empty() {
        return prompt.to_string();
    }
    // A leftover double space is harmless to the model; prompt formatting
    // outside the removed tokens is never touched.
    let mut out = prompt.to_string();
    for name in &own {
        for token in [format!("{{{{{name}}}}}"), format!("{{{{ {name} }}}}")] {
            out = out.replace(&token, "");
        }
    }
    out
}

/// Names in an AI-step instruction that can never resolve: `{{placeholders}}`
/// with no saved value. Substitution leaves them verbatim, so the model
/// receives literal braces and burns its whole turn budget on identifier
/// errors at the service (observed live: `{{output}}` — the step's own
/// future answer — used as a spreadsheet id, twice, then sixteen wasted
/// turns). Quoted placeholders (`"{{output}}"`) are format examples, not
/// inputs, and are exempt. An own answer set by an earlier loop iteration
/// lives in `vars`, so it correctly passes. Pure, unit-tested.
pub(crate) fn find_unresolved_placeholders(
    raw: &str,
    vars: &HashMap<String, String>,
) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(rel) = raw[i + 2..].find("}}") {
                let inner = raw[i + 2..i + 2 + rel].trim().to_string();
                // Only bare identifier lists are placeholders (`{{name}}`,
                // `{{a, b}}`): literal JSON/JS objects (`{{"k": "v"}}`)
                // share the braces but are content, never references.
                let looks_like_names = !inner.is_empty()
                    && inner.split(',').all(|part| {
                        let part = part.trim();
                        !part.is_empty()
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    });
                // Format example, not an input reference.
                let quoted = (i > 0 && (bytes[i - 1] == b'"' || bytes[i - 1] == b'\''))
                    || raw[i + 2 + rel + 2..].starts_with(['"', '\'']);
                if looks_like_names && !quoted {
                    for name in inner.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                        if name.eq_ignore_ascii_case("clipboard") {
                            continue;
                        }
                        // Anything with a saved value resolves. A bare name
                        // with no value — including this step's own future
                        // answer — is the circular trap: it cannot exist
                        // while its step runs.
                        if vars.contains_key(name) {
                            continue;
                        }
                        if !missing.iter().any(|m| m == name) {
                            missing.push(name.to_string());
                        }
                    }
                }
                i = i + 2 + rel + 2;
                continue;
            }
        }
        i += 1;
    }
    missing
}

/// Closest saved-variable name for a misspelled placeholder (`{{link}}`
/// when the run saved `verification_link` — observed live). Case-insensitive
/// exact match first, then substring either way with the shortest key
/// winning; `None` when nothing resembles it. Suggestion only — replay never
/// substitutes silently. Pure, unit-tested.
pub(crate) fn suggest_placeholder(name: &str, vars: &HashMap<String, String>) -> Option<String> {
    let needle = name.trim().to_lowercase();
    if needle.len() < 2 {
        return None;
    }
    // Case-only difference (`{{Email}}` vs saved `email`).
    if let Some(exact) = vars
        .keys()
        .find(|key| key.to_lowercase() == needle && key.as_str() != name)
    {
        return Some(exact.clone());
    }
    vars.keys()
        .filter(|key| {
            if key.contains(',') {
                return false;
            }
            let key_low = key.to_lowercase();
            key_low.contains(&needle) || needle.contains(&key_low)
        })
        .min_by_key(|key| key.len())
        .cloned()
}

/// Parses a goto directive: the whole answer must be exactly one key,
/// `{"goto_step": N}`. Anything else is a normal answer, never a jump —
/// a jump must be deliberate, not a substring accident. Pure, unit-tested.
pub(crate) fn parse_goto_directive(text: &str) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    let obj = value.as_object().filter(|obj| obj.len() == 1)?;
    obj.get("goto_step")
        .and_then(|seq| seq.as_u64())
        .filter(|seq| *seq >= 1 && *seq <= 100_000)
        .map(|seq| seq as u32)
}

/// Orders the providers an "AI decides" step tries: the step's explicit
/// pick first (when it names a connected provider), then every other
/// connected provider in catalog order. A step that names a dead provider
/// still runs on the next working one — the user never re-picks.
///
/// MODEL order per provider: the step's explicit model, else the model the
/// USER CHOSE for that provider, else the catalog's first entry. The middle
/// rung is the one that matters: catalogs are discovery lists, and taking
/// entry #1 from them is arbitrary — observed live, a 464-model aggregator
/// led with a flagship a free account cannot afford (402) while a working
/// model sat further down the same list, so the run fell through to a weaker
/// provider instead of the one the user had already paid for. Pure,
/// unit-tested.
pub(crate) fn ai_provider_candidates(
    status: &[crate::agent::provider::AdapterStatus],
    provider_hint: Option<&str>,
    model_hint: Option<&str>,
) -> Vec<(crate::agent::model::ProviderKind, String)> {
    let model_hint = model_hint.map(str::trim).filter(|hint| !hint.is_empty());
    let mut ordered: Vec<&crate::agent::provider::AdapterStatus> = Vec::new();
    if let Some(wanted) = provider_hint.map(str::trim).filter(|hint| !hint.is_empty()) {
        if let Some(named) = status
            .iter()
            .find(|s| s.configured && s.provider_id.as_str() == wanted)
        {
            ordered.push(named);
        }
    }
    for s in status.iter().filter(|s| s.configured) {
        if !ordered.iter().any(|o| o.provider_id == s.provider_id) {
            ordered.push(s);
        }
    }
    ordered
        .into_iter()
        .map(|s| {
            let model = model_hint
                .map(str::to_string)
                .or_else(|| {
                    s.selected_model
                        .as_deref()
                        .map(str::trim)
                        .filter(|model| !model.is_empty())
                        .map(str::to_string)
                })
                .or_else(|| s.models.first().map(|m| m.id.clone()))
                .unwrap_or_else(|| "gpt-4o-mini".to_string());
            (s.provider_id, model)
        })
        .collect()
}

/// Composes the loud-stop message when every candidate provider failed:
/// each attempt named with its own error, plus where to fix it. Empty
/// attempts means nothing was ever connected — the setup message, not a
/// failure report. Pure, unit-tested.
pub(crate) fn ai_run_failure_note(attempts: &[String]) -> String {
    if attempts.is_empty() {
        return AI_PROVIDER_REQUIRED_MSG.to_string();
    }
    format!(
        "The AI call failed on every connected provider ({}). Check the key or endpoint under Workflows → AI providers, then replay.",
        attempts.join("; ")
    )
}

/// Runs an "AI decides" step: tries each connected provider in turn
/// (explicit step meta first), letting the model use tools for up to
/// [`RECORDER_CONNECTOR_ROUNDS`] rounds before answering. One tool list —
/// services, local data, and (at replay) the live page — so the model
/// routes by description and the user never thinks about tool kinds.
///
/// Shared by full replay (playback loop) and the step editor's "Run &
/// preview result" (`commands::human::human_ai_run`): same helper, same
/// tools available in each context, so a step that works in one works in
/// the other.
///
/// Replay started this run at the user's request, so the step's calls are
/// user-authorized — same standing as the clicks and fills around them. No
/// usable answer yields `text: None` plus the honest reason in `error`, and
/// the caller pauses with that reason instead of inventing values.
/// Last word when the round budget is spent: no more tool calls will run,
/// so the model must answer with everything it holds. Partial beats
/// silence — and beats the manual Stop that wandering runs otherwise need.
pub(crate) const RECORDER_WRAP_UP_MSG: &str = "The step's tool budget is spent — no more tool calls will run. Answer NOW with everything you hold: sheet/doc URLs, IDs created, counts saved, key values. A partial answer beats silence. Reply with ONLY the answer text, no tool calls, no markup.";

/// One final no-tools provider call when the round budget is spent but the
/// run did real work. Observed live: a sheet written, then wandering until
/// a manual stop — the only exits were error or Stop. This converts a spent
/// budget into a best-effort answer instead. Returns the cleaned answer
/// text, or None when the call fails, comes back empty, smuggles a
/// tool-call blob, or disobeys with more tool calls — callers fall back to
/// the honest error in those cases. Unit-tested with MockAdapter (no
/// network, no browser).
#[allow(clippy::too_many_arguments)]
fn forced_wrap_up_text(
    adapter: &dyn crate::agent::provider::ProviderAdapter,
    conn: &crate::agent::provider::ProviderConnection,
    kind: crate::agent::model::ProviderKind,
    model: &str,
    system: &str,
    messages: &[crate::agent::provider::ChatMessage],
    temperature: f32,
    usage_log: &mut UsageLog,
) -> Option<String> {
    let mut closing = messages.to_vec();
    closing.push(crate::agent::provider::ChatMessage::user(
        RECORDER_WRAP_UP_MSG.to_string(),
    ));
    let req = crate::agent::provider::ChatRequest {
        model: model.to_string(),
        system: system.to_string(),
        messages: closing,
        tools: Vec::new(),
        max_tokens: 2000,
        temperature: Some(temperature),
        timeout_secs: Some(45),
    };
    let resp = adapter.complete(conn, req).ok()?;
    usage_log.note(kind, model, resp.input_tokens, resp.output_tokens);
    if !resp.tool_calls.is_empty() {
        return None;
    }
    let cleaned = strip_code_fences(&resp.text.unwrap_or_default());
    if cleaned.is_empty() || is_tool_call_blob(&cleaned) {
        return None;
    }
    Some(cleaned)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_recorder_ai_step(
    ctx: &RecorderAiContext,
    prompt: &str,
    var_names: &str,
    vars: &HashMap<String, String>,
    provider_hint: Option<String>,
    model_hint: Option<String>,
    step_seq: u32,
    temperature: f32,
    allow_destructive: bool,
    flow: Option<&str>,
    attached_files: &[String],
    options: &PlaybackRunOptions,
    output_contract: Option<&str>,
) -> RecorderAiOutcome {
    // Provider candidates: the step's explicit pick first, then every other
    // connected provider. One flaky key or endpoint never stops a run — the
    // step moves to the next working provider by itself, no user friction.
    let status = ctx.ai.status();
    let candidates =
        ai_provider_candidates(&status, provider_hint.as_deref(), model_hint.as_deref());
    if candidates.is_empty() {
        return RecorderAiOutcome {
            text: None,
            records: Vec::new(),
            goto_seq: None,
            error: Some(AI_PROVIDER_REQUIRED_MSG.to_string()),
            actions: Vec::new(),
            usage: Vec::new(),
        };
    }
    // Billed usage for every model call this step makes, per answering
    // model (provider-reported figures only, never estimated).
    let mut usage_log = UsageLog::default();

    // One tool list; the model routes by description. Browser tools only
    // where a page exists (replay); services and local data everywhere.
    // Rebuilt per candidate below (round 0 may clear it on retry).
    let mut full_tools = recorder_connector_tools(ctx.composio);
    let has_browser = ctx.automation.is_some() && ctx.session_id.is_some() && ctx.page_id.is_some();
    if has_browser {
        full_tools.extend(recorder_browser_tools());
    }
    let has_storage = ctx.storage.is_some();
    if has_storage {
        full_tools.push(recorder_storage_tool());
        full_tools.extend(recorder_file_tools());
    }
    let mut system = "You are a helper for Keres recorder. Respond ONLY with the requested value(s). If asked for multiple variables, return a JSON object mapping names to values. No markdown.".to_string();
    if has_browser {
        system.push_str(" You can also see and drive the replay's current page. snapshot shows it as [el_..] refs plus tag/role/text plus link URLs (-> href): act with {\"target\": {\"ref\": \"el_..\"}} — the id WITHOUT the brackets. After a snapshot, act on its refs — never re-snapshot to stall. For scraping work, follow observe → bulk → detail → answer on ANY site: 1) snapshot first (links already carry -> href; skip sponsored/ad/demo links and site chrome; prefer real content links), 2) ONE evaluate returning JSON for the whole list (querySelectorAll over the repeated items, map to {text, href/url}), 3) visit detail pages in batched navigate+evaluate pairs, pulling each detail with a targeted evaluate (page text plus a regex for structured bits like authorship, price, or date). Judge every tool result: if it returns chrome or boilerplate instead of the value asked for, that tool is wrong for the job — switch tools immediately (usually to a targeted evaluate), never repeat the same call. Batch aggressively: detail visits are independent across items, so put SEVERAL navigate+evaluate pairs in every turn — never one item per turn. The moment the requested rows are held, STOP calling tools and answer. Per-element fallback: get_text for names, get_attribute {\"name\":\"href\"} for urls, get_html for structure. Never claim links or values are missing — snapshot shows hrefs and get_attribute reads any attribute. Dynamic content: call wait_for_load after navigate/click before snapshot when lists load lazily (SPA/infinite scroll); scroll to reveal more rows, then snapshot again. Hover menus: hover the parent ref first, then act on the revealed item. Dropdown filters/sorts: select_option with the option value/label. Screenshots are visual confirmation only — DOM reads first, screenshot only when text reads disagree with what should render. File uploads: call list_saved_files first (never invent paths), then upload_file with the target ref and workspace file name; uploads stay inside the AI workspace and the file must exist. Fill EVERY field, then submit (click the submit button, or press Enter with the field's ref as target). snapshot again to confirm the result. list_tabs counts and names every open tab (use it for tab questions), switch_tab moves the current page to one. When you have the requested value(s) — or tried everything — reply with ONLY the answer text and no more tool calls. Batch independent calls in one turn (snapshot, then fills together) — turns are limited. Prefer clicking a visible control over scrolling to find it. Prefer acting over asking.");
    } else {
        system.push_str(" There is no live page in this run: answer from services and saved data only — never claim to see or click the browser.");
    }
    if has_storage {
        system.push_str(" storage_summary reports what is saved on this machine — use it for questions about local files and recordings. Saved files live in one shared workspace: list_saved_files shows them, read_saved_file reads one, write_saved_file saves results later steps can use. Deleting a file needs this step's delete permission.");
    }
    // Explicitly attached files: name them so the model works THESE files
    // (together when several) instead of guessing from the workspace.
    // Basenames only, bounded — never paths, never unbounded.
    let attached: Vec<String> = attached_files
        .iter()
        .map(|f| {
            f.replace('\\', "/")
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .filter(|f| !f.is_empty())
        .take(10)
        .collect();
    if !attached.is_empty() {
        system.push_str(&format!(
            " The user attached these saved files to this step: {}. Read each one with read_saved_file and use them together with the request — never invent their contents.",
            attached.join(", ")
        ));
    }
    // No services configured: nothing more to say about them.
    if full_tools
        .iter()
        .any(|tool| tool.name == RECORDER_LIST_TOOLS_TOOL || tool.name == RECORDER_EXECUTE_TOOL)
    {
        system.push_str(recorder_connector_guidance());
        if allow_destructive {
            system.push_str(" This step permits delete-type actions.");
        } else {
            system.push_str(" This step does NOT permit delete-type actions: never call one — if the task truly needs a deletion, say so in your answer instead of attempting it.");
        }
        system.push_str(" Confirm only what a successful tool receipt proves. A failed or refused write means it did NOT happen - never claim it was sent, saved, posted, created, uploaded, or scheduled. Write to a service ONCE, after holding all the rows — never write empty or partial data 'to test', and never write before the reads are done.");
        // Live account state, so the model acts on what IS connected and
        // names the fix for what is not. A failed lookup is silent here —
        // execution still fails honestly per call.
        if let Some(manager) = ctx.composio {
            if let Ok(accounts) = manager.list_accounts() {
                if let Some(line) = connected_services_line(&accounts) {
                    system.push_str(&line);
                }
            }
        }
    }
    if let Some(flow) = flow {
        system.push_str(&format!(
            " This step is ONE subtask in a multi-step flow. Execute ONLY the [current] subtask. Do not perform [next] subtasks or redo [done] ones. Stop when its completion condition is satisfied and return its outputs. Use the live page state, not guessed selectors. To jump deliberately, reply with ONLY {{\"goto_step\": <number>}} using these step numbers:\n{flow}"
        ));
    }
    // Build context: every saved value travels — the user never hand-feeds
    // {{placeholders}}; the model sees all of them and picks.
    let vars_json = serde_json::to_string(&vars).unwrap_or_else(|_| "{}".to_string());
    // No declared names = AI-decides mode: the model names its own answers
    // as a JSON object, and every key becomes a saved value for later steps.
    let answer_shape = recorder_answer_shape(var_names, output_contract);
    let user = format!("Saved values (all of them — use whichever fit, no need to ask): {vars_json}\nTask: {prompt}\n{answer_shape}");
    // Outcome-aware repetition guard: (tool, shortened outcome) per call this
    // provider made. A model repeating a dead action (observed live: three
    // get_text calls returning identical page headers while hunting a
    // poster) burns the whole turn budget; the guard names it next turn so
    // ANY site recovers on the first run, not after a prompt patch.
    let mut tool_history: Vec<(String, String)> = Vec::new();
    // Identical connector calls inside this step are served from cache,
    // never re-executed (paid actions must not run twice, writes must not
    // duplicate). Fresh per step, so cross-step re-polling still works —
    // except job-shaped executes, which also consult the run-wide ledger.
    let mut connector_memo = ConnectorCallMemo::with_jobs(ctx.jobs.cloned());
    // Consecutive ineffective redirects (see STUCK_STREAK_LIMIT): reset by
    // any genuinely new call, so only a true loop trips the early stop.
    let mut guard_streak = 0usize;
    let mut messages = vec![crate::agent::provider::ChatMessage::user(user)];
    let mut records = Vec::new();
    // Every browser/tab call attempted (success, observer, or failure
    // marker) for step materialization.
    let mut actions: Vec<RecorderAction> = Vec::new();
    // The model's current page: `switch_tab` moves it mid-run, so later
    // page tools act where the model last looked — same tracking the agent
    // runtime keeps per run.
    let mut current_page = ctx.page_id.unwrap_or_default().to_string();
    // One attempt log per failed provider: the final message names them all.
    let mut attempts: Vec<String> = Vec::new();
    // Write receipts decide whether a success claim is allowed. A model
    // observed live answered "sent" after every Gmail execute had failed.
    let mut connector_write_successes = 0usize;
    let mut connector_write_failures: Vec<String> = Vec::new();

    for (kind, model) in &candidates {
        let display = kind.display_name();
        let (conn, adapter) = match (
            ctx.ai.connection_for_run(*kind, model),
            ctx.ai.adapter(*kind),
        ) {
            (Ok(conn), Ok(adapter)) => (conn, adapter),
            (conn_result, adapter_result) => {
                let why = conn_result
                    .err()
                    .or(adapter_result.err())
                    .map(|error| error.to_string())
                    .unwrap_or_else(|| "unavailable".to_string());
                log::warn!("human playback: AI step {step_seq} provider {display} unusable: {why}");
                attempts.push(format!(
                    "{display}: {}",
                    why.chars().take(160).collect::<String>()
                ));
                // Provider roulette is otherwise invisible: the user sees one
                // run but several brains may take turns. Name each handoff so
                // a run that degrades to a weak fallback reads that way live.
                options.emit(
                    "ai_call",
                    format!(
                        "{display} unavailable ({}) — trying the next provider",
                        progress_snippet(&why, 90)
                    ),
                    None,
                    None,
                    None,
                    Some(false),
                );
                continue;
            }
        };
        let mut tools = full_tools.clone();
        // A transport/setup failure moves to the next provider; rounds
        // exhausted WITH answers is a prompt-level stall, so it stops here
        // instead of burning the next provider for the same non-answer.
        let mut errored = false;
        // Automatic scaling: the first chunk is the classic budget; each
        // boundary extends while the run keeps making genuinely new calls.
        // Small jobs exit long before any boundary; marathon jobs earn room.
        let mut round_limit = RECORDER_CONNECTOR_ROUNDS;
        let mut boundary_distinct = history_distinct_keys(&tool_history);

        for round in 0..RECORDER_CONNECTOR_MAX_ROUNDS {
            if round >= round_limit {
                // Chunk boundary: extend while productive, else stop with
                // the calls kept. A maxed-out productive run gets split-shape
                // advice; an unproductive one gets the classic rephrase note.
                let distinct = history_distinct_keys(&tool_history);
                let can_extend =
                    round_limit + RECORDER_CONNECTOR_EXTENSION <= RECORDER_CONNECTOR_MAX_ROUNDS;
                if can_extend && should_extend_budget(distinct, boundary_distinct) {
                    boundary_distinct = distinct;
                    round_limit += RECORDER_CONNECTOR_EXTENSION;
                    log::info!(
                        "human playback: AI step {step_seq} extended to {round_limit} rounds ({} calls so far)",
                        tool_history.len()
                    );
                    options.emit(
                        "ai_call",
                        format!(
                            "Steady progress ({} tool calls) — continuing",
                            tool_history.len()
                        ),
                        None,
                        None,
                        None,
                        None,
                    );
                } else {
                    let maxed = !can_extend && should_extend_budget(distinct, boundary_distinct);
                    log::warn!(
                          "human playback: AI step {step_seq} stopped at {round} rounds (maxed={maxed})"
                      );
                    // Forced wrap-up: real work but no answer (observed
                    // live: sheet written, then wandering to manual Stop).
                    // One final no-tools call turns the spent budget into
                    // a best-effort answer; failures fall through to the
                    // honest error below. Skipped on user-cancel (the
                    // cancelled exit owns that story).
                    if !records.is_empty() && !options.cancelled() {
                        if let Some(cleaned) = forced_wrap_up_text(
                            adapter.as_ref(),
                            &conn,
                            *kind,
                            model,
                            &system,
                            &messages,
                            temperature,
                            &mut usage_log,
                        ) {
                            let goto_seq = parse_goto_directive(&cleaned);
                            log::info!(
                                  "human playback: AI step {step_seq} answered on the final call after {} tool call(s)",
                                  records.len()
                              );
                            options.emit(
                                "ai_answer",
                                format!(
                                    "AI answered ({} — final call): {}",
                                    display,
                                    progress_snippet(&cleaned, 120)
                                ),
                                None,
                                None,
                                None,
                                Some(true),
                            );
                            return RecorderAiOutcome {
                                text: Some(cleaned),
                                records,
                                goto_seq,
                                error: None,
                                actions,
                                usage: usage_log.slices(),
                            };
                        }
                    }
                    return RecorderAiOutcome {
                        text: None,
                        records,
                        goto_seq: None,
                        error: Some(if maxed {
                            format!(
                                "The AI worked for {round} turns without producing a final answer — this job is bigger than one thinking step. Split it: one AI step that lists what to visit, then a for-each Repeat over that list with small steps per item. Then replay."
                            )
                        } else {
                            "The AI used all its turns without producing an answer. Rephrase the instruction (name the exact values it should return) and replay."
                                .to_string()
                        }),
                        actions,
                        usage: usage_log.slices(),
                    };
                }
            }
            // User stop between turns: end loudly with the calls kept, so a
            // cancelled AI step reads as cancelled, not failed.
            if options.cancelled() {
                log::info!("human playback: AI step {step_seq} stopped by the user");
                return RecorderAiOutcome {
                    text: None,
                    records,
                    goto_seq: None,
                    error: Some(REPLAY_STOPPED_MSG.to_string()),
                    actions,
                    usage: usage_log.slices(),
                };
            }
            // Session-drift guard (once per turn): the user may close or add
            // tabs by hand mid-run. A dead tracked page moves to the visible
            // one automatically — the model is told, so it re-observes
            // instead of failing on a closed tab. Costs one local listing.
            let mut drift_note: Option<String> = None;
            if let (Some(sessions), Some(session_id)) = (ctx.sessions, ctx.session_id) {
                if let Ok(pages) = sessions.list_pages(session_id) {
                    if let Some((next, note)) = retarget_ai_page(&pages, &current_page) {
                        log::info!(
                            "human playback: AI step {step_seq} page drifted — retargeted to {next}"
                        );
                        current_page = next;
                        drift_note = Some(note);
                    }
                }
            }
            // Outcome-aware repetition guard (see `repeat_nudge`): rides
            // next to the drift note so a model stuck repeating a dead
            // action is redirected mid-run on any site. Fires visibly in
            // the live log so a stuck run reads as stuck, not thinking.
            let repeat_note = repeat_nudge(&tool_history);
            if repeat_note.is_some() {
                log::info!("human playback: AI step {step_seq} repetition guard fired");
                options.emit(
                    "ai_call",
                    "Same result again — steering the AI to a different approach".to_string(),
                    None,
                    None,
                    None,
                    None,
                );
            }
            // Three consecutive redirects with no genuinely new call: the
            // step is stuck, not thinking. Stop early with the calls kept —
            // the remaining rounds would only repeat the loop.
            guard_streak = streak_after(repeat_note.is_some(), false, guard_streak);
            if guard_streak >= STUCK_STREAK_LIMIT {
                log::warn!("human playback: AI step {step_seq} stuck after {guard_streak} consecutive redirects — stopping early");
                // Same forced wrap-up as the spent-budget exit: a stuck
                // run that did real work (observed live: data fetched
                // three times, then stalled on assembly) answers with
                // what it holds instead of dying silent. Empty/blob
                // answers fall through to the honest error below.
                if !records.is_empty() && !options.cancelled() {
                    if let Some(cleaned) = forced_wrap_up_text(
                        adapter.as_ref(),
                        &conn,
                        *kind,
                        model,
                        &system,
                        &messages,
                        temperature,
                        &mut usage_log,
                    ) {
                        let goto_seq = parse_goto_directive(&cleaned);
                        log::info!(
                              "human playback: AI step {step_seq} answered on the stuck-stop final call after {} tool call(s)",
                              records.len()
                          );
                        options.emit(
                            "ai_answer",
                            format!(
                                "AI answered ({} — final call): {}",
                                display,
                                progress_snippet(&cleaned, 120)
                            ),
                            None,
                            None,
                            None,
                            Some(true),
                        );
                        return RecorderAiOutcome {
                            text: Some(cleaned),
                            records,
                            goto_seq,
                            error: None,
                            actions,
                            usage: usage_log.slices(),
                        };
                    }
                }
                return RecorderAiOutcome {
                    text: None,
                    records,
                    goto_seq: None,
                    error: Some(
                        "The AI repeated the same reads several times without making progress. Rephrase the instruction (name the exact values it should return, and make sure every {{placeholder}} in it already has a value) and replay."
                            .to_string(),
                    ),
                    actions,
                    usage: usage_log.slices(),
                };
            }
            // Endgame nudge: a dithering model holding rows dies with full
            // hands unless told the budget is almost gone. A partial answer
            // (topics scraped so far) beats the honest-stop message. Tracks
            // the live limit so extensions move the endgame with it.
            let rounds_left_note = if round + 3 >= round_limit && !records.is_empty() {
                Some(
                    "Only a few turns left in this step: if you hold all or most of the requested rows, STOP calling tools and answer now (a partial answer beats no answer). Otherwise make your single most informative call, then answer."
                        .to_string(),
                )
            } else {
                None
            };
            let mut notes = Vec::new();
            if let Some(drift) = &drift_note {
                notes.push(drift.clone());
            }
            if let Some(repeat) = &repeat_note {
                notes.push(repeat.clone());
            }
            if let Some(left) = &rounds_left_note {
                notes.push(left.clone());
            }
            // Bounded memory: past the threshold the request keeps the
            // opening instruction, one auto-composed progress ledger, and
            // the recent tail (exchange-aligned, never orphaned tool
            // results). Marathon runs stop growing context; small runs
            // send everything exactly as before.
            let (compact, tail_start) = compaction_window(&messages, HISTORY_KEEP_TAIL);
            let req_messages = if compact {
                let mut windowed = Vec::with_capacity(2 + HISTORY_KEEP_TAIL);
                windowed.push(messages[0].clone());
                windowed.push(crate::agent::provider::ChatMessage::user(
                    build_progress_ledger(&tool_history),
                ));
                windowed.extend(messages[tail_start..].iter().cloned());
                windowed
            } else {
                messages.clone()
            };
            let req = crate::agent::provider::ChatRequest {
                model: model.clone(),
                system: if notes.is_empty() {
                    system.clone()
                } else {
                    format!("{system}\n{}", notes.join("\n"))
                },
                messages: req_messages,
                tools: tools.clone(),
                max_tokens: 2000,
                temperature: Some(temperature),
                timeout_secs: Some(45),
            };
            let resp = match adapter.complete(&conn, req) {
                Ok(resp) => {
                    usage_log.note(*kind, model, resp.input_tokens, resp.output_tokens);
                    resp
                }
                Err(error) => {
                    // Adapters without tool support reject tool-bearing requests:
                    // retry once as a plain-text step (the old behavior) rather
                    // than failing a step that never needed services.
                    if round == 0 && !tools.is_empty() {
                        log::info!(
                            "human playback: AI step {step_seq} tools rejected ({error}) — retrying without tools"
                        );
                        tools.clear();
                        continue;
                    }
                    log::warn!("human playback: AI step {step_seq} {display} call failed: {error}");
                    attempts.push(format!(
                        "{display}: {}",
                        error.to_string().chars().take(160).collect::<String>()
                    ));
                    options.emit(
                        "ai_call",
                        format!(
                            "{display} failed ({}) — trying the next provider",
                            progress_snippet(&error.to_string(), 90)
                        ),
                        None,
                        None,
                        None,
                        Some(false),
                    );
                    errored = true;
                    break;
                }
            };
            if resp.tool_calls.is_empty() {
                let cleaned = resp
                    .text
                    .map(|text| strip_code_fences(&text))
                    .unwrap_or_default();
                if cleaned.is_empty() {
                    log::warn!(
                        "human playback: AI step {step_seq} {display} answered nothing — trying next provider"
                    );
                    attempts.push(format!("{display}: empty answer"));
                    options.emit(
                        "ai_call",
                        format!("{display} answered nothing — trying the next provider"),
                        None,
                        None,
                        None,
                        Some(false),
                    );
                    errored = true;
                    break;
                }
                // A goto directive jumps instead of answering (replay resolves
                // it; preview shows it as the visible output).
                if is_tool_call_blob(&cleaned) {
                    // Tool calls belong in the tool channel, not the answer:
                    // keep working (the round budget still bounds this) and
                    // say exactly what went wrong. Accepting the blob would
                    // store it as the output and report a false success.
                    log::warn!(
                        "human playback: AI step {step_seq} {display} answered with a tool-call blob — continuing"
                    );
                    options.emit(
                        "ai_call",
                        "That reply looked like an action, not the answer — continuing the work"
                            .to_string(),
                        None,
                        None,
                        None,
                        Some(false),
                    );
                    messages.push(crate::agent::provider::ChatMessage::user(
                        "That reply was a tool call written as text, not the requested values. Put real actions in tool calls (they run and report back). When you hold the requested values, answer with ONLY those values — no envelopes, no markup.",
                    ));
                    continue;
                }
                if connector_write_successes == 0
                    && !connector_write_failures.is_empty()
                    && answer_claims_service_success(&cleaned)
                {
                    let last = connector_write_failures
                        .last()
                        .cloned()
                        .unwrap_or_else(|| "the service rejected the write".to_string());
                    log::warn!(
                        "human playback: AI step {step_seq} claimed a successful service write, but every write failed: {last}"
                    );
                    options.emit(
                        "ai_answer",
                        "The AI claimed success, but no service write succeeded - rejecting that answer"
                            .to_string(),
                        None,
                        None,
                        None,
                        Some(false),
                    );
                    return RecorderAiOutcome {
                        text: None,
                        records,
                        goto_seq: None,
                        error: Some(format!(
                            "The AI said the action succeeded, but every service write failed, so nothing was sent or saved. Last failure: {last}"
                        )),
                        actions,
                        usage: usage_log.slices(),
                    };
                }
                let goto_seq = parse_goto_directive(&cleaned);
                log::info!(
                    "human playback: AI step {step_seq} answered via {display} after {} tool call(s): {}",
                    records.len(),
                    cleaned.chars().take(160).collect::<String>()
                );
                options.emit(
                    "ai_answer",
                    format!(
                        "AI answered ({}): {}",
                        display,
                        progress_snippet(&cleaned, 120)
                    ),
                    None,
                    None,
                    None,
                    Some(true),
                );
                return RecorderAiOutcome {
                    text: Some(cleaned),
                    records,
                    goto_seq,
                    error: None,
                    actions,
                    usage: usage_log.slices(),
                };
            }
            messages.push(
                crate::agent::provider::ChatMessage::assistant_with_tool_calls(
                    resp.text.unwrap_or_default(),
                    resp.tool_calls.clone(),
                ),
            );
            for call in &resp.tool_calls {
                // Tab tools route to the session manager first (they are not
                // automation operations) — mirrors the agent runtime exactly.
                // Each arm also reports exact success: browser/tab calls carry
                // it on the action marker (no string-sniffing — `navigate`
                // renders "done." and prefix checks once misread every one of
                // those as failed while the browser had actually moved).
                // Storage/files/connector calls return text only, so they fall
                // back to `outcome_looks_ok` below.
                let (kind, outcome, succeeded) = if crate::agent::tools::is_tab_tool(&call.name) {
                    match (ctx.sessions, ctx.session_id) {
                        (Some(sessions), Some(session_id)) => {
                            let (text, next) = execute_recorder_tab_tool(
                                sessions,
                                session_id,
                                call,
                                &current_page,
                            );
                            // Capture tab calls too: a `switch_tab` that moved
                            // materializes as a TabSwitch (URL hint — page ids
                            // are ephemeral); `list_tabs` is an observer
                            // marker. A missed switch blocks conversion.
                            let moved = text.starts_with("now on tab");
                            let tab_url = if moved {
                                sessions.list_pages(session_id).ok().and_then(|pages| {
                                    pages
                                        .into_iter()
                                        .find(|page| page.page_id == next)
                                        .map(|page| page.url)
                                })
                            } else {
                                None
                            };
                            let ok =
                                moved || call.name == "list_tabs" && !text.starts_with("could not");
                            actions.push(RecorderAction {
                                tool: call.name.clone(),
                                arguments: call.arguments.clone(),
                                locator: None,
                                tab_url,
                                succeeded: ok,
                            });
                            current_page = next;
                            ("browser", text, Some(ok))
                        }
                        _ => (
                            "browser",
                            "no live page in this run — answer from services and saved data."
                                .to_string(),
                            Some(false),
                        ),
                    }
                } else if RECORDER_BROWSER_TOOLS.contains(&call.name.as_str()) {
                    match (ctx.automation, ctx.session_id) {
                        (Some(automation), Some(session_id)) => {
                            // Uploads resolve their file against the AI
                            // workspace BEFORE the browser ever sees a path:
                            // workspace-only, must-exist, no `..` escapes.
                            // A refusal is an honest model-actionable outcome,
                            // never a replay crash — and a failure marker so
                            // step materialization stays lossless-only.
                            let (text, action) = if call.name == "upload_file" {
                                execute_recorder_upload_tool(
                                    automation,
                                    session_id,
                                    current_page.as_str(),
                                    ctx.storage,
                                    call,
                                )
                            } else {
                                execute_recorder_browser_tool(
                                    automation,
                                    session_id,
                                    current_page.as_str(),
                                    call,
                                )
                            };
                            let ok = action.succeeded;
                            actions.push(action);
                            ("browser", text, Some(ok))
                        }
                        _ => (
                            "browser",
                            "no live page in this run — answer from services and saved data."
                                .to_string(),
                            Some(false),
                        ),
                    }
                } else if call.name == RECORDER_STORAGE_TOOL {
                    match ctx.storage {
                        Some(storage) => (
                            "data",
                            recorder_storage_summary(storage, ctx.profile_id),
                            None,
                        ),
                        None => (
                            "data",
                            "saved-data lookup is not available in this run.".to_string(),
                            Some(false),
                        ),
                    }
                } else if [
                    RECORDER_LIST_FILES_TOOL,
                    RECORDER_READ_FILE_TOOL,
                    RECORDER_WRITE_FILE_TOOL,
                    RECORDER_DELETE_FILE_TOOL,
                    RECORDER_WAIT_DOWNLOAD_TOOL,
                ]
                .contains(&call.name.as_str())
                {
                    match ctx.storage {
                        Some(storage) => (
                            "files",
                            execute_recorder_file_tool_since(
                                storage,
                                call,
                                allow_destructive,
                                ctx.download_since_ms,
                            ),
                            None,
                        ),
                        None => (
                            "files",
                            "saved files are not available in this run.".to_string(),
                            Some(false),
                        ),
                    }
                } else {
                    (
                        "connector",
                        connector_memo.execute_with_storage(
                            ctx.composio,
                            ctx.storage,
                            call,
                            allow_destructive,
                        ),
                        None,
                    )
                };
                let ok = succeeded.unwrap_or_else(|| outcome_looks_ok(&outcome));
                log::info!(
                    "human playback: AI step {step_seq} {kind} call {} \u{2192} {}",
                    call.name,
                    if ok { "ok" } else { "refused/failed" }
                );
                if kind == "connector" && call.name == RECORDER_EXECUTE_TOOL {
                    let slug = call
                        .arguments
                        .get("tool_slug")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .trim();
                    if !slug.is_empty()
                        && crate::integrations::composio::ToolActionClass::classify_slug(slug)
                            != crate::integrations::composio::ToolActionClass::Read
                    {
                        if ok {
                            connector_write_successes += 1;
                        } else {
                            connector_write_failures
                                .push(format!("{slug}: {}", progress_snippet(&outcome, 200)));
                        }
                    }
                }
                // On failure the line carries the outcome's own reason
                // (capped, never page content — failure markers carry no
                // secrets) so "didn't work" is never the whole story.
                // Service writes ALWAYS carry their receipt (action slug +
                // service reply): a "successful" write of zero cells must
                // read as suspicious live, not as a confirmed save.
                let line = if kind == "connector" && call.name == RECORDER_EXECUTE_TOOL {
                    describe_service_write_for_user(&call.arguments, &outcome)
                } else if ok {
                    describe_ai_call_for_user(kind, &call.name, true)
                } else {
                    format!(
                        "{} — {}",
                        describe_ai_call_for_user(kind, &call.name, false),
                        progress_snippet(&outcome, 100)
                    )
                };
                options.emit("ai_call", line, None, None, None, Some(ok));
                records.push(AiFixRecord {
                    step_seq,
                    kind: kind.to_string(),
                    detail: format!(
                        "{} {} → {}",
                        call.name,
                        call.arguments
                            .get("tool_slug")
                            .and_then(|value| value.as_str())
                            .unwrap_or(""),
                        outcome.chars().take(200).collect::<String>()
                    ),
                });
                // History key = outcome + distinguishing args: identical
                // outcomes from different targets (two navigates, two reads
                // of different elements) are progress, not repetition. A
                // genuinely new key also clears the stuck streak.
                let hint = history_arg_hint(&call.arguments);
                // Memo-served repeats reconstruct the original outcome
                // first: a repeat produced nothing new, so it must read
                // as repetition (stuck-guard fuel), never as novelty
                // (budget-extension fuel).
                let key_source = connector_history_key_source(&outcome);
                let key = if hint.is_empty() {
                    outcome_key(&key_source)
                } else {
                    format!("{} | {hint}", outcome_key(&key_source))
                };
                let is_new = !tool_history.iter().any(|(_, known)| known == &key);
                guard_streak = streak_after(false, is_new, guard_streak);
                tool_history.push((call.name.clone(), key));
                messages.push(crate::agent::provider::ChatMessage::tool_result(
                    call.id.clone(),
                    call.name.clone(),
                    outcome,
                ));
            }
        }
        if !errored {
            // Absolute ceiling reached with answers but no final text: the
            // job outgrew even extended thinking — advise the split shape,
            // with the calls kept in history so the partial work stays
            // visible.
            log::warn!(
                "human playback: AI step {step_seq} used all {} connector rounds without answering",
                RECORDER_CONNECTOR_MAX_ROUNDS
            );
            return RecorderAiOutcome {
                text: None,
                records,
                goto_seq: None,
                error: Some(
                    format!(
                        "The AI worked for {} turns without producing a final answer — this job is bigger than one thinking step. Split it: one AI step that lists what to visit, then a for-each Repeat over that list with small steps per item. Then replay.",
                        RECORDER_CONNECTOR_MAX_ROUNDS
                    ),
                ),
                actions,
                usage: usage_log.slices(),
            };
        }
    }
    // Every candidate failed: name them all so the fix is obvious.
    RecorderAiOutcome {
        text: None,
        records,
        goto_seq: None,
        error: Some(ai_run_failure_note(&attempts)),
        actions,
        usage: usage_log.slices(),
    }
}

/// Repeat-block caps: deep nesting and endless while-loops stop loudly
/// instead of hanging a replay (and a runaway browser session with it).
const MAX_LOOP_NESTING: usize = 16;
const MAX_LOOP_TIMES: u64 = 1000;
const MAX_LOOP_ITERATIONS: u64 = 10_000;

/// Joins a delete target for legacy unit tests only. Production Delete steps
/// resolve through the workspace sandbox directly.
#[cfg(test)]
pub(crate) fn resolve_delete_target(
    raw: &str,
    workspace: Option<&std::path::Path>,
    extracts: &std::path::Path,
) -> std::path::PathBuf {
    let candidate = std::path::PathBuf::from(raw);
    if candidate.is_absolute() {
        return candidate;
    }
    match workspace {
        Some(root) => root.join(&candidate),
        None => extracts.join(&candidate),
    }
}

/// Whether an already-canonicalized delete target sits inside one of the
/// eligible roots (canonicalized themselves, so `..` escapes and symlinks
/// can never sneak out). Missing roots simply never match. Pure.
#[cfg(test)]
pub(crate) fn delete_target_eligible(
    canonical: &std::path::Path,
    roots: &[std::path::PathBuf],
) -> bool {
    roots.iter().any(|root| {
        root.canonicalize()
            .ok()
            .map(|canon| canonical.starts_with(&canon))
            .unwrap_or(false)
    })
}

/// Resolves a Read/Loop file ONLY inside the active workspace. Relative names
/// are sandboxed; legacy absolute paths are allowed only when they already
/// point inside the workspace. A legacy workspace extract folder remains a
/// fallback for workflows recorded before extracts moved into the workspace.
pub(crate) fn resolve_read_path(
    root: &std::path::Path,
    file_path: &str,
) -> Result<std::path::PathBuf, KeresError> {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_argument("read step has no file path"));
    }
    if std::path::Path::new(trimmed).is_absolute() {
        return crate::agent::workspace::resolve_legacy_workspace_path(root, trimmed, true);
    }
    if let Ok(path) = crate::agent::workspace::resolve_existing_file(root, trimmed) {
        return Ok(path);
    }
    if let Ok(path) =
        crate::agent::workspace::resolve_existing_file(root, &format!("keres-extracts/{trimmed}"))
    {
        return Ok(path);
    }
    Err(KeresError::invalid_argument(format!(
        "file '{trimmed}' does not exist inside the workspace"
    )))
}

/// One for-each-row repeat pass: precomputed per-row variable bindings plus
/// the cursor. Rows resolve once at loop entry; each pass merges the next
/// row's map into the run's variables.
#[derive(Debug, Clone)]
struct LoopRows {
    items: Vec<HashMap<String, String>>,
    pos: usize,
}

/// One open repeat block. `remaining: None` + no rows = while-mode
/// (re-checked from `cond` every pass); `Some(n)` = count mode with n
/// passes left; `rows` = for-each-row mode with its cursor.
#[derive(Debug, Clone)]
struct LoopFrame {
    start_idx: usize,
    end_idx: usize,
    remaining: Option<u64>,
    cond: Option<super::recording::HumanCondition>,
    rows: Option<LoopRows>,
}

/// Loads every row of a file as variable bindings for a for-each-row
/// repeat: txt lines → one var per line, csv/xlsx → one var per mapped
/// column, JSON arrays → one binding per element. Empty lines and fully
/// empty rows never become iterations. Missing files and over-cap row
/// counts fail honestly (a silent skip would hide a broken path).
/// `column_map` maps header/key → variable; unmapped headers default to
/// their own sanitized name so no configuration is needed.
fn load_loop_rows(
    root: &std::path::Path,
    file_path: &str,
    format: &str,
    column_map: &std::collections::HashMap<String, String>,
    row_var: &str,
) -> Result<Vec<HashMap<String, String>>, String> {
    let resolved = resolve_read_path(root, file_path).map_err(|error| {
        format!(
            "repeat has no rows to run in the workspace: {}",
            error.message
        )
    })?;
    let content = std::fs::read_to_string(&resolved)
        .map_err(|_| format!("repeat has no rows to run: cannot read file '{file_path}'"))?;
    let mut items: Vec<HashMap<String, String>> = Vec::new();
    if format == "txt" {
        for line in content.lines().map(str::trim).filter(|l| !l.is_empty()) {
            items.push(HashMap::from([(row_var.to_string(), line.to_string())]));
        }
    } else if format == "json" {
        let val: serde_json::Value = serde_json::from_str(&content)
            .map_err(|_| format!("repeat has no rows to run: '{file_path}' is not valid JSON"))?;
        let elements: Vec<serde_json::Value> = match val {
            serde_json::Value::Array(arr) => arr,
            serde_json::Value::Object(_) => vec![val],
            _ => {
                return Err(format!(
                    "repeat has no rows to run: '{file_path}' must hold an array of objects"
                ))
            }
        };
        for element in elements {
            match element {
                serde_json::Value::Object(obj) => {
                    let mut map = HashMap::new();
                    for (key, value) in &obj {
                        let var = column_map
                            .get(key)
                            .cloned()
                            .filter(|v| !v.is_empty())
                            .unwrap_or_else(|| sanitize_var_name(key, map.len()));
                        map.insert(var, json_scalar_string(value));
                    }
                    if !map.is_empty() {
                        items.push(map);
                    }
                }
                other => {
                    items.push(HashMap::from([(
                        row_var.to_string(),
                        json_scalar_string(&other),
                    )]));
                }
            }
        }
    } else {
        let resolved_text = resolved.to_string_lossy().to_string();
        let (headers, rows) = parse_table_content(&content, format, &resolved_text, column_map);
        for (row_idx, row) in rows.iter().enumerate() {
            if row.iter().all(|cell| cell.trim().is_empty()) {
                continue;
            }
            let mut map = HashMap::new();
            for (col_idx, header) in headers.iter().enumerate() {
                let var = column_map
                    .get(header)
                    .cloned()
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| sanitize_var_name(header, col_idx));
                map.insert(var, row.get(col_idx).cloned().unwrap_or_default());
            }
            if map.is_empty() {
                map.insert(
                    sanitize_var_name(row_var, row_idx),
                    row.first().cloned().unwrap_or_default(),
                );
            }
            items.push(map);
        }
    }
    if items.len() as u64 > MAX_LOOP_TIMES {
        return Err(format!(
            "repeat at '{file_path}' holds {} rows — over the {MAX_LOOP_TIMES}-row cap; split the file instead",
            items.len()
        ));
    }
    Ok(items)
}

/// Finds the `EndLoop` closing the `Loop` at `start_idx`, skipping nested
/// blocks. Pure, unit-tested.
fn find_loop_end(steps: &[HumanStep], start_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, step) in steps.iter().enumerate().skip(start_idx + 1) {
        if step.kind == HumanStepKind::Loop {
            depth += 1;
        } else if step.kind == HumanStepKind::EndLoop {
            if depth == 0 {
                return Some(idx);
            }
            depth -= 1;
        }
    }
    None
}

/// Parses a count-mode repeat (`meta["times"]`, 1–1000). Pure, unit-tested.
fn parse_loop_times(step: &HumanStep) -> Result<u64, String> {
    match step.meta.get("times").map(|value| value.trim().parse::<u64>()) {
        Some(Ok(n)) if (1..=MAX_LOOP_TIMES).contains(&n) => Ok(n),
        _ => Err(format!(
            "repeat at step {} needs a count from 1 to {MAX_LOOP_TIMES} (or a while-condition instead)",
            step.seq
        )),
    }
}

/// Enters the `Loop` at `idx`: returns the next step index. Rows-mode
/// (`meta["loopMode"]="rows"`) loads the file once, binds the first row's
/// variables, and pushes a cursor frame (an empty file skips the block —
/// same as a false while-condition); while-mode checks the condition up
/// front (false = skip the block); count-mode pushes a frame. Unreadable
/// conditions count as not-met (same as If steps) — a condition that can
/// never see its element must not spin forever.
fn loop_enter(
    steps: &[HumanStep],
    idx: usize,
    stack: &mut Vec<LoopFrame>,
    vars: &mut HashMap<String, String>,
    workspace_root: &std::path::Path,
    eval: &mut dyn FnMut(&super::recording::HumanCondition, &HashMap<String, String>) -> bool,
) -> Result<usize, String> {
    let seq = steps[idx].seq;
    if stack.len() >= MAX_LOOP_NESTING {
        return Err(format!(
            "repeat blocks nest too deep at step {seq} (max {MAX_LOOP_NESTING}) — flatten the flow instead"
        ));
    }
    let Some(end_idx) = find_loop_end(steps, idx) else {
        return Err(format!(
            "repeat at step {seq} has no matching 'End repeat' — add one after the steps to repeat"
        ));
    };
    if steps[idx].meta.get("loopMode").map(|s| s.as_str()) == Some("rows") {
        // Repeat file paths accept {{variables}} like every other path.
        let file_path = steps[idx]
            .meta
            .get("filePath")
            .map(|raw| substitute_vars(raw, vars, None))
            .unwrap_or_default();
        let format = steps[idx]
            .meta
            .get("format")
            .map(|s| s.to_lowercase())
            .unwrap_or_else(|| "txt".to_string());
        let column_map: std::collections::HashMap<String, String> = steps[idx]
            .meta
            .get("columnMap")
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let row_var = steps[idx]
            .meta
            .get("rowVar")
            .cloned()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "row".to_string());
        let items = load_loop_rows(workspace_root, &file_path, &format, &column_map, &row_var)?;
        if items.is_empty() {
            log::info!("human playback: repeat at step {seq} found no rows in '{file_path}' — skipping block");
            return Ok(end_idx + 1);
        }
        vars.extend(items[0].clone());
        log::info!(
            "human playback: repeat at step {seq} running {} rows from '{file_path}'",
            items.len()
        );
        stack.push(LoopFrame {
            start_idx: idx,
            end_idx,
            remaining: None,
            cond: None,
            rows: Some(LoopRows { items, pos: 0 }),
        });
        return Ok(idx + 1);
    }
    if let Some(cond) = steps[idx].condition.clone() {
        if eval(&cond, vars) {
            stack.push(LoopFrame {
                start_idx: idx,
                end_idx,
                remaining: None,
                cond: Some(cond),
                rows: None,
            });
            Ok(idx + 1)
        } else {
            Ok(end_idx + 1)
        }
    } else {
        let times = parse_loop_times(&steps[idx])?;
        stack.push(LoopFrame {
            start_idx: idx,
            end_idx,
            remaining: Some(times),
            cond: None,
            rows: None,
        });
        Ok(idx + 1)
    }
}

/// Enters a DOM collection repeat (`meta["loopMode"]="dom"`): evaluates the
/// configured item selector against the current page once, binds each
/// collected item as row variables (`item`, `item_text`, `item_href`,
/// `loop_index`, `loop_first`, `loop_last`, `loop_count`, ...), and pushes the
/// normal row cursor frame. Selectors accept {{variables}}.
fn loop_enter_dom(
    steps: &[HumanStep],
    idx: usize,
    stack: &mut Vec<LoopFrame>,
    vars: &mut HashMap<String, String>,
    automation: &crate::automation::manager::AutomationManager,
    session_id: &str,
    page_id: &str,
) -> Result<usize, String> {
    let seq = steps[idx].seq;
    if stack.len() >= MAX_LOOP_NESTING {
        return Err(format!(
            "repeat blocks nest too deep at step {seq} (max {MAX_LOOP_NESTING})"
        ));
    }
    let Some(end_idx) = find_loop_end(steps, idx) else {
        return Err(format!(
            "repeat at step {seq} has no matching 'End repeat' ? add one after the steps to repeat"
        ));
    };
    let meta = &steps[idx].meta;
    let container = meta
        .get("containerSelector")
        .map(|raw| substitute_vars(raw, vars, None))
        .unwrap_or_default();
    let item = meta
        .get("itemSelector")
        .map(|raw| substitute_vars(raw, vars, None))
        .filter(|raw| !raw.trim().is_empty())
        .unwrap_or_else(|| container.clone());
    let row_var = meta
        .get("rowVar")
        .cloned()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "item".to_string());
    let max_items = meta
        .get("maxItems")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(MAX_LOOP_TIMES)
        .clamp(1, MAX_LOOP_TIMES);
    let container_json =
        serde_json::to_string(container.trim()).unwrap_or_else(|_| "\"\"".to_string());
    let item_json = serde_json::to_string(item.trim()).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!(
        r#"(function(){{try{{var root={container_json}?document.querySelector({container_json}):document;if(!root)return [];var els=Array.prototype.slice.call(root.querySelectorAll({item_json}),0,{max_items});return els.map(function(el,i){{var r=el.getBoundingClientRect();return {{index:String(i),text:(el.innerText||el.textContent||'').trim().slice(0,10000),html:(el.outerHTML||'').slice(0,20000),href:(el.getAttribute&&el.getAttribute('href'))||'',value:(el.value==null?'':String(el.value)),id:el.id||'',class:(el.className&&String(el.className))||'',visible:!!(r.width||r.height)}};}});}}catch(e){{return [];}}}})()"#,
        container_json = container_json,
        item_json = item_json,
        max_items = max_items
    );
    let result = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: crate::automation::model::AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script,
            },
        })
        .map_err(|error| error.message)?;
    if result.status != crate::automation::model::ActionStatus::Completed {
        return Err(result
            .error
            .map(|error| error.message)
            .unwrap_or_else(|| "DOM collection query did not complete".to_string()));
    }
    let data = result.data.unwrap_or(serde_json::Value::Null);
    let items_json = data
        .as_array()
        .cloned()
        .or_else(|| data.get("value").and_then(|v| v.as_array()).cloned())
        .unwrap_or_default();
    if items_json.is_empty() {
        log::info!("human playback: DOM repeat at step {seq} found no items ? skipping block");
        return Ok(end_idx + 1);
    }
    let count = items_json.len();
    let mut items = Vec::with_capacity(count);
    for (index, value) in items_json.iter().enumerate() {
        let mut map = HashMap::new();
        let text = value
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        map.insert(row_var.clone(), text.clone());
        map.insert("item_text".to_string(), text);
        for key in ["html", "href", "value", "id", "class"] {
            map.insert(
                format!("item_{key}"),
                value
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
            );
        }
        map.insert("item_index".to_string(), index.to_string());
        map.insert("loop_index".to_string(), index.to_string());
        map.insert(
            "loop_first".to_string(),
            if index == 0 { "1" } else { "0" }.to_string(),
        );
        map.insert(
            "loop_last".to_string(),
            if index + 1 == count { "1" } else { "0" }.to_string(),
        );
        map.insert("loop_count".to_string(), count.to_string());
        items.push(map);
    }
    vars.extend(items[0].clone());
    log::info!("human playback: DOM repeat at step {seq} running {count} item(s)");
    stack.push(LoopFrame {
        start_idx: idx,
        end_idx,
        remaining: None,
        cond: None,
        rows: Some(LoopRows { items, pos: 0 }),
    });
    Ok(idx + 1)
}

/// Leaves or repeats at the `EndLoop` at `idx`: returns the next step index.
/// Rows-mode advances the cursor and binds the next row's variables (end of
/// rows = done); count/while behave as before. Caps total iterations so a
/// never-false while-loop stops loudly.
fn loop_exit(
    idx: usize,
    seq: u32,
    stack: &mut Vec<LoopFrame>,
    total: &mut u64,
    vars: &mut HashMap<String, String>,
    eval: &mut dyn FnMut(&super::recording::HumanCondition, &HashMap<String, String>) -> bool,
) -> Result<usize, String> {
    let Some(top) = stack.last_mut() else {
        return Err(format!(
            "'End repeat' at step {seq} has no matching 'Repeat' — remove it or add the Repeat block first"
        ));
    };
    if top.end_idx != idx {
        return Err(format!(
            "'End repeat' at step {seq} doesn't close the open repeat block — check the block nesting"
        ));
    }
    if let Some(rows) = top.rows.as_mut() {
        rows.pos += 1;
        if rows.pos >= rows.items.len() {
            stack.pop();
            return Ok(idx + 1);
        }
        vars.extend(rows.items[rows.pos].clone());
        *total += 1;
        if *total > MAX_LOOP_ITERATIONS {
            return Err(format!(
                "repeat block passed {MAX_LOOP_ITERATIONS} iterations — stopped to protect the run"
            ));
        }
        let start_idx = top.start_idx;
        return Ok(start_idx + 1);
    }
    let again = match (&top.remaining, top.cond.clone()) {
        (Some(1), _) => false,
        (Some(_), _) => true,
        (None, Some(cond)) => eval(&cond, vars),
        (None, None) => false,
    };
    if !again {
        stack.pop();
        return Ok(idx + 1);
    }
    if let Some(remaining) = top.remaining.as_mut() {
        *remaining -= 1;
    }
    *total += 1;
    if *total > MAX_LOOP_ITERATIONS {
        return Err(format!(
            "repeat block passed {MAX_LOOP_ITERATIONS} iterations — stopped to protect the run; narrow the while-condition"
        ));
    }
    let start_idx = top.start_idx;
    Ok(start_idx + 1)
}

/// Parses table content into (headers, data rows): real .xlsx via calamine
/// on the file, everything else as CSV text. The first row is the header
/// row; when the content has none, `column_fallback` keys stand in. Shared
/// by file reads and for-each-row repeats — one parser, one behavior.
pub(crate) fn parse_table_content(
    content: &str,
    format: &str,
    resolved_path: &str,
    column_fallback: &std::collections::HashMap<String, String>,
) -> (Vec<String>, Vec<Vec<String>>) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut headers: Vec<String> = Vec::new();
    if format == "xlsx" && (resolved_path.ends_with(".xlsx") || resolved_path.ends_with(".xls")) {
        // Try calamine
        if let Ok(mut workbook) = calamine::open_workbook_auto(std::path::Path::new(resolved_path))
        {
            if let Some(Ok(range)) = workbook.worksheet_range_at(0) {
                for row in range.rows() {
                    let vals: Vec<String> = row.iter().map(|c| c.to_string()).collect();
                    rows.push(vals);
                }
                if !rows.is_empty() {
                    headers = rows[0].clone();
                    rows.remove(0);
                }
            }
        }
    }
    if rows.is_empty() {
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_reader(content.as_bytes());
        for rec in rdr.records().flatten() {
            rows.push(rec.iter().map(|s| s.to_string()).collect());
        }
        if !rows.is_empty() {
            headers = rows[0].clone();
            rows.remove(0);
        }
        if headers.is_empty() {
            headers = column_fallback.keys().cloned().collect();
        }
    }
    if headers.is_empty() && !column_fallback.is_empty() {
        headers = column_fallback.keys().cloned().collect();
    }
    (headers, rows)
}

/// Resolves one dot-notation JSON path (`user.profile.email`, `items.0.price`)
/// against a value, with a direct-key fallback for keys that literally
/// contain dots. Renders the hit as a plain string (strings as-is, anything
/// else compact). `None` when the path matches nothing. Pure, unit-tested.
pub(crate) fn resolve_json_path_value(
    target: &serde_json::Value,
    json_path: &str,
) -> Option<String> {
    let mut found: Option<&serde_json::Value> = None;
    // dot-notation walk
    let parts: Vec<&str> = json_path.split('.').collect();
    let mut tmp_cur: &serde_json::Value = target;
    for (i, part) in parts.iter().enumerate() {
        if let Ok(idx) = part.parse::<usize>() {
            if let Some(arr) = tmp_cur.as_array() {
                tmp_cur = arr.get(idx).unwrap_or(&serde_json::Value::Null);
                if i == parts.len() - 1 {
                    found = Some(tmp_cur);
                }
            } else {
                found = None;
                break;
            }
        } else if let Some(obj) = tmp_cur.as_object() {
            if let Some(v) = obj.get(*part) {
                tmp_cur = v;
                if i == parts.len() - 1 {
                    found = Some(tmp_cur);
                }
            } else {
                found = None;
                break;
            }
        } else {
            found = None;
            break;
        }
    }
    if found.is_none() {
        // fallback direct key
        if let Some(obj) = target.as_object() {
            found = obj.get(json_path);
        }
    }
    found.map(|v| {
        if v.is_string() {
            v.as_str().unwrap_or("").to_string()
        } else {
            v.to_string().trim_matches('"').to_string()
        }
    })
}

/// Whole-table column bindings for whole-file reads: one (variable, joined
/// column) pair per mapped non-empty column — every row's cell, one per
/// line. Unmapped columns never bind. Pure, unit-tested.
pub(crate) fn whole_column_vars(
    headers: &[String],
    rows: &[Vec<String>],
    column_map: &std::collections::HashMap<String, String>,
) -> Vec<(String, String)> {
    let mut bound = Vec::new();
    for (idx, header) in headers.iter().enumerate() {
        if let Some(var) = column_map.get(header) {
            if var.is_empty() {
                continue;
            }
            let column: Vec<String> = rows
                .iter()
                .map(|row| row.get(idx).cloned().unwrap_or_default())
                .collect();
            bound.push((var.clone(), column.join("\n")));
        }
    }
    bound
}

/// Whole-document key bindings for whole-file JSON reads over arrays: one
/// (variable, joined hits) pair per mapped path — each element resolved,
/// one hit per line. Pure, unit-tested.
pub(crate) fn whole_json_vars(
    arr: &[serde_json::Value],
    json_map: &std::collections::HashMap<String, String>,
) -> Vec<(String, String)> {
    let mut bound = Vec::new();
    for (json_path, var) in json_map {
        if var.is_empty() {
            continue;
        }
        let hits: Vec<String> = arr
            .iter()
            .filter_map(|element| resolve_json_path_value(element, json_path))
            .collect();
        bound.push((var.clone(), hits.join("\n")));
    }
    bound
}

/// Builds the data rows for a csv/xlsx write from a column map. Each
/// mapped variable normally fills one cell of a single row — but variables
/// read back in whole-file mode hold one value per line, so when every
/// multi-line column carries the SAME line count N > 1 the values zip into
/// N data rows and a read → write round-trip stays row-for-row. Anything
/// else keeps the old single-row behaviour so genuine multi-line cell text
/// (an address, notes) stays one quoted cell. Short columns pad empty;
/// only the first row carries single-line values so data is never
/// duplicated. Pure, unit-tested.
pub(crate) fn zip_column_rows(
    headers: &[String],
    column_map: &std::collections::HashMap<String, String>,
    vars: &HashMap<String, String>,
) -> Vec<Vec<String>> {
    let cells: Vec<Vec<String>> = headers
        .iter()
        .map(|h| {
            let var = column_map.get(h).map(|s| s.as_str()).unwrap_or("");
            let raw = if var.is_empty() {
                String::new()
            } else {
                vars.get(var).cloned().unwrap_or_default()
            };
            // A trailing newline is not an extra row.
            let trimmed = raw.trim_end_matches(['\n', '\r']);
            trimmed
                .split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
                .collect()
        })
        .collect();
    // Zip only when the line counts agree across the columns that carry
    // lines: a single-column file's lines are rows, and 2+ multi-line
    // columns with the same count came from one table. One lone multi-line
    // value next to single-line siblings is an ordinary cell.
    let multi: Vec<usize> = cells.iter().map(|c| c.len()).filter(|&n| n > 1).collect();
    let zip = if cells.len() == 1 {
        multi.len() == 1
    } else {
        multi.len() >= 2 && multi.iter().all(|&n| n == multi[0])
    };
    if !zip {
        return vec![cells.into_iter().map(|c| c.join("\n")).collect()];
    }
    let n = multi[0];
    (0..n)
        .map(|r| {
            cells
                .iter()
                .map(|c| c.get(r).cloned().unwrap_or_default())
                .collect()
        })
        .collect()
}

/// Removes the addressed line from text content for delete modes first /
/// last / nth, mirroring read-mode addressing over `lines()`: last skips
/// trailing blanks, nth is 1-based. Returns None when there is nothing to
/// remove (empty file, out-of-range nth) so the caller fails honestly
/// instead of rewriting the file unchanged. Pure, unit-tested.
pub(crate) fn remove_text_line(content: &str, mode: &str, nth: usize) -> Option<String> {
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return None;
    }
    let idx = match mode {
        "first" => 0,
        "last" => lines
            .iter()
            .rposition(|s| !s.trim().is_empty())
            .unwrap_or(lines.len() - 1),
        _ => nth.saturating_sub(1),
    };
    if idx >= lines.len() {
        return None;
    }
    let mut out: Vec<&str> = lines;
    out.remove(idx);
    let mut joined = out.join("\n");
    if content.ends_with('\n') && !joined.is_empty() {
        joined.push('\n');
    }
    Some(joined)
}

/// Removes the addressed element from a JSON array for delete modes first /
/// last / nth (nth is 1-based, clamped honestly to None when out of range).
/// Non-array JSON falls back to line removal so the step still does
/// something predictable. Pure, unit-tested.
pub(crate) fn remove_json_element(content: &str, mode: &str, nth: usize) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(content).ok()?;
    let arr = parsed.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let idx = match mode {
        "first" => 0,
        "last" => arr.len() - 1,
        _ => nth.saturating_sub(1),
    };
    if idx >= arr.len() {
        return None;
    }
    let mut out = arr.clone();
    out.remove(idx);
    serde_json::to_string_pretty(&serde_json::Value::Array(out)).ok()
}

/// Removes the addressed data row from csv/xlsx rows for delete modes
/// first / last / nth (nth is 1-based over data rows, the header row is
/// always kept). Returns None when only a header (or nothing) remains.
/// Pure, unit-tested.
pub(crate) fn remove_table_row(
    rows: &[Vec<String>],
    mode: &str,
    nth: usize,
) -> Option<Vec<Vec<String>>> {
    if rows.len() < 2 {
        return None;
    }
    let data = rows.len() - 1;
    let pick = match mode {
        "first" => 0,
        "last" => data - 1,
        _ => nth.saturating_sub(1),
    };
    if pick >= data {
        return None;
    }
    let mut out = rows.to_vec();
    out.remove(pick + 1);
    Some(out)
}

/// Sanitizes a table header or JSON key into a variable name: letters,
/// digits, and underscores survive, everything else becomes `_`. Empty
/// results fall back to `col{i}` so every column always binds somewhere.
/// Pure, unit-tested.
pub(crate) fn sanitize_var_name(header: &str, idx: usize) -> String {
    let cleaned: String = header
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('_').to_string();
    if cleaned.is_empty() {
        format!("col{idx}")
    } else {
        cleaned
    }
}

/// True when the failure means "the target isn't on the page" (as opposed to
/// a broken session, bad arguments, etc.). Only these qualify for
/// skip-if-missing and AI repair — anything else fails honestly.
fn is_missing_target_error(code: &str, message: &str) -> bool {
    matches!(code, "ELEMENT_NOT_FOUND" | "ELEMENT_STALE")
        || message.contains("no target element")
        || message.contains("ELEMENT_NOT_FOUND")
        || message.contains("ELEMENT_STALE")
}

/// Real error text for a failed automation action inside read-only steps
/// (copy/extract). `execute` resolves op failures into the result — only
/// session-level failures throw — so reading `.data` alone turns every
/// failure into a silent `None` (copy used to report "needs a source" for
/// what was actually a missing element, hiding it from the healing ladder
/// and from the user). The `code: message` shape keeps
/// [`is_missing_target_error`] matching. Pure, unit-tested.
fn failed_action_message(res: &crate::automation::model::ActionResult, fallback: &str) -> String {
    match res.error.as_ref() {
        Some(e) => format!("{}: {}", e.code, e.message),
        None => fallback.to_string(),
    }
}

/// What kind of human-verification page is showing, when one is detected.
/// Keres never solves these itself (they are third-party security controls —
/// automating them would be bypassing, not browsing); detection exists so a
/// run can wait for the human to solve it instead of burning AI budget on a
/// page that can never contain the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChallengeKind {
    Cloudflare,
    Captcha,
}

/// Detects a human-verification page from its URL, title, visible text, and
/// embedded frame sources. Pure (no I/O) so it is unit-testable; the probe
/// script below gathers exactly these four signals in one round-trip.
///
/// Precision matters more than recall here: a false positive stalls the run
/// waiting for a human with nothing to solve. A captcha *widget* sitting
/// quietly on a login form (reCAPTCHA/Turnstile frame, normal title, normal
/// body) is NOT a block — the page is fully usable. Only an interstitial
/// (the page IS the challenge) or an expanded text challenge counts, so
/// widget-only signals never fire alone, and an empty probe (failed read)
/// is inconclusive, never a challenge.
fn detect_challenge_page(
    url: &str,
    title: &str,
    body_text: &str,
    frame_srcs: &[String],
) -> Option<ChallengeKind> {
    let url_l = url.to_ascii_lowercase();
    let title_l = title.to_ascii_lowercase();
    let body_l = body_text.to_ascii_lowercase();
    // Cloudflare interstitial markers. The challenge-platform URL path only
    // ever serves challenges, so it decides alone; a Turnstile iframe src
    // also appears in quiet form widgets, so it needs a second signal.
    let cf_url = url_l.contains("challenges.cloudflare.com")
        || url_l.contains("/cdn-cgi/challenge-platform");
    let cf_frame = frame_srcs.iter().any(|src| {
        src.to_ascii_lowercase()
            .contains("challenges.cloudflare.com")
    });
    let cf_title = title_l.contains("just a moment")
        || title_l.contains("attention required")
        || title_l.contains("verifying you are")
        || title_l.contains("checking your browser");
    let cf_body = body_l.contains("cloudflare")
        || body_l.contains("verify you are human")
        || body_l.contains("checking your browser")
        || body_l.contains("attention required");
    if cf_url {
        return Some(ChallengeKind::Cloudflare);
    }
    if [cf_frame, cf_title, cf_body]
        .into_iter()
        .filter(|hit| *hit)
        .count()
        >= 2
    {
        return Some(ChallengeKind::Cloudflare);
    }
    // Interactive humanity checks. Bare widget frames never fire alone; the
    // page's own text must show an expanded challenge. ("I'm not a robot"
    // needs its frame: the quiet checkbox label lives cross-origin and never
    // reaches body text, so body-visible copies mean an open challenge.)
    let captcha_frame = frame_srcs.iter().any(|src| {
        let s = src.to_ascii_lowercase();
        s.contains("recaptcha") || s.contains("hcaptcha") || s.contains("turnstile")
    });
    let body_strong =
        body_l.contains("verify you are human") || body_l.contains("select all images");
    if body_strong || (captcha_frame && body_l.contains("i'm not a robot")) {
        return Some(ChallengeKind::Captcha);
    }
    None
}

/// One-round-trip challenge probe: URL, title, a body-text sample, and frame
/// sources. Reading (never interacting) is the honest boundary — the run
/// waits for a human to solve what it finds.
const CHALLENGE_PROBE_SCRIPT: &str = r#"(() => {
  try {
    const body = (document.body ? (document.body.innerText || "") : "").slice(0, 2000);
    const srcs = [];
    try {
      for (const f of Array.from(document.querySelectorAll("iframe"))) {
        if (srcs.length >= 8) break;
        try { srcs.push(f.src || ""); } catch (_) { srcs.push(""); }
      }
    } catch (_) {}
    return JSON.stringify({ url: location.href, title: document.title, body: body, frames: srcs });
  } catch (e) { return JSON.stringify({ url: "", title: "", body: "", frames: [] }); }
})()"#;

/// Outcome of waiting for a human to solve a verification challenge.
enum ChallengeWait {
    Cleared,
    TimedOut,
    Cancelled,
}

/// Waits (bounded) for a human to solve a verification challenge in the
/// open browser. Polls the probe every 2s; the user's stop flag ends the
/// wait immediately. Never interacts with the challenge itself.
///
/// Two subtleties, both observed live with Cloudflare: an unreadable page
/// (mid-reload context, dead target) is `Unknown`, never `Cleared` — the old
/// code read every probe failure as "no challenge" and marched the run onto
/// a still-present interstitial. And the challenge can live on a tab this
/// run isn't watching (challenge popups open new tabs the run never
/// tracked): the wait clears only when the watched page is clean AND no
/// other listed tab shows a challenge, so solving in the new tab unblocks
/// the run instead of stranding it on a stale page.
fn wait_for_challenge_to_clear(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    options: &PlaybackRunOptions,
    wait_secs: u64,
) -> ChallengeWait {
    let start = Instant::now();
    let budget = Duration::from_secs(wait_secs.max(1));
    loop {
        if options.cancelled() {
            return ChallengeWait::Cancelled;
        }
        match probe_challenge_state(automation, session_id, page_id) {
            ChallengeProbe::Clear => {
                if !any_other_tab_blocked(automation, sessions, session_id, page_id) {
                    return ChallengeWait::Cleared;
                }
            }
            // Blocked or unreadable: keep waiting either way.
            ChallengeProbe::Blocked(_) | ChallengeProbe::Unknown => {}
        }
        if start.elapsed() >= budget {
            return ChallengeWait::TimedOut;
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// True when any listed tab besides the watched one currently shows a
/// verification challenge. Best-effort: an unreadable listing never blocks
/// (the watched page's own verdict stands).
fn any_other_tab_blocked(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
) -> bool {
    let pages = match sessions.list_pages(session_id) {
        Ok(pages) => pages,
        Err(_) => return false,
    };
    pages
        .iter()
        .filter(|page| page.page_id != page_id)
        .any(|page| {
            matches!(
                probe_challenge_state(automation, session_id, &page.page_id),
                ChallengeProbe::Blocked(_)
            )
        })
}

/// What one challenge probe round-trip found. `Unknown` (unreadable page —
/// mid-reload context, dead target, failed read) is deliberately distinct
/// from `Clear`: treating an unreadable page as "no challenge" declares a
/// still-present challenge cleared and sends the run onto the interstitial
/// to fail confusingly. Callers that only need detection keep using
/// [`probe_challenge_page`]; wait loops must honor `Unknown` by waiting on.
enum ChallengeProbe {
    Clear,
    Blocked(ChallengeKind),
    Unknown,
}

/// Probes the page for a verification challenge with read failures kept
/// distinct from clean reads (see [`ChallengeProbe`]).
fn probe_challenge_state(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
) -> ChallengeProbe {
    let res = match automation.execute(crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: AutomationOperation::Evaluate {
            page_id: page_id.to_string(),
            script: CHALLENGE_PROBE_SCRIPT.to_string(),
        },
    }) {
        Ok(res) => res,
        Err(_) => return ChallengeProbe::Unknown,
    };
    if res.status != crate::automation::model::ActionStatus::Completed {
        return ChallengeProbe::Unknown;
    }
    let data = match res.data {
        Some(data) => data,
        None => return ChallengeProbe::Unknown,
    };
    let text = evaluate_text(&data);
    let parsed: serde_json::Value = match serde_json::from_str(&text) {
        Ok(parsed) => parsed,
        Err(_) => return ChallengeProbe::Unknown,
    };
    let url = parsed.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let title = parsed.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let body = parsed.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let frames: Vec<String> = parsed
        .get("frames")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    match detect_challenge_page(url, title, body, &frames) {
        Some(kind) => ChallengeProbe::Blocked(kind),
        None => ChallengeProbe::Clear,
    }
}

/// Probes the page for a verification challenge. `None` = no challenge (or
/// the probe itself failed — a failed probe must never invent a challenge).
pub(crate) fn probe_challenge_page(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
) -> Option<ChallengeKind> {
    match probe_challenge_state(automation, session_id, page_id) {
        ChallengeProbe::Blocked(kind) => Some(kind),
        ChallengeProbe::Clear | ChallengeProbe::Unknown => None,
    }
}

/// Outcome of checking an element-condition against a possibly
/// challenge-blocked page.
pub(crate) enum ConditionChallenge {
    /// No challenge on the page (or not an element check) — evaluate normally.
    Clear,
    /// A challenge was showing and a human cleared it — re-check on the real
    /// page now.
    Recheck,
    /// Stop the run with this honest message — never auto-false a check that
    /// could not be performed.
    Stop(String),
}

/// An element-condition that misses while the page shows a human-verification
/// challenge is UNDECIDED — not false. The page itself is wrong (Cloudflare
/// interstitial instead of the app), so no selector work can help; Keres
/// waits for a human to solve it (bounded), then the caller re-checks on the
/// real page. Times out (or cannot wait) with an honest stop instead of
/// running otherwise-actions on a lie.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wait_for_condition_challenge(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    cond: &super::recording::HumanCondition,
    step_seq: u32,
    total_steps: usize,
    options: &PlaybackRunOptions,
) -> ConditionChallenge {
    use super::recording::ConditionSource;
    if cond.source != ConditionSource::Element {
        return ConditionChallenge::Clear;
    }
    let Some(kind) = probe_challenge_page(automation, session_id, page_id) else {
        return ConditionChallenge::Clear;
    };
    let name = match kind {
        ChallengeKind::Cloudflare => "a Cloudflare verification challenge",
        ChallengeKind::Captcha => "a human-verification challenge",
    };
    if options.human_wait_secs == 0 {
        return ConditionChallenge::Stop(format!(
            "Conditions at step {step_seq} can't be checked: the page is showing {name}, and this run can't wait for a person to solve it. Solve it in the profile browser, then replay — Keres never solves challenges itself."
        ));
    }
    options.emit(
        "healing",
        format!(
            "Conditions at step {step_seq}/{total_steps}: this page is showing {name} — Keres never solves these itself. Solve it in the browser (up to {}s) and the run continues.",
            options.human_wait_secs,
        ),
        None,
        None,
        None,
        None,
    );
    match wait_for_challenge_to_clear(
        automation,
        sessions,
        session_id,
        page_id,
        options,
        options.human_wait_secs,
    ) {
        ChallengeWait::Cleared => {
            options.emit(
                "healing",
                format!(
                    "Conditions at step {step_seq}/{total_steps}: challenge cleared — re-checking.",
                ),
                None,
                None,
                None,
                Some(true),
            );
            ConditionChallenge::Recheck
        }
        ChallengeWait::TimedOut => ConditionChallenge::Stop(format!(
            "Conditions at step {step_seq} can't be checked: the page kept showing {name} for {}s. Solve it in the profile browser, then replay — Keres never solves challenges itself.",
            options.human_wait_secs,
        )),
        ChallengeWait::Cancelled => ConditionChallenge::Stop(format!(
            "Conditions at step {step_seq} stopped while waiting for the challenge to clear."
        )),
    }
}

/// Split model output across the step's declared output names. Pure (no I/O)
/// so it is unit-testable: JSON objects unwrap by key, CSV splits by
/// position, anything else fills the single declared name.
/// Renders one JSON scalar for variable storage: strings as-is, anything
/// else compact (numbers, bools) without quotes. Pure.
fn json_scalar_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string().trim_matches('"').to_string(),
    }
}

fn distribute_ai_output(var_names: &str, text: &str, vars: &mut HashMap<String, String>) {
    let trimmed = text.trim();
    if var_names.trim().is_empty() {
        // AI-decides mode: no names declared — every key the model returns
        // becomes a saved value for later steps ("generate a username and
        // password" yields {{username}} + {{password}} with no declaration
        // step). Non-object answers land in `output` as before.
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(obj) = val.as_object() {
                for (key, value) in obj {
                    vars.insert(key.clone(), json_scalar_string(value));
                }
                return;
            }
        }
        vars.insert("output".to_string(), trimmed.to_string());
        return;
    }
    if var_names.contains(',') {
        // Expect JSON object
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(obj) = val.as_object() {
                for name in var_names
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                {
                    if let Some(v) = obj.get(name).and_then(|x| x.as_str()) {
                        vars.insert(name.to_string(), v.to_string());
                    } else if let Some(v) = obj.get(name) {
                        vars.insert(
                            name.to_string(),
                            v.to_string().trim_matches('"').to_string(),
                        );
                    }
                }
            } else if let Some(first) = var_names.split(',').next() {
                vars.insert(first.trim().to_string(), trimmed.to_string());
            }
        } else {
            // Try comma-separated values by position
            let parts: Vec<&str> = trimmed.split(',').collect();
            let names: Vec<&str> = var_names.split(',').map(|s| s.trim()).collect();
            for (i, name) in names.iter().enumerate() {
                if let Some(p) = parts.get(i) {
                    vars.insert(name.to_string(), p.trim().trim_matches('"').to_string());
                }
            }
            if vars.is_empty() {
                vars.insert(
                    var_names.split(',').next().unwrap().trim().to_string(),
                    trimmed.to_string(),
                );
            }
        }
    } else {
        // Single var — if AI returned JSON object with that key, unwrap
        let value = if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(obj) = val.as_object() {
                if let Some(v) = obj.get(var_names.trim()).and_then(|x| x.as_str()) {
                    v.to_string()
                } else if obj.len() == 1 {
                    obj.values()
                        .next()
                        .and_then(|x| x.as_str())
                        .unwrap_or(trimmed)
                        .to_string()
                } else {
                    trimmed.to_string()
                }
            } else {
                trimmed.to_string()
            }
        } else {
            trimmed.to_string()
        };
        vars.insert(var_names.trim().to_string(), value);
    }
}

/// Builds the replay script that re-selects a saved highlight: finds the
/// captured text inside the captured element (body fallback), selects the
/// exact range so the highlight is visible again, scrolls it into view,
/// and returns the selected text. Returns "" when the text is gone — the
/// caller then fails honestly instead of copying something else. Pure
/// string building (JSON-escaped), unit-tested.
/// Sentinel returned when a saved highlight lives in a frame the page will
/// not share (cross-origin): an honest miss, never silent wrong text.
pub(crate) const FRAME_BLOCKED_SENTINEL: &str = "__KERES_FRAME_BLOCKED__";

/// Validity probe for a model-suggested selector: `"ok"` when
/// `querySelector` parses it, `"bad"` when parsing throws. Parsing is
/// document-independent, so the probe runs in the top document even for
/// iframe-local candidates. A match is NOT required — absence is an honest
/// miss, while unparseable syntax makes retrying pointless (the repair is
/// unavailable, not merely unlucky). Pure (script text), unit-tested; the
/// live smoke runs it against a real browser.
pub(crate) fn selector_syntax_probe_script(selector: &str) -> String {
    format!(
        r#"(() => {{ try {{ const parts = String({sel:?}).split(">>>"); for (const part of parts) {{ document.querySelector(part.trim()); }} return "ok"; }} catch (e) {{ return "bad"; }} }})()"#,
        sel = selector
    )
}

fn selection_rehighlight_script(
    selector: &str,
    text: &str,
    frame_selector: Option<&str>,
) -> String {
    let sel = serde_json::to_string(selector).unwrap_or_else(|_| "\"\"".to_string());
    let want = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string());
    let frame =
        serde_json::to_string(frame_selector.unwrap_or("")).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "(() => {{ {helpers} const frameSel = {frame}; let doc = document; let win = window; \
        if (frameSel) {{ const fr = __keresResolveEl(frameSel); \
        try {{ const fd = fr && fr.contentDocument; if (!fd || !fd.body) return \"{FRAME_BLOCKED_SENTINEL}\"; doc = fd; win = fr.contentWindow; }} \
        catch (_) {{ return \"{FRAME_BLOCKED_SENTINEL}\"; }} }} \
        const root = __keresResolve(doc, {sel}) || doc.body; const want = {want}; \
        const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT); \
        const nodes = []; let full = \"\"; \
        while (walker.nextNode()) {{ nodes.push(walker.currentNode); full += walker.currentNode.nodeValue; }} \
        let start = full.indexOf(want); let anchor = want; \
        if (start < 0 && want.length > 200) {{ anchor = want.slice(0, 200); start = full.indexOf(anchor); }} \
        if (start < 0) return \"\"; \
        const end = start + anchor.length; let acc = 0; let s = null; let e = null; \
        for (const n of nodes) {{ const len = n.nodeValue.length; \
        if (!s && acc + len > start) s = {{ n: n, o: start - acc }}; \
        if (s && acc + len >= end) {{ e = {{ n: n, o: end - acc }}; break; }} acc += len; }} \
        if (!s || !e) return \"\"; \
        const r = doc.createRange(); r.setStart(s.n, s.o); r.setEnd(e.n, e.o); \
        const sel = win.getSelection(); sel.removeAllRanges(); sel.addRange(r); \
        const el = s.n.nodeType === 1 ? s.n : s.n.parentElement; \
        if (el && el.scrollIntoView) {{ try {{ el.scrollIntoView({{ block: \"center\" }}); }} catch (err) {{}} }} \
        return sel.toString().slice(0, 15000); }})()",
        helpers = crate::engines::protocol::js::shadow_query_helpers()
    )
}

/// Reads text out of an automation result value: plain strings as-is
/// (unwrapping one layer of JSON string-encoding when the driver wrapped
/// it), anything else via its JSON rendering. Pure.
fn evaluate_text(data: &serde_json::Value) -> String {
    if let Some(s) = data.as_str() {
        if s.starts_with('"') {
            if let Ok(inner) = serde_json::from_str::<String>(s) {
                return inner;
            }
        }
        return s.to_string();
    }
    data.to_string()
}

/// Bounded, redacted event context for AI steps. Triggered runs automatically
/// include the payload so the model can reason over it without forcing the
/// user to insert every field token manually.
fn trigger_context_for_ai(vars: &HashMap<String, String>) -> Option<String> {
    let sensitive = [
        "password",
        "token",
        "secret",
        "cookie",
        "authorization",
        "api_key",
    ];
    let mut keys: Vec<&String> = vars
        .keys()
        .filter(|key| key.starts_with("trigger.") && key.as_str() != "trigger.raw_json")
        .collect();
    keys.sort();
    let mut lines = Vec::new();
    let mut total = 0usize;
    for key in keys {
        let lower = key.to_ascii_lowercase();
        if sensitive.iter().any(|needle| lower.contains(needle)) {
            continue;
        }
        let value = vars.get(key).map(String::as_str).unwrap_or("");
        let bounded: String = value.chars().take(300).collect();
        let line = format!("- {key}: {bounded}");
        if lines.len() >= 60 || total + line.len() > 8_000 {
            break;
        }
        total += line.len() + 1;
        lines.push(line);
    }
    if lines.is_empty() {
        None
    } else {
        Some(format!("Event data for this run:\n{}", lines.join("\n")))
    }
}

fn substitute_vars(raw: &str, vars: &HashMap<String, String>, clipboard: Option<&str>) -> String {
    // Token-based substitution that supports combined placeholders like
    // {{username, password}} — AI steps output several variables as one token
    // (e.g. `output as {{username, password}}`). We resolve each name inside
    // the braces and join the values with a space so a single dropdown option
    // can feed multiple variables. Kept dependency-free (no regex crate).
    fn lookup<'a>(
        name: &'a str,
        vars: &'a HashMap<String, String>,
        clipboard: Option<&str>,
    ) -> Option<String> {
        if name.eq_ignore_ascii_case("clipboard") {
            return clipboard.map(|s| s.to_string());
        }
        vars.get(name).cloned()
    }

    // Render in one pass over the ORIGINAL string. The previous implementation
    // advanced with byte offsets from `raw` while replacing into `out`; any
    // substitution whose length differed from its token shifted every later
    // offset and silently skipped those placeholders (the live alert bug:
    // `{{credentials_saved}}` survived after shorter values were replaced).
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            // Unterminated token: keep it literal.
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &rest[start..start + 2 + end + 2];
        let inner = after[..end].trim();
        let names: Vec<&str> = inner
            .split(',')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if names.is_empty() {
            out.push_str(token);
        } else {
            let resolved: Option<Vec<String>> = names
                .iter()
                .map(|name| lookup(name, vars, clipboard))
                .collect();
            match resolved {
                Some(values) => out.push_str(&values.join(" ")),
                // Leave the exact original token (including spaces) intact.
                None => out.push_str(token),
            }
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Like [`substitute_vars`], but drops tokens whose value does not exist.
/// Used only for non-critical alerts: an old watch whose page value was not
/// captured should still send the readable part ("New item: …") instead of
/// silently skipping the notification or failing the task.
fn substitute_vars_lossy(
    raw: &str,
    vars: &HashMap<String, String>,
    clipboard: Option<&str>,
) -> String {
    fn lookup(
        name: &str,
        vars: &HashMap<String, String>,
        clipboard: Option<&str>,
    ) -> Option<String> {
        if name.eq_ignore_ascii_case("clipboard") {
            return clipboard.map(str::to_string);
        }
        vars.get(name).cloned()
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let names: Vec<&str> = after[..end]
            .trim()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        if !names.is_empty() {
            let values: Option<Vec<String>> = names
                .iter()
                .map(|name| lookup(name, vars, clipboard))
                .collect();
            if let Some(values) = values {
                out.push_str(&values.join(" "));
            }
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Recursively resolves `{{variable}}` tokens inside JSON string leaves. Used
/// by explicit App steps so a mapped input can reference earlier outputs
/// without ever evaluating arbitrary code.
fn substitute_json_vars(
    value: &serde_json::Value,
    vars: &HashMap<String, String>,
    clipboard: Option<&str>,
) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => {
            serde_json::Value::String(substitute_vars(text, vars, clipboard))
        }
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .iter()
                .map(|item| substitute_json_vars(item, vars, clipboard))
                .collect(),
        ),
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                out.insert(key.clone(), substitute_json_vars(item, vars, clipboard));
            }
            serde_json::Value::Object(out)
        }
        other => other.clone(),
    }
}

fn substitute_step_templates(
    step: &HumanStep,
    vars: &HashMap<String, String>,
    clipboard: Option<&str>,
) -> HumanStep {
    let has_template = |value: &str| value.contains("{{");
    if !step.selector.as_deref().is_some_and(has_template)
        && !step.frame_selector.as_deref().is_some_and(has_template)
        && !matches!(step.locator.as_ref(), Some(Locator::Css { selector }) if has_template(selector))
    {
        return step.clone();
    }
    let mut out = step.clone();
    if let Some(selector) = out.selector.as_mut() {
        if has_template(selector) {
            *selector = substitute_vars(selector, vars, clipboard);
        }
    }
    if let Some(frame) = out.frame_selector.as_mut() {
        if has_template(frame) {
            *frame = substitute_vars(frame, vars, clipboard);
        }
    }
    if let Some(Locator::Css { selector }) = out.locator.as_mut() {
        if has_template(selector) {
            *selector = substitute_vars(selector, vars, clipboard);
        }
    }
    out
}

fn execute_http_step(
    step: &HumanStep,
    vars: &mut HashMap<String, String>,
    clipboard: Option<&str>,
) -> Result<(), KeresError> {
    let raw = step.meta.get("http").ok_or_else(|| {
        KeresError::invalid_argument("http step has no http request spec in meta.http")
    })?;
    let mut spec: crate::human::http::HttpRequestSpec = serde_json::from_str(raw)
        .map_err(|error| KeresError::invalid_argument(format!("invalid http spec: {error}")))?;
    if !find_unresolved_placeholders(&spec.url, vars).is_empty() {
        return Err(KeresError::invalid_argument(
            "http url has unresolved placeholders",
        ));
    }
    spec.url = substitute_vars(&spec.url, vars, clipboard);
    if !find_unresolved_placeholders(&spec.url, vars).is_empty() {
        return Err(KeresError::invalid_argument(
            "http url has unresolved placeholders",
        ));
    }
    for value in spec.headers.values_mut() {
        if !find_unresolved_placeholders(value, vars).is_empty() {
            return Err(KeresError::invalid_argument(
                "http header has unresolved placeholders",
            ));
        }
        *value = substitute_vars(value, vars, clipboard);
    }
    if let Some(body) = spec.body.as_mut() {
        if !find_unresolved_placeholders(body, vars).is_empty() {
            return Err(KeresError::invalid_argument(
                "http body has unresolved placeholders",
            ));
        }
        *body = substitute_vars(body, vars, clipboard);
    }
    spec.validate().map_err(KeresError::invalid_argument)?;
    let response = crate::human::http::execute(&spec).map_err(|message| {
        KeresError::new(
            "HTTP_REQUEST_FAILED",
            crate::errors::ErrorCategory::Network,
            message,
        )
    })?;
    let variable = step
        .variable
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("http_response");
    vars.insert(variable.to_string(), response.to_string());
    log::info!(
        "human playback: http step {} -> status {}",
        step.seq,
        response.get("status").and_then(|v| v.as_u64()).unwrap_or(0)
    );
    Ok(())
}

/// Persists a structural replay checkpoint (no variables/page content).
fn write_replay_checkpoint(
    storage: &crate::storage::StoragePaths,
    run_id: &str,
    step_index: usize,
    step_seq: u32,
    step_total: usize,
    page_id: &str,
    state: &str,
) {
    let safe: String = run_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(80)
        .collect();
    if safe.is_empty() {
        return;
    }
    let dir = storage.tasks_dir.join("checkpoints");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let payload = serde_json::json!({
        "executionId": run_id,
        "state": state,
        "stepIndex": step_index + 1,
        "stepSeq": step_seq,
        "stepTotal": step_total,
        "pageId": page_id,
        "updatedAtMs": crate::runtime::model::now_millis(),
    });
    if let Ok(bytes) = serde_json::to_vec_pretty(&payload) {
        let _ = crate::storage::atomic_write(&dir.join(format!("{safe}.json")), &bytes);
    }
}

fn locator_for(step: &HumanStep) -> Option<Locator> {
    // A custom-element host's TAG is its stable identity. Recorded descendant
    // paths through utility classes go stale as sites rotate them (Reddit's
    // `reddit-search-large.translate-x-0.max-w-[750px]` stops matching), and
    // a healed selector may then hit a hidden light-DOM twin. Targeting the
    // host by tag keeps fill/click on the component itself; the engine
    // descends into its open shadow tree and waits for the real control.
    if let Some(tag) = step.tag.as_deref() {
        let tag = tag.trim();
        if !tag.is_empty() && tag.contains('-') {
            return Some(Locator::Css {
                selector: tag.to_string(),
            });
        }
    }
    if let Some(loc) = &step.locator {
        return Some(loc.clone());
    }
    if let Some(sel) = &step.selector {
        if !sel.is_empty() {
            return Some(Locator::Css {
                selector: sel.clone(),
            });
        }
    }
    None
}

/// In-page resolver for a click that must follow the item that triggered a
/// live watch. The item is found inside the watched container by the resolved
/// event key (usually `{{event_key}}`), then returned as the same
/// `>>>`-aware CSS path the rest of playback already understands.
fn dynamic_target_script(
    target: &DynamicTarget,
    value: &str,
    frame_selector: Option<&str>,
    manual: bool,
) -> String {
    let container = serde_json::to_string(target.container_selector.trim())
        .unwrap_or_else(|_| "\"\"".to_string());
    let item = target
        .item_selector
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| serde_json::to_string(value).unwrap_or_else(|_| "null".to_string()))
        .unwrap_or_else(|| "null".to_string());
    let key_attribute = serde_json::to_string(target.key_attribute.trim())
        .unwrap_or_else(|_| "\"href\"".to_string());
    let want = serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string());
    let action = target
        .action_selector
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| serde_json::to_string(value).unwrap_or_else(|_| "null".to_string()))
        .unwrap_or_else(|| "null".to_string());
    let mode = serde_json::to_string(target.match_mode.as_str())
        .unwrap_or_else(|_| "\"attribute\"".to_string());
    let frame =
        serde_json::to_string(frame_selector.unwrap_or("")).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(() => {{ {helpers}
  const frameSel = {frame};
  let doc = document;
  if (frameSel) {{
    const fr = __keresResolveEl(frameSel);
    if (!fr) return JSON.stringify({{ ok: false, error: "frame_not_found" }});
    try {{
      const fd = fr.contentDocument;
      if (!fd) return JSON.stringify({{ ok: false, error: "frame_blocked" }});
      doc = fd;
    }} catch (_) {{ return JSON.stringify({{ ok: false, error: "frame_blocked" }}); }}
  }}
  const container = __keresResolve(doc, {container});
  if (!container) return JSON.stringify({{ ok: false, error: "container_not_found" }});
  const itemSel = {item};
  let items;
  if (itemSel) {{
    items = __keresDeepAll(container, itemSel);
  }} else {{
    items = Array.from(container.children || []);
  }}
  const want = {want};
  const mode = {mode};
  const manual = {manual};
  const norm = (value) => String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  const attrMatches = (el) => {{
    let raw = el.getAttribute ? (el.getAttribute({key_attribute}) || "") : "";
    if ({key_attribute} === "href" && !raw) {{
      try {{
        const link = el.querySelector ? el.querySelector("a[href]") : null;
        if (link) raw = link.getAttribute("href") || "";
      }} catch (_) {{}}
    }}
    if (raw === want) return true;
    if ({key_attribute} === "href") {{
      try {{ if (el.href === want) return true; }} catch (_) {{}}
      try {{ if (new URL(raw, doc.baseURI).href === want) return true; }} catch (_) {{}}
    }}
    return false;
  }};
  const matches = items.filter((el) => {{
    if (!el || el.nodeType !== 1) return false;
    if (manual) return true;
    if (mode === "attribute") return attrMatches(el);
    const text = norm(el.innerText != null ? el.innerText : el.textContent);
    if (mode === "text") return text === norm(want);
    return text.indexOf(norm(want)) >= 0;
  }});
  if (!matches.length) return JSON.stringify({{ ok: false, error: "target_not_found" }});
  const visible = matches.filter(__keresVisible);
  let chosen = manual
    ? (visible[0] || matches[0])
    : (matches.length === 1 ? matches[0] : (visible.length === 1 ? visible[0] : null));
  if (!chosen) return JSON.stringify({{ ok: false, error: "target_ambiguous", count: matches.length }});
  const actionSel = {action};
  if (actionSel) {{
    const actions = __keresResolveAll(chosen, actionSel);
    if (!actions.length) return JSON.stringify({{ ok: false, error: "action_not_found" }});
    if (actions.length > 1) return JSON.stringify({{ ok: false, error: "action_ambiguous" }});
    chosen = actions[0];
  }}
  const selector = __keresCssPath(chosen);
  if (!selector) return JSON.stringify({{ ok: false, error: "target_unresolved" }});
  return JSON.stringify({{ ok: true, selector: selector }});
}})()"#,
        helpers = crate::engines::protocol::js::shadow_query_helpers(),
        manual = if manual { "true" } else { "false" }
    )
}

/// Resolve one dynamic step before its operation is built. The returned step
/// carries the fresh CSS selector; the recording itself is never mutated.
fn resolve_dynamic_step(
    automation: &Arc<AutomationManager>,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
    vars: &HashMap<String, String>,
    clipboard: Option<&str>,
    run_opts: Option<&PlaybackRunOptions>,
) -> Result<HumanStep, KeresError> {
    let target = step
        .dynamic
        .as_ref()
        .ok_or_else(|| KeresError::invalid_argument("dynamic target is missing"))?;
    target.validate()?;
    let manual = vars.get("event_manual").map(String::as_str) == Some("1");
    let value = substitute_vars(&target.value, vars, clipboard);
    if !manual && value.trim().is_empty() {
        return Err(KeresError::new(
            "DYNAMIC_TARGET_EMPTY",
            crate::errors::ErrorCategory::Automation,
            "the watched item did not provide a value to match",
        ));
    }
    if manual {
        log::info!(
            "human playback: manual watch run uses the first current item for step {}",
            step.seq
        );
    }
    let script = dynamic_target_script(target, &value, step.frame_selector.as_deref(), manual);
    let deadline = Instant::now() + Duration::from_millis(AUTO_WAIT_TIMEOUT_MS);
    loop {
        if run_opts.map(PlaybackRunOptions::cancelled).unwrap_or(false) {
            return Err(KeresError::action_cancelled("the replay"));
        }
        let result = automation.execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script: script.clone(),
            },
        })?;
        if result.status != crate::automation::model::ActionStatus::Completed {
            return Err(KeresError::new(
                "DYNAMIC_TARGET_FAILED",
                crate::errors::ErrorCategory::Automation,
                result
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "could not resolve the watched item".to_string()),
            ));
        }
        let raw = result.data.as_ref().map(evaluate_text).unwrap_or_default();
        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw) {
            if parsed.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
                if let Some(selector) = parsed
                    .get("selector")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|selector| !selector.is_empty())
                {
                    let mut resolved = step.clone();
                    resolved.selector = Some(selector.to_string());
                    resolved.locator = Some(Locator::Css {
                        selector: selector.to_string(),
                    });
                    resolved.dynamic = None;
                    return Ok(resolved);
                }
            }
            if let Some(error) = parsed.get("error").and_then(serde_json::Value::as_str) {
                let retry = matches!(error, "container_not_found" | "target_not_found");
                if !retry {
                    let message = match error {
                        "target_ambiguous" => {
                            "more than one watched item matches; narrow the item selector"
                                .to_string()
                        }
                        "frame_blocked" => {
                            "the watched area is in a frame Keres cannot read".to_string()
                        }
                        "frame_not_found" => {
                            "the watched area frame is not on the page".to_string()
                        }
                        "target_unresolved" => {
                            "the watched item could not be addressed".to_string()
                        }
                        _ => "the watched item could not be found".to_string(),
                    };
                    return Err(KeresError::new(
                        "DYNAMIC_TARGET_FAILED",
                        crate::errors::ErrorCategory::Automation,
                        message,
                    ));
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(KeresError::new(
                "DYNAMIC_TARGET_NOT_FOUND",
                crate::errors::ErrorCategory::Automation,
                if manual {
                    "the watched area has no item to use for a manual run - add one or run from the watch"
                        .to_string()
                } else {
                    "the watched item did not appear before the timeout".to_string()
                },
            ));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn target_for(step: &HumanStep) -> Option<ElementTarget> {
    locator_for(step).map(|locator| wrap_frame_target(step, locator))
}

/// Wraps a main-document locator in an iframe when the picker recorded
/// one. The engines resolve `Frame` targets inside the frame's document
/// (cross-origin safe), so a textarea picked inside an embedded viewer
/// replays against the viewer — never against a same-named element in the
/// top document. Shared by steps and If-condition element reads: a
/// condition that cannot see its element behaves as "not met" and silently
/// skips its branch, so conditions need the same frame awareness.
fn wrap_frame_locator(frame_selector: Option<&str>, locator: Locator) -> ElementTarget {
    match frame_selector.map(str::trim) {
        Some(frame) if !frame.is_empty() => ElementTarget::Frame {
            frame: Locator::Css {
                selector: frame.to_string(),
            },
            locator,
        },
        _ => ElementTarget::Locator { locator },
    }
}

/// Wraps a main-document locator in the step's iframe when the picker
/// recorded one (see [`wrap_frame_locator`]).
fn wrap_frame_target(step: &HumanStep, locator: Locator) -> ElementTarget {
    wrap_frame_locator(step.frame_selector.as_deref(), locator)
}

/// The locator form replay did NOT try first: when a step carries both a
/// structured (semantic) locator and the recorded CSS selector, a miss on
/// one retries the other before snapshot regeneration / AI repair. Either
/// form can go stale independently (redesigned classes break CSS; changed
/// labels break semantic), so a single-shot choice silently fails flows
/// that the other form would have saved.
fn alternate_target_for(step: &HumanStep) -> Option<ElementTarget> {
    let semantic = step.locator.clone();
    let css = step
        .selector
        .clone()
        .filter(|s| !s.is_empty())
        .map(|selector| Locator::Css { selector });
    let wrap = |locator: Locator| wrap_frame_target(step, locator);
    match locator_for(step) {
        // Primary came from the semantic locator — alternate is CSS.
        // Either form keeps the step's iframe wrapper: an alternate that
        // drops it would resolve against the top document and click the
        // wrong element (or nothing) while reporting success.
        Some(Locator::Css { .. }) => semantic.map(wrap),
        // Primary came from CSS (or is some other non-CSS form) — alternate
        // is CSS when the primary was semantic, else the semantic form.
        Some(_) => css.map(wrap),
        None => None,
    }
}

/// Rebuilds an automation operation with a different element target,
/// preserving every other field. Used for the alternate-locator retry so
/// all element kinds (not just click/fill/type/press) benefit.
fn retarget_op(op: AutomationOperation, target: ElementTarget) -> AutomationOperation {
    use AutomationOperation::*;
    match op {
        Click {
            page_id,
            target: _,
            click_count,
        } => Click {
            page_id,
            target,
            click_count,
        },
        DoubleClick { page_id, target: _ } => DoubleClick { page_id, target },
        Fill {
            page_id,
            target: _,
            value,
        } => Fill {
            page_id,
            target,
            value,
        },
        TypeText {
            page_id,
            target: _,
            text,
        } => TypeText {
            page_id,
            target,
            text,
        },
        Press {
            page_id,
            target: _,
            key,
        } => Press {
            page_id,
            target,
            key,
        },
        SelectOption {
            page_id,
            target: _,
            values,
        } => SelectOption {
            page_id,
            target,
            values,
        },
        Check { page_id, target: _ } => Check { page_id, target },
        Uncheck { page_id, target: _ } => Uncheck { page_id, target },
        Hover { page_id, target: _ } => Hover { page_id, target },
        Focus { page_id, target: _ } => Focus { page_id, target },
        Blur { page_id, target: _ } => Blur { page_id, target },
        ScrollIntoView { page_id, target: _ } => ScrollIntoView { page_id, target },
        ScreenshotElement {
            page_id,
            target: _,
            format,
            quality,
        } => ScreenshotElement {
            page_id,
            target,
            format,
            quality,
        },
        GetText { page_id, target: _ } => GetText { page_id, target },
        GetAttribute {
            page_id,
            target: _,
            name,
        } => GetAttribute {
            page_id,
            target,
            name,
        },
        GetProperty {
            page_id,
            target: _,
            name,
        } => GetProperty {
            page_id,
            target,
            name,
        },
        GetHtml { page_id, target: _ } => GetHtml { page_id, target },
        IsVisible { page_id, target: _ } => IsVisible { page_id, target },
        IsEnabled { page_id, target: _ } => IsEnabled { page_id, target },
        IsChecked { page_id, target: _ } => IsChecked { page_id, target },
        IsEditable { page_id, target: _ } => IsEditable { page_id, target },
        SetInputFiles {
            page_id,
            target: _,
            files,
        } => SetInputFiles {
            page_id,
            target,
            files,
        },
        other => other,
    }
}

/// Cap on run restarts (top-level or from an If then-do): prevents an
/// accidental infinite loop when a condition stays met forever.
const MAX_REPLAY_RESTARTS: usize = 50;

/// Closes every tab the run opened (except the initial page), clears tab
/// names, and resets run state so replay restarts from step 1. Shared by the
/// top-level restart step and If then-do restarts — previously then-do
/// restarts silently did nothing because `execute_step` has no restart arm.
#[allow(clippy::too_many_arguments)]
fn perform_restart(
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    page_id: &mut String,
    tab_names: &mut HashMap<String, String>,
    completed: &mut usize,
    restart_count: &mut usize,
) -> Result<(), String> {
    if let Ok(pages) = sessions.list_pages(session_id) {
        for p in pages {
            if p.page_id != initial_page_id {
                let _ = sessions.close_page(session_id, &p.page_id);
            }
        }
    }
    tab_names.clear();
    *page_id = initial_page_id.to_string();
    *completed = 0;
    *restart_count += 1;
    if *restart_count > MAX_REPLAY_RESTARTS {
        return Err("restart step exceeded the replay restart limit".to_string());
    }
    Ok(())
}

/// One if/else-if branch of a Conditions step: the check plus the actions
/// that run when it is the first match. Deserializes from meta.branches
/// (each branch also mirrors into step.condition/thenDo for old readers).
/// Pure data, unit-tested via parse_condition_branches.
#[derive(Debug, Clone, serde::Deserialize)]
struct ConditionBranch {
    condition: super::recording::HumanCondition,
    #[serde(default)]
    actions: Vec<HumanStep>,
}

/// Parses a Conditions step's meta.branches into branches. `None`/empty
/// means "not a multi-branch step" (legacy single-if path); corrupt JSON
/// is an honest error, never a silent fallback. Pure, unit-tested.
fn parse_condition_branches(raw: Option<&String>) -> Result<Vec<ConditionBranch>, String> {
    let raw = raw.map(|s| s.trim().to_string()).unwrap_or_default();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(&raw).map_err(|e| format!("branches are not valid steps: {e}"))
}

/// Probe locator for a wrong-tab scan: frame steps probe the iframe element
/// itself, other steps probe the primary target's inner locator. `None` =
/// nothing scannable (tab opens, waits, variables…).
fn adopt_probe_for(step: &HumanStep) -> Option<Locator> {
    if let Some(frame) = step
        .frame_selector
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(Locator::Css {
            selector: frame.to_string(),
        });
    }
    match target_for(step) {
        Some(ElementTarget::Locator { locator }) => Some(locator),
        Some(ElementTarget::Frame { locator, .. }) => Some(locator),
        _ => None,
    }
}

/// Wrong-tab recovery: the current tab missed with both locator forms, but
/// the target may live on another open tab (a dropped Switch-tabs step, a
/// popup that stole the flow). Probes every other tab briefly; exactly one
/// hit adopts that tab and the step retries there, narrated. Zero or several
/// hits = no adoption; the normal ladder continues. Returns true on adopt.
fn adopt_tab_with_target(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &mut String,
    step: &HumanStep,
    options: &PlaybackRunOptions,
) -> bool {
    let Some(locator) = adopt_probe_for(step) else {
        return false;
    };
    let pages = match sessions.list_pages(session_id) {
        Ok(pages) => pages,
        Err(_) => return false,
    };
    let mut hits: Vec<(String, String)> = Vec::new();
    for other in pages.iter().filter(|p| p.page_id != *page_id).take(8) {
        if options.cancelled() {
            return false;
        }
        let probe = AutomationOperation::WaitForSelector {
            page_id: other.page_id.clone(),
            locator: locator.clone(),
            state: WaitForSelectorState::Attached,
            timeout_ms: Some(1_500),
        };
        match exec_automation(automation, session_id, probe, Some(options)) {
            Ok(res) if res.status == crate::automation::model::ActionStatus::Completed => {
                let label = if other.title.trim().is_empty() {
                    other.url.clone()
                } else {
                    other.title.clone()
                };
                hits.push((other.page_id.clone(), label));
            }
            _ => {}
        }
    }
    if hits.len() != 1 {
        return false;
    }
    let Some((found_id, label)) = hits.pop() else {
        return false;
    };
    *page_id = found_id;
    log::info!(
        "human playback step {} adopted another tab for its target",
        step.seq
    );
    options.emit(
        "healing",
        format!(
            "Step {}: the target isn't on this tab — moved to “{}” where it is.",
            step.seq,
            progress_snippet(&label, 60)
        ),
        Some(step),
        None,
        None,
        Some(true),
    );
    true
}

/// Reports a deterministic recovery on the live log. Shared by the main
/// step path and the adopted-tab retry so both read identically.
fn emit_recovered(
    options: &PlaybackRunOptions,
    index: usize,
    total: usize,
    step: &HumanStep,
    recovery: StepRecovery,
) {
    let how = match recovery {
        StepRecovery::AlternateLocator => "the other locator form",
        StepRecovery::Regenerated => "a regenerated selector",
        StepRecovery::Direct => return,
    };
    options.emit(
        "healing",
        format!("Step {index}/{total}: target moved — recovered with {how}."),
        Some(step),
        Some(index),
        Some(total),
        Some(true),
    );
}

/// Runs one branch's (or Otherwise) actions inside a replay: nested
/// Conditions steps are skipped (one level — chain another Conditions step
/// after for deeper logic), a Restart takes over the whole run immediately.
/// Returns (restart_requested, fatal_error). Pure orchestration over
/// execute_step.
#[allow(clippy::too_many_arguments)]
/// Where a step is running. Placement decides which capabilities are legal:
/// AI can jump only from the top level, and promotion capture only happens
/// for top-level steps. Branch actions remain best-effort for interaction
/// steps; an AI step is required because later actions may consume its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepPlace {
    TopLevel,
    Branch { parent_seq: u32 },
}

impl StepPlace {
    fn is_top_level(self) -> bool {
        matches!(self, StepPlace::TopLevel)
    }
}

/// What a step asks the outer runner to do next. AI can request a jump only
/// at the top level; branch AI rejects the jump inside `run_ai_step`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepEffect {
    Continue,
    Goto(u32),
}

/// Stable dependencies for one replay. Borrowed once so branch and top-level
/// execution share the same AI/services/browser seams instead of growing a
/// second parameter list.
struct ReplayEnv<'a> {
    automation: &'a Arc<AutomationManager>,
    sessions: &'a SessionManager,
    session_id: &'a str,
    initial_page_id: &'a str,
    live: bool,
    storage: Option<&'a crate::storage::StoragePaths>,
    ai: Option<&'a crate::agent::manager::AiProviderManager>,
    composio: Option<&'a ComposioManager>,
    profile_id: &'a str,
    options: &'a PlaybackRunOptions,
}

/// Mutable run state exposed to the AI runner and branch runner. The main loop
/// still owns the locals; it lends them for each call so old behavior and
/// borrow scopes stay unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonOutputShape {
    Any,
    Array,
    Object,
}

struct ReplayState<'a> {
    vars: &'a mut HashMap<String, String>,
    page_id: &'a mut String,
    tab_names: &'a mut HashMap<String, String>,
    completed: &'a mut usize,
    restart_count: &'a mut usize,
    usage: &'a mut UsageLog,
    ai_fixes: &'a mut Vec<AiFixRecord>,
    ai_runs: &'a mut Vec<crate::human::promote::AiRunCapture>,
    run_jobs: &'a RunJobLedger,
    json_contracts: &'a HashMap<String, JsonOutputShape>,
}

/// The one AI execution path for top-level and Conditions branch steps.
/// Prompt handling, provider fallback, output distribution, usage, fixes,
/// audit records and promotion all happen here exactly once.
#[allow(clippy::too_many_arguments)]
fn run_ai_step(
    env: &ReplayEnv<'_>,
    state: &mut ReplayState<'_>,
    step: &HumanStep,
    place: StepPlace,
    flow: Option<&str>,
    goto_targets: Option<&[u32]>,
) -> Result<StepEffect, KeresError> {
    let prompt_raw = step.value.as_deref().unwrap_or("");
    let var_names = step
        .variable
        .as_deref()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_default();
    let json_shape = ai_json_output_shape(step, &var_names, prompt_raw, state.json_contracts);
    let expects_json = json_shape != JsonOutputShape::Any
        || step
            .meta
            .get("outputFormat")
            .is_some_and(|value| value.to_ascii_lowercase().starts_with("json"))
        || looks_like_json_ai_request(prompt_raw)
        || var_names
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .any(|name| state.json_contracts.contains_key(name));
    let clipboard = if clipboard_allowed(env.options) {
        read_clipboard()
    } else {
        None
    };
    let prompt = strip_own_output_tokens(
        &substitute_vars(prompt_raw, state.vars, clipboard.as_deref()),
        &var_names,
    );
    let missing = find_unresolved_placeholders(&prompt, state.vars);
    if !missing.is_empty() {
        let list = missing
            .iter()
            .map(|name| match suggest_placeholder(name, state.vars) {
                Some(similar) => format!("{{{{{name}}}}} (did you mean {{{{{similar}}}}})"),
                None => format!("{{{{{name}}}}}"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        log::warn!(
            "human playback: AI step {} has unresolvable placeholders: {}",
            step.seq,
            list
        );
        return Err(KeresError::invalid_argument(format!(
            "Step {} mentions {list} but no such value exists in this run. If a sheet ID, key, or other input belongs there, set it in an earlier step or paste it into the instruction literally. Placeholders for this step's own answer also have no value while it runs — remove them from the instruction; the answer is stored automatically.",
            step.seq
        )));
    }
    let prompt = match trigger_context_for_ai(state.vars) {
        Some(context) => format!("{prompt}\n\n{context}"),
        None => prompt,
    };
    let prompt = match step
        .meta
        .get("doneWhen")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        Some(done_when) => {
            format!("{prompt}\n\nCompletion condition for this subtask: {done_when}")
        }
        None => prompt,
    };
    let output_contract = if expects_json {
        Some(match json_shape {
            JsonOutputShape::Array => {
                "Return ONLY a valid JSON array value - do not wrap it in an object. No prose or markdown fences."
            }
            JsonOutputShape::Object => {
                "Return ONLY a valid JSON object value. No prose or markdown fences."
            }
            JsonOutputShape::Any => "Return ONLY valid JSON. No prose or markdown fences.",
        })
    } else {
        None
    };

    let Some(manager) = env.ai else {
        return Err(KeresError::invalid_argument(AI_PROVIDER_REQUIRED_MSG));
    };
    let provider_hint = normalize_provider_hint(step.meta.get("provider").cloned());
    let model_hint = normalize_provider_hint(step.meta.get("model").cloned());
    let allow_destructive = step
        .meta
        .get("allowDestructive")
        .is_some_and(|value| value.eq_ignore_ascii_case("true"));
    let attached_files: Vec<String> = step
        .meta
        .get("files")
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();
    let ctx = RecorderAiContext {
        ai: manager,
        composio: env.composio,
        automation: env.live.then_some(env.automation),
        sessions: env.live.then_some(env.sessions),
        session_id: env.live.then_some(env.session_id),
        page_id: env.live.then_some(state.page_id.as_str()),
        storage: env.storage,
        profile_id: Some(env.profile_id),
        jobs: Some(state.run_jobs),
        download_since_ms: crate::runtime::model::now_millis().saturating_sub(2_000),
    };
    let outcome = run_recorder_ai_step(
        &ctx,
        &prompt,
        &var_names,
        state.vars,
        provider_hint,
        model_hint,
        step.seq,
        0.7,
        allow_destructive,
        if place.is_top_level() { flow } else { None },
        &attached_files,
        env.options,
        output_contract,
    );
    state.usage.merge(&outcome.usage);
    if place.is_top_level() {
        state.ai_runs.push(crate::human::promote::AiRunCapture {
            seq: step.seq,
            prompt: step.value.clone().unwrap_or_default(),
            label: step
                .label
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("")
                .to_string(),
            succeeded: outcome.text.is_some()
                && outcome.error.is_none()
                && outcome.goto_seq.is_none(),
            var_names: var_names.clone(),
            actions: outcome.actions.clone(),
            record_kinds: outcome
                .records
                .iter()
                .map(|record| record.kind.clone())
                .collect(),
            goto_seq: outcome.goto_seq,
            answer: outcome.text.clone().unwrap_or_default(),
        });
    }
    state.ai_fixes.extend(outcome.records);
    if let Some(target) = outcome.goto_seq {
        if !place.is_top_level() {
            let parent = match place {
                StepPlace::Branch { parent_seq } => parent_seq,
                StepPlace::TopLevel => 0,
            };
            return Err(KeresError::invalid_argument(format!(
                "AI step {} tried to jump to step {target} from inside condition {parent} — jumps are only allowed for top-level AI steps",
                step.seq
            )));
        }
        // Unknown targets are not jumps: keep the old behavior and use the
        // answer text instead of entering a mysterious step.
        let known = goto_targets
            .map(|targets| targets.contains(&target))
            .unwrap_or(false);
        if known {
            state.ai_fixes.push(AiFixRecord {
                step_seq: step.seq,
                kind: "goto".to_string(),
                detail: format!("jumped to step {target}"),
            });
            return Ok(StepEffect::Goto(target));
        }
        log::warn!(
            "human playback: AI step {} jumped to unknown step {target} — answering as text",
            step.seq
        );
    }
    let Some(final_text) = outcome.text else {
        log::warn!(
            "human playback: AI step {} produced no model result - pausing",
            step.seq
        );
        return Err(KeresError::internal(
            outcome
                .error
                .unwrap_or_else(|| AI_PROVIDER_REQUIRED_MSG.to_string()),
        ));
    };
    let final_text = if expects_json {
        match normalize_ai_json_for_shape(&final_text, json_shape, &var_names) {
            Ok(normalized) => normalized,
            Err(reason) => {
                return Err(KeresError::invalid_argument(format!(
                    "AI step {} expected JSON output: {reason}",
                    step.seq
                )));
            }
        }
    } else if starts_like_json_text(&final_text) {
        normalize_ai_json_text(&final_text).unwrap_or(final_text)
    } else {
        final_text
    };
    let single_var: Vec<&str> = var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if json_shape != JsonOutputShape::Any && single_var.len() == 1 {
        state.vars.insert(single_var[0].to_string(), final_text);
    } else {
        distribute_ai_output(&var_names, &final_text, state.vars);
    }
    Ok(StepEffect::Continue)
}

fn recorder_answer_shape(var_names: &str, output_contract: Option<&str>) -> String {
    match output_contract {
        Some(contract) => {
            let names: Vec<&str> = var_names
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .collect();
            if names.len() <= 1 {
                match names.first() {
                    Some(name) => format!(
                        "Return ONLY the value for variable `{name}` - do not wrap it in an object. {contract}"
                    ),
                    None => format!(
                        "Return ONLY the requested answer value - no wrapper object. {contract}"
                    ),
                }
            } else {
                format!(
                    "Variables requested ({var_names}): return a JSON object mapping each exact name to its value. {contract}"
                )
            }
        }
        None => {
            if var_names.trim().is_empty() {
                "Return a JSON object mapping answer names to values (e.g. {\"username\": \"...\", \"password\": \"...\"}) - every key you return becomes a saved value later steps can use. Otherwise return just the value.".to_string()
            } else {
                format!("Variables requested ({var_names}): return JSON like {{\"var1\":\"value1\"}} for several, or just the value for one.")
            }
        }
    }
}

/// Expected shape of one AI step's JSON output. `Any` keeps the old
/// normalize-but-do-not-reshape behavior for callers that never specified a
/// shape.
fn ai_json_output_shape(
    step: &HumanStep,
    var_names: &str,
    prompt_raw: &str,
    contracts: &HashMap<String, JsonOutputShape>,
) -> JsonOutputShape {
    if let Some(shape) = step.meta.get("outputShape") {
        match shape.trim().to_ascii_lowercase().as_str() {
            "array" | "json-array" | "jsonarray" | "list" => return JsonOutputShape::Array,
            "object" | "json-object" | "jsonobject" | "map" => return JsonOutputShape::Object,
            _ => {}
        }
    }
    if let Some(format) = step.meta.get("outputFormat") {
        match format.trim().to_ascii_lowercase().as_str() {
            "json-array" | "jsonarray" | "array" | "json-list" => {
                return JsonOutputShape::Array;
            }
            "json-object" | "jsonobject" | "object" => return JsonOutputShape::Object,
            _ => {}
        }
    }
    if prompt_requests_json_array(prompt_raw) {
        return JsonOutputShape::Array;
    }
    if prompt_requests_json_object(prompt_raw) {
        return JsonOutputShape::Object;
    }
    for name in var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        if let Some(shape) = contracts.get(name) {
            if *shape != JsonOutputShape::Any {
                return *shape;
            }
        }
    }
    JsonOutputShape::Any
}

/// AI variables consumed by Script `parse_json(...)` calls, mapped to the
/// shape the consuming script needs. Array detection traces
/// `let batch = parse_json(var)` aliases used in `for ... in batch`.
fn parse_json_contracts(steps: &[HumanStep]) -> HashMap<String, JsonOutputShape> {
    let mut contracts = HashMap::new();
    for step in steps {
        let Some(source) = step.script.as_ref().map(|spec| spec.source.as_str()) else {
            continue;
        };
        let iterables = for_loop_iterables(source);
        let mut offset = 0usize;
        while let Some(relative) = source[offset..].find("parse_json(") {
            let index = offset + relative;
            let after = source[index + "parse_json(".len()..].trim_start();
            let after = after
                .strip_prefix('"')
                .or_else(|| after.strip_prefix('\''))
                .unwrap_or(after);
            let ident: String = after
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            if !ident.is_empty() {
                let before = &source[..index];
                let expects_array = parse_json_directly_iterated(before)
                    || assignment_alias_before(before)
                        .is_some_and(|alias| iterables.contains(&alias));
                let shape = if expects_array {
                    JsonOutputShape::Array
                } else {
                    JsonOutputShape::Any
                };
                match contracts.entry(ident) {
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(shape);
                    }
                    std::collections::hash_map::Entry::Occupied(mut entry) => {
                        if shape == JsonOutputShape::Array {
                            entry.insert(JsonOutputShape::Array);
                        }
                    }
                }
            }
            offset = index + "parse_json(".len();
        }
    }
    contracts
}

fn for_loop_iterables(source: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut offset = 0usize;
    while let Some(relative) = source[offset..].find("for ") {
        let index = offset + relative;
        let after = source[index + 4..].trim_start();
        let iter_name: String = after
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .collect();
        if !iter_name.is_empty() {
            let after_name = after[iter_name.len()..].trim_start();
            if let Some(rest) = after_name.strip_prefix("in") {
                let first = rest.chars().next();
                if first.is_some_and(char::is_whitespace) {
                    let iterable_text = rest.trim_start();
                    if !iterable_text.starts_with('[') && !iterable_text.starts_with('(') {
                        let iterable: String = iterable_text
                            .chars()
                            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                            .collect();
                        if !iterable.is_empty() {
                            out.insert(iterable);
                        }
                    }
                }
            }
        }
        offset = index + 4;
    }
    out
}

fn assignment_alias_before(before: &str) -> Option<String> {
    let lhs = before.trim_end().strip_suffix('=')?.trim_end();
    let name: String = lhs
        .chars()
        .rev()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if name.is_empty() {
        return None;
    }
    let prefix = &lhs[..lhs.len().saturating_sub(name.len())];
    let token = prefix
        .trim_end()
        .rsplit(|ch: char| ch.is_whitespace() || ch == ';' || ch == '{')
        .next()
        .unwrap_or("");
    (token == "let").then_some(name)
}

fn parse_json_directly_iterated(before: &str) -> bool {
    let trimmed = before.trim_end();
    let Some(without_in) = trimmed.strip_suffix("in") else {
        return false;
    };
    if !without_in.chars().last().is_some_and(char::is_whitespace) {
        return false;
    }
    let prior = without_in.trim_end();
    prior.rfind("for ").is_some_and(|position| {
        let tail = &prior[position + 4..];
        !tail.contains(';') && !tail.contains('{')
    })
}

fn prompt_requests_json_array(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    lower.contains("json array")
        || lower.contains("json-array")
        || lower.contains("json list")
        || lower.contains("array of objects")
        || lower.contains("array of json")
        || lower.contains("array string")
        || (lower.contains("return") && lower.contains("as an array"))
}

fn prompt_requests_json_object(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    !prompt_requests_json_array(prompt)
        && (lower.contains("json object") || lower.contains("json-object"))
}

fn looks_like_json_ai_request(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    lower.contains("json")
        && ["return", "array", "object", "format", "output"]
            .iter()
            .any(|word| lower.contains(word))
}

fn starts_like_json_text(text: &str) -> bool {
    let trimmed = text.trim_start().trim_start_matches('\u{feff}');
    trimmed.starts_with('{') || trimmed.starts_with('[') || trimmed.starts_with("```")
}

fn extract_ai_json_value(raw: &str) -> Result<serde_json::Value, String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return Ok(value);
    }
    let unfenced = strip_markdown_json_fence(trimmed);
    let candidate = unfenced.trim();
    if candidate != trimmed {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(candidate) {
            return Ok(value);
        }
    }
    let Some(start) = candidate
        .char_indices()
        .find_map(|(index, ch)| (ch == '{' || ch == '[').then_some(index))
    else {
        return Err("no JSON object or array found".to_string());
    };
    let slice = &candidate[start..];
    let mut stream = serde_json::Deserializer::from_str(slice).into_iter::<serde_json::Value>();
    match stream.next() {
        Some(Ok(value)) => {
            let consumed = stream.byte_offset();
            let rest = slice[consumed..].trim().trim_start_matches("```").trim();
            if serde_json::from_str::<serde_json::Value>(rest).is_ok() {
                return Err("multiple JSON values found in model output".to_string());
            }
            Ok(value)
        }
        Some(Err(err)) => Err(format!("not valid JSON: {err}")),
        None => Err("no JSON value found".to_string()),
    }
}

fn json_value_kind(value: &serde_json::Value) -> &'static str {
    match value {
        serde_json::Value::Null => "null",
        serde_json::Value::Bool(_) => "a boolean",
        serde_json::Value::Number(_) => "a number",
        serde_json::Value::String(_) => "a string",
        serde_json::Value::Array(_) => "an array",
        serde_json::Value::Object(_) => "an object",
    }
}

const MAX_AI_JSON_WRAPPER_DEPTH: usize = 6;

fn json_string_contains_json(text: &str) -> bool {
    let trimmed = text.trim().trim_start_matches('\u{feff}');
    trimmed.starts_with('{') || trimmed.starts_with('[') || trimmed.starts_with("```")
}

fn shape_error(shape: JsonOutputShape, returned: &str) -> String {
    match shape {
        JsonOutputShape::Array => format!("expected a JSON array, model returned {returned}"),
        JsonOutputShape::Object => format!("expected a JSON object, model returned {returned}"),
        JsonOutputShape::Any => "expected valid JSON".to_string(),
    }
}

fn coerce_output_value(
    value: serde_json::Value,
    shape: JsonOutputShape,
    var_names: &[&str],
    depth: usize,
) -> Result<serde_json::Value, String> {
    if depth > MAX_AI_JSON_WRAPPER_DEPTH {
        return Err("JSON output nested too deeply to unwrap safely".to_string());
    }
    match value {
        serde_json::Value::String(text) => {
            if json_string_contains_json(&text) {
                if let Ok(inner) = extract_ai_json_value(&text) {
                    return coerce_output_value(inner, shape, var_names, depth + 1);
                }
            }
            if shape == JsonOutputShape::Any {
                Ok(serde_json::Value::String(text))
            } else {
                Err(shape_error(shape, "a string without JSON data"))
            }
        }
        serde_json::Value::Object(map) => {
            if var_names.len() == 1 {
                let key = var_names[0];
                let found = map.get(key).cloned().or_else(|| {
                    map.iter()
                        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(key))
                        .map(|(_, entry)| entry.clone())
                });
                if let Some(inner) = found {
                    return coerce_output_value(inner, shape, &[], depth + 1);
                }
            }
            match shape {
                JsonOutputShape::Any => Ok(serde_json::Value::Object(map)),
                JsonOutputShape::Object => Ok(serde_json::Value::Object(map)),
                JsonOutputShape::Array => {
                    const KNOWN_ARRAY_KEYS: [&str; 12] = [
                        "candidates",
                        "records",
                        "results",
                        "items",
                        "rows",
                        "leads",
                        "agencies",
                        "businesses",
                        "data",
                        "list",
                        "output",
                        "outputs",
                    ];
                    let known_keys: Vec<String> = KNOWN_ARRAY_KEYS
                        .iter()
                        .filter(|key| map.contains_key(**key))
                        .map(|key| (*key).to_string())
                        .collect();
                    if known_keys.len() == 1 {
                        let inner = map
                            .get(&known_keys[0])
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        return coerce_output_value(inner, shape, &[], depth + 1);
                    }
                    if known_keys.len() > 1 {
                        return Err(format!(
                            "expected one JSON array, model returned multiple array fields: {}",
                            known_keys.join(", ")
                        ));
                    }
                    let array_keys: Vec<String> = map
                        .iter()
                        .filter(|(_, entry)| entry.is_array())
                        .map(|(key, _)| key.clone())
                        .collect();
                    if array_keys.len() == 1 {
                        let inner = map
                            .get(&array_keys[0])
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        return coerce_output_value(inner, shape, &[], depth + 1);
                    }
                    if map.len() == 1 {
                        let inner = map
                            .values()
                            .next()
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        return coerce_output_value(inner, shape, &[], depth + 1);
                    }
                    if array_keys.is_empty() {
                        let keys: Vec<&str> = map.keys().map(String::as_str).take(8).collect();
                        return Err(format!(
                            "expected a JSON array, model returned an object with keys: {}",
                            if keys.is_empty() {
                                "(none)".to_string()
                            } else {
                                keys.join(", ")
                            }
                        ));
                    }
                    Err(format!(
                        "expected one JSON array, model returned multiple array fields: {}",
                        array_keys.join(", ")
                    ))
                }
            }
        }
        serde_json::Value::Array(items) => match shape {
            JsonOutputShape::Array | JsonOutputShape::Any => Ok(serde_json::Value::Array(items)),
            JsonOutputShape::Object => Err(shape_error(shape, "an array")),
        },
        other => {
            if shape == JsonOutputShape::Any {
                Ok(other)
            } else {
                Err(shape_error(shape, json_value_kind(&other)))
            }
        }
    }
}

/// Returns one canonical JSON value from model text. Accepts raw JSON, fenced
/// JSON, leading prose before a JSON object/array, and trailing prose/fences;
/// rejects a second JSON value so ambiguous multi-answer output is not silently
/// truncated.
pub(crate) fn normalize_ai_json_text(raw: &str) -> Result<String, String> {
    let value = extract_ai_json_value(raw)?;
    serde_json::to_string(&value).map_err(|err| err.to_string())
}

fn normalize_ai_json_for_shape(
    raw: &str,
    shape: JsonOutputShape,
    var_names: &str,
) -> Result<String, String> {
    let requested: Vec<&str> = var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    let value = extract_ai_json_value(raw)?;
    let value = coerce_output_value(value, shape, &requested, 0)?;
    serde_json::to_string(&value).map_err(|err| err.to_string())
}

fn strip_markdown_json_fence(text: &str) -> String {
    let Some(fence_start) = text.find("```") else {
        return text.to_string();
    };
    let after_open = &text[fence_start + 3..];
    let body_start = after_open
        .find('\n')
        .map(|newline| newline + 1)
        .unwrap_or(after_open.len());
    let body = &after_open[body_start..];
    match body.rfind("```") {
        Some(close) => body[..close].trim().to_string(),
        None => body.trim().to_string(),
    }
}

/// Stores a Script step output. Multiple comma-separated names expect a JSON
/// object map; a single name keeps the raw output string (including JSON).
fn distribute_script_output(
    var_names: &str,
    output: &str,
    vars: &mut HashMap<String, String>,
) -> Result<(), KeresError> {
    let names: Vec<&str> = var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();
    if names.len() > 1 {
        if let Ok(serde_json::Value::Object(map)) =
            serde_json::from_str::<serde_json::Value>(output.trim())
        {
            for (key, value) in map {
                if names.contains(&key.as_str()) {
                    vars.insert(key, json_scalar_string(&value));
                }
            }
            return Ok(());
        }
        return Err(KeresError::invalid_argument(format!(
            "script step declares multiple outputs ({var_names}) but did not return a JSON object"
        )));
    }
    vars.insert(var_names.trim().to_string(), output.to_string());
    Ok(())
}

fn run_branch_actions(
    env: &ReplayEnv<'_>,
    state: &mut ReplayState<'_>,
    step_seq: u32,
    actions: &[HumanStep],
) -> (bool, Option<String>) {
    // One header so the branch-local "Step 1/2/3" lines below read as
    // sub-steps of the parent instead of a restarted run.
    if !actions.is_empty() {
        env.options.emit(
            "healing",
            format!(
                "Step {step_seq}: running {} follow-up action(s) — numbered lines below are its sub-steps.",
                actions.len()
            ),
            None,
            None,
            None,
            None,
        );
    }
    for sub in actions {
        // Skip nested conditions to avoid recursion; chain another
        // Conditions step after this one for deeper logic. Said out loud
        // instead of silently dropping the step.
        if sub.kind == HumanStepKind::If {
            log::warn!(
                "human conditions branch step {} is a nested conditions block — skipped (chain another Conditions step after for deeper logic)",
                sub.seq
            );
            continue;
        }
        if let Some(authority) = env.options.authority.as_ref() {
            if let Err(message) = authority.check_step(sub, true) {
                return (true, Some(format!("workflow authority: {message}")));
            }
        }
        // Tab actions run through the session-aware helpers — the same code
        // as top-level steps — so opening/switching/closing tabs inside a
        // branch really happens (they used to silently no-op here).
        if sub.kind == HumanStepKind::TabOpen {
            if let Err(e) = open_replay_tab(
                env.automation,
                env.sessions,
                env.session_id,
                state.page_id,
                state.tab_names,
                state.vars,
                sub,
                Some(env.options),
            ) {
                return (true, Some(e.message));
            }
            continue;
        }
        if sub.kind == HumanStepKind::TabSwitch {
            switch_replay_tab(
                env.sessions,
                env.session_id,
                state.page_id,
                state.tab_names,
                state.vars,
                sub,
            );
            continue;
        }
        if sub.kind == HumanStepKind::TabClose {
            close_replay_tab(
                env.sessions,
                env.session_id,
                state.page_id,
                state.tab_names,
                state.vars,
                sub,
            );
            continue;
        }
        // A restart resets the whole run (see perform_restart): it takes
        // over immediately — later actions belong to the abandoned pass.
        if sub.kind == HumanStepKind::Restart {
            match perform_restart(
                env.sessions,
                env.session_id,
                env.initial_page_id,
                state.page_id,
                state.tab_names,
                state.completed,
                state.restart_count,
            ) {
                Ok(()) => {
                    log::info!(
                        "human playback: branch restart at step {} — replaying from step 1",
                        step_seq
                    );
                }
                Err(message) => {
                    return (true, Some(message));
                }
            }
            return (true, None);
        }
        // A stop requested mid-branch ends the branch loudly: the result
        // maps ACTION_CANCELLED so the run stops as cancelled, not failed.
        if env.options.cancelled() {
            return (false, Some(REPLAY_STOPPED_MSG.to_string()));
        }
        // AI is a first-class branch action: one shared runner, no duplicate
        // prompt/provider/output logic. It produces values, so a failure
        // stops the parent condition instead of silently carrying on.
        if sub.kind == HumanStepKind::Ai {
            match run_ai_step(
                env,
                state,
                sub,
                StepPlace::Branch {
                    parent_seq: step_seq,
                },
                None,
                None,
            ) {
                Ok(StepEffect::Continue) => continue,
                Ok(StepEffect::Goto(target)) => {
                    return (
                        false,
                        Some(format!(
                            "AI step {} jumped to step {target} from inside a condition — jumps are only allowed for top-level AI steps",
                            sub.seq
                        )),
                    );
                }
                Err(error) => return (false, Some(error.message)),
            }
        }
        let outcome = execute_step(
            env.automation,
            env.sessions,
            env.session_id,
            state.page_id,
            sub,
            state.vars,
            env.storage,
            Some(env.options),
            &mut Vec::new(),
        );
        let mut err = match outcome {
            Ok(_) => continue,
            Err(e) => e,
        };
        if err.code == "ACTION_CANCELLED" {
            return (false, Some(REPLAY_STOPPED_MSG.to_string()));
        }
        // Same wrong-tab recovery as top-level steps: the branch may run on
        // a stale tab while its target sits elsewhere.
        if is_missing_target_error(err.code, err.message.as_str())
            && adopt_tab_with_target(
                env.automation,
                env.sessions,
                env.session_id,
                state.page_id,
                sub,
                env.options,
            )
        {
            match execute_step(
                env.automation,
                env.sessions,
                env.session_id,
                state.page_id,
                sub,
                state.vars,
                env.storage,
                Some(env.options),
                &mut Vec::new(),
            ) {
                Ok(_) => continue,
                Err(e2) => {
                    if e2.code == "ACTION_CANCELLED" {
                        return (false, Some(REPLAY_STOPPED_MSG.to_string()));
                    }
                    err = e2;
                }
            }
        }
        log::warn!(
            "human conditions branch step {} failed: {}",
            sub.seq,
            err.message
        );
        // Branch actions stay best-effort, but never silent: the log names
        // the sub-step that didn't stick so a doomed run reads honestly.
        env.options.emit(
            "healing",
            format!(
                "Step {step_seq} follow-up: “{}” didn't stick ({}) — carrying on.",
                describe_step_for_user(sub),
                progress_snippet(&err.message, 120)
            ),
            Some(sub),
            None,
            None,
            Some(false),
        );
    }
    (false, None)
}

/// Opens a new tab for a TabOpen step — top-level or inside a Conditions
/// branch: creates the page, registers its name, navigates, brings it
/// forward. Fails honestly when the session cannot create a page (never a
/// silent no-op: branch actions previously dropped tab steps entirely).
/// Pure orchestration over sessions/automation.
fn open_replay_tab(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &mut String,
    tab_names: &mut HashMap<String, String>,
    vars: &HashMap<String, String>,
    step: &HumanStep,
    run_opts: Option<&PlaybackRunOptions>,
) -> Result<(), KeresError> {
    let clipboard = clipboard_for(run_opts);
    let url = step
        .url
        .as_ref()
        .map(|u| substitute_vars(u, vars, clipboard.as_deref()))
        .unwrap_or_else(|| "about:blank".to_string());
    let new_page = sessions.create_page(session_id)?;
    *page_id = new_page.page_id.clone();
    // Register the tab's name so later TabSwitch/TabClose can resolve exactly.
    if let Some(tag) = step
        .meta
        .get("tag")
        .or(step.value.as_ref())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        tab_names.insert(tag.to_string(), page_id.clone());
    }
    if url != "about:blank" && !url.is_empty() {
        // Brief settle so the new BiDi browsing context is ready — Gecko needs it.
        std::thread::sleep(std::time::Duration::from_millis(350));
        let op = AutomationOperation::Navigate {
            page_id: page_id.clone(),
            url,
            wait_until: Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
        };
        match automation.execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op,
        }) {
            Ok(res) if res.status != crate::automation::model::ActionStatus::Completed => {
                let code = res
                    .error
                    .as_ref()
                    .map(|e| e.code.as_str())
                    .unwrap_or("")
                    .to_string();
                if code == "ENGINE_BIDI_RESPONSE_TIMEOUT" || code == "ENGINE_CDP_RESPONSE_TIMEOUT" {
                    log::info!("human playback TabOpen navigate soft-timeout — continuing");
                } else {
                    log::warn!(
                        "human playback TabOpen navigate result {}: {:?}",
                        code,
                        res.error.map(|e| e.message.clone()).unwrap_or_default()
                    );
                }
            }
            Err(e)
                if e.code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                    || e.code == "ENGINE_CDP_RESPONSE_TIMEOUT" =>
            {
                log::info!(
                    "human playback TabOpen navigate timeout — continuing: {}",
                    e.message
                );
            }
            Err(e) => log::warn!("human playback TabOpen navigate failed: {}", e.message),
            _ => {}
        }
    }
    // New tabs open in the background (foreground creation
    // hangs some Gecko-family builds). Bring the tab the
    // workflow will now work in to the front so replay is
    // visible in the browser; best-effort, never fails the step.
    // Camoufox never answers activate (headed or headless —
    // proven live), so skip it there instead of burning the
    // 60 s response timeout on every new tab.
    let camoufox = sessions
        .automation_context(session_id)
        .map(|ctx| matches!(ctx.engine, crate::runtime::model::Engine::Camoufox))
        .unwrap_or(false);
    if !camoufox {
        if let Err(e) = sessions.activate_page(session_id, page_id) {
            log::info!(
                "human playback TabOpen activate best-effort failed: {}",
                e.message
            );
        }
    }
    Ok(())
}

/// Switches the replay to a named tab for a TabSwitch step — top-level or
/// inside a Conditions branch. Best-effort like the top-level arm: an
/// unresolvable name leaves the current page (never fails the run).
///
/// When the hint doesn't resolve immediately, the tab is awaited briefly:
/// flows routinely open the tab a beat after the click that spawns it (and
/// challenge popups open tabs the run never tracked), so resolving once and
/// giving up strands every later step on the wrong page. The wait is bounded
/// (10 s) and silent when the tab never appears.
fn switch_replay_tab(
    sessions: &SessionManager,
    session_id: &str,
    page_id: &mut String,
    tab_names: &HashMap<String, String>,
    vars: &HashMap<String, String>,
    step: &HumanStep,
) {
    let hint_opt = step
        .value
        .as_ref()
        .or(step.url.as_ref())
        .or_else(|| step.meta.get("target"))
        .or_else(|| step.meta.get("tag"));
    let Some(hint) = hint_opt else {
        return;
    };
    // Fast path: the tab is already there.
    if let Ok(pages) = sessions.list_pages(session_id) {
        if let Some(pid) = resolve_tab_page(tab_names, &step.meta, hint, vars, &pages) {
            *page_id = pid;
            return;
        }
    }
    // Slow path: poll briefly for a tab that is still opening. Runs on the
    // replay worker (never the UI thread), one light listing per 500 ms.
    let start = Instant::now();
    let budget = Duration::from_secs(10);
    while start.elapsed() < budget {
        std::thread::sleep(Duration::from_millis(500));
        let Ok(pages) = sessions.list_pages(session_id) else {
            break;
        };
        if let Some(pid) = resolve_tab_page(tab_names, &step.meta, hint, vars, &pages) {
            log::info!(
                "human playback: switch tab resolved '{hint}' after {:?}",
                start.elapsed()
            );
            *page_id = pid;
            return;
        }
    }
    log::info!("human playback: switch tab found no tab for '{hint}' — staying put");
}

/// Closes the named tab for a TabClose step — top-level or inside a
/// Conditions branch — and repairs the registry/current page exactly like
/// the top-level arm. Best-effort, never fails the run.
fn close_replay_tab(
    sessions: &SessionManager,
    session_id: &str,
    page_id: &mut String,
    tab_names: &mut HashMap<String, String>,
    vars: &HashMap<String, String>,
    step: &HumanStep,
) {
    let hint_opt = step
        .value
        .as_ref()
        .or(step.url.as_ref())
        .or_else(|| step.meta.get("target"))
        .or_else(|| step.meta.get("tag"));
    let close_id = if let (Ok(pages), Some(hint)) = (sessions.list_pages(session_id), hint_opt) {
        resolve_tab_page(tab_names, &step.meta, hint, vars, &pages)
            .unwrap_or_else(|| page_id.clone())
    } else {
        page_id.clone()
    };
    let _ = sessions.close_page(session_id, &close_id);
    // Forget the name mapping if it pointed at the closed page.
    tab_names.retain(|_, pid| *pid != close_id);
    if let Ok(pages) = sessions.list_pages(session_id) {
        // if we closed the active page, switch to first remaining
        if pages.iter().any(|p| p.page_id == *page_id) {
            // still valid
        } else if let Some(first) = pages.first() {
            *page_id = first.page_id.clone();
        }
    }
}

/// True when an operation resolves a page element and so benefits from an
/// auto-wait before execution. Read-only probes (extract, clipboard copy) are
/// excluded — the subsequent step handles their own result.
fn op_needs_target(op: &AutomationOperation) -> bool {
    matches!(
        op,
        AutomationOperation::Click { .. }
            | AutomationOperation::DoubleClick { .. }
            | AutomationOperation::Fill { .. }
            | AutomationOperation::TypeText { .. }
            | AutomationOperation::Press { .. }
            | AutomationOperation::SelectOption { .. }
            | AutomationOperation::Check { .. }
            | AutomationOperation::Uncheck { .. }
            | AutomationOperation::Hover { .. }
            | AutomationOperation::Focus { .. }
            | AutomationOperation::Blur { .. }
            | AutomationOperation::ScrollIntoView { .. }
            | AutomationOperation::SetInputFiles { .. }
            | AutomationOperation::GetText { .. }
            | AutomationOperation::GetAttribute { .. }
            | AutomationOperation::GetProperty { .. }
            | AutomationOperation::GetHtml { .. }
            | AutomationOperation::IsVisible { .. }
            | AutomationOperation::IsEnabled { .. }
            | AutomationOperation::IsChecked { .. }
            | AutomationOperation::IsEditable { .. }
    )
}

/// Resolve which page a TabSwitch / TabClose targets. Priority:
/// 1. exact tab name → the page registered by a TabOpen step;
/// 2. exact URL recorded when the tab was picked (ignoring query strings);
/// 3. substring match on URL/title/pageId.
///
/// Never returns an arbitrary page - callers decide the fallback.
fn resolve_tab_page(
    tab_names: &HashMap<String, String>,
    meta: &std::collections::BTreeMap<String, String>,
    hint: &str,
    vars: &HashMap<String, String>,
    pages: &[crate::session::model::PageModel],
) -> Option<String> {
    let hint = substitute_vars(hint, vars, None);
    let hint_low = hint.to_lowercase();
    if let Some(pid) = tab_names.get(hint.as_str()) {
        if pages.iter().any(|p| p.page_id == *pid) {
            return Some(pid.clone());
        }
    }
    if let Some(turl) = meta.get("targetUrl") {
        let turl = substitute_vars(turl, vars, None);
        let turl_base = turl.split('?').next().unwrap_or(&turl);
        if let Some(p) = pages
            .iter()
            .find(|p| p.url == turl || p.url.split('?').next().unwrap_or(&p.url) == turl_base)
        {
            return Some(p.page_id.clone());
        }
    }
    pages
        .iter()
        .find(|p| {
            p.url.to_lowercase().contains(&hint_low)
                || p.title.to_lowercase().contains(&hint_low)
                || p.page_id.to_lowercase().contains(&hint_low)
        })
        .map(|p| p.page_id.clone())
}

pub(crate) fn eval_condition(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    cond: &super::recording::HumanCondition,
    vars: &HashMap<String, String>,
    run_opts: Option<&PlaybackRunOptions>,
) -> Result<bool, KeresError> {
    let expected = substitute_vars(&cond.expected, vars, None);
    let left_value: Option<String> = match cond.source {
        ConditionSource::Constant => Some(cond.expected.clone()),
        ConditionSource::Variable => {
            let var_name = cond.selector.as_deref().unwrap_or(&cond.expected);
            let var_name = var_name
                .trim_matches(|c| c == '{' || c == '}' || c == ' ')
                .to_string();
            Some(vars.get(&var_name).cloned().unwrap_or_default())
        }
        ConditionSource::Clipboard => {
            if run_opts.map(clipboard_allowed).unwrap_or(true) {
                Some(read_clipboard().unwrap_or_default())
            } else {
                Some(String::new())
            }
        }
        ConditionSource::PageUrl => {
            let pages = sessions.list_pages(session_id)?;
            let url = pages
                .iter()
                .find(|p| p.page_id == page_id)
                .map(|p| p.url.clone())
                .unwrap_or_default();
            Some(url)
        }
        ConditionSource::PageTitle => {
            let pages = sessions.list_pages(session_id)?;
            let title = pages
                .iter()
                .find(|p| p.page_id == page_id)
                .map(|p| p.title.clone())
                .unwrap_or_default();
            Some(title)
        }
        ConditionSource::Element => {
            let primary = cond.locator.clone().or_else(|| {
                cond.selector.as_ref().map(|s| Locator::Css {
                    selector: s.clone(),
                })
            });
            // Retry the untried locator form before giving up: a condition
            // that can never see its element behaves as "not met" and
            // silently skips the then-do branch.
            let alternate = match &primary {
                Some(Locator::Css { .. }) => cond.locator.clone(),
                Some(_) => cond.selector.as_ref().map(|s| Locator::Css {
                    selector: s.clone(),
                }),
                None => None,
            };
            let attr = cond.attribute.as_deref().unwrap_or("text");
            let mut text_value: Option<String> = None;
            // The alternate form is a second opinion on a MISS, not a second
            // helping of failure: transport/session errors stop here instead
            // of doubling every poll iteration's cost (a Conditions step
            // polls this per branch until its timeout).
            let mut first = true;
            for locator in [primary, alternate].into_iter().flatten() {
                let target = wrap_frame_locator(cond.frame_selector.as_deref(), locator);
                let op = match attr {
                    "value" => AutomationOperation::GetProperty {
                        page_id: page_id.to_string(),
                        target: target.clone(),
                        name: "value".to_string(),
                    },
                    "text" => AutomationOperation::GetText {
                        page_id: page_id.to_string(),
                        target,
                    },
                    other => AutomationOperation::GetAttribute {
                        page_id: page_id.to_string(),
                        target,
                        name: other.to_string(),
                    },
                };
                match exec_automation(automation, session_id, op, run_opts) {
                    Ok(res) if res.status == crate::automation::model::ActionStatus::Completed => {
                        let data = res.data.unwrap_or(serde_json::Value::Null);
                        let text = data
                            .as_str()
                            .map(|s| s.to_string())
                            .or_else(|| {
                                data.get("value")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            })
                            .or_else(|| {
                                data.get("text")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string())
                            })
                            .unwrap_or_else(|| data.to_string());
                        text_value = Some(text);
                        break;
                    }
                    Ok(res) => {
                        let (code, message) = res
                            .error
                            .as_ref()
                            .map(|dto| (dto.code.as_str(), dto.message.as_str()))
                            .unwrap_or(("", ""));
                        if first && !is_missing_target_error(code, message) {
                            break;
                        }
                    }
                    Err(e) => {
                        if first && !is_missing_target_error(e.code, e.message.as_str()) {
                            break;
                        }
                    }
                }
                first = false;
            }
            text_value
        }
    };

    let left = left_value.unwrap_or_default();
    let ok = match cond.operator {
        ConditionOperator::Contains => left.contains(&expected),
        ConditionOperator::NotContains => !left.contains(&expected),
        ConditionOperator::Equals => left == expected,
        ConditionOperator::NotEquals => left != expected,
        ConditionOperator::Exists => !left.trim().is_empty(),
        ConditionOperator::NotExists => left.trim().is_empty(),
        ConditionOperator::Visible => !left.trim().is_empty(),
        ConditionOperator::Hidden => left.trim().is_empty(),
    };
    Ok(ok)
}

/// OS clipboard read, shared by replay and the recorder's live mirroring
/// (copy/paste steps act on the page the moment they are added, not only
/// at replay). Clipboard content is caller-managed: never logged, never
/// stored — it routinely holds passwords and tokens (AGENTS.md §22).
pub(crate) fn read_clipboard() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
}

fn clipboard_allowed(options: &PlaybackRunOptions) -> bool {
    options
        .authority
        .as_ref()
        .map(|authority| authority.allow_clipboard)
        .unwrap_or(true)
}

fn clipboard_for(options: Option<&PlaybackRunOptions>) -> Option<String> {
    if options.map(clipboard_allowed).unwrap_or(true) {
        read_clipboard()
    } else {
        None
    }
}

/// OS clipboard write, shared by replay and the recorder's live mirroring.
/// Same sensitivity contract as [`read_clipboard`].
pub(crate) fn write_clipboard(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .map_err(|e| e.to_string())?
        .set_text(text.to_string())
        .map_err(|e| e.to_string())
}

/// Cap for the inbuilt post-navigation settle during replay. Mirrors the AI
/// path (10s): long enough for SPA mounts and slow assets, short enough to
/// never stall a run. Already-settled pages resolve at once.
const REPLAY_SETTLE_TIMEOUT_MS: u64 = 10_000;

/// Navigation-class ops settle the page after success during replay.
/// Pure, unit-tested.
fn op_triggers_replay_settle(op: &AutomationOperation) -> bool {
    matches!(
        op,
        AutomationOperation::Navigate { .. }
            | AutomationOperation::Reload { .. }
            | AutomationOperation::Back { .. }
            | AutomationOperation::Forward { .. }
    )
}

/// Best-effort wait-for-load after a navigation step (the inbuilt explicit
/// wait). Navigate only waits for DomContentLoaded and element auto-wait
/// covers targeted steps — but targetless steps (page extracts, reads,
/// conditions, screenshots) and SPA mounts would otherwise race the load.
/// Failures and timeouts are ignored (logged): the step itself succeeded,
/// and the next step's auto-wait still applies. Never fails a run.
fn settle_replay_page(automation: &AutomationManager, session_id: &str, op: &AutomationOperation) {
    let page_id = match op {
        AutomationOperation::Navigate { page_id, .. }
        | AutomationOperation::Reload { page_id }
        | AutomationOperation::Back { page_id }
        | AutomationOperation::Forward { page_id } => page_id.clone(),
        _ => return,
    };
    let wait = AutomationOperation::WaitForLoadState {
        page_id,
        state: crate::automation::model::LoadState::Load,
        timeout_ms: Some(REPLAY_SETTLE_TIMEOUT_MS),
    };
    if let Err(error) = automation.execute(crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: wait,
    }) {
        log::info!(
            "human playback: post-navigation settle did not complete: {}",
            error.message
        );
    }
}

/// How an [`execute_step`] call reached success. Surfaced so the replay
/// loop can narrate self-healing in the run log instead of staying silent
/// about it — a run that recovered looks identical to a clean pass
/// otherwise, and users can't tell healing works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepRecovery {
    Direct,
    AlternateLocator,
    Regenerated,
}

#[allow(clippy::too_many_arguments)]
pub fn execute_step(
    automation: &Arc<AutomationManager>,
    _sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
    vars: &mut HashMap<String, String>,
    storage: Option<&crate::storage::StoragePaths>,
    run_opts: Option<&PlaybackRunOptions>,
    // Sub-flow call stack (recording ids, outermost first). Top-level
    // callers pass a fresh stack; the RunRecording arm pushes/pops as it
    // descends — cycles and runaway nesting fail loudly instead of
    // recursing forever.
    sub_stack: &mut Vec<String>,
) -> Result<StepRecovery, KeresError> {
    // A stopped run ends at rung boundaries instead of burning through
    // waits, retries, and AI repair with a dead Stop button.
    let cancelled_at = |run_opts: Option<&PlaybackRunOptions>| {
        run_opts
            .map(|run| run.cancelled())
            .unwrap_or(false)
            .then(|| KeresError::action_cancelled("the replay"))
    };
    // Container new-tab mode pre-opens the item and feeds the same event
    // variables; the recorded dynamic click is already satisfied. Skipping
    // it keeps subsequent steps on the pre-opened item tab.
    if step.dynamic.is_some() && vars.get("event_preopened").map(String::as_str) == Some("1") {
        return Ok(StepRecovery::Direct);
    }
    let clipboard_text = if run_opts.map(clipboard_allowed).unwrap_or(true) {
        read_clipboard()
    } else {
        None
    };
    let dynamic_step;
    let step = if step.dynamic.is_some() {
        dynamic_step = resolve_dynamic_step(
            automation,
            session_id,
            page_id,
            step,
            vars,
            clipboard_text.as_deref(),
            run_opts,
        )?;
        &dynamic_step
    } else {
        step
    };
    // Selector templates: substitute {{variables}} in selectors, CSS locators,
    // and frame selectors before resolution. This lets a DOM/Rhai collection
    // loop target row-scoped selectors without duplicating step blocks.
    let rendered_step = substitute_step_templates(step, vars, clipboard_text.as_deref());
    let step = &rendered_step;
    let resolve =
        |raw: Option<&String>| raw.map(|s| substitute_vars(s, vars, clipboard_text.as_deref()));
    if step.kind == HumanStepKind::App || step.kind == HumanStepKind::Notify {
        return Err(KeresError::invalid_argument(
            "App and alert steps run at the top level of a workflow - move this action out of the branch",
        ));
    }

    let op: Option<AutomationOperation> = match step.kind {
        HumanStepKind::Navigate => {
            let url = resolve(step.url.as_ref()).unwrap_or_default();
            if url.is_empty() {
                return Err(KeresError::invalid_argument("navigate step has no url"));
            }
            // Human navigate is a simple goto — don't block on full "complete"
            // (challenge pages / slow assets stall Gecko's wait-for-complete and
            // trigger ENGINE_*_RESPONSE_TIMEOUT). DomContentLoaded is sufficient;
            // subsequent steps auto-wait for their target element anyway.
            Some(AutomationOperation::Navigate {
                page_id: page_id.to_string(),
                url,
                wait_until: Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
            })
        }
        HumanStepKind::Click => target_for(step).map(|target| AutomationOperation::Click {
            page_id: page_id.to_string(),
            target,
            click_count: Some(1),
        }),
        HumanStepKind::DoubleClick => {
            target_for(step).map(|target| AutomationOperation::DoubleClick {
                page_id: page_id.to_string(),
                target,
            })
        }
        HumanStepKind::Fill => {
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::Fill {
                page_id: page_id.to_string(),
                target,
                value,
            })
        }
        HumanStepKind::Type => {
            let text = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::TypeText {
                page_id: page_id.to_string(),
                target,
                text,
            })
        }
        HumanStepKind::Press => {
            let key = resolve(step.key.as_ref())
                .or_else(|| resolve(step.value.as_ref()))
                .unwrap_or_else(|| "Enter".to_string());
            let target = target_for(step).unwrap_or(ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "body".to_string(),
                },
            });
            Some(AutomationOperation::Press {
                page_id: page_id.to_string(),
                target,
                key,
            })
        }
        HumanStepKind::Select => {
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            target_for(step).map(|target| AutomationOperation::SelectOption {
                page_id: page_id.to_string(),
                target,
                values: vec![value],
            })
        }
        HumanStepKind::Scroll => {
            let y: i64 = step
                .value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .unwrap_or(400);
            let x: i64 = step.meta.get("x").and_then(|v| v.parse().ok()).unwrap_or(0);
            Some(AutomationOperation::Scroll {
                page_id: page_id.to_string(),
                x,
                y,
            })
        }
        HumanStepKind::Hover => target_for(step).map(|target| AutomationOperation::Hover {
            page_id: page_id.to_string(),
            target,
        }),
        HumanStepKind::Extract => {
            let var_name = step.variable.clone().unwrap_or_else(|| "value".to_string());
            // API response capture: the page makes the request, we read the
            // matching response body into a variable. No cookies/headers are
            // persisted, and the body never reaches a log.
            if step.meta.get("scope").map(String::as_str) == Some("network")
                || step.attribute.as_deref() == Some("network")
            {
                let pattern = step
                    .meta
                    .get("urlPattern")
                    .or_else(|| step.meta.get("pattern"))
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .ok_or_else(|| {
                        KeresError::invalid_argument(
                            "network extract needs a URL pattern (for example /api/ or graphql)",
                        )
                    })?;
                let method = step
                    .meta
                    .get("method")
                    .map(|value| value.trim().to_ascii_uppercase())
                    .filter(|value| !value.is_empty() && value != "ANY");
                let timeout_ms = step
                    .meta
                    .get("timeoutMs")
                    .or_else(|| step.meta.get("timeout"))
                    .and_then(|value| value.parse::<u64>().ok());
                let max_bytes = step
                    .meta
                    .get("maxBytes")
                    .and_then(|value| value.parse::<usize>().ok());
                let result = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::WaitForResponse {
                        page_id: page_id.to_string(),
                        url_pattern: pattern,
                        method,
                        timeout_ms,
                        max_bytes,
                        include_existing: step
                            .meta
                            .get("includeExisting")
                            .is_some_and(|value| value == "true" || value == "1"),
                    },
                })?;
                if result.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(format!(
                        "network extract failed: {}",
                        result
                            .error
                            .as_ref()
                            .map(|error| error.message.clone())
                            .unwrap_or_else(|| "no matching response arrived".to_string())
                    )));
                }
                let data: crate::automation::model::NetworkCaptureData =
                    serde_json::from_value(result.data.ok_or_else(|| {
                        KeresError::internal("network extract returned no response")
                    })?)
                    .map_err(|error| {
                        KeresError::internal(format!("network response was unreadable: {error}"))
                    })?;
                let body_len = data.body.len();
                let mut value = data.body;
                if data.truncated {
                    log::warn!(
                        "human playback: network extract truncated {} at the byte cap",
                        data.url
                    );
                }
                if value.trim().is_empty() {
                    value = "{}".to_string();
                }
                vars.insert(var_name, value);
                log::info!(
                    "human playback: captured network response {} ({} bytes)",
                    data.url,
                    body_len
                );
                return Ok(StepRecovery::Direct);
            }
            // Whole-page extract (meta scope == "page") — no selector, read page innerText
            if step.meta.get("scope").map(|s| s.as_str()) == Some("page")
                && target_for(step).is_none()
            {
                // A challenge document also fires its load event; wait for
                // the real page before handing HTML to a Script step.
                wait_for_page_content(
                    automation,
                    session_id,
                    page_id,
                    Duration::from_millis(AUTO_WAIT_TIMEOUT_MS),
                );
                // Attribute "html" reads the document source instead of the
                // visible text —?" the page-source-to-variable bridge that
                // Script parse_html/extract_* consume.
                let script = page_read_script(step.attribute.as_deref() == Some("html"));
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        let txt = r
                            .data
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        vars.insert(var_name, txt);
                    }
                }
                return Ok(StepRecovery::Direct);
            }
            let target = target_for(step);
            let attr = step.attribute.as_deref().unwrap_or("text");
            if let Some(target) = target {
                // Textareas (and inputs/selects) keep their live content in the
                // `value` property — innerText only holds the *default* value.
                // Reading "text" on those must return the live value instead.
                let tag = step.tag.as_deref().unwrap_or("").to_ascii_uppercase();
                let reads_value = attr == "value"
                    || (attr == "text" && matches!(tag.as_str(), "TEXTAREA" | "INPUT" | "SELECT"));
                let op = if reads_value {
                    AutomationOperation::GetProperty {
                        page_id: page_id.to_string(),
                        target,
                        name: "value".to_string(),
                    }
                } else {
                    match attr {
                        "text" => AutomationOperation::GetText {
                            page_id: page_id.to_string(),
                            target,
                        },
                        other => AutomationOperation::GetAttribute {
                            page_id: page_id.to_string(),
                            target,
                            name: other.to_string(),
                        },
                    }
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(format!(
                        "extract failed for '{{{var_name}}}': {}",
                        res.error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "unknown".to_string())
                    )));
                }
                let data = res.data.unwrap_or(serde_json::Value::Null);
                let text = data
                    .as_str()
                    .map(|s| s.to_string())
                    .or_else(|| {
                        data.get("value")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .or_else(|| {
                        data.get("text")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| data.to_string().trim_matches('"').to_string());
                vars.insert(var_name, text);
            } else if step.value.is_some() {
                let v = resolve(step.value.as_ref()).unwrap_or_default();
                vars.insert(var_name, v);
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Wait => {
            let ms: u64 = step
                .value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .or_else(|| step.meta.get("ms").and_then(|v| v.parse().ok()))
                .unwrap_or(1500);
            std::thread::sleep(Duration::from_millis(ms.min(30_000)));
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::If => return Ok(StepRecovery::Direct),
        HumanStepKind::TabOpen => return Ok(StepRecovery::Direct),
        HumanStepKind::TabSwitch | HumanStepKind::TabClose => return Ok(StepRecovery::Direct),
        HumanStepKind::SetVariable => {
            // Set variable to a resolved value (may reference other variables)
            let var_name = step
                .variable
                .clone()
                .or_else(|| step.meta.get("variable").cloned())
                .unwrap_or_else(|| "value".to_string());
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            vars.insert(var_name, value);
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Transform => {
            // Cached anonymous tool: recompute a model-composed value from
            // fresh variables with zero model calls. Pure and bounded; any
            // failure pauses honestly so the healing ladder can repair or
            // escalate instead of caching a wrong value.
            let var_name = step
                .variable
                .clone()
                .or_else(|| step.meta.get("variable").cloned())
                .unwrap_or_else(|| "value".to_string());
            let spec = step
                .transform
                .as_ref()
                .ok_or_else(|| KeresError::invalid_argument("transform step has no operation"))?;
            let resolved: Vec<String> = spec
                .args
                .iter()
                .map(|template| substitute_vars(template, vars, clipboard_text.as_deref()))
                .collect();
            match crate::human::transform::eval_transform(&spec.op, &resolved) {
                Ok(output) => {
                    vars.insert(var_name, output);
                    return Ok(StepRecovery::Direct);
                }
                Err(reason) => {
                    return Err(KeresError::internal(format!(
                        "cached cleanup '{}' failed: {reason}",
                        spec.op
                    )))
                }
            }
        }
        HumanStepKind::Script => {
            // AI-authored recipe over fixed Rust primitives: recompute from
            // fresh variables with zero model calls. Same discipline as
            // cached Transforms — any failure pauses honestly instead of
            // caching a wrong value. Reached from the main loop (which
            // falls through to execute_step) and from branch actions alike.
            let var_name = step
                .variable
                .clone()
                .or_else(|| step.meta.get("variable").cloned())
                .unwrap_or_else(|| "value".to_string());
            let spec = step
                .script
                .as_ref()
                .ok_or_else(|| KeresError::invalid_argument("script step has no recipe"))?;
            let spec_version = spec.version;
            let runtime_version = crate::human::script::SCRIPT_PRIMITIVES_VERSION;
            if spec_version < crate::human::script::SCRIPT_MIN_COMPATIBLE_VERSION
                || spec_version > runtime_version
            {
                return Err(KeresError::invalid_argument(format!(
                    "script step targets primitives v{}, this runtime runs v{spec_version}–v{runtime_version} — re-verify the recipe",
                    spec_version
                )));
            }
            // The saved-files sandbox — the same root authoring proved the
            // recipe against, so a replay writes where the user looks.
            let files_root = storage
                .map(|paths| paths.ai_files_dir.clone())
                .unwrap_or_else(std::env::temp_dir);
            let media = storage.map(|paths| {
                std::sync::Arc::new(crate::media::MediaRuntime::new(
                    paths.tools_dir.clone(),
                    paths.temp_dir.clone(),
                ))
            });
            // Stable per step position (salt + seq): identical across
            // replays for determinism, distinct across steps so two
            // random_uuid calls do not collide.
            const SCRIPT_SEED_SALT: u64 = 0x9E37_79B9_7F4A_7C15;
            let seed = SCRIPT_SEED_SALT.wrapping_add(u64::from(step.seq));
            let scope_vars: std::collections::BTreeMap<String, String> = vars
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            // The connected page is part of the recipe's inputs. page_source
            // is auto-filled only when the source asks for it; browser_* is
            // available for explicit visits, network refreshes and inspection.
            let browser = (!session_id.is_empty() && !page_id.is_empty()).then(|| {
                crate::human::script::BrowserContext::new(
                    std::sync::Arc::clone(automation),
                    session_id.to_string(),
                    page_id.to_string(),
                )
            });
            if let Some(batch) = spec.batch.as_ref() {
                // Batch mode: the recipe is a single-row body. The runtime owns
                // the loop, so every row gets its own HTTP budget and no DOM
                // template is re-analysed per row.
                let format = if batch.format.trim().is_empty() {
                    batch
                        .file_path
                        .rsplit_once('.')
                        .map(|(_, ext)| ext.to_ascii_lowercase())
                        .unwrap_or_else(|| "csv".to_string())
                } else {
                    batch.format.to_ascii_lowercase()
                };
                let column_map: HashMap<String, String> = batch
                    .column_map
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone()))
                    .collect();
                let row_var = if batch.row_var.trim().is_empty() {
                    "row"
                } else {
                    batch.row_var.as_str()
                };
                let mut items = load_loop_rows(
                    &files_root,
                    &substitute_vars(&batch.file_path, vars, None),
                    &format,
                    &column_map,
                    row_var,
                )
                .map_err(KeresError::internal)?;
                if let Some(limit) = batch.limit {
                    if limit > 0 {
                        items.truncate(limit);
                    }
                }
                if items.is_empty() {
                    vars.insert(var_name, "[]".to_string());
                    return Ok(StepRecovery::Direct);
                }
                // Prove the body against the first row exactly once. Later rows
                // are data, not new templates, so they are not re-authored.
                let first_scope = {
                    let mut scope = scope_vars.clone();
                    for (key, value) in &items[0] {
                        scope.insert(key.clone(), value.clone());
                    }
                    scope
                };
                let mut first_proof =
                    crate::human::script::ScriptCtx::new(files_root.clone(), seed).with_dry_run();
                if let Some(browser) = browser.clone() {
                    first_proof = first_proof.with_browser(browser);
                }
                if let Some(media) = media.as_ref() {
                    first_proof = first_proof.with_media(std::sync::Arc::clone(media));
                }
                crate::human::script::run_script(
                    &spec.source,
                    &first_scope,
                    std::sync::Arc::new(first_proof),
                )
                .map_err(|error| KeresError::internal(format!("batch proof failed: {error}")))?;

                let mut outputs: Vec<serde_json::Value> = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    let mut row_scope = scope_vars.clone();
                    for (key, value) in item {
                        row_scope.insert(key.clone(), value.clone());
                    }
                    let mut ctx = crate::human::script::ScriptCtx::new(
                        files_root.clone(),
                        seed.wrapping_add(index as u64),
                    );
                    if let Some(browser) = browser.clone() {
                        ctx = ctx.with_browser(browser);
                    }
                    if let Some(media) = media.as_ref() {
                        ctx = ctx.with_media(std::sync::Arc::clone(media));
                    }
                    let raw = crate::human::script::run_script(
                        &spec.source,
                        &row_scope,
                        std::sync::Arc::new(ctx),
                    )
                    .map_err(|error| {
                        KeresError::internal(format!(
                            "batch row {}/{} failed: {error}",
                            index + 1,
                            items.len()
                        ))
                    })?;
                    outputs
                        .push(serde_json::from_str(&raw).unwrap_or(serde_json::Value::String(raw)));
                }
                let rendered = serde_json::to_string(&outputs).map_err(|error| {
                    KeresError::internal(format!("batch output is not serializable: {error}"))
                })?;
                if let Some(path) = batch
                    .output_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                {
                    let target = crate::agent::workspace::resolve_sandboxed(&files_root, path)
                        .map_err(|error| KeresError::internal(error.message))?;
                    if let Some(parent) = target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    std::fs::write(&target, &rendered).map_err(|error| {
                        KeresError::internal(format!("batch output write failed: {error}"))
                    })?;
                }
                vars.insert(var_name, rendered);
                return Ok(StepRecovery::Direct);
            }
            // Proof first, effects second: the validation run suppresses
            // file writes and external sends, so a stale draft cannot write
            // a bad CSV (test7) or send anything before its output is
            // grounded. Only a clean proof is allowed to execute for real.
            let mut proof_ctx =
                crate::human::script::ScriptCtx::new(files_root.clone(), seed).with_dry_run();
            if let Some(browser) = browser.clone() {
                proof_ctx = proof_ctx.with_browser(browser);
            }
            if let Some(media) = media.as_ref() {
                proof_ctx = proof_ctx.with_media(std::sync::Arc::clone(media));
            }
            let proof_ctx = std::sync::Arc::new(proof_ctx);
            let proof_capture = std::sync::Arc::clone(&proof_ctx);
            let proof = match crate::human::script::run_script(&spec.source, &scope_vars, proof_ctx)
            {
                Ok(output) => output,
                Err(error) => {
                    return Err(KeresError::internal(format!("script step failed: {error}")))
                }
            };
            let captured_pages = proof_capture.captured_html();
            if let Some(reason) = crate::human::script::output_grounding_problem_with_pages(
                &proof,
                "",
                &scope_vars,
                &captured_pages,
            ) {
                return Err(KeresError::internal(format!(
                    "script step did not match the page - regenerate it: {reason}"
                )));
            }
            let mut real_ctx = crate::human::script::ScriptCtx::new(files_root, seed);
            if let Some(browser) = browser {
                real_ctx = real_ctx.with_browser(browser);
            }
            if let Some(media) = media.as_ref() {
                real_ctx = real_ctx.with_media(std::sync::Arc::clone(media));
            }
            let ctx = std::sync::Arc::new(real_ctx);
            match crate::human::script::run_script(&spec.source, &scope_vars, ctx) {
                Ok(output) => {
                    distribute_script_output(&var_name, &output, vars)?;
                    return Ok(StepRecovery::Direct);
                }
                Err(error) => {
                    return Err(KeresError::internal(format!("script step failed: {error}")))
                }
            }
        }
        HumanStepKind::RunRecording => {
            // Explicit composition: run another saved recording inline on
            // the current page, sharing the caller's variables (anything
            // the sub-flow saves merges back). Cycle-guarded (a flow that
            // reaches itself fails loudly) and depth-capped; control-flow
            // kinds inside the target are refused — loops, conditions, AI
            // and tab steps belong in the main recording, where the run
            // loop owns them, not a recursive arm.
            let spec = step.run_recording.as_ref().ok_or_else(|| {
                KeresError::invalid_argument("run step has no saved flow attached")
            })?;
            let target_id = spec.recording_id.trim().to_string();
            let target_name = if spec.recording_name.trim().is_empty() {
                step.meta
                    .get("recordingName")
                    .map(|s| s.as_str())
                    .unwrap_or("saved flow")
                    .to_string()
            } else {
                spec.recording_name.trim().to_string()
            };
            if target_id.is_empty() {
                return Err(KeresError::invalid_argument(
                    "run step has no saved flow attached",
                ));
            }
            if sub_stack.len() >= MAX_SUB_FLOW_DEPTH {
                return Err(KeresError::invalid_argument(format!(
                    "“{target_name}” would nest {} flows deep (limit {MAX_SUB_FLOW_DEPTH}) — flatten the shared steps instead",
                    sub_stack.len() + 1,
                )));
            }
            if sub_stack.iter().any(|id| id == &target_id) {
                return Err(KeresError::invalid_argument(format!(
                    "“{target_name}” calls itself (directly or through another flow) — sub-flows cannot loop"
                )));
            }
            let dir = storage
                .map(|paths| paths.human_recordings_dir.clone())
                .ok_or_else(|| {
                    KeresError::invalid_argument(
                        "run steps need recording storage — replay from the app, not a bare preview",
                    )
                })?;
            let sub = crate::human::recording::HumanRecordingStore::new(dir)
                .load(&target_id)
                .map_err(|error| {
                    KeresError::invalid_argument(format!(
                        "“{target_name}” is gone ({error}) — pick another saved flow"
                    ))
                })?;
            validate_sub_flow_steps(&sub, &target_name)?;
            if let Some(run) = run_opts {
                run.emit(
                    "step",
                    format!(
                        "Running the “{target_name}” flow ({} steps)",
                        sub.steps.len()
                    ),
                    Some(step),
                    None,
                    None,
                    None,
                );
            }
            sub_stack.push(target_id);
            let mut failed: Option<KeresError> = None;
            for sub_step in &sub.steps {
                if let Some(run) = run_opts {
                    if run.cancelled() {
                        failed = Some(KeresError::action_cancelled("the replay"));
                        break;
                    }
                }
                match execute_step(
                    automation, _sessions, session_id, page_id, sub_step, vars, storage, run_opts,
                    sub_stack,
                ) {
                    Ok(_) => continue,
                    Err(error) => {
                        failed = Some(KeresError::internal(format!(
                            "“{target_name}” failed at its step {}: {error}",
                            sub_step.seq,
                        )));
                        break;
                    }
                }
            }
            sub_stack.pop();
            if let Some(error) = failed {
                return Err(error);
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Http => {
            execute_http_step(step, vars, clipboard_text.as_deref())?;
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::App | HumanStepKind::Notify => {
            // App/alert actions need managers only the main loop wires.
            return Err(KeresError::invalid_argument(
                "App and alert steps run at the top level of a workflow - move this action out of the branch",
            ));
        }
        HumanStepKind::Ai => {
            // AI steps need a provider manager, which only the main playback
            // loop has. This arm runs for If/then-do sub-steps: fail honestly
            // so replay pauses instead of silently inventing variable values.
            return Err(KeresError::invalid_argument(AI_PROVIDER_REQUIRED_MSG));
        }
        HumanStepKind::Read => {
            // File-source read takes priority — maps file content/columns/keys to variables
            if step.meta.get("source").map(|s| s.as_str()) == Some("file") {
                // Read paths accept {{variables}} like every other path.
                let file_path = step
                    .meta
                    .get("filePath")
                    .or_else(|| step.meta.get("path"))
                    .or_else(|| step.meta.get("fileName"))
                    .map(|raw| substitute_vars(raw, vars, clipboard_text.as_deref()))
                    .unwrap_or_default();
                let format = step
                    .meta
                    .get("format")
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "txt".to_string());
                let mode = step.meta.get("mode").map(|s| s.as_str()).unwrap_or("whole");
                let line_no: usize = step
                    .meta
                    .get("line")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(1);
                let io_storage = storage.ok_or_else(|| {
                    KeresError::storage("workspace storage is unavailable for this read step")
                })?;
                let io_root = io_storage.ai_files_dir.as_path();
                let resolved_path = resolve_read_path(io_root, &file_path)?;
                let content = std::fs::read_to_string(&resolved_path).unwrap_or_default();
                if format == "txt" {
                    let lines: Vec<&str> = content.lines().collect();
                    let value = match mode {
                        "first" => lines.first().map(|s| s.to_string()).unwrap_or_default(),
                        "last" => lines
                            .iter()
                            .rev()
                            .find(|s| !s.trim().is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_default(),
                        "nth" => lines
                            .get(line_no.saturating_sub(1))
                            .map(|s| s.to_string())
                            .unwrap_or_default(),
                        "incremental" => {
                            let safe_key = file_path
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect::<String>();
                            let cursor_dir = io_root.join(".keres").join("cursors");
                            let _ = std::fs::create_dir_all(&cursor_dir);
                            let cursor_path = cursor_dir.join(format!("{safe_key}.cursor"));
                            let idx: usize = std::fs::read_to_string(&cursor_path)
                                .ok()
                                .and_then(|s| s.trim().parse().ok())
                                .unwrap_or(0);
                            let val = lines.get(idx).map(|s| s.to_string()).unwrap_or_default();
                            let next = (idx + 1) % lines.len().max(1);
                            let _ = std::fs::write(&cursor_path, next.to_string());
                            val
                        }
                        _ => content.clone(),
                    };
                    let var_name = step
                        .variable
                        .clone()
                        .or_else(|| step.meta.get("variable").cloned())
                        .unwrap_or_else(|| "content".to_string());
                    vars.insert(var_name, value);
                    return Ok(StepRecovery::Direct);
                } else if format == "csv" || format == "xlsx" {
                    // Parse CSV (xlsx via calamine fallback to csv text if bytes not xlsx)
                    let column_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("columnMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    let resolved_path_text = resolved_path.to_string_lossy().to_string();
                    let (headers, rows) =
                        parse_table_content(&content, &format, &resolved_path_text, &column_map);
                    // Whole-file mode reads every row: each mapped column's
                    // variable holds the full column (one value per line),
                    // so "whole data + one column set" yields the whole
                    // column — never just the first row.
                    if mode == "whole" {
                        let bound_vars = whole_column_vars(&headers, &rows, &column_map);
                        for (var, joined) in &bound_vars {
                            vars.insert(var.clone(), joined.clone());
                        }
                        if bound_vars.is_empty() {
                            // Nothing mapped: the whole table as a JSON dump
                            // (structured for the AI) rather than one row.
                            let dump = serde_json::to_string(&rows).unwrap_or(content.clone());
                            let var_name = step
                                .variable
                                .clone()
                                .unwrap_or_else(|| "content".to_string());
                            vars.insert(var_name, dump);
                        }
                        return Ok(StepRecovery::Direct);
                    }
                    let target_row: Option<Vec<String>> = match mode {
                        "first" => rows.first().cloned(),
                        "last" => rows.last().cloned(),
                        "nth" => rows.get(line_no.saturating_sub(1)).cloned(),
                        "incremental" => {
                            let safe_key = file_path
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect::<String>();
                            let cursor_dir = std::env::temp_dir().join("keres-human-cursors");
                            let _ = std::fs::create_dir_all(&cursor_dir);
                            let cursor_path = cursor_dir.join(format!("{safe_key}.csv.cursor"));
                            let idx: usize = std::fs::read_to_string(&cursor_path)
                                .ok()
                                .and_then(|s| s.trim().parse().ok())
                                .unwrap_or(0);
                            let val = rows.get(idx).cloned();
                            if !rows.is_empty() {
                                let next = (idx + 1) % rows.len();
                                let _ = std::fs::write(&cursor_path, next.to_string());
                            }
                            val
                        }
                        _ => rows.first().cloned(),
                    };
                    if let Some(row) = target_row {
                        for (idx, header) in headers.iter().enumerate() {
                            if let Some(var) = column_map.get(header) {
                                if !var.is_empty() {
                                    let val = row.get(idx).cloned().unwrap_or_default();
                                    vars.insert(var.clone(), val);
                                }
                            }
                        }
                        // also set primary var if mapped
                        if let Some(primary) = step.variable.clone() {
                            if let std::collections::hash_map::Entry::Vacant(slot) =
                                vars.entry(primary)
                            {
                                if let Some(first) = row.first() {
                                    slot.insert(first.clone());
                                }
                            }
                        }
                    } else {
                        // whole as JSON dump for fallback
                        let dump = serde_json::to_string(&rows).unwrap_or(content.clone());
                        let var_name = step
                            .variable
                            .clone()
                            .unwrap_or_else(|| "content".to_string());
                        vars.insert(var_name, dump);
                    }
                    return Ok(StepRecovery::Direct);
                } else if format == "json" {
                    let json_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("jsonMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
                        // Whole-file mode over an array resolves each mapped
                        // path against every element and joins the hits (one
                        // value per line) — a mapped key yields the whole
                        // key column, never just the first element. This is
                        // also why mapping previously "didn't work" on the
                        // most common JSON shape: resolving array-level paths
                        // against the array itself matches nothing.
                        if mode == "whole" {
                            if let Some(arr) = val.as_array() {
                                let bound_vars = whole_json_vars(arr, &json_map);
                                for (var, joined) in &bound_vars {
                                    vars.insert(var.clone(), joined.clone());
                                }
                                if !bound_vars.is_empty() {
                                    return Ok(StepRecovery::Direct);
                                }
                            }
                        }
                        let target_val: serde_json::Value = match mode {
                            "first" => {
                                if let Some(arr) = val.as_array() {
                                    arr.first().cloned().unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "last" => {
                                if let Some(arr) = val.as_array() {
                                    arr.last().cloned().unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "nth" => {
                                if let Some(arr) = val.as_array() {
                                    arr.get(line_no.saturating_sub(1))
                                        .cloned()
                                        .unwrap_or(serde_json::Value::Null)
                                } else {
                                    val.clone()
                                }
                            }
                            "incremental" => {
                                if let Some(arr) = val.as_array() {
                                    let safe_key = file_path
                                        .chars()
                                        .map(|c| {
                                            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                                                c
                                            } else {
                                                '_'
                                            }
                                        })
                                        .collect::<String>();
                                    let cursor_dir =
                                        std::env::temp_dir().join("keres-human-cursors");
                                    let _ = std::fs::create_dir_all(&cursor_dir);
                                    let cursor_path =
                                        cursor_dir.join(format!("{safe_key}.json.cursor"));
                                    let idx: usize = std::fs::read_to_string(&cursor_path)
                                        .ok()
                                        .and_then(|s| s.trim().parse().ok())
                                        .unwrap_or(0);
                                    let v =
                                        arr.get(idx).cloned().unwrap_or(serde_json::Value::Null);
                                    if !arr.is_empty() {
                                        let next = (idx + 1) % arr.len();
                                        let _ = std::fs::write(&cursor_path, next.to_string());
                                    }
                                    v
                                } else {
                                    val.clone()
                                }
                            }
                            _ => val.clone(),
                        };
                        for (json_path, var) in &json_map {
                            if var.is_empty() {
                                continue;
                            }
                            let str_val =
                                resolve_json_path_value(&target_val, json_path).unwrap_or_default();
                            vars.insert(var.clone(), str_val);
                        }
                        // if single var whole target
                        if json_map.is_empty() {
                            if let Some(var) = &step.variable {
                                vars.insert(var.clone(), target_val.to_string());
                            }
                        }
                    }
                    return Ok(StepRecovery::Direct);
                }
                // fallback txt
                let var_name = step
                    .variable
                    .clone()
                    .unwrap_or_else(|| "content".to_string());
                vars.insert(var_name, content);
                return Ok(StepRecovery::Direct);
            }
            // Fallthrough to page-source read
            let var_name = step
                .variable
                .clone()
                .unwrap_or_else(|| "content".to_string());
            let scope = step.meta.get("scope").map(|s| s.as_str()).unwrap_or("auto");
            let selector = step.selector.as_deref().unwrap_or("");
            let value = if scope == "selection" || selector == "__selection__" {
                let script = crate::human::capture::selection_text_script();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        let data = r.data.unwrap_or(serde_json::Value::Null);
                        let s = data.as_str().unwrap_or("").to_string();
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&s) {
                            if let Some(t) = parsed.get("text").and_then(|v| v.as_str()) {
                                t.to_string()
                            } else if parsed.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                                parsed
                                    .get("text")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string()
                            } else {
                                String::new()
                            }
                        } else {
                            s
                        }
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else if selector.is_empty() {
                let script = r#"(() => (document.body.innerText || document.documentElement.innerText || "").slice(0,15000))()"#.to_string();
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script,
                    },
                });
                if let Ok(r) = res {
                    if r.status == crate::automation::model::ActionStatus::Completed {
                        r.data
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            } else {
                let target = target_for(step);
                let attr = step.attribute.as_deref().unwrap_or("text");
                if let Some(target) = target {
                    let op = match attr {
                        "value" => AutomationOperation::GetProperty {
                            page_id: page_id.to_string(),
                            target,
                            name: "value".to_string(),
                        },
                        "text" => AutomationOperation::GetText {
                            page_id: page_id.to_string(),
                            target,
                        },
                        "html" => AutomationOperation::GetHtml {
                            page_id: page_id.to_string(),
                            target,
                        },
                        other => AutomationOperation::GetAttribute {
                            page_id: page_id.to_string(),
                            target,
                            name: other.to_string(),
                        },
                    };
                    let res = automation.execute(crate::automation::model::AutomationRequest {
                        session_id: session_id.to_string(),
                        action_id: None,
                        operation: op,
                    });
                    if let Ok(r) = res {
                        if r.status == crate::automation::model::ActionStatus::Completed {
                            let data = r.data.unwrap_or(serde_json::Value::Null);
                            data.as_str()
                                .map(|s| s.to_string())
                                .or_else(|| {
                                    data.get("value")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .or_else(|| {
                                    data.get("text")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .or_else(|| {
                                    data.get("html")
                                        .and_then(|v| v.as_str())
                                        .map(|s| s.to_string())
                                })
                                .unwrap_or_else(|| data.to_string().trim_matches('"').to_string())
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            };
            vars.insert(var_name, value);
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Write => {
            // Enhanced write: supports txt/csv/xlsx/json with columnMap / json template / writeMode append
            let path_raw = step
                .meta
                .get("path")
                .cloned()
                .or_else(|| step.meta.get("fileName").cloned())
                .or_else(|| step.value.clone())
                .unwrap_or_default();
            // Prefer explicit dir + fileName if provided (write sheet)
            let dir_hint = step
                .meta
                .get("dir")
                .or_else(|| step.meta.get("directory"))
                .cloned()
                .unwrap_or_default();
            let file_name_hint = step.meta.get("fileName").cloned().unwrap_or_default();
            let path_resolved = if !dir_hint.is_empty() && !file_name_hint.is_empty() {
                let fmt = step
                    .meta
                    .get("format")
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "txt".to_string());
                let ext = match fmt.as_str() {
                    "json" => "json",
                    "csv" => "csv",
                    "xlsx" | "excel" => "xlsx",
                    _ => "txt",
                };
                let base = file_name_hint.trim_end_matches(&format!(".{ext}"));
                let dir_clean = dir_hint.trim_end_matches(['/', '\\']);
                format!("{dir_clean}/{base}.{ext}")
            } else {
                substitute_vars(&path_raw, vars, clipboard_text.as_deref())
            };
            let path_resolved = substitute_vars(&path_resolved, vars, clipboard_text.as_deref());
            let format = step
                .meta
                .get("format")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "txt".to_string());
            let write_mode = step
                .meta
                .get("writeMode")
                .map(|s| s.as_str())
                .unwrap_or("write");
            if path_resolved.trim().is_empty() {
                return Err(KeresError::invalid_argument("write step has no path"));
            }
            // Every Write step is workspace-scoped. Absolute host paths are
            // refused; only legacy absolute paths already inside this workspace
            // (recorded before workspace-relative paths) are accepted.
            let io_storage = storage.ok_or_else(|| {
                KeresError::storage("workspace storage is unavailable for this write step")
            })?;
            let io_root = io_storage.ai_files_dir.clone();
            let ext = match format.as_str() {
                "json" => "json",
                "csv" => "csv",
                "xlsx" | "excel" => "xlsx",
                _ => "txt",
            };
            let trimmed_path = path_resolved.trim();
            let requested = if std::path::Path::new(trimmed_path).is_absolute() {
                crate::agent::workspace::resolve_legacy_workspace_path(
                    &io_root,
                    trimmed_path,
                    false,
                )?
            } else {
                let candidate = if std::path::Path::new(trimmed_path).extension().is_none() {
                    format!("{trimmed_path}.{ext}")
                } else {
                    trimmed_path.to_string()
                };
                crate::agent::workspace::resolve_sandboxed(&io_root, &candidate)?
            };
            if requested.exists() && !requested.is_file() {
                return Err(KeresError::invalid_argument(
                    "write path points to a folder, not a file",
                ));
            }
            if let Some(parent) = requested.parent() {
                std::fs::create_dir_all(parent).map_err(|error| {
                    KeresError::storage(format!("unable to create the output folder: {error}"))
                })?;
            }
            let out_path = requested;
            // Build content based on format
            if format == "csv" || format == "xlsx" {
                let column_map: std::collections::HashMap<String, String> = step
                    .meta
                    .get("columnMap")
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let headers: Vec<String> = if !column_map.is_empty() {
                    column_map.keys().cloned().collect()
                } else {
                    vec!["value".to_string()]
                };
                // Multi-line column values (whole-file reads) zip into
                // one data row per line; single values stay one row.
                let data_rows = zip_column_rows(&headers, &column_map, vars);
                if format == "csv" {
                    let exists = out_path.exists();
                    let needs_header = !exists || write_mode != "append";
                    let file = if write_mode == "append" && exists {
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open(&out_path)
                            .or_else(|_| std::fs::File::create(&out_path))
                    } else {
                        std::fs::File::create(&out_path)
                    };
                    if let Ok(f) = file {
                        let mut wtr = csv::WriterBuilder::new().has_headers(false).from_writer(f);
                        if needs_header {
                            let _ = wtr.write_record(&headers);
                        }
                        for row in &data_rows {
                            let _ = wtr.write_record(row);
                        }
                        let _ = wtr.flush();
                    }
                } else {
                    // xlsx — simple: if append and file exists, read previous rows via calamine and rewrite
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    if write_mode == "append" && out_path.exists() {
                        if let Ok(mut wb) =
                            calamine::open_workbook_auto(std::path::Path::new(&out_path))
                        {
                            if let Some(Ok(range)) = wb.worksheet_range_at(0) {
                                for r in range.rows() {
                                    rows.push(r.iter().map(|c| c.to_string()).collect());
                                }
                            }
                        }
                    }
                    if rows.is_empty() {
                        rows.push(headers.clone());
                    }
                    rows.extend(data_rows.iter().cloned());
                    let mut workbook = rust_xlsxwriter::Workbook::new();
                    let sheet = workbook.add_worksheet();
                    for (r_idx, row) in rows.iter().enumerate().take(5000) {
                        for (c_idx, val) in row.iter().enumerate() {
                            let _ = sheet.write_string(r_idx as u32, c_idx as u16, val);
                        }
                    }
                    let _ = workbook.save(&out_path);
                }
                if let Some(var) = &step.variable {
                    vars.insert(
                        format!("{var}_path"),
                        out_path.to_string_lossy().to_string(),
                    );
                }
                return Ok(StepRecovery::Direct);
            } else if format == "json" {
                let template = step.meta.get("template").cloned().unwrap_or_default();
                let json_map: std::collections::HashMap<String, String> = step
                    .meta
                    .get("jsonMap")
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_default();
                let content = if !template.trim().is_empty() {
                    substitute_vars(&template, vars, clipboard_text.as_deref())
                } else if !json_map.is_empty() {
                    let mut obj = serde_json::Map::new();
                    for (k, var) in &json_map {
                        if var.is_empty() {
                            continue;
                        }
                        let val = vars.get(var).cloned().unwrap_or_default();
                        // try parse as json value else string
                        let v: serde_json::Value =
                            serde_json::from_str(&val).unwrap_or(serde_json::Value::String(val));
                        // support dot-notation nested
                        if k.contains('.') {
                            // simple shallow: keep flat
                            obj.insert(k.clone(), v);
                        } else {
                            obj.insert(k.clone(), v);
                        }
                    }
                    serde_json::to_string_pretty(&serde_json::Value::Object(obj))
                        .unwrap_or_else(|_| "{}".to_string())
                } else if let Some(var) = &step.variable {
                    vars.get(var).cloned().unwrap_or_default()
                } else if let Some(v) = step.value.as_ref() {
                    substitute_vars(v, vars, clipboard_text.as_deref())
                } else {
                    String::new()
                };

                // Validate preview is valid JSON — if not, wrap
                let final_content = if serde_json::from_str::<serde_json::Value>(&content).is_ok() {
                    content
                } else {
                    serde_json::to_string_pretty(&serde_json::Value::String(content.clone()))
                        .unwrap_or(content)
                };
                if write_mode == "append" && out_path.exists() {
                    // Append to JSON array if file already contains array or object
                    let existing = std::fs::read_to_string(&out_path).unwrap_or_default();
                    if let Ok(existing_val) = serde_json::from_str::<serde_json::Value>(&existing) {
                        let new_val: serde_json::Value = serde_json::from_str(&final_content)
                            .unwrap_or(serde_json::Value::String(final_content.clone()));
                        let merged = match existing_val {
                            serde_json::Value::Array(mut arr) => {
                                arr.push(new_val);
                                serde_json::Value::Array(arr)
                            }
                            other => serde_json::Value::Array(vec![other, new_val]),
                        };
                        if let Ok(pretty) = serde_json::to_string_pretty(&merged) {
                            let _ = std::fs::write(&out_path, pretty);
                        } else {
                            let _ = std::fs::write(&out_path, final_content);
                        }
                    } else {
                        let _ = std::fs::write(&out_path, final_content);
                    }
                } else {
                    let _ = std::fs::write(&out_path, final_content);
                }
                if let Some(var) = &step.variable {
                    vars.insert(
                        format!("{var}_path"),
                        out_path.to_string_lossy().to_string(),
                    );
                }
                return Ok(StepRecovery::Direct);
            }
            // txt fallback (original logic but with dir handling)
            let content_raw = if let Some(var) = &step.variable {
                vars.get(var).cloned().unwrap_or_default()
            } else if let Some(v) = step.value.as_ref() {
                substitute_vars(v, vars, clipboard_text.as_deref())
            } else {
                vars.values().next().cloned().unwrap_or_default()
            };
            let content = content_raw;
            if write_mode == "append" && out_path.exists() {
                let mut existing = std::fs::read_to_string(&out_path).unwrap_or_default();
                if !existing.is_empty() && !existing.ends_with('\n') {
                    existing.push('\n');
                }
                existing.push_str(&content);
                let _ = std::fs::write(&out_path, existing);
            } else {
                let _ = std::fs::write(&out_path, content.as_bytes());
            }
            if let Some(var) = &step.variable {
                vars.insert(
                    format!("{var}_path"),
                    out_path.to_string_lossy().to_string(),
                );
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::ClipboardCopy => {
            if !run_opts.map(clipboard_allowed).unwrap_or(true) {
                return Err(KeresError::new(
                    "MCP_PERMISSION_DENIED",
                    crate::errors::ErrorCategory::Security,
                    "workflow authority does not allow OS clipboard access (outside the workspace)",
                ));
            }
            // Source: a picked element (GetText), the user's current text
            // selection on the page (falls back to page text when nothing
            // is highlighted), or the whole page. Always lands on the OS
            // clipboard and in `_clipboard`; an optional variable keeps it
            // for later steps too.
            let source = step
                .meta
                .get("copySource")
                .map(|s| s.as_str())
                .unwrap_or("element");
            // A saved highlight re-selects the exact captured range (the
            // highlight visibly returns); otherwise the live selection is
            // read, falling back to page text. Frame highlights re-select
            // inside their recorded iframe (meta copyFrame, newest) or the
            // step-level frame selector (older frame picks).
            let saved: Option<(String, String, Option<String>)> = if source == "selection" {
                match (step.meta.get("copySelector"), step.meta.get("copyText")) {
                    (Some(sel), Some(txt)) if !txt.trim().is_empty() => {
                        let frame = step
                            .meta
                            .get("copyFrame")
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .or_else(|| {
                                step.frame_selector
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string)
                            });
                        Some((sel.clone(), txt.clone(), frame))
                    }
                    _ => None,
                }
            } else {
                None
            };
            let text: Option<String> = if source == "selection" || source == "page" {
                let script = if source == "page" {
                    "(() => { const t = document.body ? document.body.innerText : ''; return (t || '').slice(0, 15000); })()".to_string()
                } else if let Some((sel, txt, frame)) = saved.clone() {
                    selection_rehighlight_script(&sel, &txt, frame.as_deref())
                } else {
                    "(() => { try { const s = window.getSelection ? window.getSelection().toString() : ''; if (s && s.trim()) return s.slice(0, 15000); } catch (e) {} const t = document.body ? document.body.innerText : ''; return (t || '').slice(0, 15000); })()".to_string()
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: AutomationOperation::Evaluate {
                        page_id: page_id.to_string(),
                        script: script.to_string(),
                    },
                })?;
                // A failed read must surface its real error (missing frame,
                // dead page) — never masquerade as "no source". The message
                // keeps the error code, so the healing ladder engages.
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(format!(
                        "copy step: {}",
                        failed_action_message(&res, "the page read failed")
                    )));
                }
                res.data.map(|d| evaluate_text(&d))
            } else if let Some(target) = target_for(step) {
                let op = AutomationOperation::GetText {
                    page_id: page_id.to_string(),
                    target,
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(format!(
                        "copy step: {}",
                        failed_action_message(&res, "the element read failed")
                    )));
                }
                res.data.map(|d| evaluate_text(&d))
            } else {
                None
            };
            match text {
                Some(t) if t.trim() == FRAME_BLOCKED_SENTINEL => {
                    return Err(KeresError::invalid_argument(
                        "copy step: the saved highlight lives in a frame this page won't share (cross-origin) — re-save it as a picked element",
                    ));
                }
                Some(t) if !t.trim().is_empty() => {
                    let _ = write_clipboard(&t);
                    vars.insert("_clipboard".to_string(), t.clone());
                    if let Some(name) = step.variable.as_ref().filter(|n| !n.trim().is_empty()) {
                        vars.insert(name.trim().to_string(), t);
                    }
                }
                Some(_) => {
                    return Err(KeresError::invalid_argument(if saved.is_some() {
                        "copy step: the saved highlight is not on this page anymore — re-save it in the step editor (or switch to live selection)"
                    } else {
                        "copy step found no text — highlight text on the page first (or pick an element / whole page)"
                    }));
                }
                None => {
                    return Err(KeresError::invalid_argument(
                        "copy step needs a source — pick an element or choose highlighted text / whole page",
                    ));
                }
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::ClipboardPaste => {
            if !run_opts.map(clipboard_allowed).unwrap_or(true) {
                return Err(KeresError::new(
                    "MCP_PERMISSION_DENIED",
                    crate::errors::ErrorCategory::Security,
                    "workflow authority does not allow OS clipboard access (outside the workspace)",
                ));
            }
            // Source is the OS clipboard, falling back to a {{variable}}
            // baked into the step value. Destination: a picked element, the
            // currently focused field, or straight into a variable (no page
            // interaction at all).
            let raw_clip = clipboard_for(run_opts).unwrap_or_default();
            let text = if raw_clip.is_empty() {
                step.value
                    .as_ref()
                    .map(|v| substitute_vars(v, vars, None))
                    .unwrap_or_default()
            } else {
                raw_clip
            };
            if text.is_empty() {
                return Err(KeresError::invalid_argument(
                    "paste step: clipboard is empty — copy something first or set a {{variable}} value",
                ));
            }
            let dest = step
                .meta
                .get("pasteDest")
                .map(|s| s.as_str())
                .unwrap_or("focused");
            if dest == "variable" {
                let name = step
                    .variable
                    .as_ref()
                    .or_else(|| step.meta.get("variable"))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                match name {
                    Some(n) => {
                        vars.insert(n, text);
                    }
                    None => {
                        return Err(KeresError::invalid_argument(
                            "paste step needs a variable name to save into",
                        ));
                    }
                }
                return Ok(StepRecovery::Direct);
            }
            if dest == "element" {
                match target_for(step) {
                    Some(target) => {
                        let op = AutomationOperation::Fill {
                            page_id: page_id.to_string(),
                            target,
                            value: text,
                        };
                        automation.execute(crate::automation::model::AutomationRequest {
                            session_id: session_id.to_string(),
                            action_id: None,
                            operation: op,
                        })?;
                    }
                    None => {
                        return Err(KeresError::invalid_argument(
                            "paste step: pick the element to paste into (or choose the focused field / a variable)",
                        ));
                    }
                }
                return Ok(StepRecovery::Direct);
            }
            let target = target_for(step).unwrap_or(ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "body".to_string(),
                },
            });
            let op = AutomationOperation::InsertText {
                page_id: page_id.to_string(),
                text: text.clone(),
            };
            let res = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation: op,
            });
            if res.is_err() {
                let op2 = AutomationOperation::Fill {
                    page_id: page_id.to_string(),
                    target,
                    value: text,
                };
                automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op2,
                })?;
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Upload => {
            let raw = resolve(step.value.as_ref()).unwrap_or_default();
            let path = resolve_replay_upload_path(storage, &raw)?;
            if let Some(target) = target_for(step) {
                let op = AutomationOperation::SetInputFiles {
                    page_id: page_id.to_string(),
                    target,
                    files: vec![path],
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if res.status != crate::automation::model::ActionStatus::Completed {
                    return Err(KeresError::internal(
                        res.error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "upload failed".to_string()),
                    ));
                }
            }
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Delete => {
            // Sandbox-first deletion: only the AI workspace and the
            // extracts temp dir are eligible. Anything else (absolute
            // paths elsewhere, escapes, directories) is refused honestly —
            // a replay step must never become a data-loss footgun. The
            // editor verifies with the user before the step is even added.
            let raw = step
                .meta
                .get("filePath")
                .or_else(|| step.meta.get("path"))
                .or_else(|| step.meta.get("fileName"))
                .cloned()
                .or_else(|| step.value.clone())
                .unwrap_or_default();
            let raw = resolve(Some(&raw)).unwrap_or_default();
            if raw.trim().is_empty() {
                return Err(KeresError::invalid_argument("delete step has no file"));
            }
            let io_storage = storage.ok_or_else(|| {
                KeresError::storage("workspace storage is unavailable for this delete step")
            })?;
            let canonical = crate::agent::workspace::resolve_legacy_workspace_path(
                &io_storage.ai_files_dir,
                &raw,
                true,
            )
            .map_err(|_| {
                KeresError::invalid_argument(format!(
                    "delete step: file not found inside the workspace '{raw}'"
                ))
            })?;
            if !canonical.is_file() {
                return Err(KeresError::invalid_argument(
                    "delete step removes files only — folders are left alone",
                ));
            }
            let mode = step.meta.get("mode").map(|s| s.as_str()).unwrap_or("whole");
            if mode == "whole" {
                std::fs::remove_file(&canonical).map_err(|e| {
                    KeresError::internal(format!("delete step could not remove file: {e}"))
                })?;
                log::info!(
                    "human playback: delete step removed '{}'",
                    canonical.display()
                );
                return Ok(StepRecovery::Direct);
            }
            // Content modes (first / last / nth): drop one line, element,
            // or data row and write the file back. Same sandbox as whole.
            let nth: usize = step
                .meta
                .get("line")
                .and_then(|s| s.parse().ok())
                .unwrap_or(1);
            let ext = canonical
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let format = step
                .meta
                .get("format")
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| match ext.as_str() {
                    "json" => "json".to_string(),
                    "csv" => "csv".to_string(),
                    "xlsx" | "xls" => "xlsx".to_string(),
                    _ => "txt".to_string(),
                });
            if format == "xlsx" {
                let mut rows: Vec<Vec<String>> = Vec::new();
                if let Ok(mut wb) = calamine::open_workbook_auto(canonical.as_path()) {
                    if let Some(Ok(range)) = wb.worksheet_range_at(0) {
                        for r in range.rows() {
                            rows.push(r.iter().map(|c| c.to_string()).collect());
                        }
                    }
                }
                match remove_table_row(&rows, mode, nth) {
                    Some(kept) => {
                        let mut workbook = rust_xlsxwriter::Workbook::new();
                        let sheet = workbook.add_worksheet();
                        for (r_idx, row) in kept.iter().enumerate().take(5000) {
                            for (c_idx, val) in row.iter().enumerate() {
                                let _ = sheet.write_string(r_idx as u32, c_idx as u16, val);
                            }
                        }
                        workbook.save(canonical.as_path()).map_err(|e| {
                            KeresError::internal(format!("delete step could not rewrite file: {e}"))
                        })?;
                    }
                    None => {
                        return Err(KeresError::invalid_argument(
                            "delete step: nothing to remove — the file has no data rows left",
                        ));
                    }
                }
            } else {
                let content = std::fs::read_to_string(&canonical).map_err(|e| {
                    KeresError::internal(format!("delete step could not read file: {e}"))
                })?;
                let next = if format == "json" {
                    remove_json_element(&content, mode, nth)
                        .or_else(|| remove_text_line(&content, mode, nth))
                } else if format == "csv" {
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    if let Ok(mut rdr) = csv::ReaderBuilder::new()
                        .has_headers(false)
                        .from_reader(content.as_bytes())
                        .into_records()
                        .collect::<Result<Vec<_>, _>>()
                    {
                        for rec in rdr.drain(..) {
                            rows.push(rec.iter().map(|f| f.to_string()).collect());
                        }
                    }
                    remove_table_row(&rows, mode, nth).map(|kept| {
                        let mut buf = Vec::new();
                        {
                            let mut wtr = csv::WriterBuilder::new()
                                .has_headers(false)
                                .from_writer(&mut buf);
                            for row in &kept {
                                let _ = wtr.write_record(row);
                            }
                            let _ = wtr.flush();
                        }
                        String::from_utf8_lossy(&buf).to_string()
                    })
                } else {
                    remove_text_line(&content, mode, nth)
                };
                match next {
                    Some(updated) => {
                        std::fs::write(&canonical, updated).map_err(|e| {
                            KeresError::internal(format!("delete step could not rewrite file: {e}"))
                        })?;
                    }
                    None => {
                        return Err(KeresError::invalid_argument(
                            "delete step: nothing to remove — the file is empty or the line is out of range",
                        ));
                    }
                }
            }
            log::info!(
                "human playback: delete step removed {mode} from '{}'",
                canonical.display()
            );
            return Ok(StepRecovery::Direct);
        }
        HumanStepKind::Screenshot => {
            use crate::automation::model::{ScreenshotFormat, ScreenshotMode, ScreenshotOptions};
            let storage = storage.ok_or_else(|| {
                KeresError::internal(
                    "screenshot step needs saved-file storage in this replay context",
                )
            })?;
            let format = match step
                .meta
                .get("format")
                .map(|value| value.to_ascii_lowercase())
                .as_deref()
            {
                Some("jpeg") | Some("jpg") => ScreenshotFormat::Jpeg,
                _ => ScreenshotFormat::Png,
            };
            let mode = match step
                .meta
                .get("mode")
                .map(|value| value.to_ascii_lowercase())
                .as_deref()
            {
                Some("full") | Some("fullpage") | Some("full_page") => ScreenshotMode::FullPage,
                Some("element") => ScreenshotMode::Element,
                _ => ScreenshotMode::Viewport,
            };
            let quality = step
                .meta
                .get("quality")
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|value| (1..=100).contains(value));
            let operation = if mode == ScreenshotMode::Element {
                let locator = step.locator.clone().or_else(|| {
                    step.selector.as_ref().map(|selector| Locator::Css {
                        selector: selector.clone(),
                    })
                });
                match locator {
                    Some(locator) => AutomationOperation::ScreenshotElement {
                        page_id: page_id.to_string(),
                        target: ElementTarget::Locator { locator },
                        format,
                        quality,
                    },
                    None => {
                        log::warn!(
                            "human playback: screenshot step {} asked for an element but has no target; using the viewport",
                            step.seq
                        );
                        AutomationOperation::Screenshot {
                            page_id: page_id.to_string(),
                            options: ScreenshotOptions {
                                mode: ScreenshotMode::Viewport,
                                format,
                                quality,
                                full_page: false,
                            },
                        }
                    }
                }
            } else {
                AutomationOperation::Screenshot {
                    page_id: page_id.to_string(),
                    options: ScreenshotOptions {
                        mode,
                        format,
                        quality,
                        full_page: mode == ScreenshotMode::FullPage,
                    },
                }
            };
            let result = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation,
            })?;
            if result.status != crate::automation::model::ActionStatus::Completed {
                return Err(KeresError::internal(format!(
                    "screenshot step {} failed: {}",
                    step.seq,
                    result
                        .error
                        .as_ref()
                        .map(|error| error.message.clone())
                        .unwrap_or_else(|| "the browser returned no screenshot".to_string())
                )));
            }
            let data: crate::automation::model::ScreenshotData =
                serde_json::from_value(result.data.ok_or_else(|| {
                    KeresError::internal("screenshot step returned no image data")
                })?)
                .map_err(|error| {
                    KeresError::internal(format!("screenshot data was unreadable: {error}"))
                })?;
            let rel = save_recorder_screenshot(storage, step, &data)?;
            if let Some(variable) = step
                .variable
                .as_deref()
                .or_else(|| step.meta.get("variable").map(String::as_str))
                .filter(|name| !name.trim().is_empty())
            {
                vars.insert(variable.to_string(), rel.clone());
            }
            log::info!(
                "human playback: screenshot step {} saved {} ({}x{})",
                step.seq,
                rel,
                data.width,
                data.height
            );
            return Ok(StepRecovery::Direct);
        }
        // Handled by the replay loop itself (close tabs + restart from step 1).
        HumanStepKind::Restart => return Ok(StepRecovery::Direct),
        HumanStepKind::Loop | HumanStepKind::EndLoop => {
            // Repeat blocks steer the top-level loop; inside an If
            // action there is no block stack to steer — say so instead
            // of silently skipping the repetition.
            return Err(KeresError::invalid_argument(
                    "repeat blocks only work at the top level of a recording — move the Repeat/End repeat steps out of the If action",
                ));
        }
    };

    let op = match op {
        Some(op) => op,
        None => {
            return Err(KeresError::invalid_argument(format!(
                "step {} ({:?}) has no target element — a selector or locator is required",
                step.seq, step.kind,
            )));
        }
    };

    // Optional settle pause ("let the page settle first"). Covers pages that
    // mount content late at replay time. Bounded so a misconfigured recording
    // cannot stall a run for long.
    let settle_ms = StepResilience::effective(step).settle_before_ms.min(10_000);
    if settle_ms > 0 {
        std::thread::sleep(Duration::from_millis(settle_ms));
    }

    // Auto-wait for the target element before acting. A human flow is
    // recorded on a rendered page; at replay the same page may still be
    // mounting (SPA after navigate/tab_open). Waiting here makes replay
    // reliable without adding explicit wait steps to recordings.
    if op_needs_target(&op) && !StepResilience::effective(step).skip_if_missing {
        // Frame targets wait on their inner locator: the engine's selector
        // resolution already falls back into child frames, so the wait
        // covers iframe elements without a frame-scoped wait operation.
        let inner_locator = |target: ElementTarget| match target {
            ElementTarget::Locator { locator } => Some(locator),
            ElementTarget::Frame { locator, .. } => Some(locator),
            _ => None,
        };
        let mut primary_wait_ok = true;
        if let Some(locator) = target_for(step).and_then(inner_locator) {
            if let Some(run) = run_opts {
                // Narrated, cancellable slices: one 30s wait is 30s of dead
                // UI with a Stop button that cannot act. Six 5s slices end
                // early on success and stop within seconds on cancel.
                run.emit(
                    "healing",
                    format!(
                        "Step {}: waiting up to {}s for the target to attach - the run continues on its own, or stop it any time.",
                        step.seq,
                        AUTO_WAIT_TIMEOUT_MS / 1000
                    ),
                    Some(step),
                    None,
                    None,
                    None,
                );
                let slices = AUTO_WAIT_TIMEOUT_MS.div_ceil(5_000);
                let mut last_err: Option<KeresError> = None;
                for _ in 0..slices {
                    if let Some(stop) = cancelled_at(Some(run)) {
                        return Err(stop);
                    }
                    let wait = AutomationOperation::WaitForSelector {
                        page_id: page_id.to_string(),
                        locator: locator.clone(),
                        state: WaitForSelectorState::Attached,
                        timeout_ms: Some(5_000),
                    };
                    match exec_automation(automation, session_id, wait, run_opts) {
                        // Only an attached target ends the slices early: a
                        // timed-out slice is an Ok result with a non-Completed
                        // status, and the full 30s budget still applies.
                        Ok(res)
                            if res.status == crate::automation::model::ActionStatus::Completed =>
                        {
                            last_err = None;
                            break;
                        }
                        Ok(res) => {
                            last_err = res.error.map(|dto| {
                                KeresError::internal(format!(
                                    "wait slice ended with {}: {}",
                                    dto.code, dto.message
                                ))
                            });
                        }
                        Err(e) => last_err = Some(e),
                    }
                }
                if let Some(e) = last_err {
                    primary_wait_ok = false;
                    log::info!(
                        "human playback auto-wait failed for step {}: {}",
                        step.seq,
                        e.message
                    );
                }
            } else if let Err(e) = exec_automation(
                automation,
                session_id,
                AutomationOperation::WaitForSelector {
                    page_id: page_id.to_string(),
                    locator,
                    state: WaitForSelectorState::Attached,
                    timeout_ms: Some(AUTO_WAIT_TIMEOUT_MS),
                },
                run_opts,
            ) {
                primary_wait_ok = false;
                log::info!(
                    "human playback auto-wait failed for step {}: {}",
                    step.seq,
                    e.message
                );
            }
        }
        // The primary form never attached (stale after a redesign, late
        // mount under the other identity): give the alternate form a brief
        // chance before the action tries primary first and retries below.
        // Skipped when the primary attached so a healthy step waits once.
        if !primary_wait_ok {
            if let Some(stop) = cancelled_at(run_opts) {
                return Err(stop);
            }
            if let Some(locator) = alternate_target_for(step).and_then(inner_locator) {
                let wait = AutomationOperation::WaitForSelector {
                    page_id: page_id.to_string(),
                    locator,
                    state: WaitForSelectorState::Attached,
                    timeout_ms: Some(ALT_WAIT_TIMEOUT_MS),
                };
                if let Err(e) = exec_automation(automation, session_id, wait, run_opts) {
                    log::info!(
                        "human playback alternate auto-wait failed for step {}: {}",
                        step.seq,
                        e.message
                    );
                }
            }
        }
    }
    // Helper: a response-timeout on a navigation is a soft success — the url was
    // dispatched but the engine's wait-for-complete never fired (common on Gecko
    // challenge pages). Treat as done so the rest of the flow can auto-wait for
    // its real target element. For other ops a timeout is still a hard failure.
    let is_navigate = matches!(op, AutomationOperation::Navigate { .. });
    // The attempt ladder below never re-enters: every path either yields a
    // recovery or returns. A labeled block expresses that directly (a `loop`
    // that never loops is a lint error, and the shape is clearer).
    let recovery: StepRecovery = 'attempt: {
        let res = match exec_automation(automation, session_id, op.clone(), run_opts) {
            Ok(r) => r,
            Err(e)
                if is_navigate
                    && (e.code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                        || e.code == "ENGINE_CDP_RESPONSE_TIMEOUT") =>
            {
                log::info!(
                    "human playback navigate soft-timeout at step {} — continuing",
                    step.seq
                );
                break 'attempt StepRecovery::Direct;
            }
            Err(e) => return Err(e),
        };
        if res.status == crate::automation::model::ActionStatus::Completed {
            break 'attempt StepRecovery::Direct;
        }
        let code = res.error.as_ref().map(|e| e.code.as_str()).unwrap_or("");
        // Navigate soft-timeout via result payload (some adapters surface it this way).
        if is_navigate
            && (code == "ENGINE_BIDI_RESPONSE_TIMEOUT" || code == "ENGINE_CDP_RESPONSE_TIMEOUT")
        {
            log::info!(
                "human playback navigate result timeout at step {} — continuing",
                step.seq
            );
            break 'attempt StepRecovery::Direct;
        }
        if code == "ELEMENT_NOT_FOUND" || code == "ELEMENT_STALE" {
            // Ladder rung 1: retry with the other locator form (semantic ↔
            // CSS). Either form can go stale while the other still resolves.
            // Narrated BEFORE the attempt: the attempt itself is the phase
            // users watched hang in silence on slow Gecko-family roundtrips.
            if let Some(alt) = alternate_target_for(step) {
                if let Some(run) = run_opts {
                    if let Some(stop) = cancelled_at(Some(run)) {
                        return Err(stop);
                    }
                    run.emit(
                        "healing",
                        format!(
                            "Step {}: the target moved - trying the other locator form…",
                            step.seq
                        ),
                        Some(step),
                        None,
                        None,
                        None,
                    );
                }
                let op_alt = retarget_op(op.clone(), alt);
                match exec_automation(automation, session_id, op_alt, run_opts) {
                    Ok(res_alt)
                        if res_alt.status == crate::automation::model::ActionStatus::Completed =>
                    {
                        log::info!(
                            "human playback step {} recovered via alternate locator",
                            step.seq
                        );
                        break 'attempt StepRecovery::AlternateLocator;
                    }
                    Ok(_) | Err(_) => {}
                }
            }
            // Deterministic regeneration matches identity against the
            // top-document snapshot: for iframe-recorded steps that match
            // would be a false friend (frame-local identity vs top-document
            // tree), so frame steps skip straight to scoped AI repair,
            // which keeps the iframe wrapper.
            let has_frame = step
                .frame_selector
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            if !has_frame {
                if let Some(run) = run_opts {
                    if let Some(stop) = cancelled_at(Some(run)) {
                        return Err(stop);
                    }
                    run.emit(
                        "healing",
                        format!("Step {}: trying a regenerated selector…", step.seq),
                        Some(step),
                        None,
                        None,
                        None,
                    );
                }
                if let Some(regen) = try_regenerate(automation, session_id, page_id, step) {
                    let op2 = match op.clone() {
                        AutomationOperation::Click {
                            page_id,
                            target: _,
                            click_count,
                        } => AutomationOperation::Click {
                            page_id,
                            target: regen,
                            click_count,
                        },
                        AutomationOperation::Fill {
                            page_id,
                            target: _,
                            value,
                        } => AutomationOperation::Fill {
                            page_id,
                            target: regen,
                            value,
                        },
                        AutomationOperation::TypeText {
                            page_id,
                            target: _,
                            text,
                        } => AutomationOperation::TypeText {
                            page_id,
                            target: regen,
                            text,
                        },
                        AutomationOperation::Press {
                            page_id,
                            target: _,
                            key,
                        } => AutomationOperation::Press {
                            page_id,
                            target: regen,
                            key,
                        },
                        _ => op.clone(),
                    };
                    let res2 = exec_automation(automation, session_id, op2, run_opts)?;
                    if res2.status == crate::automation::model::ActionStatus::Completed {
                        break 'attempt StepRecovery::Regenerated;
                    }
                    return Err(KeresError::internal(
                        res2.error
                            .map(|e| e.message)
                            .unwrap_or_else(|| "action failed after regeneration".to_string()),
                    ));
                }
            }
        }
        return Err(KeresError::internal(
            res.error
                .map(|e| format!("{}: {}", e.code, e.message))
                .unwrap_or_else(|| "action failed".to_string()),
        ));
    };
    // Inbuilt explicit wait: the action succeeded — navigation-class steps
    // settle the page before the run continues, so the NEXT step never races
    // the load. Best-effort and bounded; never fails a run.
    if op_triggers_replay_settle(&op) {
        settle_replay_page(automation, session_id, &op);
    }
    Ok(recovery)
}

/// Compact "what is on the page right now" excerpt for the repair model:
/// one `tag | role | name | text` line per element, capped so the prompt stays
/// small. Pure formatting over a snapshot value (testable without a browser).
fn format_snapshot_excerpt(data: &serde_json::Value, max_chars: usize) -> String {
    let mut out = String::new();
    let elements = data
        .get("elements")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for el in elements.iter().take(300) {
        let tag = el.get("tag").and_then(|v| v.as_str()).unwrap_or("");
        let role = el.get("role").and_then(|v| v.as_str()).unwrap_or("");
        let name = el
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| el.get("accessibleName").and_then(|v| v.as_str()))
            .unwrap_or("");
        let text = el.get("text").and_then(|v| v.as_str()).unwrap_or("");
        if tag.is_empty() && role.is_empty() && name.is_empty() && text.is_empty() {
            continue;
        }
        let line = format!(
            "{} | {} | {} | {}\n",
            tag.chars().take(24).collect::<String>(),
            role.chars().take(24).collect::<String>(),
            name.chars().take(60).collect::<String>(),
            text.chars().take(80).collect::<String>()
        );
        if out.len() + line.len() > max_chars {
            break;
        }
        out.push_str(&line);
    }
    out
}

/// Visible text of an iframe's document, addressed through the frame target
/// (the engines resolve inside the child browsing context, cross-origin
/// included). Empty when the frame is gone or unreadable — callers fall back
/// to top-document evidence. `pub(crate)` for the live smoke.
pub(crate) fn frame_text_excerpt(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    frame_selector: &str,
    max_chars: usize,
    run_opts: Option<&PlaybackRunOptions>,
) -> String {
    let target = ElementTarget::Frame {
        frame: Locator::Css {
            selector: frame_selector.to_string(),
        },
        locator: Locator::Css {
            selector: "body".to_string(),
        },
    };
    let text = exec_automation(
        automation,
        session_id,
        AutomationOperation::GetText {
            page_id: page_id.to_string(),
            target,
        },
        run_opts,
    )
    .ok()
    .filter(|res| res.status == crate::automation::model::ActionStatus::Completed)
    .and_then(|res| res.data)
    .and_then(|data| data.as_str().map(str::to_string))
    .unwrap_or_default();
    if text.chars().count() <= max_chars {
        return text;
    }
    format!("{}…", text.chars().take(max_chars).collect::<String>())
}

/// Scoped AI repair: one model call asks for a fresh CSS selector for the
/// step's recorded identity, given what is actually on the page now. Returns
/// the sanitized selector (or `None`: no provider, call failed, unusable
/// output — callers treat `None` as "repair unavailable" and fail honestly")
/// plus the call's billed usage for the run's totals. At most one call per
/// step; the per-run budget is enforced by the caller.
fn ai_repair_selector(
    ai_manager: &std::sync::Arc<crate::agent::manager::AiProviderManager>,
    step: &HumanStep,
    page_url: &str,
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    run_opts: Option<&PlaybackRunOptions>,
) -> (Option<String>, Vec<UsageSlice>) {
    use crate::automation::model::SnapshotLimits;
    let no_usage = Vec::new();
    // What is on the page now (small snapshot — repair needs candidates, not detail).
    let op = AutomationOperation::Snapshot {
        page_id: page_id.to_string(),
        limits: Some(SnapshotLimits {
            max_elements: 300,
            max_text_length: 120,
            interactive_only: true,
            visible_only: false,
        }),
    };
    let excerpt = exec_automation(automation, session_id, op, run_opts)
        .ok()
        .and_then(|res| res.data)
        .map(|data| format_snapshot_excerpt(&data, 3000))
        .unwrap_or_default();
    // Frame steps: the top-document snapshot NEVER contains the element, so
    // without this the model guesses blind (the recurring "AI's selector
    // didn't work" on iframe copy steps). The frame's own text comes back
    // through the frame target — engines evaluate inside the child context,
    // so this works cross-origin where contentDocument would throw.
    let frame_sel = step
        .frame_selector
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let frame_text = frame_sel
        .map(|frame| frame_text_excerpt(automation, session_id, page_id, frame, 1500, run_opts))
        .unwrap_or_default();
    if excerpt.is_empty() && frame_text.is_empty() {
        return (None, no_usage);
    }
    let status = ai_manager.status();
    let Some(chosen) = status.iter().find(|s| s.configured).cloned() else {
        return (None, no_usage);
    };
    let model = chosen
        .models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let (Some(conn), Some(adapter)) = (
        ai_manager
            .connection_for_run(chosen.provider_id, &model)
            .ok(),
        ai_manager.adapter(chosen.provider_id).ok(),
    ) else {
        return (None, no_usage);
    };
    let action = format!("{:?}", step.kind).to_lowercase();
    // Frame-recorded steps keep their iframe wrapper on retry, so the model
    // must reply with the selector INSIDE the iframe — never a top-document
    // path, which would resolve to the wrong element (or nothing). When the
    // iframe's text was readable it is quoted verbatim: the model proposes
    // against the real document instead of guessing.
    let frame_note = match frame_sel {
        Some(frame) if !frame_text.is_empty() => format!(
            " The element lives INSIDE the iframe matching `{frame}`. That iframe's visible text is:\n---\n{frame_text}\n---\n\
             Reply with the CSS selector as seen from inside that iframe's document, choosing the element \
             whose text or link matches the recorded identity below."
        ),
        Some(frame) => format!(
            " The element lives INSIDE the iframe matching `{frame}`: reply with the CSS selector \
             as seen from inside that iframe's document."
        ),
        None => String::new(),
    };
    let user = format!(
        "Page: {page_url}\nA recorded browser step ({action}) can no longer find its element. \
         The element was recorded as: tag={} role={} name={} text={} old selector={}\n\
          Elements on the page now (tag | role | name | text):\n{excerpt}\n\
          Reply with exactly one CSS selector for that element and nothing else. \
          Use only standard CSS (no :contains() or other non-standard pseudo-classes).{frame_note}",
        step.tag.as_deref().unwrap_or(""),
        step.role.as_deref().unwrap_or(""),
        step.name.as_deref().unwrap_or(""),
        step.text.as_deref().unwrap_or(""),
        step.selector.as_deref().unwrap_or(""),
    );
    let req = crate::agent::provider::ChatRequest {
        model: model.clone(),
        system: "You repair a broken web-automation locator. Reply with exactly one CSS selector and nothing else. No quotes, no markdown, no explanation. Only standard CSS that works in document.querySelector — never jQuery extensions like :contains().".to_string(),
        messages: vec![crate::agent::provider::ChatMessage::user(user)],
        tools: Vec::new(),
        max_tokens: 200,
        temperature: Some(0.0),
        timeout_secs: Some(30),
    };
    let mut usage = ModelUsage::default();
    let text = match adapter.complete(&conn, req) {
        Ok(resp) => {
            usage.note(resp.input_tokens, resp.output_tokens);
            resp.text.unwrap_or_default()
        }
        Err(_) => String::new(),
    };
    let usage = vec![UsageSlice {
        provider: chosen.provider_id.as_str().to_string(),
        model,
        usage,
    }];
    let Some(selector) = crate::agent::repair::sanitize_selector(&text) else {
        return (None, usage);
    };
    // The sanitizer is static — a reply can still be unparseable in practice.
    // Probe the syntax live before spending the retry: a "bad" verdict skips
    // a doomed attempt (and its SCRIPT_ERROR) so the run stops with the
    // honest "AI could not find the target" line instead. A probe that
    // itself fails never invents failure — the retry proceeds.
    let probe = AutomationOperation::Evaluate {
        page_id: page_id.to_string(),
        script: selector_syntax_probe_script(&selector),
    };
    match automation.execute(crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation: probe,
    }) {
        Ok(res)
            if res.status == crate::automation::model::ActionStatus::Completed
                && res.data.as_ref().map(evaluate_text).as_deref() == Some("bad") =>
        {
            log::warn!(
                "human playback: AI repair produced an unparseable selector ({selector}) — skipping the retry"
            );
            (None, usage)
        }
        _ => (Some(selector), usage),
    }
}

fn try_regenerate(
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
) -> Option<ElementTarget> {
    use crate::automation::model::SnapshotLimits;
    let op = AutomationOperation::Snapshot {
        page_id: page_id.to_string(),
        limits: Some(SnapshotLimits {
            max_elements: 2000,
            max_text_length: 500,
            interactive_only: false,
            visible_only: false,
        }),
    };
    let res = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op,
        })
        .ok()?;
    let data = res.data?;
    let snapshot: crate::automation::model::PageSnapshot = serde_json::from_value(data).ok()?;
    let identity = crate::agent::recording::RefSelector {
        ref_id: "hrec".to_string(),
        selector: step.selector.clone().unwrap_or_default(),
        tag: step.tag.clone(),
        role: step.role.clone(),
        name: step.name.clone(),
        text: step.text.clone(),
        locator_kind: crate::agent::recording::LocatorKind::classify(
            &step.selector.clone().unwrap_or_default(),
        ),
    };
    let selector =
        crate::agent::recording::find_element_by_identity(&snapshot.elements, &identity)?;
    Some(ElementTarget::Locator {
        locator: Locator::Css { selector },
    })
}

/// The live-log line for a stop requested mid-step: identical to the
/// between-steps stop so the frontend renders one consistent story.
fn emit_run_cancelled(options: &PlaybackRunOptions, index: usize, total: usize) {
    log::info!("human playback: stopped by the user at step {index}");
    options.emit(
        "cancelled",
        "Stopped — the run was cancelled.".to_string(),
        None,
        Some(index),
        Some(total),
        Some(false),
    );
}

#[allow(clippy::too_many_arguments)]
pub fn playback_recording_with_ai(
    recording: &HumanRecording,
    automation: &Arc<AutomationManager>,
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    ai_manager: Option<std::sync::Arc<crate::agent::manager::AiProviderManager>>,
    seed_vars: &HashMap<String, String>,
    composio: Option<Arc<ComposioManager>>,
    storage: Option<crate::storage::StoragePaths>,
    options: &PlaybackRunOptions,
) -> HumanPlaybackResult {
    // Pre-seeded variables (e.g. MCP `workflow_replay` overrides) behave as
    // if a SetVariable step ran before step 1: references resolve, extracts
    // overwrite them.
    let mut vars: HashMap<String, String> = seed_vars.clone();
    // Empty ids are the internal sentinel for a LOCAL run (file/script/
    // variable/page-blind AI steps). The shared API keeps live callers
    // unchanged; browserless commands pass empty session/page ids.
    let live = !session_id.trim().is_empty() && !initial_page_id.trim().is_empty();
    let workspace_id = storage.as_ref().map(|paths| paths.workspace_id.clone());
    // Billed usage for every model call this run makes (AI steps + scoped
    // repairs), per answering model. Empty = fully free run.
    let mut usage_log = UsageLog::default();
    // Tab name → page_id registry. TabOpen steps register the name they created so
    // later TabSwitch / TabClose resolve by exact name instead of guessing via
    // URL/title substring (which previously could switch to / close the wrong tab).
    let mut tab_names: HashMap<String, String> = HashMap::new();
    let mut page_id = initial_page_id.to_string();
    let mut completed = 0usize;
    let mut failed_step: Option<u32> = None;
    let mut error: Option<String> = None;
    // Interventions applied during this run (AI repairs + optional skips).
    let mut ai_fixes: Vec<AiFixRecord> = Vec::new();
    // Per-AI-step captures for post-replay promotion. Built into verdicts
    // only on full success — a failed run's actions are not a proven plan.
    let mut ai_runs: Vec<crate::human::promote::AiRunCapture> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    // Scoped-AI-repair budget: old recordings and drafts get the default.
    let fix_budget = effective_ai_fix_budget(recording);
    let mut fixes_used = 0u32;
    // Paid job calls, shared by every AI step of THIS run: the same job with
    // the same inputs is charged once per run, not once per step.
    let run_jobs = RunJobLedger::default();
    let json_contracts = parse_json_contracts(&recording.steps);
    let env = ReplayEnv {
        automation,
        sessions,
        session_id,
        initial_page_id,
        live,
        storage: storage.as_ref(),
        ai: ai_manager.as_deref(),
        composio: composio.as_deref(),
        profile_id: &recording.profile_id,
        options,
    };

    let refresh_page = |current: &str, sessions: &SessionManager| -> String {
        if !live {
            return current.to_string();
        }
        if let Ok(pages) = sessions.list_pages(session_id) {
            if pages.iter().any(|p| p.page_id == current) {
                return current.to_string();
            }
        }
        // Stay on the current page even when it is momentarily absent from
        // the model (census flap, churn-closed strays shrinking the list).
        // Adopting "whatever tab is left" once hijacked a replay onto a
        // stranger blank tab after churn closed its siblings. Acting on the
        // wrong page is worse than an honest miss — and the model re-syncs
        // on the next step.
        current.to_string()
    };

    // The `restart` step closes every tab this run opened (except the initial
    // page), resets to the first step, and replays from the start — the profile
    // and its session stay open. A cap prevents an accidental infinite loop.
    let mut restart_count = 0usize;
    // Open repeat blocks (Loop → EndLoop) plus a run-wide iteration budget
    // so a never-false while-loop stops loudly instead of hanging.
    let mut loop_stack: Vec<LoopFrame> = Vec::new();
    let mut loop_iterations_total: u64 = 0;
    let mut step_idx = 0usize;

    options.emit(
        "started",
        format!(
            "Replaying “{}” — {} step{}",
            recording.name,
            recording.steps.len(),
            if recording.steps.len() == 1 { "" } else { "s" }
        ),
        None,
        None,
        Some(recording.steps.len()),
        None,
    );
    while step_idx < recording.steps.len() {
        // User stop: end loudly between steps (never mid-action) so a
        // cancelled run is distinguishable from a failed one.
        if options.cancelled() {
            log::info!(
                "human playback: stopped by the user at step {}",
                step_idx + 1
            );
            options.emit(
                "cancelled",
                "Stopped — the run was cancelled.".to_string(),
                None,
                Some(step_idx + 1),
                Some(recording.steps.len()),
                Some(false),
            );
            failed_step = None;
            error = Some(REPLAY_STOPPED_MSG.to_string());
            break;
        }
        let step = &recording.steps[step_idx];
        if run_is_paused(&options.run_id) {
            if let Some(paths) = storage.as_ref() {
                write_replay_checkpoint(
                    paths,
                    &options.run_id,
                    step_idx,
                    step.seq,
                    recording.steps.len(),
                    &page_id,
                    "paused",
                );
            }
            options.emit(
                "healing",
                format!(
                    "Step {}/{}: paused ? resume to continue",
                    step_idx + 1,
                    recording.steps.len()
                ),
                Some(step),
                Some(step_idx + 1),
                Some(recording.steps.len()),
                None,
            );
            let mut announced_resume = false;
            while run_is_paused(&options.run_id) {
                if options.cancelled() {
                    break;
                }
                if !announced_resume {
                    announced_resume = true;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            if options.cancelled() {
                failed_step = None;
                error = Some(REPLAY_STOPPED_MSG.to_string());
                break;
            }
            if let Some(paths) = storage.as_ref() {
                write_replay_checkpoint(
                    paths,
                    &options.run_id,
                    step_idx,
                    step.seq,
                    recording.steps.len(),
                    &page_id,
                    "resumed",
                );
            }
            options.emit(
                "healing",
                format!("Step {}/{}: resumed", step_idx + 1, recording.steps.len()),
                Some(step),
                Some(step_idx + 1),
                Some(recording.steps.len()),
                None,
            );
        }
        if let Some(authority) = options.authority.as_ref() {
            if let Err(message) = authority.check_step(step, true) {
                failed_step = Some(step.seq);
                error = Some(format!("workflow authority: {message}"));
                break;
            }
        }
        page_id = refresh_page(&page_id, sessions);
        log::info!(
            "human playback: step {}/{} kind={:?} seq={}",
            step_idx + 1,
            recording.steps.len(),
            step.kind,
            step.seq
        );
        options.emit(
            "step",
            format!(
                "Step {}/{}: {}",
                step_idx + 1,
                recording.steps.len(),
                describe_step_for_user(step)
            ),
            Some(step),
            Some(step_idx + 1),
            Some(recording.steps.len()),
            None,
        );

        if step.kind == HumanStepKind::Restart {
            match perform_restart(
                sessions,
                session_id,
                initial_page_id,
                &mut page_id,
                &mut tab_names,
                &mut completed,
                &mut restart_count,
            ) {
                Ok(()) => {
                    step_idx = 0;
                    continue;
                }
                Err(message) => {
                    failed_step = Some(step.seq);
                    error = Some(message);
                    break;
                }
            }
        }

        // Repeat blocks steer `step_idx` directly (Restart precedent):
        // control steps never reach the action match and never inflate
        // `completed`. Unreadable while-conditions count as not-met.
        if step.kind == HumanStepKind::Loop || step.kind == HumanStepKind::EndLoop {
            let seq = step.seq;
            // `vars` travels as an argument (not a capture) so the same
            // map can also pass mutably to the loop enter/exit calls below.
            let mut eval = |cond: &super::recording::HumanCondition,
                            live_vars: &HashMap<String, String>| {
                eval_condition(
                    automation,
                    sessions,
                    session_id,
                    &page_id,
                    cond,
                    live_vars,
                    Some(options),
                )
                .unwrap_or(false)
            };
            let next = if step.kind == HumanStepKind::Loop {
                let io_root = storage
                    .as_ref()
                    .map(|paths| paths.ai_files_dir.clone())
                    .unwrap_or_else(|| std::env::temp_dir().join("keres-unavailable-workspace"));
                if step.meta.get("loopMode").map(String::as_str) == Some("dom") {
                    loop_enter_dom(
                        &recording.steps,
                        step_idx,
                        &mut loop_stack,
                        &mut vars,
                        automation,
                        session_id,
                        &page_id,
                    )
                } else {
                    loop_enter(
                        &recording.steps,
                        step_idx,
                        &mut loop_stack,
                        &mut vars,
                        &io_root,
                        &mut eval,
                    )
                }
            } else {
                loop_exit(
                    step_idx,
                    seq,
                    &mut loop_stack,
                    &mut loop_iterations_total,
                    &mut vars,
                    &mut eval,
                )
            };
            match next {
                Ok(next_idx) => {
                    step_idx = next_idx;
                    continue;
                }
                Err(message) => {
                    failed_step = Some(seq);
                    error = Some(message);
                    break;
                }
            }
        }

        match step.kind {
            HumanStepKind::Notify => {
                let seq = step.seq;
                let Some(spec) = step.alert.as_ref() else {
                    failed_step = Some(seq);
                    error = Some("this alert step has no message configured".to_string());
                    break;
                };
                // Name the real missing values before rendering. Checking the
                // rendered text with `contains("{{")` was both vague and prone
                // to false positives when a saved value itself contained
                // braces. The raw template is the authoritative contract.
                let mut missing = find_unresolved_placeholders(&spec.title, &vars);
                for name in find_unresolved_placeholders(&spec.message, &vars) {
                    if !missing.contains(&name) {
                        missing.push(name);
                    }
                }
                if !missing.is_empty() {
                    let list = missing
                        .iter()
                        .map(|name| match suggest_placeholder(name, &vars) {
                            Some(similar) => {
                                format!("{{{{{name}}}}} (did you mean {{{{{similar}}}}})")
                            }
                            None => format!("{{{{{name}}}}}"),
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    log::warn!(
                        "human playback: alert step {} has no value for {}",
                        seq,
                        list
                    );
                    if spec.stop_on_failure {
                        failed_step = Some(seq);
                        error = Some(format!(
                            "the alert references values this run does not have: {list}. Add the step that creates them or remove them from the alert."
                        ));
                        break;
                    }
                    // Non-critical alerts still send their readable part. This
                    // keeps an older watch useful even when one captured page
                    // value was never persisted instead of silently losing the
                    // whole notification or failing the task.
                    log::warn!("human playback: alert step {seq} will omit the missing values");
                    warnings.push(format!("Alert step {seq} omitted missing values: {list}"));
                }
                let clipboard = if clipboard_allowed(options) {
                    read_clipboard()
                } else {
                    None
                };
                let title = if missing.is_empty() {
                    substitute_vars(&spec.title, &vars, clipboard.as_deref())
                } else {
                    substitute_vars_lossy(&spec.title, &vars, clipboard.as_deref())
                };
                let message = if missing.is_empty() {
                    substitute_vars(&spec.message, &vars, clipboard.as_deref())
                } else {
                    substitute_vars_lossy(&spec.message, &vars, clipboard.as_deref())
                };
                if title.trim().is_empty() && message.trim().is_empty() {
                    log::warn!("human playback: alert step {seq} has no readable content");
                    completed += 1;
                    step_idx += 1;
                    continue;
                }
                if title.contains("{{") || message.contains("{{") {
                    let message = "the alert has an unreadable value; remove the stray {{ from its title or message"
                        .to_string();
                    if spec.stop_on_failure {
                        failed_step = Some(seq);
                        error = Some(message);
                        break;
                    }
                    log::warn!("human playback: alert step {seq} skipped: {message}");
                    completed += 1;
                    step_idx += 1;
                    continue;
                }
                let rendered = crate::tasks::alert::AlertStep {
                    title,
                    message,
                    ..spec.clone()
                };
                let ctx = crate::tasks::alert::AlertContext {
                    task_id: vars.get("task_id").map(String::as_str),
                    task_name: &recording.name,
                    step_seq: Some(seq),
                    workspace_id: workspace_id.as_deref(),
                    run_id: Some(options.run_id.as_str()),
                };
                match crate::tasks::alert::send_alert_step_detailed(
                    &rendered,
                    &ctx,
                    env.composio,
                    options.alert_sink.as_deref(),
                ) {
                    Ok(failures) => {
                        for failure in failures {
                            warnings.push(format!("Alert step {seq}: {failure}"));
                        }
                        completed += 1;
                        step_idx += 1;
                        continue;
                    }
                    Err(error_value) => {
                        failed_step = Some(seq);
                        error = Some(error_value.message);
                        break;
                    }
                }
            }
            HumanStepKind::App => {
                // Explicit App node (ADR-074): deterministic connector call,
                let seq = step.seq;
                let clipboard = clipboard_for(Some(options));
                // no model. Inputs are mapped in `meta.arguments` and resolved
                // against live variables. The existing connector dispatcher
                // enforces connection, entitlement, scope, and destructive
                // action rules.
                let slug = step
                    .meta
                    .get("toolSlug")
                    .map(|raw| substitute_vars(raw, &vars, clipboard.as_deref()))
                    .unwrap_or_default();
                if slug.trim().is_empty() {
                    failed_step = Some(seq);
                    error = Some("this app step has no action selected".to_string());
                    break;
                }
                let args = step
                    .meta
                    .get("arguments")
                    .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                    .unwrap_or_else(|| serde_json::json!({}));
                let args = substitute_json_vars(&args, &vars, clipboard.as_deref());
                let mut payload = serde_json::json!({
                    "tool_slug": slug,
                    "arguments": args,
                });
                if let Some(account) = step
                    .meta
                    .get("connectedAccountId")
                    .filter(|value| !value.trim().is_empty())
                {
                    payload["connected_account_id"] = serde_json::json!(account);
                }
                let call = crate::agent::provider::NormalizedToolCall {
                    id: format!("app_{seq}"),
                    name: RECORDER_EXECUTE_TOOL.to_string(),
                    arguments: payload,
                    thought_signature: None,
                };
                let allow_destructive = step
                    .meta
                    .get("allowDestructive")
                    .map(|value| value == "true")
                    .unwrap_or(false);
                let output = execute_recorder_connector_tool_with_storage(
                    env.composio,
                    env.storage,
                    &call,
                    allow_destructive,
                );
                if !output.starts_with("done:") {
                    failed_step = Some(seq);
                    error = Some(format!(
                        "the app action did not complete: {}",
                        output.chars().take(240).collect::<String>()
                    ));
                    break;
                }
                let result = output
                    .strip_prefix("done: ")
                    .unwrap_or(output.as_str())
                    .to_string();
                if let Some(variable) = step
                    .variable
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .or_else(|| step.meta.get("outputVariable").map(String::as_str))
                {
                    vars.insert(variable.to_string(), result);
                }
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::Ai => {
                let goto_targets: Vec<u32> = recording.steps.iter().map(|s| s.seq).collect();
                let flow = flow_overview(&recording.steps, step.seq);
                let effect = {
                    let mut state = ReplayState {
                        vars: &mut vars,
                        page_id: &mut page_id,
                        tab_names: &mut tab_names,
                        completed: &mut completed,
                        restart_count: &mut restart_count,
                        usage: &mut usage_log,
                        ai_fixes: &mut ai_fixes,
                        ai_runs: &mut ai_runs,
                        run_jobs: &run_jobs,
                        json_contracts: &json_contracts,
                    };
                    run_ai_step(
                        &env,
                        &mut state,
                        step,
                        StepPlace::TopLevel,
                        Some(&flow),
                        Some(&goto_targets),
                    )
                };
                match effect {
                    Ok(StepEffect::Continue) => {
                        completed += 1;
                        step_idx += 1;
                        continue;
                    }
                    Ok(StepEffect::Goto(target)) => {
                        match recording
                            .steps
                            .iter()
                            .position(|candidate| candidate.seq == target)
                        {
                            Some(idx) => {
                                completed += 1;
                                step_idx = idx;
                                continue;
                            }
                            None => {
                                log::warn!(
                                    "human playback: AI step {} jumped to unknown step {target} — answering as text",
                                    step.seq
                                );
                            }
                        }
                        completed += 1;
                        step_idx += 1;
                        continue;
                    }
                    Err(failure) => {
                        failed_step = Some(step.seq);
                        error = Some(failure.message);
                        break;
                    }
                }
            }
            HumanStepKind::TabOpen => {
                match open_replay_tab(
                    automation,
                    sessions,
                    session_id,
                    &mut page_id,
                    &mut tab_names,
                    &vars,
                    step,
                    Some(options),
                ) {
                    Ok(()) => {
                        completed += 1;
                    }
                    Err(e) => {
                        failed_step = Some(step.seq);
                        error = Some(e.message);
                        break;
                    }
                }
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabSwitch => {
                switch_replay_tab(sessions, session_id, &mut page_id, &tab_names, &vars, step);
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabClose => {
                close_replay_tab(
                    sessions,
                    session_id,
                    &mut page_id,
                    &mut tab_names,
                    &vars,
                    step,
                );
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::If => {
                if let Some(cond) = &step.condition {
                    let timeout = Duration::from_millis(cond.timeout_ms.clamp(500, 60_000));
                    let start = Instant::now();
                    let mut satisfied = false;
                    // A challenge probe costs a round-trip and a wait costs
                    // the human budget — probe at most once per If step; a
                    // cleared challenge re-checks through the normal loop.
                    let mut challenge_checked = false;
                    // The first check runs bare: instant passes stay a single
                    // log line, and only a real wait narrates itself (a
                    // polling Conditions step with no output was the
                    // recurring "not responding" report).
                    let mut announced_wait = false;
                    let mut cond_cancelled = false;
                    loop {
                        if options.cancelled() {
                            cond_cancelled = true;
                            break;
                        }
                        match eval_condition(
                            automation,
                            sessions,
                            session_id,
                            &page_id,
                            cond,
                            &vars,
                            Some(options),
                        ) {
                            Ok(true) => {
                                satisfied = true;
                                break;
                            }
                            Ok(false) => {
                                if !announced_wait && start.elapsed() < timeout {
                                    announced_wait = true;
                                    options.emit(
                                        "healing",
                                        format!(
                                            "Step {}/{}: checking the condition (up to {}s) — the run continues on its own, or stop it any time.",
                                            step_idx + 1,
                                            recording.steps.len(),
                                            timeout.as_secs().max(1),
                                        ),
                                        Some(step),
                                        Some(step_idx + 1),
                                        Some(recording.steps.len()),
                                        None,
                                    );
                                }
                                if !challenge_checked {
                                    challenge_checked = true;
                                    match wait_for_condition_challenge(
                                        automation,
                                        sessions,
                                        session_id,
                                        &page_id,
                                        cond,
                                        step.seq,
                                        recording.steps.len(),
                                        options,
                                    ) {
                                        ConditionChallenge::Stop(message) => {
                                            failed_step = Some(step.seq);
                                            error = Some(message);
                                            break;
                                        }
                                        // Clear (no challenge) or Recheck
                                        // (cleared) — the loop re-checks.
                                        ConditionChallenge::Clear | ConditionChallenge::Recheck => {
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                log::warn!(
                                    "human playback condition at step {}: {}",
                                    step.seq,
                                    e.message
                                );
                            }
                        }
                        if start.elapsed() >= timeout {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(700));
                    }
                    // A stop requested mid-poll ends the step as cancelled —
                    // never run branches/otherwise on a cancelled check.
                    if cond_cancelled || options.cancelled() {
                        emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                        failed_step = None;
                        error = Some(REPLAY_STOPPED_MSG.to_string());
                        break;
                    }
                    // Multi-branch Conditions steps carry meta.branches:
                    // each check runs once, top to bottom, first match wins,
                    // Otherwise actions run when nothing matches.
                    if let Some(branches_raw) = step.meta.get("branches") {
                        let branches = match parse_condition_branches(Some(branches_raw)) {
                            Ok(b) => b,
                            Err(e) => {
                                failed_step = Some(step.seq);
                                error = Some(format!(
                                    "conditions at step {} are not valid: {e}",
                                    step.seq
                                ));
                                break;
                            }
                        };
                        let else_actions: Vec<HumanStep> = step
                            .meta
                            .get("elseActions")
                            .and_then(|raw| serde_json::from_str(raw).ok())
                            .unwrap_or_default();
                        let stop_if_none = step
                            .meta
                            .get("stopIfNone")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true"));
                        let mut matched: Option<(usize, &[HumanStep])> = None;
                        // At most two passes: a challenge blocking every
                        // element check waits once for a human, then all
                        // branches re-check on the real page. A page with no
                        // challenge evaluates once — otherwise-actions must
                        // not pay a probe round-trip per branch.
                        let mut challenge_pass = false;
                        loop {
                            // Stops bite between passes: a pass is N branch
                            // reads, each up to two engine round-trips.
                            if options.cancelled() {
                                emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                                failed_step = None;
                                error = Some(REPLAY_STOPPED_MSG.to_string());
                                break;
                            }
                            for (bi, branch) in branches.iter().enumerate() {
                                match eval_condition(
                                    automation,
                                    sessions,
                                    session_id,
                                    &page_id,
                                    &branch.condition,
                                    &vars,
                                    Some(options),
                                ) {
                                    Ok(true) => {
                                        log::info!(
                                            "human playback: conditions at step {} matched check {} of {}",
                                            step.seq,
                                            bi + 1,
                                            branches.len()
                                        );
                                        matched = Some((bi, &branch.actions));
                                        break;
                                    }
                                    Ok(false) => {}
                                    Err(e) => {
                                        log::warn!(
                                            "human playback conditions at step {}: {}",
                                            step.seq,
                                            e.message
                                        );
                                    }
                                }
                            }
                            if matched.is_some() || challenge_pass {
                                break;
                            }
                            challenge_pass = true;
                            let representative = branches
                                .iter()
                                .map(|b| &b.condition)
                                .find(|c| c.source == super::recording::ConditionSource::Element);
                            let Some(rep) = representative else {
                                break;
                            };
                            match wait_for_condition_challenge(
                                automation,
                                sessions,
                                session_id,
                                &page_id,
                                rep,
                                step.seq,
                                recording.steps.len(),
                                options,
                            ) {
                                // No challenge — the miss is genuine.
                                ConditionChallenge::Clear => break,
                                // Cleared — second pass re-checks everything.
                                ConditionChallenge::Recheck => {}
                                ConditionChallenge::Stop(message) => {
                                    failed_step = Some(step.seq);
                                    error = Some(message);
                                    break;
                                }
                            }
                            if failed_step.is_some() {
                                break;
                            }
                        }
                        // A challenge-blocked check stops honestly above —
                        // never fall through to otherwise-actions on a lie.
                        // A mid-pass stop lands here with failed_step unset,
                        // so the stop message itself is the guard.
                        if failed_step.is_some() || error.as_deref() == Some(REPLAY_STOPPED_MSG) {
                            break;
                        }
                        match matched {
                            Some((_bi, actions)) => {
                                let mut state = ReplayState {
                                    vars: &mut vars,
                                    page_id: &mut page_id,
                                    tab_names: &mut tab_names,
                                    completed: &mut completed,
                                    restart_count: &mut restart_count,
                                    usage: &mut usage_log,
                                    ai_fixes: &mut ai_fixes,
                                    ai_runs: &mut ai_runs,
                                    run_jobs: &run_jobs,
                                    json_contracts: &json_contracts,
                                };
                                let (restart, fatal) =
                                    run_branch_actions(&env, &mut state, step.seq, actions);
                                if let Some(message) = fatal {
                                    if message == REPLAY_STOPPED_MSG {
                                        emit_run_cancelled(
                                            options,
                                            step_idx + 1,
                                            recording.steps.len(),
                                        );
                                        failed_step = None;
                                    } else {
                                        failed_step = Some(step.seq);
                                    }
                                    error = Some(message);
                                    break;
                                }
                                if restart {
                                    step_idx = 0;
                                    continue;
                                }
                            }
                            None if !else_actions.is_empty() => {
                                let mut state = ReplayState {
                                    vars: &mut vars,
                                    page_id: &mut page_id,
                                    tab_names: &mut tab_names,
                                    completed: &mut completed,
                                    restart_count: &mut restart_count,
                                    usage: &mut usage_log,
                                    ai_fixes: &mut ai_fixes,
                                    ai_runs: &mut ai_runs,
                                    run_jobs: &run_jobs,
                                    json_contracts: &json_contracts,
                                };
                                let (restart, fatal) =
                                    run_branch_actions(&env, &mut state, step.seq, &else_actions);
                                if let Some(message) = fatal {
                                    if message == REPLAY_STOPPED_MSG {
                                        emit_run_cancelled(
                                            options,
                                            step_idx + 1,
                                            recording.steps.len(),
                                        );
                                        failed_step = None;
                                    } else {
                                        failed_step = Some(step.seq);
                                    }
                                    error = Some(message);
                                    break;
                                }
                                if restart {
                                    step_idx = 0;
                                    continue;
                                }
                            }
                            None if stop_if_none => {
                                failed_step = Some(step.seq);
                                error = Some(format!("no condition matched at step {}", step.seq));
                                break;
                            }
                            None => {
                                log::info!(
                                    "human playback: no condition matched at step {} — carrying on",
                                    step.seq
                                );
                            }
                        }
                        completed += 1;
                        step_idx += 1;
                        continue;
                    }
                    // A challenge-blocked check stops honestly in the wait
                    // loop above — never treat it as merely "not satisfied".
                    if failed_step.is_some() {
                        break;
                    }
                    if !satisfied {
                        let action = cond.else_action.as_deref().unwrap_or("continue");
                        if action == "fail" {
                            failed_step = Some(step.seq);
                            error = Some(format!(
                                "condition not met within {}ms at step {}",
                                cond.timeout_ms, step.seq
                            ));
                            break;
                        }
                    } else {
                        // Condition met — run any then-do action steps (serialized JSON in condition.then_do)
                        let steps_json: Vec<HumanStep> = match cond.then_do.as_ref() {
                            None => Vec::new(),
                            Some(actions_raw) => match serde_json::from_str(actions_raw) {
                                Ok(steps) => steps,
                                Err(e) => {
                                    log::warn!(
                                            "human playback: then-do actions at step {} are not valid steps: {}",
                                            step.seq,
                                            e
                                        );
                                    Vec::new()
                                }
                            },
                        };
                        let mut state = ReplayState {
                            vars: &mut vars,
                            page_id: &mut page_id,
                            tab_names: &mut tab_names,
                            completed: &mut completed,
                            restart_count: &mut restart_count,
                            usage: &mut usage_log,
                            ai_fixes: &mut ai_fixes,
                            ai_runs: &mut ai_runs,
                            run_jobs: &run_jobs,
                            json_contracts: &json_contracts,
                        };
                        let (restart_requested, fatal) =
                            run_branch_actions(&env, &mut state, step.seq, &steps_json);
                        if let Some(message) = fatal {
                            if message == REPLAY_STOPPED_MSG {
                                emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                                failed_step = None;
                            } else {
                                failed_step = Some(step.seq);
                            }
                            error = Some(message);
                            break;
                        }
                        if restart_requested {
                            if failed_step.is_some() {
                                break;
                            }
                            step_idx = 0;
                            continue;
                        }
                    }
                    completed += 1;
                } else {
                    completed += 1;
                }
                step_idx += 1;
                continue;
            }
            _ => {}
        }

        match execute_step(
            automation,
            sessions,
            session_id,
            &page_id,
            step,
            &mut vars,
            storage.as_ref(),
            Some(options),
            &mut Vec::new(),
        ) {
            Ok(recovery) => {
                // Deterministic recovery is healing too — narrate it, or a
                // recovered run is indistinguishable from a clean pass and
                // users conclude (fairly) that healing never runs.
                emit_recovered(options, step_idx + 1, recording.steps.len(), step, recovery);
                completed += 1;
            }
            Err(first) => {
                // A stop requested mid-step ends here as cancelled, never as
                // a failure — the rung checks inside execute_step surface it
                // as ACTION_CANCELLED.
                if first.code == "ACTION_CANCELLED" || options.cancelled() {
                    emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                    failed_step = None;
                    error = Some(REPLAY_STOPPED_MSG.to_string());
                    break;
                }
                let resilience = StepResilience::effective(step);
                // Transient navigation race: one quick retry — unless the step
                // says to stop immediately.
                let mut err = first;
                if !options.cancelled()
                    && !matches!(resilience.on_stuck, OnStuck::Stop)
                    && (err.message.contains("ERR_ABORTED")
                        || err.message.contains("NAVIGATION_FAILED"))
                {
                    std::thread::sleep(Duration::from_millis(800));
                    match execute_step(
                        automation,
                        sessions,
                        session_id,
                        &page_id,
                        step,
                        &mut vars,
                        storage.as_ref(),
                        Some(options),
                        &mut Vec::new(),
                    ) {
                        Ok(_) => {
                            completed += 1;
                            step_idx += 1;
                            continue;
                        }
                        Err(e2) => err = e2,
                    }
                }
                // Wrong-tab adoption: both locator forms missed HERE, but the
                // target may live on another open tab (a dropped Switch-tabs
                // step, a popup that stole the flow). One unique hit moves
                // the run there and retries; otherwise the ladder below
                // continues on this page.
                if is_missing_target_error(err.code, err.message.as_str())
                    && adopt_tab_with_target(
                        automation,
                        sessions,
                        session_id,
                        &mut page_id,
                        step,
                        options,
                    )
                {
                    match execute_step(
                        automation,
                        sessions,
                        session_id,
                        &page_id,
                        step,
                        &mut vars,
                        storage.as_ref(),
                        Some(options),
                        &mut Vec::new(),
                    ) {
                        Ok(recovery) => {
                            emit_recovered(
                                options,
                                step_idx + 1,
                                recording.steps.len(),
                                step,
                                recovery,
                            );
                            completed += 1;
                            step_idx += 1;
                            continue;
                        }
                        Err(e2) => {
                            if e2.code == "ACTION_CANCELLED" || options.cancelled() {
                                emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                                failed_step = None;
                                error = Some(REPLAY_STOPPED_MSG.to_string());
                                break;
                            }
                            err = e2;
                        }
                    }
                }
                let mut missing = is_missing_target_error(err.code, err.message.as_str());
                // Rung 0 — verification challenge: when the target is missing
                // because the page shows a human check (Cloudflare, captcha),
                // NO amount of selector healing can help — the page itself is
                // wrong. Keres never solves these itself; it waits for the
                // human in the open browser, then retries on the real page.
                if missing {
                    if let Some(kind) = probe_challenge_page(automation, session_id, &page_id) {
                        let name = match kind {
                            ChallengeKind::Cloudflare => "a Cloudflare verification challenge",
                            ChallengeKind::Captcha => "a human-verification challenge",
                        };
                        if options.human_wait_secs > 0 {
                            options.emit(
                                "healing",
                                format!(
                                    "Step {}/{}: this page is showing {} — Keres never solves these itself. Solve it in the browser (up to {}s) and the run continues.",
                                    step_idx + 1,
                                    recording.steps.len(),
                                    name,
                                    options.human_wait_secs,
                                ),
                                Some(step),
                                Some(step_idx + 1),
                                Some(recording.steps.len()),
                                None,
                            );
                            match wait_for_challenge_to_clear(
                                automation,
                                sessions,
                                session_id,
                                &page_id,
                                options,
                                options.human_wait_secs,
                            ) {
                                ChallengeWait::Cleared => {
                                    options.emit(
                                        "healing",
                                        format!(
                                            "Step {}/{}: challenge cleared — continuing.",
                                            step_idx + 1,
                                            recording.steps.len()
                                        ),
                                        Some(step),
                                        Some(step_idx + 1),
                                        Some(recording.steps.len()),
                                        Some(true),
                                    );
                                    page_id = refresh_page(&page_id, sessions);
                                    match execute_step(
                                        automation,
                                        sessions,
                                        session_id,
                                        &page_id,
                                        step,
                                        &mut vars,
                                        storage.as_ref(),
                                        Some(options),
                                        &mut Vec::new(),
                                    ) {
                                        Ok(_) => {
                                            completed += 1;
                                            step_idx += 1;
                                            continue;
                                        }
                                        Err(e2) => {
                                            err = e2;
                                            missing = is_missing_target_error(
                                                err.code,
                                                err.message.as_str(),
                                            );
                                        }
                                    }
                                }
                                ChallengeWait::TimedOut => {
                                    failed_step = Some(step.seq);
                                    error = Some(format!(
                                        "Step {} can't reach its target: the page kept showing {} for {}s. Solve it in the profile browser, then replay — Keres never solves challenges itself.",
                                        step.seq,
                                        name,
                                        options.human_wait_secs,
                                    ));
                                    break;
                                }
                                ChallengeWait::Cancelled => {
                                    failed_step = None;
                                    error = Some(REPLAY_STOPPED_MSG.to_string());
                                    break;
                                }
                            }
                        } else {
                            failed_step = Some(step.seq);
                            error = Some(format!(
                                "Step {} can't reach its target: the page is showing {}. Solve it in the profile browser, then replay — Keres never solves challenges itself.",
                                step.seq, name,
                            ));
                            break;
                        }
                    }
                }
                // Rung 1 — optional step: a missing target skips instead of failing.
                if resilience.skip_if_missing && missing {
                    log::info!(
                        "human playback: step {} target missing — skipping optional step",
                        step.seq
                    );
                    options.emit(
                        "healing",
                        format!(
                            "Step {}/{}: target not on the page — skipping optional step.",
                            step_idx + 1,
                            recording.steps.len()
                        ),
                        Some(step),
                        Some(step_idx + 1),
                        Some(recording.steps.len()),
                        Some(true),
                    );
                    ai_fixes.push(AiFixRecord {
                        step_seq: step.seq,
                        kind: "skipped".to_string(),
                        detail: "Its target wasn't on the page, so this optional step was skipped."
                            .to_string(),
                    });
                    completed += 1;
                    step_idx += 1;
                    continue;
                }
                // Rung 2 — scoped AI repair: one model call for a fresh selector,
                // charged against the run's budget. Only for missing targets —
                // anything else (session, auth, bad args) fails honestly.
                if matches!(resilience.on_stuck, OnStuck::Auto) && missing {
                    if fixes_used >= fix_budget {
                        options.emit(
                            "healing",
                            format!(
                                "Step {}/{}: AI repair budget ({}) spent — stopping.",
                                step_idx + 1,
                                recording.steps.len(),
                                fix_budget,
                            ),
                            Some(step),
                            Some(step_idx + 1),
                            Some(recording.steps.len()),
                            Some(false),
                        );
                        failed_step = Some(step.seq);
                        error = Some(format!(
                            "Step {} failed ({}). The run's AI repair budget ({}) is spent — raise it in the workflow options or fix the step.",
                            step.seq, err.message, fix_budget
                        ));
                        break;
                    }
                    let Some(manager) = ai_manager.as_ref() else {
                        // No provider, no repair — say so plainly instead of
                        // stopping silently. This is the common "healing never
                        // runs" report: providers configured but none usable.
                        options.emit(
                            "healing",
                            format!(
                                "Step {}/{}: self-healing needs an AI provider — none is usable. Connect one under Workflows → AI providers.",
                                step_idx + 1,
                                recording.steps.len(),
                            ),
                            Some(step),
                            Some(step_idx + 1),
                            Some(recording.steps.len()),
                            Some(false),
                        );
                        failed_step = Some(step.seq);
                        error = Some(format!(
                            "{} — self-healing unavailable: no AI provider is usable. Connect one under Workflows → AI providers, then replay.",
                            err.message
                        ));
                        break;
                    };
                    if target_for(step).is_none() {
                        options.emit(
                            "healing",
                            format!(
                                "Step {}/{}: no target was recorded — nothing to heal.",
                                step_idx + 1,
                                recording.steps.len(),
                            ),
                            Some(step),
                            Some(step_idx + 1),
                            Some(recording.steps.len()),
                            Some(false),
                        );
                        failed_step = Some(step.seq);
                        error = Some(err.message.clone());
                        break;
                    }
                    // The model call below is the longest single block in a
                    // run — never start it with a stop already requested.
                    if options.cancelled() {
                        emit_run_cancelled(options, step_idx + 1, recording.steps.len());
                        failed_step = None;
                        error = Some(REPLAY_STOPPED_MSG.to_string());
                        break;
                    }
                    fixes_used += 1;
                    options.emit(
                        "healing",
                        format!(
                            "Step {}/{}: target not found — AI is looking for it on the page…",
                            step_idx + 1,
                            recording.steps.len(),
                        ),
                        Some(step),
                        Some(step_idx + 1),
                        Some(recording.steps.len()),
                        None,
                    );
                    let page_url = step.page_url.as_deref().unwrap_or("");
                    let (repaired, repair_usage) = ai_repair_selector(
                        manager,
                        step,
                        page_url,
                        automation,
                        session_id,
                        &page_id,
                        Some(options),
                    );
                    usage_log.merge(&repair_usage);
                    if let Some(selector) = repaired {
                        let mut retry = step.clone();
                        retry.selector = Some(selector);
                        retry.locator = None;
                        match execute_step(
                            automation,
                            sessions,
                            session_id,
                            &page_id,
                            &retry,
                            &mut vars,
                            storage.as_ref(),
                            Some(options),
                            &mut Vec::new(),
                        ) {
                            Ok(_) => {
                                log::info!(
                                    "human playback: AI repaired step {} with a new selector",
                                    step.seq
                                );
                                options.emit(
                                    "healing",
                                    format!(
                                        "Step {}/{}: AI found the target with a new selector.",
                                        step_idx + 1,
                                        recording.steps.len()
                                    ),
                                    Some(step),
                                    Some(step_idx + 1),
                                    Some(recording.steps.len()),
                                    Some(true),
                                );
                                ai_fixes.push(AiFixRecord {
                                    step_seq: step.seq,
                                    kind: "repaired".to_string(),
                                    detail: "AI found the target with a new selector after the recorded one broke.".to_string(),
                                });
                                completed += 1;
                                step_idx += 1;
                                continue;
                            }
                            Err(e2) => {
                                if e2.code == "ACTION_CANCELLED" || options.cancelled() {
                                    emit_run_cancelled(
                                        options,
                                        step_idx + 1,
                                        recording.steps.len(),
                                    );
                                    failed_step = None;
                                    error = Some(REPLAY_STOPPED_MSG.to_string());
                                    break;
                                }
                                options.emit(
                                    "healing",
                                    format!(
                                        "Step {}/{}: AI's selector didn't work — stopping.",
                                        step_idx + 1,
                                        recording.steps.len()
                                    ),
                                    Some(step),
                                    Some(step_idx + 1),
                                    Some(recording.steps.len()),
                                    Some(false),
                                );
                                err = e2;
                            }
                        }
                    } else {
                        options.emit(
                            "healing",
                            format!(
                                "Step {}/{}: AI could not find the target — stopping.",
                                step_idx + 1,
                                recording.steps.len()
                            ),
                            Some(step),
                            Some(step_idx + 1),
                            Some(recording.steps.len()),
                            Some(false),
                        );
                    }
                }
                // Honest stop — the error names the step and the cause.
                failed_step = Some(step.seq);
                error = Some(err.message.clone());
                break;
            }
        }
        step_idx += 1;
    }

    // Closing line for the live log: success names what the run produced
    // (usually the saved answer, e.g. a sheet link), a stop says so, and a
    // failure keeps its honest reason — the user never guesses.
    let stopped = error.as_deref() == Some(REPLAY_STOPPED_MSG);
    if !stopped {
        let summary = if failed_step.is_none() {
            match vars
                .get("output")
                .map(|v| progress_snippet(v, 120))
                .filter(|v| !v.is_empty())
            {
                Some(answer) => format!(
                    "Done — {completed} step{} completed. Result: {answer}",
                    if completed == 1 { "" } else { "s" }
                ),
                None => format!(
                    "Done — {completed} step{} completed.",
                    if completed == 1 { "" } else { "s" }
                ),
            }
        } else {
            format!(
                "Stopped at step {}: {}",
                failed_step.unwrap_or(0),
                error
                    .as_deref()
                    .map(|e| progress_snippet(e, 160))
                    .unwrap_or_default()
            )
        };
        options.emit(
            "finished",
            summary,
            None,
            Some(completed),
            Some(recording.steps.len()),
            Some(failed_step.is_none()),
        );
    }

    let usage = usage_log.slices();
    let (cost_micro_usd, cost_exact) = pricing::cost_slices(&usage);
    // Promotion verdicts are per AI subtask. A later failure never erases
    // proof from subtasks that completed successfully before it.
    let promotables = crate::human::promote::build_candidates(recording, &ai_runs, &vars);
    HumanPlaybackResult {
        completed,
        failed_step,
        error,
        variables: vars,
        ai_fixes,
        restarts: restart_count,
        final_page_id: page_id.clone(),
        usage,
        cost_micro_usd,
        cost_exact,
        promotables,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::model::{PageModel, PageState};

    fn page(id: &str, url: &str, title: &str) -> PageModel {
        PageModel {
            page_id: id.to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: url.to_string(),
            title: title.to_string(),
            state: PageState::Ready,
            created_at_ms: 0,
        }
    }

    fn pages() -> Vec<PageModel> {
        vec![
            page("p1", "https://example.com/home", "Example"),
            page("p2", "https://mail.example.com/inbox?id=99", "Inbox"),
            page("p3", "https://shop.example.com/items/abc123", "Product"),
        ]
    }

    fn meta(entries: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn ai_unavailable_message_names_the_fix() {
        assert!(AI_PROVIDER_REQUIRED_MSG.contains("Workflows"));
        assert!(AI_PROVIDER_REQUIRED_MSG.contains("replay"));
    }

    #[test]
    fn page_read_script_serves_text_and_html() {
        let text = page_read_script(false);
        assert!(text.contains("innerText"), "{text}");
        assert!(!text.contains("outerHTML"), "{text}");
        let html = page_read_script(true);
        assert!(html.contains("outerHTML"), "{html}");
        assert!(!html.contains("innerText"), "{html}");
    }

    #[test]
    fn sub_flow_allows_linear_steps_but_refuses_control_flow() {
        use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
        let step = |kind: HumanStepKind| HumanStep {
            dynamic: None,
            alert: None,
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
            url: None,
            variable: None,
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
        let flow = |kinds: Vec<HumanStepKind>| {
            let mut rec = HumanRecording::new("sub", "profile_1");
            rec.steps = kinds
                .into_iter()
                .enumerate()
                .map(|(i, kind)| {
                    let mut s = step(kind);
                    s.seq = (i + 1) as u32;
                    s
                })
                .collect();
            rec
        };
        // Linear page/data work (plus nested run steps) is fine.
        assert!(validate_sub_flow_steps(
            &flow(vec![
                HumanStepKind::Navigate,
                HumanStepKind::Click,
                HumanStepKind::Extract,
                HumanStepKind::Script,
                HumanStepKind::RunRecording,
            ]),
            "sub",
        )
        .is_ok());
        assert!(validate_sub_flow_steps(&flow(vec![]), "sub").is_ok());
        // Loops, conditions, AI and tab steps name the fix.
        for kind in [
            HumanStepKind::Loop,
            HumanStepKind::EndLoop,
            HumanStepKind::Restart,
            HumanStepKind::If,
            HumanStepKind::Ai,
            HumanStepKind::TabOpen,
            HumanStepKind::TabSwitch,
            HumanStepKind::TabClose,
        ] {
            let err = validate_sub_flow_steps(&flow(vec![kind.clone()]), "Login").unwrap_err();
            assert!(
                err.message.contains("sub-flows run linear"),
                "kind {kind:?} refused wrongly: {}",
                err.message
            );
            assert!(
                err.message.contains("Login"),
                "names the flow: {}",
                err.message
            );
        }
        assert_eq!(MAX_SUB_FLOW_DEPTH, 3);
    }

    #[test]
    fn syntax_probe_script_quotes_the_candidate() {
        let script = selector_syntax_probe_script("div.a > p");
        assert!(script.contains("document.querySelector"));
        assert!(script.contains("\"div.a > p\""));
        // No unwrap: the script itself never throws by construction.
        assert!(script.contains("catch"));
    }

    #[test]
    fn dynamic_target_script_is_shadow_aware_and_quotes_the_value() {
        let target = DynamicTarget {
            container_selector: "ul.feed >>> li".into(),
            action_selector: None,
            item_selector: None,
            key_attribute: "href".into(),
            value: "{{event_key}}".into(),
            match_mode: super::super::recording::DynamicMatchMode::Attribute,
        };
        let script =
            dynamic_target_script(&target, "https://example.test/a\"b", Some("iframe"), false);
        assert!(script.contains("__keresResolve"), "{script}");
        assert!(script.contains("__keresDeepAll"), "{script}");
        assert!(script.contains("target_ambiguous"), "{script}");
        assert!(script.contains("https://example.test/a\\\"b"), "{script}");
        assert!(script.contains("frame_not_found"), "{script}");
    }

    #[test]
    fn manual_dynamic_target_uses_the_first_current_item() {
        let target = DynamicTarget {
            container_selector: "#feed".into(),
            action_selector: None,
            item_selector: None,
            key_attribute: "href".into(),
            value: "{{event_key}}".into(),
            match_mode: super::super::recording::DynamicMatchMode::Attribute,
        };
        let script = dynamic_target_script(&target, "", None, true);
        assert!(script.contains("const manual = true"), "{script}");
        assert!(script.contains("visible[0] || matches[0]"), "{script}");
    }

    /// E2E fixture emitter: writes the exact resolver scripts the app uses so
    /// the Playwright harness can execute them against a real DOM. Ignored by
    /// default; run with `--ignored` and `KERES_DYNAMIC_SCRIPTS_OUT`.
    #[test]
    #[ignore]
    fn emit_dynamic_target_scripts_for_e2e() {
        let path = std::env::var("KERES_DYNAMIC_SCRIPTS_OUT")
            .unwrap_or_else(|_| "target/e2e/dynamic-target-scripts.js".to_string());
        let base = DynamicTarget {
            container_selector: "#feed".into(),
            action_selector: None,
            item_selector: None,
            key_attribute: "data-id".into(),
            value: "{{event_key}}".into(),
            match_mode: super::super::recording::DynamicMatchMode::Attribute,
        };
        let attribute = dynamic_target_script(&base, "b", None, false);
        let missing = dynamic_target_script(&base, "missing", None, false);
        let text = dynamic_target_script(
            &DynamicTarget {
                key_attribute: "text".into(),
                match_mode: super::super::recording::DynamicMatchMode::Text,
                ..base.clone()
            },
            "Beta",
            None,
            false,
        );
        let shadow = dynamic_target_script(
            &DynamicTarget {
                container_selector: "feed-list >>> #feed".into(),
                action_selector: None,
                ..base
            },
            "b",
            None,
            false,
        );
        let body = format!(
            "window.__KERES_DYNAMIC_SCRIPTS = {{\n  attribute: {},\n  missing: {},\n  text: {},\n  shadow: {}\n}};\n",
            serde_json::to_string(&attribute).unwrap(),
            serde_json::to_string(&missing).unwrap(),
            serde_json::to_string(&text).unwrap(),
            serde_json::to_string(&shadow).unwrap(),
        );
        if let Some(parent) = std::path::Path::new(&path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&path, body).expect("write dynamic target E2E script");
        println!("[dynamic-e2e] wrote {path}");
    }

    #[test]
    fn frame_locator_wraps_only_when_a_frame_is_recorded() {
        use crate::automation::model::Locator;
        let inner = Locator::Css {
            selector: "body".to_string(),
        };
        // No frame (or a blank one) — plain main-document locator, as before.
        assert!(matches!(
            wrap_frame_locator(None, inner.clone()),
            ElementTarget::Locator { .. }
        ));
        assert!(matches!(
            wrap_frame_locator(Some("  "), inner.clone()),
            ElementTarget::Locator { .. }
        ));
        // Recorded iframe — resolves inside the frame's document.
        match wrap_frame_locator(Some("iframe.mail"), inner) {
            ElementTarget::Frame { frame, locator } => {
                assert!(matches!(frame, Locator::Css { .. }));
                assert!(matches!(locator, Locator::Css { .. }));
            }
            ElementTarget::Locator { .. } => panic!("expected a frame target"),
            _ => panic!("unexpected target form"),
        }
    }

    #[test]
    fn challenge_detector_names_cloudflare_captcha_and_clean_pages() {
        // Cloudflare interstitial: the challenge-platform URL decides alone.
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/cdn-cgi/challenge-platform/h/b",
                "",
                "",
                &[]
            ),
            Some(ChallengeKind::Cloudflare)
        ));
        // Otherwise two independent signals are required (title + body).
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/",
                "Just a moment...",
                "performing security verification by cloudflare",
                &[]
            ),
            Some(ChallengeKind::Cloudflare)
        ));
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/",
                "Attention Required!",
                "cloudflare ray id",
                &[]
            ),
            Some(ChallengeKind::Cloudflare)
        ));
        // Turnstile frame + challenge title: widget plus context reads as a block.
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/",
                "Just a moment...",
                "loading",
                &["https://challenges.cloudflare.com/turnstile/v0/x".to_string()]
            ),
            Some(ChallengeKind::Cloudflare)
        ));
        // Expanded text challenges read from the page's own text.
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/form",
                "Contact",
                "please verify you are human to continue",
                &[]
            ),
            Some(ChallengeKind::Captcha)
        ));
        assert!(matches!(
            detect_challenge_page(
                "https://site.test/showcase",
                "Demo",
                "select all images with traffic lights",
                &["https://www.google.com/recaptcha/api.js".to_string()]
            ),
            Some(ChallengeKind::Captcha)
        ));
        // Quiet widgets are NOT blocks: a login form carrying reCAPTCHA (the
        // nairaland login shape) or Turnstile with a normal title and body
        // must never stall the run.
        assert_eq!(
            detect_challenge_page(
                "https://site.test/login",
                "Log in",
                "username password sign in",
                &["https://www.google.com/recaptcha/api.js".to_string()]
            ),
            None
        );
        assert_eq!(
            detect_challenge_page(
                "https://site.test/",
                "Login",
                "sign in",
                &["https://challenges.cloudflare.com/turnstile/v0/x".to_string()]
            ),
            None
        );
        // A failed probe (empty everything, e.g. a transient read miss on a
        // page titled "Just a moment...") is inconclusive, never a challenge.
        assert_eq!(detect_challenge_page("", "Just a moment...", "", &[]), None);
        assert_eq!(detect_challenge_page("", "", "", &[]), None);
        // Ordinary pages — including ones that merely mention security —
        // must never read as challenges (a false positive would stall runs
        // waiting for a human who has nothing to solve).
        assert_eq!(
            detect_challenge_page(
                "https://mail.test/inbox",
                "Inbox (3)",
                "Nairaland Forum <noreply@nairaland.com> registration",
                &[]
            ),
            None
        );
        assert_eq!(detect_challenge_page("about:blank", "", "", &[]), None);
    }

    #[test]
    fn failed_action_message_keeps_the_code_for_the_ladder() {
        use crate::automation::model::{ActionResult, ActionStatus};
        use crate::errors::{ErrorCategory, KeresErrorDto};
        let failed = ActionResult {
            action_id: "a".to_string(),
            status: ActionStatus::Failed,
            duration_ms: 1,
            data: None,
            error: Some(KeresErrorDto {
                code: "ELEMENT_NOT_FOUND".to_string(),
                category: ErrorCategory::Automation,
                message: "browser tab x has no target element".to_string(),
                context: None,
                recoverable: true,
            }),
        };
        let msg = failed_action_message(&failed, "fallback");
        // The code must survive in the message: is_missing_target_error
        // matches on it, which is what lets copy steps heal.
        assert!(msg.contains("ELEMENT_NOT_FOUND"));
        assert!(is_missing_target_error("INTERNAL", &msg));
        let empty = ActionResult {
            action_id: "a".to_string(),
            status: ActionStatus::Failed,
            duration_ms: 1,
            data: None,
            error: None,
        };
        assert_eq!(failed_action_message(&empty, "fallback"), "fallback");
    }

    // --- recorder "AI decides" ↔ Composio -----------------------------------

    struct RecorderStubClient;
    impl crate::integrations::composio::client::ComposioClient for RecorderStubClient {
        fn list_toolkits(
            &self,
            _: &str,
        ) -> Result<Vec<crate::integrations::composio::model::ToolkitInfo>, KeresError> {
            Ok(vec![])
        }
        fn list_tools(
            &self,
            _: &str,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<crate::integrations::composio::ToolInfo>, KeresError> {
            Ok(vec![crate::integrations::composio::ToolInfo {
                slug: "SLACK_SEND_MESSAGE".to_string(),
                toolkit: "slack".to_string(),
                name: "Send message".to_string(),
                description: "Send a message to a Slack channel".to_string(),
                input_schema: serde_json::json!({"required": ["channel", "text"]}),
                action_class: crate::integrations::composio::ToolActionClass::Write,
            }])
        }
        fn get_tool(
            &self,
            _: &str,
            slug: &str,
        ) -> Result<crate::integrations::composio::ToolInfo, KeresError> {
            if slug == "SLACK_SEND_MESSAGE" {
                return Ok(crate::integrations::composio::ToolInfo {
                    slug: slug.to_string(),
                    toolkit: "slack".to_string(),
                    name: "Send message".to_string(),
                    description: "Send a message to a Slack channel".to_string(),
                    input_schema: serde_json::json!({
                        "type": "object",
                        "properties": {
                            "channel": {"type": "string", "description": "Channel ID or name"},
                            "text": {"type": "string", "description": "Message text"},
                            "as_user": {"type": "boolean", "description": "Post as the user"}
                        },
                        "required": ["channel", "text"]
                    }),
                    action_class: crate::integrations::composio::ToolActionClass::Write,
                });
            }
            Err(KeresError::connector_not_found(format!("tool {slug}")))
        }
        fn execute(
            &self,
            _: &str,
            _: Option<&str>,
            request: &crate::integrations::composio::ExecuteRequest,
        ) -> Result<crate::integrations::composio::ExecuteResult, KeresError> {
            // Any EMPTY* action returns an explicitly empty collection:
            // exercises the empty-result tag + budget exemption without
            // touching the shared success shape every other test relies
            // on. Another returns success text mentioning "invalid": pins
            // that the success cache wins over the deterministic-failure
            // dead-set.
            let data = if request.tool_slug.contains("EMPTY") {
                serde_json::json!({"items": []})
            } else if request.tool_slug == "INVALIDWORD_PROBE" {
                serde_json::json!({"status": "invalid input ignored, still ok"})
            } else {
                serde_json::json!({"ok": true})
            };
            Ok(crate::integrations::composio::ExecuteResult {
                successful: true,
                data,
                error: None,
                error_code: None,
            })
        }
        fn list_accounts(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<crate::integrations::composio::ConnectedAccount>, KeresError> {
            Ok(vec![])
        }
        fn list_auth_configs(
            &self,
            _: &str,
            _: Option<&str>,
        ) -> Result<Vec<crate::integrations::composio::AuthConfig>, KeresError> {
            Ok(vec![])
        }
        fn create_managed_auth_config(
            &self,
            _: &str,
            _: &str,
        ) -> Result<crate::integrations::composio::AuthConfig, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn get_toolkit_auth(
            &self,
            _: &str,
            slug: &str,
        ) -> Result<crate::integrations::composio::model::ToolkitAuth, KeresError> {
            Err(KeresError::connector_not_found(format!("toolkit {slug}")))
        }
        fn create_custom_auth_config(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<crate::integrations::composio::AuthConfig, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn create_account_with_key(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &str,
            _: &[(String, String)],
        ) -> Result<crate::integrations::composio::ConnectedAccount, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        #[cfg(test)]
        fn debug_raw(
            &self,
            _: &str,
            _: &str,
            _: &str,
            _: Option<serde_json::Value>,
        ) -> Result<serde_json::Value, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn create_link(
            &self,
            _: &str,
            _: &str,
            _: &str,
        ) -> Result<crate::integrations::composio::model::LinkSession, KeresError> {
            Err(KeresError::connector_invalid_request("unused"))
        }
        fn delete_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn set_account_status(&self, _: &str, _: &str, _: bool) -> Result<(), KeresError> {
            Ok(())
        }
        fn revoke_account(&self, _: &str, _: &str) -> Result<(), KeresError> {
            Ok(())
        }
    }

    fn recorder_manager_with_key() -> ComposioManager {
        let manager = ComposioManager::new(
            Arc::new(crate::network::credential_store::InMemoryCredentialStore::new()),
            Arc::new(RecorderStubClient),
        );
        manager.set_api_key("sk-test-key-123").unwrap();
        manager
    }

    fn recorder_call(
        name: &str,
        arguments: serde_json::Value,
    ) -> crate::agent::provider::NormalizedToolCall {
        crate::agent::provider::NormalizedToolCall {
            id: "call_1".to_string(),
            name: name.to_string(),
            arguments,
            thought_signature: None,
        }
    }

    #[test]
    fn recorder_tools_stay_off_without_a_key() {
        // No manager (MCP path) and no saved key both mean the old
        // text-only behavior — never phantom tools.
        assert!(recorder_connector_tools(None).is_empty());
        let bare = ComposioManager::new(
            Arc::new(crate::network::credential_store::InMemoryCredentialStore::new()),
            Arc::new(RecorderStubClient),
        );
        assert!(recorder_connector_tools(Some(&bare)).is_empty());
        let keyed = recorder_manager_with_key();
        let specs = recorder_connector_tools(Some(&keyed));
        assert_eq!(specs.len(), 3);
        assert!(specs.iter().any(|s| s.name == RECORDER_LIST_TOOLS_TOOL));
        assert!(specs.iter().any(|s| s.name == RECORDER_GET_TOOL_TOOL));
        assert!(specs.iter().any(|s| s.name == RECORDER_EXECUTE_TOOL));
    }

    #[test]
    fn recorder_dispatch_lists_and_runs_through_the_boundary() {
        let manager = recorder_manager_with_key();
        let listed = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_LIST_TOOLS_TOOL,
                serde_json::json!({"toolkit": "slack"}),
            ),
            false,
        );
        assert!(listed.contains("SLACK_SEND_MESSAGE"));
        assert!(listed.contains("[write]"));
        // Required inputs travel so the model passes them instead of
        // guessing — this is what makes every tool actually usable.
        assert!(listed.contains("needs(channel, text)"));
        let ran = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            ),
            false,
        );
        assert!(ran.starts_with("done:"));
    }

    #[test]
    fn recorder_tool_list_covers_big_toolkits() {
        // Apify ships 113 actions: a 50-cut hid the actor-run tools and
        // the model concluded "no scraping action exists" after listing
        // twice. Filtered lists must show the whole toolkit.
        let tools: Vec<crate::integrations::composio::ToolInfo> = (0..210)
            .map(|index| crate::integrations::composio::ToolInfo {
                slug: format!("APIFY_TOOL_{index:03}"),
                toolkit: "apify".to_string(),
                name: String::new(),
                description: "An Apify action".to_string(),
                input_schema: serde_json::Value::Null,
                action_class: crate::integrations::composio::ToolActionClass::Write,
            })
            .collect();
        let preview = recorder_tool_list_preview(&tools);
        assert!(preview.contains("APIFY_TOOL_000"));
        assert!(preview.contains("APIFY_TOOL_199"));
        assert!(!preview.contains("APIFY_TOOL_200"));
        assert!(preview.contains("… 10 more"));
    }

    #[test]
    fn recorder_tool_schema_renders_inputs_with_types() {
        // Apify-shaped schema: required actor id plus an input object the
        // list never shows. The model must see formats, not just names.
        let tool = crate::integrations::composio::ToolInfo {
            slug: "APIFY_ACT_RUN_SYNC_GET_DATASET_ITEMS_GET".to_string(),
            toolkit: "apify".to_string(),
            name: String::new(),
            description: "Run an Actor synchronously and get dataset items".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "actorId": {"type": "string", "description": "Actor ID or username~actorname"},
                    "input": {"type": "object", "description": "JSON input object passed to the Actor"},
                    "limit": {"type": "integer", "description": "Maximum number of items to return"}
                },
                "required": ["actorId"]
            }),
            action_class: crate::integrations::composio::ToolActionClass::Write,
        };
        let preview = recorder_tool_schema_preview(&tool);
        assert!(preview.contains("needs:"));
        assert!(preview.contains("actorId (string)"));
        assert!(preview.contains("username~actorname"));
        assert!(preview.contains("optional:"));
        assert!(preview.contains("input (object)"));
        assert!(preview.contains("limit (integer)"));
    }

    #[test]
    fn recorder_get_tool_dispatch_reads_schema() {
        let manager = recorder_manager_with_key();
        let read = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_GET_TOOL_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE"}),
            ),
            false,
        );
        assert!(read.contains("needs:"));
        assert!(read.contains("channel (string)"));
        assert!(read.contains("optional:"));
        assert!(read.contains("as_user (boolean)"));
        // Empty and unknown slugs fail loudly, never with a blank schema.
        let empty = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(RECORDER_GET_TOOL_TOOL, serde_json::json!({})),
            false,
        );
        assert!(empty.contains("tool_slug"));
        let missing = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_GET_TOOL_TOOL,
                serde_json::json!({"tool_slug": "NOPE_NOPE"}),
            ),
            false,
        );
        assert!(missing.contains("action lookup failed"));
    }

    #[test]
    fn connector_memo_serves_identical_calls_from_cache() {
        // task8: a pay-per-event scraper ran 4 identical times in one
        // step. The second identical call must answer from cache, never
        // touch the service again.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let scrape = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            )
        };
        let first = memo.execute(Some(&manager), &scrape(), false);
        assert!(first.starts_with("done:"));
        assert!(!first.contains("not re-executed"));
        let second = memo.execute(Some(&manager), &scrape(), false);
        assert!(second.starts_with("done:"));
        assert!(second.contains("not re-executed"));
        // Key order is not meaning: same arguments, different order, still
        // the identical call.
        let reordered = recorder_call(
            RECORDER_EXECUTE_TOOL,
            serde_json::json!({"arguments": {}, "tool_slug": "SLACK_SEND_MESSAGE"}),
        );
        let third = memo.execute(Some(&manager), &reordered, false);
        assert!(third.contains("not re-executed"));
        // Different arguments are a different call: re-executes.
        let different = recorder_call(
            RECORDER_EXECUTE_TOOL,
            serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"x": 1}}),
        );
        let fourth = memo.execute(Some(&manager), &different, false);
        assert!(!fourth.contains("not re-executed"));
        // Reads dedupe too: the same list twice costs one lookup.
        let list = || {
            recorder_call(
                RECORDER_LIST_TOOLS_TOOL,
                serde_json::json!({"toolkit": "slack", "limit": 200}),
            )
        };
        let listed_once = memo.execute(Some(&manager), &list(), false);
        assert!(!listed_once.contains("not re-executed"));
        let listed_twice = memo.execute(Some(&manager), &list(), false);
        assert!(listed_twice.contains("not re-executed"));
    }

    /// The same paid job must be charged ONCE per run, not once per AI step:
    /// a step that ends without an answer hands the next step a fresh memo,
    /// and re-running an identical actor call is a duplicate charge (observed
    /// live: the same $0.40 job listed five times). Reads and writes keep
    /// re-executing across steps — a read after a write must see the write.
    #[test]
    fn run_job_ledger_charges_an_identical_job_once_across_steps() {
        let manager = recorder_manager_with_key();
        let jobs = RunJobLedger::default();
        let job = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_SCRAPE_JOBS", "arguments": {"limit": 5}}),
            )
        };
        // Step 1 pays for the job.
        let mut first_step = ConnectorCallMemo::with_jobs(Some(jobs.clone()));
        let first = first_step.execute(Some(&manager), &job(), false);
        assert!(first.starts_with("done:"));
        assert!(!first.contains("not re-executed"));
        // Step 2 asks for the identical job: served, not re-charged.
        let mut second_step = ConnectorCallMemo::with_jobs(Some(jobs.clone()));
        let second = second_step.execute(Some(&manager), &job(), false);
        assert!(second.contains("not re-executed"), "got: {second}");
        // A different scope is a different job: it runs.
        let mut third_step = ConnectorCallMemo::with_jobs(Some(jobs.clone()));
        let other = recorder_call(
            RECORDER_EXECUTE_TOOL,
            serde_json::json!({"tool_slug": "RUN_SCRAPE_JOBS", "arguments": {"limit": 9}}),
        );
        let third = third_step.execute(Some(&manager), &other, false);
        assert!(!third.contains("not re-executed"), "got: {third}");
        // A WRITE is never ledgered: a later step must be able to save.
        let write = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SHEETS_VALUES_BATCH", "arguments": {"rows": 1}}),
            )
        };
        let mut writer = ConnectorCallMemo::with_jobs(Some(jobs.clone()));
        assert!(!writer
            .execute(Some(&manager), &write(), false)
            .contains("not re-executed"));
        let mut writer_again = ConnectorCallMemo::with_jobs(Some(jobs.clone()));
        assert!(
            !writer_again
                .execute(Some(&manager), &write(), false)
                .contains("not re-executed"),
            "writes must never be served from the paid-job ledger"
        );
        // No ledger (the standalone step preview) behaves exactly as before.
        let mut preview = ConnectorCallMemo::with_jobs(None);
        assert!(!preview
            .execute(Some(&manager), &job(), false)
            .contains("not re-executed"));
    }

    #[test]
    fn connector_memo_never_caches_failures_or_refusals() {
        // A refused delete retried after ticking the toggle must RUN, not
        // serve the refusal from cache; a failed lookup retried must
        // re-query, never replay the error.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let delete = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "GMAIL_DELETE_MESSAGE", "arguments": {"message_id": "m1"}}),
            )
        };
        let refused = memo.execute(Some(&manager), &delete(), false);
        assert!(refused.contains("delete-type action"));
        assert!(!refused.contains("not re-executed"));
        let allowed = memo.execute(Some(&manager), &delete(), true);
        assert!(allowed.starts_with("done:"));
        assert!(!allowed.contains("not re-executed"));
        let missing = || {
            recorder_call(
                RECORDER_GET_TOOL_TOOL,
                serde_json::json!({"tool_slug": "NOPE_NOPE"}),
            )
        };
        let failed_once = memo.execute(Some(&manager), &missing(), false);
        assert!(failed_once.contains("action lookup failed"));
        let failed_twice = memo.execute(Some(&manager), &missing(), false);
        assert!(failed_twice.contains("action lookup failed"));
        assert!(!failed_twice.contains("not re-executed"));
    }

    #[test]
    fn connector_outcome_cacheable_shapes() {
        assert!(connector_outcome_cacheable(
            RECORDER_EXECUTE_TOOL,
            "done: {}"
        ));
        assert!(!connector_outcome_cacheable(
            RECORDER_EXECUTE_TOOL,
            "the service reported a failure: boom"
        ));
        assert!(!connector_outcome_cacheable(
            RECORDER_EXECUTE_TOOL,
            "action failed: timeout"
        ));
        assert!(!connector_outcome_cacheable(
            RECORDER_EXECUTE_TOOL,
            "GMAIL_DELETE_MESSAGE is a delete-type action, and this step doesn't allow those."
        ));
        assert!(connector_outcome_cacheable(
            RECORDER_LIST_TOOLS_TOOL,
            "APIFY_SCRAPE [write]: ..."
        ));
        assert!(!connector_outcome_cacheable(
            RECORDER_LIST_TOOLS_TOOL,
            "action lookup failed: offline"
        ));
        assert!(!connector_outcome_cacheable("composio_nope", "done: {}"));
    }

    #[test]
    fn canonical_json_ignores_key_order_but_not_values() {
        let first = canonical_json(&serde_json::json!({"b": 1, "a": {"y": [1, 2], "x": "s"}}));
        let second = canonical_json(&serde_json::json!({"a": {"x": "s", "y": [1, 2]}, "b": 1}));
        assert_eq!(first, second);
        let other = canonical_json(&serde_json::json!({"a": {"x": "s", "y": [2, 1]}, "b": 1}));
        assert_ne!(first, other);
    }

    #[test]
    fn recorder_connector_guidance_teaches_engineering() {
        // The task8 lessons, service-agnostic: depth of discovery plus
        // collect-then-batch discipline for ANY toolkit.
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("limit 200"));
        assert!(guidance.contains("composio_get_tool to read"));
        assert!(guidance.contains("Reads before writes"));
        assert!(guidance.contains("never one write call per record"));
        assert!(guidance.contains("Reconcile counts"));
        assert!(guidance.contains("NOT re-run inside this step"));
        assert!(guidance.contains("Fresh data across steps"));
    }

    #[test]
    fn connector_memo_caps_same_action_successes() {
        // One job, one call: the 4th success of the SAME action in one
        // step is refused BEFORE executing — the per-record / tweaked-query
        // retry loop that burned paid scraper runs live. The refusal is
        // byte-stable so repeats collapse onto one history key (the stuck
        // guard terminates instead of funding AnOtHeR round).
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let variant = |n: u8| {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"n": n}}),
            )
        };
        for n in 1..=3 {
            let ran = memo.execute(Some(&manager), &variant(n), false);
            assert!(ran.starts_with("done:"), "variant {n} should run");
            assert!(!ran.contains("refused:"));
        }
        let fourth = memo.execute(Some(&manager), &variant(4), false);
        assert!(fourth.starts_with("refused:"));
        assert!(fourth.contains("SLACK_SEND_MESSAGE"));
        assert!(!outcome_looks_ok(&fourth));
        let fifth = memo.execute(Some(&manager), &variant(5), false);
        assert_eq!(fourth, fifth, "cap refusal must be byte-stable");
    }

    #[test]
    fn connector_memo_cap_ignores_failures_hits_and_other_slugs() {
        // Failures never consume the budget (flaky backends retry freely),
        // cache hits never consume it (nothing executed), and each action
        // has its own bucket (multi-entity writes across actions untouched).
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        for _ in 0..4 {
            let bad = memo.execute(
                Some(&manager),
                &recorder_call(RECORDER_EXECUTE_TOOL, serde_json::json!({"tool_slug": ""})),
                false,
            );
            assert!(!bad.starts_with("done:"));
        }
        let first = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"n": 1}}),
            ),
            false,
        );
        assert!(
            first.starts_with("done:"),
            "failures must not consume the cap"
        );
        // Same call again: served from cache, still not consumed.
        let hit = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"n": 1}}),
            ),
            false,
        );
        assert!(hit.contains("not re-executed"));
        // Two more distinct variants succeed (budget: 3 used), the next is
        // refused — while a DIFFERENT action still runs freely.
        for n in 2..=3 {
            let ran = memo.execute(
                Some(&manager),
                &recorder_call(
                    RECORDER_EXECUTE_TOOL,
                    serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"n": n}}),
                ),
                false,
            );
            assert!(ran.starts_with("done:"));
        }
        let other = memo.execute(
              Some(&manager),
              &recorder_call(
                  RECORDER_EXECUTE_TOOL,
                  serde_json::json!({"tool_slug": "GMAIL_DELETE_MESSAGE", "arguments": {"message_id": "m1"}}),
              ),
              true,
          );
        assert!(
            other.starts_with("done:"),
            "other slugs keep their own budget"
        );
        let capped = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {"n": 9}}),
            ),
            false,
        );
        assert!(capped.starts_with("refused:"));
    }

    #[test]
    fn connector_history_key_source_reconstructs_originals() {
        // A memo hit must compare equal to the original call: repeats are
        // repetition (stuck-guard fuel), never novelty (extension fuel).
        // Both collapse past the reuse marker AND the duration receipt.
        let hit =
            format!("done: {CONNECTOR_REUSE_MARKER}[8.2s] {{ \"data\": {{ \"items\": [] }} }}");
        assert_eq!(
            connector_history_key_source(&hit),
            "done: { \"data\": { \"items\": [] } }"
        );
        assert_eq!(
            connector_history_key_source(&hit),
            connector_history_key_source("done: [3.1s] { \"data\": { \"items\": [] } }")
        );
        let list_hit =
            format!("done: {CONNECTOR_REUSE_MARKER}Available external actions (200 shown): ...");
        assert_eq!(
            connector_history_key_source(&list_hit),
            "done: Available external actions (200 shown): ..."
        );
        // Anything else passes through untouched.
        assert_eq!(
            connector_history_key_source("action failed: timeout"),
            "action failed: timeout"
        );
        assert_eq!(connector_history_key_source("done: plain"), "done: plain");
    }

    #[test]
    fn connector_execute_receipt_carries_duration() {
        // Cost-awareness the model can read: every execution receipt names
        // how long the call took, so re-running a seconds-long background
        // job reads as expensive before it happens.
        let manager = recorder_manager_with_key();
        let ran = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            ),
            false,
        );
        assert!(ran.starts_with("done: ["));
        assert!(ran.contains("s] "));
    }

    #[test]
    fn recorder_connector_guidance_teaches_background_jobs() {
        // Intelligence, not patches: the model learns the job pattern
        // (one call = one job = whole result set), run-id handling, empty
        // diagnosis, and the STOP rule — for ANY service, not one toolkit.
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("One job, one call"));
        assert!(guidance.contains("Never one call per expected item"));
        assert!(guidance.contains("Run ids are pointers"));
        assert!(guidance.contains("Empty results are diagnosis"));
        assert!(guidance.contains("STOP rule"));
        assert!(guidance.contains("the receipt IS the confirmation"));
    }

    #[test]
    fn suggest_action_slugs_grounds_invented_names() {
        // The exact live failures: composed names that don't exist.
        let catalog = vec![
            "APIFY_GET_RUN_DATASET_ITEMS".to_string(),
            "APIFY_RUN_ACTOR_SYNC_GET_DATASET_ITEMS".to_string(),
            "APIFY_ACTOR_RUN_GET".to_string(),
        ];
        // Substring tier first, token-overlap tier fills the rest.
        assert_eq!(
            suggest_action_slugs("APIFY_GET_RUN", &catalog),
            vec![
                "APIFY_GET_RUN_DATASET_ITEMS".to_string(),
                "APIFY_ACTOR_RUN_GET".to_string()
            ]
        );
        assert_eq!(
            suggest_action_slugs("apify_actor_task_run_sync_get_dataset_items", &catalog),
            vec![
                "APIFY_RUN_ACTOR_SYNC_GET_DATASET_ITEMS".to_string(),
                "APIFY_GET_RUN_DATASET_ITEMS".to_string(),
                "APIFY_ACTOR_RUN_GET".to_string()
            ]
        );
        // Capped, case-insensitive, empty-safe, no-match-safe.
        let many: Vec<String> = (0..10).map(|n| format!("APIFY_THING_{n:02}")).collect();
        assert_eq!(suggest_action_slugs("APIFY_THING", &many).len(), 3);
        assert!(suggest_action_slugs("", &catalog).is_empty());
        assert!(suggest_action_slugs("ZZZ_NOPE", &catalog).is_empty());
    }

    #[test]
    fn connector_lookup_missed_shapes() {
        assert!(connector_lookup_missed(&KeresError::connector_not_found(
            "tool X"
        )));
        assert!(!connector_lookup_missed(
            &KeresError::connector_network_error("timeout")
        ));
        assert!(!connector_lookup_missed(
            &KeresError::connector_rate_limited(None)
        ));
    }

    #[test]
    fn connector_outcome_is_empty_shapes() {
        assert!(connector_outcome_is_empty(
            "done: [1.1s] { \"data\": { \"items\": [] } }"
        ));
        assert!(connector_outcome_is_empty("done: {\"noResults\":true}"));
        assert!(connector_outcome_is_empty(
            "done: { \"data\": { \"count\": 0 } }"
        ));
        assert!(!connector_outcome_is_empty(
            "done: [1.1s] { \"data\": { \"items\": [{}, {}] } }"
        ));
        // Ambiguous shapes never count: an empty-data object may be a
        // delete/create confirmation, a truncated page still holds rows.
        assert!(!connector_outcome_is_empty("done: [0.8s] { \"data\": {} }"));
        assert!(!connector_outcome_is_empty(
            "done: { \"data\": { \"spreadsheetId\": \"abc\" } }"
        ));
    }

    #[test]
    fn connector_key_source_strips_volatile_ids() {
        // Three live scraper results differing ONLY in log_id must share
        // one key — otherwise each re-run reads as novelty and funds
        // another budget extension.
        let first =
            "done: [4.7s] { \"data\": { \"items\": [] }, \"log_id\": \"log_rSkBod6SIzps\" }";
        let second =
            "done: [3.5s] { \"data\": { \"items\": [] }, \"log_id\": \"log_SEixG8-haXzj\" }";
        assert_ne!(first, second);
        assert_eq!(
            connector_history_key_source(first),
            connector_history_key_source(second)
        );
        assert!(!connector_history_key_source(first).contains("log_rSkBod6SIzps"));
        // Non-envelope text passes through untouched.
        assert_eq!(
            connector_history_key_source("action failed: timeout"),
            "action failed: timeout"
        );
    }

    #[test]
    fn connector_memo_empty_successes_diagnose_without_spending() {
        // `items: []` successes are tagged for diagnosis AND exempt from
        // budgets: the query matched nothing, so no progress was consumed.
        // Four empty variants must all RUN (never refused).
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        for n in 1..=4 {
            let ran = memo.execute(
                Some(&manager),
                &recorder_call(
                    RECORDER_EXECUTE_TOOL,
                    serde_json::json!({"tool_slug": "EMPTY_PROBE", "arguments": {"n": n}}),
                ),
                false,
            );
            assert!(ran.starts_with("done:"), "empty variant {n} should run");
            assert!(
                ran.contains("empty result"),
                "empty variant {n} should be tagged"
            );
            assert!(!ran.contains("refused:"));
        }
    }

    #[test]
    fn connector_memo_total_budget_bounds_cross_slug_wandering() {
        // Fresh slugs each carry a fresh per-slug budget, so without a
        // total a run spends 3 paid calls on each of a dozen actions.
        // Twelve distinct non-empty JOB successes, then the 13th is
        // refused — stable text, reads as failure, other runs unaffected.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        for n in 0..12 {
            let ran = memo.execute(
                  Some(&manager),
                  &recorder_call(
                      RECORDER_EXECUTE_TOOL,
                      serde_json::json!({"tool_slug": format!("RUN_PROBE_{n:02}"), "arguments": {"limit": 5}}),
                  ),
                  false,
              );
            assert!(ran.starts_with("done:"), "probe {n} should run");
        }
        let thirteenth = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_PROBE_12", "arguments": {"limit": 5}}),
            ),
            false,
        );
        assert!(thirteenth.starts_with("refused:"));
        assert!(thirteenth.contains("12 service actions"));
        assert!(!outcome_looks_ok(&thirteenth));
        let again = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_PROBE_13", "arguments": {"limit": 5}}),
            ),
            false,
        );
        assert_eq!(thirteenth, again, "total refusal must be byte-stable");
    }

    #[test]
    fn connector_memo_money_budget_ignores_free_reads() {
        // The money budget counts job actions only: a run may read all
        // the metadata it wants (actor/store/sheet lookups) and still
        // hold its full job budget for the work that costs.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        for n in 0..8 {
            let read = memo.execute(
                Some(&manager),
                &recorder_call(
                    RECORDER_EXECUTE_TOOL,
                    serde_json::json!({"tool_slug": format!("GET_PROBE_{n:02}"), "arguments": {}}),
                ),
                false,
            );
            assert!(read.starts_with("done:"), "free read {n} should run");
        }
        // Full job budget intact afterwards.
        for n in 0..12 {
            let ran = memo.execute(
                  Some(&manager),
                  &recorder_call(
                      RECORDER_EXECUTE_TOOL,
                      serde_json::json!({"tool_slug": format!("RUN_SPEND_{n:02}"), "arguments": {"limit": 5}}),
                  ),
                  false,
              );
            assert!(ran.starts_with("done:"), "job {n} should run");
        }
        let capped = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_SPEND_12", "arguments": {"limit": 5}}),
            ),
            false,
        );
        assert!(capped.starts_with("refused:"));
    }

    #[test]
    fn connector_get_tool_suggests_close_slugs() {
        // A truncated slug fails WITH its closest listed name — the next
        // call is grounded instead of a second guess.
        let manager = recorder_manager_with_key();
        let hinted = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_GET_TOOL_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MES"}),
            ),
            false,
        );
        assert!(hinted.contains("action lookup failed"));
        assert!(hinted.contains("Did you mean: SLACK_SEND_MESSAGE"));
        // No close match: plain failure, no invented hint.
        let plain = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_GET_TOOL_TOOL,
                serde_json::json!({"tool_slug": "ZZZ_NOPE"}),
            ),
            false,
        );
        assert!(plain.contains("action lookup failed"));
        assert!(!plain.contains("Did you mean"));
    }

    #[test]
    fn connector_execute_empty_slug_names_the_repair() {
        // The live fumble (execute with no tool name, then answering
        // without saving) gets its fix inline.
        let manager = recorder_manager_with_key();
        let result = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(RECORDER_EXECUTE_TOOL, serde_json::json!({"tool_slug": ""})),
            false,
        );
        assert!(result.contains("tool_slug"));
    }

    #[test]
    fn recorder_connector_guidance_grounds_slugs_and_actions() {
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("Slug grounding"));
        assert!(guidance.contains("character-for-character"));
        assert!(guidance.contains("Did-you-mean"));
        assert!(guidance.contains("Prefer actions over browsing"));
        assert!(guidance.contains("No bespoke action is not a dead end"));
        assert!(guidance.contains("GENERIC runner"));
    }

    #[test]
    fn normalize_recorder_tool_name_tolerates_typos() {
        assert_eq!(
            normalize_recorder_tool_name("composio_execute"),
            RECORDER_EXECUTE_TOOL
        );
        // The live garble: doubled prefix after a provider failover.
        assert_eq!(
            normalize_recorder_tool_name("comcomposio_execute"),
            RECORDER_EXECUTE_TOOL
        );
        assert_eq!(
            normalize_recorder_tool_name("xcomposio_list_toolsx"),
            RECORDER_LIST_TOOLS_TOOL
        );
        assert_eq!(
            normalize_recorder_tool_name("composio_get_tool"),
            RECORDER_GET_TOOL_TOOL
        );
        // Service slugs and anything else pass through untouched.
        assert_eq!(
            normalize_recorder_tool_name("APIFY_RUN_ACTOR_SYNC"),
            "APIFY_RUN_ACTOR_SYNC"
        );
        assert_eq!(normalize_recorder_tool_name("snapshot"), "snapshot");
    }

    #[test]
    fn connector_memo_routes_typo_calls_through_budgets() {
        // A typo'd execute still executes (not "unknown action") and
        // still spends from the same budgets — typos neither bypass nor
        // break the rails.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let typo = || {
            recorder_call(
                "comcomposio_execute",
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            )
        };
        let first = memo.execute(Some(&manager), &typo(), false);
        assert!(
            first.starts_with("done:"),
            "typo'd execute should route, got: {first}"
        );
        let second = memo.execute(Some(&manager), &typo(), false);
        assert!(second.contains("not re-executed"));
    }

    #[test]
    fn connector_memo_empty_budget_bounds_empty_chases() {
        // Empties skip the money budgets but not forever: six empty JOB
        // queries, then the 7th job fetch is refused with byte-stable
        // text. Reads and writes bypass (blocking recovery would be
        // perverse); failures and non-empty successes are untouched.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        for n in 1..=6 {
            let ran = memo.execute(
                  Some(&manager),
                  &recorder_call(
                      RECORDER_EXECUTE_TOOL,
                      serde_json::json!({"tool_slug": "RUN_EMPTY_PROBE", "arguments": {"n": n, "limit": 5}}),
                  ),
                  false,
              );
            assert!(ran.starts_with("done:"), "empty {n} should run");
        }
        let refused = memo.execute(
              Some(&manager),
              &recorder_call(
                  RECORDER_EXECUTE_TOOL,
                  serde_json::json!({"tool_slug": "RUN_EMPTY_PROBE", "arguments": {"n": 7, "limit": 5}}),
              ),
              false,
          );
        assert!(refused.starts_with("refused:"));
        assert!(refused.contains("came back empty"));
        assert!(refused.contains("Read the input schema"));
        let again = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_OTHER_PROBE", "arguments": {"limit": 5}}),
            ),
            false,
        );
        assert_eq!(
            refused, again,
            "empty refusal must be byte-stable across slugs"
        );
        // A read-shaped empty still runs: recovery reads are never gated.
        let read = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "GET_EMPTY_PROBE", "arguments": {}}),
            ),
            false,
        );
        assert!(
            read.starts_with("done:"),
            "recovery reads bypass the empty budget"
        );
    }

    #[test]
    fn recorder_connector_guidance_names_worker_lookup() {
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("STORE, CATALOG, SEARCH, or LIST"));
        assert!(guidance.contains("never a Google search"));
    }

    #[test]
    fn is_job_like_slug_shapes() {
        assert!(is_job_like_slug("APIFY_RUN_ACTOR_SYNC"));
        assert!(is_job_like_slug("APIFY_SCRAPE_TWITTER_POSTS"));
        assert!(is_job_like_slug("GOOGLESHEETS_SEARCH_SPREADSHEETS"));
        assert!(is_job_like_slug("SOME_CRAWL_JOB"));
        // Collection fetches return the whole set unscoped: three
        // unbounded dataset pulls observed live for one 5-record ask.
        assert!(is_job_like_slug("APIFY_RUN_ACTOR_SYNC_GET_DATASET_ITEMS"));
        assert!(is_job_like_slug("APIFY_GET_LIST_OF_RUNS"));
        // Single-entity lookups stay free of the scope check.
        assert!(!is_job_like_slug("SLACK_SEND_MESSAGE"));
        assert!(!is_job_like_slug("GOOGLESHEETS_CREATE_GOOGLE_SHEET1"));
        assert!(!is_job_like_slug("APIFY_GET_ACTOR"));
        assert!(!is_job_like_slug("GOOGLESHEETS_VALUES_UPDATE"));
        assert!(!is_job_like_slug("GOOGLESHEETS_GET_SHEET_NAMES"));
        assert!(!is_job_like_slug(""));
    }

    #[test]
    fn call_arguments_set_scope_shapes() {
        assert!(call_arguments_set_scope(&serde_json::json!({"limit": 5})));
        assert!(call_arguments_set_scope(
            &serde_json::json!({"input": {"maxItems": 5}})
        ));
        assert!(call_arguments_set_scope(
            &serde_json::json!({"pageSize": 20})
        ));
        assert!(call_arguments_set_scope(&serde_json::json!({"top": 5})));
        assert!(call_arguments_set_scope(
            &serde_json::json!({"__keres_unbounded_ok": true})
        ));
        assert!(!call_arguments_set_scope(
            &serde_json::json!({"__keres_unbounded_ok": false})
        ));
        assert!(!call_arguments_set_scope(
            &serde_json::json!({"query": "x"})
        ));
        assert!(!call_arguments_set_scope(
            &serde_json::json!({"tool_slug": "X"})
        ));
        // Bare words must not smuggle through: country is not count.
        assert!(!call_arguments_set_scope(
            &serde_json::json!({"country": "X"})
        ));
        assert!(!call_arguments_set_scope(
            &serde_json::json!({"phoneNumber": "1"})
        ));
        assert!(!call_arguments_set_scope(&serde_json::json!({})));
    }

    #[test]
    fn strip_unbounded_hatch_removes_only_the_key() {
        let cleaned =
            strip_unbounded_hatch(&serde_json::json!({"limit": 5, "__keres_unbounded_ok": true}));
        assert_eq!(cleaned, serde_json::json!({"limit": 5}));
        let untouched = serde_json::json!({"limit": 5});
        assert_eq!(strip_unbounded_hatch(&untouched), untouched);
    }

    #[test]
    fn connector_memo_scope_check_forces_sizing() {
        // The user's "AI in charge" rule: a job-like action with no size
        // limit is refused BEFORE executing — with the repair named.
        // Scoped and deliberately-unbounded calls run normally.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let unscoped = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "RUN_SCOPE_PROBE", "arguments": {"query": "x"}}),
            ),
            false,
        );
        assert!(unscoped.starts_with("refused:"));
        assert!(unscoped.contains("result-size limit"));
        assert!(!outcome_looks_ok(&unscoped));
        let scoped = memo.execute(
              Some(&manager),
              &recorder_call(
                  RECORDER_EXECUTE_TOOL,
                  serde_json::json!({"tool_slug": "RUN_SCOPE_PROBE", "arguments": {"query": "x", "limit": 5}}),
              ),
              false,
          );
        assert!(scoped.starts_with("done:"), "scoped job should run");
        let waived = memo.execute(
              Some(&manager),
              &recorder_call(
                  RECORDER_EXECUTE_TOOL,
                  serde_json::json!({"tool_slug": "RUN_SCOPE_PROBE", "arguments": {"__keres_unbounded_ok": true}}),
              ),
              false,
          );
        assert!(waived.starts_with("done:"), "deliberate hatch should run");
        // Non-job actions never face the check, scoped or not.
        let plain = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            ),
            false,
        );
        assert!(plain.starts_with("done:"));
    }

    #[test]
    fn forced_wrap_up_returns_clean_text_without_tools() {
        use crate::agent::provider::mock::MockAdapter;
        let adapter = MockAdapter::with_response(|request| {
            assert!(request.tools.is_empty(), "wrap-up must not offer tools");
            let last = request.messages.last().expect("wrap-up appends a message");
            assert!(
                format!("{last:?}").contains("budget is spent"),
                "last message is the wrap-up"
            );
            Ok(crate::agent::provider::ChatResponse {
                text: Some("```\ndone: sheet https://docs.google.com/x, 5 rows\n```".to_string()),
                tool_calls: vec![],
                input_tokens: Some(1),
                output_tokens: Some(1),

                finish_reason: None,
            })
        });
        let conn = crate::agent::provider::ProviderConnection {
            api_key: String::new(),
            base_url: None,
        };
        let messages = vec![crate::agent::provider::ChatMessage::user(
            "Task: scrape".to_string(),
        )];
        let mut usage = UsageLog::default();
        let got = forced_wrap_up_text(
            &adapter,
            &conn,
            crate::agent::model::ProviderKind::Mock,
            "mock-model",
            "sys",
            &messages,
            0.7,
            &mut usage,
        );
        assert_eq!(
            got.as_deref(),
            Some("done: sheet https://docs.google.com/x, 5 rows")
        );
        assert_eq!(usage.slices().len(), 1, "wrap-up call is billed");
    }

    #[test]
    fn forced_wrap_up_rejects_garbage() {
        use crate::agent::provider::mock::MockAdapter;
        let conn = crate::agent::provider::ProviderConnection {
            api_key: String::new(),
            base_url: None,
        };
        let messages = vec![crate::agent::provider::ChatMessage::user(
            "Task".to_string(),
        )];
        // Tool calls back: disobedient, no answer banked.
        let bossy = MockAdapter::tool_call("snapshot", serde_json::json!({}));
        let mut usage = UsageLog::default();
        assert!(forced_wrap_up_text(
            &bossy,
            &conn,
            crate::agent::model::ProviderKind::Mock,
            "m",
            "s",
            &messages,
            0.7,
            &mut usage,
        )
        .is_none());
        // Blob text: not an answer.
        let blobby = MockAdapter::with_response(|_| {
            Ok(crate::agent::provider::ChatResponse {
                text: Some("<invoke><name>snapshot</name></invoke>".to_string()),
                tool_calls: vec![],
                input_tokens: Some(1),
                output_tokens: Some(1),

                finish_reason: None,
            })
        });
        assert!(forced_wrap_up_text(
            &blobby,
            &conn,
            crate::agent::model::ProviderKind::Mock,
            "m",
            "s",
            &messages,
            0.7,
            &mut usage,
        )
        .is_none());
        // Empty text: nothing held.
        let quiet = MockAdapter::with_response(|_| {
            Ok(crate::agent::provider::ChatResponse {
                text: Some("   ".to_string()),
                tool_calls: vec![],
                input_tokens: Some(1),
                output_tokens: Some(1),

                finish_reason: None,
            })
        });
        assert!(forced_wrap_up_text(
            &quiet,
            &conn,
            crate::agent::model::ProviderKind::Mock,
            "m",
            "s",
            &messages,
            0.7,
            &mut usage,
        )
        .is_none());
    }

    #[test]
    fn recorder_connector_guidance_demands_scoping() {
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("Scope every job before running"));
        assert!(guidance.contains("__keres_unbounded_ok"));
        assert!(guidance.contains("One deliberate right-sized process"));
        assert!(guidance.contains("never with price caps below the platform's minimums"));
        assert!(guidance.contains("fix the QUERY, not the runner"));
    }

    #[test]
    fn connector_failure_is_deterministic_shapes() {
        assert!(connector_failure_is_deterministic(
            "invalid action request: bad shape"
        ));
        assert!(connector_failure_is_deterministic(
            "action lookup failed: Tool X not found"
        ));
        assert!(connector_failure_is_deterministic(
            "GMAIL_DELETE_MESSAGE is a delete-type action, and this step doesn't allow those."
        ));
        assert!(connector_failure_is_deterministic(
            "refused: SLUG already succeeded 3 times"
        ));
        assert!(connector_failure_is_deterministic(
            "the service reported a failure: Invalid request data"
        ));
        // Transient failures always re-execute — never dead.
        assert!(!connector_failure_is_deterministic(
            "action failed: could not reach the external service: timeout"
        ));
        assert!(!connector_failure_is_deterministic(
            "the service reported a failure: rate limited, retry later"
        ));
    }

    #[test]
    fn connector_memo_dead_set_serves_verbatim() {
        // Deterministic failures never re-execute: the second identical
        // call serves the stored text byte-identically (history keys
        // collapse, the stuck guard terminates the retry loop).
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let bad_shape = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": "just a string"}),
            )
        };
        let first = memo.execute(Some(&manager), &bad_shape(), false);
        assert!(
            first.contains("JSON object"),
            "shape error should name the repair, got: {first}"
        );
        let second = memo.execute(Some(&manager), &bad_shape(), false);
        assert_eq!(first, second, "deterministic failure must serve verbatim");
        // A JSON-object string coerces and runs.
        let coerced = memo.execute(
              Some(&manager),
              &recorder_call(
                  RECORDER_EXECUTE_TOOL,
                  serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": "{\"channel\": \"c\"}"}),
              ),
              false,
          );
        assert!(
            coerced.starts_with("done:"),
            "object-string args should coerce, got: {coerced}"
        );
        // Arrays fail with the repair named.
        let arrayed = memo.execute(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": [1, 2]}),
            ),
            false,
        );
        assert!(arrayed.contains("JSON object"));
    }

    #[test]
    fn connector_memo_dead_never_traps_successes() {
        // Ordering pin: a SUCCESS whose payload merely mentions "invalid"
        // takes the success-cache path, never the dead-set.
        let manager = recorder_manager_with_key();
        let mut memo = ConnectorCallMemo::default();
        let call = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "INVALIDWORD_PROBE", "arguments": {}}),
            )
        };
        let first = memo.execute(Some(&manager), &call(), false);
        assert!(first.starts_with("done:"));
        let second = memo.execute(Some(&manager), &call(), false);
        assert!(
            second.contains("not re-executed"),
            "success must memo-hit, got: {second}"
        );
    }

    #[test]
    fn recorder_connector_guidance_shapes_arguments() {
        let guidance = recorder_connector_guidance();
        assert!(guidance.contains("Shape your arguments"));
        assert!(guidance.contains("never a bare string or array"));
    }

    #[test]
    fn recorder_unknown_action_names_all_connector_tools() {
        let manager = recorder_manager_with_key();
        let result = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call("composio_nope", serde_json::json!({})),
            false,
        );
        assert!(result.contains("composio_get_tool"));
    }

    #[test]
    fn delete_actions_need_the_step_toggle() {
        let manager = recorder_manager_with_key();
        let delete_call = || {
            recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "GMAIL_DELETE_MESSAGE", "arguments": {"message_id": "m1"}}),
            )
        };
        // Off by default: refused with the checkbox named, nothing executed.
        let refused = execute_recorder_connector_tool(Some(&manager), &delete_call(), false);
        assert!(refused.contains("delete-type action"));
        assert!(refused.contains("Allow this step to delete things"));
        // Ticked: runs like any other action.
        let allowed = execute_recorder_connector_tool(Some(&manager), &delete_call(), true);
        assert!(allowed.starts_with("done:"));
        // Non-delete writes never need the toggle.
        let write = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "SLACK_SEND_MESSAGE", "arguments": {}}),
            ),
            false,
        );
        assert!(write.starts_with("done:"));
    }

    #[test]
    fn connected_line_names_only_usable_services() {
        use crate::integrations::composio::model::AccountStatus;
        use crate::integrations::composio::ConnectedAccount;
        let account = |toolkit: &str, status: AccountStatus, disabled: bool| ConnectedAccount {
            id: format!("ca_{toolkit}"),
            toolkit: toolkit.to_string(),
            status,
            auth_config_id: None,
            is_disabled: disabled,
        };
        // Usable services named once, sorted; expired and paused ones left
        // out so the model never tries them.
        let line = connected_services_line(&[
            account("slack", AccountStatus::Active, false),
            account("gmail", AccountStatus::Active, false),
            account("gmail", AccountStatus::Active, false),
            account("notion", AccountStatus::Expired, false),
            account("github", AccountStatus::Active, true),
        ])
        .expect("line");
        assert!(line.contains("gmail, slack"));
        assert!(!line.contains("notion"));
        assert!(!line.contains("github"));
        assert!(line.contains("Settings"));
        // Nothing usable → no line; the step stays text-only-honest.
        assert!(connected_services_line(&[]).is_none());
    }

    #[test]
    fn auth_failures_name_the_reconnect_fix() {
        let hinted = with_reconnect_hint("CONNECTOR_AUTH_REQUIRED: token expired");
        assert!(hinted.contains("reconnect it in Settings"));
        let plain = with_reconnect_hint("the service timed out");
        assert!(!plain.contains("reconnect it in Settings"));
    }

    #[test]
    fn recorder_dispatch_refuses_gracefully() {
        let manager = recorder_manager_with_key();
        // Unknown tool names come back as text, never a replay crash.
        let unknown = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call("delete_everything", serde_json::json!({})),
            false,
        );
        assert!(unknown.contains("unknown connector action"));
        // Invalid requests are validation text, not provider calls.
        let invalid = execute_recorder_connector_tool(
            Some(&manager),
            &recorder_call(
                RECORDER_EXECUTE_TOOL,
                serde_json::json!({"tool_slug": "", "arguments": {}}),
            ),
            false,
        );
        assert!(invalid.contains("invalid action request"));
        // No key, no tools.
        let nokey = execute_recorder_connector_tool(
            None,
            &recorder_call(RECORDER_LIST_TOOLS_TOOL, serde_json::json!({})),
            false,
        );
        assert!(nokey.contains("no integration key"));
    }

    // --- repeat blocks -----------------------------------------------------

    fn loop_step(
        kind: super::super::recording::HumanStepKind,
        seq: u32,
    ) -> super::super::recording::HumanStep {
        super::super::recording::HumanStep {
            dynamic: None,
            alert: None,
            seq,
            kind,
            label: None,
            selector: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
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
            locator: None,
        }
    }

    fn count_loop(seq: u32, times: &str) -> super::super::recording::HumanStep {
        let mut step = loop_step(super::super::recording::HumanStepKind::Loop, seq);
        step.meta.insert("times".to_string(), times.to_string());
        step
    }

    use super::super::recording::HumanStepKind;

    #[test]
    fn adopt_probe_prefers_the_iframe_element_for_frame_steps() {
        let mut step = loop_step(HumanStepKind::ClipboardCopy, 20);
        step.selector = Some("body".to_string());
        step.frame_selector = Some("iframe.mail".to_string());
        assert_eq!(
            adopt_probe_for(&step),
            Some(Locator::Css {
                selector: "iframe.mail".to_string()
            })
        );
    }

    #[test]
    fn adopt_probe_uses_the_primary_locator_otherwise() {
        let mut step = loop_step(HumanStepKind::Click, 16);
        step.locator = Some(Locator::Css {
            selector: "button.go".to_string(),
        });
        assert_eq!(
            adopt_probe_for(&step),
            Some(Locator::Css {
                selector: "button.go".to_string()
            })
        );
        let bare = loop_step(HumanStepKind::Wait, 6);
        assert_eq!(adopt_probe_for(&bare), None);
    }

    #[test]
    fn loop_end_skips_nested_blocks() {
        // Loop[0] Click[1] Loop[2] Click[3] EndLoop[4] Click[5] EndLoop[6]
        let steps = vec![
            count_loop(1, "2"),
            loop_step(HumanStepKind::Click, 2),
            count_loop(3, "2"),
            loop_step(HumanStepKind::Click, 4),
            loop_step(HumanStepKind::EndLoop, 5),
            loop_step(HumanStepKind::Click, 6),
            loop_step(HumanStepKind::EndLoop, 7),
        ];
        assert_eq!(find_loop_end(&steps, 0), Some(6));
        assert_eq!(find_loop_end(&steps, 2), Some(4));
        // Unclosed blocks report honestly instead of running away.
        assert_eq!(find_loop_end(&steps[0..2], 0), None);
    }

    fn rows_loop(
        seq: u32,
        path: &str,
        format: &str,
        column_map: &str,
    ) -> super::super::recording::HumanStep {
        let mut step = loop_step(super::super::recording::HumanStepKind::Loop, seq);
        step.meta.insert("loopMode".to_string(), "rows".to_string());
        step.meta.insert("filePath".to_string(), path.to_string());
        step.meta.insert("format".to_string(), format.to_string());
        if !column_map.is_empty() {
            step.meta
                .insert("columnMap".to_string(), column_map.to_string());
        }
        step
    }

    fn write_temp_rows(
        name: &str,
        content: &str,
    ) -> (tempfile::TempDir, std::path::PathBuf, String) {
        let root = tempfile::tempdir().expect("workspace tempdir");
        std::fs::write(root.path().join(name), content).expect("temp rows file");
        let root_path = root.path().to_path_buf();
        (root, root_path, name.to_string())
    }

    #[test]
    fn whole_column_vars_join_every_row() {
        let headers = vec!["name".to_string(), "email".to_string()];
        let rows = vec![
            vec!["Ada".to_string(), "a@t.dev".to_string()],
            vec!["Grace".to_string(), "g@t.dev".to_string()],
        ];
        let map: HashMap<String, String> = [("email".to_string(), "contact".to_string())]
            .into_iter()
            .collect();
        // Only the mapped column binds — with every row's cell.
        assert_eq!(
            whole_column_vars(&headers, &rows, &map),
            vec![("contact".to_string(), "a@t.dev\ng@t.dev".to_string())]
        );
        // Nothing mapped → nothing bound (caller falls back to a dump).
        assert!(whole_column_vars(&headers, &rows, &HashMap::new()).is_empty());
    }

    #[test]
    fn whole_json_vars_collect_hits_per_element() {
        let arr = vec![
            serde_json::json!({"user": {"email": "a@t.dev"}}),
            serde_json::json!({"user": {"email": "g@t.dev"}}),
        ];
        let map: HashMap<String, String> = [("user.email".to_string(), "contact".to_string())]
            .into_iter()
            .collect();
        assert_eq!(
            whole_json_vars(&arr, &map),
            vec![("contact".to_string(), "a@t.dev\ng@t.dev".to_string())]
        );
    }

    #[test]
    fn zip_column_rows_round_trips_whole_file_reads() {
        // The opencode_input.txt case: two whole-column vars with the same
        // line count zip back into two data rows.
        let headers = vec!["username".to_string(), "password".to_string()];
        let map: HashMap<String, String> = [
            ("username".to_string(), "username".to_string()),
            ("password".to_string(), "password".to_string()),
        ]
        .into_iter()
        .collect();
        let vars: HashMap<String, String> = [
            (
                "username".to_string(),
                "Jerome212235\nKayla85467".to_string(),
            ),
            ("password".to_string(), "s3cret1\ns3cret2".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            zip_column_rows(&headers, &map, &vars),
            vec![
                vec!["Jerome212235".to_string(), "s3cret1".to_string()],
                vec!["Kayla85467".to_string(), "s3cret2".to_string()],
            ]
        );
    }

    #[test]
    fn zip_column_rows_keeps_single_values_on_one_row() {
        let headers = vec!["a".to_string(), "b".to_string()];
        let map: HashMap<String, String> = [
            ("a".to_string(), "va".to_string()),
            ("b".to_string(), "vb".to_string()),
        ]
        .into_iter()
        .collect();
        let vars: HashMap<String, String> = [
            ("va".to_string(), "one".to_string()),
            ("vb".to_string(), "two".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            zip_column_rows(&headers, &map, &vars),
            vec![vec!["one".to_string(), "two".to_string()]]
        );
    }

    #[test]
    fn zip_column_rows_keeps_lone_multiline_cell_intact() {
        // One address with a newline next to single-line columns is a cell,
        // not two rows — mismatched line counts never zip.
        let headers = vec!["name".to_string(), "address".to_string()];
        let map: HashMap<String, String> = [
            ("name".to_string(), "vname".to_string()),
            ("address".to_string(), "vaddr".to_string()),
        ]
        .into_iter()
        .collect();
        let vars: HashMap<String, String> = [
            ("vname".to_string(), "Ada".to_string()),
            ("vaddr".to_string(), "line1\nline2".to_string()),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            zip_column_rows(&headers, &map, &vars),
            vec![vec!["Ada".to_string(), "line1\nline2".to_string()]]
        );
    }

    #[test]
    fn remove_text_line_mirrors_read_addressing() {
        let content = "a\nb\nc\n";
        assert_eq!(
            remove_text_line(content, "first", 1).as_deref(),
            Some("b\nc\n")
        );
        assert_eq!(
            remove_text_line(content, "last", 1).as_deref(),
            Some("a\nb\n")
        );
        assert_eq!(
            remove_text_line(content, "nth", 2).as_deref(),
            Some("a\nc\n")
        );
        assert_eq!(remove_text_line("", "first", 1), None);
        assert_eq!(remove_text_line(content, "nth", 9), None);
    }

    #[test]
    fn remove_json_element_drops_array_entries() {
        let content = r#"[{"a": 1}, {"a": 2}, {"a": 3}]"#;
        let first = remove_json_element(content, "first", 1).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&first).unwrap(),
            serde_json::json!([{"a": 2}, {"a": 3}])
        );
        let last = remove_json_element(content, "last", 1).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&last).unwrap(),
            serde_json::json!([{"a": 1}, {"a": 2}])
        );
        assert_eq!(remove_json_element("[]", "first", 1), None);
        assert_eq!(remove_json_element(content, "nth", 9), None);
    }

    #[test]
    fn remove_table_row_keeps_the_header() {
        let rows = vec![
            vec!["h1".to_string(), "h2".to_string()],
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string(), "d".to_string()],
        ];
        assert_eq!(
            remove_table_row(&rows, "first", 1).unwrap(),
            vec![
                vec!["h1".to_string(), "h2".to_string()],
                vec!["c".to_string(), "d".to_string()],
            ]
        );
        assert_eq!(remove_table_row(&rows[..1], "first", 1), None);
        assert_eq!(remove_table_row(&rows, "nth", 7), None);
    }

    #[test]
    fn parse_condition_branches_reads_branches_and_rejects_junk() {
        assert!(parse_condition_branches(None).unwrap().is_empty());
        assert!(parse_condition_branches(Some(&"  ".to_string()))
            .unwrap()
            .is_empty());
        let raw = r#"[{"condition": {"source": "variable", "selector": "status", "operator": "equals", "expected": "ok", "timeoutMs": 1000}, "actions": []}, {"condition": {"source": "constant", "operator": "equals", "expected": "", "timeoutMs": 1000}, "actions": []}]"#;
        let branches = parse_condition_branches(Some(&raw.to_string())).unwrap();
        assert_eq!(branches.len(), 2);
        assert_eq!(branches[0].actions.len(), 0);
        assert!(parse_condition_branches(Some(&"not json".to_string())).is_err());
    }

    #[test]
    fn rehighlight_script_escapes_and_targets() {
        // Quotes and backslashes in captured text must survive embedding.
        // The query runs against `doc` (top document or the recorded frame).
        let script = selection_rehighlight_script("div.content", "say \"hi\" \\ bye", None);
        assert!(script.contains("__keresResolve(doc, \"div.content\")"));
        assert!(script.contains("say \\\"hi\\\" \\\\ bye"));
        assert!(script.contains("scrollIntoView"));
        assert!(script.contains("removeAllRanges"));
    }

    #[test]
    fn rehighlight_script_supports_frame_highlights() {
        let script = selection_rehighlight_script("p.body", "hello", Some("iframe.mail-view"));
        assert!(script.contains("\"iframe.mail-view\""));
        assert!(script.contains("contentDocument"));
        assert!(script.contains(crate::human::playback::FRAME_BLOCKED_SENTINEL));
        // No frame recorded — the frame selector renders empty so the top
        // document path runs, exactly as before.
        let plain = selection_rehighlight_script("p.body", "hello", None);
        assert!(plain.contains("const frameSel = \"\""));
    }

    #[test]
    fn evaluate_text_unwraps_driver_wrapping() {
        assert_eq!(
            evaluate_text(&serde_json::Value::String("hello".to_string())),
            "hello"
        );
        assert_eq!(
            evaluate_text(&serde_json::Value::String("\"hi\"".to_string())),
            "hi"
        );
        assert_eq!(evaluate_text(&serde_json::json!({"a": 1})), "{\"a\":1}");
    }

    #[test]
    fn json_path_value_walks_dots_and_numbers() {
        let doc = serde_json::json!({"user": {"email": "a@t.dev"}, "items": [{"p": 3}]});
        assert_eq!(
            resolve_json_path_value(&doc, "user.email").as_deref(),
            Some("a@t.dev")
        );
        assert_eq!(
            resolve_json_path_value(&doc, "items.0.p").as_deref(),
            Some("3")
        );
        assert_eq!(resolve_json_path_value(&doc, "missing.deep"), None);
    }

    #[test]
    fn delete_sandbox_resolves_and_contains() {
        let root = std::env::temp_dir().join("keres-delete-test");
        let _ = std::fs::create_dir_all(&root);
        let inner = root.join("sub");
        let _ = std::fs::create_dir_all(&inner);
        // Bare names join the workspace.
        assert_eq!(
            resolve_delete_target("a.txt", Some(&root), &inner),
            root.join("a.txt")
        );
        // Absolute paths pass through untouched.
        let abs = std::env::temp_dir().join("keres-delete-test-abs.txt");
        assert_eq!(
            resolve_delete_target(abs.to_string_lossy().as_ref(), Some(&root), &inner),
            abs
        );
        // Eligibility needs containment after canonicalization.
        let file = root.join("gone.txt");
        let _ = std::fs::write(&file, "x");
        let canon = file.canonicalize().expect("temp file");
        assert!(delete_target_eligible(&canon, std::slice::from_ref(&root)));
        assert!(!delete_target_eligible(
            &canon,
            std::slice::from_ref(&inner)
        ));
        // A `..` hop that stays inside still matches (it resolves inside);
        // one that leaves never does.
        let inside = inner
            .join("..")
            .join("gone.txt")
            .canonicalize()
            .expect("hop");
        assert!(delete_target_eligible(&inside, std::slice::from_ref(&root)));
        let outside = std::env::temp_dir().join("keres-delete-test-outside.txt");
        let _ = std::fs::write(&outside, "x");
        let outside_canon = outside.canonicalize().expect("outside file");
        assert!(!delete_target_eligible(
            &outside_canon,
            std::slice::from_ref(&root)
        ));
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sanitize_var_name_keeps_valid_identifiers() {
        assert_eq!(sanitize_var_name("email", 0), "email");
        assert_eq!(sanitize_var_name("Topic Name", 0), "Topic_Name");
        assert_eq!(sanitize_var_name("price ($)", 2), "price");
        assert_eq!(sanitize_var_name("", 3), "col3");
        assert_eq!(sanitize_var_name("  ", 4), "col4");
    }

    #[test]
    fn rows_loop_binds_each_row_then_leaves() {
        let (_guard, root, path) = write_temp_rows("emails.txt", "a@test.dev\n\nb@test.dev\n");
        let steps = vec![
            rows_loop(1, &path, "txt", ""),
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        let mut stack = Vec::new();
        let mut total = 0u64;
        let mut vars = HashMap::new();
        let mut never =
            |_: &super::super::recording::HumanCondition, _: &HashMap<String, String>| false;
        // Enter binds the first non-empty line (blank lines never iterate).
        assert_eq!(
            loop_enter(&steps, 0, &mut stack, &mut vars, &root, &mut never).unwrap(),
            1
        );
        assert_eq!(vars.get("row").map(String::as_str), Some("a@test.dev"));
        // End of pass one → second row bound, back to body.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut never).unwrap(),
            1
        );
        assert_eq!(vars.get("row").map(String::as_str), Some("b@test.dev"));
        // Rows exhausted → past the block.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut never).unwrap(),
            3
        );
        assert!(stack.is_empty());
    }

    #[test]
    fn rows_loop_maps_csv_columns_to_variables() {
        let (_guard, root, path) = write_temp_rows(
            "leads.csv",
            "name,email\nAda,a@test.dev\nGrace,g@test.dev\n",
        );
        let steps = vec![
            rows_loop(1, &path, "csv", "{\"email\":\"contact\"}"),
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        let mut stack = Vec::new();
        let mut total = 0u64;
        let mut vars = HashMap::new();
        let mut never =
            |_: &super::super::recording::HumanCondition, _: &HashMap<String, String>| false;
        assert_eq!(
            loop_enter(&steps, 0, &mut stack, &mut vars, &root, &mut never).unwrap(),
            1
        );
        // Mapped column uses its variable; unmapped defaults to the header.
        assert_eq!(vars.get("contact").map(String::as_str), Some("a@test.dev"));
        assert_eq!(vars.get("name").map(String::as_str), Some("Ada"));
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut never).unwrap(),
            1
        );
        assert_eq!(vars.get("contact").map(String::as_str), Some("g@test.dev"));
    }

    #[test]
    fn rows_loop_skips_empty_files_and_refuses_missing_ones() {
        let (_guard, root, empty) = write_temp_rows("empty.txt", "\n  \n");
        let steps = vec![
            rows_loop(1, &empty, "txt", ""),
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        let mut stack = Vec::new();
        let mut vars = HashMap::new();
        let mut never =
            |_: &super::super::recording::HumanCondition, _: &HashMap<String, String>| false;
        // No rows → whole block skipped, same as a false while-condition.
        assert_eq!(
            loop_enter(&steps, 0, &mut stack, &mut vars, &root, &mut never).unwrap(),
            3
        );
        assert!(stack.is_empty());
        // A broken path fails loudly instead of silently skipping the block.
        let missing = rows_loop(1, "missing.csv", "csv", "");
        let steps = vec![
            missing,
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        assert!(loop_enter(&steps, 0, &mut stack, &mut vars, &root, &mut never).is_err());
    }

    #[test]
    fn loop_times_parses_a_sane_range() {
        assert_eq!(parse_loop_times(&count_loop(1, "3")).unwrap(), 3);
        assert!(parse_loop_times(&count_loop(1, "0")).is_err());
        assert!(parse_loop_times(&count_loop(1, "1001")).is_err());
        assert!(parse_loop_times(&count_loop(1, "many")).is_err());
        assert!(parse_loop_times(&loop_step(HumanStepKind::Loop, 1)).is_err());
    }

    #[test]
    fn count_loop_repeats_then_leaves() {
        // Loop×2[0] Click[1] EndLoop[2]: visits 1,2,1,2 then exits.
        let steps = vec![
            count_loop(1, "2"),
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        let mut stack = Vec::new();
        let mut total = 0u64;
        let mut vars = HashMap::new();
        let mut never =
            |_: &super::super::recording::HumanCondition, _: &HashMap<String, String>| false;
        // Enter → body.
        assert_eq!(
            loop_enter(
                &steps,
                0,
                &mut stack,
                &mut vars,
                std::path::Path::new("."),
                &mut never,
            )
            .unwrap(),
            1
        );
        // First pass end → back to body.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut never).unwrap(),
            1
        );
        assert_eq!(total, 1);
        // Second pass end → past the block.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut never).unwrap(),
            3
        );
        assert!(stack.is_empty());
        // Stray ends and unclosed starts fail honestly.
        assert!(loop_exit(2, 9, &mut stack, &mut total, &mut vars, &mut never).is_err());
        assert!(loop_enter(
            &steps[0..2],
            0,
            &mut stack,
            &mut vars,
            std::path::Path::new("."),
            &mut never,
        )
        .is_err());
    }

    #[test]
    fn while_loop_follows_the_condition() {
        use super::super::recording::{ConditionOperator, ConditionSource, HumanCondition};
        let mut start = count_loop(1, "5");
        start.condition = Some(HumanCondition {
            source: ConditionSource::Constant,
            selector: None,
            locator: None,
            frame_selector: None,
            attribute: None,
            operator: ConditionOperator::Equals,
            expected: "yes".to_string(),
            timeout_ms: 0,
            else_action: None,
            then_do: None,
        });
        let steps = vec![
            start,
            loop_step(HumanStepKind::Click, 2),
            loop_step(HumanStepKind::EndLoop, 3),
        ];
        let mut stack = Vec::new();
        let mut total = 0u64;
        let mut vars = HashMap::new();
        // False up front → whole block skipped.
        let mut never =
            |_: &super::super::recording::HumanCondition, _: &HashMap<String, String>| false;
        assert_eq!(
            loop_enter(
                &steps,
                0,
                &mut stack,
                &mut vars,
                std::path::Path::new("."),
                &mut never,
            )
            .unwrap(),
            3
        );
        assert!(stack.is_empty());
        // True once, then false → one pass, then out.
        let mut calls = 0;
        let mut once = |_: &super::super::recording::HumanCondition,
                        _: &HashMap<String, String>| {
            calls += 1;
            calls == 1
        };
        assert_eq!(
            loop_enter(
                &steps,
                0,
                &mut stack,
                &mut vars,
                std::path::Path::new("."),
                &mut once,
            )
            .unwrap(),
            1
        );
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut vars, &mut once).unwrap(),
            3
        );
        assert!(stack.is_empty());
    }

    #[test]
    fn goto_directive_parses_only_exact_shapes() {
        assert_eq!(parse_goto_directive(r#"{"goto_step": 5}"#), Some(5));
        assert_eq!(parse_goto_directive("  {\"goto_step\": 1}  "), Some(1));
        // Anything else is an answer, never a jump.
        assert_eq!(parse_goto_directive("go to step 5"), None);
        assert_eq!(parse_goto_directive(r#"{"goto_step": 0}"#), None);
        assert_eq!(parse_goto_directive(r#"{"goto_step": "5"}"#), None);
        // Extra keys demote it to a normal answer — jumps stay unambiguous.
        assert_eq!(
            parse_goto_directive(r#"{"answer": "x", "goto_step": 5}"#),
            None
        );
        assert_eq!(parse_goto_directive(""), None);
    }

    #[test]
    fn browser_tool_specs_come_from_the_agent_catalog() {
        let specs = recorder_browser_tools();
        let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
        for expected in RECORDER_BROWSER_TOOLS {
            assert!(names.contains(expected), "missing {expected}");
        }
        // Same arg shapes the agent uses: a click needs a target.
        let click = specs.iter().find(|spec| spec.name == "click").unwrap();
        assert!(click.parameters.to_string().contains("target"));
    }

    #[test]
    fn recorder_scraping_tools_cover_any_site_content() {
        // The nairaland gap: snapshot alone hid hrefs and reads had no tool.
        // The recorder must expose per-element reads plus bulk JS extraction.
        let specs = recorder_browser_tools();
        for expected in [
            "get_text",
            "get_attribute",
            "get_html",
            "evaluate",
            "wait_for_load",
            "hover",
            "select_option",
            "screenshot",
            "upload_file",
        ] {
            assert!(
                specs.iter().any(|s| s.name == expected),
                "missing scraper {expected}"
            );
        }
        let get_attr = specs
            .iter()
            .find(|spec| spec.name == "get_attribute")
            .unwrap();
        assert!(get_attr.parameters.to_string().contains("href"));
        // All four build real automation operations (no refused calls).
        for (name, args) in [
            ("get_text", serde_json::json!({"target": {"ref": "el_1"}})),
            (
                "get_attribute",
                serde_json::json!({"target": {"ref": "el_1"}, "name": "href"}),
            ),
            ("get_html", serde_json::json!({"target": {"ref": "el_1"}})),
            ("evaluate", serde_json::json!({"script": "1+1"})),
        ] {
            let op = crate::agent::tools::build_operation(name, "p", &args);
            assert!(op.is_ok(), "{name} must build: {op:?}");
        }
    }

    #[test]
    fn recorder_complex_tools_render_and_materialize() {
        // wait_for_load settles dynamic pages; screenshot summarizes without
        // flooding context; hover/select convert to replay steps.
        let completed = |data: serde_json::Value| crate::automation::model::ActionResult {
            action_id: "a1".to_string(),
            status: crate::automation::model::ActionStatus::Completed,
            duration_ms: 1,
            data: Some(data),
            error: None,
        };
        assert_eq!(
            render_recorder_browser_outcome("wait_for_load", &completed(serde_json::Value::Null)),
            "loaded."
        );
        let shot = render_recorder_browser_outcome(
            "screenshot",
            &completed(serde_json::json!({"width": 1280, "height": 800})),
        );
        assert!(shot.contains("1280x800"), "{shot}");
        let hover_action = RecorderAction {
            tool: "hover".to_string(),
            arguments: serde_json::json!({}),
            locator: Some(Locator::Css {
                selector: "#menu".to_string(),
            }),
            tab_url: None,
            succeeded: true,
        };
        let select_action = RecorderAction {
            tool: "select_option".to_string(),
            arguments: serde_json::json!({"value": "ng"}),
            locator: Some(Locator::Css {
                selector: "#country".to_string(),
            }),
            tab_url: None,
            succeeded: true,
        };
        let shot_action = RecorderAction {
            tool: "screenshot".to_string(),
            arguments: serde_json::json!({}),
            locator: None,
            tab_url: None,
            succeeded: true,
        };
        let (steps, complete) =
            materialize_ai_actions(&[hover_action, select_action, shot_action], None);
        assert!(complete, "{steps:?}");
        let kinds: Vec<&str> = steps.iter().map(|s| s.kind.as_str()).collect();
        assert!(kinds.contains(&"hover"), "{kinds:?}");
        assert!(kinds.contains(&"select"), "{kinds:?}");
        assert!(kinds.contains(&"screenshot"), "{kinds:?}");
    }

    #[test]
    fn recorder_upload_resolves_workspace_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        std::fs::create_dir_all(base.join("ai_files")).unwrap();
        std::fs::write(base.join("ai_files/resume.pdf"), "%PDF").unwrap();
        let storage = crate::storage::StoragePaths::from_base(
            base.to_path_buf(),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );
        // Bare workspace name resolves.
        let abs = resolve_recorder_upload_path(&storage, "resume.pdf").expect("resolve");
        assert!(abs.ends_with("resume.pdf"), "{abs}");
        assert!(std::path::Path::new(&abs).is_file());
        // Missing names name the fix, never a dead path.
        let missing = resolve_recorder_upload_path(&storage, "nope.pdf").unwrap_err();
        assert!(missing.contains("list_saved_files"), "{missing}");
        // `..` escapes and outside-absolute paths are refused.
        assert!(resolve_recorder_upload_path(&storage, "../secret.txt").is_err());
        assert!(resolve_recorder_upload_path(&storage, "a/b.pdf").is_err());
        let outside = if cfg!(windows) {
            "C:\\Windows\\Temp\\evil.pdf"
        } else {
            "/tmp/evil.pdf"
        };
        let refused = resolve_recorder_upload_path(&storage, outside).unwrap_err();
        assert!(
            refused.contains("workspace") || refused.contains("does not exist"),
            "{refused}"
        );
        // An existing outside-workspace file is refused as workspace-only.
        let outside_file = base.join("outside.pdf");
        std::fs::write(&outside_file, "x").unwrap();
        let outside_abs = outside_file.to_string_lossy().to_string();
        let refused = resolve_recorder_upload_path(&storage, &outside_abs).unwrap_err();
        assert!(refused.contains("workspace"), "{refused}");
        // Empty needs a file.
        assert!(resolve_recorder_upload_path(&storage, "  ").is_err());
    }

    #[test]
    fn recorder_upload_reads_every_argument_shape() {
        for (args, expected) in [
            (serde_json::json!({"path": "a.pdf"}), "a.pdf"),
            (serde_json::json!({"filename": "b.pdf"}), "b.pdf"),
            (serde_json::json!({"file": "c.pdf"}), "c.pdf"),
            (serde_json::json!({"value": "d.pdf"}), "d.pdf"),
            (serde_json::json!({"files": ["e.pdf"]}), "e.pdf"),
            (
                serde_json::json!({"target": {"ref": "el_1"}, "path": " f.pdf "}),
                " f.pdf ",
            ),
        ] {
            assert_eq!(upload_path_arg(&args).as_deref(), Some(expected));
        }
        assert!(upload_path_arg(&serde_json::json!({})).is_none());
        assert!(upload_path_arg(&serde_json::json!({"path": "   "})).is_none());
        assert!(upload_path_arg(&serde_json::json!({"files": []})).is_none());
    }

    #[test]
    fn recorder_upload_renders_and_materializes() {
        let completed = |data: serde_json::Value| crate::automation::model::ActionResult {
            action_id: "a1".to_string(),
            status: crate::automation::model::ActionStatus::Completed,
            duration_ms: 1,
            data: Some(data),
            error: None,
        };
        let text =
            render_recorder_browser_outcome("upload_file", &completed(serde_json::Value::Null));
        assert!(text.contains("uploaded"), "{text}");
        let action = RecorderAction {
            tool: "upload_file".to_string(),
            arguments: serde_json::json!({"path": "/tmp/ai/resume.pdf"}),
            locator: Some(Locator::Css {
                selector: "input[type=file]".to_string(),
            }),
            tab_url: None,
            succeeded: true,
        };
        let (steps, complete) = materialize_ai_actions(std::slice::from_ref(&action), None);
        assert!(complete, "{steps:?}");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].kind, "upload");
        assert_eq!(
            steps[0].value.as_deref(),
            Some("/tmp/ai/resume.pdf"),
            "{steps:?}"
        );
        // Unresolved uploads block conversion instead of replaying half a flow.
        let bad = RecorderAction {
            locator: None,
            ..action.clone()
        };
        let (_, complete) = materialize_ai_actions(std::slice::from_ref(&bad), None);
        assert!(!complete);
    }

    #[test]
    fn replay_upload_resolves_workspace_names_and_keeps_absolute() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        std::fs::create_dir_all(base.join("ai_files")).unwrap();
        std::fs::write(base.join("ai_files/resume.pdf"), "%PDF").unwrap();
        let storage = crate::storage::StoragePaths::from_base(
            base.to_path_buf(),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );
        // Bare names (what Choose file… stores) resolve to absolute paths.
        let abs = resolve_replay_upload_path(Some(&storage), "resume.pdf").expect("resolve");
        assert!(std::path::Path::new(&abs).is_absolute(), "{abs}");
        // Old recordings with absolute paths keep working when the file exists.
        assert_eq!(
            resolve_replay_upload_path(Some(&storage), &abs).expect("absolute"),
            abs
        );
        // Missing files name the fix instead of the engine's bare error.
        for bad in ["", "   ", "ghost.pdf", "../escape.pdf"] {
            let err = resolve_replay_upload_path(Some(&storage), bad).unwrap_err();
            assert!(
                err.message.contains("Choose file") || err.message.contains("workspace"),
                "'{bad}': {}",
                err.message
            );
        }
        // Without storage even names cannot resolve.
        assert!(resolve_replay_upload_path(None, "resume.pdf").is_err());
    }

    #[test]
    fn repetition_guard_names_dead_approaches() {
        // Same tool, identical result twice: exhausted, name the escape.
        let history = vec![
            ("navigate".to_string(), "done.".to_string()),
            ("get_text".to_string(), "Header junk".to_string()),
            ("get_text".to_string(), "Header junk".to_string()),
        ];
        let note = repeat_nudge(&history).expect("nudge");
        assert!(note.contains("get_text"), "{note}");
        assert!(note.contains("exhausted"), "{note}");
        // Same tool three times with varying output: step back, one big call.
        let history = vec![
            ("get_text".to_string(), "a".to_string()),
            ("get_text".to_string(), "b".to_string()),
            ("get_text".to_string(), "c".to_string()),
        ];
        let note = repeat_nudge(&history).expect("nudge");
        assert!(note.contains("get_text"), "{note}");
        assert!(note.contains("most informative"), "{note}");
        // Healthy patterns stay silent: distinct tools, or a repeat broken
        // by a different call (re-observe after acting is normal).
        assert!(repeat_nudge(&[]).is_none());
        assert!(repeat_nudge(&[("snapshot".to_string(), "URL: x".to_string())]).is_none());
        assert!(repeat_nudge(&[
            ("get_text".to_string(), "Header junk".to_string()),
            ("snapshot".to_string(), "URL: x".to_string()),
            ("get_text".to_string(), "Header junk".to_string()),
        ])
        .is_none());
        assert!(repeat_nudge(&[
            ("snapshot".to_string(), "URL: x".to_string()),
            ("evaluate".to_string(), "[{...}]".to_string()),
        ])
        .is_none());
    }

    #[test]
    fn recorder_scrape_outcomes_return_content_not_done() {
        let completed = |data: serde_json::Value| crate::automation::model::ActionResult {
            action_id: "a1".to_string(),
            status: crate::automation::model::ActionStatus::Completed,
            duration_ms: 1,
            data: Some(data),
            error: None,
        };
        let text = render_recorder_browser_outcome(
            "get_text",
            &completed(serde_json::json!("First topic")),
        );
        assert!(text.contains("First topic"), "{text}");
        let href = render_recorder_browser_outcome(
            "get_attribute",
            &completed(serde_json::json!("/123/topic")),
        );
        assert!(href.contains("/123/topic"), "{href}");
        let bulk = render_recorder_browser_outcome(
            "evaluate",
            &completed(serde_json::json!([{"text": "t", "href": "/1"}])),
        );
        assert!(bulk.contains("/1"), "{bulk}");
        let none = render_recorder_browser_outcome("get_text", &completed(serde_json::Value::Null));
        assert_eq!(none, "(none)");
    }

    #[test]
    fn snapshot_rendering_is_bounded_text_with_refs() {
        let data = serde_json::json!({
            "pageId": "p1",
            "url": "https://example.com/inbox",
            "title": "Inbox",
            "elements": [
                {"refId": "a1", "tag": "button", "role": "button",
                 "name": "Send", "text": "Send message",
                 "value": null, "states": {}, "attributes": {},
                 "selector": null, "children": []}
            ],
            "truncated": false,
        });
        let rendered = render_recorder_snapshot(&Some(data));
        assert!(rendered.contains("https://example.com/inbox"));
        assert!(rendered.contains("[a1]"));
        assert!(rendered.contains("Send"));
        assert!(rendered.chars().count() <= 6200);
        assert!(render_recorder_snapshot(&None).contains("empty"));
    }

    #[test]
    fn snapshot_rendering_keeps_controls_ahead_of_prose() {
        // A big page (prose first, login control last — the Nairaland shape):
        // the shared renderer is interactive-first, so the control survives
        // while prose is cut. The old fork rendered in reverse with no
        // prioritization and the model scrolled past the login.
        let mut elements: Vec<serde_json::Value> = (0..150)
            .map(|i| {
                serde_json::json!({"refId": format!("t{i}"), "tag": "div", "role": null,
                     "name": null, "text": "lorem ipsum dolor sit amet consectetur",
                     "value": null, "states": {}, "attributes": {},
                     "selector": null, "children": []})
            })
            .collect();
        for i in 0..9 {
            elements.push(
                serde_json::json!({"refId": format!("nav{i}"), "tag": "a", "role": "link",
                     "name": null, "text": format!("Section {i}"),
                     "value": null, "states": {}, "attributes": {},
                     "selector": null, "children": []}),
            );
        }
        elements.push(
            serde_json::json!({"refId": "login1", "tag": "a", "role": "link",
                 "name": "Login", "text": "Login",
                 "value": null, "states": {}, "attributes": {},
                 "selector": null, "children": []}),
        );
        let data = serde_json::json!({
            "pageId": "p1",
            "url": "https://example.com/big",
            "title": "Big",
            "elements": elements,
            "truncated": false,
        });
        let rendered = render_recorder_snapshot(&Some(data));
        assert!(rendered.contains("[login1]"), "{rendered}");
        assert!(rendered.contains("Login"), "{rendered}");
    }

    #[test]
    fn storage_summary_counts_json_without_paths_or_contents() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        std::fs::create_dir_all(base.join("human_recordings")).unwrap();
        std::fs::create_dir_all(base.join("recordings")).unwrap();
        std::fs::create_dir_all(base.join("tasks/t1/deliveries")).unwrap();
        std::fs::create_dir_all(base.join("profiles/p1")).unwrap();
        std::fs::write(base.join("human_recordings/a.json"), "{}").unwrap();
        std::fs::write(base.join("human_recordings/b.json"), "{}").unwrap();
        std::fs::write(base.join("human_recordings/notes.txt"), "x").unwrap();
        std::fs::write(base.join("recordings/c.json"), "{}").unwrap();
        std::fs::write(base.join("tasks/t1/deliveries/d.json"), "{}").unwrap();
        std::fs::write(base.join("profiles/p1/e.json"), "{}").unwrap();
        std::fs::write(base.join("profiles/p1/secret.txt"), "nope").unwrap();
        let storage = crate::storage::StoragePaths::from_base(
            base.to_path_buf(),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );
        let summary = recorder_storage_summary(&storage, Some("p1"));
        assert!(summary.contains("2 workflow recording(s)"));
        assert!(summary.contains("1 agent recording(s)"));
        assert!(summary.contains("1 task file(s)"));
        assert!(summary.contains("Profile 'p1' holds 1 saved file(s)"));
        // Counts only: no paths, no contents.
        assert!(!summary.contains("secret"));
        assert!(!summary.contains("nope"));
        assert!(!summary.contains(base.to_string_lossy().as_ref()));
    }

    // --- recorder browser outcomes: failures surface, never "empty" -----

    fn failed_outcome() -> crate::automation::model::ActionResult {
        crate::automation::model::ActionResult {
            action_id: "a1".to_string(),
            status: crate::automation::model::ActionStatus::Failed,
            duration_ms: 3,
            data: None,
            error: Some(KeresError::page_not_found("gone").to_dto()),
        }
    }

    #[test]
    fn recorder_browser_failure_names_code_and_message() {
        let text = render_recorder_browser_outcome("snapshot", &failed_outcome());
        assert!(text.contains("Failed"), "{text}");
        assert!(text.contains("PAGE_NOT_FOUND"), "{text}");
        assert!(text.contains("gone"), "{text}");
        assert!(!text.contains("came back empty"), "{text}");
    }

    #[test]
    fn recorder_browser_timeout_surfaces_too() {
        let mut outcome = failed_outcome();
        outcome.status = crate::automation::model::ActionStatus::Timeout;
        let text = render_recorder_browser_outcome("click", &outcome);
        assert!(text.contains("Timeout"), "{text}");
        assert!(text.contains("PAGE_NOT_FOUND"), "{text}");
    }

    #[test]
    fn recorder_browser_completed_snapshot_without_data_stays_empty() {
        let mut outcome = failed_outcome();
        outcome.status = crate::automation::model::ActionStatus::Completed;
        outcome.error = None;
        let text = render_recorder_browser_outcome("snapshot", &outcome);
        assert!(text.contains("came back empty"), "{text}");
        let done = render_recorder_browser_outcome("click", &outcome);
        assert_eq!(done, "done.");
    }

    // --- recorder tab tools -------------------------------------------------

    #[test]
    fn recorder_tab_specs_come_from_the_catalog() {
        let specs = recorder_browser_tools();
        assert!(specs.iter().any(|s| s.name == "list_tabs"));
        assert!(specs.iter().any(|s| s.name == "switch_tab"));
        assert_eq!(specs.len(), RECORDER_BROWSER_TOOLS.len());
    }

    #[test]
    fn replay_settle_gate_covers_navigation_class_only() {
        use crate::automation::model::AutomationOperation;
        for op in [
            AutomationOperation::Navigate {
                page_id: "p".to_string(),
                url: "https://x.example/".to_string(),
                wait_until: None,
            },
            AutomationOperation::Reload {
                page_id: "p".to_string(),
            },
            AutomationOperation::Back {
                page_id: "p".to_string(),
            },
            AutomationOperation::Forward {
                page_id: "p".to_string(),
            },
        ] {
            assert!(op_triggers_replay_settle(&op), "{op:?}");
        }
        for op in [
            AutomationOperation::Snapshot {
                page_id: "p".to_string(),
                limits: None,
            },
            AutomationOperation::Click {
                page_id: "p".to_string(),
                target: crate::automation::model::ElementTarget::Locator {
                    locator: Locator::Css {
                        selector: "body".to_string(),
                    },
                },
                click_count: Some(1),
            },
        ] {
            assert!(!op_triggers_replay_settle(&op), "{op:?}");
        }
    }

    #[test]
    fn recorder_settle_gate_covers_page_changers_only() {
        for name in ["navigate", "click", "press_key"] {
            assert!(recorder_step_settles(name), "{name}");
        }
        for name in ["snapshot", "fill", "scroll", "list_tabs", "switch_tab"] {
            assert!(!recorder_step_settles(name), "{name}");
        }
    }

    #[test]
    fn recorder_action_specs_teach_the_ref_format() {
        // The model copies what it sees: snapshots render [el_..], but the
        // call needs the bare id. The spec must say so, or clicks misfire.
        let specs = recorder_browser_tools();
        for name in [
            "click",
            "fill",
            "press_key",
            "hover",
            "select_option",
            "upload_file",
            "get_text",
            "get_attribute",
            "get_html",
        ] {
            let spec = specs.iter().find(|s| s.name == name).expect(name);
            assert!(spec.description.contains("WITHOUT"), "{name}");
            assert!(spec.description.contains("\"ref\""), "{name}");
        }
    }

    #[test]
    fn recorder_tabs_render_counts_first() {
        let text = render_recorder_tabs(&pages());
        assert!(text.contains("3 open tabs"), "{text}");
        assert!(text.contains("p2"), "{text}");
        assert!(text.contains("Inbox"), "{text}");
        assert_eq!(render_recorder_tabs(&[]), "no open tabs in this session.");
    }

    #[test]
    fn recorder_switch_parses_page_id_strictly() {
        let good = recorder_call("switch_tab", serde_json::json!({"pageId": " p2 "}));
        assert_eq!(switch_tab_target(&good).as_deref(), Some("p2"));
        for bad in [
            serde_json::json!({}),
            serde_json::json!({"pageId": ""}),
            serde_json::json!({"pageId": "   "}),
            serde_json::json!({"pageId": 42}),
        ] {
            assert!(switch_tab_target(&recorder_call("switch_tab", bad)).is_none());
        }
    }

    #[test]
    fn recorder_retarget_moves_off_closed_tabs() {
        // Tracked page alive: stay put.
        assert!(retarget_ai_page(&pages(), "p2").is_none());
        // Tracked page gone: first Ready page wins, with a note naming it.
        let (next, note) = retarget_ai_page(&pages(), "gone").expect("retarget");
        assert_eq!(next, "p1");
        assert!(note.contains("closed"), "{note}");
        assert!(note.contains("p1"), "{note}");
        assert!(note.contains("Snapshot"), "{note}");
        // An Active page beats session order.
        let mut with_active = pages();
        with_active.push(PageModel {
            page_id: "live".to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: "https://example.com/live".to_string(),
            title: "Live".to_string(),
            state: PageState::Active,
            created_at_ms: 0,
        });
        let (next, _) = retarget_ai_page(&with_active, "gone").expect("retarget");
        assert_eq!(next, "live");
        // Nothing live: stay (calls fail honestly from there).
        let empty: Vec<PageModel> = vec![];
        assert!(retarget_ai_page(&empty, "gone").is_none());
        // Tracked page alive but privileged (new-tab): move to a drivable one.
        let mut with_newtab = pages();
        with_newtab.push(PageModel {
            page_id: "nt".to_string(),
            session_id: "s".to_string(),
            native_id: "n".to_string(),
            url: "chrome://newtab/".to_string(),
            title: "New Tab".to_string(),
            state: PageState::Active,
            created_at_ms: 0,
        });
        let (next, note) = retarget_ai_page(&with_newtab, "nt").expect("leave newtab");
        assert_eq!(next, "p1");
        assert!(note.contains("cannot be driven"), "{note}");
        // Only privileged pages live: stay (nothing drivable to move to).
        let only_privileged = vec![with_newtab.pop().expect("newtab")];
        assert!(retarget_ai_page(&only_privileged, "gone").is_none());
    }

    #[test]
    fn recorder_action_targets_parse_every_shape() {
        let ref_of = |args: serde_json::Value| match ai_action_target(&args) {
            Some(AiTarget::Ref(id)) => Some(id),
            _ => None,
        };
        assert_eq!(
            ref_of(serde_json::json!({"target": {"ref": "el_1"}})).as_deref(),
            Some("el_1")
        );
        assert_eq!(
            ref_of(serde_json::json!({"target": {"ref_id": "[el_2]"}})).as_deref(),
            Some("el_2")
        );
        assert_eq!(
            ref_of(serde_json::json!({"target": "el_3"})).as_deref(),
            Some("el_3")
        );
        assert_eq!(
            ref_of(serde_json::json!({"ref": "el_4"})).as_deref(),
            Some("el_4")
        );
        // CSS travels as Css, never as a ref.
        assert!(matches!(
            ai_action_target(&serde_json::json!({"target": {"selector": "#b"}})),
            Some(AiTarget::Css(selector)) if selector == "#b"
        ));
        assert!(matches!(
            ai_action_target(&serde_json::json!({"target": "#b"})),
            Some(AiTarget::Css(_))
        ));
        assert!(matches!(
            ai_action_target(&serde_json::json!({"target": "[type=\"text\"]"})),
            Some(AiTarget::Css(_))
        ));
        // Empty shapes parse to nothing.
        assert!(ai_action_target(&serde_json::json!({})).is_none());
        assert!(ai_action_target(&serde_json::json!({"target": {"ref": ""}})).is_none());
    }

    #[test]
    fn recorder_materialize_converts_complete_runs_only() {
        let css = || Locator::Css {
            selector: "#login".to_string(),
        };
        let action =
            |tool: &str, args: serde_json::Value, locator: Option<Locator>| -> RecorderAction {
                RecorderAction {
                    tool: tool.to_string(),
                    arguments: args,
                    locator,
                    tab_url: None,
                    succeeded: true,
                }
            };
        let actions = vec![
            action(
                "navigate",
                serde_json::json!({"url": "https://x.example/login"}),
                None,
            ),
            action("snapshot", serde_json::Value::Null, None),
            action(
                "click",
                serde_json::json!({"target": {"ref": "el_1"}}),
                Some(css()),
            ),
            action(
                "fill",
                serde_json::json!({"target": {"ref": "el_2"}, "value": "u"}),
                Some(css()),
            ),
            action(
                "press_key",
                serde_json::json!({"key": "Enter", "target": {"ref": "el_2"}}),
                Some(css()),
            ),
            action("scroll", serde_json::json!({"x": 0, "y": 500}), None),
            action("list_tabs", serde_json::Value::Null, None),
        ];
        let (steps, complete) = materialize_ai_actions(&actions, Some("title"));
        assert!(complete);
        // navigate/click/fill/press/scroll + page extract; observers skipped.
        assert_eq!(steps.len(), 6);
        assert_eq!(steps[0].kind, "navigate");
        assert_eq!(steps[0].url.as_deref(), Some("https://x.example/login"));
        assert_eq!(steps[1].kind, "click");
        assert!(matches!(steps[1].locator, Some(Locator::Css { .. })));
        assert_eq!(steps[1].selector.as_deref(), Some("#login"));
        assert_eq!(steps[2].value.as_deref(), Some("u"));
        assert_eq!(steps[3].key.as_deref(), Some("Enter"));
        assert_eq!(steps[4].value.as_deref(), Some("500"));
        assert_eq!(steps[4].meta.as_ref().unwrap().get("x").unwrap(), "0");
        assert_eq!(steps[5].kind, "extract");
        assert_eq!(steps[5].variable.as_deref(), Some("title"));
        assert_eq!(
            steps[5].meta.as_ref().unwrap().get("scope").unwrap(),
            "page"
        );
        // A failed action blocks conversion: partial runs stay AI-driven.
        let mut broken = actions.clone();
        broken[2].succeeded = false;
        let (_, complete) = materialize_ai_actions(&broken, None);
        assert!(!complete);
        // An unresolved click blocks too.
        let mut dangling = actions.clone();
        dangling[2].locator = None;
        let (_, complete) = materialize_ai_actions(&dangling, None);
        assert!(!complete);
        // switch_tab converts on URL hint, blocks without one.
        let mut switched = actions.clone();
        switched.push(RecorderAction {
            tool: "switch_tab".to_string(),
            arguments: serde_json::json!({"pageId": "p9"}),
            locator: None,
            tab_url: Some("https://x.example/inbox".to_string()),
            succeeded: true,
        });
        let (steps, complete) = materialize_ai_actions(&switched, None);
        assert!(complete);
        assert_eq!(steps[5].kind, "tabSwitch");
        assert_eq!(steps[5].value.as_deref(), Some("https://x.example/inbox"));
    }

    #[test]
    fn recorder_materialization_gate_blocks_lossy_runs() {
        let css = || Locator::Css {
            selector: "#go".to_string(),
        };
        let action = |tool: &str, succeeded: bool| RecorderAction {
            tool: tool.to_string(),
            arguments: if tool == "navigate" {
                serde_json::json!({"url": "https://x.example/"})
            } else {
                serde_json::Value::Null
            },
            locator: if tool == "click" { Some(css()) } else { None },
            tab_url: None,
            succeeded,
        };
        let kinds = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Happy path: navigate + snapshot, one answer var → navigate + extract.
        let actions = vec![action("navigate", true), action("snapshot", true)];
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &actions,
            "output",
            "done",
            false,
        );
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].kind, "navigate");
        assert_eq!(steps[1].kind, "extract");
        // A jump needs the brain.
        let steps = materialization_gate(
            Some(5),
            &kinds(&["browser", "browser"]),
            &actions,
            "output",
            "done",
            false,
        );
        assert!(steps.is_empty());
        // A service call needs the brain.
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "connector"]),
            &actions,
            "output",
            "done",
            false,
        );
        assert!(steps.is_empty());
        // A call the executor never captured (gap) blocks.
        let steps = materialization_gate(
            None,
            &kinds(&["browser"]),
            &actions,
            "output",
            "done",
            false,
        );
        assert!(steps.is_empty());
        // A failed action blocks.
        let failed = vec![action("navigate", false), action("snapshot", true)];
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &failed,
            "output",
            "done",
            false,
        );
        assert!(steps.is_empty());
        // Multi-value answers stay AI-driven; empty answers convert actions.
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &actions,
            "output,title",
            "a,b",
            false,
        );
        assert!(steps.is_empty());
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &actions,
            "output,title",
            "",
            false,
        );
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].kind, "navigate");
        // Observers alone (no demonstrated actions) never convert: an
        // extract with unknown provenance is not a replay step.
        let watching = vec![action("snapshot", true), action("list_tabs", true)];
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &watching,
            "output",
            "text",
            false,
        );
        assert!(steps.is_empty());
    }

    #[test]
    fn recorder_materialize_keeps_repeated_actions() {
        let css = || Locator::Css {
            selector: "#go".to_string(),
        };
        // Verbatim repeats are usually iteration (five "next" clicks reach
        // page six) — every one is kept, since collapsing would replay a
        // different run than the proven one.
        let echo = vec![
            RecorderAction {
                tool: "navigate".to_string(),
                arguments: serde_json::json!({"url": "https://x.example/"}),
                locator: None,
                tab_url: None,
                succeeded: true,
            },
            RecorderAction {
                tool: "navigate".to_string(),
                arguments: serde_json::json!({"url": "https://x.example/"}),
                locator: None,
                tab_url: None,
                succeeded: true,
            },
            RecorderAction {
                tool: "snapshot".to_string(),
                arguments: serde_json::Value::Null,
                locator: None,
                tab_url: None,
                succeeded: true,
            },
            RecorderAction {
                tool: "click".to_string(),
                arguments: serde_json::json!({"target": {"ref": "el_1"}}),
                locator: Some(css()),
                tab_url: None,
                succeeded: true,
            },
            RecorderAction {
                tool: "click".to_string(),
                arguments: serde_json::json!({"target": {"ref": "el_1"}}),
                locator: Some(css()),
                tab_url: None,
                succeeded: true,
            },
        ];
        let (steps, complete) = materialize_ai_actions(&echo, None);
        assert!(complete);
        assert_eq!(steps.len(), 4);
        assert_eq!(steps[0].kind, "navigate");
        assert_eq!(steps[1].kind, "navigate");
        assert_eq!(steps[2].kind, "click");
        assert_eq!(steps[3].kind, "click");
        // Non-consecutive repeats are genuine flow, kept as-is.
        let flow = vec![
            echo[0].clone(),
            echo[3].clone(),
            RecorderAction {
                tool: "navigate".to_string(),
                arguments: serde_json::json!({"url": "https://y.example/"}),
                locator: None,
                tab_url: None,
                succeeded: true,
            },
        ];
        let (steps, complete) = materialize_ai_actions(&flow, None);
        assert!(complete);
        assert_eq!(steps.len(), 3);
    }

    #[test]
    fn recorder_dead_tab_note_lists_live_ids() {
        let note = dead_tab_note("p9", &pages());
        assert!(note.contains("p9"), "{note}");
        assert!(note.contains("p1"), "{note}");
        assert!(note.contains("list_tabs"), "{note}");
        let none = dead_tab_note("p9", &[]);
        assert!(none.contains("none"), "{none}");
    }

    // --- AI provider candidates: try-everything, blame-nothing ---------

    fn candidate_status(
        kind: crate::agent::model::ProviderKind,
        configured: bool,
        models: &[&str],
    ) -> crate::agent::provider::AdapterStatus {
        crate::agent::provider::AdapterStatus {
            provider_id: kind,
            display_name: "test",
            streaming: false,
            configured,
            models: models
                .iter()
                .map(|id| crate::agent::provider::ModelInfo {
                    id: id.to_string(),
                    supports_tools: true,
                    context_window: None,
                    vision: false,
                })
                .collect(),
            selected_model: None,
            is_default: false,
            error: None,
        }
    }

    /// A provider whose user-chosen model differs from its catalog's first
    /// entry: the choice must win, because taking entry #1 once sent a run to
    /// a flagship the account could not pay for while a working model sat
    /// further down the same list.
    #[test]
    fn recorder_candidates_prefer_the_chosen_model_over_the_first_catalog_entry() {
        use crate::agent::model::ProviderKind;
        let mut status = candidate_status(ProviderKind::Openrouter, true, &["flagship", "cheap"]);
        status.selected_model = Some("cheap".to_string());
        let candidates = ai_provider_candidates(&[status], None, None);
        assert_eq!(
            candidates,
            vec![(ProviderKind::Openrouter, "cheap".to_string())],
            "the user's chosen model must outrank the catalog's first entry"
        );
    }

    /// An explicit step model still wins over the stored choice: the step is
    /// the more specific instruction.
    #[test]
    fn recorder_candidates_keep_the_step_model_above_the_chosen_model() {
        use crate::agent::model::ProviderKind;
        let mut status = candidate_status(ProviderKind::Openrouter, true, &["flagship", "cheap"]);
        status.selected_model = Some("cheap".to_string());
        let candidates = ai_provider_candidates(&[status], None, Some("per-step-model"));
        assert_eq!(
            candidates,
            vec![(ProviderKind::Openrouter, "per-step-model".to_string())]
        );
    }

    /// No choice stored: the catalog's first entry is still the fallback, so
    /// unconfigured setups keep working.
    #[test]
    fn recorder_candidates_fall_back_to_the_first_catalog_entry() {
        use crate::agent::model::ProviderKind;
        let status = candidate_status(ProviderKind::Deepseek, true, &["flash", "chat"]);
        assert_eq!(
            ai_provider_candidates(&[status], None, None),
            vec![(ProviderKind::Deepseek, "flash".to_string())]
        );
    }

    #[test]
    fn recorder_candidates_prefer_the_named_provider() {
        use crate::agent::model::ProviderKind;
        let status = vec![
            candidate_status(ProviderKind::Openai, true, &["gpt-x"]),
            candidate_status(ProviderKind::OpenAiCompatible, true, &["custom"]),
        ];
        // Explicit pick first, model hint honored everywhere.
        let ordered = ai_provider_candidates(&status, Some("openai_compatible"), Some("my-model"));
        assert_eq!(ordered.len(), 2);
        assert_eq!(ordered[0].0, ProviderKind::OpenAiCompatible);
        assert_eq!(ordered[0].1, "my-model");
        assert_eq!(ordered[1].0, ProviderKind::Openai);
        // No hint: catalog order, first listed model each.
        let ordered = ai_provider_candidates(&status, None, None);
        assert_eq!(ordered[0].0, ProviderKind::Openai);
        assert_eq!(ordered[0].1, "gpt-x");
        assert_eq!(ordered[1].1, "custom");
        // Unconfigured providers never run; a dead hint falls through.
        let status = vec![
            candidate_status(ProviderKind::Openai, false, &["gpt-x"]),
            candidate_status(ProviderKind::OpenAiCompatible, true, &[]),
        ];
        let ordered = ai_provider_candidates(&status, Some("openai"), None);
        assert_eq!(ordered.len(), 1);
        assert_eq!(ordered[0].0, ProviderKind::OpenAiCompatible);
        assert_eq!(ordered[0].1, "gpt-4o-mini");
        // Nothing connected: no candidates (the setup message, not a failure).
        let status = vec![candidate_status(ProviderKind::Openai, false, &[])];
        assert!(ai_provider_candidates(&status, None, None).is_empty());
    }

    #[test]
    fn recorder_failure_note_names_every_attempt() {
        assert!(ai_run_failure_note(&[]).contains("no AI provider is connected"));
        let note = ai_run_failure_note(&[
            "OpenAI: 401 bad key".to_string(),
            "Custom: empty answer".to_string(),
        ]);
        assert!(note.contains("OpenAI: 401 bad key"), "{note}");
        assert!(note.contains("Custom: empty answer"), "{note}");
        assert!(note.contains("AI providers"), "{note}");
    }

    #[test]
    fn file_tools_stay_inside_the_sandbox() {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path();
        let storage = crate::storage::StoragePaths::from_base(
            base.to_path_buf(),
            base.join("cache"),
            base.join("logs"),
            base.join("temp"),
        );
        let file_call =
            |name: &str, args: serde_json::Value| crate::agent::provider::NormalizedToolCall {
                id: "call_1".to_string(),
                name: name.to_string(),
                arguments: args,
                thought_signature: None,
            };
        // Escape attempts are refused, never resolved outside.
        for evil in ["../evil.txt", "/abs/path.txt", "..", ""] {
            let out = execute_recorder_file_tool(
                &storage,
                &file_call(
                    RECORDER_READ_FILE_TOOL,
                    serde_json::json!({"filename": evil}),
                ),
                false,
            );
            assert!(out.contains("cannot read that file"), "for {evil}");
        }
        // Write → list → read round-trips; only names travel.
        let written = execute_recorder_file_tool(
            &storage,
            &file_call(
                RECORDER_WRITE_FILE_TOOL,
                serde_json::json!({"filename": "notes.txt", "content": "hello files"}),
            ),
            false,
        );
        assert!(written.starts_with("saved 'notes.txt'"));
        let listed = execute_recorder_file_tool(
            &storage,
            &file_call(RECORDER_LIST_FILES_TOOL, serde_json::json!({})),
            false,
        );
        assert!(listed.contains("notes.txt"));
        let read = execute_recorder_file_tool(
            &storage,
            &file_call(
                RECORDER_READ_FILE_TOOL,
                serde_json::json!({"filename": "notes.txt"}),
            ),
            false,
        );
        assert_eq!(read, "[text] hello files");
        // Delete obeys the step toggle, like service deletes.
        let refused = execute_recorder_file_tool(
            &storage,
            &file_call(
                RECORDER_DELETE_FILE_TOOL,
                serde_json::json!({"filename": "notes.txt"}),
            ),
            false,
        );
        assert!(refused.contains("delete permission"));
        let deleted = execute_recorder_file_tool(
            &storage,
            &file_call(
                RECORDER_DELETE_FILE_TOOL,
                serde_json::json!({"filename": "notes.txt"}),
            ),
            true,
        );
        assert_eq!(deleted, "deleted.");
        // Missing files fail honestly, never empty-ok.
        let missing = execute_recorder_file_tool(
            &storage,
            &file_call(
                RECORDER_READ_FILE_TOOL,
                serde_json::json!({"filename": "gone.txt"}),
            ),
            false,
        );
        assert!(missing.contains("cannot read that file"));
    }

    #[test]
    fn flow_overview_lists_numbers_without_payloads() {
        let steps = vec![
            loop_step(HumanStepKind::Navigate, 1),
            loop_step(HumanStepKind::Ai, 2),
        ];
        let overview = flow_overview(&steps, 2);
        assert!(overview.contains("[done] 1."));
        assert!(overview.contains("[current] 2."));
    }

    #[test]
    fn auto_hints_normalize_to_no_preference() {
        assert_eq!(normalize_provider_hint(None), None);
        assert_eq!(normalize_provider_hint(Some("".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("   ".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("auto".to_string())), None);
        assert_eq!(normalize_provider_hint(Some("Auto".to_string())), None);
        assert_eq!(
            normalize_provider_hint(Some(" openai ".to_string())).as_deref(),
            Some("openai")
        );
        assert_eq!(
            normalize_provider_hint(Some("gpt-4o-mini".to_string())).as_deref(),
            Some("gpt-4o-mini")
        );
    }

    #[test]
    fn alternate_target_prefers_the_untried_form() {
        use super::super::recording::HumanStep;
        use super::super::recording::HumanStepKind;
        use crate::automation::model::Locator;
        let mut step = HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::Click,
            label: None,
            selector: Some("button.drifting".to_string()),
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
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
            locator: Some(Locator::Role {
                role: "button".to_string(),
                name: Some("Go".to_string()),
            }),
        };
        // Primary is semantic → alternate is the recorded CSS.
        assert!(matches!(
            target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Role { .. }
            })
        ));
        assert!(matches!(
            alternate_target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Css { .. }
            })
        ));
        // CSS-only step → no alternate (nothing untried).
        step.locator = None;
        assert!(matches!(
            target_for(&step),
            Some(ElementTarget::Locator {
                locator: Locator::Css { .. }
            })
        ));
        assert!(alternate_target_for(&step).is_none());
    }

    #[test]
    fn custom_element_tag_is_the_stable_locator() {
        use super::super::recording::HumanStep;
        use super::super::recording::HumanStepKind;
        use crate::automation::model::Locator;
        // Reddit's recorded path rotates utility classes; the custom tag is
        // stable and fill descends into its shadow tree.
        let step = HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::Fill,
            label: None,
            selector: Some("nav > reddit-search-large.translate-x-0".to_string()),
            tag: Some("reddit-search-large".to_string()),
            role: None,
            name: None,
            text: None,
            value: Some("automation".to_string()),
            url: None,
            page_url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
            locator: None,
        };
        assert!(matches!(
            super::target_for(&step),
            Some(super::ElementTarget::Locator {
                locator: Locator::Css { selector }
            }) if selector == "reddit-search-large"
        ));
    }

    #[test]
    fn fix_budget_defaults_and_zero_disables() {
        use super::super::recording::HumanRecording;
        let mut r = HumanRecording::new("t", "p");
        assert_eq!(effective_ai_fix_budget(&r), DEFAULT_AI_FIX_BUDGET);
        r.ai_fix_budget = Some(0);
        assert_eq!(effective_ai_fix_budget(&r), 0);
        r.ai_fix_budget = Some(3);
        assert_eq!(effective_ai_fix_budget(&r), 3);
    }

    #[test]
    fn missing_target_detection_scopes_repair() {
        assert!(is_missing_target_error("ELEMENT_NOT_FOUND", "x"));
        assert!(is_missing_target_error("ELEMENT_STALE", "x"));
        assert!(is_missing_target_error(
            "OTHER",
            "step has no target element"
        ));
        assert!(!is_missing_target_error(
            "SESSION_CLOSED",
            "session is gone"
        ));
        assert!(!is_missing_target_error(
            "INVALID_ARGUMENT",
            "navigate step has no url"
        ));
    }

    #[test]
    fn resilience_defaults_to_automatic() {
        use super::super::recording::{HumanStep, HumanStepKind};
        let step = HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::Click,
            label: None,
            selector: Some("#a".into()),
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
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
        let eff = StepResilience::effective(&step);
        assert_eq!(eff.on_stuck, OnStuck::Auto);
        assert!(!eff.skip_if_missing);
        assert_eq!(eff.settle_before_ms, 0);
    }

    #[test]
    fn old_recordings_deserialize_without_resilience() {
        // Recordings saved before resilience existed must load unchanged.
        let raw = r##"{"schemaVersion":2,"recordingId":"hrec_1","name":"t","profileId":"p","status":"completed","createdAtMs":0,"updatedAtMs":0,"durationMs":0,"steps":[{"seq":1,"kind":"click","selector":"#a","meta":{}}]}"##;
        let r: super::super::recording::HumanRecording = serde_json::from_str(raw).unwrap();
        assert!(r.steps[0].resilience.is_none());
        assert!(r.ai_fix_budget.is_none());
        assert_eq!(effective_ai_fix_budget(&r), DEFAULT_AI_FIX_BUDGET);
    }

    #[test]
    fn ai_output_json_object_splits_by_key() {
        let mut vars = HashMap::new();
        distribute_ai_output(
            "username, password",
            r#"{"username":"ann","password":"s3cret"}"#,
            &mut vars,
        );
        assert_eq!(vars.get("username").map(String::as_str), Some("ann"));
        assert_eq!(vars.get("password").map(String::as_str), Some("s3cret"));
    }

    #[test]
    fn script_multi_output_distributes_a_json_map() {
        let mut vars = HashMap::new();
        distribute_script_output(
            "username,password,path",
            r#"{"username":"ann","password":"s3cret","path":"accounts/a.json"}"#,
            &mut vars,
        )
        .unwrap();
        assert_eq!(vars.get("username").map(String::as_str), Some("ann"));
        assert_eq!(vars.get("password").map(String::as_str), Some("s3cret"));
        assert_eq!(
            vars.get("path").map(String::as_str),
            Some("accounts/a.json")
        );
    }

    #[test]
    fn script_multi_output_requires_an_object() {
        let mut vars = HashMap::new();
        assert!(distribute_script_output("a,b", "csv,values", &mut vars).is_err());
    }

    #[test]
    fn ai_output_csv_splits_by_position() {
        let mut vars = HashMap::new();
        distribute_ai_output("first, second", "a,b", &mut vars);
        assert_eq!(vars.get("first").map(String::as_str), Some("a"));
        assert_eq!(vars.get("second").map(String::as_str), Some("b"));
    }

    #[test]
    fn ai_output_single_value_unwraps_single_key_object() {
        let mut vars = HashMap::new();
        distribute_ai_output("answer", r#"{"answer":"42"}"#, &mut vars);
        assert_eq!(vars.get("answer").map(String::as_str), Some("42"));
    }

    #[test]
    fn ai_output_plain_text_fills_single_name() {
        let mut vars = HashMap::new();
        distribute_ai_output("summary", "hello world", &mut vars);
        assert_eq!(vars.get("summary").map(String::as_str), Some("hello world"));
    }

    #[test]
    fn ai_json_output_normalizes_fences_prose_and_trailing_text() {
        let raw = "Here is the batch:\n```json\n[{\"name\": \"Acme\"}]\n```\nNote: verified.";
        assert_eq!(normalize_ai_json_text(raw).unwrap(), r#"[{"name":"Acme"}]"#);
        let raw = "Batch follows [1, 2] -- trailing explanation";
        assert_eq!(normalize_ai_json_text(raw).unwrap(), "[1,2]");
    }

    #[test]
    fn ai_json_output_rejects_ambiguous_multiple_values_and_plain_text() {
        assert!(normalize_ai_json_text("[1]\n[2]").is_err());
        assert!(normalize_ai_json_text("no structured data here").is_err());
    }

    #[test]
    fn ai_json_shape_unwraps_common_array_wrappers_and_rejects_ambiguity() {
        let wrapped = r#"{"candidates":[{"name":"Acme"},{"name":"Beta"}],"note":"ok"}"#;
        assert_eq!(
            normalize_ai_json_for_shape(wrapped, JsonOutputShape::Array, "").unwrap(),
            r#"[{"name":"Acme"},{"name":"Beta"}]"#
        );
        let generic = r#"{"anything":[1,2,3]}"#;
        assert_eq!(
            normalize_ai_json_for_shape(generic, JsonOutputShape::Array, "").unwrap(),
            "[1,2,3]"
        );
        assert!(
            normalize_ai_json_for_shape(r#"{"a":[1],"b":[2]}"#, JsonOutputShape::Array, "")
                .is_err()
        );
        assert!(normalize_ai_json_for_shape(r#"{"a":1}"#, JsonOutputShape::Array, "").is_err());
        assert!(normalize_ai_json_for_shape("[1]", JsonOutputShape::Object, "").is_err());
    }

    #[test]
    fn ai_json_shape_unwraps_variable_keys_stringified_and_nested_json() {
        let wrapped = r#"{"discovery_batch_2":[{"name":"Acme"}]}"#;
        assert_eq!(
            normalize_ai_json_for_shape(wrapped, JsonOutputShape::Array, "discovery_batch_2")
                .unwrap(),
            r#"[{"name":"Acme"}]"#
        );
        let stringified = r#"{"discovery_batch_2":"[{\"name\":\"Acme\"}]"}"#;
        assert_eq!(
            normalize_ai_json_for_shape(stringified, JsonOutputShape::Array, "discovery_batch_2")
                .unwrap(),
            r#"[{"name":"Acme"}]"#
        );
        let nested = r#"{"discovery_batch_2":{"candidates":"[{\"name\":\"Acme\"}]"}}"#;
        assert_eq!(
            normalize_ai_json_for_shape(nested, JsonOutputShape::Array, "discovery_batch_2")
                .unwrap(),
            r#"[{"name":"Acme"}]"#
        );
        let object_wrapper = r#"{"meta":{"rows":"[{\"name\":\"Acme\"}]"}}"#;
        assert_eq!(
            normalize_ai_json_for_shape(object_wrapper, JsonOutputShape::Object, "meta").unwrap(),
            r#"{"rows":"[{\"name\":\"Acme\"}]"}"#
        );
        let nested_object = r#"{"meta":"{\"rows\":[1]}"}"#;
        assert_eq!(
            normalize_ai_json_for_shape(nested_object, JsonOutputShape::Object, "meta").unwrap(),
            r#"{"rows":[1]}"#
        );
    }

    #[test]
    fn parse_json_contracts_detect_array_iteration_through_aliases() {
        use super::super::recording::HumanStepKind;
        let mut step = user_step(HumanStepKind::Ai);
        step.variable = Some("rows".to_string());
        let mut script = user_step(HumanStepKind::Script);
        script.variable = Some("rows".to_string());
        script.script = Some(crate::human::script::ScriptSpec {
            source:
                "let batch = parse_json(rows); let out = []; for r in batch { out.push(r); } out"
                    .to_string(),
            version: crate::human::script::SCRIPT_PRIMITIVES_VERSION,
            verified_output_hash: None,
            batch: None,
        });
        let contracts = parse_json_contracts(&[step, script]);
        assert_eq!(contracts.get("rows"), Some(&JsonOutputShape::Array));
        assert!(prompt_requests_json_array(
            "Return the candidates as a JSON array of objects."
        ));
        assert_eq!(
            ai_json_output_shape(
                &user_step(HumanStepKind::Ai),
                "rows",
                "Return a JSON array string.",
                &HashMap::new()
            ),
            JsonOutputShape::Array
        );
        let contract = recorder_answer_shape(
            "discovery_batch_2",
            Some("Return ONLY a valid JSON array value."),
        );
        assert!(contract.contains("variable `discovery_batch_2`"));
        assert!(contract.contains("do not wrap it in an object"));
        assert!(!contract.contains("{\"var1\""));
    }

    #[test]
    fn snapshot_excerpt_skips_empty_and_caps_length() {
        let data = serde_json::json!({
            "elements": [
                {"tag": "", "role": "", "name": "", "text": ""},
                {"tag": "button", "role": "button", "name": "Buy now", "text": "Buy now"},
            ]
        });
        let out = format_snapshot_excerpt(&data, 10_000);
        assert_eq!(out.lines().count(), 1);
        assert!(out.contains("Buy now"));
        let capped = format_snapshot_excerpt(&data, 10);
        assert!(capped.len() <= 10);
    }

    #[test]
    fn tab_resolution_prefers_registered_name() {
        let names = [("tab2".to_string(), "p2".to_string())]
            .into_iter()
            .collect();
        let got = resolve_tab_page(&names, &meta(&[]), "tab2", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_registered_name_wins_over_substring() {
        // "tab1" substring-matches p1 (page id p1), but the registry must win for tab2.
        let names = [("tab1".to_string(), "p3".to_string())]
            .into_iter()
            .collect();
        let got = resolve_tab_page(&names, &meta(&[]), "tab1", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p3"));
    }

    #[test]
    fn tab_resolution_falls_back_to_target_url() {
        let names = HashMap::new();
        let got = resolve_tab_page(
            &names,
            &meta(&[("targetUrl", "https://mail.example.com/inbox?id=99")]),
            "Inbox",
            &HashMap::new(),
            &pages(),
        );
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_query_ignoring_url_match() {
        let names = HashMap::new();
        // targetUrl has a query, page url differs only by query — still matches.
        let got = resolve_tab_page(
            &names,
            &meta(&[("targetUrl", "https://shop.example.com/items/abc123?v=1")]),
            "Product",
            &HashMap::new(),
            &pages(),
        );
        assert_eq!(got.as_deref(), Some("p3"));
    }

    #[test]
    fn tab_resolution_substring_fallback() {
        let names = HashMap::new();
        let got = resolve_tab_page(&names, &meta(&[]), "inbox", &HashMap::new(), &pages());
        assert_eq!(got.as_deref(), Some("p2"));
    }

    #[test]
    fn tab_resolution_never_returns_arbitrary_page() {
        let names = HashMap::new();
        let got = resolve_tab_page(&names, &meta(&[]), "nowhere", &HashMap::new(), &pages());
        assert_eq!(got, None);
    }

    #[test]
    fn tab_resolution_drops_registered_but_closed_page() {
        let names = [("tab2".to_string(), "p9".to_string())]
            .into_iter()
            .collect();
        // p9 was registered but no longer exists → falls to substring "tab2" → None.
        let got = resolve_tab_page(&names, &meta(&[]), "tab2", &HashMap::new(), &pages());
        assert_eq!(got, None);
    }

    fn user_step(
        kind: super::super::recording::HumanStepKind,
    ) -> super::super::recording::HumanStep {
        use super::super::recording::HumanStep;
        HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind,
            label: None,
            selector: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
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
            locator: None,
        }
    }

    #[test]
    fn step_description_prefers_the_users_label() {
        use super::super::recording::HumanStepKind;
        let mut step = user_step(HumanStepKind::Click);
        step.label = Some("Log into Nairaland".to_string());
        assert_eq!(describe_step_for_user(&step), "Log into Nairaland");
    }

    #[test]
    fn loop_descriptions_name_the_mode_plainly() {
        let mut rows = user_step(HumanStepKind::Loop);
        rows.meta.insert("loopMode".to_string(), "rows".to_string());
        rows.meta
            .insert("filePath".to_string(), "C:\\data\\leads.csv".to_string());
        assert_eq!(
            describe_loop_for_user(&rows),
            "Repeating for each row in leads.csv"
        );
        let mut count = user_step(HumanStepKind::Loop);
        count.meta.insert("times".to_string(), "5".to_string());
        assert_eq!(describe_loop_for_user(&count), "Repeating 5 times");
        assert_eq!(
            describe_loop_for_user(&user_step(HumanStepKind::Loop)),
            "Starting a repeat block"
        );
    }

    #[test]
    fn step_descriptions_name_the_action_without_jargon() {
        use super::super::recording::HumanStepKind;
        let mut nav = user_step(HumanStepKind::Navigate);
        nav.url = Some("https://www.nairaland.com".to_string());
        assert_eq!(
            describe_step_for_user(&nav),
            "Opening https://www.nairaland.com"
        );
        let mut click = user_step(HumanStepKind::Click);
        click.name = Some("Login".to_string());
        assert_eq!(describe_step_for_user(&click), "Clicking “Login”");
        let mut extract = user_step(HumanStepKind::Extract);
        extract.variable = Some("output".to_string());
        assert_eq!(
            describe_step_for_user(&extract),
            "Reading page content into “output”"
        );
        assert_eq!(
            describe_step_for_user(&user_step(HumanStepKind::Ai)),
            "AI is deciding what to do"
        );
        // No internal kind names or selectors leak into the log.
        assert_eq!(
            describe_step_for_user(&user_step(HumanStepKind::Scroll)),
            "Scrolling the page"
        );
    }

    #[test]
    fn budget_extension_needs_sustained_variety() {
        assert!(!should_extend_budget(9, 0));
        assert!(should_extend_budget(10, 0));
        assert!(should_extend_budget(25, 15));
        assert!(!should_extend_budget(24, 15));
        // Saturating arithmetic never panics on odd inputs.
        assert!(!should_extend_budget(5, 100));
    }

    #[test]
    fn progress_ledger_counts_tools_and_names_pages() {
        let history = vec![
            (
                "navigate".to_string(),
                "done. | https://a.test/1".to_string(),
            ),
            (
                "navigate".to_string(),
                "done. | https://a.test/2".to_string(),
            ),
            (
                "navigate".to_string(),
                "done. | https://a.test/1".to_string(),
            ),
            ("evaluate".to_string(), "[{\"t\": 1}]".to_string()),
        ];
        let ledger = build_progress_ledger(&history);
        assert!(ledger.contains("4 tool calls"), "{ledger}");
        assert!(ledger.contains("navigate×3"), "{ledger}");
        assert!(ledger.contains("https://a.test/1"), "{ledger}");
        assert!(ledger.contains("https://a.test/2"), "{ledger}");
        assert!(ledger.contains("Pages opened (2)"), "{ledger}");
        // Empty history still renders.
        assert!(build_progress_ledger(&[]).contains("0 tool calls"));
    }

    #[test]
    fn compaction_keeps_head_and_aligned_tail() {
        use crate::agent::provider::ChatMessage;
        let mut messages = vec![ChatMessage::user("go")];
        for i in 0..40 {
            messages.push(ChatMessage::assistant_with_tool_calls("", vec![]));
            messages.push(ChatMessage::tool_result(format!("c{i}"), "evaluate", "[1]"));
        }
        // 81 messages: compacts, tail never starts on an orphaned result.
        let (compact, start) = compaction_window(&messages, 20);
        assert!(compact);
        assert!(start >= 1 && start <= messages.len());
        assert_ne!(
            messages[start].role,
            crate::agent::provider::ChatRole::ToolResult
        );
        // Small runs pass through untouched.
        let small = vec![ChatMessage::user("go")];
        assert_eq!(compaction_window(&small, 20), (false, 0));
    }

    #[test]
    fn stuck_streak_counts_consecutive_dead_redirects() {
        assert_eq!(streak_after(false, false, 0), 0);
        assert_eq!(streak_after(true, false, 0), 1);
        assert_eq!(streak_after(true, false, 2), 3);
        // Any genuinely new call resets, even mid-streak.
        assert_eq!(streak_after(false, true, 2), 0);
        assert_eq!(streak_after(true, true, 2), 0);
        assert!(streak_after(true, false, 2) >= STUCK_STREAK_LIMIT);
    }

    #[test]
    fn own_output_tokens_are_stripped_from_ai_prompts() {
        // test7's exact poison: own future answer used as a sheet id.
        assert_eq!(
            strip_own_output_tokens("scrape the top 10 to my Google sheet {{output}}", "output"),
            "scrape the top 10 to my Google sheet "
        );
        assert_eq!(
            strip_own_output_tokens("do it {{ output }} now", "output"),
            "do it  now"
        );
        // Inputs, other vars, and format examples survive.
        assert_eq!(
            strip_own_output_tokens("write to {{sheetId}} as {{output}}", "output"),
            "write to {{sheetId}} as "
        );
        assert_eq!(
            strip_own_output_tokens("return {{\"a\": 1}}", "a"),
            "return {{\"a\": 1}}"
        );
        assert_eq!(strip_own_output_tokens("plain task", ""), "plain task");
    }

    #[test]
    fn undeclared_ai_answers_split_into_saved_values() {
        let mut vars = HashMap::new();
        distribute_ai_output(
            "",
            "{\"username\": \"u1\", \"password\": \"p9\"}",
            &mut vars,
        );
        assert_eq!(vars.get("username").map(String::as_str), Some("u1"));
        assert_eq!(vars.get("password").map(String::as_str), Some("p9"));
        assert!(!vars.contains_key("output"));
        // Non-object answers still land in `output`.
        let mut vars = HashMap::new();
        distribute_ai_output("", "just a summary", &mut vars);
        assert_eq!(
            vars.get("output").map(String::as_str),
            Some("just a summary")
        );
        // Declared names keep exact legacy behavior.
        let mut vars = HashMap::new();
        distribute_ai_output("output", "{\"a\": 1, \"b\": 2}", &mut vars);
        assert_eq!(
            vars.get("output").map(String::as_str),
            Some("{\"a\": 1, \"b\": 2}")
        );
    }

    #[test]
    fn substitution_resolves_every_placeholder_even_when_lengths_change() {
        let vars = HashMap::from([
            ("account".to_string(), "nl_7".to_string()),
            ("email".to_string(), "a@b.co".to_string()),
            ("status".to_string(), "verified".to_string()),
            ("saved".to_string(), "credentials/account.json".to_string()),
        ]);
        let rendered = substitute_vars(
            "Account: {{account}} | Email: {{email}} | Status: {{status}} | File: {{saved}}",
            &vars,
            None,
        );
        assert_eq!(
            rendered,
            "Account: nl_7 | Email: a@b.co | Status: verified | File: credentials/account.json"
        );
        assert!(!rendered.contains("{{"));
        // Values that themselves contain braces are inserted literally, never
        // recursively expanded.
        let vars = HashMap::from([("value".to_string(), "{{account}}".to_string())]);
        assert_eq!(
            substitute_vars("x {{value}} y", &vars, None),
            "x {{account}} y"
        );
        // Spaces inside the braces still resolve, and a missing name leaves the
        // exact token untouched.
        let vars = HashMap::from([("name".to_string(), "Ann".to_string())]);
        assert_eq!(
            substitute_vars("{{ name }} / {{missing}}", &vars, None),
            "Ann / {{missing}}"
        );
    }

    #[test]
    fn lossy_substitution_keeps_the_readable_alert_around_a_missing_value() {
        let vars = HashMap::from([("event_text".to_string(), "New topic".to_string())]);
        assert_eq!(
            substitute_vars_lossy("New item: {{event_text}} {{uncaptured}}", &vars, None),
            "New item: New topic "
        );
    }

    #[test]
    fn unresolved_placeholders_name_the_missing_values() {
        let vars = HashMap::new();
        // The circular trap: own future answer used as an input.
        assert_eq!(
            find_unresolved_placeholders("save to my Google sheet {{output}}", &vars),
            vec!["output".to_string()]
        );
        // Quoted placeholders are format examples, not inputs.
        assert!(find_unresolved_placeholders("answer with {{\"output\"}}", &vars).is_empty());
        // Literal JSON objects share the braces but are content, not refs.
        assert!(
            find_unresolved_placeholders("return {{\"output\": \"the title\"}}", &vars).is_empty()
        );
        // Saved values resolve; clipboard is exempt; repeats dedup.
        let mut vars = HashMap::new();
        vars.insert("sheet".to_string(), "abc".to_string());
        assert!(find_unresolved_placeholders(
            "write to {{sheet}} and {{clipboard}} twice {{sheet}}",
            &vars
        )
        .is_empty());
        // Multi-name tokens resolve per name.
        vars.insert("user".to_string(), "u".to_string());
        assert_eq!(
            find_unresolved_placeholders("log in as {{user, missing}}", &vars),
            vec!["missing".to_string()]
        );
    }

    #[test]
    fn placeholder_suggestions_name_the_near_miss() {
        let mut vars = HashMap::new();
        vars.insert("verification_link".to_string(), "https://…".to_string());
        vars.insert("email".to_string(), "a@b.c".to_string());
        // The live typo: {{link}} vs saved verification_link.
        assert_eq!(
            suggest_placeholder("link", &vars).as_deref(),
            Some("verification_link")
        );
        // Case-only difference suggests the canonical spelling.
        assert_eq!(
            suggest_placeholder("Email", &vars).as_deref(),
            Some("email")
        );
        // Nothing resembling it: no suggestion (never guess wildly).
        assert_eq!(suggest_placeholder("spreadsheet", &vars), None);
        assert_eq!(suggest_placeholder("x", &vars), None);
        assert_eq!(suggest_placeholder("", &vars), None);
    }

    #[test]
    fn history_hints_separate_targets_but_catch_repeats() {
        let nav_a = serde_json::json!({"url": "https://site.test/topic-1"});
        let nav_b = serde_json::json!({"url": "https://site.test/topic-2"});
        assert_eq!(history_arg_hint(&nav_a), "https://site.test/topic-1");
        assert_ne!(history_arg_hint(&nav_a), history_arg_hint(&nav_b));
        // Same target twice: still equal, so the guard still catches it.
        assert_eq!(history_arg_hint(&nav_a), history_arg_hint(&nav_a));
        // Nested target objects render deterministically too.
        let nested = serde_json::json!({"target": {"ref": "el_7"}});
        assert_eq!(history_arg_hint(&nested), "{\"ref\":\"el_7\"}");
        assert_eq!(
            history_arg_hint(&serde_json::json!({"ref": "el_7"})),
            "el_7"
        );
        assert_eq!(history_arg_hint(&serde_json::json!({})), "");
    }

    #[test]
    fn service_write_lines_name_the_action_and_receipt() {
        let args = serde_json::json!({"tool_slug": "GOOGLESHEETS_UPDATE_VALUES"});
        let line = describe_service_write_for_user(
            &args,
            "done: {\"spreadsheetId\": \"abc\", \"updatedCells\": 10}",
        );
        assert!(line.contains("GOOGLESHEETS_UPDATE_VALUES"), "{line}");
        assert!(line.contains("updatedCells"), "{line}");
        // A vacuous write reads as suspicious, not confirmed.
        let empty = describe_service_write_for_user(&args, "done: {\"updatedCells\": 0}");
        assert!(empty.contains("\"updatedCells\": 0"), "{empty}");
        // Missing slug still renders.
        let no_slug = describe_service_write_for_user(&serde_json::json!({}), "action failed: 402");
        assert!(no_slug.contains("Saving via service"), "{no_slug}");
    }

    #[test]
    fn tool_call_blobs_are_not_answers() {
        assert!(is_tool_call_blob(
            "<dots_function_call> <invoke name=\"navigate\"> <parameter name=\"url\"> https://x </parameter> </invoke>"
        ));
        assert!(is_tool_call_blob(
            "text <invoke name=\"x\"> hi </invoke> tail"
        ));
        // Genuine values pass: JSON answers, plain text, even stray words.
        assert!(!is_tool_call_blob(
            "{\"output\": \"https://docs.google.com/x\"}"
        ));
        assert!(!is_tool_call_blob("John Doe"));
        assert!(!is_tool_call_blob("the invoke word appears here"));
        assert!(!is_tool_call_blob("<invoke without a closer"));
    }

    #[test]
    fn outcome_sniff_accepts_both_done_shapes() {
        // Browser navigate/click render "done." (period)...
        assert!(outcome_looks_ok("done."));
        // ...connector executes render "done:" (colon).
        assert!(outcome_looks_ok("done: wrote 10 rows"));
        assert!(outcome_looks_ok("loaded."));
        assert!(outcome_looks_ok("screenshot taken (1280x720)."));
        assert!(outcome_looks_ok("(none)"));
        assert!(outcome_looks_ok("[{\"a\":1}]"));
        // Failure markers never pass, whatever the tool.
        assert!(!outcome_looks_ok(
            "browser action refused: tool 'navigate' needs a string argument 'url'"
        ));
        assert!(!outcome_looks_ok(
            "browser action reported Failed (NAVIGATION_FAILED: timeout)"
        ));
        assert!(!outcome_looks_ok("action failed: 402 Insufficient Balance"));
    }

    #[test]
    fn false_success_guard_distinguishes_claims_from_negations() {
        assert!(answer_claims_service_success(
            "The report was sent to halabione1@gmail.com."
        ));
        assert!(answer_claims_service_success(
            "Email sent successfully with the PDF attached."
        ));
        assert!(answer_claims_service_success("{\"email_sent\": true}"));
        assert!(!answer_claims_service_success("{\"email_sent\": false}"));
        // Honest failure text must pass through untouched.
        assert!(!answer_claims_service_success(
            "I could not send the email because the provider rejected the attachment."
        ));
        assert!(!answer_claims_service_success(
            "The email was not sent; the attachment upload failed."
        ));
        assert!(!answer_claims_service_success("Here are the top 3 items."));
    }

    #[test]
    fn composio_file_uploadable_shapes_are_detected() {
        // Gmail's attachment is an anyOf(object, array), each branch marked
        // file_uploadable; the outer node carries no flag.
        assert!(schema_is_file_uploadable(&serde_json::json!({
            "anyOf": [
                {"type": "object", "file_uploadable": true},
                {"type": "array", "items": {"type": "object", "file_uploadable": true}}
            ]
        })));
        assert!(schema_is_file_uploadable(&serde_json::json!({
            "type": "array",
            "items": {"type": "object", "file_uploadable": true}
        })));
        assert!(!schema_is_file_uploadable(
            &serde_json::json!({"type": "string"})
        ));
    }

    #[test]
    fn ai_call_descriptions_name_the_work_plainly() {
        assert_eq!(
            describe_ai_call_for_user("browser", "snapshot", true),
            "Looking at the page"
        );
        assert_eq!(
            describe_ai_call_for_user("browser", "evaluate", true),
            "Reading data from the page"
        );
        assert_eq!(
            describe_ai_call_for_user("connector", "composio_execute", true),
            "Saving to a connected service"
        );
        // Failures stay visible so a struggling run reads as struggling.
        assert_eq!(
            describe_ai_call_for_user("browser", "evaluate", false),
            "Reading data from the page — didn't work, trying something else"
        );
    }

    #[test]
    fn progress_snippet_collapses_to_one_capped_line() {
        assert_eq!(progress_snippet("  hello\n  world  ", 50), "hello world");
        let long = "x".repeat(200);
        let got = progress_snippet(&long, 20);
        assert_eq!(got.chars().count(), 21);
        assert!(got.ends_with('\u{2026}'));
    }

    #[test]
    fn challenge_detection_names_cloudflare_and_captchas() {
        let frames = |srcs: &[&str]| srcs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Cloudflare challenge page shapes (observed live on nairaland).
        assert_eq!(
            detect_challenge_page(
                "https://nairaland.com/",
                "Just a moment...",
                "Verifying you are human by Cloudflare",
                &frames(&["https://challenges.cloudflare.com/turnstile/v0/api.js"])
            ),
            Some(ChallengeKind::Cloudflare)
        );
        assert_eq!(
            detect_challenge_page(
                "https://example.com/cdn-cgi/challenge-platform/h/g",
                "Attention Required",
                "Cloudflare",
                &[]
            ),
            Some(ChallengeKind::Cloudflare)
        );
        // Generic captcha markers.
        assert_eq!(
            detect_challenge_page(
                "https://example.com/login",
                "Login",
                "Please verify you are human to continue",
                &[]
            ),
            Some(ChallengeKind::Captcha)
        );
        // A quiet reCAPTCHA widget on an ordinary page is NOT a block (the
        // login-form false positive): frames alone never fire.
        assert_eq!(
            detect_challenge_page(
                "https://example.com/",
                "Example",
                "content",
                &frames(&["https://www.google.com/recaptcha/api.js"])
            ),
            None
        );
        // Real pages are never challenges — a wrong positive here would
        // stall every run behind a phantom wait.
        assert_eq!(
            detect_challenge_page("https://nairaland.com/", "Nairaland Forum", "Welcome", &[]),
            None
        );
        assert_eq!(detect_challenge_page("", "", "", &[]), None);
    }

    #[test]
    fn frame_steps_keep_their_iframe_wrapper() {
        use super::super::recording::{HumanStep, HumanStepKind};
        use crate::automation::model::{ElementTarget, Locator};
        let mut step = HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::Click,
            label: None,
            selector: Some("textarea".to_string()),
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: Some("iframe.mail-view".to_string()),
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        };
        match super::target_for(&step) {
            Some(ElementTarget::Frame { frame, locator }) => {
                assert_eq!(
                    frame,
                    Locator::Css {
                        selector: "iframe.mail-view".to_string()
                    }
                );
                assert_eq!(
                    locator,
                    Locator::Css {
                        selector: "textarea".to_string()
                    }
                );
            }
            other => panic!("frame step must produce a Frame target, got {other:?}"),
        }
        // The alternate form keeps the wrapper too — dropping it would
        // resolve against the top document and silently click elsewhere.
        // (Primary is the semantic Role locator, so the alternate is CSS.)
        step.locator = Some(Locator::Role {
            role: "textbox".to_string(),
            name: None,
        });
        match super::alternate_target_for(&step) {
            Some(ElementTarget::Frame { frame, locator }) => {
                assert_eq!(
                    frame,
                    Locator::Css {
                        selector: "iframe.mail-view".to_string()
                    }
                );
                assert_eq!(
                    locator,
                    Locator::Css {
                        selector: "textarea".to_string()
                    }
                );
            }
            other => panic!("alternate must keep the Frame wrapper, got {other:?}"),
        }
        // No frame recorded — plain locator, exactly as before.
        step.frame_selector = None;
        assert!(matches!(
            super::target_for(&step),
            Some(ElementTarget::Locator { .. })
        ));
    }

    #[test]
    fn default_run_options_are_silent_and_unstoppable() {
        use std::sync::atomic::AtomicBool;
        let options = PlaybackRunOptions::default();
        assert!(!options.cancelled());
        // A sink attached to an option set without a run id never fires —
        // unit tests and headless callers stay silent by construction.
        let calls = std::sync::Arc::new(std::sync::Mutex::new(0usize));
        let counting = PlaybackRunOptions {
            run_id: String::new(),
            cancel: std::sync::Arc::new(AtomicBool::new(false)),
            progress: Some(std::sync::Arc::new(move |_| {
                *calls.lock().expect("count") += 1;
            })),
            human_wait_secs: 0,
            alert_sink: None,
            authority: None,
        };
        counting.emit("step", "hi".to_string(), None, None, None, None);
        assert!(!counting.cancelled());
    }

    #[test]
    fn run_options_emit_to_the_sink_and_see_the_flag() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::{Arc, Mutex};
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen);
        let options = PlaybackRunOptions {
            run_id: "run_1".to_string(),
            cancel: Arc::new(AtomicBool::new(false)),
            progress: Some(Arc::new(move |event: PlaybackProgress| {
                seen_clone
                    .lock()
                    .expect("events")
                    .push(format!("{}:{}", event.run_id, event.event));
            })),
            human_wait_secs: 0,
            alert_sink: None,
            authority: None,
        };
        assert!(!options.cancelled());
        options.emit("started", "go".to_string(), None, None, Some(2), None);
        options.cancel.store(true, Ordering::SeqCst);
        assert!(options.cancelled());
        let events = seen.lock().expect("events");
        assert_eq!(events.as_slice(), ["run_1:started"]);
    }
}
