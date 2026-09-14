//! Human playback — interprets a `HumanRecording` through the same
//! `AutomationManager` seam as agent replay. Variables (`{{Name}}`) are live
//! extracts; conditions are polled waits (not a workflow engine).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calamine::Reader;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{AutomationOperation, ElementTarget, Locator, WaitForSelectorState};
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
    ConditionOperator, ConditionSource, HumanRecording, HumanStep, HumanStepKind, OnStuck,
    StepResilience, DEFAULT_AI_FIX_BUDGET,
};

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
    pub variables: HashMap<String, String>,
    /// Interventions applied during this replay (AI repairs + optional skips).
    pub ai_fixes: Vec<AiFixRecord>,
    /// How many times the run restarted from step 1 (top-level restart
    /// steps and If then-do restarts). Surfaced so a restart-heavy run is
    /// visible instead of looking like a single clean pass.
    pub restarts: usize,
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
pub(crate) const RECORDER_EXECUTE_TOOL: &str = "composio_execute";
/// Model turns per AI step. A login-class flow needs ~6 dependent calls
/// (see → click → see → fill → fill → submit → confirm → answer), and a
/// cautious model spends one call per turn — 4 turns only succeeded when the
/// model batched nearly perfectly (observed live: ~1 run in 20). 8 turns
/// give headroom; success exits early so typical cost is unchanged, and the
/// stall guard still stops a chatty model promptly.
const RECORDER_CONNECTOR_ROUNDS: usize = 8;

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
            description: "List external services and actions available through Keres integrations (Slack, email, CRM, …). Read-only discovery: use it to find the right action before calling composio_execute.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "toolkit": {"type": "string", "description": "Optional service filter, e.g. 'slack' or 'gmail'"},
                    "limit": {"type": "integer", "description": "Max actions to list (1-50, default 50 — use the max before concluding an action is missing)"}
                }
            }),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_EXECUTE_TOOL.to_string(),
            description: "Perform ONE action in an external service through Keres integrations (e.g. send a Slack message). The replay was started by the user, so this step's actions are user-authorized.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "tool_slug": {"type": "string", "description": "Action slug from composio_list_tools, e.g. 'SLACK_SEND_MESSAGE'"},
                    "arguments": {"type": "object", "description": "Action inputs as a JSON object"},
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
pub(crate) fn execute_recorder_connector_tool(
    composio: Option<&ComposioManager>,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
) -> String {
    let Some(manager) = composio else {
        return "connector tools are not available: no integration key is saved.".to_string();
    };
    if call.name == RECORDER_LIST_TOOLS_TOOL {
        let toolkit = call
            .arguments
            .get("toolkit")
            .and_then(|value| value.as_str())
            .filter(|value| !value.trim().is_empty());
        // Default to the full page (50): a truncated first page is what made
        // the model conclude "no send action exists" when GMAIL_SEND_EMAIL
        // sat below the cut. The model can still narrow with toolkit/limit.
        let limit = call
            .arguments
            .get("limit")
            .and_then(|value| value.as_u64())
            .map(|value| value.clamp(1, 50) as usize)
            .unwrap_or(50);
        return match manager.list_tools(toolkit, limit) {
            Ok(tools) => recorder_tool_list_preview(&tools),
            Err(error) => format!("action lookup failed: {error}"),
        };
    }
    if call.name == RECORDER_EXECUTE_TOOL {
        let obj = match call.arguments.as_object() {
            Some(obj) => obj,
            None => return "tool arguments must be a JSON object.".to_string(),
        };
        let request = crate::integrations::composio::ExecuteRequest {
            tool_slug: obj
                .get("tool_slug")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
            arguments: obj
                .get("arguments")
                .cloned()
                .unwrap_or(serde_json::Value::Object(Default::default())),
            connected_account_id: obj
                .get("connected_account_id")
                .and_then(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string),
        };
        if let Err(error) = request.validate() {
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
        return match manager.execute(&request) {
            Ok(result) if result.successful => {
                format!("done: {}", ComposioManager::preview_result(&result))
            }
            Ok(result) => format!(
                "the service reported a failure: {}",
                with_reconnect_hint(&result.error.unwrap_or_else(|| "unknown error".to_string()))
            ),
            Err(error) => format!("action failed: {}", with_reconnect_hint(&error.to_string())),
        };
    }
    format!(
        "unknown connector action '{}': only composio_list_tools and composio_execute exist.",
        call.name
    )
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
                } else if tool.name == "click" || tool.name == "fill" || tool.name == "press_key"
                {
                    format!(
                        "{} Pass {{\"target\": {{\"ref\": \"el_..\"}}}} — the snapshot's [el_..] id WITHOUT brackets. (acts on the replay's current page only)",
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

/// Captures a COMPLETED browser call for step materialization — always a
/// marker, so completeness is provable. Element actions resolve their ref to
/// the stable locator now (later the ref is dead); unresolved ones stay
/// markers with `succeeded: false` and block conversion. Observers
/// (snapshot) are markers the converter skips.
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
        "navigate" | "scroll" | "snapshot" => marker(true),
        "click" | "fill" | "press_key" => {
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
pub(crate) struct MaterializedStep {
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
/// lose; multi-value answers stay AI-driven). Anything else returns empty
/// and the run stays AI-driven rather than replaying half a flow.
/// Pure, unit-tested.
pub(crate) fn materialization_gate(
    goto_seq: Option<u32>,
    record_kinds: &[String],
    actions: &[RecorderAction],
    output_vars: &str,
    answer: &str,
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
    if !single && answered {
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
    // Emits one step unless it repeats the previous one verbatim (same kind
    // + same payload): models routinely re-issue an action (navigate again,
    // click again) across turns, and replaying the echo would look like a
    // stutter in the editor. Redundancy collapses; completeness is unaffected.
    let mut steps: Vec<MaterializedStep> = Vec::new();
    let mut complete = true;
    let mut last_signature: Option<String> = None;
    let mut emit = |step: MaterializedStep| {
        let signature = format!(
            "{}|{}|{}|{}|{}|{}",
            step.kind,
            step.url.as_deref().unwrap_or_default(),
            step.selector.as_deref().unwrap_or_default(),
            step.value.as_deref().unwrap_or_default(),
            step.key.as_deref().unwrap_or_default(),
            step.variable.as_deref().unwrap_or_default(),
        );
        if last_signature.as_deref() != Some(signature.as_str()) {
            last_signature = Some(signature);
            steps.push(step);
        }
    };
    for action in actions {
        if !action.succeeded {
            complete = false;
            continue;
        }
        match action.tool.as_str() {
            "snapshot" | "list_tabs" => {}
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
    "done.".to_string()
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
        .or_else(|| pages.iter().filter(drivable).next())?;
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
    storage.data_dir.join("ai_files")
}

/// Filenames (bounded) inside the workspace. Missing dir = empty, never an
/// error — a fresh workspace simply has nothing yet.
fn list_ai_files(dir: &std::path::Path) -> Vec<String> {
    let mut names = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| {
                entry
                    .file_name()
                    .into_string()
                    .ok()
                    .filter(|name| !name.is_empty())
            })
            .collect::<Vec<_>>(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names.truncate(50);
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
    let requested = std::path::Path::new(trimmed);
    if requested.is_absolute()
        || requested
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err("file names stay inside the workspace — no paths or '..'".to_string());
    }
    Ok(dir.join(requested))
}

pub(crate) const RECORDER_LIST_FILES_TOOL: &str = "list_saved_files";
pub(crate) const RECORDER_READ_FILE_TOOL: &str = "read_saved_file";
pub(crate) const RECORDER_WRITE_FILE_TOOL: &str = "write_saved_file";
pub(crate) const RECORDER_DELETE_FILE_TOOL: &str = "delete_saved_file";

/// Specs for the workspace file tools. Reads/writes/list always run;
/// delete obeys the step's delete toggle at dispatch. Pure, unit-tested.
pub(crate) fn recorder_file_tools() -> Vec<crate::agent::provider::ToolSpec> {
    vec![
        crate::agent::provider::ToolSpec {
            name: RECORDER_LIST_FILES_TOOL.to_string(),
            description: "List files in the AI workspace (shared with later workflow steps, which read them by name). Call this before reading — never guess file names.".to_string(),
            parameters: serde_json::json!({"type": "object", "properties": {}}),
        },
        crate::agent::provider::ToolSpec {
            name: RECORDER_READ_FILE_TOOL.to_string(),
            description: "Read a workspace file as text (bounded excerpt). Takes the file name from list_saved_files.".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {"filename": {"type": "string", "description": "Workspace file name"}},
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
pub(crate) fn execute_recorder_file_tool(
    storage: &crate::storage::StoragePaths,
    call: &crate::agent::provider::NormalizedToolCall,
    allow_destructive: bool,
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
        let path = match resolve_ai_file(&dir, &filename(call)) {
            Ok(path) => path,
            Err(hint) => return format!("cannot read that file: {hint}."),
        };
        return match std::fs::read_to_string(&path) {
            Ok(content) => {
                let chars: String = content.chars().take(MAX_READ_CHARS + 1).collect();
                if chars.chars().count() > MAX_READ_CHARS {
                    format!(
                        "{}… (cut: file is longer than {MAX_READ_CHARS} characters)",
                        chars.chars().take(MAX_READ_CHARS).collect::<String>()
                    )
                } else if chars.is_empty() {
                    "the file is empty.".to_string()
                } else {
                    chars
                }
            }
            Err(_) => "cannot read that file: no such workspace file (list first).".to_string(),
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
    const LIMIT: usize = 50;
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

/// One-line-per-step flow overview for goto directives: step numbers the
/// model can jump to. Kinds only, never selectors, values, or page data.
/// Pure, unit-tested.
fn flow_overview(steps: &[HumanStep]) -> String {
    steps
        .iter()
        .map(|step| format!("{} {:?}", step.seq, step.kind))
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
/// still runs on the next working one — the user never re-picks. Each entry
/// carries its model: the explicit model wins, else the provider's first
/// listed model, else the adapter default. Pure, unit-tested.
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
        };
    }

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
        system.push_str(" You can also see and drive the replay's current page. snapshot shows it as [el_..] refs plus tag/role/text: act with {\"target\": {\"ref\": \"el_..\"}} — the id WITHOUT the brackets. After a snapshot, act on its refs — never re-snapshot to stall. Fill EVERY field, then submit (click the submit button, or press Enter with the field's ref as target). snapshot again to confirm the result. list_tabs counts and names every open tab (use it for tab questions), switch_tab moves the current page to one. When you have the requested value(s) — or tried everything — reply with ONLY the answer text and no more tool calls. Batch independent calls in one turn (snapshot, then fills together) — turns are limited. Prefer clicking a visible control over scrolling to find it. Prefer acting over asking.");
    } else {
        system.push_str(" There is no live page in this run: answer from services and saved data only — never claim to see or click the browser.");
    }
    if has_storage {
        system.push_str(" storage_summary reports what is saved on this machine — use it for questions about local files and recordings. Saved files live in one shared workspace: list_saved_files shows them, read_saved_file reads one, write_saved_file saves results later steps can use. Deleting a file needs this step's delete permission.");
    }
    // No services configured: nothing more to say about them.
    if full_tools
        .iter()
        .any(|tool| tool.name == RECORDER_LIST_TOOLS_TOOL || tool.name == RECORDER_EXECUTE_TOOL)
    {
        system.push_str(" You can use the user's connected external services (Slack, email, CRM, … — any connected app, not just email): call composio_list_tools to discover the right action, then composio_execute to run it. The list shows REQUIRED inputs per action — pass all of them. If the action you need is not listed, list again with limit 50 before concluding it does not exist.");
        if allow_destructive {
            system.push_str(" This step permits delete-type actions.");
        } else {
            system.push_str(" This step does NOT permit delete-type actions: never call one — if the task truly needs a deletion, say so in your answer instead of attempting it.");
        }
        system.push_str(" Confirm what you did in your final answer.");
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
            " This step lives in a flow. To jump to another step instead of answering, reply with ONLY {{\"goto_step\": <number>}} using these step numbers:\n{flow}"
        ));
    }
    // Build context: every saved value travels — the user never hand-feeds
    // {{placeholders}}; the model sees all of them and picks.
    let vars_json = serde_json::to_string(&vars).unwrap_or_else(|_| "{}".to_string());
    let user = format!("Saved values (all of them — use whichever fit, no need to ask): {vars_json}\nTask: {prompt}\nIf multiple variables requested ({var_names}), return JSON like {{\"var1\":\"value1\"}}. Otherwise return just the value.");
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
                continue;
            }
        };
        let mut tools = full_tools.clone();
        // A transport/setup failure moves to the next provider; rounds
        // exhausted WITH answers is a prompt-level stall, so it stops here
        // instead of burning the next provider for the same non-answer.
        let mut errored = false;

        for round in 0..RECORDER_CONNECTOR_ROUNDS {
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
            let req = crate::agent::provider::ChatRequest {
                model: model.clone(),
                system: match &drift_note {
                    Some(note) => format!("{system}\n{note}"),
                    None => system.clone(),
                },
                messages: messages.clone(),
                tools: tools.clone(),
                max_tokens: 2000,
                temperature: Some(temperature),
                timeout_secs: Some(45),
            };
            let resp = match adapter.complete(&conn, req) {
                Ok(resp) => resp,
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
                    errored = true;
                    break;
                }
                // A goto directive jumps instead of answering (replay resolves
                // it; preview shows it as the visible output).
                let goto_seq = parse_goto_directive(&cleaned);
                return RecorderAiOutcome {
                    text: Some(cleaned),
                    records,
                    goto_seq,
                    error: None,
                    actions,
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
                let (kind, outcome) = if crate::agent::tools::is_tab_tool(&call.name) {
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
                            actions.push(RecorderAction {
                                tool: call.name.clone(),
                                arguments: call.arguments.clone(),
                                locator: None,
                                tab_url,
                                succeeded: moved
                                    || call.name == "list_tabs" && !text.starts_with("could not"),
                            });
                            current_page = next;
                            ("browser", text)
                        }
                        _ => (
                            "browser",
                            "no live page in this run — answer from services and saved data."
                                .to_string(),
                        ),
                    }
                } else if RECORDER_BROWSER_TOOLS.contains(&call.name.as_str()) {
                    match (ctx.automation, ctx.session_id) {
                        (Some(automation), Some(session_id)) => {
                            let (text, action) = execute_recorder_browser_tool(
                                automation,
                                session_id,
                                current_page.as_str(),
                                call,
                            );
                            actions.push(action);
                            ("browser", text)
                        }
                        _ => (
                            "browser",
                            "no live page in this run — answer from services and saved data."
                                .to_string(),
                        ),
                    }
                } else if call.name == RECORDER_STORAGE_TOOL {
                    match ctx.storage {
                        Some(storage) => {
                            ("data", recorder_storage_summary(storage, ctx.profile_id))
                        }
                        None => (
                            "data",
                            "saved-data lookup is not available in this run.".to_string(),
                        ),
                    }
                } else if [
                    RECORDER_LIST_FILES_TOOL,
                    RECORDER_READ_FILE_TOOL,
                    RECORDER_WRITE_FILE_TOOL,
                    RECORDER_DELETE_FILE_TOOL,
                ]
                .contains(&call.name.as_str())
                {
                    match ctx.storage {
                        Some(storage) => (
                            "files",
                            execute_recorder_file_tool(storage, call, allow_destructive),
                        ),
                        None => (
                            "files",
                            "saved files are not available in this run.".to_string(),
                        ),
                    }
                } else {
                    (
                        "connector",
                        execute_recorder_connector_tool(ctx.composio, call, allow_destructive),
                    )
                };
                let ok = outcome.starts_with("done:")
                    || outcome.starts_with("Available")
                    || outcome.starts_with("URL:")
                    || outcome.starts_with("Saved on this machine:")
                    || outcome.starts_with("saved '")
                    || outcome.starts_with("workspace files:")
                    || outcome == "deleted.";
                log::info!(
                    "human playback: AI step {step_seq} {kind} call {} → {}",
                    call.name,
                    if ok { "ok" } else { "refused/failed" }
                );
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
                messages.push(crate::agent::provider::ChatMessage::tool_result(
                    call.id.clone(),
                    call.name.clone(),
                    outcome,
                ));
            }
        }
        if !errored {
            // Rounds exhausted WITH answers but no final text: a prompt-level
            // stall, not a provider failure — honest stop, with the calls kept
            // in history so the partial work stays visible.
            log::warn!(
                "human playback: AI step {step_seq} used all connector rounds without answering"
            );
            return RecorderAiOutcome {
                text: None,
                records,
                goto_seq: None,
                error: Some(
                    "The AI used all its turns without producing an answer. Rephrase the instruction (name the exact values it should return) and replay."
                        .to_string(),
                ),
                actions,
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
    }
}

/// Repeat-block caps: deep nesting and endless while-loops stop loudly
/// instead of hanging a replay (and a runaway browser session with it).
const MAX_LOOP_NESTING: usize = 16;
const MAX_LOOP_TIMES: u64 = 1000;
const MAX_LOOP_ITERATIONS: u64 = 10_000;

/// One open repeat block. `remaining: None` = while-mode (re-checked from
/// `cond` every pass); `Some(n)` = count mode with n passes left.
#[derive(Debug, Clone)]
struct LoopFrame {
    start_idx: usize,
    end_idx: usize,
    remaining: Option<u64>,
    cond: Option<super::recording::HumanCondition>,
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

/// Enters the `Loop` at `idx`: returns the next step index. While-mode checks
/// the condition up front (false = skip the block); count-mode pushes a
/// frame. Unreadable conditions count as not-met (same as If steps) — a
/// condition that can never see its element must not spin forever.
fn loop_enter(
    steps: &[HumanStep],
    idx: usize,
    stack: &mut Vec<LoopFrame>,
    eval: &mut dyn FnMut(&super::recording::HumanCondition) -> bool,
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
    if let Some(cond) = steps[idx].condition.clone() {
        if eval(&cond) {
            stack.push(LoopFrame {
                start_idx: idx,
                end_idx,
                remaining: None,
                cond: Some(cond),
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
        });
        Ok(idx + 1)
    }
}

/// Leaves or repeats at the `EndLoop` at `idx`: returns the next step index.
/// Caps total iterations so a never-false while-loop stops loudly.
fn loop_exit(
    idx: usize,
    seq: u32,
    stack: &mut Vec<LoopFrame>,
    total: &mut u64,
    eval: &mut dyn FnMut(&super::recording::HumanCondition) -> bool,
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
    let again = match (&top.remaining, top.cond.clone()) {
        (Some(1), _) => false,
        (Some(_), _) => true,
        (None, Some(cond)) => eval(&cond),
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

/// True when the failure means "the target isn't on the page" (as opposed to
/// a broken session, bad arguments, etc.). Only these qualify for
/// skip-if-missing and AI repair — anything else fails honestly.
fn is_missing_target_error(code: &str, message: &str) -> bool {
    matches!(code, "ELEMENT_NOT_FOUND" | "ELEMENT_STALE")
        || message.contains("no target element")
        || message.contains("ELEMENT_NOT_FOUND")
        || message.contains("ELEMENT_STALE")
}

/// Split model output across the step's declared output names. Pure (no I/O)
/// so it is unit-testable: JSON objects unwrap by key, CSV splits by
/// position, anything else fills the single declared name.
fn distribute_ai_output(var_names: &str, text: &str, vars: &mut HashMap<String, String>) {
    let trimmed = text.trim();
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

    let mut out = raw.to_string();
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            // find closing }}
            if let Some(rel) = out[i + 2..].find("}}") {
                let inner = out[i + 2..i + 2 + rel].trim().to_string();
                let names: Vec<&str> = inner
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !names.is_empty() {
                    if names.len() > 1 {
                        let mut resolved = Vec::new();
                        let mut all_found = true;
                        for name in &names {
                            match lookup(name, vars, clipboard) {
                                Some(v) => resolved.push(v),
                                None => all_found = false,
                            }
                        }
                        if all_found {
                            out = out.replacen(&format!("{{{{{inner}}}}}"), &resolved.join(" "), 1);
                        }
                    } else {
                        let name = names[0];
                        if let Some(v) = lookup(name, vars, clipboard) {
                            out = out.replacen(&format!("{{{{{inner}}}}}"), &v, 1);
                        }
                    }
                }
                i = i + 2 + rel + 2;
                continue;
            }
        }
        i += 1;
    }
    // Last-chance literal clipboard replacement (case variations)
    if let Some(cb) = clipboard {
        for pat in ["{{clipboard}}", "{{Clipboard}}", "{{ clipboard }}"] {
            out = out.replace(pat, cb);
        }
    }
    out
}

fn locator_for(step: &HumanStep) -> Option<Locator> {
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

fn target_for(step: &HumanStep) -> Option<ElementTarget> {
    locator_for(step).map(|locator| ElementTarget::Locator { locator })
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
    match locator_for(step) {
        // Primary came from the semantic locator → alternate is CSS.
        Some(Locator::Css { .. }) => semantic.map(|locator| ElementTarget::Locator { locator }),
        // Primary came from CSS (or is some other non-CSS form) → alternate
        // is CSS when the primary was semantic, else the semantic form.
        Some(_) => css.map(|locator| ElementTarget::Locator { locator }),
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
/// Never returns an arbitrary page — callers decide the fallback.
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

fn eval_condition(
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    cond: &super::recording::HumanCondition,
    vars: &HashMap<String, String>,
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
        ConditionSource::Clipboard => Some(read_clipboard().unwrap_or_default()),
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
            for locator in [primary, alternate].into_iter().flatten() {
                let target = ElementTarget::Locator { locator };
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
                match automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                }) {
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
                    _ => {}
                }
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

fn read_clipboard() -> Option<String> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut cb| cb.get_text().ok())
}

fn write_clipboard(text: &str) -> Result<(), String> {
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

pub fn execute_step(
    automation: &AutomationManager,
    _sessions: &SessionManager,
    session_id: &str,
    page_id: &str,
    step: &HumanStep,
    vars: &mut HashMap<String, String>,
) -> Result<(), KeresError> {
    let clipboard_text = read_clipboard();
    let resolve =
        |raw: Option<&String>| raw.map(|s| substitute_vars(s, vars, clipboard_text.as_deref()));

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
            // Whole-page extract (meta scope == "page") — no selector, read page innerText
            if step.meta.get("scope").map(|s| s.as_str()) == Some("page")
                && target_for(step).is_none()
            {
                // Same-origin frame documents contribute the text a reader
                // actually sees (e.g. a mail body in an embedded viewer);
                // cross-origin frames are skipped, never fabricated.
                let script = r#"(() => { let text = (document.body.innerText || document.documentElement.innerText || ""); try { for (const f of Array.from(document.querySelectorAll("iframe,frame"))) { try { const d = f.contentDocument; if (d && d.body) { const t = (d.body.innerText || d.body.textContent || "").trim(); if (t) text += "\n" + t; } } catch (_) {} } } catch (_) {} return text.slice(0,15000); })()"#.to_string();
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
                return Ok(());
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
            return Ok(());
        }
        HumanStepKind::Wait => {
            let ms: u64 = step
                .value
                .as_deref()
                .and_then(|v| v.parse().ok())
                .or_else(|| step.meta.get("ms").and_then(|v| v.parse().ok()))
                .unwrap_or(1500);
            std::thread::sleep(Duration::from_millis(ms.min(30_000)));
            return Ok(());
        }
        HumanStepKind::If => return Ok(()),
        HumanStepKind::TabOpen => return Ok(()),
        HumanStepKind::TabSwitch | HumanStepKind::TabClose => return Ok(()),
        HumanStepKind::SetVariable => {
            // Set variable to a resolved value (may reference other variables)
            let var_name = step
                .variable
                .clone()
                .or_else(|| step.meta.get("variable").cloned())
                .unwrap_or_else(|| "value".to_string());
            let value = resolve(step.value.as_ref()).unwrap_or_default();
            vars.insert(var_name, value);
            return Ok(());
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
                let file_path = step
                    .meta
                    .get("filePath")
                    .or_else(|| step.meta.get("path"))
                    .or_else(|| step.meta.get("fileName"))
                    .cloned()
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
                // Resolve path — if relative, try temp/extracts and data dir fallbacks, else as-is
                let resolved_path = if std::path::Path::new(&file_path).is_absolute() {
                    file_path.clone()
                } else {
                    // For HTML-input fallback where only file name is known, try temp dir first
                    let tmp = std::env::temp_dir().join("keres-extracts").join(&file_path);
                    if tmp.exists() {
                        tmp.to_string_lossy().to_string()
                    } else {
                        file_path.clone()
                    }
                };
                // Read file bytes (ignore errors as empty)
                let content = std::fs::read_to_string(&resolved_path).unwrap_or_else(|_| {
                    // Try alternative locations: data/extracts
                    let alt = std::path::PathBuf::from(&resolved_path);
                    if let Ok(s) = std::fs::read_to_string(&alt) {
                        s
                    } else {
                        String::new()
                    }
                });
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
                            let cursor_dir = std::env::temp_dir().join("keres-human-cursors");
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
                    return Ok(());
                } else if format == "csv" || format == "xlsx" {
                    // Parse CSV (xlsx via calamine fallback to csv text if bytes not xlsx)
                    let column_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("columnMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    let mut rows: Vec<Vec<String>> = Vec::new();
                    let mut headers: Vec<String> = Vec::new();
                    if format == "xlsx"
                        && (resolved_path.ends_with(".xlsx") || resolved_path.ends_with(".xls"))
                    {
                        // Try calamine
                        if let Ok(mut workbook) =
                            calamine::open_workbook_auto(std::path::Path::new(&resolved_path))
                        {
                            if let Some(Ok(range)) = workbook.worksheet_range_at(0) {
                                for row in range.rows() {
                                    let vals: Vec<String> =
                                        row.iter().map(|c| c.to_string()).collect();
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
                            headers = column_map.keys().cloned().collect();
                        }
                    }
                    if headers.is_empty() && !column_map.is_empty() {
                        headers = column_map.keys().cloned().collect();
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
                            if !vars.contains_key(&primary) {
                                if let Some(first) = row.first() {
                                    vars.insert(primary, first.clone());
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
                    return Ok(());
                } else if format == "json" {
                    let json_map: std::collections::HashMap<String, String> = step
                        .meta
                        .get("jsonMap")
                        .and_then(|s| serde_json::from_str(s).ok())
                        .unwrap_or_default();
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&content) {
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
                            let mut found: Option<&serde_json::Value> = None;
                            // dot-notation walk
                            let parts: Vec<&str> = json_path.split('.').collect();
                            let mut tmp_cur: &serde_json::Value = &target_val;
                            for (i, part) in parts.iter().enumerate() {
                                if let Some(idx) = part.parse::<usize>().ok() {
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
                                if let Some(obj) = target_val.as_object() {
                                    found = obj.get(json_path);
                                }
                            }
                            let str_val = found
                                .map(|v| {
                                    if v.is_string() {
                                        v.as_str().unwrap_or("").to_string()
                                    } else {
                                        v.to_string().trim_matches('"').to_string()
                                    }
                                })
                                .unwrap_or_default();
                            vars.insert(var.clone(), str_val);
                        }
                        // if single var whole target
                        if json_map.is_empty() {
                            if let Some(var) = &step.variable {
                                vars.insert(var.clone(), target_val.to_string());
                            }
                        }
                    }
                    return Ok(());
                }
                // fallback txt
                let var_name = step
                    .variable
                    .clone()
                    .unwrap_or_else(|| "content".to_string());
                vars.insert(var_name, content);
                return Ok(());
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
            return Ok(());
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
                format!("{}/{}", dir_clean, format!("{base}.{ext}"))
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
            // Determine out_path: if absolute use as-is (ensure parent exists), else temp dir with safe base
            let out_path = if std::path::Path::new(&path_resolved).is_absolute() {
                let p = std::path::PathBuf::from(&path_resolved);
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                p
            } else {
                let ext = match format.as_str() {
                    "json" => "json",
                    "csv" => "csv",
                    "xlsx" | "excel" => "xlsx",
                    _ => "txt",
                };
                let safe_base = path_resolved
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect::<String>();
                let safe_base = safe_base.chars().take(48).collect::<String>();
                let stamp = if write_mode == "append" {
                    String::new()
                } else {
                    format!("_{}", crate::runtime::model::now_millis())
                };
                let filename = if safe_base.is_empty() {
                    format!("keres-write{stamp}.{ext}")
                } else {
                    format!("{safe_base}{stamp}.{ext}")
                };
                let dir = std::env::temp_dir().join("keres-extracts");
                let _ = std::fs::create_dir_all(&dir);
                dir.join(filename)
            };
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
                let row_vals: Vec<String> = headers
                    .iter()
                    .map(|h| {
                        let var = column_map.get(h).map(|s| s.as_str()).unwrap_or("");
                        if !var.is_empty() {
                            vars.get(var).cloned().unwrap_or_default()
                        } else {
                            String::new()
                        }
                    })
                    .collect();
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
                        let _ = wtr.write_record(&row_vals);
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
                    rows.push(row_vals.clone());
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
                return Ok(());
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
                return Ok(());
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
            return Ok(());
        }
        HumanStepKind::ClipboardCopy => {
            if let Some(target) = target_for(step) {
                let op = AutomationOperation::GetText {
                    page_id: page_id.to_string(),
                    target,
                };
                let res = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op,
                })?;
                if let Some(data) = res.data {
                    let text = data.as_str().unwrap_or(&data.to_string()).to_string();
                    let _ = write_clipboard(&text);
                    vars.insert("_clipboard".to_string(), text);
                }
            }
            return Ok(());
        }
        HumanStepKind::ClipboardPaste => {
            let text = read_clipboard().unwrap_or_default();
            let target = target_for(step).unwrap_or(ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "body".to_string(),
                },
            });
            if !text.is_empty() {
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
            }
            return Ok(());
        }
        HumanStepKind::Upload => {
            let path = resolve(step.value.as_ref()).unwrap_or_default();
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
            return Ok(());
        }
        HumanStepKind::Screenshot => return Ok(()),
        // Handled by the replay loop itself (close tabs + restart from step 1).
        HumanStepKind::Restart => return Ok(()),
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
    if op_needs_target(&op) {
        let mut primary_wait_ok = true;
        if let Some(ElementTarget::Locator { locator }) = target_for(step) {
            let wait = AutomationOperation::WaitForSelector {
                page_id: page_id.to_string(),
                locator,
                state: WaitForSelectorState::Attached,
                timeout_ms: Some(AUTO_WAIT_TIMEOUT_MS),
            };
            if let Err(e) = automation.execute(crate::automation::model::AutomationRequest {
                session_id: session_id.to_string(),
                action_id: None,
                operation: wait,
            }) {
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
            if let Some(ElementTarget::Locator { locator }) = alternate_target_for(step) {
                let wait = AutomationOperation::WaitForSelector {
                    page_id: page_id.to_string(),
                    locator,
                    state: WaitForSelectorState::Attached,
                    timeout_ms: Some(ALT_WAIT_TIMEOUT_MS),
                };
                if let Err(e) = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: wait,
                }) {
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
    loop {
        let res = match automation.execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op.clone(),
        }) {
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
                break;
            }
            Err(e) => return Err(e),
        };
        if res.status == crate::automation::model::ActionStatus::Completed {
            break;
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
            break;
        }
        if code == "ELEMENT_NOT_FOUND" || code == "ELEMENT_STALE" {
            // Ladder rung 1: retry with the other locator form (semantic ↔
            // CSS). Either form can go stale while the other still resolves.
            if let Some(alt) = alternate_target_for(step) {
                let op_alt = retarget_op(op.clone(), alt);
                match automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op_alt,
                }) {
                    Ok(res_alt)
                        if res_alt.status == crate::automation::model::ActionStatus::Completed =>
                    {
                        log::info!(
                            "human playback step {} recovered via alternate locator",
                            step.seq
                        );
                        break;
                    }
                    Ok(_) | Err(_) => {}
                }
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
                let res2 = automation.execute(crate::automation::model::AutomationRequest {
                    session_id: session_id.to_string(),
                    action_id: None,
                    operation: op2,
                })?;
                if res2.status == crate::automation::model::ActionStatus::Completed {
                    break;
                }
                return Err(KeresError::internal(
                    res2.error
                        .map(|e| e.message)
                        .unwrap_or_else(|| "action failed after regeneration".to_string()),
                ));
            }
        }
        return Err(KeresError::internal(
            res.error
                .map(|e| format!("{}: {}", e.code, e.message))
                .unwrap_or_else(|| "action failed".to_string()),
        ));
    }
    // Inbuilt explicit wait: the action succeeded — navigation-class steps
    // settle the page before the run continues, so the NEXT step never races
    // the load. Best-effort and bounded; never fails the run.
    if op_triggers_replay_settle(&op) {
        settle_replay_page(automation, session_id, &op);
    }
    Ok(())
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

/// Scoped AI repair: one model call asks for a fresh CSS selector for the
/// step's recorded identity, given what is actually on the page now. Returns
/// the sanitized selector or `None` (no provider, call failed, unusable
/// output) — callers treat `None` as "repair unavailable" and fail honestly.
/// At most one call per step; the per-run budget is enforced by the caller.
fn ai_repair_selector(
    ai_manager: &std::sync::Arc<crate::agent::manager::AiProviderManager>,
    step: &HumanStep,
    page_url: &str,
    automation: &AutomationManager,
    session_id: &str,
    page_id: &str,
) -> Option<String> {
    use crate::automation::model::SnapshotLimits;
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
    let excerpt = automation
        .execute(crate::automation::model::AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: op,
        })
        .ok()
        .and_then(|res| res.data)
        .map(|data| format_snapshot_excerpt(&data, 3000))
        .unwrap_or_default();
    if excerpt.is_empty() {
        return None;
    }
    let status = ai_manager.status();
    let chosen = status.iter().find(|s| s.configured)?.clone();
    let model = chosen
        .models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| "gpt-4o-mini".to_string());
    let conn = ai_manager
        .connection_for_run(chosen.provider_id, &model)
        .ok()?;
    let adapter = ai_manager.adapter(chosen.provider_id).ok()?;
    let action = format!("{:?}", step.kind).to_lowercase();
    let user = format!(
        "Page: {page_url}\nA recorded browser step ({action}) can no longer find its element. \
         The element was recorded as: tag={} role={} name={} text={} old selector={}\n\
         Elements on the page now (tag | role | name | text):\n{excerpt}\n\
         Reply with exactly one CSS selector for that element and nothing else.",
        step.tag.as_deref().unwrap_or(""),
        step.role.as_deref().unwrap_or(""),
        step.name.as_deref().unwrap_or(""),
        step.text.as_deref().unwrap_or(""),
        step.selector.as_deref().unwrap_or(""),
    );
    let req = crate::agent::provider::ChatRequest {
        model,
        system: "You repair a broken web-automation locator. Reply with exactly one CSS selector and nothing else. No quotes, no markdown, no explanation.".to_string(),
        messages: vec![crate::agent::provider::ChatMessage::user(user)],
        tools: Vec::new(),
        max_tokens: 200,
        temperature: Some(0.0),
        timeout_secs: Some(30),
    };
    let text = adapter
        .complete(&conn, req)
        .ok()
        .and_then(|resp| resp.text)
        .unwrap_or_default();
    crate::agent::repair::sanitize_selector(&text)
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

pub fn playback_recording_with_ai(
    recording: &HumanRecording,
    automation: &AutomationManager,
    sessions: &SessionManager,
    session_id: &str,
    initial_page_id: &str,
    ai_manager: Option<std::sync::Arc<crate::agent::manager::AiProviderManager>>,
    seed_vars: &HashMap<String, String>,
    composio: Option<Arc<ComposioManager>>,
    storage: Option<crate::storage::StoragePaths>,
) -> HumanPlaybackResult {
    // Pre-seeded variables (e.g. MCP `workflow_replay` overrides) behave as
    // if a SetVariable step ran before step 1: references resolve, extracts
    // overwrite them.
    let mut vars: HashMap<String, String> = seed_vars.clone();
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
    // Scoped-AI-repair budget: old recordings and drafts get the default.
    let fix_budget = effective_ai_fix_budget(recording);
    let mut fixes_used = 0u32;

    let refresh_page = |current: &str, sessions: &SessionManager| -> String {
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

    while step_idx < recording.steps.len() {
        let step = &recording.steps[step_idx];
        page_id = refresh_page(&page_id, sessions);
        log::info!(
            "human playback: step {}/{} kind={:?} seq={}",
            step_idx + 1,
            recording.steps.len(),
            step.kind,
            step.seq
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
            let mut eval = |cond: &super::recording::HumanCondition| {
                eval_condition(automation, sessions, session_id, &page_id, cond, &vars)
                    .unwrap_or(false)
            };
            let next = if step.kind == HumanStepKind::Loop {
                loop_enter(&recording.steps, step_idx, &mut loop_stack, &mut eval)
            } else {
                loop_exit(
                    step_idx,
                    seq,
                    &mut loop_stack,
                    &mut loop_iterations_total,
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
            HumanStepKind::Ai => {
                let prompt_raw = step.value.as_deref().unwrap_or("");
                let prompt = substitute_vars(prompt_raw, &vars, read_clipboard().as_deref());
                let var_names = step
                    .variable
                    .as_deref()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "output".to_string());
                let provider_hint = normalize_provider_hint(step.meta.get("provider").cloned());
                let model_hint = normalize_provider_hint(step.meta.get("model").cloned());
                // Per-step delete toggle (meta flag, absent = off): the
                // only structural line in the recorder's service path.
                let allow_destructive = step
                    .meta
                    .get("allowDestructive")
                    .is_some_and(|value| value.eq_ignore_ascii_case("true"));
                let flow = flow_overview(&recording.steps);
                let outcome = match ai_manager.as_ref() {
                    Some(manager) => {
                        let ctx = RecorderAiContext {
                            ai: manager,
                            composio: composio.as_deref(),
                            automation: Some(automation),
                            sessions: Some(sessions),
                            session_id: Some(session_id),
                            page_id: Some(&page_id),
                            storage: storage.as_ref(),
                            profile_id: Some(recording.profile_id.as_str()),
                        };
                        run_recorder_ai_step(
                            &ctx,
                            &prompt,
                            &var_names,
                            &vars,
                            provider_hint,
                            model_hint,
                            step.seq,
                            0.7,
                            allow_destructive,
                            Some(&flow),
                        )
                    }
                    None => RecorderAiOutcome {
                        text: None,
                        records: Vec::new(),
                        goto_seq: None,
                        error: None,
                        actions: Vec::new(),
                    },
                };
                ai_fixes.extend(outcome.records);
                // Goto directive: jump instead of answering. Unknown step
                // numbers fall through as visible text rather than a
                // mysterious jump — the user sees what the model meant.
                if let Some(target) = outcome.goto_seq {
                    match recording
                        .steps
                        .iter()
                        .position(|candidate| candidate.seq == target)
                    {
                        Some(idx) => {
                            ai_fixes.push(AiFixRecord {
                                step_seq: step.seq,
                                kind: "goto".to_string(),
                                detail: format!("jumped to step {target}"),
                            });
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
                }
                let Some(final_text) = outcome.text else {
                    // No model output: pause loudly WITH the reason the step
                    // itself reported (which providers failed and how) — the
                    // generic setup message only when nothing was connected.
                    // Never invent values: a stopped run beats fabricated data.
                    log::warn!(
                        "human playback: AI step {} produced no model result — pausing",
                        step.seq
                    );
                    failed_step = Some(step.seq);
                    error = Some(
                        outcome
                            .error
                            .unwrap_or_else(|| AI_PROVIDER_REQUIRED_MSG.to_string()),
                    );
                    break;
                };
                distribute_ai_output(&var_names, &final_text, &mut vars);
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabOpen => {
                let url = step
                    .url
                    .as_ref()
                    .map(|u| substitute_vars(u, &vars, read_clipboard().as_deref()))
                    .unwrap_or_else(|| "about:blank".to_string());
                match sessions.create_page(session_id) {
                    Ok(new_page) => {
                        page_id = new_page.page_id.clone();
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
                                wait_until: Some(
                                    crate::automation::model::NavigationWaitUntil::DomContentLoaded,
                                ),
                            };
                            match automation.execute(crate::automation::model::AutomationRequest {
                                session_id: session_id.to_string(),
                                action_id: None,
                                operation: op,
                            }) {
                                Ok(res)
                                    if res.status
                                        != crate::automation::model::ActionStatus::Completed =>
                                {
                                    let code = res
                                        .error
                                        .as_ref()
                                        .map(|e| e.code.as_str())
                                        .unwrap_or("")
                                        .to_string();
                                    if code == "ENGINE_BIDI_RESPONSE_TIMEOUT"
                                        || code == "ENGINE_CDP_RESPONSE_TIMEOUT"
                                    {
                                        log::info!("human playback TabOpen navigate soft-timeout — continuing");
                                    } else {
                                        log::warn!(
                                            "human playback TabOpen navigate result {}: {:?}",
                                            code,
                                            res.error
                                                .map(|e| e.message.clone())
                                                .unwrap_or_default()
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
                                Err(e) => log::warn!(
                                    "human playback TabOpen navigate failed: {}",
                                    e.message
                                ),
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
                            .map(|ctx| {
                                matches!(ctx.engine, crate::runtime::model::Engine::Camoufox)
                            })
                            .unwrap_or(false);
                        if !camoufox {
                            if let Err(e) = sessions.activate_page(session_id, &page_id) {
                                log::info!(
                                    "human playback TabOpen activate best-effort failed: {}",
                                    e.message
                                );
                            }
                        }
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
                if let Ok(pages) = sessions.list_pages(session_id) {
                    let hint_opt = step
                        .value
                        .as_ref()
                        .or(step.url.as_ref())
                        .or_else(|| step.meta.get("target"))
                        .or_else(|| step.meta.get("tag"));
                    if let Some(hint) = hint_opt {
                        if let Some(pid) =
                            resolve_tab_page(&tab_names, &step.meta, hint, &vars, &pages)
                        {
                            page_id = pid;
                        }
                    }
                }
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::TabClose => {
                let hint_opt = step
                    .value
                    .as_ref()
                    .or(step.url.as_ref())
                    .or_else(|| step.meta.get("target"))
                    .or_else(|| step.meta.get("tag"));
                let close_id =
                    if let (Ok(pages), Some(hint)) = (sessions.list_pages(session_id), hint_opt) {
                        resolve_tab_page(&tab_names, &step.meta, hint, &vars, &pages)
                            .unwrap_or_else(|| page_id.clone())
                    } else {
                        page_id.clone()
                    };
                let _ = sessions.close_page(session_id, &close_id);
                // Forget the name mapping if it pointed at the closed page.
                tab_names.retain(|_, pid| *pid != close_id);
                if let Ok(pages) = sessions.list_pages(session_id) {
                    // if we closed the active page, switch to first remaining
                    if pages.iter().any(|p| p.page_id == page_id) {
                        // still valid
                    } else if let Some(first) = pages.first() {
                        page_id = first.page_id.clone();
                    }
                }
                completed += 1;
                step_idx += 1;
                continue;
            }
            HumanStepKind::If => {
                if let Some(cond) = &step.condition {
                    let timeout = Duration::from_millis(cond.timeout_ms.max(500).min(60_000));
                    let start = Instant::now();
                    let mut satisfied = false;
                    loop {
                        match eval_condition(
                            automation, sessions, session_id, &page_id, cond, &vars,
                        ) {
                            Ok(true) => {
                                satisfied = true;
                                break;
                            }
                            Ok(false) => {}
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
                        let mut restart_requested = false;
                        if let Some(actions_raw) = &cond.then_do {
                            match serde_json::from_str::<Vec<HumanStep>>(actions_raw) {
                                Ok(steps_json) => {
                                    for sub in steps_json {
                                        // skip if-steps to avoid recursion; execute sub-actions
                                        if sub.kind == HumanStepKind::If {
                                            continue;
                                        }
                                        // A then-do restart resets the whole run
                                        // (see perform_restart): it takes over
                                        // immediately — later then-do actions
                                        // belong to the abandoned pass.
                                        if sub.kind == HumanStepKind::Restart {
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
                                                    log::info!(
                                                        "human playback: then-do restart at step {} — replaying from step 1",
                                                        step.seq
                                                    );
                                                    step_idx = 0;
                                                }
                                                Err(message) => {
                                                    failed_step = Some(step.seq);
                                                    error = Some(message);
                                                }
                                            }
                                            restart_requested = true;
                                            break;
                                        }
                                        if let Err(e) = execute_step(
                                            automation, sessions, session_id, &page_id, &sub,
                                            &mut vars,
                                        ) {
                                            log::warn!(
                                                "human if then-do step {} failed: {}",
                                                sub.seq,
                                                e.message
                                            );
                                        }
                                    }
                                }
                                Err(e) => {
                                    log::warn!(
                                        "human playback: then-do actions at step {} are not valid steps: {}",
                                        step.seq,
                                        e
                                    );
                                }
                            }
                        }
                        if restart_requested {
                            if failed_step.is_some() {
                                break;
                            }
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

        match execute_step(automation, sessions, session_id, &page_id, step, &mut vars) {
            Ok(()) => completed += 1,
            Err(first) => {
                let resilience = StepResilience::effective(step);
                // Transient navigation race: one quick retry — unless the step
                // says to stop immediately.
                let mut err = first;
                if !matches!(resilience.on_stuck, OnStuck::Stop)
                    && (err.message.contains("ERR_ABORTED")
                        || err.message.contains("NAVIGATION_FAILED"))
                {
                    std::thread::sleep(Duration::from_millis(800));
                    match execute_step(automation, sessions, session_id, &page_id, step, &mut vars)
                    {
                        Ok(()) => {
                            completed += 1;
                            step_idx += 1;
                            continue;
                        }
                        Err(e2) => err = e2,
                    }
                }
                let missing = is_missing_target_error(&err.code, &err.message);
                // Rung 1 — optional step: a missing target skips instead of failing.
                if resilience.skip_if_missing && missing {
                    log::info!(
                        "human playback: step {} target missing — skipping optional step",
                        step.seq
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
                        failed_step = Some(step.seq);
                        error = Some(format!(
                            "Step {} failed ({}). The run's AI repair budget ({}) is spent — raise it in the workflow options or fix the step.",
                            step.seq, err.message, fix_budget
                        ));
                        break;
                    }
                    if let Some(manager) = ai_manager.as_ref() {
                        if target_for(step).is_some() {
                            fixes_used += 1;
                            let page_url = step.page_url.as_deref().unwrap_or("");
                            if let Some(selector) = ai_repair_selector(
                                manager, step, page_url, automation, session_id, &page_id,
                            ) {
                                let mut retry = step.clone();
                                retry.selector = Some(selector);
                                retry.locator = None;
                                match execute_step(
                                    automation, sessions, session_id, &page_id, &retry, &mut vars,
                                ) {
                                    Ok(()) => {
                                        log::info!(
                                            "human playback: AI repaired step {} with a new selector",
                                            step.seq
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
                                    Err(e2) => err = e2,
                                }
                            }
                        }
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

    HumanPlaybackResult {
        completed,
        failed_step,
        error,
        variables: vars,
        ai_fixes,
        restarts: restart_count,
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
            Err(KeresError::connector_not_found(format!("tool {slug}")))
        }
        fn execute(
            &self,
            _: &str,
            _: Option<&str>,
            _: &crate::integrations::composio::ExecuteRequest,
        ) -> Result<crate::integrations::composio::ExecuteResult, KeresError> {
            Ok(crate::integrations::composio::ExecuteResult {
                successful: true,
                data: serde_json::json!({"ok": true}),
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
        assert_eq!(specs.len(), 2);
        assert!(specs.iter().any(|s| s.name == RECORDER_LIST_TOOLS_TOOL));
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
            meta: Default::default(),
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
        let mut never = |_: &super::super::recording::HumanCondition| false;
        // Enter → body.
        assert_eq!(loop_enter(&steps, 0, &mut stack, &mut never).unwrap(), 1);
        // First pass end → back to body.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut never).unwrap(),
            1
        );
        assert_eq!(total, 1);
        // Second pass end → past the block.
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut never).unwrap(),
            3
        );
        assert!(stack.is_empty());
        // Stray ends and unclosed starts fail honestly.
        assert!(loop_exit(2, 9, &mut stack, &mut total, &mut never).is_err());
        assert!(loop_enter(&steps[0..2], 0, &mut stack, &mut never).is_err());
    }

    #[test]
    fn while_loop_follows_the_condition() {
        use super::super::recording::{ConditionOperator, ConditionSource, HumanCondition};
        let mut start = count_loop(1, "5");
        start.condition = Some(HumanCondition {
            source: ConditionSource::Constant,
            selector: None,
            locator: None,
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
        // False up front → whole block skipped.
        let mut never = |_: &super::super::recording::HumanCondition| false;
        assert_eq!(loop_enter(&steps, 0, &mut stack, &mut never).unwrap(), 3);
        assert!(stack.is_empty());
        // True once, then false → one pass, then out.
        let mut calls = 0;
        let mut once = |_: &super::super::recording::HumanCondition| {
            calls += 1;
            calls == 1
        };
        assert_eq!(loop_enter(&steps, 0, &mut stack, &mut once).unwrap(), 1);
        assert_eq!(
            loop_exit(2, 3, &mut stack, &mut total, &mut once).unwrap(),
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
        for name in ["click", "fill", "press_key"] {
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
        );
        assert!(steps.is_empty());
        // A service call needs the brain.
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "connector"]),
            &actions,
            "output",
            "done",
        );
        assert!(steps.is_empty());
        // A call the executor never captured (gap) blocks.
        let steps = materialization_gate(None, &kinds(&["browser"]), &actions, "output", "done");
        assert!(steps.is_empty());
        // A failed action blocks.
        let failed = vec![action("navigate", false), action("snapshot", true)];
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &failed,
            "output",
            "done",
        );
        assert!(steps.is_empty());
        // Multi-value answers stay AI-driven; empty answers convert actions.
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &actions,
            "output,title",
            "a,b",
        );
        assert!(steps.is_empty());
        let steps = materialization_gate(
            None,
            &kinds(&["browser", "browser"]),
            &actions,
            "output,title",
            "",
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
        );
        assert!(steps.is_empty());
    }

    #[test]
    fn recorder_materialize_collapses_echoed_actions() {
        let css = || Locator::Css {
            selector: "#go".to_string(),
        };
        // Verbatim repeats (model retries across turns) become one step;
        // completeness is unaffected.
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
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].kind, "navigate");
        assert_eq!(steps[1].kind, "click");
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
            error: None,
        }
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
        assert_eq!(read, "hello files");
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
        assert!(missing.contains("no such workspace file"));
    }

    #[test]
    fn flow_overview_lists_numbers_without_payloads() {
        let steps = vec![
            loop_step(HumanStepKind::Navigate, 1),
            loop_step(HumanStepKind::Ai, 2),
        ];
        let overview = flow_overview(&steps);
        assert!(overview.contains('1'));
        assert!(overview.contains('2'));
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
            meta: Default::default(),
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
            meta: Default::default(),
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
}
