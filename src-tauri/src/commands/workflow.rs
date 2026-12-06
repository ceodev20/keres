//! Canonical workflow IPC (ADR-074).
//!
//! These commands are additive: legacy `human_recording_*` and `recording_*`
//! commands keep working. Listing and loading merge legacy recordings so the
//! cutover can be gradual; saving always writes the canonical store.

use std::collections::HashSet;

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::workflows::convert;
use crate::workflows::migrate::{migrate_legacy, WorkflowMigrationReport};
use crate::workflows::model::WorkflowDefinition;
use crate::workflows::store::WorkflowStore;

fn store(state: &AppState) -> WorkflowStore {
    WorkflowStore::new(state.workspace().storage.workflows_dir.clone())
}

fn not_found(id: &str) -> KeresError {
    KeresError::new(
        "WORKFLOW_NOT_FOUND",
        crate::errors::ErrorCategory::Agent,
        format!("workflow '{id}' was not found"),
    )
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
