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
    /// Page URL at record time (diagnostics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    /// Extra metadata (x/y for scroll, etc.). Stringly-typed to stay extensible.
    #[serde(default)]
    pub meta: BTreeMap<String, String>,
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
    /// Read page or selected/highlighted area into a variable
    Read,
    /// Write a variable (or rendered value) to a file with format choice
    Write,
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

/// Versioned persistence for human recordings. Lives at `human_recordings/<id>.json`.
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
        serde_json::from_slice(&bytes).map_err(|e| {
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
                    serde_json::from_slice::<HumanRecording>(&b).map_err(|e| {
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
                    meta: Default::default(),
                },
                HumanStep {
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
                    meta: Default::default(),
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
            meta: Default::default(),
        });
        store.save(&r).unwrap();
        let loaded = store.load(&r.recording_id).unwrap();
        assert_eq!(loaded.recording_id, r.recording_id);
        assert_eq!(loaded.steps.len(), 1);
        assert!(store.delete(&r.recording_id).unwrap());
        assert!(!store.delete(&r.recording_id).unwrap());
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
}
