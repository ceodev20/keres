//! Canonical workflow IPC (ADR-074).
//!
//! These commands are additive: legacy `human_recording_*` and `recording_*`
//! commands keep working. Listing and loading merge legacy recordings so the
//! cutover can be gradual; saving always writes the canonical store.

use std::collections::HashSet;

use serde::Deserialize;
use tauri::{Emitter, State};

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::workflows::convert;
use crate::workflows::migrate::{migrate_legacy, WorkflowMigrationReport};
use crate::workflows::model::WorkflowDefinition;
use crate::workflows::store::WorkflowStore;

fn store(state: &AppState) -> WorkflowStore {
    WorkflowStore::new(state.workspace().storage.workflows_dir.clone())
}

fn safe_plan_id(plan_id: &str) -> String {
    let cleaned: String = plan_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if cleaned.is_empty() {
        "plan".to_string()
    } else {
        cleaned
    }
}

fn not_found(id: &str) -> KeresError {
    KeresError::new(
        "WORKFLOW_NOT_FOUND",
        crate::errors::ErrorCategory::Agent,
        format!("workflow '{id}' was not found"),
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowPlanRequest {
    pub prompt: String,
    pub agent_id: String,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub urls: Vec<String>,
    #[serde(default)]
    pub allow_vision: bool,
    /// "browser" (default) or "apps" for external-app planning.
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub plan_id: Option<String>,
    #[serde(default)]
    pub use_connected_apps: bool,
}

/// Plan a workflow from English and optional read-only page reading.
/// The browser recon is read-only: no submits, creates, sends, or deletes.
#[tauri::command]
pub async fn workflow_plan(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    request: WorkflowPlanRequest,
) -> Result<crate::workflows::authoring::WorkflowPlan, KeresErrorDto> {
    if request.prompt.trim().is_empty() {
        return Err(KeresError::invalid_argument("describe the task first").into());
    }
    if request.agent_id.trim().is_empty() {
        return Err(KeresError::invalid_argument("choose an AI agent first").into());
    }
    let workspace = state.workspace();
    workspace
        .enterprise
        .enforce_local(crate::enterprise::authz::Permission::AgentExecute, None)
        .map_err(KeresErrorDto::from)?;
    let agents = workspace.agents.clone();
    let profiles = workspace.profiles.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    let request_agent = request.agent_id.clone();
    let request_profile = request.profile_id.clone();
    let urls = request.urls;
    let prompt = request.prompt;
    let allow_vision = request.allow_vision;
    let target = crate::workflows::apps::PlanTarget::from_request(request.target.as_deref());
    let use_connected_apps = request.use_connected_apps;
    let composio = state.composio.clone();
    let plan_id = request
        .plan_id
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("plan_{}", crate::runtime::model::now_millis()));
    let checkpoint_path = Some(
        workspace
            .storage
            .data_dir
            .join("plan-checkpoints")
            .join(format!("{}.json", safe_plan_id(&plan_id))),
    );
    let emit = {
        let app = app.clone();
        let plan_id = plan_id.clone();
        move |stage: &str, level: &str, message: String| {
            let _ = app.emit(
                "workflow-plan://progress",
                serde_json::json!({
                    "planId": plan_id,
                    "stage": stage,
                    "level": level,
                    "message": message,
                    "target": target.as_str(),
                }),
            );
        }
    };
    emit("starting", "info", "Preparing the plan...".to_string());
    let emit_for_worker = emit.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let definition = agents.store.load(&request_agent)?;
        let profile_id = request_profile
            .filter(|profile| !profile.trim().is_empty())
            .unwrap_or_else(|| definition.profile_id.clone());
        let recon = if target != crate::workflows::apps::PlanTarget::Apps
            && !urls.is_empty()
            && !profile_id.trim().is_empty()
        {
            emit_for_worker(
                "recon",
                "info",
                format!("Opening {} page(s) to read...", urls.len()),
            );
            let progress = |message: String| emit_for_worker("recon", "info", message);
            let pages = crate::workflows::recon::inspect_urls(
                &profiles,
                &sessions,
                &automation,
                &profile_id,
                &urls,
                &progress,
            )?;
            emit_for_worker("recon", "info", format!("Read {} page(s).", pages.len()));
            pages
        } else {
            Vec::new()
        };
        let app_catalog = if use_connected_apps {
            emit_for_worker(
                "catalog",
                "info",
                "Checking external integrations and available apps...".to_string(),
            );
            let catalog = crate::workflows::apps::build_catalog(&composio, &prompt);
            emit_for_worker(
                "catalog",
                "info",
                format!(
                    "App catalog ready: {} app(s), {} action(s).",
                    catalog.apps.len(),
                    catalog.slugs.len()
                ),
            );
            Some(catalog)
        } else {
            None
        };
        emit_for_worker("model", "info", "Planning the workflow...".to_string());
        let result = agents.plan_workflow(
            &request_agent,
            &prompt,
            &recon,
            allow_vision,
            target,
            app_catalog.as_ref(),
            use_connected_apps,
            checkpoint_path.as_deref(),
            &|message| emit_for_worker("model", "info", message),
        );
        match result {
            Ok(plan) => {
                emit_for_worker(
                    "done",
                    "info",
                    "Plan ready. Review the steps before running.".to_string(),
                );
                Ok(plan)
            }
            Err(error) => {
                emit_for_worker("failed", "error", error.message.clone());
                Err(error)
            }
        }
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "workflow plan task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Lists canonical workflows plus legacy recordings that have not been
/// migrated yet. Canonical entries win on id collisions.
#[tauri::command]
pub fn workflow_list(state: State<'_, AppState>) -> Result<Vec<WorkflowDefinition>, KeresErrorDto> {
    let store = store(&state);
    let mut out = store.list()?;
    let mut known: HashSet<String> = out.iter().map(|w| w.workflow_id.clone()).collect();

    for recording in state.workspace().human_recordings.list()? {
        if known.insert(recording.recording_id.clone()) {
            out.push(WorkflowDefinition::from_human(recording));
        }
    }
    for recording in state.workspace().recordings.list()? {
        if known.insert(recording.recording_id.clone()) {
            out.push(convert::from_agent(recording));
        }
    }
    out.sort_by_key(|workflow| std::cmp::Reverse(workflow.updated_at_ms));
    Ok(out)
}

#[tauri::command]
pub fn workflow_get(
    state: State<'_, AppState>,
    workflow_id: String,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    let store = store(&state);
    if store.exists(&workflow_id) {
        return store.load(&workflow_id).map_err(Into::into);
    }
    if let Ok(recording) = state.workspace().human_recordings.load(&workflow_id) {
        return Ok(WorkflowDefinition::from_human(recording));
    }
    if let Ok(recording) = state.workspace().recordings.load(&workflow_id) {
        return Ok(convert::from_agent(recording));
    }
    Err(not_found(&workflow_id).into())
}

/// Saves a canonical workflow. The caller owns revisioning today; missing ids,
/// timestamps, and top-level sequences are normalized here.
#[tauri::command]
pub fn workflow_save(
    state: State<'_, AppState>,
    mut workflow: WorkflowDefinition,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    workflow.normalize();
    workflow.validate().map_err(KeresErrorDto::from)?;
    store(&state).save(&workflow).map_err(KeresErrorDto::from)?;
    Ok(workflow)
}

/// Returns a canonical workflow for a legacy recording, writing it on first
/// use. This is the bridge existing authoring flows call after saving a
/// recording, so the canonical store becomes populated without a bulk rewrite.
#[tauri::command]
pub fn workflow_ensure(
    state: State<'_, AppState>,
    recording_id: String,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    let store = store(&state);
    if store.exists(&recording_id) {
        return store.load(&recording_id).map_err(Into::into);
    }
    let workflow = if let Ok(recording) = state.workspace().human_recordings.load(&recording_id) {
        WorkflowDefinition::from_human(recording)
    } else if let Ok(recording) = state.workspace().recordings.load(&recording_id) {
        convert::from_agent(recording)
    } else {
        return Err(not_found(&recording_id).into());
    };
    if workflow.steps.is_empty() {
        return Err(
            KeresError::invalid_argument("the recording has no steps to canonicalize").into(),
        );
    }
    store.save(&workflow).map_err(KeresErrorDto::from)?;
    Ok(workflow)
}

/// AI-step promotion verdicts from the most recent successful task run.
#[tauri::command]
pub fn workflow_promote_preview(
    state: State<'_, AppState>,
    workflow_id: String,
) -> Result<Vec<crate::human::promote::PromotedCandidate>, KeresErrorDto> {
    let workspace = state.workspace();
    let stash = workspace
        .promote_stash
        .lock()
        .map_err(|_| KeresError::internal("promotion stash unavailable"))?;
    stash.get(&workflow_id).cloned().ok_or_else(|| {
        KeresError::invalid_argument(
            "run this task successfully first - promotion reads the run that just proved each step",
        )
        .into()
    })
}

/// Replaces one AI step in a workflow with the deterministic actions proved by
/// the latest successful run. This creates a new workflow revision.
#[tauri::command]
pub fn workflow_promote_apply(
    state: State<'_, AppState>,
    workflow_id: String,
    step_seq: u32,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    use crate::human::promote::{anchor_residual_prompt, promoted_to_step};
    use crate::human::recording::HumanStepKind;

    let candidate = {
        let workspace = state.workspace();
        let stash = workspace
            .promote_stash
            .lock()
            .map_err(|_| KeresError::internal("promotion stash unavailable"))?;
        stash
            .get(&workflow_id)
            .and_then(|candidates| {
                candidates
                    .iter()
                    .find(|candidate| candidate.step_seq == step_seq)
            })
            .cloned()
            .ok_or_else(|| {
                KeresError::invalid_argument(
                    "no promotion for that step - run the task successfully first",
                )
            })?
    };
    if !candidate.convertible || candidate.steps.is_empty() {
        return Err(KeresError::invalid_argument(format!(
            "step {step_seq} stays AI-driven: {}",
            candidate.reason
        ))
        .into());
    }
    let mut workflow = store(&state).load(&workflow_id)?;
    workflow.repair_legacy_save_variable_links();
    let ai_step = workflow
        .steps
        .iter()
        .find(|step| step.seq == step_seq && matches!(step.kind, HumanStepKind::Ai))
        .cloned()
        .ok_or_else(|| {
            KeresError::invalid_argument(format!("step {step_seq} is not an AI step anymore"))
        })?;
    if !candidate.source_prompt.is_empty()
        && ai_step.value.as_deref().unwrap_or("").trim() != candidate.source_prompt.trim()
    {
        return Err(KeresError::invalid_argument(
            "this subtask changed after the run - run the task again before making it deterministic",
        )
        .into());
    }
    if !candidate.source_label.is_empty()
        && ai_step.label.as_deref().unwrap_or("").trim() != candidate.source_label.trim()
    {
        return Err(KeresError::invalid_argument(
            "this subtask label changed after the run - run the task again before making it deterministic",
        )
        .into());
    }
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
    for step in workflow.steps.iter().filter(|step| step.seq > step_seq) {
        for field in [&step.value, &step.url, &step.key] {
            if let Some(text) = field.as_deref() {
                for var in &answer_vars {
                    if text.contains(format!("{{{{{var}}}}}").as_str()) {
                        return Err(KeresError::invalid_argument(format!(
                            "step {} still reads {{{{{var}}}}}: promotion only works when later steps do not need this AI answer",
                            step.seq
                        ))
                        .into());
                    }
                }
            }
        }
    }
    let mut steps = Vec::with_capacity(workflow.steps.len() + candidate.steps.len());
    let mut seq = 0u32;
    for step in &workflow.steps {
        if step.seq == step_seq {
            let mut prefix = Vec::new();
            for promoted in &candidate.steps {
                seq += 1;
                prefix.push(promoted_to_step(promoted, seq, step_seq)?);
            }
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
    workflow.steps = steps;
    workflow.revision = workflow.revision.saturating_add(1);
    workflow.normalize();
    workflow.validate()?;
    store(&state).save(&workflow)?;
    if let Ok(mut stash) = state.workspace().promote_stash.lock() {
        stash.remove(&workflow_id);
    }
    Ok(workflow)
}

/// Imports an external workflow file as a fresh, reviewed definition.
/// The caller never gets to choose an existing id or revision: imports are
/// new artifacts and never auto-run.
#[tauri::command]
pub fn workflow_import(
    state: State<'_, AppState>,
    workflow: serde_json::Value,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    let mut imported: WorkflowDefinition = serde_json::from_value(workflow)
        .map_err(|error| KeresError::invalid_argument(format!("invalid workflow file: {error}")))?;
    imported.workflow_id.clear();
    imported.revision = 1;
    imported.created_at_ms = 0;
    imported.updated_at_ms = 0;
    imported.source = crate::workflows::model::WorkflowSource {
        kind: crate::workflows::model::WorkflowSourceKind::Import,
        legacy_recording_id: None,
        agent_id: None,
        source_execution_id: None,
    };
    if imported.steps.is_empty() {
        return Err(KeresError::invalid_argument("a workflow needs at least one step").into());
    }
    imported.normalize();
    imported.validate()?;
    store(&state).save(&imported)?;
    Ok(imported)
}

/// Deletes only the canonical copy. Legacy recordings are never silently
/// removed; they remain available through their own commands until explicitly
/// deleted there.
#[tauri::command]
pub fn workflow_delete(
    state: State<'_, AppState>,
    workflow_id: String,
) -> Result<bool, KeresErrorDto> {
    store(&state).delete(&workflow_id).map_err(Into::into)
}

#[tauri::command]
pub fn workflow_revisions(
    state: State<'_, AppState>,
    workflow_id: String,
) -> Result<Vec<u32>, KeresErrorDto> {
    store(&state)
        .list_revisions(&workflow_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn workflow_get_revision(
    state: State<'_, AppState>,
    workflow_id: String,
    revision: u32,
) -> Result<WorkflowDefinition, KeresErrorDto> {
    store(&state)
        .load_revision(&workflow_id, revision)
        .map_err(Into::into)
}

/// Dry-runnable backfill. Existing canonical ids are never overwritten.
#[tauri::command]
pub fn workflow_migrate(
    state: State<'_, AppState>,
    dry_run: Option<bool>,
) -> Result<WorkflowMigrationReport, KeresErrorDto> {
    migrate_legacy(
        &store(&state),
        &state.workspace().human_recordings,
        &state.workspace().recordings,
        dry_run.unwrap_or(true),
    )
    .map_err(Into::into)
}
