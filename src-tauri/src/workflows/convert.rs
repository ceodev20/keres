//! Legacy recording -> canonical workflow conversion.
//!
//! Human recordings already use the canonical step JSON. Agent recordings are
//! tool-call transcripts; deterministic browser tools lower onto native steps,
//! while planning-only or unmappable calls are skipped and counted (never
//! guessed). The canonical layer keeps the original id so task/cloud/MCP
//! references stay valid.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::agent::model::StepStatus;
use crate::agent::recording::{RecordingStep, TaskRecording};
use crate::human::recording::{HumanStep, HumanStepKind};

use super::model::{
    step_map, WorkflowDefinition, WorkflowRequirements, WorkflowSettings, WorkflowSource,
    WORKFLOW_SCHEMA_VERSION,
};

fn args_of(step: &RecordingStep) -> Option<&Map<String, Value>> {
    step.arguments.as_object()
}

fn selector_of(step: &RecordingStep) -> Option<String> {
    if let Some(args) = args_of(step) {
        if let Some(selector) = args.get("selector").and_then(Value::as_str) {
            let trimmed = selector.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(reference) = args.get("ref").and_then(Value::as_str) {
            if let Some(found) = step
                .ref_selectors
                .iter()
                .find(|entry| entry.ref_id == reference)
            {
                if !found.selector.trim().is_empty() {
                    return Some(found.selector.clone());
                }
            }
        }
    }
    step.ref_selectors
        .iter()
        .find(|entry| !entry.selector.trim().is_empty())
        .map(|entry| entry.selector.clone())
}

fn text_of(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn number_text(value: Option<&Value>, fallback: f64) -> String {
    match value.and_then(Value::as_f64) {
        Some(number) if number.is_finite() => number.to_string(),
        _ => fallback.to_string(),
    }
}

fn index_or_number(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    }
}

/// Converts a completed agent recording into native workflow steps.
///
/// Returns the steps plus the number of skipped calls. A skipped call is never
/// silently represented as a fake card; the workflow warning and the returned
/// count let the UI report it honestly.
pub fn convert_agent_steps(recording: &TaskRecording) -> (Vec<HumanStep>, usize) {
    let mut steps = Vec::new();
    let mut skipped = 0usize;

    for step in &recording.steps {
        if !matches!(step.status, StepStatus::Completed) {
            skipped += 1;
            continue;
        }
        let seq = steps.len() as u32 + 1;
        let args = args_of(step);

        let push = |kind: HumanStepKind| {
            let mut out = step_map(seq, kind);
            out.page_url = step.page_url.clone();
            out
        };

        match step.tool.as_str() {
            "navigate" => {
                let Some(url) = args.and_then(|args| text_of(args.get("url"))) else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Navigate);
                out.url = Some(url);
                out.label = Some("Open page".into());
                steps.push(out);
            }
            "click" | "double_click" | "hover" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let kind = match step.tool.as_str() {
                    "double_click" => HumanStepKind::DoubleClick,
                    "hover" => HumanStepKind::Hover,
                    _ => HumanStepKind::Click,
                };
                let mut out = push(kind);
                out.selector = Some(selector);
                steps.push(out);
            }
            "fill" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let value = args
                    .and_then(|args| text_of(args.get("text")))
                    .or_else(|| args.and_then(|args| text_of(args.get("value"))));
                let Some(value) = value else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Fill);
                out.selector = Some(selector);
                out.value = Some(value);
                steps.push(out);
            }
            "press_key" => {
                let Some(key) = args.and_then(|args| text_of(args.get("key"))) else {
                    skipped += 1;
                    continue;
                };
                let selector = selector_of(step);
                let mut out = push(HumanStepKind::Press);
                out.selector = selector;
                out.key = Some(key);
                steps.push(out);
            }
            "select_option" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let value = args
                    .and_then(|args| text_of(args.get("value")))
                    .or_else(|| args.and_then(|args| text_of(args.get("label"))))
                    .or_else(|| args.and_then(|args| index_or_number(args.get("index"))));
                let Some(value) = value else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Select);
                out.selector = Some(selector);
                out.value = Some(value);
                steps.push(out);
            }
            "scroll" => {
                let value = args
                    .and_then(|args| {
                        args.get("pixels")
                            .or_else(|| args.get("deltaY"))
                            .or_else(|| args.get("y"))
                    })
                    .map(|value| number_text(Some(value), 400.0))
                    .unwrap_or_else(|| "400".into());
                let mut out = push(HumanStepKind::Scroll);
                out.value = Some(value);
                steps.push(out);
            }
            "wait" => {
                let value = args
                    .and_then(|args| args.get("seconds"))
                    .and_then(Value::as_f64)
                    .or_else(|| {
                        args.and_then(|args| args.get("ms"))
                            .and_then(Value::as_f64)
                            .map(|ms| ms / 1000.0)
                    })
                    .filter(|seconds| seconds.is_finite())
                    .unwrap_or(1.0);
                let mut out = push(HumanStepKind::Wait);
                out.value = Some(number_text(Some(&Value::from(value)), 1.0));
                steps.push(out);
            }
            "get_text" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Extract);
                out.selector = Some(selector);
                out.variable = Some(format!("text_{}", step.seq));
                out.attribute = Some("text".into());
                steps.push(out);
            }
            "get_html" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Extract);
                out.selector = Some(selector);
                out.variable = Some(format!("html_{}", step.seq));
                out.attribute = Some("html".into());
                steps.push(out);
            }
            "get_attribute" => {
                let Some(selector) = selector_of(step) else {
                    skipped += 1;
                    continue;
                };
                let attribute = args
                    .and_then(|args| text_of(args.get("name")))
                    .or_else(|| args.and_then(|args| text_of(args.get("attribute"))));
                let Some(attribute) = attribute else {
                    skipped += 1;
                    continue;
                };
                let mut out = push(HumanStepKind::Extract);
                out.selector = Some(selector);
                out.variable = Some(format!("attr_{}", step.seq));
                out.attribute = Some(attribute);
                steps.push(out);
            }
            "rhai_step" => {
                let Some(source) = args.and_then(|args| text_of(args.get("source"))) else {
                    skipped += 1;
                    continue;
                };
                let hash = step
                    .result
                    .as_ref()
                    .and_then(|value| value.get("hash"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let mut out = push(HumanStepKind::Script);
                out.label = Some("Verified script".into());
                out.value = Some(source.chars().take(200).collect());
                out.variable = args
                    .and_then(|args| text_of(args.get("variable")))
                    .or_else(|| Some(format!("script_{}", step.seq)));
                out.script = Some(crate::human::script::ScriptSpec {
                    source,
                    version: crate::human::script::SCRIPT_PRIMITIVES_VERSION,
                    verified_output_hash: hash,
                    batch: None,
                });
                steps.push(out);
            }
            _ => {
                // Planning reads, tab plumbing, file tools, and Composio
                // discovery have no faithful native-step equivalent yet.
                skipped += 1;
            }
        }
    }

    (steps, skipped)
}

fn name_from_goal(goal: &str, fallback: &str) -> String {
    goal.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(100).collect::<String>())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| {
            if fallback.trim().is_empty() {
                "Keres task".into()
            } else {
                fallback.trim().to_string()
            }
        })
}

/// Converts an agent recording into the canonical workflow shape.
pub fn from_agent(recording: TaskRecording) -> WorkflowDefinition {
    let (steps, skipped) = convert_agent_steps(&recording);
    let mut warnings = Vec::new();
    if skipped > 0 {
        warnings.push(format!(
            "{skipped} agent step(s) could not be converted faithfully and were skipped."
        ));
    }
    let now = crate::runtime::model::now_millis();
    WorkflowDefinition {
        schema_version: WORKFLOW_SCHEMA_VERSION,
        workflow_id: recording.recording_id.clone(),
        revision: 1,
        name: name_from_goal(&recording.goal, &recording.agent_name),
        goal: recording.goal.clone(),
        source: WorkflowSource::agent(
            &recording.recording_id,
            &recording.agent_id,
            &recording.source_execution_id,
        ),
        steps,
        variables: Vec::new(),
        settings: WorkflowSettings::default(),
        requirements: WorkflowRequirements {
            engine: recording.engine.clone(),
        },
        default_profile_id: if recording.profile_id.trim().is_empty() {
            None
        } else {
            Some(recording.profile_id)
        },
        warnings,
        created_at_ms: if recording.recorded_at_ms == 0 {
            now
        } else {
            recording.recorded_at_ms
        },
        updated_at_ms: if recording.recorded_at_ms == 0 {
            now
        } else {
            recording.recorded_at_ms
        },
        authority: None,
    }
}

/// Small helper for tests and future App-node conversion: a step with only
/// its core fields set.
#[allow(dead_code)]
pub fn bare_step(seq: u32, kind: HumanStepKind) -> HumanStep {
    let mut step = step_map(seq, kind);
    step.meta = BTreeMap::new();
    step
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::StepStatus;
    use crate::agent::recording::{RecordingStep, TaskRecording};

    fn recording_step(seq: u32, tool: &str, arguments: Value) -> RecordingStep {
        RecordingStep {
            seq,
            tool: tool.into(),
            arguments,
            result: None,
            status: StepStatus::Completed,
            error_code: None,
            duration_ms: 0,
            page_id: None,
            page_url: None,
            ref_selectors: Vec::new(),
            delay_before_ms: 0,
            viewport: None,
        }
    }

    fn recording(steps: Vec<RecordingStep>) -> TaskRecording {
        TaskRecording {
            schema_version: 3,
            recording_id: "rec_1".into(),
            source_execution_id: "exec_1".into(),
            agent_id: "agent_1".into(),
            agent_name: "Agent".into(),
            profile_id: "profile_1".into(),
            engine: Some("chromium".into()),
            engine_version: None,
            permission_preset: None,
            approval_policy: None,
            viewport: None,
            storage_snapshot_id: None,
            goal: "Collect invoices".into(),
            status: crate::agent::recording::RecordingStatus::Completed,
            recorded_at_ms: 100,
            started_at_ms: 100,
            finished_at_ms: 200,
            duration_ms: 100,
            steps,
        }
    }

    #[test]
    fn maps_browser_calls_to_native_steps() {
        let rec = recording(vec![
            recording_step(
                1,
                "navigate",
                serde_json::json!({"url": "https://example.com"}),
            ),
            recording_step(2, "click", serde_json::json!({"selector": "#go"})),
            recording_step(
                3,
                "fill",
                serde_json::json!({"selector": "#q", "text": "hello"}),
            ),
            recording_step(4, "get_text", serde_json::json!({"selector": "h1"})),
        ]);
        let w = from_agent(rec);
        assert_eq!(w.workflow_id, "rec_1");
        assert_eq!(w.steps.len(), 4);
        assert_eq!(w.steps[0].kind, HumanStepKind::Navigate);
        assert_eq!(w.steps[0].url.as_deref(), Some("https://example.com"));
        assert_eq!(w.steps[1].selector.as_deref(), Some("#go"));
        assert_eq!(w.steps[2].value.as_deref(), Some("hello"));
        assert_eq!(w.steps[3].variable.as_deref(), Some("text_4"));
        assert!(w.warnings.is_empty());
    }

    #[test]
    fn skips_unmapped_and_failed_calls_honestly() {
        let mut failed = recording_step(2, "click", serde_json::json!({"selector": "#x"}));
        failed.status = StepStatus::Failed;
        let rec = recording(vec![
            recording_step(1, "snapshot", serde_json::json!({})),
            failed,
            recording_step(3, "click", serde_json::json!({"selector": "#go"})),
        ]);
        let (steps, skipped) = convert_agent_steps(&rec);
        assert_eq!(steps.len(), 1);
        assert_eq!(skipped, 2);
    }

    #[test]
    fn missing_selector_is_skipped_not_guessed() {
        let rec = recording(vec![recording_step(
            1,
            "click",
            serde_json::json!({"ref": "e1"}),
        )]);
        let (steps, skipped) = convert_agent_steps(&rec);
        assert!(steps.is_empty());
        assert_eq!(skipped, 1);
    }
}
