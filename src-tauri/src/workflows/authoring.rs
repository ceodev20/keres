//! Plain-English workflow planning.
//!
//! The planner is deliberately separate from execution: it returns a
//! reviewable plan whose browser work is expressed as scoped AI subtasks.
//! Deterministic browser steps are earned later from a successful run; the
//! plan never guesses selectors for an unobserved page.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::agent::manager::AiProviderManager;
use crate::agent::model::AgentDefinition;
use crate::agent::provider::{ChatImage, ChatMessage, ChatRequest};
use crate::errors::KeresError;
use crate::human::recording::HumanStep;
use crate::workflows::model::{
    WorkflowDefinition, WorkflowRequirements, WorkflowSettings, WorkflowSource, WorkflowSourceKind,
    WorkflowVariable, WORKFLOW_SCHEMA_VERSION,
};

pub const AUTHORING_KB: &str = include_str!("authoring_kb.md");
pub const AUTHORING_KB_VERSION: u32 = 7;
#[cfg(test)]
pub const MAX_AUTHORING_KB_BYTES: usize = 10 * 1024;
#[cfg(test)]
pub const MIN_AUTHORING_KB_BYTES: usize = 5 * 1024;

/// Planning batches stay small so every request fits the server/edge timeout
/// budget. More batches replace oversized batches; per-request output tokens
/// are only increased when the response was cut off by its length limit.
const PLAN_MAX_BATCHES: usize = 24;
const PLAN_MAX_STEPS: usize = 120;
const PLAN_INITIAL_BATCH_STEPS: usize = 4;
const PLAN_MAX_BATCH_STEPS: usize = 5;
const PLAN_MIN_BATCH_STEPS: usize = 2;
const PLAN_BATCH_OUTPUT_TOKENS: u32 = 8_192;
const PLAN_BATCH_TIMEOUT_SECS: u64 = 85;
const PLAN_SLOW_BATCH: Duration = Duration::from_secs(30);
const PLAN_FAST_BATCH: Duration = Duration::from_secs(12);
const PLAN_CHECKPOINT_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanVariable {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedWorkflow {
    pub name: String,
    #[serde(default)]
    pub goal: String,
    /// Raw step objects. Converted below with an explicit error when a model
    /// returns strings or malformed fields.
    pub steps: Vec<serde_json::Value>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowPlan {
    pub schema_version: u32,
    pub knowledge_version: u32,
    pub goal: String,
    pub rules: Vec<String>,
    pub steps: Vec<String>,
    pub expected_output: Option<String>,
    pub variables: Vec<PlanVariable>,
    pub workflow: WorkflowDefinition,
    pub warnings: Vec<String>,
    pub model: String,
    pub provider: String,
    pub managed: bool,
    pub vision_used: bool,
    pub target: String,
    pub apps: Vec<crate::workflows::apps::PlanApp>,
    pub recon: Vec<crate::workflows::recon::ReconPage>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelPlan {
    goal: String,
    #[serde(default)]
    rules: Vec<String>,
    #[serde(default)]
    steps: Vec<String>,
    #[serde(default)]
    expected_output: Option<String>,
    #[serde(default)]
    variables: Vec<PlanVariable>,
    workflow: PlannedWorkflow,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    required_apps: Vec<ModelAppRequirement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelAppRequirement {
    toolkit: String,
    #[serde(default)]
    reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelOutline {
    goal: String,
    #[serde(default)]
    rules: Vec<String>,
    #[serde(default)]
    steps: Vec<String>,
    #[serde(default)]
    expected_output: Option<String>,
    #[serde(default)]
    variables: Vec<PlanVariable>,
    workflow: OutlineWorkflow,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    required_apps: Vec<ModelAppRequirement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OutlineWorkflow {
    name: String,
    #[serde(default)]
    goal: String,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelStepBatch {
    steps: Vec<serde_json::Value>,
    #[serde(default)]
    complete: bool,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanIssue {
    seq: u32,
    kind: String,
    name: String,
    message: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelRepair {
    #[serde(default)]
    insertions: Vec<RepairInsertion>,
    #[serde(default)]
    replacements: Vec<RepairReplacement>,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RepairInsertion {
    before_seq: u32,
    steps: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RepairReplacement {
    seq: u32,
    step: serde_json::Value,
}

fn outline_system_prompt() -> String {
    format!(
        "{AUTHORING_KB}\n\nReturn ONLY a compact JSON outline with goal, rules, high-level \
         milestones in steps, expectedOutput, variables, workflow {{ name, goal, warnings }}, \
         warnings, and requiredApps. Do not include workflow.steps yet. No fences or prose."
    )
}

fn batch_system_prompt() -> String {
    format!(
        "{AUTHORING_KB}\n\nReturn ONLY JSON {{ \"steps\": [WorkflowStep...], \"complete\": bool, \
         \"warnings\": [] }}. Generate only the number of NEXT AI subtasks, full-capability Rhai \
         Smart steps, or app/local steps requested in the user message. Never emit navigate, \
         click, fill, select, extract, tab, wait, loop, condition, or runRecording steps for \
         browser work. Do not repeat existing steps. For AI subtasks that return structured \
         data, state the exact JSON shape in the prompt and set meta.outputShape to \"array\" \
         or \"object\" (and meta.outputFormat=\"json-array\" when needed). \
         Keep JSON compact; no prose or fences. \
         Set complete=true only when the workflow is finished."
    )
}

fn parse_json_object<T: DeserializeOwned>(text: &str) -> Result<T, KeresError> {
    let (fragment, complete) = extract_json_fragment(text);
    match serde_json::from_str::<T>(&fragment) {
        Ok(value) => return Ok(value),
        Err(first) => {
            if !complete {
                for end in repair_cut_points(&fragment) {
                    let slice = fragment[..end]
                        .trim_end_matches(|ch: char| ch.is_whitespace() || ch == ',');
                    if let Some(candidate) = close_open_json(slice) {
                        if let Ok(value) = serde_json::from_str::<T>(&candidate) {
                            return Ok(value);
                        }
                    }
                }
            }
            Err(KeresError::invalid_argument(format!(
                "the AI response was not valid JSON: {first}"
            )))
        }
    }
}

fn parse_step_batch(text: &str) -> Result<ModelStepBatch, KeresError> {
    let batch: ModelStepBatch = parse_json_object(text)?;
    for (index, value) in batch.steps.iter().enumerate() {
        let normalized = normalize_step_value(value.clone());
        if !normalized.is_object() {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} must be an object",
                index + 1
            )));
        }
        if normalized
            .get("kind")
            .and_then(|kind| kind.as_str())
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
            .is_none()
        {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} is missing a kind",
                index + 1
            )));
        }
        serde_json::from_value::<HumanStep>(normalized).map_err(|error| {
            KeresError::invalid_argument(format!(
                "workflow step {} is not valid: {error}",
                index + 1
            ))
        })?;
    }
    Ok(batch)
}

fn plan_step_is_allowed(kind: &crate::human::recording::HumanStepKind) -> bool {
    use crate::human::recording::HumanStepKind;
    matches!(
        kind,
        HumanStepKind::Ai
            | HumanStepKind::App
            | HumanStepKind::Notify
            | HumanStepKind::SetVariable
            | HumanStepKind::Transform
            | HumanStepKind::Script
    )
}

fn parse_step_batch_for_target(
    text: &str,
    target: crate::workflows::apps::PlanTarget,
) -> Result<ModelStepBatch, KeresError> {
    let batch: ModelStepBatch = parse_json_object(text)?;
    for (index, value) in batch.steps.iter().enumerate() {
        let normalized = normalize_step_value(value.clone());
        if !normalized.is_object() {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} must be an object",
                index + 1
            )));
        }
        if normalized
            .get("kind")
            .and_then(|kind| kind.as_str())
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
            .is_none()
        {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} is missing a kind",
                index + 1
            )));
        }
        let step: HumanStep = serde_json::from_value(normalized).map_err(|error| {
            KeresError::invalid_argument(format!(
                "workflow step {} is not valid: {error}",
                index + 1
            ))
        })?;
        if !plan_step_is_allowed(&step.kind) {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} uses {:?}; browser interactions must be AI subtasks at planning time",
                index + 1,
                step.kind
            )));
        }
        if step.kind == crate::human::recording::HumanStepKind::Script {
            let source = step
                .script
                .as_ref()
                .map(|script| script.source.trim())
                .unwrap_or("");
            if source.is_empty() {
                return Err(KeresError::invalid_argument(format!(
                    "Smart step {} needs script.source",
                    index + 1
                )));
            }
            crate::human::script::check_syntax(source).map_err(|error| {
                KeresError::invalid_argument(format!(
                    "Smart step {} has invalid Rhai: {error}",
                    index + 1
                ))
            })?;
        }
        if step.kind == crate::human::recording::HumanStepKind::Ai {
            let prompt = step.value.as_deref().unwrap_or("").trim();
            if prompt.is_empty() {
                return Err(KeresError::invalid_argument(format!(
                    "AI subtask {} needs a scoped prompt in value",
                    index + 1
                )));
            }
            if target == crate::workflows::apps::PlanTarget::Apps
                && crate::human::recording::step_requires_live_page(&step, &|_| None)
            {
                return Err(KeresError::invalid_argument(format!(
                    "AI subtask {} needs a browser, but this is an external-app plan",
                    index + 1
                )));
            }
        }
    }
    Ok(batch)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlanCheckpoint {
    prompt: String,
    target: String,
    use_connected_apps: bool,
    knowledge_version: u32,
    outline: Option<ModelOutline>,
    steps: Vec<serde_json::Value>,
    batch_warnings: Vec<String>,
    complete: bool,
    batch_index: usize,
    next_batch_steps: usize,
    updated_at_ms: u64,
}

fn checkpoint_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn load_plan_checkpoint(
    path: &Path,
    prompt: &str,
    target: &str,
    use_connected_apps: bool,
) -> Option<PlanCheckpoint> {
    let bytes = std::fs::read(path).ok()?;
    let checkpoint: PlanCheckpoint = serde_json::from_slice(&bytes).ok()?;
    if checkpoint.knowledge_version != AUTHORING_KB_VERSION
        || checkpoint.prompt != prompt
        || checkpoint.target != target
        || checkpoint.use_connected_apps != use_connected_apps
    {
        return None;
    }
    if checkpoint.outline.is_none() && checkpoint.steps.is_empty() && checkpoint.batch_index == 0 {
        return None;
    }
    Some(checkpoint)
}

fn cleanup_old_plan_checkpoints(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let Ok(age) = SystemTime::now().duration_since(modified) else {
            continue;
        };
        if age > Duration::from_millis(PLAN_CHECKPOINT_TTL_MS) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn save_plan_checkpoint(path: &Path, checkpoint: &PlanCheckpoint) {
    let Some(parent) = path.parent() else {
        return;
    };
    if let Err(error) = std::fs::create_dir_all(parent) {
        log::warn!("unable to create plan checkpoint directory: {error}");
        return;
    }
    let payload = match serde_json::to_vec(checkpoint) {
        Ok(payload) => payload,
        Err(error) => {
            log::warn!("unable to encode plan checkpoint: {error}");
            return;
        }
    };
    if let Err(error) = crate::storage::atomic_write(path, &payload) {
        log::warn!("unable to save plan checkpoint: {error}");
    }
    cleanup_old_plan_checkpoints(parent);
}

fn remove_plan_checkpoint(path: &Path) {
    let _ = std::fs::remove_file(path);
}

fn next_output_budget(current: u32) -> u32 {
    (current.saturating_mul(2)).clamp(8_192, 16_384)
}

fn is_timeout_error(error: &KeresError) -> bool {
    let lower = error.message.to_ascii_lowercase();
    let context = error.context.as_deref().unwrap_or("").to_ascii_lowercase();
    matches!(
        error.code,
        "LLM_TIMEOUT" | "PROVIDER_TIMEOUT" | "MANAGED_AI_TIMEOUT"
    ) || lower.contains("took too long")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || context.contains("status 504")
        || context.contains("status 520")
        || context.contains("status 522")
        || context.contains("status 523")
        || context.contains("status 524")
}

fn is_output_limited_error(error: &KeresError) -> bool {
    let lower = error.message.to_ascii_lowercase();
    matches!(error.code, "MANAGED_AI_INCOMPLETE" | "MANAGED_AI_RESPONSE")
        || lower.contains("stopped before producing")
        || lower.contains("finish reason: length")
}

fn complete_with_retries<T>(
    adapter: &dyn crate::agent::provider::ProviderAdapter,
    connection: &crate::agent::provider::ProviderConnection,
    model: &str,
    system: &str,
    base_message: &str,
    images: Vec<ChatImage>,
    max_tokens: u32,
    timeout_secs: u64,
    label: &str,
    progress: &dyn Fn(String),
    parse: impl Fn(&str) -> Result<T, KeresError>,
) -> Result<T, KeresError> {
    let mut last_error: Option<KeresError> = None;
    let mut output_budget = max_tokens;
    let mut narrow_hint: Option<String> = None;
    for attempt in 0..3usize {
        progress(format!("{label} ? attempt {} of 3...", attempt + 1));
        let mut message = base_message.to_string();
        if let Some(error) = &last_error {
            message.push_str(&format!(
                "\n\nThe previous response was invalid: {}. Return the complete JSON again. No prose.",
                error.message
            ));
        }
        if let Some(hint) = &narrow_hint {
            message.push_str(&format!("\n\n{hint}"));
        }
        let request = ChatRequest {
            model: model.to_string(),
            system: system.to_string(),
            messages: vec![ChatMessage::user_with_images(message, images.clone())],
            tools: Vec::new(),
            max_tokens: output_budget,
            temperature: Some(0.1),
            timeout_secs: Some(timeout_secs),
        };
        let response = match adapter.complete(connection, request) {
            Ok(response) => response,
            Err(error) => {
                let lower = error.message.to_ascii_lowercase();
                let timed_out = is_timeout_error(&error);
                let output_limited = is_output_limited_error(&error);
                let retryable = timed_out
                    || output_limited
                    || matches!(
                        error.code,
                        "MANAGED_AI_INCOMPLETE"
                            | "MANAGED_AI_RESPONSE"
                            | "PROVIDER_INVALID_RESPONSE"
                    )
                    || lower.contains("no final text")
                    || lower.contains("finish reason: length")
                    || lower.contains("too long");
                if !retryable || attempt == 2 {
                    return Err(error);
                }
                if timed_out {
                    narrow_hint = Some(
                        "The previous request timed out. Return a shorter, compact JSON response with no commentary."
                            .to_string(),
                    );
                    progress(format!(
                        "{label} timed out; retrying with a compact response."
                    ));
                    last_error = None;
                } else if output_limited {
                    output_budget = next_output_budget(output_budget);
                    narrow_hint = Some(
                        "The previous answer ran out of output space. Return at most 3 steps in this retry, with compact JSON and no repeated context."
                            .to_string(),
                    );
                    progress(format!(
                        "{label} ran out of output space; retrying with {output_budget} tokens and fewer steps."
                    ));
                    last_error = Some(error);
                } else {
                    progress(format!("{label} needs another try: {}", error.message));
                    last_error = Some(error);
                }
                continue;
            }
        };
        let finish_reason = response.finish_reason.clone();
        let text = match response.text {
            Some(text) => text,
            None => {
                let error = crate::agent::provider::invalid_response(format!(
                    "the AI provider returned no final answer (finish reason: {})",
                    finish_reason.as_deref().unwrap_or("unknown")
                ));
                if attempt == 2 {
                    return Err(error);
                }
                progress(format!("{label} returned no final answer; retrying..."));
                last_error = Some(error);
                continue;
            }
        };
        if finish_reason.as_deref() == Some("length") {
            if attempt == 2 {
                return Err(KeresError::invalid_argument(format!(
                    "{label} exceeded its output budget even after retrying with more tokens. Try a simpler plan or fewer steps."
                )));
            }
            output_budget = next_output_budget(output_budget);
            narrow_hint = Some(
                "The previous answer was cut off. Return at most 3 steps in this retry, with compact JSON and no repeated context."
                    .to_string(),
            );
            progress(format!(
                "{label} was cut off; retrying with {output_budget} tokens and fewer steps."
            ));
            last_error = Some(KeresError::invalid_argument(
                "the AI response was cut off by its output limit",
            ));
            continue;
        }
        match parse(&text) {
            Ok(value) => return Ok(value),
            Err(error) => {
                if attempt == 2 {
                    return Err(error);
                }
                progress(format!("{label} was not valid; retrying..."));
                last_error = Some(error);
            }
        }
    }
    Err(last_error.unwrap_or_else(|| KeresError::invalid_argument(format!("{label} failed"))))
}

fn complete_step_batch_with_retries(
    adapter: &dyn crate::agent::provider::ProviderAdapter,
    connection: &crate::agent::provider::ProviderConnection,
    model: &str,
    system: &str,
    user_text: &str,
    outline_summary: &str,
    existing: &str,
    step_offset: usize,
    target: crate::workflows::apps::PlanTarget,
    initial_target: usize,
    label: &str,
    progress: &dyn Fn(String),
) -> Result<(ModelStepBatch, usize), KeresError> {
    let mut target_steps = initial_target.clamp(PLAN_MIN_BATCH_STEPS, PLAN_MAX_BATCH_STEPS);
    let mut output_budget = PLAN_BATCH_OUTPUT_TOKENS;
    let mut last_error: Option<KeresError> = None;
    let mut hint: Option<String> = None;
    for attempt in 0..3usize {
        progress(format!(
            "{label} ? attempt {} of 3 (up to {} steps)...",
            attempt + 1,
            target_steps
        ));
        let mut message = format!(
            "{user_text}\n\n{outline_summary}\n\nEXISTING STEPS ({}): {}\n\n\
             Generate the NEXT up to {} workflow steps, starting at step {}. \
             Keep JSON compact; do not repeat existing steps. \
             Set complete=true only when the workflow is finished.",
            step_offset,
            if existing.is_empty() {
                "(none yet)"
            } else {
                existing
            },
            target_steps,
            step_offset + 1
        );
        if let Some(error) = &last_error {
            message.push_str(&format!(
                "\n\nThe previous response was invalid: {}. Return the complete JSON again. No prose.",
                error.message
            ));
        }
        if let Some(extra) = &hint {
            message.push_str("\n\n");
            message.push_str(extra);
        }
        let request = ChatRequest {
            model: model.to_string(),
            system: system.to_string(),
            messages: vec![ChatMessage::user_with_images(message, Vec::new())],
            tools: Vec::new(),
            max_tokens: output_budget,
            temperature: Some(0.1),
            timeout_secs: Some(PLAN_BATCH_TIMEOUT_SECS),
        };
        let response = match adapter.complete(connection, request) {
            Ok(response) => response,
            Err(mut error) => {
                let lower = error.message.to_ascii_lowercase();
                let timed_out = is_timeout_error(&error);
                let output_limited = is_output_limited_error(&error);
                let retryable = timed_out
                    || output_limited
                    || matches!(
                        error.code,
                        "MANAGED_AI_INCOMPLETE"
                            | "MANAGED_AI_RESPONSE"
                            | "PROVIDER_INVALID_RESPONSE"
                    )
                    || lower.contains("no final text")
                    || lower.contains("finish reason: length")
                    || lower.contains("too long");
                if !retryable || attempt == 2 {
                    if attempt == 2 && timed_out {
                        error.message = format!(
                            "{label} timed out. Completed steps are saved; continue planning."
                        );
                    }
                    return Err(error);
                }
                if timed_out {
                    let next_target = target_steps.saturating_sub(1).max(PLAN_MIN_BATCH_STEPS);
                    target_steps = next_target;
                    output_budget = output_budget.min(4_096).max(2_048);
                    hint = Some(format!(
                        "The previous request timed out. Return at most {target_steps} compact workflow steps now; keep JSON small and omit commentary."
                    ));
                    progress(format!(
                        "{label} timed out; retrying with at most {target_steps} steps and {output_budget} output tokens."
                    ));
                    last_error = None;
                } else if output_limited {
                    output_budget = next_output_budget(output_budget);
                    target_steps = target_steps.saturating_sub(1).max(PLAN_MIN_BATCH_STEPS);
                    hint = Some(format!(
                        "The previous answer ran out of output space. Return at most {target_steps} compact steps with no repeated context."
                    ));
                    progress(format!(
                        "{label} ran out of output space; retrying with {output_budget} tokens and at most {target_steps} steps."
                    ));
                    last_error = None;
                } else {
                    progress(format!("{label} needs another try: {}", error.message));
                    last_error = Some(error);
                }
                continue;
            }
        };
        let finish_reason = response.finish_reason.clone();
        let text = match response.text {
            Some(text) => text,
            None => {
                let error = crate::agent::provider::invalid_response(format!(
                    "the AI provider returned no final answer (finish reason: {})",
                    finish_reason.as_deref().unwrap_or("unknown")
                ));
                if attempt == 2 {
                    return Err(error);
                }
                hint = Some(format!(
                    "Return ONLY the JSON object with at most {target_steps} compact steps; no prose."
                ));
                progress(format!("{label} returned no final answer; retrying..."));
                last_error = None;
                continue;
            }
        };
        if finish_reason.as_deref() == Some("length") {
            if attempt == 2 {
                return Err(KeresError::invalid_argument(format!(
                    "{label} exceeded its output budget even after retrying with more tokens. Try a simpler plan or fewer steps."
                )));
            }
            output_budget = next_output_budget(output_budget);
            target_steps = target_steps.min(3).max(PLAN_MIN_BATCH_STEPS);
            hint = Some(format!(
                "The previous answer was cut off. Return at most {target_steps} compact steps in this retry, with compact JSON and no repeated context."
            ));
            progress(format!(
                "{label} was cut off; retrying with {output_budget} tokens and at most {target_steps} steps."
            ));
            last_error = None;
            continue;
        }
        match parse_step_batch_for_target(&text, target) {
            Ok(batch) => return Ok((batch, target_steps)),
            Err(error) => {
                if attempt == 2 {
                    return Err(error);
                }
                target_steps = target_steps.saturating_sub(1).max(PLAN_MIN_BATCH_STEPS);
                progress(format!(
                    "{label} was not valid; retrying with at most {target_steps} steps..."
                ));
                last_error = Some(error);
                hint = Some("Return ONLY the JSON object; no prose or fences.".to_string());
            }
        }
    }
    Err(last_error.unwrap_or_else(|| KeresError::invalid_argument(format!("{label} failed"))))
}

fn system_prompt() -> String {
    format!(
        "{AUTHORING_KB}\n\nReturn ONLY one JSON object matching the output shape. \
         Do not use markdown fences. Do not add commentary. \
         Use only the allowed HumanStep kinds. Never invent selectors; use semantic \
         role/name/text and add a warning when a real page was not inspected. \
         Return the complete workflow; do not shorten or omit steps to fit a budget. \
         Keep the JSON compact and do not repeat page evidence in the output."
    )
}

fn extract_json_fragment(text: &str) -> (String, bool) {
    let start = match text.find('{') {
        Some(index) => index,
        None => return (text.trim().to_string(), false),
    };
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in text[start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + ch.len_utf8();
                    return (text[start..end].to_string(), true);
                }
                if depth < 0 {
                    break;
                }
            }
            _ => {}
        }
    }
    (text[start..].trim().to_string(), false)
}

/// Closes the structures left open by a truncated response. Returns None when
/// the fragment contains a mismatched closer instead of a simple cut.
fn close_open_json(fragment: &str) -> Option<String> {
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in fragment.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => stack.push('}'),
            '[' => stack.push(']'),
            '}' | ']' => {
                if stack.pop() != Some(ch) {
                    return None;
                }
            }
            _ => {}
        }
    }
    let mut out = fragment.trim_end().to_string();
    if in_string {
        // A dangling escape cannot be completed; drop it before the quote.
        while out.ends_with('\\') {
            out.pop();
        }
        out.push('"');
    }
    while out.ends_with(',') || out.ends_with(char::is_whitespace) {
        out.pop();
    }
    for closer in stack.into_iter().rev() {
        out.push(closer);
    }
    Some(out)
}

/// Candidate cut points, longest first. Cutting at a comma or opening
/// bracket drops an incomplete trailing member while preserving the complete
/// prefix. String contents are never cut.
fn repair_cut_points(fragment: &str) -> Vec<usize> {
    let mut points = vec![fragment.len()];
    let mut in_string = false;
    let mut escaped = false;
    for (offset, ch) in fragment.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            ',' | '{' | '[' => points.push(offset),
            _ => {}
        }
    }
    points.sort_unstable();
    points.dedup();
    points.reverse();
    points
}

fn condition_from_string(raw: &str) -> Option<serde_json::Value> {
    let text = raw.trim();
    let (left, operator, right) = if let Some((left, right)) = text.split_once("!=") {
        (left, "not_equals", right)
    } else if let Some((left, right)) = text.split_once("==") {
        (left, "equals", right)
    } else if let Some((left, right)) = text.split_once(" not contains ") {
        (left, "not_contains", right)
    } else if let Some((left, right)) = text.split_once(" contains ") {
        (left, "contains", right)
    } else if let Some(value) = text
        .strip_prefix("exists(")
        .and_then(|v| v.strip_suffix(')'))
    {
        (value, "exists", "")
    } else if let Some(value) = text
        .strip_prefix("not exists(")
        .and_then(|v| v.strip_suffix(')'))
    {
        (value, "not_exists", "")
    } else {
        return None;
    };
    let variable = left
        .trim()
        .trim_start_matches("{{")
        .trim_end_matches("}}")
        .trim();
    if variable.is_empty() || variable.contains(char::is_whitespace) {
        return None;
    }
    let expected = right
        .trim()
        .trim_matches(|ch| ch == '\'' || ch == '"')
        .to_string();
    Some(serde_json::json!({
        "source": "variable",
        "selector": variable,
        "operator": operator,
        "expected": expected,
        "timeoutMs": 0
    }))
}

fn json_string(value: &serde_json::Value, join: bool) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        serde_json::Value::Array(items) => {
            let parts = items
                .iter()
                .filter_map(|item| json_string(item, join))
                .filter(|text| !text.trim().is_empty())
                .collect::<Vec<_>>();
            if parts.is_empty() {
                None
            } else if join {
                Some(parts.join("\n"))
            } else {
                Some(parts[0].clone())
            }
        }
        serde_json::Value::Object(object) => object
            .get("text")
            .or_else(|| object.get("value"))
            .or_else(|| object.get("message"))
            .or_else(|| object.get("content"))
            .and_then(|value| json_string(value, join)),
        _ => None,
    }
}

fn set_string_field(
    object: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    join: bool,
) {
    if let Some(value) = object.get(key) {
        let next = json_string(value, join);
        match next {
            Some(text) if !text.trim().is_empty() => {
                object.insert(key.to_string(), serde_json::Value::String(text));
            }
            _ => {
                object.remove(key);
            }
        }
    }
}

fn normalize_condition_value(value: &mut serde_json::Value) {
    if let Some(condition) = value.as_str() {
        if let Some(parsed) = condition_from_string(condition) {
            *value = parsed;
        }
        return;
    }
    let Some(object) = value.as_object_mut() else {
        return;
    };
    for key in [
        "source",
        "selector",
        "operator",
        "elseAction",
        "thenDo",
        "attribute",
    ] {
        set_string_field(object, key, false);
    }
    set_string_field(object, "expected", true);
    if let Some(timeout) = object.get("timeoutMs").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    }) {
        object.insert("timeoutMs".to_string(), serde_json::json!(timeout));
    }
}

fn normalize_script_value(value: &mut serde_json::Value) {
    if value.is_string() {
        if let Some(source) = json_string(value, true) {
            *value = serde_json::json!({ "source": source, "version": 0 });
        }
        return;
    }
    let Some(object) = value.as_object_mut() else {
        return;
    };
    set_string_field(object, "source", true);
    set_string_field(object, "verifiedOutputHash", false);
    if let Some(version) = object.get("version").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    }) {
        object.insert("version".to_string(), serde_json::json!(version));
    }
    if let Some(batch) = object
        .get_mut("batch")
        .and_then(|value| value.as_object_mut())
    {
        for key in ["filePath", "format", "rowVar"] {
            set_string_field(batch, key, false);
        }
        if let Some(columns) = batch
            .get_mut("columnMap")
            .and_then(|value| value.as_object_mut())
        {
            for value in columns.values_mut() {
                let next = json_string(value, false);
                *value = serde_json::Value::String(next.unwrap_or_default());
            }
        }
    }
}

fn normalize_alert_value(value: &mut serde_json::Value) {
    if let Some(message) = json_string(value, true) {
        *value = serde_json::json!({ "title": "", "message": message });
        return;
    }
    let Some(object) = value.as_object_mut() else {
        return;
    };
    set_string_field(object, "title", true);
    set_string_field(object, "message", true);
    if let Some(remote) = object.get("remote").and_then(|value| value.as_bool()) {
        object.insert("remote".to_string(), serde_json::json!(remote));
    }
    if let Some(stop) = object
        .get("stopOnFailure")
        .and_then(|value| value.as_bool())
    {
        object.insert("stopOnFailure".to_string(), serde_json::json!(stop));
    }
}

fn normalize_step_value(mut value: serde_json::Value) -> serde_json::Value {
    let Some(object) = value.as_object_mut() else {
        return value;
    };
    for key in ["label", "text", "value"] {
        set_string_field(object, key, true);
    }
    for key in [
        "selector",
        "tag",
        "role",
        "name",
        "url",
        "variable",
        "attribute",
        "key",
        "pageUrl",
        "frameSelector",
        "kind",
    ] {
        set_string_field(object, key, false);
    }
    if let Some(seq) = object.get("seq").and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    }) {
        object.insert("seq".to_string(), serde_json::json!(seq));
    } else {
        object.insert("seq".to_string(), serde_json::json!(1));
    }
    if let Some(meta) = object
        .get_mut("meta")
        .and_then(|value| value.as_object_mut())
    {
        for (key, value) in meta.iter_mut() {
            if key == "arguments" && value.is_object() {
                *value = serde_json::Value::String(value.to_string());
            } else {
                *value = serde_json::Value::String(
                    json_string(value, true).unwrap_or_else(|| value.to_string()),
                );
            }
        }
    } else if object.contains_key("meta") {
        object.insert("meta".to_string(), serde_json::json!({}));
    }
    if let Some(condition) = object.get_mut("condition") {
        normalize_condition_value(condition);
    }
    if let Some(script) = object.get_mut("script") {
        normalize_script_value(script);
    }
    if let Some(alert) = object.get_mut("alert") {
        normalize_alert_value(alert);
    }
    if let Some(dynamic) = object
        .get_mut("dynamic")
        .and_then(|value| value.as_object_mut())
    {
        for key in [
            "containerSelector",
            "itemSelector",
            "keyAttribute",
            "value",
            "actionSelector",
            "matchMode",
        ] {
            set_string_field(dynamic, key, false);
        }
    }
    if let Some(run) = object
        .get_mut("runRecording")
        .and_then(|value| value.as_object_mut())
    {
        set_string_field(run, "recordingId", false);
        set_string_field(run, "recordingName", false);
    }
    if let Some(resilience) = object
        .get_mut("resilience")
        .and_then(|value| value.as_object_mut())
    {
        set_string_field(resilience, "onStuck", false);
        if let Some(ms) = resilience.get("settleBeforeMs").and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        }) {
            resilience.insert("settleBeforeMs".to_string(), serde_json::json!(ms));
        }
    }
    value
}

fn decode_model_plan(json: &str) -> Result<ModelPlan, KeresError> {
    let plan: ModelPlan = serde_json::from_str(json).map_err(|error| {
        KeresError::invalid_argument(format!("the AI plan was not valid workflow JSON: {error}"))
    })?;
    if plan.workflow.steps.is_empty() {
        return Err(KeresError::invalid_argument(
            "the AI plan contained no workflow steps",
        ));
    }
    for (index, value) in plan.workflow.steps.iter().enumerate() {
        let value = normalize_step_value(value.clone());
        if !value.is_object() {
            return Err(KeresError::invalid_argument(
                "workflow.steps must contain objects with seq and kind, not strings",
            ));
        }
        if value
            .get("kind")
            .and_then(|kind| kind.as_str())
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
            .is_none()
        {
            return Err(KeresError::invalid_argument(format!(
                "workflow step {} is missing a kind",
                index + 1
            )));
        }
        serde_json::from_value::<HumanStep>(value).map_err(|error| {
            KeresError::invalid_argument(format!(
                "workflow step {} is not valid: {error}",
                index + 1
            ))
        })?;
    }
    Ok(plan)
}

fn parse_plan(text: &str) -> Result<ModelPlan, KeresError> {
    let (fragment, complete) = extract_json_fragment(text);
    match decode_model_plan(&fragment) {
        Ok(plan) => return Ok(plan),
        Err(first) => {
            if !complete {
                for end in repair_cut_points(&fragment) {
                    let slice = fragment[..end]
                        .trim_end_matches(|ch: char| ch.is_whitespace() || ch == ',');
                    if let Some(candidate) = close_open_json(slice) {
                        if let Ok(mut plan) = decode_model_plan(&candidate) {
                            plan.warnings.push(
                                "The model output was truncated; Keres recovered the complete steps before the cut. Review the last step."
                                    .to_string(),
                            );
                            return Ok(plan);
                        }
                    }
                }
            }
            return Err(first);
        }
    }
}

fn sanitize_text(value: &str, max: usize) -> String {
    value.trim().chars().take(max).collect()
}

fn has_page_evidence(kind: &crate::human::recording::HumanStepKind) -> bool {
    use crate::human::recording::HumanStepKind;
    matches!(
        kind,
        HumanStepKind::Click
            | HumanStepKind::DoubleClick
            | HumanStepKind::Hover
            | HumanStepKind::Fill
            | HumanStepKind::Type
            | HumanStepKind::Select
            | HumanStepKind::Extract
            | HumanStepKind::Upload
            | HumanStepKind::Press
    )
}

fn script_capabilities(source: &str) -> Vec<&'static str> {
    let lower = source.to_ascii_lowercase();
    let mut caps = Vec::new();
    if [
        "browser_",
        "page_source",
        "page_html",
        "wait_selector",
        "wait_text",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        caps.push("browser");
    }
    if [
        "http_",
        "browser_fetch",
        "browser_sniff",
        "browser_refresh_sniff",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        caps.push("network");
    }
    if [
        "write_",
        "append_",
        "create_dir",
        "update_cell",
        "set_cell",
        "append_row",
        "rename_file",
        "copy_file",
        "move_file",
        "image_",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        caps.push("files");
    }
    if ["delete_file", "delete_dir"]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        caps.push("destructive");
    }
    caps.sort_unstable();
    caps.dedup();
    caps
}

fn add_grounding_warnings(
    workflow: &WorkflowDefinition,
    inspected: bool,
    warnings: &mut Vec<String>,
) {
    if inspected {
        return;
    }
    let mut unresolved = Vec::new();
    for step in &workflow.steps {
        if has_page_evidence(&step.kind)
            && step.selector.as_deref().unwrap_or("").trim().is_empty()
            && step.role.as_deref().unwrap_or("").trim().is_empty()
            && step.name.as_deref().unwrap_or("").trim().is_empty()
            && step.text.as_deref().unwrap_or("").trim().is_empty()
        {
            unresolved.push(format!(
                "Ground this during the run: step {} ({:?})",
                step.seq, step.kind
            ));
        }
    }
    if unresolved.len() > 8 {
        unresolved.truncate(8);
        unresolved.push("Additional element targets will be grounded during the run.".into());
    }
    warnings.extend(unresolved);
}

fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            break;
        };
        let name = after[..end].trim();
        if !name.is_empty()
            && name
                .chars()
                .all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '-')
        {
            found.push(name.to_string());
        }
        rest = &after[end + 2..];
    }
    found
}

fn collect_plan_issues(workflow: &WorkflowDefinition) -> Vec<PlanIssue> {
    let mut produced: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut issues = Vec::new();
    for step in &workflow.steps {
        let own_outputs: std::collections::HashSet<String> = step
            .variable
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        if let Some(script) = step.script.as_ref() {
            let unknown_primitives =
                crate::human::script::unknown_primitive_references(&script.source);
            if !unknown_primitives.is_empty() {
                issues.push(PlanIssue {
                    seq: step.seq,
                    kind: "unknownPrimitive".to_string(),
                    name: unknown_primitives.join(", "),
                    message: "These Rhai primitives are not registered.".to_string(),
                });
            }
            let scope: Vec<String> = produced.iter().cloned().collect();
            let unknown_values =
                crate::human::script::unknown_var_references(&script.source, &scope)
                    .into_iter()
                    .filter(|name| !unknown_primitives.contains(name))
                    .collect::<Vec<_>>();
            if !unknown_values.is_empty() {
                issues.push(PlanIssue {
                    seq: step.seq,
                    kind: "unknownVariable".to_string(),
                    name: unknown_values.join(", "),
                    message: "The Smart step reads values no earlier step produces.".to_string(),
                });
            }
        }
        let mut text = String::new();
        for field in [&step.value, &step.url, &step.key, &step.selector] {
            if let Some(value) = field.as_deref() {
                text.push_str(value);
                text.push('\n');
            }
        }
        if let Some(alert) = step.alert.as_ref() {
            text.push_str(&alert.title);
            text.push('\n');
            text.push_str(&alert.message);
            text.push('\n');
        }
        for name in placeholders(&text) {
            if !produced.contains(&name) && !own_outputs.contains(&name) {
                issues.push(PlanIssue {
                    seq: step.seq,
                    kind: "missingProducer".to_string(),
                    name: name.clone(),
                    message: format!("No earlier step produces {{{{{name}}}}}."),
                });
            }
        }
        for variable in own_outputs {
            produced.insert(variable);
        }
    }
    issues
}

fn finalize_generated_inputs(workflow: &mut WorkflowDefinition, warnings: &mut Vec<String>) {
    let produced: std::collections::HashSet<String> = workflow
        .steps
        .iter()
        .flat_map(|step| {
            step.variable
                .as_deref()
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect();
    let before = workflow.variables.len();
    workflow
        .variables
        .retain(|variable| !produced.contains(variable.name.trim()));
    if workflow.variables.len() != before {
        warnings.push(
            "Generated values are produced by earlier steps at run time, so they are not requested as inputs."
                .to_string(),
        );
    }
}

fn producer_scope(workflow: &WorkflowDefinition) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    workflow
        .steps
        .iter()
        .flat_map(|step| {
            step.variable
                .as_deref()
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

fn prepare_repair_step(
    value: serde_json::Value,
    index: usize,
    warnings: &mut Vec<String>,
) -> Result<HumanStep, KeresError> {
    let value = normalize_step_value(value);
    let mut step: HumanStep = serde_json::from_value(value).map_err(|error| {
        KeresError::invalid_argument(format!("repaired step {} is not valid: {error}", index + 1))
    })?;
    use crate::human::recording::HumanStepKind;
    if !matches!(
        step.kind,
        HumanStepKind::Ai
            | HumanStepKind::Script
            | HumanStepKind::Notify
            | HumanStepKind::SetVariable
            | HumanStepKind::Transform
    ) {
        return Err(KeresError::invalid_argument(format!(
            "repair step {} uses {:?}; repairs may only add AI, Smart, notify, or local steps",
            index + 1,
            step.kind
        )));
    }
    if step.kind == HumanStepKind::Ai {
        let prompt = step.value.as_deref().unwrap_or("").trim();
        if prompt.is_empty() {
            return Err(KeresError::invalid_argument(format!(
                "AI repair step {} needs a prompt",
                index + 1
            )));
        }
        if step.label.as_deref().unwrap_or("").trim().is_empty() {
            step.label = Some(prompt.chars().take(120).collect());
        }
        step.meta
            .entry("subtask".to_string())
            .or_insert_with(|| "true".to_string());
        step.meta.entry("doneWhen".to_string()).or_insert_with(|| {
            format!(
                "Complete the subtask described here: {}",
                prompt.chars().take(300).collect::<String>()
            )
        });
        if let Some(variable) = step
            .variable
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            step.meta
                .entry("outputs".to_string())
                .or_insert_with(|| variable.to_string());
        }
    }
    if step.kind == HumanStepKind::Script {
        let Some(script) = step.script.as_mut() else {
            return Err(KeresError::invalid_argument(format!(
                "Smart repair step {} needs script.source",
                index + 1
            )));
        };
        script.source = crate::human::script::strip_fences(&script.source);
        script.version = crate::human::script::SCRIPT_PRIMITIVES_VERSION;
        if script.source.trim().is_empty() {
            return Err(KeresError::invalid_argument(format!(
                "Smart repair step {} needs script.source",
                index + 1
            )));
        }
        crate::human::script::check_syntax(&script.source).map_err(|error| {
            KeresError::invalid_argument(format!(
                "Smart repair step {} has invalid Rhai: {error}",
                index + 1
            ))
        })?;
        {
            let script = script.clone();
            let caps = script_capabilities(&script.source);
            if !caps.is_empty() {
                step.meta
                    .insert("capabilities".to_string(), caps.join(", "));
                if caps.iter().any(|cap| *cap == "destructive") {
                    warnings.push(format!(
                        "Repaired Smart step {} can delete files inside the Keres workspace.",
                        index + 1
                    ));
                } else if caps.iter().any(|cap| *cap == "network") {
                    warnings.push(format!(
                        "Repaired Smart step {} can make network requests.",
                        index + 1
                    ));
                }
            }
        }
    }
    Ok(step)
}

fn apply_repair(
    workflow: &mut WorkflowDefinition,
    repair: &ModelRepair,
    warnings: &mut Vec<String>,
) -> Result<(), KeresError> {
    for replacement in &repair.replacements {
        let index = workflow
            .steps
            .iter()
            .position(|step| step.seq == replacement.seq)
            .ok_or_else(|| {
                KeresError::invalid_argument(format!(
                    "repair targeted missing step {}",
                    replacement.seq
                ))
            })?;
        let mut step = prepare_repair_step(replacement.step.clone(), index, warnings)?;
        step.seq = replacement.seq;
        workflow.steps[index] = step;
    }
    let mut insertions: Vec<&RepairInsertion> = repair.insertions.iter().collect();
    insertions.sort_by_key(|insertion| std::cmp::Reverse(insertion.before_seq));
    for insertion in insertions {
        let index = workflow
            .steps
            .iter()
            .position(|step| step.seq >= insertion.before_seq)
            .unwrap_or(workflow.steps.len());
        let mut prepared = Vec::with_capacity(insertion.steps.len());
        for value in &insertion.steps {
            prepared.push(prepare_repair_step(
                value.clone(),
                prepared.len(),
                warnings,
            )?);
        }
        for (offset, step) in prepared.into_iter().enumerate() {
            workflow.steps.insert(index + offset, step);
        }
    }
    for (index, step) in workflow.steps.iter_mut().enumerate() {
        step.seq = (index + 1) as u32;
    }
    Ok(())
}

const PLAN_REPAIR_BATCH_ISSUES: usize = 3;
const PLAN_REPAIR_OUTPUT_TOKENS: u32 = 4_096;
const PLAN_REPAIR_TIMEOUT_SECS: u64 = 60;
const PLAN_REPAIR_CONTEXT_RADIUS: usize = 2;

fn relevant_repair_steps(
    workflow: &WorkflowDefinition,
    issues: &[PlanIssue],
) -> Vec<serde_json::Value> {
    let mut include = std::collections::BTreeSet::new();
    for issue in issues {
        if let Some(position) = workflow.steps.iter().position(|step| step.seq == issue.seq) {
            let start = position.saturating_sub(PLAN_REPAIR_CONTEXT_RADIUS);
            let end = (position + PLAN_REPAIR_CONTEXT_RADIUS).min(workflow.steps.len() - 1);
            include.extend(start..=end);
        } else if workflow
            .steps
            .last()
            .is_some_and(|last| issue.seq > last.seq)
            && !workflow.steps.is_empty()
        {
            let start = workflow
                .steps
                .len()
                .saturating_sub(PLAN_REPAIR_CONTEXT_RADIUS + 2);
            include.extend(start..workflow.steps.len());
        }
    }
    if include.is_empty() {
        include.extend(0..workflow.steps.len().min(12));
    }
    include
        .into_iter()
        .filter_map(|index| workflow.steps.get(index))
        .filter_map(|step| serde_json::to_value(step).ok())
        .collect()
}

fn repair_plan(
    adapter: &dyn crate::agent::provider::ProviderAdapter,
    connection: &crate::agent::provider::ProviderConnection,
    model: &str,
    workflow: &mut WorkflowDefinition,
    issues: &[PlanIssue],
    prompt: &str,
    evidence: &str,
    progress: &dyn Fn(String),
) -> Result<Vec<String>, KeresError> {
    let selected: Vec<PlanIssue> = issues
        .iter()
        .take(PLAN_REPAIR_BATCH_ISSUES)
        .cloned()
        .collect();
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    let scope = producer_scope(workflow);
    let steps = serde_json::to_string_pretty(&relevant_repair_steps(workflow, &selected))
        .unwrap_or_else(|_| "[]".to_string());
    let issue_text = serde_json::to_string_pretty(&selected).unwrap_or_else(|_| "[]".to_string());
    let system = format!(
        "{AUTHORING_KB}\n\nYou are repairing a nearly valid Keres plan. Return ONLY JSON: \
         {{\"insertions\":[{{\"beforeSeq\":4,\"steps\":[WorkflowStep...]}}], \
         \"replacements\":[{{\"seq\":7,\"step\":WorkflowStep}}], \"warnings\":[]}}. \
         Fix only the listed issues in this repair pass. Insert a Smart or setVariable step to produce a missing \
         value when no equivalent exists. If a missing value is a name mismatch, replace the \
         step to reference an available variable instead. Rewrite unknown Rhai primitives using \
         registered primitives. Do not add app steps. Do not declare generated values as inputs. \
         Keep every existing step unless it must be replaced. CURRENT STEPS contains only the \
         relevant context; seq numbers are the real workflow step sequence numbers."
    );
    let message = format!(
        "USER REQUEST:\n{prompt}\n\nPAGE EVIDENCE:\n{evidence}\n\n\
         AVAILABLE VARIABLES: {}\n\nISSUES TO FIX IN THIS PASS ({} of {}):\n{issue_text}\n\n\
         CURRENT STEPS (relevant context):\n{steps}\n\nReturn the repair JSON now.",
        scope.join(", "),
        selected.len(),
        issues.len()
    );
    let label = format!(
        "Repairing plan issues ({}/{})",
        selected.len(),
        issues.len()
    );
    let repair = complete_with_retries(
        adapter,
        connection,
        model,
        &system,
        &message,
        Vec::new(),
        PLAN_REPAIR_OUTPUT_TOKENS,
        PLAN_REPAIR_TIMEOUT_SECS,
        &label,
        progress,
        parse_json_object::<ModelRepair>,
    )?;
    let mut warnings = repair.warnings.clone();
    apply_repair(workflow, &repair, &mut warnings)?;
    Ok(warnings)
}

#[allow(dead_code)]
#[allow(dead_code)]
fn validate_plan_producers(
    workflow: &mut WorkflowDefinition,
    warnings: &mut Vec<String>,
) -> Result<(), KeresError> {
    let mut produced: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut missing: Vec<(u32, String)> = Vec::new();
    for step in &workflow.steps {
        if let Some(script) = step.script.as_ref() {
            let unknown_primitives =
                crate::human::script::unknown_primitive_references(&script.source);
            if !unknown_primitives.is_empty() {
                return Err(KeresError::invalid_argument(format!(
                    "Smart step {} calls unknown Rhai primitive(s): {}. Use a registered primitive.",
                    step.seq,
                    unknown_primitives.join(", ")
                )));
            }
            let scope: Vec<String> = produced.iter().cloned().collect();
            let unknown = crate::human::script::unknown_var_references(&script.source, &scope);
            if !unknown.is_empty() {
                return Err(KeresError::invalid_argument(format!(
                    "Smart step {} references unknown values: {}. Produce them in an earlier step or use a registered Rhai primitive.",
                    step.seq,
                    unknown.join(", ")
                )));
            }
        }
        let own_outputs: std::collections::HashSet<String> = step
            .variable
            .as_deref()
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        let mut text = String::new();
        for field in [&step.value, &step.url, &step.key, &step.selector] {
            if let Some(value) = field.as_deref() {
                text.push_str(value);
                text.push('\n');
            }
        }
        if let Some(alert) = step.alert.as_ref() {
            text.push_str(&alert.title);
            text.push('\n');
            text.push_str(&alert.message);
            text.push('\n');
        }
        for name in placeholders(&text) {
            if !produced.contains(&name) && !own_outputs.contains(&name) {
                missing.push((step.seq, name));
            }
        }
        for variable in own_outputs {
            produced.insert(variable);
        }
    }
    if !missing.is_empty() {
        let summary = missing
            .iter()
            .take(8)
            .map(|(seq, name)| format!("{{{name}}} at step {seq}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(KeresError::invalid_argument(format!(
            "the plan is missing producer steps for {summary}. Add a Smart step before the first use that generates these values; do not declare generated credentials as user inputs."
        )));
    }
    let before = workflow.variables.len();
    workflow
        .variables
        .retain(|variable| !produced.contains(variable.name.trim()));
    if workflow.variables.len() != before {
        warnings.push(
            "Generated values are produced by Smart steps at run time, so they are not requested as inputs."
                .to_string(),
        );
    }
    Ok(())
}

/// Calls the configured model once and returns a validated plan + starter
/// workflow. Every supplied URL must already have been read read-only by the
/// recon layer; this function never launches a browser.
pub fn generate_plan(
    providers: &AiProviderManager,
    definition: &AgentDefinition,
    prompt: &str,
    recon: &[crate::workflows::recon::ReconPage],
    allow_vision: bool,
    target: crate::workflows::apps::PlanTarget,
    app_catalog: Option<&crate::workflows::apps::AppCatalog>,
    use_connected_apps: bool,
    checkpoint_path: Option<&Path>,
    progress: &dyn Fn(String),
) -> Result<WorkflowPlan, KeresError> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err(KeresError::invalid_argument("describe the task first"));
    }
    let (kind, model) = providers.resolve_for_run(definition.provider_id, &definition.model)?;
    let adapter = providers.adapter(kind)?;
    let connection = providers.connection_for_run(kind, &model)?;
    let supports_vision = adapter
        .known_models()
        .iter()
        .find(|entry| entry.id == model)
        .map(|entry| entry.vision)
        .unwrap_or(false);
    let use_vision = allow_vision && supports_vision && !recon.is_empty();

    let evidence = crate::workflows::recon::render_for_prompt(recon);
    let mut user_text = format!(
        "USER REQUEST:\n{prompt}\n\nREAD-ONLY PAGE EVIDENCE:\n{evidence}\n\n \
         If page evidence is absent, do not invent selectors. Return the JSON plan."
    );
    if let Some(catalog) = app_catalog {
        user_text.push_str("\n\n");
        user_text.push_str(&catalog.prompt);
        if target == crate::workflows::apps::PlanTarget::Apps {
            user_text.push_str(
                "\n\nThis is an EXTERNAL APP plan. Use app steps only with catalog slugs. \
                 Put every required app in requiredApps. Do not include browser steps.",
            );
        } else {
            user_text.push_str(
                "\n\nThis plan may combine browser steps and app steps. Use app steps only \
                 with catalog slugs and put every required app in requiredApps.",
            );
        }
    }
    if !use_vision {
        user_text.push_str("\nScreenshots were not supplied to this model; rely on page structure and explicit warnings.");
    }
    let mut images = Vec::new();
    if use_vision {
        for page in recon.iter().take(4) {
            if let Some(screenshot) = &page.screenshot {
                images.push(ChatImage {
                    mime: screenshot.mime.clone(),
                    base64: screenshot.base64.clone(),
                });
            }
        }
    }
    let mut checkpoint = checkpoint_path
        .and_then(|path| load_plan_checkpoint(path, prompt, target.as_str(), use_connected_apps));
    let resumed = checkpoint.is_some();
    if let Some(saved) = &checkpoint {
        progress(format!(
            "Resuming plan from {} completed step(s) (batch {})...",
            saved.steps.len(),
            saved.batch_index
        ));
    }
    let outline =
        if let Some(saved_outline) = checkpoint.as_ref().and_then(|saved| saved.outline.clone()) {
            saved_outline
        } else {
            progress("Planning the outline...".to_string());
            let outline_message = format!(
                "{user_text}\n\nReturn the outline JSON now. Do not include workflow.steps yet."
            );
            let fresh = complete_with_retries(
                &*adapter,
                &connection,
                &model,
                &outline_system_prompt(),
                &outline_message,
                images.clone(),
                4_096,
                90,
                "Planning the outline",
                progress,
                parse_json_object::<ModelOutline>,
            )?;
            if let Some(path) = checkpoint_path {
                let saved = PlanCheckpoint {
                    prompt: prompt.to_string(),
                    target: target.as_str().to_string(),
                    use_connected_apps,
                    knowledge_version: AUTHORING_KB_VERSION,
                    outline: Some(fresh.clone()),
                    steps: Vec::new(),
                    batch_warnings: Vec::new(),
                    complete: false,
                    batch_index: 0,
                    next_batch_steps: PLAN_INITIAL_BATCH_STEPS,
                    updated_at_ms: checkpoint_now_ms(),
                };
                save_plan_checkpoint(path, &saved);
                checkpoint = Some(saved);
            }
            fresh
        };
    progress(format!(
        "Outline ready: {} high-level step(s). Planning workflow steps...",
        outline.steps.len()
    ));

    let outline_summary = format!(
        "GOAL: {}\nRULES: {}\nHIGH-LEVEL STEPS: {}\nVARIABLES: {}\nWORKFLOW NAME: {}",
        outline.goal,
        outline.rules.join(" | "),
        outline.steps.join(" | "),
        outline
            .variables
            .iter()
            .map(|variable| variable.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        outline.workflow.name
    );
    let mut all_steps: Vec<serde_json::Value> = checkpoint
        .as_ref()
        .map(|saved| saved.steps.clone())
        .unwrap_or_default();
    let mut batch_warnings = checkpoint
        .as_ref()
        .map(|saved| saved.batch_warnings.clone())
        .unwrap_or_default();
    let mut batch_index = checkpoint
        .as_ref()
        .map(|saved| saved.batch_index)
        .unwrap_or(0);
    let mut complete = checkpoint
        .as_ref()
        .map(|saved| saved.complete)
        .unwrap_or(false);
    let mut next_batch_steps = checkpoint
        .as_ref()
        .map(|saved| saved.next_batch_steps)
        .unwrap_or(PLAN_INITIAL_BATCH_STEPS)
        .clamp(PLAN_MIN_BATCH_STEPS, PLAN_MAX_BATCH_STEPS);
    if resumed && !all_steps.is_empty() {
        progress(format!(
            "Continuing with {} completed step(s); planning from step {}.",
            all_steps.len(),
            all_steps.len() + 1
        ));
    }
    while !complete && batch_index < PLAN_MAX_BATCHES && all_steps.len() < PLAN_MAX_STEPS {
        batch_index += 1;
        let existing = all_steps
            .iter()
            .rev()
            .take(6)
            .filter_map(|value| {
                let kind = value
                    .get("kind")
                    .and_then(|kind| kind.as_str())
                    .unwrap_or("step");
                let label = value
                    .get("label")
                    .and_then(|label| label.as_str())
                    .unwrap_or(kind);
                Some(format!("{kind}: {label}"))
            })
            .collect::<Vec<_>>()
            .join(" | ");
        let batch_label = format!("Planning workflow steps ? batch {batch_index}");
        let batch_clock = Instant::now();
        let (batch, used_target) = complete_step_batch_with_retries(
            &*adapter,
            &connection,
            &model,
            &batch_system_prompt(),
            &user_text,
            &outline_summary,
            &existing,
            all_steps.len(),
            target,
            next_batch_steps,
            &batch_label,
            progress,
        )?;
        let elapsed = batch_clock.elapsed();
        batch_warnings.extend(batch.warnings);
        let before = all_steps.len();
        for value in batch.steps {
            let normalized = normalize_step_value(value);
            if normalized.is_object() {
                all_steps.push(normalized);
            }
            if all_steps.len() >= PLAN_MAX_STEPS {
                break;
            }
        }
        let added = all_steps.len() - before;
        complete = batch.complete;
        next_batch_steps = if elapsed >= PLAN_SLOW_BATCH {
            used_target.saturating_sub(1).max(PLAN_MIN_BATCH_STEPS)
        } else if elapsed <= PLAN_FAST_BATCH {
            (used_target + 1).min(PLAN_MAX_BATCH_STEPS)
        } else {
            used_target
        };
        if let Some(path) = checkpoint_path {
            let saved = PlanCheckpoint {
                prompt: prompt.to_string(),
                target: target.as_str().to_string(),
                use_connected_apps,
                knowledge_version: AUTHORING_KB_VERSION,
                outline: Some(outline.clone()),
                steps: all_steps.clone(),
                batch_warnings: batch_warnings.clone(),
                complete,
                batch_index,
                next_batch_steps,
                updated_at_ms: checkpoint_now_ms(),
            };
            save_plan_checkpoint(path, &saved);
        }
        progress(format!(
            "Workflow steps batch {batch_index}: {added} step(s) added{} ({}s, target {}).",
            if complete { "; workflow complete" } else { "" },
            elapsed.as_secs(),
            used_target
        ));
        if added == 0 && !complete {
            batch_warnings.push(format!(
                "The planner produced no new steps in batch {batch_index}; stopping before a loop."
            ));
            break;
        }
    }
    if all_steps.is_empty() {
        return Err(KeresError::invalid_argument(
            "the AI did not produce any workflow steps",
        ));
    }
    if !complete {
        batch_warnings.push(
            "The planner stopped before explicitly marking the workflow complete. Review the final steps."
                .to_string(),
        );
    }
    let mut model_plan = ModelPlan {
        goal: outline.goal,
        rules: outline.rules,
        steps: outline.steps,
        expected_output: outline.expected_output,
        variables: outline.variables,
        workflow: PlannedWorkflow {
            name: outline.workflow.name,
            goal: outline.workflow.goal,
            steps: all_steps,
            warnings: outline.workflow.warnings,
        },
        warnings: {
            let mut warnings = outline.warnings;
            warnings.extend(batch_warnings);
            warnings
        },
        required_apps: outline.required_apps,
    };

    let name = sanitize_text(&model_plan.workflow.name, 100);
    if name.is_empty() {
        return Err(KeresError::invalid_argument(
            "the AI plan needs a task name",
        ));
    }
    let goal = sanitize_text(&model_plan.goal, 50_000);
    let mut warnings = model_plan.warnings;
    for warning in &model_plan.workflow.warnings {
        if !warnings.iter().any(|existing| existing == warning) {
            warnings.push(warning.clone());
        }
    }
    let mut steps = Vec::new();
    let mut app_actions: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for (index, value) in model_plan.workflow.steps.into_iter().enumerate() {
        if !value.is_object() {
            return Err(KeresError::invalid_argument(
                "workflow.steps must contain objects with seq and kind, not strings",
            ));
        }
        let value = normalize_step_value(value);
        let mut step: HumanStep = serde_json::from_value(value).map_err(|error| {
            KeresError::invalid_argument(format!(
                "workflow step {} is not valid: {error}",
                index + 1
            ))
        })?;
        step.seq = (index + 1) as u32;
        if step.kind == crate::human::recording::HumanStepKind::Ai {
            let prompt = step.value.as_deref().unwrap_or("").trim();
            if step.label.as_deref().unwrap_or("").trim().is_empty() {
                step.label = Some(prompt.chars().take(120).collect());
            }
            step.meta
                .entry("subtask".to_string())
                .or_insert_with(|| "true".to_string());
            step.meta.entry("doneWhen".to_string()).or_insert_with(|| {
                format!(
                    "Complete the subtask described here: {}",
                    prompt.chars().take(300).collect::<String>()
                )
            });
            if let Some(variable) = step
                .variable
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                step.meta
                    .entry("outputs".to_string())
                    .or_insert_with(|| variable.to_string());
            }
        }
        if step.kind == crate::human::recording::HumanStepKind::Script {
            if let Some(script) = step.script.as_ref() {
                let caps = script_capabilities(&script.source);
                if !caps.is_empty() {
                    step.meta
                        .insert("capabilities".to_string(), caps.join(", "));
                    if caps.iter().any(|cap| *cap == "destructive") {
                        warnings.push(format!(
                            "Smart step {} can delete files inside the Keres workspace. Review its source before running.",
                            index + 1
                        ));
                    } else if caps.iter().any(|cap| *cap == "network") {
                        warnings.push(format!(
                            "Smart step {} can make network requests. Review its source before running.",
                            index + 1
                        ));
                    }
                }
            }
        }
        if !use_connected_apps && step.kind == crate::human::recording::HumanStepKind::App {
            warnings.push(
                "Removed an app step because external apps are not enabled for this plan."
                    .to_string(),
            );
            continue;
        }
        if app_catalog.is_some() {
            if step.kind == crate::human::recording::HumanStepKind::App {
                let slug = step.meta.get("toolSlug").cloned().unwrap_or_default();
                let toolkit = app_catalog
                    .and_then(|catalog| catalog.slugs.get(&slug))
                    .cloned();
                match toolkit {
                    Some(toolkit) => {
                        app_actions.entry(toolkit).or_default().push(slug);
                        step.meta.remove("allowDestructive");
                    }
                    None => {
                        warnings.push(format!(
                            "Removed an app step with an unknown or unavailable action slug ({}).",
                            if slug.is_empty() {
                                "missing"
                            } else {
                                slug.as_str()
                            }
                        ));
                        continue;
                    }
                }
            } else if target == crate::workflows::apps::PlanTarget::Apps
                && crate::human::recording::step_requires_live_page(&step, &|_| None)
            {
                warnings.push(
                    "Removed a browser step because this is an external-app plan.".to_string(),
                );
                continue;
            }
        }
        if let Some(script) = step.script.as_mut() {
            script.source = crate::human::script::strip_fences(&script.source);
            script.version = crate::human::script::SCRIPT_PRIMITIVES_VERSION;
            crate::human::script::check_syntax(&script.source).map_err(|error| {
                KeresError::invalid_argument(format!(
                    "workflow step {} has an invalid Rhai script: {error}",
                    index + 1
                ))
            })?;
        }
        steps.push(step);
    }
    let has_browser_steps = steps.iter().any(|step| {
        crate::human::recording::step_requires_live_page(step, &|_| None)
            || (step.kind == crate::human::recording::HumanStepKind::Ai
                && target != crate::workflows::apps::PlanTarget::Apps)
    });
    let has_app_steps = steps
        .iter()
        .any(|step| step.kind == crate::human::recording::HumanStepKind::App);
    let final_target = match target {
        crate::workflows::apps::PlanTarget::Auto if has_browser_steps && has_app_steps => "mixed",
        crate::workflows::apps::PlanTarget::Auto if has_app_steps => "apps",
        crate::workflows::apps::PlanTarget::Auto => "browser",
        other => other.as_str(),
    };
    let mut workflow = WorkflowDefinition {
        schema_version: WORKFLOW_SCHEMA_VERSION,
        workflow_id: String::new(),
        revision: 1,
        name,
        goal: if model_plan.workflow.goal.trim().is_empty() {
            goal.clone()
        } else {
            sanitize_text(&model_plan.workflow.goal, 50_000)
        },
        source: WorkflowSource {
            kind: WorkflowSourceKind::Template,
            legacy_recording_id: None,
            agent_id: Some(definition.id.clone()),
            source_execution_id: None,
        },
        steps,
        variables: model_plan
            .variables
            .iter()
            .map(|variable| WorkflowVariable {
                name: variable.name.trim().to_string(),
                description: variable.description.trim().to_string(),
                secret: variable.secret,
            })
            .collect(),
        settings: WorkflowSettings::default(),
        requirements: WorkflowRequirements::default(),
        default_profile_id: if !has_browser_steps {
            None
        } else {
            Some(definition.profile_id.clone()).filter(|profile| !profile.trim().is_empty())
        },
        warnings: Vec::new(),
        created_at_ms: 0,
        updated_at_ms: 0,
        authority: None,
    };
    progress("Validating the plan...".to_string());
    let mut repair_warnings = Vec::new();
    for round in 0..3 {
        let issues = collect_plan_issues(&workflow);
        if issues.is_empty() {
            break;
        }
        progress(format!(
            "Plan validation found {} issue(s); repairing up to {} in this pass...",
            issues.len(),
            PLAN_REPAIR_BATCH_ISSUES
        ));
        let notes = repair_plan(
            &*adapter,
            &connection,
            &model,
            &mut workflow,
            &issues,
            prompt,
            &evidence,
            progress,
        )?;
        repair_warnings.extend(notes);
        progress(format!(
            "Plan repair pass {} finished; validating again...",
            round + 1
        ));
    }
    let unresolved = collect_plan_issues(&workflow);
    if !unresolved.is_empty() {
        let summary = unresolved
            .iter()
            .take(8)
            .map(|issue| format!("{} at step {}: {}", issue.name, issue.seq, issue.message))
            .collect::<Vec<_>>()
            .join("; ");
        let available = producer_scope(&workflow);
        let available_text = if available.is_empty() {
            "(none)".to_string()
        } else {
            available.join(", ")
        };
        return Err(KeresError::invalid_argument(format!(
            "The plan still has unresolved issues after automatic repair: {summary}. Available values: {available_text}. Add a producer step or update the affected step, then regenerate."
        )));
    }
    warnings.extend(repair_warnings);
    finalize_generated_inputs(&mut workflow, &mut warnings);

    let mut apps = Vec::new();
    if !use_connected_apps {
        model_plan.required_apps.clear();
    }
    if let Some(catalog) = app_catalog {
        for required in model_plan.required_apps {
            let toolkit = required.toolkit.trim();
            if !required.reason.trim().is_empty() {
                warnings.push(format!("{}: {}", toolkit, required.reason.trim()));
            }
            if let Some(app) =
                catalog.plan_app(toolkit, app_actions.remove(toolkit).unwrap_or_default())
            {
                apps.push(app);
            } else {
                warnings.push(format!(
                    "The plan requested an unavailable app ({}); connect or choose another service.",
                    toolkit
                ));
            }
        }
        for (toolkit, actions) in app_actions {
            if let Some(app) = catalog.plan_app(&toolkit, actions) {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|left, right| left.name.cmp(&right.name));
    apps.dedup_by(|left, right| left.toolkit == right.toolkit);
    for app in &apps {
        if !app.connected {
            warnings.push(format!(
                "Connect {} before running this app plan.",
                app.name
            ));
        }
    }
    add_grounding_warnings(&workflow, !recon.is_empty(), &mut warnings);
    workflow.warnings = warnings.clone();
    workflow.normalize();
    workflow.validate()?;
    if kind == crate::agent::model::ProviderKind::Managed {
        log::info!(
            "workflow plan: managed route, pages={} steps={}",
            recon.len(),
            workflow.steps.len()
        );
    } else {
        log::info!(
            "workflow plan: provider={} model={} vision={} pages={} steps={}",
            kind.as_str(),
            model,
            use_vision,
            recon.len(),
            workflow.steps.len()
        );
    }
    if let Some(path) = checkpoint_path {
        remove_plan_checkpoint(path);
    }
    Ok(WorkflowPlan {
        schema_version: 1,
        knowledge_version: AUTHORING_KB_VERSION,
        goal,
        rules: model_plan
            .rules
            .into_iter()
            .map(|rule| sanitize_text(&rule, 500))
            .filter(|rule| !rule.is_empty())
            .take(12)
            .collect(),
        steps: model_plan
            .steps
            .into_iter()
            .map(|step| sanitize_text(&step, 800))
            .filter(|step| !step.is_empty())
            .take(30)
            .collect(),
        expected_output: model_plan
            .expected_output
            .map(|value| sanitize_text(&value, 500))
            .filter(|value| !value.is_empty()),
        variables: model_plan.variables,
        workflow,
        warnings,
        provider: if kind == crate::agent::model::ProviderKind::Managed {
            String::new()
        } else {
            kind.as_str().to_string()
        },
        model: if kind == crate::agent::model::ProviderKind::Managed {
            String::new()
        } else {
            model.clone()
        },
        managed: kind == crate::agent::model::ProviderKind::Managed,
        vision_used: if kind == crate::agent::model::ProviderKind::Managed {
            false
        } else {
            use_vision
        },
        target: final_target.to_string(),
        apps,
        recon: recon.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::provider::ChatResponse;
    use crate::human::recording::HumanStepKind;
    use crate::workflows::model::step_map;

    #[test]
    fn knowledge_base_stays_inside_the_prompt_budget() {
        assert!(AUTHORING_KB.len() >= MIN_AUTHORING_KB_BYTES);
        assert!(AUTHORING_KB.len() <= MAX_AUTHORING_KB_BYTES);
        assert!(AUTHORING_KB.contains("Allowed step kinds"));
        assert!(AUTHORING_KB.contains("Never invent"));
        assert!(AUTHORING_KB.contains("AI subtask first"));
        assert!(!AUTHORING_KB.contains("Prefer native deterministic steps"));
    }

    #[test]
    fn normalizes_malformed_step_fields_before_validation() {
        let cases = vec![
            serde_json::json!({"kind":"fill","selector":["#email"],"value":["a@example.com"]}),
            serde_json::json!({"kind":"navigate","url":["https://example.com"]}),
            serde_json::json!({"kind":"if","condition":{"source":"variable","selector":"done","operator":"equals","expected":["false"]}}),
            serde_json::json!({"kind":"script","script":"let x = 1;"}),
            serde_json::json!({"kind":"notify","alert":"Done"}),
            serde_json::json!({"kind":"app","meta":{"toolSlug":["SLACK_SEND_MESSAGE"],"arguments":{"channel":"#ops"}}}),
        ];
        for (index, value) in cases.into_iter().enumerate() {
            let normalized = normalize_step_value(value);
            serde_json::from_value::<HumanStep>(normalized)
                .unwrap_or_else(|error| panic!("case {index} failed: {error}"));
        }
    }

    #[test]
    fn output_budget_grows_after_a_length_cutoff() {
        assert_eq!(next_output_budget(4_096), 8_192);
        assert_eq!(next_output_budget(8_192), 16_384);
        assert_eq!(next_output_budget(16_384), 16_384);
    }

    #[test]
    fn timeout_errors_are_classified_without_matching_unrelated_failures() {
        let timeout = KeresError::new(
            "MANAGED_AI_UNAVAILABLE",
            crate::errors::ErrorCategory::Agent,
            "Managed AI took too long on this step. Retrying with a smaller batch.",
        )
        .with_context("status 504");
        assert!(is_timeout_error(&timeout));
        let invalid = KeresError::invalid_argument("workflow.steps must contain objects");
        assert!(!is_timeout_error(&invalid));
    }

    #[test]
    fn plan_checkpoint_round_trips_and_ignores_a_different_prompt() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("checkpoints").join("plan_1.json");
        let saved = PlanCheckpoint {
            prompt: "Find businesses".to_string(),
            target: "browser".to_string(),
            use_connected_apps: false,
            knowledge_version: AUTHORING_KB_VERSION,
            outline: Some(ModelOutline {
                goal: "Find businesses".to_string(),
                rules: Vec::new(),
                steps: vec!["Search".to_string()],
                expected_output: Some("CSV".to_string()),
                variables: Vec::new(),
                workflow: OutlineWorkflow {
                    name: "Businesses".to_string(),
                    goal: "Find businesses".to_string(),
                    warnings: Vec::new(),
                },
                warnings: Vec::new(),
                required_apps: Vec::new(),
            }),
            steps: vec![serde_json::json!({
                "seq": 1, "kind": "ai", "label": "Search", "value": "Search for businesses"
            })],
            batch_warnings: Vec::new(),
            complete: false,
            batch_index: 1,
            next_batch_steps: 3,
            updated_at_ms: checkpoint_now_ms(),
        };
        save_plan_checkpoint(&path, &saved);
        let loaded = load_plan_checkpoint(&path, "Find businesses", "browser", false)
            .expect("checkpoint should load");
        assert_eq!(loaded.steps.len(), 1);
        assert_eq!(loaded.next_batch_steps, 3);
        assert!(load_plan_checkpoint(&path, "A different prompt", "browser", false).is_none());
    }

    struct BatchRetryAdapter {
        responses: std::sync::Mutex<std::collections::VecDeque<Result<ChatResponse, KeresError>>>,
        requests: std::sync::Mutex<Vec<ChatRequest>>,
    }

    impl BatchRetryAdapter {
        fn new(responses: Vec<Result<ChatResponse, KeresError>>) -> Self {
            Self {
                responses: std::sync::Mutex::new(responses.into_iter().collect()),
                requests: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<ChatRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl crate::agent::provider::ProviderAdapter for BatchRetryAdapter {
        fn kind(&self) -> crate::agent::model::ProviderKind {
            crate::agent::model::ProviderKind::Mock
        }

        fn known_models(&self) -> Vec<crate::agent::provider::ModelInfo> {
            Vec::new()
        }

        fn list_models(
            &self,
            _connection: &crate::agent::provider::ProviderConnection,
        ) -> Result<Vec<crate::agent::provider::ModelInfo>, KeresError> {
            Ok(Vec::new())
        }

        fn complete(
            &self,
            _connection: &crate::agent::provider::ProviderConnection,
            request: ChatRequest,
        ) -> Result<ChatResponse, KeresError> {
            self.requests.lock().unwrap().push(request);
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| {
                    Err(KeresError::internal(
                        "test adapter ran out of seeded responses",
                    ))
                })
        }
    }

    fn batch_response(steps: usize, complete: bool) -> ChatResponse {
        let steps = (0..steps)
            .map(|index| {
                serde_json::json!({
                    "seq": index + 1,
                    "kind": "ai",
                    "label": format!("Step {}", index + 1),
                    "value": format!("Do part {}", index + 1),
                })
            })
            .collect::<Vec<_>>();
        ChatResponse {
            text: Some(
                serde_json::json!({
                    "steps": steps,
                    "complete": complete,
                    "warnings": []
                })
                .to_string(),
            ),
            finish_reason: Some("stop".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn timeout_retries_a_batch_with_fewer_steps_and_tokens() {
        let adapter = BatchRetryAdapter::new(vec![
            Err(KeresError::new(
                "MANAGED_AI_UNAVAILABLE",
                crate::errors::ErrorCategory::Agent,
                "Managed AI took too long on this step. Retrying with a smaller batch.",
            )
            .with_context("status 504")),
            Ok(batch_response(3, false)),
        ]);
        let connection = crate::agent::provider::ProviderConnection {
            api_key: String::new(),
            base_url: None,
        };
        let progress = std::sync::Mutex::new(Vec::<String>::new());
        let (batch, target_steps) = complete_step_batch_with_retries(
            &adapter,
            &connection,
            "mock-model",
            "system",
            "user request",
            "outline",
            "(none yet)",
            0,
            crate::workflows::apps::PlanTarget::Browser,
            PLAN_INITIAL_BATCH_STEPS,
            "Planning workflow steps batch 1",
            &|message| progress.lock().unwrap().push(message),
        )
        .expect("retry with smaller batch should succeed");
        assert_eq!(batch.steps.len(), 3);
        assert_eq!(target_steps, PLAN_INITIAL_BATCH_STEPS - 1);
        let requests = adapter.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[0]
            .messages
            .first()
            .map(|message| message.text.as_str())
            .unwrap_or("")
            .contains("up to 4 workflow steps"));
        assert!(requests[1]
            .messages
            .first()
            .map(|message| message.text.as_str())
            .unwrap_or("")
            .contains("at most 3 workflow steps"));
        assert!(requests[1].max_tokens <= 4_096);
        assert!(progress
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("timed out; retrying with at most 3 steps")));
    }

    #[test]
    fn length_cutoff_escalates_tokens_and_reduces_steps() {
        let mut truncated = batch_response(3, false);
        truncated.finish_reason = Some("length".to_string());
        let adapter = BatchRetryAdapter::new(vec![Ok(truncated), Ok(batch_response(2, true))]);
        let connection = crate::agent::provider::ProviderConnection {
            api_key: String::new(),
            base_url: None,
        };
        let (batch, target_steps) = complete_step_batch_with_retries(
            &adapter,
            &connection,
            "mock-model",
            "system",
            "user request",
            "outline",
            "(none yet)",
            0,
            crate::workflows::apps::PlanTarget::Browser,
            4,
            "Planning workflow steps batch 1",
            &|_| {},
        )
        .expect("length retry should succeed");
        assert!(batch.complete);
        assert_eq!(target_steps, 3);
        let requests = adapter.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].max_tokens > requests[0].max_tokens);
    }

    #[test]
    fn planning_rejects_deterministic_browser_steps() {
        let click = serde_json::json!({
            "steps": [{"seq": 1, "kind": "click", "role": "button", "name": "Sign in"}],
            "complete": false
        });
        assert!(parse_step_batch_for_target(
            &click.to_string(),
            crate::workflows::apps::PlanTarget::Browser
        )
        .is_err());

        let ai = serde_json::json!({
            "steps": [{
                "seq": 1,
                "kind": "ai",
                "label": "Sign in",
                "value": "Subtask: sign in and reach the dashboard.",
                "meta": {"doneWhen": "The dashboard is visible"}
            }],
            "complete": false
        });
        assert!(parse_step_batch_for_target(
            &ai.to_string(),
            crate::workflows::apps::PlanTarget::Browser
        )
        .is_ok());

        let smart = serde_json::json!({
            "steps": [{
                "seq": 1,
                "kind": "script",
                "label": "Generate credentials",
                "variable": "username,password",
                "script": {"version": 11, "source": "let u = random_fresh_string(8); let p = random_fresh_password(16); #{username:u, password:p}"}
            }],
            "complete": false
        });
        assert!(parse_step_batch_for_target(
            &smart.to_string(),
            crate::workflows::apps::PlanTarget::Browser
        )
        .is_ok());
    }

    #[test]
    fn normalizes_string_conditions_into_human_conditions() {
        let parsed = condition_from_string("{{done}} == 'false'").expect("condition");
        assert_eq!(parsed["source"], "variable");
        assert_eq!(parsed["selector"], "done");
        assert_eq!(parsed["operator"], "equals");
        assert_eq!(parsed["expected"], "false");
        assert_eq!(
            condition_from_string("{{status}} != 'ready'").unwrap()["operator"],
            "not_equals"
        );
        assert_eq!(
            condition_from_string("exists({{email}})").unwrap()["operator"],
            "exists"
        );
    }

    #[test]
    fn plan_validation_requires_an_earlier_producer() {
        use crate::human::recording::HumanStepKind;
        use crate::workflows::model::{
            step_map, WorkflowDefinition, WorkflowSource, WorkflowSourceKind,
        };

        let mut step = step_map(1, HumanStepKind::Ai);
        step.value = Some("Fill the form with {{nairaland_password}}".to_string());
        let mut workflow = WorkflowDefinition {
            schema_version: 1,
            workflow_id: "wf_test".to_string(),
            revision: 1,
            name: "Account".to_string(),
            goal: "Create an account".to_string(),
            source: WorkflowSource {
                kind: WorkflowSourceKind::Template,
                legacy_recording_id: None,
                agent_id: None,
                source_execution_id: None,
            },
            steps: vec![step],
            variables: vec![crate::workflows::model::WorkflowVariable {
                name: "nairaland_password".to_string(),
                description: "password".to_string(),
                secret: true,
            }],
            settings: Default::default(),
            requirements: Default::default(),
            default_profile_id: None,
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 1,
            authority: None,
        };
        let mut warnings = Vec::new();
        let error = validate_plan_producers(&mut workflow, &mut warnings).unwrap_err();
        assert!(error.message.contains("missing producer steps"));
        assert!(error.message.contains("Smart step"));
    }

    #[test]
    fn repair_inserts_a_missing_producer() {
        use crate::human::recording::HumanStepKind;
        use crate::workflows::model::{
            step_map, WorkflowDefinition, WorkflowSource, WorkflowSourceKind,
        };

        let mut ai = step_map(1, HumanStepKind::Ai);
        ai.value = Some("Use {{max_email_attempts}} to bound retries".to_string());
        let mut workflow = WorkflowDefinition {
            schema_version: 1,
            workflow_id: "wf_repair".to_string(),
            revision: 1,
            name: "Repair".to_string(),
            goal: "Repair a missing value".to_string(),
            source: WorkflowSource {
                kind: WorkflowSourceKind::Template,
                legacy_recording_id: None,
                agent_id: None,
                source_execution_id: None,
            },
            steps: vec![ai],
            variables: Vec::new(),
            settings: Default::default(),
            requirements: Default::default(),
            default_profile_id: None,
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 1,
            authority: None,
        };
        let issues = collect_plan_issues(&workflow);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].kind, "missingProducer");
        let repair = ModelRepair {
            insertions: vec![RepairInsertion {
                before_seq: 1,
                steps: vec![serde_json::json!({
                    "kind": "setVariable",
                    "variable": "max_email_attempts",
                    "value": "3"
                })],
            }],
            replacements: Vec::new(),
            warnings: Vec::new(),
        };
        let mut warnings = Vec::new();
        apply_repair(&mut workflow, &repair, &mut warnings).unwrap();
        assert!(collect_plan_issues(&workflow).is_empty());
        assert_eq!(workflow.steps.len(), 2);
    }

    #[test]
    fn repair_can_replace_a_step_to_use_an_existing_value() {
        use crate::human::recording::HumanStepKind;
        use crate::workflows::model::{
            step_map, WorkflowDefinition, WorkflowSource, WorkflowSourceKind,
        };

        let mut produce = step_map(1, HumanStepKind::SetVariable);
        produce.variable = Some("max_attempts".to_string());
        produce.value = Some("3".to_string());
        let mut ai = step_map(2, HumanStepKind::Ai);
        ai.value = Some("Use {{max_email_attempts}}".to_string());
        let mut workflow = WorkflowDefinition {
            schema_version: 1,
            workflow_id: "wf_repair_replace".to_string(),
            revision: 1,
            name: "Repair".to_string(),
            goal: "Repair a name mismatch".to_string(),
            source: WorkflowSource {
                kind: WorkflowSourceKind::Template,
                legacy_recording_id: None,
                agent_id: None,
                source_execution_id: None,
            },
            steps: vec![produce, ai],
            variables: Vec::new(),
            settings: Default::default(),
            requirements: Default::default(),
            default_profile_id: None,
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 1,
            authority: None,
        };
        assert_eq!(collect_plan_issues(&workflow).len(), 1);
        let mut replacement = step_map(2, HumanStepKind::Ai);
        replacement.value = Some("Use {{max_attempts}}".to_string());
        let repair = ModelRepair {
            insertions: Vec::new(),
            replacements: vec![RepairReplacement {
                seq: 2,
                step: serde_json::to_value(replacement).unwrap(),
            }],
            warnings: Vec::new(),
        };
        let mut warnings = Vec::new();
        apply_repair(&mut workflow, &repair, &mut warnings).unwrap();
        assert!(collect_plan_issues(&workflow).is_empty());
    }

    #[test]
    fn parser_accepts_a_minimal_plan() {
        let json = serde_json::json!({
            "goal": "Open the dashboard",
            "rules": ["Use https"],
            "steps": ["Open the dashboard"],
            "workflow": {
                "name": "Open dashboard",
                "steps": [step_map(1, HumanStepKind::Navigate)]
            }
        });
        let plan = parse_plan(&json.to_string()).unwrap();
        assert_eq!(plan.workflow.name, "Open dashboard");
    }

    #[test]
    fn parser_accepts_a_chunked_outline() {
        let json = serde_json::json!({
            "goal": "Send a report",
            "rules": ["Use the connected app"],
            "steps": ["Open the app", "Send the report"],
            "expectedOutput": "A sent report",
            "variables": [],
            "workflow": {"name": "Send report", "goal": "Send it"},
            "warnings": [],
            "requiredApps": [{"toolkit": "slack", "reason": "Send the message"}]
        });
        let outline = parse_json_object::<ModelOutline>(&json.to_string()).unwrap();
        assert_eq!(outline.workflow.name, "Send report");
        assert_eq!(outline.required_apps.len(), 1);
    }

    #[test]
    fn parser_validates_and_normalizes_a_step_batch() {
        let json = serde_json::json!({
            "steps": [
                {"seq": 1, "kind": "navigate", "url": ["https://example.com"]},
                {"seq": 2, "kind": "fill", "selector": ["#email"], "value": ["a@example.com"]}
            ],
            "complete": false,
            "warnings": []
        });
        let batch = parse_step_batch(&json.to_string()).unwrap();
        assert_eq!(batch.steps.len(), 2);
        assert!(!batch.complete);
    }

    #[test]
    fn parser_rejects_an_invalid_step_batch() {
        let json = serde_json::json!({
            "steps": [{"seq": 1, "kind": "not-a-real-step"}],
            "complete": false
        });
        assert!(parse_step_batch(&json.to_string()).is_err());
    }

    #[test]
    fn parser_recovers_a_complete_prefix_after_truncation() {
        let json = serde_json::json!({
            "goal": "Open the dashboard",
            "workflow": {
                "name": "Open dashboard",
                "steps": [
                    {"seq": 1, "kind": "navigate", "url": "https://example.com"},
                    {"seq": 2, "kind": "click", "role": "button", "name": "Continue"}
                ]
            }
        });
        let text = json.to_string();
        let cut = text.find("{\"kind\":\"click\"").expect("second step");
        let plan = parse_plan(&text[..cut]).expect("recovered truncation");
        assert_eq!(plan.workflow.steps.len(), 1);
        assert!(plan
            .warnings
            .iter()
            .any(|warning| warning.contains("truncated")));
    }

    #[test]
    fn parser_closes_a_string_cut_mid_value() {
        let text = r#"{"goal":"Open the dashboard","workflow":{"name":"Open dashboard","steps":[{"seq":1,"kind":"navigate","url":"https://example.com"},{"seq":2,"kind":"click","role":"button","name":"Continue"}]}}"#;
        let cut = text.find("Continue").expect("name value");
        let plan = parse_plan(&text[..cut]).expect("closed string");
        assert_eq!(plan.workflow.steps.len(), 2);
    }

    #[test]
    fn parser_rejects_unrecoverable_truncation() {
        assert!(parse_plan("{\"goal\":\"x\",\"workflow\":").is_err());
    }

    #[test]
    fn parser_rejects_an_empty_workflow() {
        let json = serde_json::json!({
            "goal": "Nothing",
            "workflow": {"name": "Nothing", "steps": []}
        });
        assert!(parse_plan(&json.to_string()).is_err());
    }
}
