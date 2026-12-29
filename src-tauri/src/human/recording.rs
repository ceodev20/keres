//! Human interactive recording — the "human compiler" replacement for agent recordings.
//!
//! The human recorder captures what a person did in a Keres browser session
//! (click/fill/navigate/extract + optional `If` waits) and replays it
//! deterministically. No inference: variables are explicit `{{name}}` refs to
//! prior Extract steps. JSON is data; the Rust interpreter evaluates conditions.
//!
//! ```text
//! Human drives browser (real clicks / typing / highlight+PrintScreen)
//!   → capture.rs injects JS, polls events → HumanStep[] (with locators + identity)
//!   → HumanRecording at human_recordings/<id>.json (versioned, local-only)
//!   → playback.rs interprets steps (variable substitution, condition waits, retries)
//! ```

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::automation::model::Locator;
use crate::errors::KeresError;
use crate::storage::atomic_write;

/// Human recording format version. Bump on structural change.
/// 2 adds Ai/Read/Write kinds and picker-friendly metadata.
#[cfg(test)]
pub const HUMAN_RECORDING_SCHEMA_VERSION: u32 = 2;

/// Where an `If` condition reads its left value from.
/// Snake-case on the wire; camelCase aliases accepted because the UI sends
/// `pageUrl`/`pageTitle` (a missing-alias mismatch silently broke If steps).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionSource {
    /// Text/value of an element identified by a locator.
    Element,
    /// A previously extracted variable `{{name}}`.
    Variable,
    /// System clipboard content (live at replay time).
    Clipboard,
    /// Current page URL.
    #[serde(alias = "pageUrl")]
    PageUrl,
    /// Current page title.
    #[serde(alias = "pageTitle")]
    PageTitle,
    /// A literal constant string.
    Constant,
}

/// How the left value is compared to the right value.
/// Snake-case on the wire; camelCase aliases accepted for the same reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionOperator {
    Contains,
    Equals,
    #[serde(alias = "notContains")]
    NotContains,
    #[serde(alias = "notEquals")]
    NotEquals,
    Exists,
    #[serde(alias = "notExists")]
    NotExists,
    Visible,
    Hidden,
}

/// The `If` box: `If [source] [op] [expected] Then [action] Else [action]`
/// In v1, `If` is a smart wait — it waits until the condition becomes true
/// (polling) and optionally retries. Branching is "skip next step" at most.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanCondition {
    pub source: ConditionSource,
    /// For Element: the locator to read. For Variable: the variable name. For Constant: unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    /// Locator JSON (when source is Element) — stable across selector rewrites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<Locator>,
    /// Top-document CSS selector of the `<iframe>` whose document holds the
    /// checked element (recorded by the frame-aware condition picker).
    /// `None` = main document, exactly as before. Additive — old conditions
    /// evaluate unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_selector: Option<String>,
    /// Which attribute of the element to read: "text" (default), "value", or any attribute name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
    pub operator: ConditionOperator,
    /// Right-hand side: literal or `{{var}}` (resolved live).
    pub expected: String,
    /// How long to wait for the condition to become true (ms). 0 = check once.
    #[serde(default)]
    pub timeout_ms: u64,
    /// What to do when the condition is NOT met within timeout: "wait" (retry), "skip_next", "fail".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub else_action: Option<String>,
    /// If-then-do: serialized `Vec<HumanStep>` actions to run when the condition becomes true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then_do: Option<String>,
}

/// What a step should do when its target cannot be found at replay time.
/// Presented in the UI as plain language ("If this step gets stuck…"), never
/// as this enum. Additive (all fields serde-defaulted): old recordings behave
/// as `Auto` — deterministic relocation first, one scoped AI fix, then an
/// honest stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OnStuck {
    /// Try hard deterministically, then one scoped AI fix (budgeted), then stop.
    #[default]
    Auto,
    /// Try hard deterministically only — never spend model calls on this step.
    NoAi,
    /// Fail immediately with a clear message — no relocation, no AI.
    Stop,
}

/// Per-step resilience options. Everything is optional/additive so recordings
/// saved before this existed replay unchanged (all defaults).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepResilience {
    /// What to do when the step's target cannot be found. Default `Auto`.
    #[serde(default)]
    pub on_stuck: OnStuck,
    /// When true, a missing target skips the step instead of failing the run
    /// (e.g. "dismiss the popup if it's there"). Default false.
    #[serde(default)]
    pub skip_if_missing: bool,
    /// Extra settle pause before the step runs (ms, clamped 0–10_000).
    /// Covers pages that mount content late. Default 0.
    #[serde(default)]
    pub settle_before_ms: u64,
}

impl Default for StepResilience {
    fn default() -> Self {
        Self {
            on_stuck: OnStuck::Auto,
            skip_if_missing: false,
            settle_before_ms: 0,
        }
    }
}

impl StepResilience {
    /// Effective options for a step: explicit values win, everything else is
    /// the default. Never fails — resilience must not break old recordings.
    pub fn effective(step: &HumanStep) -> StepResilience {
        step.resilience.clone().unwrap_or_default()
    }
}

/// How many scoped AI fixes a replay may spend before it stops and asks for
/// help. `None` (old recordings) means the default.
pub const DEFAULT_AI_FIX_BUDGET: u32 = 5;

/// How a dynamic target matches the item that triggered a live watch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DynamicMatchMode {
    /// Match an attribute (href, data-id, …) against the resolved value.
    #[default]
    Attribute,
    /// Match the item's trimmed text exactly.
    Text,
    /// Match when the item's text contains the resolved value.
    Contains,
}

impl DynamicMatchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            DynamicMatchMode::Attribute => "attribute",
            DynamicMatchMode::Text => "text",
            DynamicMatchMode::Contains => "contains",
        }
    }
}

fn default_dynamic_key_attribute() -> String {
    "href".to_string()
}

fn default_dynamic_value() -> String {
    "{{event_key}}".to_string()
}

/// A target that is chosen at replay time from the item that triggered a
/// live watch. The recorded selector stays as the fallback record; this
/// structure finds the fresh item in the watched container instead of
/// clicking the item that happened to exist while recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicTarget {
    /// Container whose children are the changing items.
    pub container_selector: String,
    /// Optional selector for one item inside the container. Empty = direct
    /// children, which covers the common list/table/feed shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_selector: Option<String>,
    /// Attribute compared in `attribute` mode. Defaults to `href`.
    #[serde(default = "default_dynamic_key_attribute")]
    pub key_attribute: String,
    /// Template resolved with run variables. Defaults to `{{event_key}}`.
    #[serde(default = "default_dynamic_value")]
    pub value: String,
    /// Optional descendant inside the matched item to act on (e.g. Reply).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_selector: Option<String>,
    #[serde(default)]
    pub match_mode: DynamicMatchMode,
}

impl DynamicTarget {
    pub fn validate(&self) -> Result<(), KeresError> {
        let container = self.container_selector.trim();
        if container.is_empty() {
            return Err(KeresError::invalid_argument(
                "a dynamic target needs the area that contains the changing items",
            ));
        }
        if container.chars().count() > 2_000 {
            return Err(KeresError::invalid_argument(
                "the dynamic target container selector is too long",
            ));
        }
        if let Some(item) = self.item_selector.as_deref().map(str::trim) {
            if item.chars().count() > 2_000 {
                return Err(KeresError::invalid_argument(
                    "the dynamic target item selector is too long",
                ));
            }
        }
        if self.value.trim().is_empty() {
            return Err(KeresError::invalid_argument(
                "a dynamic target needs the watch value to match",
            ));
        }
        if self.value.chars().count() > 1_000 {
            return Err(KeresError::invalid_argument(
                "the dynamic target value is too long",
            ));
        }
        if self.match_mode == DynamicMatchMode::Attribute && self.key_attribute.trim().is_empty() {
            return Err(KeresError::invalid_argument(
                "a dynamic target needs the item attribute to match",
            ));
        }
        Ok(())
    }
}

/// One step in a human recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanStep {
    pub seq: u32,
    pub kind: HumanStepKind,
    /// Human-readable label shown in the step strip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// CSS selector captured at record time. Replay tries the structured
    /// locator first and falls back to this; steps without one replay on
    /// this alone, exactly as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    /// Structured locator (role/text/testId) — tried first at replay, with
    /// the recorded CSS selector as the fallback when it misses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<Locator>,
    /// Semantic identity snapshot for regeneration (tag/role/name/text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Value for fill/type/extract. May contain `{{var}}` placeholders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// URL for navigate steps. May contain `{{var}}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Variable name for Extract steps (e.g., "Email").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    /// Attribute to extract: "text" (default), "value", "href", etc.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<String>,
    /// Key for press/keyboard steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Condition for If/wait steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<HumanCondition>,
    /// Resilience options ("if this step gets stuck…"). `None` = defaults
    /// (try hard, one scoped AI fix, honest stop). Additive — old recordings
    /// without this field replay unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resilience: Option<StepResilience>,
    /// Top-document CSS selector of the `<iframe>` whose document holds the
    /// step's target (recorded by the frame-aware picker). `None` = main
    /// document, exactly as before. Additive — old recordings replay
    /// unchanged, and the engine's child-frame fallback still applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_selector: Option<String>,
    /// Page URL at record time (diagnostics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    /// Extra metadata (x/y for scroll, etc.). Stringly-typed to stay extensible.
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
    /// Anonymous-tool spec for Transform steps (`None` everywhere else).
    /// Additive — old recordings replay unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<crate::human::transform::ValueTransform>,
    /// Rhai recipe spec for Script steps (`None` everywhere else).
    /// Additive — old recordings replay unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<crate::human::script::ScriptSpec>,
    /// Sub-flow spec for RunRecording steps (`None` everywhere else).
    /// Additive — old recordings replay unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_recording: Option<RunRecordingSpec>,
    /// Resolve the click target from the item that triggered a live watch.
    /// `None` = the recorded selector, exactly as before. Additive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<DynamicTarget>,
    /// Alert-step config (`None` everywhere except Notify steps). Additive.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alert: Option<crate::tasks::alert::AlertStep>,
}

/// Explicit sub-flow call: run another saved recording inline on the
/// current page. The target runs with the caller's variables (anything it
/// saves merges back); loops, conditions, AI and tab steps inside it are
/// refused at replay — composition stays linear and observable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRecordingSpec {
    pub recording_id: String,
    pub recording_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanStepKind {
    Navigate,
    Click,
    #[serde(alias = "doubleClick")]
    DoubleClick,
    Fill,
    Type,
    Press,
    Select,
    Scroll,
    Hover,
    Extract,
    Wait,
    If,
    #[serde(alias = "tabOpen")]
    TabOpen,
    #[serde(alias = "tabSwitch")]
    TabSwitch,
    #[serde(alias = "tabClose")]
    TabClose,
    #[serde(alias = "clipboardCopy")]
    ClipboardCopy,
    #[serde(alias = "clipboardPaste")]
    ClipboardPaste,
    Upload,
    Screenshot,
    /// AI intercept — runs a model with the prompt and stores result in `variable`
    Ai,
    /// Explicit external-app action through Keres integrations (ADR-074).
    /// Configuration lives in `meta`: toolSlug, arguments (JSON), optional
    /// allowDestructive and connectedAccountId. No model calls at replay.
    App,
    /// Read page or selected/highlighted area into a variable
    Read,
    /// Write a variable (or rendered value) to a file with format choice
    Write,
    /// Delete a file from the AI workspace. Sandboxed at replay: only the
    /// workspace and the extracts temp dir are eligible, everything else is
    /// refused. The editor verifies with the user before the step is added.
    Delete,
    /// Set a variable directly to a value (may contain {{otherVar}})
    #[serde(alias = "setVariable")]
    SetVariable,
    /// Close every tab opened during this run (except the initial page), reset
    /// to the first step, and replay from the start — without closing the
    /// browser profile.
    #[serde(alias = "restart")]
    Restart,
    /// Repeat-block start. Count mode: `meta["times"]` (1–1000 iterations).
    /// While mode: `condition` (same If-condition shape) re-checked every
    /// pass. Closed by `EndLoop`; unmatched starts fail honestly at replay.
    #[serde(rename = "loop")]
    Loop,
    /// Repeat-block end. Unmatched ends fail honestly at replay.
    #[serde(rename = "loopEnd")]
    EndLoop,
    /// Cached anonymous tool: recomputes a model-composed value from fresh
    /// run variables with a pure [`crate::human::transform::ValueTransform`]
    /// (zero model calls). Created only by the promote pass, which accepts a
    /// transform it has already executed byte-equal against recorded inputs —
    /// yesterday's cleaned value is never frozen as today's answer.
    #[serde(alias = "transform")]
    Transform,
    /// AI-authored Rhai recipe over fixed Rust primitives (zero model calls
    /// at replay). The script runs with run variables in scope and stores
    /// its return value into `variable`. Accepted only after the authoring
    /// pass executed it byte-equal against live inputs — see
    /// [`crate::human::script::ScriptSpec`].
    #[serde(alias = "script")]
    Script,
    /// Run another saved recording inline (explicit composition).
    /// Cycle-guarded and depth-capped at replay; control-flow kinds
    /// inside the target are refused — see the playback arm.
    #[serde(alias = "runRecording")]
    RunRecording,
    /// Send a deterministic alert to Keres or a connected app.
    #[serde(alias = "alert")]
    Notify,
    /// Deterministic direct HTTP request (typed spec in `meta["http"]`).
    #[serde(alias = "httpRequest")]
    Http,
}

/// The human recording — one captured human session that can be replayed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HumanRecording {
    pub schema_version: u32,
    pub recording_id: String,
    pub name: String,
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    pub status: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub duration_ms: u64,
    pub steps: Vec<HumanStep>,
    /// Cap on scoped AI fixes per replay (`None` = default of 5). `Some(0)`
    /// disables AI repairs for the whole run. Additive — old recordings replay
    /// with the default budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_fix_budget: Option<u32>,
    /// Fidelity notes attached by capture pipelines (currently MCP capture):
    /// state-changing browser ops that have no replayable step form
    /// (cookies, storage, raw evaluates, dialogs …). A non-empty list means
    /// the recording is an approximation — replays run but may diverge where
    /// the listed ops mattered. Additive — old recordings load with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

#[cfg(test)]
impl HumanRecording {
    pub fn new(name: &str, profile_id: &str) -> Self {
        let now = crate::runtime::model::now_millis();
        let counter = crate::runtime::id::next_human_recording_id();
        Self {
            schema_version: HUMAN_RECORDING_SCHEMA_VERSION,
            recording_id: counter,
            name: name.to_string(),
            profile_id: profile_id.to_string(),
            engine: None,
            status: "recording".to_string(),
            created_at_ms: now,
            updated_at_ms: now,
            duration_ms: 0,
            steps: Vec::new(),
            ai_fix_budget: None,
            warnings: Vec::new(),
        }
    }
}

impl HumanRecording {
    /// Names of variables this recording produces (extract/ai/read/setVariable
    /// targets, including comma-separated multi-var). Used by the recorder UI
    /// and by MCP `workflow_list` summaries.
    pub fn variable_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for step in &self.steps {
            if matches!(
                step.kind,
                HumanStepKind::Extract
                    | HumanStepKind::Ai
                    | HumanStepKind::Read
                    | HumanStepKind::SetVariable
                    | HumanStepKind::Http
            ) {
                if let Some(var) = &step.variable {
                    // Support comma-separated multi-var (Ai can set several)
                    for part in var.split(',') {
                        let v = part.trim();
                        if !v.is_empty() && !names.contains(&v.to_string()) {
                            names.push(v.to_string());
                        }
                    }
                }
                // Also include variables embedded in Ai prompt? Not needed
            }
            // Write steps may also consume vars but not produce
        }
        names
    }
}

/// Extracts `{{var}}` references from a template string, in order.
/// Manual scan (no regex dependency): `{{ name }}` → `name`.
pub(crate) fn template_vars(template: &str) -> Vec<String> {
    let mut vars = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        rest = &rest[open + 2..];
        if let Some(close) = rest.find("}}") {
            let name = rest[..close].trim();
            if !name.is_empty() && !vars.iter().any(|v| v == name) {
                vars.push(name.to_string());
            }
            rest = &rest[close + 2..];
        } else {
            break;
        }
    }
    vars
}

/// Whether replaying this recording needs a live browser page at all.
///
/// The point is to avoid opening a profile for local-only work (file
/// transforms, Rhai scripts over saved data, plain variable steps). The
/// predicate is conservative: anything uncertain asks for the browser, so a
/// false negative can never strand a browser step mid-run. `resolve` loads a
/// nested RunRecording target; a missing target asks for the browser because
/// playback itself will fail honestly on the missing flow.
pub fn recording_requires_live_page(
    recording: &HumanRecording,
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
) -> bool {
    let mut visiting = std::collections::HashSet::new();
    recording_requires_live_page_inner(recording, resolve, &mut visiting)
}

fn recording_requires_live_page_inner(
    recording: &HumanRecording,
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
    visiting: &mut std::collections::HashSet<String>,
) -> bool {
    if !visiting.insert(recording.recording_id.clone()) {
        return true;
    }
    let required = recording
        .steps
        .iter()
        .any(|step| step_requires_live_page_inner(step, resolve, visiting));
    visiting.remove(&recording.recording_id);
    required
}

/// Public single-step form of the browser-need predicate, used by tests and
/// by callers that already hold a target resolver.
#[allow(dead_code)]
pub fn step_requires_live_page(
    step: &HumanStep,
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
) -> bool {
    step_requires_live_page_inner(step, resolve, &mut std::collections::HashSet::new())
}

fn condition_requires_live_page(condition: &HumanCondition) -> bool {
    matches!(
        condition.source,
        ConditionSource::Element | ConditionSource::PageUrl | ConditionSource::PageTitle
    )
}

fn branch_actions_require_live_page(
    actions: &[HumanStep],
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
    visiting: &mut std::collections::HashSet<String>,
) -> bool {
    actions
        .iter()
        .any(|step| step_requires_live_page_inner(step, resolve, visiting))
}

fn ai_prompt_requires_live_page(step: &HumanStep) -> bool {
    let prompt = step.value.as_deref().unwrap_or("").to_ascii_lowercase();
    if prompt.trim().is_empty() {
        return false;
    }
    if ["http://", "https://", "www."]
        .iter()
        .any(|needle| prompt.contains(needle))
    {
        return true;
    }
    [
        "browser",
        "click",
        "double-click",
        "fill ",
        "type ",
        "navigate",
        "visit ",
        "scroll",
        "hover",
        "select option",
        "screenshot",
        "log in",
        "login",
        "sign in",
        "upload",
        "download",
        "switch tab",
        "new tab",
        "close tab",
        "page source",
        "current page",
        "web page",
        "website",
        "snapshot",
    ]
    .iter()
    .any(|needle| prompt.contains(needle))
}

fn step_requires_live_page_inner(
    step: &HumanStep,
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
    visiting: &mut std::collections::HashSet<String>,
) -> bool {
    match step.kind {
        // Local data steps never touch the page.
        HumanStepKind::Write
        | HumanStepKind::Delete
        | HumanStepKind::SetVariable
        | HumanStepKind::Transform
        | HumanStepKind::Wait
        | HumanStepKind::EndLoop
        | HumanStepKind::App
        | HumanStepKind::Notify
        | HumanStepKind::Http => false,
        HumanStepKind::Read => step.meta.get("source").map(String::as_str) != Some("file"),
        HumanStepKind::Loop => step
            .condition
            .as_ref()
            .is_none_or(condition_requires_live_page),
        HumanStepKind::Script => step
            .script
            .as_ref()
            .is_some_and(|spec| crate::human::script::script_requires_browser(&spec.source)),
        HumanStepKind::Ai => ai_prompt_requires_live_page(step),
        HumanStepKind::If => {
            if step
                .condition
                .as_ref()
                .is_some_and(condition_requires_live_page)
            {
                return true;
            }
            if let Some(raw) = step.condition.as_ref().and_then(|c| c.then_do.as_deref()) {
                if serde_json::from_str::<Vec<HumanStep>>(raw)
                    .map(|actions| branch_actions_require_live_page(&actions, resolve, visiting))
                    .unwrap_or(true)
                {
                    return true;
                }
            }
            for key in ["elseActions", "branches"] {
                let Some(raw) = step.meta.get(key) else {
                    continue;
                };
                if key == "branches" {
                    #[derive(serde::Deserialize)]
                    struct Branch {
                        condition: HumanCondition,
                        #[serde(default)]
                        actions: Vec<HumanStep>,
                    }
                    let Ok(branches) = serde_json::from_str::<Vec<Branch>>(raw) else {
                        return true;
                    };
                    if branches.iter().any(|branch| {
                        condition_requires_live_page(&branch.condition)
                            || branch_actions_require_live_page(&branch.actions, resolve, visiting)
                    }) {
                        return true;
                    }
                } else {
                    let Ok(actions) = serde_json::from_str::<Vec<HumanStep>>(raw) else {
                        return true;
                    };
                    if branch_actions_require_live_page(&actions, resolve, visiting) {
                        return true;
                    }
                }
            }
            false
        }
        HumanStepKind::RunRecording => {
            let Some(spec) = step.run_recording.as_ref() else {
                return true;
            };
            match resolve(spec.recording_id.trim()) {
                Some(target) => recording_requires_live_page_inner(&target, resolve, visiting),
                None => true,
            }
        }
        // Every remaining kind acts on the live page (navigation, input,
        // tabs, screenshots, extraction, clipboard, restart, ...).
        _ => true,
    }
}

impl HumanRecording {
    /// Lowers this recording onto the unified compiled IR (ADR-037 D1).
    /// Human recordings have explicit variables, so provenance is known by
    /// construction: literals the human drove are user-provided, `{{var}}`
    /// references flow from their producer step, `Ai` steps are
    /// intelligence, and Extract/Read steps are queries.
    pub fn to_compiled(&self) -> crate::agent::compiler::CompiledTask {
        use crate::agent::compiler::{
            infer_role, CompileStats, CompiledSource, CompiledTask, FlowEdge, ProvenanceEntry,
            QueryKind, QueryNode, StepMode, StepModeEntry, ValueProvenance,
            COMPILED_SCHEMA_VERSION, MIN_PROVENANCE_CHARS,
        };
        // Variable name → defining step (first writer wins).
        let mut producers: std::collections::HashMap<String, u32> =
            std::collections::HashMap::new();
        for step in &self.steps {
            if matches!(
                step.kind,
                HumanStepKind::Extract
                    | HumanStepKind::Read
                    | HumanStepKind::SetVariable
                    | HumanStepKind::Ai
                    | HumanStepKind::Http
            ) {
                if let Some(var) = step.variable.as_deref().map(str::trim) {
                    if !var.is_empty() {
                        producers.entry(var.to_string()).or_insert(step.seq);
                    }
                }
            }
        }
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        let mut provenance = Vec::new();
        let mut step_modes = Vec::new();
        let mut role_count = 0usize;
        for step in &self.steps {
            match step.kind {
                HumanStepKind::Extract | HumanStepKind::Read => {
                    let mut roles = Vec::new();
                    if let Some(var) = step.variable.as_deref() {
                        if let Some(role) = infer_role(var, "") {
                            roles.push(role);
                        }
                    }
                    role_count += roles.len();
                    nodes.push(QueryNode {
                        seq: step.seq,
                        kind: QueryKind::Snapshot,
                        expr: None,
                        roles,
                    });
                    step_modes.push(StepModeEntry {
                        seq: step.seq,
                        mode: StepMode::Query,
                    });
                }
                HumanStepKind::Ai => {
                    step_modes.push(StepModeEntry {
                        seq: step.seq,
                        mode: StepMode::Intelligence,
                    });
                }
                _ => {
                    step_modes.push(StepModeEntry {
                        seq: step.seq,
                        mode: StepMode::Deterministic,
                    });
                }
            }
            // Value flow + provenance for templated fields.
            for (field, template) in [
                ("value", step.value.as_deref()),
                ("url", step.url.as_deref()),
            ]
            .into_iter()
            .filter_map(|(field, template)| template.map(|t| (field, t)))
            {
                for var in template_vars(template) {
                    if let Some(from_seq) = producers.get(&var) {
                        let role = infer_role(&var, "");
                        role_count += role.is_some() as usize;
                        edges.push(FlowEdge {
                            from_seq: *from_seq,
                            to_seq: step.seq,
                            from_path: var.clone(),
                            to_arg_path: field.to_string(),
                            role,
                            transform: None,
                            recorded_value: format!("{{{{{var}}}}}"),
                            anchor_before: None,
                            anchor_after: None,
                            html_entities: false,
                        });
                        provenance.push(ProvenanceEntry {
                            seq: step.seq,
                            arg_path: field.to_string(),
                            provenance: ValueProvenance::PageProduced,
                            role: None,
                            recorded_value: format!("{{{{{var}}}}}"),
                        });
                    }
                }
                // A literal (no references) the human drove is user-provided.
                if template_vars(template).is_empty()
                    && template.chars().count() >= MIN_PROVENANCE_CHARS
                {
                    provenance.push(ProvenanceEntry {
                        seq: step.seq,
                        arg_path: field.to_string(),
                        provenance: ValueProvenance::UserProvided,
                        role: None,
                        recorded_value: template.to_string(),
                    });
                }
            }
        }
        let intelligence_count = step_modes
            .iter()
            .filter(|entry| entry.mode == StepMode::Intelligence)
            .count();
        let stats = CompileStats {
            source_steps: self.steps.len(),
            query_count: nodes.len(),
            edge_count: edges.len(),
            role_count,
            locator_count: 0,
            provenance_count: provenance.len(),
            intelligence_count,
        };
        CompiledTask {
            schema_version: COMPILED_SCHEMA_VERSION,
            recording_id: self.recording_id.clone(),
            compiled_at_ms: crate::runtime::model::now_millis(),
            source: CompiledSource::HumanRecording,
            nodes,
            edges,
            locators: Vec::new(),
            provenance,
            step_modes,
            stats,
        }
    }
}

/// Versioned persistence for human recordings. Lives at `human_recordings/<id>.json`.
fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        &bytes[3..]
    } else {
        bytes
    }
}

pub struct HumanRecordingStore {
    dir: PathBuf,
}

fn validate_id(id: &str) -> Result<(), KeresError> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(())
    } else {
        Err(KeresError::invalid_argument(
            "human recording id is not valid",
        ))
    }
}

impl HumanRecordingStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, id: &str) -> Result<PathBuf, KeresError> {
        validate_id(id)?;
        Ok(self.dir.join(format!("{id}.json")))
    }

    pub fn save(&self, recording: &HumanRecording) -> Result<(), KeresError> {
        let path = self.path(&recording.recording_id)?;
        let bytes = serde_json::to_vec_pretty(recording).map_err(|e| {
            KeresError::storage("unable to serialize human recording").with_context(e.to_string())
        })?;
        atomic_write(&path, &bytes)
    }

    pub fn load(&self, id: &str) -> Result<HumanRecording, KeresError> {
        let path = self.path(id)?;
        let bytes = std::fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                KeresError::new(
                    "HUMAN_RECORDING_NOT_FOUND",
                    crate::errors::ErrorCategory::Agent,
                    format!("human recording '{id}' was not found"),
                )
            } else {
                KeresError::storage("unable to read human recording").with_context(e.to_string())
            }
        })?;
        serde_json::from_slice(strip_bom(&bytes)).map_err(|e| {
            KeresError::storage("human recording is unreadable").with_context(e.to_string())
        })
    }

    pub fn list(&self) -> Result<Vec<HumanRecording>, KeresError> {
        let mut out = Vec::new();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(e) => {
                return Err(
                    KeresError::storage("unable to read human recordings directory")
                        .with_context(e.to_string()),
                )
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read(&path)
                .map_err(|e| {
                    KeresError::storage("unable to read human recording")
                        .with_context(e.to_string())
                })
                .and_then(|b| {
                    serde_json::from_slice::<HumanRecording>(strip_bom(&b)).map_err(|e| {
                        KeresError::storage("human recording unreadable")
                            .with_context(e.to_string())
                    })
                }) {
                Ok(r) => out.push(r),
                Err(e) => log::warn!("skipping unreadable human recording: {e}"),
            }
        }
        out.sort_by_key(|r| std::cmp::Reverse(r.created_at_ms));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> Result<bool, KeresError> {
        let path = self.path(id)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => {
                Err(KeresError::storage("unable to delete human recording")
                    .with_context(e.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_recording_has_expected_prefix() {
        let r = HumanRecording::new("test", "profile_1");
        assert!(r.recording_id.starts_with("hrec_"));
        assert_eq!(r.schema_version, HUMAN_RECORDING_SCHEMA_VERSION);
    }

    #[test]
    fn variable_names_collects_extracts() {
        let r = HumanRecording {
            schema_version: 1,
            recording_id: "hrec_1".into(),
            name: "t".into(),
            profile_id: "p".into(),
            engine: None,
            status: "completed".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            duration_ms: 0,
            ai_fix_budget: None,
            warnings: Vec::new(),
            steps: vec![
                HumanStep {
                    dynamic: None,
                    alert: None,
                    seq: 1,
                    kind: HumanStepKind::Extract,
                    label: None,
                    selector: Some("#email".into()),
                    locator: None,
                    tag: None,
                    role: None,
                    name: None,
                    text: None,
                    value: None,
                    url: None,
                    variable: Some("Email".into()),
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
                },
                HumanStep {
                    dynamic: None,
                    alert: None,
                    seq: 2,
                    kind: HumanStepKind::Fill,
                    label: None,
                    selector: Some("#to".into()),
                    locator: None,
                    tag: None,
                    role: None,
                    name: None,
                    text: None,
                    value: Some("{{Email}}".into()),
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
                },
            ],
        };
        assert_eq!(r.variable_names(), vec!["Email"]);
    }

    #[test]
    fn store_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = HumanRecordingStore::new(dir.path().join("human_recordings"));
        let mut r = HumanRecording::new("my flow", "profile_1");
        r.steps.push(HumanStep {
            dynamic: None,
            alert: None,
            seq: 1,
            kind: HumanStepKind::Navigate,
            label: Some("Go to site".into()),
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: None,
            url: Some("https://example.test".into()),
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
        });
        store.save(&r).unwrap();
        let loaded = store.load(&r.recording_id).unwrap();
        assert_eq!(loaded.recording_id, r.recording_id);
        assert_eq!(loaded.steps.len(), 1);
        assert!(store.delete(&r.recording_id).unwrap());
        assert!(!store.delete(&r.recording_id).unwrap());
    }

    #[test]
    fn condition_frame_selector_round_trips_and_defaults_absent() {
        // Old conditions carry no frame: they must load with None and
        // evaluate against the main document, exactly as before.
        let old: HumanCondition =
            serde_json::from_str(r#"{"source":"element","operator":"exists","expected":""}"#)
                .unwrap();
        assert_eq!(old.frame_selector, None);
        let raw = r#"{"source":"element","selector":"p","frameSelector":"iframe.mail","operator":"contains","expected":"hi"}"#;
        let c: HumanCondition = serde_json::from_str(raw).unwrap();
        assert_eq!(c.frame_selector.as_deref(), Some("iframe.mail"));
        let back = serde_json::to_string(&c).unwrap();
        assert!(back.contains("\"frameSelector\":\"iframe.mail\""));
    }

    fn hstep(seq: u32, kind: HumanStepKind) -> HumanStep {
        HumanStep {
            dynamic: None,
            alert: None,
            seq,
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
        }
    }

    #[test]
    fn template_vars_extracts_references_in_order() {
        assert_eq!(
            template_vars("{{Email}} and {{ Name }}"),
            vec!["Email", "Name"]
        );
        assert_eq!(template_vars("{{Email}} + {{Email}}"), vec!["Email"]);
        assert!(template_vars("no references here").is_empty());
        assert!(template_vars("unclosed {{oops").is_empty());
    }

    #[test]
    fn to_compiled_maps_vars_modes_and_provenance() {
        use crate::agent::compiler::{CompiledSource, StepMode, ValueProvenance};
        let mut r = HumanRecording::new("flow", "profile_1");
        let mut extract = hstep(1, HumanStepKind::Extract);
        extract.variable = Some("Email".into());
        let mut fill_var = hstep(2, HumanStepKind::Fill);
        fill_var.value = Some("{{Email}}".into());
        let mut fill_literal = hstep(3, HumanStepKind::Fill);
        fill_literal.value = Some("hello world".into());
        let mut ai = hstep(4, HumanStepKind::Ai);
        ai.variable = Some("Summary".into());
        r.steps = vec![extract, fill_var, fill_literal, ai];

        let compiled = r.to_compiled();
        assert_eq!(compiled.source, CompiledSource::HumanRecording);
        assert_eq!(compiled.recording_id, r.recording_id);

        // Extract is a query producing the Email role.
        assert_eq!(compiled.nodes.len(), 1);
        assert_eq!(compiled.nodes[0].seq, 1);
        assert!(compiled.nodes[0].roles.contains(&"email".to_string()));

        // The {{Email}} reference flows 1 → 2 as page-produced.
        assert_eq!(compiled.edges.len(), 1);
        let edge = &compiled.edges[0];
        assert_eq!((edge.from_seq, edge.to_seq), (1, 2));
        assert_eq!(edge.recorded_value, "{{Email}}");
        let step2: Vec<_> = compiled
            .provenance
            .iter()
            .filter(|entry| entry.seq == 2)
            .collect();
        assert_eq!(step2.len(), 1);
        assert_eq!(step2[0].provenance, ValueProvenance::PageProduced);

        // The driven literal is user-provided by construction.
        let step3: Vec<_> = compiled
            .provenance
            .iter()
            .filter(|entry| entry.seq == 3)
            .collect();
        assert_eq!(step3.len(), 1);
        assert_eq!(step3[0].provenance, ValueProvenance::UserProvided);

        let mode = |seq| {
            compiled
                .step_modes
                .iter()
                .find(|entry| entry.seq == seq)
                .expect("mode")
                .mode
        };
        assert_eq!(mode(1), StepMode::Query);
        assert_eq!(mode(2), StepMode::Deterministic);
        assert_eq!(mode(3), StepMode::Deterministic);
        assert_eq!(mode(4), StepMode::Intelligence);
        assert_eq!(compiled.stats.intelligence_count, 1);
    }

    #[test]
    fn dynamic_target_is_optional_and_validated() {
        let old: HumanStep = serde_json::from_str(r#"{"seq":1,"kind":"click","meta":{}}"#).unwrap();
        assert!(old.dynamic.is_none());

        let target = DynamicTarget {
            container_selector: "ul.feed".into(),
            action_selector: None,
            item_selector: None,
            key_attribute: "href".into(),
            value: "{{event_key}}".into(),
            match_mode: DynamicMatchMode::Attribute,
        };
        target.validate().unwrap();

        let empty = DynamicTarget {
            container_selector: "  ".into(),
            action_selector: None,
            ..target.clone()
        };
        assert!(empty.validate().is_err());
        let no_value = DynamicTarget {
            value: " ".into(),
            ..target.clone()
        };
        assert!(no_value.validate().is_err());
        let no_key = DynamicTarget {
            key_attribute: " ".into(),
            ..target
        };
        assert!(no_key.validate().is_err());
    }

    #[test]
    fn condition_camel_case_aliases_parse() {
        // The UI sends pageUrl/notContains; the wire stays snake_case.
        // A missing alias made every If with a "not" operator fail to load.
        let raw = r#"{"source":"pageUrl","operator":"notContains","expected":"x"}"#;
        let c: HumanCondition = serde_json::from_str(raw).unwrap();
        assert_eq!(c.source, ConditionSource::PageUrl);
        assert_eq!(c.operator, ConditionOperator::NotContains);
        let raw2 = r#"{"source":"element","operator":"notEquals","expected":"y"}"#;
        let c2: HumanCondition = serde_json::from_str(raw2).unwrap();
        assert_eq!(c2.operator, ConditionOperator::NotEquals);
    }

    fn recording_with(steps: Vec<HumanStep>) -> HumanRecording {
        let mut recording = HumanRecording::new("browser need", "profile_1");
        recording.steps = steps;
        recording
    }

    fn script_step(seq: u32, source: &str) -> HumanStep {
        let mut step = hstep(seq, HumanStepKind::Script);
        step.script = Some(crate::human::script::ScriptSpec {
            source: source.to_string(),
            version: crate::human::script::SCRIPT_PRIMITIVES_VERSION,
            batch: None,
            verified_output_hash: None,
        });
        step
    }

    #[test]
    fn local_only_recordings_do_not_need_a_browser() {
        let mut read = hstep(1, HumanStepKind::Read);
        read.meta.insert("source".into(), "file".into());
        let mut set = hstep(2, HumanStepKind::SetVariable);
        set.variable = Some("x".into());
        set.value = Some("1".into());
        let mut ai = hstep(3, HumanStepKind::Ai);
        ai.value = Some("summarize the saved notes".into());
        let recording = recording_with(vec![
            read,
            set,
            hstep(4, HumanStepKind::Wait),
            script_step(
                5,
                "let response = http_get(\"https://example.test\"); response.body",
            ),
            ai,
        ]);
        assert!(!recording_requires_live_page(&recording, &|_| None));
    }

    #[test]
    fn app_and_notify_steps_do_not_require_a_browser() {
        for kind in [HumanStepKind::App, HumanStepKind::Notify] {
            let step = hstep(1, kind);
            assert!(!step_requires_live_page(&step, &|_| None));
        }
    }

    #[test]
    fn page_scripts_and_page_reads_need_a_browser() {
        let recording = recording_with(vec![script_step(1, "page_source.len()")]);
        assert!(recording_requires_live_page(&recording, &|_| None));
        let recording = recording_with(vec![hstep(1, HumanStepKind::Read)]);
        assert!(recording_requires_live_page(&recording, &|_| None));
    }

    #[test]
    fn ai_browser_intent_is_detected_without_treating_every_prompt_as_browser() {
        let mut local = hstep(1, HumanStepKind::Ai);
        local.value = Some("summarize the saved page notes".into());
        assert!(!recording_requires_live_page(
            &recording_with(vec![local]),
            &|_| None
        ));
        let mut browser = hstep(1, HumanStepKind::Ai);
        browser.value = Some("open https://example.test and click Sign in".into());
        assert!(recording_requires_live_page(
            &recording_with(vec![browser]),
            &|_| None
        ));
    }

    #[test]
    fn condition_branches_are_checked_recursively() {
        let mut variable = HumanCondition {
            source: ConditionSource::Variable,
            selector: None,
            locator: None,
            frame_selector: None,
            attribute: None,
            operator: ConditionOperator::Equals,
            expected: "yes".into(),
            timeout_ms: 0,
            else_action: None,
            then_do: None,
        };
        let mut step = hstep(1, HumanStepKind::If);
        step.condition = Some(variable.clone());
        assert!(!recording_requires_live_page(
            &recording_with(vec![step]),
            &|_| None
        ));
        variable.then_do =
            Some(serde_json::to_string(&vec![hstep(1, HumanStepKind::Click)]).unwrap());
        let mut step = hstep(1, HumanStepKind::If);
        step.condition = Some(variable);
        assert!(recording_requires_live_page(
            &recording_with(vec![step]),
            &|_| None
        ));
    }

    #[test]
    fn run_recording_uses_the_nested_recording_need() {
        let mut target = HumanRecording::new("local child", "profile_1");
        target.recording_id = "hrec_child".into();
        target.steps = vec![script_step(1, "1 + 1")];
        let mut step = hstep(1, HumanStepKind::RunRecording);
        step.run_recording = Some(RunRecordingSpec {
            recording_id: target.recording_id.clone(),
            recording_name: target.name.clone(),
        });
        let parent = recording_with(vec![step.clone()]);
        assert!(!recording_requires_live_page(&parent, &|id| {
            (id == target.recording_id).then(|| target.clone())
        }));
        assert!(recording_requires_live_page(&parent, &|_| None));
    }
}
