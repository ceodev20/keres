//! Canonical workflow definition (ADR-074).
//!
//! The workflow is the authoritative description of *what* a task does. It
//! deliberately reuses the recorder's [`HumanStep`] JSON as the step node so
//! native actions, conditions, Smart steps (verified Rhai), and AI steps keep
//! their existing semantics. Tasks reference a workflow revision; agents and
//! profiles are execution bindings, not part of the workflow.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};

pub const WORKFLOW_SCHEMA_VERSION: u32 = 1;
pub const MAX_WORKFLOW_NAME_CHARS: usize = 100;
pub const MAX_WORKFLOW_GOAL_CHARS: usize = 50_000;

/// Where a canonical workflow came from. Legacy ids are retained so tasks,
/// cloud bundles, MCP callers, and older clients keep resolving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowSourceKind {
    Human,
    Agent,
    Template,
    Import,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowSource {
    pub kind: WorkflowSourceKind,
    /// The `hrec_*` / `rec_*` id this workflow was migrated from, when any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy_recording_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_execution_id: Option<String>,
}

impl WorkflowSource {
    pub fn human(recording_id: &str) -> Self {
        Self {
            kind: WorkflowSourceKind::Human,
            legacy_recording_id: Some(recording_id.to_string()),
            agent_id: None,
            source_execution_id: None,
        }
    }

    pub fn agent(recording_id: &str, agent_id: &str, execution_id: &str) -> Self {
        Self {
            kind: WorkflowSourceKind::Agent,
            legacy_recording_id: Some(recording_id.to_string()),
            agent_id: Some(agent_id.to_string()),
            source_execution_id: Some(execution_id.to_string()),
        }
    }
}

/// Optional variable metadata. The canonical step model still carries the
/// actual `{{tokens}}`; this list only exists so the UI can explain and, later,
/// mark secrets without forcing a migration today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowVariable {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowSettings {
    /// Per-run AI repair budget inherited from the recording. `None` means the
    /// engine default; `Some(0)` disables repairs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_fix_budget: Option<u32>,
}

impl Default for WorkflowSettings {
    fn default() -> Self {
        Self {
            ai_fix_budget: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRequirements {
    /// Portable engine requirement (for example `chromium`). The concrete
    /// profile binding lives on the task, not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
}

/// The canonical authoring artifact. `steps` is the existing recorder JSON,
/// which keeps native/Smart/AI steps exactly as they already replay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowDefinition {
    pub schema_version: u32,
    pub workflow_id: String,
    #[serde(default = "default_revision")]
    pub revision: u32,
    pub name: String,
    #[serde(default)]
    pub goal: String,
    pub source: WorkflowSource,
    pub steps: Vec<HumanStep>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<WorkflowVariable>,
    #[serde(default)]
    pub settings: WorkflowSettings,
    #[serde(default)]
    pub requirements: WorkflowRequirements,
    /// Compatibility/default binding for legacy human recordings. A task-level
    /// binding wins when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub updated_at_ms: u64,
    /// Additive capability envelope (ADR-100). Absent for legacy/UI-created
    /// workflows, which carry full local-user authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<crate::workflows::authority::WorkflowAuthority>,
}

fn default_revision() -> u32 {
    1
}

impl WorkflowDefinition {
    pub fn from_human(recording: HumanRecording) -> Self {
        let now = crate::runtime::model::now_millis();
        Self {
            schema_version: WORKFLOW_SCHEMA_VERSION,
            workflow_id: recording.recording_id.clone(),
            revision: 1,
            name: recording.name.clone(),
            goal: recording.name.clone(),
            source: WorkflowSource::human(&recording.recording_id),
            steps: recording.steps,
            variables: Vec::new(),
            settings: WorkflowSettings {
                ai_fix_budget: recording.ai_fix_budget,
            },
            requirements: WorkflowRequirements::default(),
            default_profile_id: if recording.profile_id.trim().is_empty() {
                None
            } else {
                Some(recording.profile_id)
            },
            warnings: recording.warnings,
            created_at_ms: if recording.created_at_ms == 0 {
                now
            } else {
                recording.created_at_ms
            },
            updated_at_ms: if recording.updated_at_ms == 0 {
                now
            } else {
                recording.updated_at_ms
            },
            authority: None,
        }
    }

    /// Basic storage-independent checks. Legacy recordings are normalized by
    /// the converters; user-provided definitions go through this before save.
    pub fn validate(&self) -> Result<(), KeresError> {
        validate_workflow_id(&self.workflow_id)?;
        let name = self.name.trim();
        if name.is_empty() {
            return Err(KeresError::invalid_argument("a workflow needs a name"));
        }
        if name.chars().count() > MAX_WORKFLOW_NAME_CHARS {
            return Err(KeresError::invalid_argument(
                "the workflow name must be 100 characters or fewer",
            ));
        }
        if self.goal.chars().count() > MAX_WORKFLOW_GOAL_CHARS {
            return Err(KeresError::invalid_argument(
                "the workflow goal is too long",
            ));
        }
        if self.revision == 0 {
            return Err(KeresError::invalid_argument(
                "a workflow revision must be at least 1",
            ));
        }
        let mut seqs = HashSet::new();
        for step in &self.steps {
            if step.seq == 0 {
                return Err(KeresError::invalid_argument(
                    "workflow steps need a positive sequence number",
                ));
            }
            if !seqs.insert(step.seq) {
                return Err(KeresError::invalid_argument(format!(
                    "duplicate workflow step sequence {}",
                    step.seq
                )));
            }
            if let Some(dynamic) = step.dynamic.as_ref() {
                dynamic.validate()?;
            }
        }
        let mut vars = HashSet::new();
        for variable in &self.variables {
            let var = variable.name.trim();
            if var.is_empty() {
                return Err(KeresError::invalid_argument(
                    "workflow variables need a name",
                ));
            }
            if !vars.insert(var.to_string()) {
                return Err(KeresError::invalid_argument(format!(
                    "duplicate workflow variable '{var}'"
                )));
            }
        }
        Ok(())
    }

    /// Makes an incoming definition safe to persist: assigns missing ids,
    /// timestamps, and contiguous top-level sequence numbers.
    pub fn normalize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = WORKFLOW_SCHEMA_VERSION;
        }
        if self.workflow_id.trim().is_empty() {
            self.workflow_id = crate::runtime::id::next_workflow_id();
        }
        if self.revision == 0 {
            self.revision = 1;
        }
        self.name = self.name.trim().to_string();
        self.goal = self.goal.trim().to_string();
        let now = crate::runtime::model::now_millis();
        if self.created_at_ms == 0 {
            self.created_at_ms = now;
        }
        self.updated_at_ms = now;
        for (index, step) in self.steps.iter_mut().enumerate() {
            step.seq = (index + 1) as u32;
        }
        for variable in &mut self.variables {
            variable.name = variable.name.trim().to_string();
        }
    }

    /// Legacy planner drafts could save the previous result under `smart_1`
    /// even when the produced step variable was `smart_2` (the save was built
    /// from the clause index, not the draft sequence). Repair that narrow
    /// self-reference on load/replay so an already-saved task keeps working.
    pub fn repair_legacy_save_variable_links(&mut self) {
        let mut defined: Vec<String> = Vec::new();
        for step in &mut self.steps {
            if step.kind == HumanStepKind::Script {
                if let Some(script) = step.script.as_mut() {
                    let looks_like_save = script.source.contains("write_json")
                        || script.source.contains("write_file");
                    if looks_like_save {
                        for name in smart_variable_mentions(&script.source) {
                            if defined.iter().any(|known| known == &name) {
                                continue;
                            }
                            let local_let = script.source.contains(&format!("let {name}"))
                                || script.source.contains(&format!("let mut {name}"));
                            if local_let {
                                continue;
                            }
                            let replacement = defined
                                .iter()
                                .rev()
                                .find(|known| known.starts_with("smart_"))
                                .or_else(|| defined.last());
                            if let Some(replacement) = replacement {
                                script.source =
                                    replace_identifier(&script.source, &name, replacement);
                            }
                        }
                    }
                }
            }
            if let Some(variable) = step.variable.as_deref() {
                let variable = variable.trim();
                if !variable.is_empty() && !defined.iter().any(|known| known == variable) {
                    defined.push(variable.to_string());
                }
            }
        }
    }

    /// Convenience for the UI and tests: variables declared by steps, in order.
    #[allow(dead_code)]
    pub fn derived_variables(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for step in &self.steps {
            for name in step_variable_names(step) {
                if seen.insert(name.clone()) {
                    out.push(name);
                }
            }
        }
        out
    }
}

/// Reads the variable names a step can produce. Kept local to the canonical
/// layer so the UI can derive the same list without parsing JSON strings.
#[allow(dead_code)]
fn step_variable_names(step: &HumanStep) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: &str| {
        for name in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            out.push(name.to_string());
        }
    };
    if let Some(variable) = step.variable.as_deref() {
        push(variable);
    }
    if let Some(variable) = step.meta.get("variable") {
        push(variable);
    }
    if let Some(variable) = step.meta.get("rowVar") {
        push(variable);
    }
    for key in ["columnMap", "jsonMap"] {
        if let Some(raw) = step.meta.get(key) {
            if let Ok(serde_json::Value::Object(map)) =
                serde_json::from_str::<serde_json::Value>(raw)
            {
                for value in map.values() {
                    if let Some(name) = value.as_str() {
                        push(name);
                    }
                }
            }
        }
    }
    out
}

fn smart_variable_mentions(source: &str) -> Vec<String> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index + 6 <= bytes.len() {
        if &bytes[index..index + 6] != b"smart_" {
            index += 1;
            continue;
        }
        let boundary_before = index == 0 || !is_ident_byte(bytes[index - 1]);
        if !boundary_before {
            index += 6;
            continue;
        }
        let mut end = index + 6;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end == index + 6 {
            index += 6;
            continue;
        }
        let boundary_after = end == bytes.len() || !is_ident_byte(bytes[end]);
        if boundary_after {
            let name = String::from_utf8_lossy(&bytes[index..end]).to_string();
            if !out.contains(&name) {
                out.push(name);
            }
        }
        index = end;
    }
    out
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn replace_identifier(source: &str, old: &str, new: &str) -> String {
    let old_bytes = old.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0usize;
    while index < source.len() {
        if source.as_bytes()[index..].starts_with(old_bytes) {
            let before_ok = index == 0 || !is_ident_byte(source.as_bytes()[index - 1]);
            let after = index + old_bytes.len();
            let after_ok = after == source.len() || !is_ident_byte(source.as_bytes()[after]);
            if before_ok && after_ok {
                out.push_str(new);
                index = after;
                continue;
            }
        }
        let ch = source[index..].chars().next().unwrap_or('\u{0}');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

pub fn validate_workflow_id(id: &str) -> Result<(), KeresError> {
    let valid = !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(())
    } else {
        Err(KeresError::invalid_argument("workflow id is not valid"))
    }
}

/// Stable `seq` order for migration and replay.
pub fn step_map(seq: u32, kind: crate::human::recording::HumanStepKind) -> HumanStep {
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
        meta: BTreeMap::new(),
        transform: None,
        script: None,
        run_recording: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> WorkflowSource {
        WorkflowSource::human("hrec_1")
    }

    #[test]
    fn repairs_legacy_save_that_references_the_wrong_smart_variable() {
        let mut produce = step_map(2, HumanStepKind::Script);
        produce.variable = Some("smart_2".into());
        produce.script = Some(crate::human::script::ScriptSpec {
            source: "rows".into(),
            version: 1,
            verified_output_hash: None,
            batch: None,
        });
        let mut save = step_map(3, HumanStepKind::Script);
        save.variable = Some("saved_2".into());
        save.script = Some(crate::human::script::ScriptSpec {
            source: "write_json(\"front_topics.json\", #{ \"smart_1\": smart_1 }); \"saved\""
                .into(),
            version: 1,
            verified_output_hash: None,
            batch: None,
        });
        let mut workflow = workflow();
        workflow.steps = vec![produce, save];
        workflow.repair_legacy_save_variable_links();
        let source = workflow.steps[1].script.as_ref().unwrap().source.clone();
        assert!(source.contains("smart_2"), "{source}");
        assert!(!source.contains("smart_1"), "{source}");
    }

    fn workflow() -> WorkflowDefinition {
        WorkflowDefinition {
            schema_version: WORKFLOW_SCHEMA_VERSION,
            workflow_id: "hrec_1".into(),
            revision: 1,
            name: "Invoice".into(),
            goal: "Download the newest invoice".into(),
            source: source(),
            steps: vec![step_map(1, crate::human::recording::HumanStepKind::Click)],
            variables: Vec::new(),
            settings: WorkflowSettings::default(),
            requirements: WorkflowRequirements::default(),
            default_profile_id: Some("profile_1".into()),
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 2,
            authority: None,
        }
    }

    #[test]
    fn validates_legacy_and_new_ids() {
        assert!(validate_workflow_id("hrec_123").is_ok());
        assert!(validate_workflow_id("rec_123").is_ok());
        assert!(validate_workflow_id("wf_123").is_ok());
        assert!(validate_workflow_id("Hrec_1").is_err());
        assert!(validate_workflow_id("../escape").is_err());
    }

    #[test]
    fn serialize_uses_camel_case_and_snake_source() {
        let json = serde_json::to_value(workflow()).unwrap();
        assert_eq!(json["workflowId"], "hrec_1");
        assert_eq!(json["source"]["kind"], "human");
        assert_eq!(json["defaultProfileId"], "profile_1");
    }

    #[test]
    fn validate_rejects_duplicate_sequences_and_bad_revision() {
        let mut w = workflow();
        w.steps
            .push(step_map(1, crate::human::recording::HumanStepKind::Click));
        assert!(w.validate().is_err());
        let mut w = workflow();
        w.revision = 0;
        assert!(w.validate().is_err());
    }

    #[test]
    fn normalize_assigns_ids_timestamps_and_contiguous_sequences() {
        let mut w = workflow();
        w.workflow_id.clear();
        w.revision = 0;
        w.created_at_ms = 0;
        w.steps[0].seq = 99;
        w.normalize();
        assert!(w.workflow_id.starts_with("wf_"));
        assert_eq!(w.revision, 1);
        assert_eq!(w.steps[0].seq, 1);
        assert!(w.created_at_ms > 0);
        assert!(w.updated_at_ms > 0);
    }

    #[test]
    fn derives_variables_from_steps_and_maps() {
        let mut w = workflow();
        let mut extract = step_map(2, crate::human::recording::HumanStepKind::Extract);
        extract.variable = Some("invoice,total".into());
        w.steps.push(extract);
        let mut set = step_map(3, crate::human::recording::HumanStepKind::SetVariable);
        set.meta
            .insert("jsonMap".into(), r#"{"a":"mapped","b":"other"}"#.into());
        w.steps.push(set);
        assert_eq!(
            w.derived_variables(),
            vec!["invoice", "total", "mapped", "other"]
        );
    }

    #[test]
    fn from_human_preserves_legacy_id_and_profile() {
        let mut recording = HumanRecording::new("Captured", "profile_1");
        recording.recording_id = "hrec_42".into();
        recording.steps.push(step_map(
            1,
            crate::human::recording::HumanStepKind::Navigate,
        ));
        recording.created_at_ms = 10;
        recording.updated_at_ms = 20;
        let w = WorkflowDefinition::from_human(recording);
        assert_eq!(w.workflow_id, "hrec_42");
        assert_eq!(w.source.legacy_recording_id.as_deref(), Some("hrec_42"));
        assert_eq!(w.default_profile_id.as_deref(), Some("profile_1"));
        assert_eq!(w.created_at_ms, 10);
        assert_eq!(w.updated_at_ms, 20);
    }
}
