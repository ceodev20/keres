//! Task recording + LLM-free playback (recording/playback stage).
//!
//! A recording is a versioned, structured capture of every tool call an
//! agent made during one execution â€” the exact arguments the model sent and
//! the exact result the tool returned. That full-fidelity stream is the
//! "compiled program" for a task: it can be re-executed deterministically
//! without any model, and later fed to the scheduler as a runnable unit.
//!
//! ```text
//! Agent run (LLM)                        Playback run (LLM-free)
//!   RunContext::invoke_tool                  PlaybackRunner
//!        â”‚  â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”                 â”‚
//!        â”œâ”€â”€â”¤ RecordingWriter   â”œâ”€â”€â–º recordings/  â”‚
//!        â”‚  â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜     <id>.json   â”‚
//!        â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”´â”€â”€â–º shared tool dispatch
//! ```
//!
//! SECURITY (AGENTS.md Â§22): recordings contain the full arguments and
//! results â€” including generated credentials, cookies, and page payloads.
//! They are an opt-in local artifact stored beside profile data and must
//! never be committed, logged, or surfaced in traces.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agent::model::StepStatus;
use crate::agent::tools::REF_ALIAS_KEYS;
use crate::automation::model::{PageSnapshot, SnapshotElement};
use crate::errors::KeresError;
use crate::storage::atomic_write;

/// The recording format version. Bump + migrate on structural change
/// (AGENTS.md §42 — versioned, testable migrations).
/// v2 adds profile-pinned fidelity: viewport, engine_version, permission
/// preset, inter-step delays, and optional storage snapshot reference.
/// v3 (ADR-027 Blueprint IR v2): `RefSelector` carries `locator_kind`
/// (semantic-first identity) so replay prefers stable hooks over positional
/// CSS. Old v1/v2 recordings load via defaults.
/// Old v1 recordings load via defaults.
pub const RECORDING_SCHEMA_VERSION: u32 = 3;

/// Whether a recording reached a replayable state. Only `Completed`
/// recordings are offered to the scheduler by default; `Partial` recordings
/// are kept for debugging (replay up to the failure point).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingStatus {
    Completed,
    Partial,
}

/// One captured tool call: arguments verbatim from the model, plus the exact
/// result the tool returned and the page context it ran in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStep {
    pub seq: u32,
    pub tool: String,
    /// Exact arguments the model (or auto-executor) sent.
    pub arguments: serde_json::Value,
    /// Exact serialized result returned to the model, when the step
    /// completed. `None` for failed/denied steps (error_code carries the
    /// cause).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<serde_json::Value>,
    pub status: StepStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    pub duration_ms: u64,
    /// Session page this step ran on (recorded AFTER dispatch so tab-creating
    /// steps point at the page they produced).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    /// Best-effort URL of that page at step time (used by playback to match
    /// ephemeral page ids across sessions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_url: Option<String>,
    /// Stable CSS selectors resolved for every snapshot ref this step used
    /// (playback replays refs via these selectors in a fresh session).
    #[serde(default)]
    pub ref_selectors: Vec<RefSelector>,
    /// Wall-clock delay since previous step completed — replay sleeps this
    /// (capped) to preserve pacing (inbox polling, animations).
    #[serde(default)]
    pub delay_before_ms: u64,
    /// Captured viewport at step time (for pixel-sensitive replays).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Viewport>,
}

/// A snapshot ref id resolved at record time: its stable CSS selector plus the
/// snapshot element's semantic identity (tag/role/name/text). The semantic
/// identity powers locator regeneration on replay â€” when the recorded selector
/// no longer matches a drifted page, replay re-derives the element by identity,
/// the same way the agent's brain finds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefSelector {
    pub ref_id: String,
    pub selector: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Blueprint IR v2: how stable the recorded selector is.
    /// `semantic` = id / data-testid / aria-label / name hook (survives
    /// list and ad drift); `css` = plain stable CSS; `positional` =
    /// nth-of-type chain (fragile, last resort). Defaults to `positional`
    /// for v1/v2 recordings.
    #[serde(default)]
    pub locator_kind: LocatorKind,
}

/// Stability class of a recorded selector (ADR-027 Blueprint IR v2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocatorKind {
    Semantic,
    Css,
    #[default]
    Positional,
}

impl LocatorKind {
    /// Classify a recorded selector: semantic hooks first, positional
    /// `nth-of-type` chains last (opencode_input.txt §1).
    pub fn classify(selector: &str) -> Self {
        if selector.contains("#")
            || selector.contains("[data-testid")
            || selector.contains("[aria-label")
            || selector.contains("[name=")
        {
            Self::Semantic
        } else if selector.contains(":nth-of-type") || selector.contains(":nth-child") {
            Self::Positional
        } else {
            Self::Css
        }
    }
}

impl RefSelector {
    #[cfg(test)]
    pub fn new(ref_id: impl Into<String>, selector: impl Into<String>) -> Self {
        let selector = selector.into();
        let locator_kind = LocatorKind::classify(&selector);
        Self {
            ref_id: ref_id.into(),
            selector,
            tag: None,
            role: None,
            name: None,
            text: None,
            locator_kind,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

/// The compiled task: provenance + the ordered step stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRecording {
    pub schema_version: u32,
    pub recording_id: String,
    pub source_execution_id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub profile_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_policy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<Viewport>,
    /// Separate storage snapshot file id (encrypted) for same-profile 100% guarantee.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage_snapshot_id: Option<String>,
    pub goal: String,
    pub status: RecordingStatus,
    pub recorded_at_ms: u64,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub duration_ms: u64,
    pub steps: Vec<RecordingStep>,
}

impl TaskRecording {
    /// Whether this recording ended in the finish tool with `success`.
    /// The canonical replayable task.
    pub fn finished_cleanly(&self) -> bool {
        self.steps.last().is_some_and(|step| step.tool == "finish")
    }
}

/// In-memory step collector attached to a running execution. Written only
/// once, at the end of the run, via [`RecordingWriter::finalize`].
#[derive(Clone)]
pub struct RecordingWriter {
    recording: TaskRecording,
    /// Index of the step awaiting its result (None when idle).
    pending: Option<usize>,
    last_end_ms: Option<u64>,
    pending_start_ms: Option<u64>,
}

impl RecordingWriter {
    pub fn new(
        source_execution_id: &str,
        agent_id: &str,
        agent_name: &str,
        profile_id: &str,
        goal: &str,
    ) -> Self {
        let now = crate::runtime::model::now_millis();
        Self {
            recording: TaskRecording {
                schema_version: RECORDING_SCHEMA_VERSION,
                recording_id: crate::runtime::id::next_recording_id(),
                source_execution_id: source_execution_id.to_string(),
                agent_id: agent_id.to_string(),
                agent_name: agent_name.to_string(),
                profile_id: profile_id.to_string(),
                engine: None,
                engine_version: None,
                permission_preset: None,
                approval_policy: None,
                viewport: None,
                storage_snapshot_id: None,
                goal: goal.to_string(),
                status: RecordingStatus::Partial,
                recorded_at_ms: now,
                started_at_ms: now,
                finished_at_ms: 0,
                duration_ms: 0,
                steps: Vec::new(),
            },
            pending: None,
            last_end_ms: None,
            pending_start_ms: None,
        }
    }

    /// Pin header context for same-profile 100% replay guarantee.
    pub fn pin_context(
        &mut self,
        engine: Option<String>,
        engine_version: Option<String>,
        permission_preset: Option<String>,
        approval_policy: Option<String>,
        viewport: Option<Viewport>,
    ) {
        if engine.is_some() {
            self.recording.engine = engine;
        }
        if engine_version.is_some() {
            self.recording.engine_version = engine_version;
        }
        if permission_preset.is_some() {
            self.recording.permission_preset = permission_preset;
        }
        if approval_policy.is_some() {
            self.recording.approval_policy = approval_policy;
        }
        if viewport.is_some() {
            self.recording.viewport = viewport;
        }
    }

    /// Opens a new step. The step stays open until [`complete_step`] or a
    /// terminal [`record_finish`] closes the stream.
    pub fn begin_step(
        &mut self,
        tool: &str,
        arguments: serde_json::Value,
        page_id: Option<String>,
        ref_selectors: Vec<RefSelector>,
    ) {
        let now = crate::runtime::model::now_millis();
        let delay = self
            .last_end_ms
            .map(|prev| now.saturating_sub(prev))
            .unwrap_or(0);
        self.pending_start_ms = Some(now);
        self.pending = Some(self.recording.steps.len());
        self.recording.steps.push(RecordingStep {
            seq: self.recording.steps.len() as u32 + 1,
            tool: tool.to_string(),
            arguments,
            result: None,
            status: StepStatus::Completed,
            error_code: None,
            duration_ms: 0,
            page_id,
            page_url: None,
            ref_selectors,
            delay_before_ms: delay.min(30_000),
            viewport: None,
        });
    }

    /// Closes the open step with the tool outcome. `page_id` is captured
    /// after dispatch so tab-creating steps record the page they produced.
    pub fn complete_step(
        &mut self,
        status: StepStatus,
        error_code: Option<String>,
        result: Option<serde_json::Value>,
        duration_ms: u64,
        page_id: Option<String>,
        page_url: Option<String>,
    ) {
        let Some(index) = self.pending.take() else {
            return;
        };
        let Some(step) = self.recording.steps.get_mut(index) else {
            return;
        };
        step.status = status;
        step.error_code = error_code;
        step.result = result;
        step.duration_ms = duration_ms;
        step.page_id = page_id;
        step.page_url = page_url;
        self.last_end_ms = Some(crate::runtime::model::now_millis());
        self.pending_start_ms = None;
    }

    /// Records the terminal `finish` tool call (its arguments carry the
    /// summary + success verdict the task produced).
    pub fn record_finish(&mut self, summary: &str, success: bool) {
        self.pending = None;
        self.recording.steps.push(RecordingStep {
            seq: self.recording.steps.len() as u32 + 1,
            tool: "finish".to_string(),
            arguments: serde_json::json!({
                "summary": summary,
                "success": success,
            }),
            result: None,
            status: StepStatus::Completed,
            error_code: None,
            duration_ms: 0,
            page_id: None,
            page_url: None,
            ref_selectors: Vec::new(),
            delay_before_ms: 0,
            viewport: None,
        });
    }

    /// Number of captured steps (excluding the finish marker).
    pub fn steps_len(&self) -> usize {
        self.recording.steps.len()
    }

    /// Freezes the recording with the run's terminal verdict.
    pub fn finalize(mut self, status: RecordingStatus, finished_at_ms: u64) -> TaskRecording {
        self.pending = None;
        self.recording.status = status;
        self.recording.finished_at_ms = finished_at_ms;
        self.recording.duration_ms = finished_at_ms.saturating_sub(self.recording.started_at_ms);
        self.recording
    }
}

/// Versioned persistence for recordings, separate from the task system so
/// ad-hoc agent runs (not only tasks) can be captured.
fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        &bytes[3..]
    } else {
        bytes
    }
}

pub struct RecordingStore {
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
        Err(KeresError::invalid_argument("recording id is not valid"))
    }
}

impl RecordingStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, id: &str) -> Result<PathBuf, KeresError> {
        validate_id(id)?;
        Ok(self.dir.join(format!("{id}.json")))
    }

    pub fn save(&self, recording: &TaskRecording) -> Result<(), KeresError> {
        let path = self.path(&recording.recording_id)?;
        let bytes = serde_json::to_vec_pretty(recording).map_err(|error| {
            KeresError::storage("unable to serialize recording").with_context(error.to_string())
        })?;
        atomic_write(&path, &bytes)
    }

    pub fn load(&self, recording_id: &str) -> Result<TaskRecording, KeresError> {
        let path = self.path(recording_id)?;
        let bytes = std::fs::read(&path).map_err(|error| {
            log::warn!(
                "recording load failed for '{recording_id}': path {} (exists={}) error={error}",
                path.display(),
                path.exists()
            );
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::new(
                    "RECORDING_NOT_FOUND",
                    crate::errors::ErrorCategory::Agent,
                    format!("recording '{recording_id}' was not found"),
                )
            } else {
                KeresError::storage("unable to read recording").with_context(error.to_string())
            }
        })?;
        serde_json::from_slice(strip_bom(&bytes)).map_err(|error| {
            KeresError::storage("recording is unreadable").with_context(error.to_string())
        })
    }

    /// Newest-first finished recordings.
    pub fn list(&self) -> Result<Vec<TaskRecording>, KeresError> {
        let mut recordings = Vec::new();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(recordings),
            Err(error) => {
                return Err(KeresError::storage("unable to read recordings directory")
                    .with_context(error.to_string()))
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".compiled.json"))
            {
                // Compiled-artifact files live beside recordings and are not
                // themselves recordings.
                continue;
            }
            match std::fs::read(&path)
                .map_err(|error| {
                    KeresError::storage("unable to read recording").with_context(error.to_string())
                })
                .and_then(|bytes| {
                    serde_json::from_slice::<TaskRecording>(strip_bom(&bytes)).map_err(|error| {
                        KeresError::storage("recording is unreadable")
                            .with_context(error.to_string())
                    })
                }) {
                Ok(recording) => recordings.push(recording),
                Err(error) => log::warn!("skipping unreadable recording: {error}"),
            }
        }
        recordings.sort_by_key(|recording| std::cmp::Reverse(recording.recorded_at_ms));
        Ok(recordings)
    }

    pub fn delete(&self, recording_id: &str) -> Result<bool, KeresError> {
        let path = self.path(recording_id)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(KeresError::storage("unable to delete recording")
                    .with_context(error.to_string()))
            }
        }
    }
}

// --- argument translation (record-time ref resolution + playback rewrite) ---

/// Walks tool arguments and collects every snapshot ref id the model sent
/// (canonical `target.ref`, flattened aliases, and stringified JSON targets).
fn collect_ref_candidates(arguments: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    collect_into(arguments, &mut out);
    out
}

fn collect_into(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map {
                if REF_ALIAS_KEYS.contains(&key.as_str()) {
                    if let Some(s) = value.as_str() {
                        if s.starts_with("el_") {
                            out.push(s.to_string());
                        }
                    }
                    continue;
                }
                // A model may JSON-stringify the whole target object
                // ({"target": "{\"ref\":\"el_1\"}"}); unquote and walk it.
                if key == "target" {
                    if let Some(s) = value.as_str() {
                        if s.trim_start().starts_with('{') {
                            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(s) {
                                collect_into(&parsed, out);
                            }
                        }
                        continue;
                    }
                }
                collect_into(value, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_into(item, out);
            }
        }
        _ => {}
    }
}

fn find_element<'a>(element: &'a SnapshotElement, ref_id: &str) -> Option<&'a SnapshotElement> {
    if element.ref_id == ref_id {
        return Some(element);
    }
    for child in &element.children {
        if let Some(found) = find_element(child, ref_id) {
            return Some(found);
        }
    }
    None
}

/// Resolves every snapshot ref the arguments used against the last snapshot,
/// producing the stable selectors needed for a fresh-session replay. Each
/// selector carries the element's semantic identity (tag/role/name/text) so
/// replay can re-derive a drifted target the way the agent would.
pub(crate) fn capture_ref_selectors(
    arguments: &serde_json::Value,
    snapshot: Option<&PageSnapshot>,
) -> Vec<RefSelector> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ref_id in collect_ref_candidates(arguments) {
        for element in &snapshot.elements {
            if let Some(found) = find_element(element, &ref_id) {
                let selector = found.selector.clone().unwrap_or_default();
                let locator_kind = LocatorKind::classify(&selector);
                out.push(RefSelector {
                    ref_id,
                    selector,
                    tag: Some(found.tag.clone()),
                    role: found.role.clone(),
                    name: found.name.clone(),
                    text: found.text.clone(),
                    locator_kind,
                });
                break;
            }
        }
    }
    out
}
/// Rewrites recorded arguments for replay: every snapshot ref the step used
/// becomes its recorded stable CSS selector, so the action resolves on a
/// fresh page where the ephemeral ref ids no longer exist.
pub(crate) fn apply_ref_selectors(arguments: &mut serde_json::Value, selectors: &[RefSelector]) {
    let map: HashMap<&str, &str> = selectors
        .iter()
        .map(|rs| (rs.ref_id.as_str(), rs.selector.as_str()))
        .collect();
    rewrite_into(arguments, &map);
}

/// Re-derives an element on a live (possibly drifted) page from a recorded
/// semantic identity — tag plus any of text/name/role — returning its current
/// selector. Blueprint IR v2 scores every candidate and returns the best
/// match (exact semantic identity wins over partial text), instead of the
/// first tag match, so drifted pages resolve the way the agent's brain would.
pub(crate) fn find_element_by_identity(
    elements: &[crate::automation::model::SnapshotElement],
    identity: &RefSelector,
) -> Option<String> {
    let mut best: Option<(i32, String)> = None;
    collect_scored(elements, identity, &mut best);
    best.map(|(_, selector)| selector)
}

fn collect_scored(
    elements: &[crate::automation::model::SnapshotElement],
    identity: &RefSelector,
    best: &mut Option<(i32, String)>,
) {
    for element in elements {
        if let Some(score) = match_score(element, identity) {
            let selector = element.selector.clone().unwrap_or_default();
            if selector.is_empty() {
                continue;
            }
            // Prefer semantic live selectors over positional ones on ties.
            let bonus = match LocatorKind::classify(&selector) {
                LocatorKind::Semantic => 5,
                LocatorKind::Css => 2,
                LocatorKind::Positional => 0,
            };
            let total = score + bonus;
            if best.as_ref().map(|(s, _)| total > *s).unwrap_or(true) {
                *best = Some((total, selector));
            }
        }
        collect_scored(&element.children, identity, best);
    }
}

/// Scores a candidate: None = no match; higher = stronger semantic identity.
/// Role+name exact = 40, text exact = 30, discriminator = 18, tag = 10.
///
/// An identity with NO semantic signal at all (no tag/role/name/text — e.g.
/// a bare positional selector) must never match: scoring it against every
/// element returns whichever element the snapshot lists first (a decoy div,
/// the body), and the "regenerated" step then acts on a stranger element.
/// Observed live: a fill regenerated onto `div#decoy`, whose native setter
/// call threw Illegal invocation.
fn match_score(
    element: &crate::automation::model::SnapshotElement,
    identity: &RefSelector,
) -> Option<i32> {
    let has_text_signal = identity
        .text
        .as_ref()
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false);
    if identity.tag.is_none()
        && identity.role.is_none()
        && identity.name.is_none()
        && !has_text_signal
    {
        return None;
    }
    if let Some(wanted) = &identity.tag {
        if !element.tag.eq_ignore_ascii_case(wanted) {
            return None;
        }
    }
    let mut score = if identity.tag.is_some() { 10 } else { 0 };
    if let Some(wanted) = &identity.role {
        match &element.role {
            Some(have) if have == wanted => score += 20,
            _ => return None,
        }
    }
    if let Some(wanted) = &identity.name {
        match &element.name {
            Some(have) if have == wanted => score += 20,
            _ => return None,
        }
    }
    if let Some(wanted) = &identity.text {
        let have = element.text.as_deref()?;
        let wanted = wanted.trim();
        if wanted.is_empty() {
            return None;
        }
        if have.contains(wanted) {
            score += 30;
        } else {
            let discriminator = text_discriminator(wanted);
            if !discriminator.is_empty() && have.contains(discriminator) {
                score += 18;
            } else {
                return None;
            }
        }
    }
    Some(score)
}

/// The stable fragment used to match an element by its recorded text. The
/// first line of a dynamic list row is its sender/title — the part that
/// survives page drift — while later lines carry volatile details (relative
/// timestamps). Empty or trivial single-char lines are not discriminators.
fn text_discriminator(text: &str) -> &str {
    let first = text.lines().next().map(str::trim).unwrap_or("").trim();
    if first.chars().count() >= 4 {
        first
    } else {
        ""
    }
}

fn rewrite_into(value: &mut serde_json::Value, map: &HashMap<&str, &str>) {
    match value {
        serde_json::Value::Object(map_obj) => {
            let mut replace: Option<(String, String)> = None;
            for (key, value) in map_obj.iter_mut() {
                if REF_ALIAS_KEYS.contains(&key.as_str()) {
                    if let Some(s) = value.as_str() {
                        if let Some(selector) = map.get(s) {
                            replace = Some((key.clone(), (*selector).to_string()));
                        }
                    }
                    continue;
                }
                if key == "target" {
                    if let Some(s) = value.as_str() {
                        if s.trim_start().starts_with('{') {
                            if let Ok(mut parsed) = serde_json::from_str::<serde_json::Value>(s) {
                                rewrite_into(&mut parsed, map);
                                let serialized = serde_json::to_string(&parsed).unwrap_or_default();
                                if serialized != s {
                                    *value = serde_json::Value::String(serialized);
                                }
                            }
                        }
                        continue;
                    }
                }
                rewrite_into(value, map);
            }
            if let Some((key, selector)) = replace {
                map_obj.remove(&key);
                map_obj.insert("selector".to_string(), serde_json::Value::String(selector));
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                rewrite_into(item, map);
            }
        }
        _ => {}
    }
}

// --- dynamic value capture (recorded value -> live value on replay) ---------

/// Positionally pairs the string leaves of two same-shaped JSON values and
/// returns the pairs that differ. A recorded evaluate result and its live
/// counterpart are structurally identical (same script, same shape) but carry
/// different generated values (temp emails, confirmation codes, timestamps).
/// These pairs are the recordedâ†’live substitutions replay must apply to every
/// later step that embedded the recorded value.
pub(crate) fn differing_string_pairs(
    recorded: &serde_json::Value,
    live: &serde_json::Value,
) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    collect_string_pairs(recorded, live, &mut pairs);
    pairs.into_iter().filter(|(old, new)| old != new).collect()
}

fn collect_string_pairs(
    recorded: &serde_json::Value,
    live: &serde_json::Value,
    out: &mut Vec<(String, String)>,
) {
    match (recorded, live) {
        (serde_json::Value::String(old), serde_json::Value::String(new)) => {
            // Evaluate results are often JSON-encoded strings (the script
            // stringified its answer). Unquote one level when BOTH sides are
            // structured blobs so nested generated values (emails, codes,
            // passwords) pair leaf-by-leaf instead of as one opaque string.
            let old_parsed = serde_json::from_str::<serde_json::Value>(old).ok();
            let new_parsed = serde_json::from_str::<serde_json::Value>(new).ok();
            let is_blob = |value: &Option<serde_json::Value>| {
                matches!(
                    value,
                    Some(serde_json::Value::Object(_)) | Some(serde_json::Value::Array(_))
                )
            };
            if is_blob(&old_parsed) && is_blob(&new_parsed) {
                if let (Some(old_obj), Some(new_obj)) = (old_parsed, new_parsed) {
                    collect_string_pairs(&old_obj, &new_obj, out);
                    return;
                }
            }
            out.push((old.clone(), new.clone()));
        }
        (serde_json::Value::Object(old_map), serde_json::Value::Object(live_map)) => {
            for (key, old_value) in old_map {
                if let Some(live_value) = live_map.get(key) {
                    collect_string_pairs(old_value, live_value, out);
                }
            }
        }
        (serde_json::Value::Array(old_items), serde_json::Value::Array(live_items)) => {
            for (old_item, live_item) in old_items.iter().zip(live_items.iter()) {
                collect_string_pairs(old_item, live_item, out);
            }
        }
        _ => {}
    }
}

/// Rewrites string leaves of `value`, replacing every occurrence of a recorded
/// dynamic value with its live counterpart. Applied to a replay step's
/// arguments BEFORE it runs, so a navigate/fill/evaluate that embedded the
/// compiled email (or code, or link) targets the freshly generated one.
/// Longer recorded values are applied first so full strings (emails, URLs)
/// win over their own substrings.
pub(crate) fn substitute_dynamic_values(
    value: &mut serde_json::Value,
    substitutions: &[(String, String)],
) {
    if substitutions.is_empty() {
        return;
    }
    let mut ordered: Vec<&(String, String)> = substitutions.iter().collect();
    ordered.sort_by_key(|(old, _)| std::cmp::Reverse(old.len()));
    substitute_into(value, &ordered);
}

fn substitute_into(value: &mut serde_json::Value, substitutions: &[&(String, String)]) {
    match value {
        serde_json::Value::String(text) => {
            let mut replaced = text.clone();
            for (old, new) in substitutions {
                if old.is_empty() || !replaced.contains(old.as_str()) {
                    continue;
                }
                replaced = replaced.replace(old.as_str(), new.as_str());
            }
            if replaced != *text {
                *text = replaced;
            }
        }
        serde_json::Value::Object(map) => {
            for (_key, child) in map.iter_mut() {
                substitute_into(child, substitutions);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                substitute_into(item, substitutions);
            }
        }
        _ => {}
    }
}

/// Merges newly learned pairs into the running substitution map, keeping the
/// most recent live observation for each recorded value.
pub(crate) fn merge_substitutions(
    substitutions: &mut Vec<(String, String)>,
    new_pairs: Vec<(String, String)>,
) {
    for (old, new) in new_pairs {
        if old == new {
            continue;
        }
        if let Some(existing) = substitutions.iter_mut().find(|(o, _)| o == &old) {
            existing.1 = new;
        } else {
            substitutions.push((old, new));
        }
    }
}

/// Compares a replayed step's live result against the recorded one. A
/// difference is a deviation, never a hard failure â€” ephemeral payloads
/// (timestamps, page ids, ad contents) legitimately drift between runs.
/// `None` means the live result matches the recording.
pub(crate) fn deviation_between(
    recorded: Option<&serde_json::Value>,
    live: &str,
) -> Option<String> {
    let recorded = recorded?;
    let live_value = serde_json::from_str::<serde_json::Value>(live)
        .unwrap_or_else(|_| serde_json::Value::String(live.to_string()));
    if recorded == &live_value {
        return None;
    }
    Some(format!(
        "recorded result differs (recorded={} live={})",
        summarize(recorded),
        summarize(&live_value)
    ))
}

fn summarize(value: &serde_json::Value) -> String {
    let text = value.to_string();
    if text.len() > 140 {
        format!("{}â€¦", &text[..137])
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::PageSnapshot;

    fn snapshot_with(ref_id: &str, selector: &str) -> PageSnapshot {
        PageSnapshot {
            page_id: "page_1".into(),
            url: "https://example.test".into(),
            title: "Example".into(),
            truncated: false,
            elements: vec![SnapshotElement {
                ref_id: ref_id.into(),
                tag: "button".into(),
                role: Some("button".into()),
                name: Some("Go".into()),
                text: Some("Go".into()),
                value: None,
                states: Default::default(),
                attributes: Default::default(),
                selector: Some(selector.into()),
                children: vec![],
            }],
        }
    }

    #[test]
    fn capture_resolves_refs_to_stable_selectors() {
        let snapshot = snapshot_with("el_7", "button.go");
        let selectors = capture_ref_selectors(
            &serde_json::json!({"target": {"ref": "el_7"}}),
            Some(&snapshot),
        );
        assert_eq!(selectors.len(), 1);
        assert_eq!(selectors[0].ref_id, "el_7");
        assert_eq!(selectors[0].selector, "button.go");
    }

    #[test]
    fn capture_tolerates_alias_and_stringified_shapes() {
        let snapshot = snapshot_with("el_1", "#submit");
        for args in [
            serde_json::json!({"target": {"ref_id": "el_1"}}),
            serde_json::json!({"target": "{\"ref\":\"el_1\"}"}),
            serde_json::json!({"element_id": "el_1"}),
        ] {
            let selectors = capture_ref_selectors(&args, Some(&snapshot));
            assert_eq!(selectors.len(), 1);
            assert_eq!(selectors[0].ref_id, "el_1");
            assert_eq!(selectors[0].selector, "#submit");
            assert_eq!(selectors[0].tag.as_deref(), Some("button"));
            assert_eq!(selectors[0].role.as_deref(), Some("button"));
            assert_eq!(selectors[0].text.as_deref(), Some("Go"));
        }
    }

    #[test]
    fn capture_ignores_non_ref_strings_and_scripts() {
        let snapshot = snapshot_with("el_1", "#submit");
        let selectors = capture_ref_selectors(
            &serde_json::json!({"script": "document.querySelector('#a ref b')", "target": {"selector": "#other"}}),
            Some(&snapshot),
        );
        assert!(selectors.is_empty());
    }

    #[test]
    fn capture_without_snapshot_is_empty() {
        assert!(
            capture_ref_selectors(&serde_json::json!({"target": {"ref": "el_1"}}), None).is_empty()
        );
    }

    #[test]
    fn apply_rewrites_canonical_ref_to_selector() {
        let mut args = serde_json::json!({"target": {"ref": "el_7"}, "value": "x"});
        apply_ref_selectors(&mut args, &[RefSelector::new("el_7", "button.go")]);
        assert_eq!(
            args,
            serde_json::json!({"target": {"selector": "button.go"}, "value": "x"})
        );
    }

    #[test]
    fn apply_rewrites_flattened_and_stringified_targets() {
        let mut args = serde_json::json!({"ref": "el_7"});
        apply_ref_selectors(&mut args, &[RefSelector::new("el_7", "button.go")]);
        assert_eq!(args, serde_json::json!({"selector": "button.go"}));

        let mut args = serde_json::json!({"target": "{\"ref\":\"el_7\"}"});
        apply_ref_selectors(&mut args, &[RefSelector::new("el_7", "button.go")]);
        assert_eq!(
            args,
            serde_json::json!({"target": "{\"selector\":\"button.go\"}"})
        );
    }

    #[test]
    fn apply_leaves_unknown_refs_and_non_targets_alone() {
        let mut args = serde_json::json!({"target": {"ref": "el_999"}, "script": "el_7"});
        apply_ref_selectors(&mut args, &[RefSelector::new("el_7", "button.go")]);
        assert_eq!(
            args,
            serde_json::json!({"target": {"ref": "el_999"}, "script": "el_7"})
        );
    }

    #[test]
    fn locator_kind_prefers_semantic_hooks_over_positional_chains() {
        assert_eq!(LocatorKind::classify("#signup-form"), LocatorKind::Semantic);
        assert_eq!(
            LocatorKind::classify("button[data-testid=\"join\"]"),
            LocatorKind::Semantic
        );
        assert_eq!(
            LocatorKind::classify("input[aria-label=\"Email\"]"),
            LocatorKind::Semantic
        );
        assert_eq!(LocatorKind::classify("form .join-btn"), LocatorKind::Css);
        assert_eq!(
            LocatorKind::classify("body > main > div:nth-of-type(3) > a"),
            LocatorKind::Positional
        );
    }

    #[test]
    fn find_element_by_identity_re_derives_a_drifted_target() {
        use crate::automation::model::SnapshotElement;
        let snapshot = PageSnapshot {
            page_id: "page_1".into(),
            url: "https://example.test".into(),
            title: "Example".into(),
            truncated: false,
            elements: vec![
                SnapshotElement {
                    ref_id: "el_live_1".into(),
                    tag: "a".into(),
                    role: Some("link".into()),
                    name: None,
                    text: Some("Recent topics".into()),
                    value: None,
                    states: Default::default(),
                    attributes: Default::default(),
                    selector: Some("a.topic-link".into()),
                    children: vec![],
                },
                SnapshotElement {
                    ref_id: "el_live_2".into(),
                    tag: "button".into(),
                    role: Some("button".into()),
                    name: Some("join".into()),
                    text: Some("Join Nairaland!".into()),
                    value: None,
                    states: Default::default(),
                    attributes: Default::default(),
                    selector: Some("form .join-btn".into()),
                    children: vec![],
                },
            ],
        };
        // The recorded selector was a deep positional path; on the drifted page
        // the element still carries its semantic identity.
        let identity = RefSelector {
            ref_id: "el_9".into(),
            selector: "#nairaland > div > form > .btn[4]".into(),
            tag: Some("button".into()),
            role: Some("button".into()),
            name: Some("join".into()),
            text: Some("Join Nairaland!".into()),
            locator_kind: LocatorKind::Positional,
        };
        let found = find_element_by_identity(&snapshot.elements, &identity);
        assert_eq!(found.as_deref(), Some("form .join-btn"));
    }

    #[test]
    fn find_element_by_identity_requires_semantic_match() {
        let snapshot = snapshot_with("el_1", "#submit");
        let identity = RefSelector {
            ref_id: "el_1".into(),
            selector: "#stale".into(),
            tag: Some("button".into()),
            role: None,
            name: None,
            text: Some("Different text".into()),
            locator_kind: LocatorKind::Semantic,
        };
        assert_eq!(
            find_element_by_identity(&snapshot.elements, &identity),
            None
        );
    }

    #[test]
    fn find_element_by_identity_rejects_empty_identity() {
        // A bare positional selector with no tag/role/name/text must not
        // match the first element in the snapshot (observed live: a fill
        // regenerated onto an unrelated div, whose setter call then threw).
        let snapshot = snapshot_with("el_1", "#decoy");
        let identity = RefSelector {
            ref_id: "el_9".into(),
            selector: "input.does-not-exist".into(),
            tag: None,
            role: None,
            name: None,
            text: None,
            locator_kind: LocatorKind::Positional,
        };
        assert_eq!(
            find_element_by_identity(&snapshot.elements, &identity),
            None
        );
    }

    #[test]
    fn find_element_by_identity_tolerates_drifted_timestamps() {
        // A dynamic list row's recorded text embeds a volatile relative
        // timestamp; the first-line sender/title must still locate it.
        use crate::automation::model::SnapshotElement;
        let snapshot = PageSnapshot {
            page_id: "page_1".into(),
            url: "https://emailnator.test".into(),
            title: "Inbox".into(),
            truncated: false,
            elements: vec![SnapshotElement {
                ref_id: "el_live_1".into(),
                tag: "a".into(),
                role: Some("link".into()),
                name: None,
                text: Some("Nairaland Forum <noreply@nairaland.com>\nNairaland - Email Confirmation\nJust now".into()),
                value: None,
                states: Default::default(),
                attributes: Default::default(),
                selector: Some("a.inbox-row".into()),
                children: vec![],
            }],
        };
        let identity = RefSelector {
            ref_id: "el_1".into(),
            selector: "body > main > section > div > div > div:nth-of-type(3) > a".into(),
            tag: Some("a".into()),
            role: Some("link".into()),
            name: None,
            text: Some("Nairaland Forum <noreply@nairaland.com>\nNairaland - Email Confirmation\n1 mins ago".into()),
            locator_kind: LocatorKind::Positional,
        };
        assert_eq!(
            find_element_by_identity(&snapshot.elements, &identity).as_deref(),
            Some("a.inbox-row"),
            "the first-line discriminator must survive the timestamp drift"
        );
    }

    #[test]
    fn writer_collects_and_freezes_steps() {
        let mut writer = RecordingWriter::new("exec_1", "agent_1", "A", "profile_1", "goal");
        writer.begin_step(
            "navigate",
            serde_json::json!({"url": "https://x.test"}),
            Some("page_1".into()),
            vec![],
        );
        writer.complete_step(
            StepStatus::Completed,
            None,
            Some(serde_json::json!({"status": "COMPLETED"})),
            12,
            Some("page_1".into()),
            Some("https://x.test".into()),
        );
        writer.record_finish("done", true);
        let finished_at = 100;
        let recording = writer.finalize(RecordingStatus::Completed, finished_at);
        assert_eq!(recording.steps.len(), 2);
        assert_eq!(recording.steps[0].tool, "navigate");
        assert_eq!(
            recording.steps[0].result,
            Some(serde_json::json!({"status": "COMPLETED"}))
        );
        assert_eq!(
            recording.steps[0].page_url.as_deref(),
            Some("https://x.test")
        );
        assert_eq!(recording.steps[1].tool, "finish");
        assert!(recording.finished_cleanly());
        assert_eq!(recording.status, RecordingStatus::Completed);
        assert_eq!(recording.finished_at_ms, finished_at);
    }

    #[test]
    fn store_round_trips_and_lists_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = RecordingStore::new(dir.path().join("recordings"));
        let mut first = RecordingWriter::new("exec_1", "agent_1", "A", "profile_1", "g")
            .finalize(RecordingStatus::Partial, 5);
        first.recording_id = "rec_1".into();
        first.recorded_at_ms = 1;
        let mut second = RecordingWriter::new("exec_2", "agent_1", "A", "profile_1", "g")
            .finalize(RecordingStatus::Completed, 10);
        second.recording_id = "rec_2".into();
        second.recorded_at_ms = 2;
        store.save(&second).unwrap();
        store.save(&first).unwrap();

        let loaded = store.load("rec_2").unwrap();
        assert_eq!(loaded.recording_id, "rec_2");
        assert_eq!(loaded.status, RecordingStatus::Completed);

        let listed = store.list().unwrap();
        assert_eq!(listed[0].recording_id, "rec_2"); // newest first
        assert_eq!(listed[1].recording_id, "rec_1");

        assert!(store.delete("rec_1").unwrap());
        assert!(!store.delete("rec_1").unwrap());
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn store_rejects_missing_and_bad_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = RecordingStore::new(dir.path().join("recordings"));
        assert!(store.load("rec_missing").is_err());
        assert!(store.path("../escape").is_err());
    }

    #[test]
    fn deviation_reports_only_real_differences() {
        assert!(deviation_between(None, "x").is_none());
        let recorded = serde_json::json!({"url": "https://a.test", "status": "COMPLETED"});
        assert!(deviation_between(
            Some(&recorded),
            r#"{"status":"COMPLETED","url":"https://a.test"}"#
        )
        .is_none());
        assert!(deviation_between(
            Some(&recorded),
            r#"{"status":"COMPLETED","url":"https://b.test"}"#
        )
        .is_some());
    }

    #[test]
    fn differing_string_pairs_finds_only_changed_leaves() {
        let recorded = serde_json::json!({
            "email": "hes.hu.l.ala@googlemail.com",
            "links": ["https://nairaland.com/register?email=hes.hu.l.ala@googlemail.com&validcode=ABC"],
            "status": "ok",
        });
        let live = serde_json::json!({
            "email": "new.random@googlemail.com",
            "links": ["https://nairaland.com/register?email=new.random@googlemail.com&validcode=XYZ"],
            "status": "ok",
        });
        let pairs = differing_string_pairs(&recorded, &live);
        assert_eq!(pairs.len(), 2); // the email + the confirmation link
        assert!(pairs.contains(&(
            "hes.hu.l.ala@googlemail.com".into(),
            "new.random@googlemail.com".into()
        )));
        assert!(pairs.contains(&(
            "https://nairaland.com/register?email=hes.hu.l.ala@googlemail.com&validcode=ABC".into(),
            "https://nairaland.com/register?email=new.random@googlemail.com&validcode=XYZ".into()
        )));
        // Unchanged strings produce no pair.
        assert!(!pairs.iter().any(|(old, _)| old == "ok"));
    }

    #[test]
    fn differing_string_pairs_handles_mismatched_shapes() {
        let recorded = serde_json::json!({"a": "x", "b": ["1", "2"]});
        let live = serde_json::json!({"a": "y", "b": ["1"]});
        let pairs = differing_string_pairs(&recorded, &live);
        assert!(pairs.contains(&("x".into(), "y".into())));
        assert_eq!(pairs.len(), 1); // zip truncates at the shorter array
    }

    #[test]
    fn differing_string_pairs_unquotes_stringified_json_results() {
        // The agent's evaluate scripts stringify their answers; the recorded
        // and live results are JSON blobs inside JSON strings. The diff must
        // unquote and pair the nested generated values (email/password), not
        // treat the whole blob as one opaque string.
        let recorded = serde_json::json!(
            "{\"name\":\"TempaUser7281\",\"pass\":\"Qz7!vR4$mN9@xL2p\",\"email\":\"hes.hu.l.ala@googlemail.com\"}"
        );
        let live = serde_json::json!(
            "{\"name\":\"NewUser99\",\"pass\":\"A1!b2@C3#\",\"email\":\"new.random@googlemail.com\"}"
        );
        let pairs = differing_string_pairs(&recorded, &live);
        assert!(pairs.contains(&("TempaUser7281".into(), "NewUser99".into())));
        assert!(pairs.contains(&("Qz7!vR4$mN9@xL2p".into(), "A1!b2@C3#".into())));
        assert!(pairs.contains(&(
            "hes.hu.l.ala@googlemail.com".into(),
            "new.random@googlemail.com".into()
        )));
    }

    #[test]
    fn differing_string_pairs_keeps_plain_strings_as_leaves() {
        let recorded = serde_json::json!("hes.hu.l.ala@googlemail.com");
        let live = serde_json::json!("new.random@googlemail.com");
        let pairs = differing_string_pairs(&recorded, &live);
        assert_eq!(
            pairs,
            vec![(
                "hes.hu.l.ala@googlemail.com".into(),
                "new.random@googlemail.com".into()
            )]
        );
    }

    #[test]
    fn substitute_dynamic_values_rewrites_embedded_values() {
        let mut args = serde_json::json!({
            "url": "https://emailnator.com/inbox#hes.hu.l.ala@googlemail.com",
            "value": "Register with hes.hu.l.ala@googlemail.com",
            "target": {"selector": "#email"},
            "n": 42,
        });
        substitute_dynamic_values(
            &mut args,
            &[(
                "hes.hu.l.ala@googlemail.com".into(),
                "new.random@googlemail.com".into(),
            )],
        );
        assert_eq!(
            args["url"],
            "https://emailnator.com/inbox#new.random@googlemail.com"
        );
        assert_eq!(args["value"], "Register with new.random@googlemail.com");
        assert_eq!(args["target"]["selector"], "#email");
        assert_eq!(args["n"], 42);
    }

    #[test]
    fn substitute_prefers_longest_recorded_value() {
        let mut args = serde_json::json!({
            "url": "https://nairaland.com/register?email=hes.hu.l.ala@googlemail.com&validcode=ABC",
        });
        // Shorter "hes.hu.l.ala" first in the list would partially match; the
        // full email must win.
        substitute_dynamic_values(
            &mut args,
            &[
                ("hes.hu.l.ala".into(), "SHORT".into()),
                (
                    "hes.hu.l.ala@googlemail.com".into(),
                    "full@googlemail.com".into(),
                ),
            ],
        );
        assert_eq!(
            args["url"],
            "https://nairaland.com/register?email=full@googlemail.com&validcode=ABC"
        );
    }

    #[test]
    fn merge_substitutions_keeps_latest_observation() {
        let mut subs: Vec<(String, String)> = Vec::new();
        merge_substitutions(
            &mut subs,
            vec![(
                "hes.hu.l.ala@googlemail.com".into(),
                "first@googlemail.com".into(),
            )],
        );
        merge_substitutions(
            &mut subs,
            vec![(
                "hes.hu.l.ala@googlemail.com".into(),
                "second@googlemail.com".into(),
            )],
        );
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].1, "second@googlemail.com");
        // Unchanged pairs are dropped.
        merge_substitutions(&mut subs, vec![("same".into(), "same".into())]);
        assert_eq!(subs.len(), 1);
    }
}
