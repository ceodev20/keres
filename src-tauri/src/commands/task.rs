//! Task IPC commands (Stage 23).
//!
//! Sensitive operations pass through enterprise authorization + audit
//! (`guarded`) exactly like agent/profile operations. Permission mapping
//! follows the pre-declared task capabilities (Stage 18): create/duplicate →
//! TaskCreate, edit/delete/re-arm/validate-activation → TaskUpdate, run/
//! pause/resume control → TaskCancel for stop-class actions and TaskCreate
//! for queueing new work, reads unguarded like the agent surface.

use serde::Deserialize;
use tauri::State;

use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::tasks::model::{
    AttemptRecord, ExecutionTarget, OutputPolicy, TaskConstraints, TaskDefinition, TaskPriority,
    TaskRetryPolicy, TASK_SCHEMA_VERSION,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub agent_id: String,
    /// The primary objective (what Keres should do).
    pub goal: String,
    /// Optional task-specific instructions.
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default)]
    pub output_policy: Option<OutputPolicy>,
    #[serde(default)]
    pub execution_target: Option<ExecutionTarget>,
    #[serde(default)]
    pub constraints: Option<TaskConstraintsRequest>,
    #[serde(default)]
    pub retry: Option<TaskRetryRequest>,
    /// Data-model-only dependency references (validated, non-gating).
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Compiled task-recording id for `execution_target = Recording`
    /// (LLM-free replay).
    #[serde(default)]
    pub recording_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskConstraintsRequest {
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub required_engine: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRetryRequest {
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u32,
    #[serde(default = "default_backoff_ms")]
    pub backoff_ms: u64,
}

fn default_max_attempts() -> u32 {
    crate::tasks::model::MAX_ATTEMPTS_DEFAULT
}

fn default_backoff_ms() -> u64 {
    crate::tasks::model::RETRY_BACKOFF_MS_DEFAULT
}

impl From<CreateTaskRequest> for TaskDefinition {
    fn from(request: CreateTaskRequest) -> Self {
        let now = crate::runtime::model::now_millis();
        Self {
            id: String::new(),
            name: request.name,
            description: request.description,
            agent_id: request.agent_id,
            goal: request.goal,
            instructions: request.instructions,
            priority: request.priority.unwrap_or_default(),
            output_policy: request.output_policy.unwrap_or_default(),
            execution_target: request.execution_target.unwrap_or_default(),
            constraints: request
                .constraints
                .map_or_else(TaskConstraints::default, |c| {
                    TaskConstraints::sanitized(c.timeout_ms, c.required_engine)
                }),
            retry: request.retry.map_or_else(TaskRetryPolicy::default, |r| {
                TaskRetryPolicy::sanitized(r.max_attempts, r.backoff_ms)
            }),
            depends_on: request.depends_on,
            recording_id: request.recording_id,
            schedule_id: None,
            status: crate::tasks::model::TaskStatus::Draft,
            version: 1,
            created_at_ms: now,
            updated_at_ms: now,
            schema_version: TASK_SCHEMA_VERSION,
        }
    }
}

fn validate_task_id(id: &str) -> Result<(), KeresErrorDto> {
    if id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "task_id must not be empty",
        )));
    }
    Ok(())
}

/// Creates a DRAFT task. Registration in the ownership registry happens on
/// success (idempotent), mirroring agent_create.
#[tauri::command]
pub async fn task_create(
    state: State<'_, AppState>,
    request: CreateTaskRequest,
) -> Result<TaskDefinition, KeresErrorDto> {
    if request.agent_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "agent_id must not be empty",
        )));
    }
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let saved =
            enterprise.guarded("task.create", Permission::TaskCreate, None, None, || {
                tasks.create(TaskDefinition::from(request))
            })?;
        let _ = enterprise.register_resource(ResourceKind::Task, &saved.id);
        Ok::<_, KeresError>(saved)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task create task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Edits a definition. Refused while queued/running/cancelling; bumps the
/// version so finished attempts stay explainable.
#[tauri::command]
pub async fn task_update(
    state: State<'_, AppState>,
    task_id: String,
    request: CreateTaskRequest,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.update",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.update(&task_id, TaskDefinition::from(request)),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task update task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn task_get(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.get(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task get task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn task_list(state: State<'_, AppState>) -> Result<Vec<TaskDefinition>, KeresErrorDto> {
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.list())
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task list task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Deletes a task + attempt history. Refused while an attempt is executing.
#[tauri::command]
pub async fn task_delete(state: State<'_, AppState>, task_id: String) -> Result<(), KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.delete",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.delete(&task_id),
        )?;
        let _ = enterprise.remove_resource(ResourceKind::Task, &task_id);
        Ok::<(), KeresError>(())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task delete task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Read-only validation report; empty list means ready to activate.
#[tauri::command]
pub async fn task_validate(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<String>, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.validate(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task validate task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Validates (DRAFT → READY) then queues. This is "Run now" — the only
/// trigger until the Stage 24 scheduler arrives.
#[tauri::command]
pub async fn task_run(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        // Running a task creates new work under the task's identity.
        enterprise.enforce_local(
            Permission::TaskCreate,
            Some((&ResourceKind::Task, &task_id)),
        )?;
        // "Run now" never dead-ends: drafts activate through validation,
        // finished tasks re-open through the explicit RE-ARM path — both are
        // the sanctioned routes into QUEUED (never a direct terminal→RUNNING).
        let current = tasks.get(&task_id)?;
        match current.status {
            crate::tasks::model::TaskStatus::Draft => {
                tasks.activate(&task_id)?;
            }
            crate::tasks::model::TaskStatus::Completed
            | crate::tasks::model::TaskStatus::Failed
            | crate::tasks::model::TaskStatus::Cancelled => {
                tasks.rearm(&task_id)?;
            }
            _ => {}
        }
        tasks.queue(&task_id)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task run task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Terminal → READY, preserving history. The next run creates a fresh
/// numbered attempt.
#[tauri::command]
pub async fn task_rearm(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.rearm",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.rearm(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task rearm task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn task_cancel(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.cancel",
            Permission::TaskCancel,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.cancel(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task cancel task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn task_pause(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.pause",
            Permission::TaskCancel,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.pause(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task pause task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn task_resume(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.resume",
            Permission::TaskCancel,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.resume(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task resume task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Copies the definition into a fresh DRAFT task (new id, empty history).
#[tauri::command]
pub async fn task_duplicate(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    let enterprise = state.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded("task.duplicate", Permission::TaskCreate, None, None, || {
            tasks.duplicate(&task_id)
        })
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task duplicate task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Attempt history for one task, newest first.
#[tauri::command]
pub async fn task_attempts(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<AttemptRecord>, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.attempts(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task attempts task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn task_attempt_get(
    state: State<'_, AppState>,
    task_id: String,
    attempt_id: String,
) -> Result<AttemptRecord, KeresErrorDto> {
    validate_task_id(&task_id)?;
    if attempt_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "attempt_id must not be empty",
        )));
    }
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.attempt(&task_id, &attempt_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task attempt get task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}
