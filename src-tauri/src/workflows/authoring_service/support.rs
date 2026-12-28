//! Shared types and pure helpers for the workflow authoring service (ADR-100).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::McpAccessPreset;
use crate::errors::{ErrorCategory, KeresError};
use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
use crate::workflows::authority::WorkflowAuthority;
use crate::workflows::model::{
    WorkflowDefinition, WorkflowRequirements, WorkflowSettings, WorkflowVariable,
};

pub const AUTHORING_EVENT_CHANNEL: &str = "workflow-authoring://event";
pub const DRAFT_SCHEMA_VERSION: u32 = 1;
pub const MAX_DRAFT_STEPS: usize = 200;
pub const MAX_STEP_VALUE_CHARS: usize = 50_000;
pub const MAX_FILE_READ_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_FILE_WRITE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_JOBS: usize = 32;
pub const PROOF_META_KEY: &str = "authoringProof";

pub type AuthoringEventSink = std::sync::Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DraftOwner {
    /// "ui" | "mcp"
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureBinding {
    pub driver: String,
    pub session_id: String,
    pub page_id: String,
    pub status: String,
    pub profile_id: String,
    pub start_url: Option<String>,
    pub started_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowDraft {
    #[serde(default = "default_draft_schema")]
    pub schema_version: u32,
    pub draft_id: String,
    pub workspace_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<String>,
    pub owner: DraftOwner,
    #[serde(default)]
    pub modes_used: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_workflow_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_revision: Option<u32>,
    #[serde(default)]
    pub steps: Vec<HumanStep>,
    #[serde(default)]
    pub variables: Vec<WorkflowVariable>,
    #[serde(default)]
    pub settings: WorkflowSettings,
    #[serde(default)]
    pub requirements: WorkflowRequirements,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_draft: Option<crate::watch::model::WatchTrigger>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<WorkflowAuthority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<CaptureBinding>,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_workflow_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_revision: Option<u32>,
}

fn default_draft_schema() -> u32 {
    DRAFT_SCHEMA_VERSION
}

impl WorkflowDraft {
    pub fn add_mode(&mut self, mode: &str) {
        if !self.modes_used.iter().any(|used| used == mode) {
            self.modes_used.push(mode.to_string());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthoringJob {
    pub job_id: String,
    pub kind: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_id: Option<String>,
    #[serde(default)]
    pub progress: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StepProof {
    /// captured_live | live_verified | dry_run_verified | declared | unverified
    pub level: String,
    /// ui | mcp | capture
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub verified_at_ms: u64,
}

#[derive(Debug, Clone)]
pub struct CallCtx {
    pub is_mcp: bool,
    pub connection_id: Option<String>,
    pub client_label: Option<String>,
    pub preset: McpAccessPreset,
}

impl CallCtx {
    pub fn ui() -> Self {
        Self {
            is_mcp: false,
            connection_id: None,
            client_label: None,
            preset: McpAccessPreset::FullyAutomate,
        }
    }

    pub fn from_args(args: &Value) -> Self {
        let connection = args
            .get("_connectionId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let Some(connection_id) = connection else {
            return Self::ui();
        };
        let client_label = args
            .get("_clientLabel")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let preset = match args.get("_preset").and_then(Value::as_str) {
            Some("observe_only") => McpAccessPreset::ObserveOnly,
            Some("fully_automate") => McpAccessPreset::FullyAutomate,
            _ => McpAccessPreset::BrowseAndInteract,
        };
        Self {
            is_mcp: true,
            connection_id: Some(connection_id),
            client_label,
            preset,
        }
    }

    pub fn owner(&self) -> DraftOwner {
        if self.is_mcp {
            DraftOwner {
                kind: "mcp".to_string(),
                connection_id: self.connection_id.clone(),
                client_label: self.client_label.clone(),
            }
        } else {
            DraftOwner {
                kind: "ui".to_string(),
                connection_id: None,
                client_label: None,
            }
        }
    }

    pub fn authority(&self, profile_id: Option<&str>, allow_ai: bool) -> WorkflowAuthority {
        if self.is_mcp {
            WorkflowAuthority::mcp(
                self.connection_id.as_deref().unwrap_or("mcp"),
                self.client_label.as_deref(),
                self.preset,
                profile_id,
                allow_ai,
            )
        } else {
            WorkflowAuthority::ui()
        }
    }
}

pub(crate) fn new_id(prefix: &str) -> String {
    let now = crate::runtime::model::now_millis();
    let rand = rand::random::<u32>();
    format!("{prefix}_{now}_{rand:08x}")
}

pub(crate) fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, KeresError> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| invalid(format!("{key} is required")))
}

pub(crate) fn invalid(message: impl Into<String>) -> KeresError {
    KeresError::new("IPC_INVALID_ARGUMENT", ErrorCategory::Agent, message.into())
}

pub(crate) fn lock_error() -> KeresError {
    KeresError::internal("workflow authoring state lock is poisoned")
}

pub(crate) fn parse_vars(value: Option<&Value>) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    if let Some(map) = value.and_then(Value::as_object) {
        for (key, value) in map {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            vars.insert(key.clone(), text);
        }
    }
    vars
}

const STEP_TOP_LEVEL_FIELDS: &[&str] = &[
    "seq",
    "kind",
    "label",
    "selector",
    "locator",
    "tag",
    "role",
    "name",
    "text",
    "value",
    "url",
    "variable",
    "attribute",
    "key",
    "condition",
    "resilience",
    "frameSelector",
    "frame_selector",
    "pageUrl",
    "page_url",
    "meta",
    "transform",
    "script",
    "runRecording",
    "run_recording",
    "dynamic",
    "alert",
];

/// Returns human-readable warnings for unknown top-level step fields. Unknown
/// fields are still ignored by serde for compatibility, but clients get a
/// precise list instead of silent data loss.
pub(crate) fn step_field_warnings(value: &Value) -> Vec<String> {
    let Some(object) = value.as_object() else {
        return Vec::new();
    };
    let unknown: Vec<String> = object
        .keys()
        .filter(|key| !STEP_TOP_LEVEL_FIELDS.contains(&key.as_str()))
        .map(|key| key.clone())
        .collect();
    if unknown.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "unknown step field(s) ignored: {}; known fields: {}",
        unknown.join(", "),
        STEP_TOP_LEVEL_FIELDS.join(", ")
    )]
}

fn canonicalize_step_object(object: &mut serde_json::Map<String, Value>) {
    for (from, to) in [
        ("frame_selector", "frameSelector"),
        ("page_url", "pageUrl"),
        ("run_recording", "runRecording"),
    ] {
        if let Some(value) = object.remove(from) {
            object.entry(to.to_string()).or_insert(value);
        }
    }
}

/// Parse a client step object. Server-owned proof metadata is stripped and
/// the sequence number is assigned by the service.
pub(crate) fn parse_step(value: Value) -> Result<HumanStep, KeresError> {
    let mut object = value
        .as_object()
        .cloned()
        .ok_or_else(|| invalid("step must be an object"))?;
    object.entry("seq".to_string()).or_insert_with(|| json!(0));
    canonicalize_step_object(&mut object);
    object
        .entry("meta".to_string())
        .or_insert_with(|| json!({}));
    // Clients cannot set proof metadata (server-owned).
    if let Some(meta) = object.get_mut("meta").and_then(Value::as_object_mut) {
        meta.remove(PROOF_META_KEY);
        meta.remove("proof");
        meta.remove("verified");
    }
    let mut step: HumanStep = serde_json::from_value(Value::Object(object))
        .map_err(|error| invalid(format!("invalid step: {error}")))?;
    strip_proof(&mut step);
    Ok(step)
}

pub(crate) fn parse_steps(value: &Value) -> Result<Vec<HumanStep>, KeresError> {
    let array = value
        .as_array()
        .ok_or_else(|| invalid("steps must be an array"))?;
    let mut steps = Vec::with_capacity(array.len());
    for item in array {
        steps.push(parse_step(item.clone())?);
    }
    normalize_step_seqs(&mut steps);
    Ok(steps)
}

pub(crate) fn apply_step_patch(step: &mut HumanStep, patch: Value) -> Result<(), KeresError> {
    let patch = patch
        .as_object()
        .ok_or_else(|| invalid("patch must be an object"))?;
    let mut current = serde_json::to_value(&*step)
        .map_err(|error| invalid(format!("unable to read step: {error}")))?;
    let Some(object) = current.as_object_mut() else {
        return Err(invalid("step is not an object"));
    };
    for (key, value) in patch {
        if key == "seq" || key == "meta" {
            continue;
        }
        object.insert(key.clone(), value.clone());
    }
    if let Some(meta_patch) = patch.get("meta").and_then(Value::as_object) {
        let meta = object
            .entry("meta".to_string())
            .or_insert_with(|| json!({}));
        if let Some(meta_map) = meta.as_object_mut() {
            for (key, value) in meta_patch {
                if key == PROOF_META_KEY || key == "proof" || key == "verified" {
                    continue;
                }
                if let Some(text) = value.as_str() {
                    meta_map.insert(key.clone(), json!(text));
                } else {
                    meta_map.insert(key.clone(), json!(value.to_string()));
                }
            }
        }
    }
    let mut patched: HumanStep = serde_json::from_value(current)
        .map_err(|error| invalid(format!("invalid step patch: {error}")))?;
    strip_proof(&mut patched);
    *step = patched;
    Ok(())
}

pub(crate) fn normalize_step_seqs(steps: &mut [HumanStep]) {
    for (index, step) in steps.iter_mut().enumerate() {
        step.seq = (index + 1) as u32;
    }
}

pub(crate) fn strip_proof(step: &mut HumanStep) {
    step.meta.remove(PROOF_META_KEY);
    step.meta.remove("proof");
}

pub(crate) fn set_proof(step: &mut HumanStep, proof: &StepProof) -> Result<(), KeresError> {
    let text = serde_json::to_string(proof)
        .map_err(|error| KeresError::internal(format!("unable to encode step proof: {error}")))?;
    step.meta.insert(PROOF_META_KEY.to_string(), text);
    Ok(())
}

pub(crate) fn read_proof(step: &HumanStep) -> Option<StepProof> {
    let raw = step.meta.get(PROOF_META_KEY)?;
    serde_json::from_str(raw).ok()
}

pub(crate) fn step_content_hash(step: &HumanStep) -> String {
    let mut clone = step.clone();
    strip_proof(&mut clone);
    crate::human::script::hash_output(&serde_json::to_string(&clone).unwrap_or_default())
}

pub(crate) fn step_proofs(steps: &[HumanStep]) -> Vec<Value> {
    steps
        .iter()
        .map(|step| {
            let proof = read_proof(step);
            json!({
                "seq": step.seq,
                "kind": step.kind,
                "proof": proof,
                "verified": proof.as_ref().is_some_and(|proof| {
                    matches!(proof.level.as_str(), "captured_live" | "live_verified" | "dry_run_verified")
                }),
            })
        })
        .collect()
}

pub(crate) fn unverified_steps(steps: &[HumanStep]) -> Vec<u32> {
    steps
        .iter()
        .filter(|step| {
            read_proof(step)
                .map(|proof| {
                    !matches!(
                        proof.level.as_str(),
                        "captured_live" | "live_verified" | "dry_run_verified"
                    )
                })
                .unwrap_or(true)
        })
        .map(|step| step.seq)
        .collect()
}

pub(crate) fn produced_variables(step: &HumanStep) -> Vec<String> {
    let mut out = Vec::new();
    if matches!(
        step.kind,
        HumanStepKind::Extract
            | HumanStepKind::Ai
            | HumanStepKind::Read
            | HumanStepKind::SetVariable
    ) {
        if let Some(raw) = step.variable.as_deref() {
            for part in raw.split(',') {
                let name = part.trim();
                if !name.is_empty() {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

pub(crate) fn consumed_variables(step: &HumanStep) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_templates = |text: &str| {
        let mut rest = text;
        while let Some(open) = rest.find("{{") {
            rest = &rest[open + 2..];
            let Some(close) = rest.find("}}") else { break };
            for part in rest[..close].split(',') {
                let name = part.trim();
                if !name.is_empty() && !out.iter().any(|existing: &String| existing == name) {
                    out.push(name.to_string());
                }
            }
            rest = &rest[close + 2..];
        }
    };
    for text in [&step.value, &step.url, &step.key].into_iter().flatten() {
        push_templates(text);
    }
    for (key, value) in &step.meta {
        if !key.starts_with("_") {
            push_templates(value);
        }
    }
    out
}

pub(crate) fn bounded_vars_json(vars: &HashMap<String, String>) -> Option<String> {
    if vars.is_empty() {
        return None;
    }
    let mut map: BTreeMap<&String, String> = BTreeMap::new();
    for (key, value) in vars {
        map.insert(key, value.chars().take(500).collect());
    }
    serde_json::to_string(&map)
        .ok()
        .map(|text| text.chars().take(4_000).collect())
}

pub(crate) fn redact_workflow(mut workflow: WorkflowDefinition) -> WorkflowDefinition {
    for step in &mut workflow.steps {
        if step.value.is_some() {
            step.value = Some("[redacted]".to_string());
        }
        if let Some(values) = step.meta.get_mut("values") {
            *values = "[redacted]".to_string();
        }
        if let Some(proof) = read_proof(step) {
            if proof.output.is_some() {
                let mut redacted = proof;
                redacted.output = Some("[redacted]".to_string());
                let _ = set_proof(step, &redacted);
            }
        }
    }
    workflow
}

pub(crate) fn workflow_summary(workflow: &WorkflowDefinition) -> Value {
    json!({
        "workflowId": workflow.workflow_id,
        "recordingId": workflow.workflow_id,
        "name": workflow.name,
        "goal": workflow.goal,
        "revision": workflow.revision,
        "sourceKind": workflow.source.kind,
        "source": workflow.source,
        "steps": workflow.steps.len(),
        "variables": workflow.variables.iter().map(|v| v.name.clone()).collect::<Vec<_>>(),
        "warnings": workflow.warnings,
        "defaultProfileId": workflow.default_profile_id,
        "authority": workflow.authority,
        "updatedAtMs": workflow.updated_at_ms,
        "createdAtMs": workflow.created_at_ms,
        "proofs": step_proofs(&workflow.steps),
    })
}

pub(crate) fn draft_as_recording(draft: &WorkflowDraft) -> HumanRecording {
    HumanRecording {
        schema_version: 2,
        recording_id: draft.draft_id.clone(),
        name: draft.name.clone(),
        profile_id: draft.profile_id.clone().unwrap_or_default(),
        engine: draft.requirements.engine.clone(),
        status: "completed".to_string(),
        created_at_ms: draft.created_at_ms,
        updated_at_ms: draft.updated_at_ms,
        duration_ms: 0,
        steps: draft.steps.clone(),
        ai_fix_budget: draft.settings.ai_fix_budget,
        warnings: draft.warnings.clone(),
    }
}

pub(crate) fn single_step_recording(draft: &WorkflowDraft, step: &HumanStep) -> HumanRecording {
    let mut recording = draft_as_recording(draft);
    let mut one = step.clone();
    one.seq = 1;
    recording.steps = vec![one];
    recording
}

pub(crate) fn draft_needs_browser(
    draft: &WorkflowDraft,
    resolve: &dyn Fn(&str) -> Option<HumanRecording>,
) -> bool {
    crate::human::recording::recording_requires_live_page(&draft_as_recording(draft), resolve)
}

pub(crate) fn step_needs_browser(draft: &WorkflowDraft, step: &HumanStep) -> bool {
    let recording = single_step_recording(draft, step);
    crate::human::recording::recording_requires_live_page(&recording, &|_| None)
}

pub(crate) fn method_requires_authoring(method: &str) -> bool {
    matches!(
        method,
        "workflow_plan"
            | "workflow_job_cancel"
            | "workflow_create"
            | "workflow_draft_begin"
            | "workflow_draft_open"
            | "workflow_draft_update"
            | "workflow_draft_add_step"
            | "workflow_draft_update_step"
            | "workflow_draft_remove_step"
            | "workflow_draft_move_step"
            | "workflow_draft_apply_patch"
            | "workflow_draft_undo"
            | "workflow_draft_verify"
            | "workflow_draft_try"
            | "workflow_draft_diagnose"
            | "workflow_draft_save"
            | "workflow_draft_discard"
            | "workflow_draft_restore"
            | "workflow_draft_focus"
            | "workflow_import"
            | "workflow_delete"
            | "workflow_promote_preview"
            | "workflow_promote_apply"
            | "workflow_capture_start"
            | "workflow_capture_pause"
            | "workflow_capture_resume"
            | "workflow_capture_stop"
            | "workflow_capture_status"
            | "task_create"
            | "task_create_from_workflow"
            | "task_update"
            | "task_delete"
            | "task_activate"
            | "task_run"
            | "task_cancel"
            | "task_pause"
            | "task_resume"
            | "task_rearm"
            | "task_duplicate"
            | "task_set_schedule"
            | "task_clear_schedule"
            | "task_pause_schedule"
            | "task_resume_schedule"
            | "task_enable_schedule"
            | "task_disable_schedule"
            | "watch_configure"
            | "watch_arm"
            | "watch_disarm"
            | "watch_pause"
            | "watch_resume"
            | "watch_test"
            | "watch_analyze_page"
            | "workspace_file_write"
            | "workspace_file_delete"
            | "workspace_file_mkdir"
    )
}

pub(crate) fn is_mutating_method(method: &str) -> bool {
    matches!(
        method,
        "workflow_create"
            | "workflow_plan"
            | "workflow_draft_begin"
            | "workflow_draft_open"
            | "workflow_draft_update"
            | "workflow_draft_add_step"
            | "workflow_draft_update_step"
            | "workflow_draft_remove_step"
            | "workflow_draft_move_step"
            | "workflow_draft_apply_patch"
            | "workflow_draft_undo"
            | "workflow_draft_save"
            | "workflow_draft_discard"
            | "workflow_draft_restore"
            | "workflow_import"
            | "workflow_delete"
            | "workflow_capture_start"
            | "workflow_capture_pause"
            | "workflow_capture_resume"
            | "workflow_capture_stop"
            | "task_create"
            | "task_create_from_workflow"
            | "task_update"
            | "task_delete"
            | "task_activate"
            | "task_run"
            | "task_cancel"
            | "task_pause"
            | "task_resume"
            | "task_rearm"
            | "task_duplicate"
            | "task_set_schedule"
            | "task_clear_schedule"
            | "task_pause_schedule"
            | "task_resume_schedule"
            | "task_enable_schedule"
            | "task_disable_schedule"
            | "watch_configure"
            | "watch_arm"
            | "watch_disarm"
            | "watch_pause"
            | "watch_resume"
            | "watch_test"
            | "workspace_file_write"
            | "workspace_file_delete"
            | "workspace_file_mkdir"
    )
}

pub(crate) fn op_page_id(op: &crate::automation::model::AutomationOperation) -> Option<String> {
    serde_json::to_value(op).ok().and_then(|value| {
        value
            .get("pageId")
            .and_then(Value::as_str)
            .map(str::to_string)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflows::model::step_map;

    #[test]
    fn parse_step_strips_client_supplied_proof() {
        let mut step = step_map(0, HumanStepKind::Click);
        step.selector = Some("#go".to_string());
        let mut value = serde_json::to_value(&step).unwrap();
        value["meta"] =
            json!({ "authoringProof": "{\"level\":\"live_verified\"}", "origin": "mcp" });
        let parsed = parse_step(value).unwrap();
        assert!(read_proof(&parsed).is_none());
        assert!(!parsed.meta.contains_key(PROOF_META_KEY));
        assert_eq!(parsed.selector.as_deref(), Some("#go"));
    }

    #[test]
    fn step_patch_merges_fields_and_drops_proof() {
        let mut step = step_map(1, HumanStepKind::Fill);
        step.selector = Some("#name".into());
        step.value = Some("old".into());
        apply_step_patch(
            &mut step,
            json!({ "value": "new", "meta": { "authoringProof": "bad", "note": "ok" } }),
        )
        .unwrap();
        assert_eq!(step.value.as_deref(), Some("new"));
        assert_eq!(step.meta.get("note").map(String::as_str), Some("ok"));
        assert!(read_proof(&step).is_none());
    }

    #[test]
    fn redaction_hides_secret_values_and_proof_output() {
        let mut workflow = WorkflowDefinition {
            schema_version: 1,
            workflow_id: "wf_test".into(),
            revision: 1,
            name: "Test".into(),
            goal: "Test".into(),
            source: crate::workflows::model::WorkflowSource::human("wf_test"),
            steps: vec![step_map(1, HumanStepKind::Fill)],
            variables: Vec::new(),
            settings: Default::default(),
            requirements: Default::default(),
            default_profile_id: None,
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 2,
            authority: None,
        };
        workflow.steps[0].value = Some("secret".into());
        let proof = StepProof {
            level: "live_verified".into(),
            origin: "mcp".into(),
            connection_id: None,
            client_label: None,
            content_hash: None,
            output_hash: None,
            output: Some("{\"x\":\"secret\"}".into()),
            warnings: Vec::new(),
            verified_at_ms: 1,
        };
        set_proof(&mut workflow.steps[0], &proof).unwrap();
        let redacted = redact_workflow(workflow);
        assert_eq!(redacted.steps[0].value.as_deref(), Some("[redacted]"));
        let proof = read_proof(&redacted.steps[0]).unwrap();
        assert_eq!(proof.output.as_deref(), Some("[redacted]"));
    }

    #[test]
    fn authority_gate_prediction_helper_matches_policy_methods() {
        assert!(method_requires_authoring("workflow_draft_add_step"));
        assert!(method_requires_authoring("task_run"));
        assert!(!method_requires_authoring("workflow_capabilities"));
        assert!(is_mutating_method("workflow_capture_start"));
        assert!(!is_mutating_method("workflow_draft_get"));
    }
}
