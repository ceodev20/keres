//! Task IPC commands (Stage 23).
//!
//! Sensitive operations pass through enterprise authorization + audit
//! (`guarded`) exactly like agent/profile operations. Permission mapping
//! follows the pre-declared task capabilities (Stage 18): create/duplicate →
//! TaskCreate, edit/delete/re-arm/validate-activation → TaskUpdate, run/
//! pause/resume control → TaskCancel for stop-class actions and TaskCreate
//! for queueing new work, reads unguarded like the agent surface.

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::tasks::model::{
    AttemptRecord, ExecutionTarget, OutputPolicy, TaskConstraints, TaskDefinition, TaskPriority,
    TaskRetryPolicy, TASK_SCHEMA_VERSION,
};
use crate::tasks::schedule::{
    MissedRunPolicy, MonthDayPolicy, Schedule, ScheduleKind, MAX_CATCH_UP_DEFAULT,
    MISFIRE_GRACE_MS_DEFAULT, SCHEDULE_SCHEMA_VERSION,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptFailureArtifact {
    pub execution_id: String,
    pub profile_id: String,
    pub failure_url: String,
    pub start_url: String,
    pub error_code: String,
    pub summary: String,
    pub captured_at_ms: u64,
    pub screenshot_mime: String,
    pub screenshot_base64: String,
}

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
    /// Stage 25 external delivery (Slack, email, … via Composio).
    /// `None` = Keres-only. Validated with the definition.
    #[serde(default)]
    pub delivery: Option<crate::tasks::delivery::TaskDelivery>,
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
    /// Canonical workflow reference (ADR-074).
    #[serde(default)]
    pub workflow_id: Option<String>,
    #[serde(default)]
    pub workflow_revision: Option<u32>,
    #[serde(default)]
    pub watch: Option<crate::watch::model::WatchTrigger>,
    #[serde(default)]
    pub watches: Vec<crate::watch::model::WatchTrigger>,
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

/// Authoring half of a [`Schedule`]: everything the user chooses. Runtime
/// fields (`next_run_at`, triggers, counts) are scheduler-owned and never
/// accepted over IPC.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRequest {
    pub kind: ScheduleKind,
    /// IANA timezone name (e.g. `"Africa/Lagos"`), preserved verbatim.
    pub timezone: String,
    /// Wall-clock offset in minutes from `Intl.DateTimeFormat`; drives v1
    /// arithmetic while the name preserves future DST correctness.
    pub utc_offset_minutes: i32,
    #[serde(default)]
    pub run_at_ms: Option<u64>,
    #[serde(default)]
    pub hour: Option<u8>,
    #[serde(default)]
    pub minute: Option<u8>,
    #[serde(default)]
    pub days_of_week: Vec<u8>,
    #[serde(default)]
    pub day_of_month: Option<u8>,
    #[serde(default)]
    pub month_policy: Option<MonthDayPolicy>,
    #[serde(default)]
    pub interval_ms: Option<u64>,
    #[serde(default)]
    pub cron_expr: Option<String>,
    #[serde(default)]
    pub start_at_ms: Option<u64>,
    #[serde(default)]
    pub end_at_ms: Option<u64>,
    #[serde(default)]
    pub missed_policy: Option<MissedRunPolicy>,
    #[serde(default)]
    pub misfire_grace_ms: Option<u64>,
    #[serde(default)]
    pub max_catch_up: Option<u32>,
}

impl From<ScheduleRequest> for Schedule {
    fn from(request: ScheduleRequest) -> Self {
        Self {
            kind: request.kind,
            timezone: request.timezone,
            utc_offset_minutes: request.utc_offset_minutes,
            run_at_ms: request.run_at_ms,
            hour: request.hour,
            minute: request.minute,
            days_of_week: request.days_of_week,
            day_of_month: request.day_of_month,
            month_policy: request.month_policy.unwrap_or_default(),
            interval_ms: request.interval_ms,
            anchor_ms: None, // assigned at setup for Interval kinds
            cron_expr: request.cron_expr,
            start_at_ms: request.start_at_ms,
            end_at_ms: request.end_at_ms,
            missed_policy: request.missed_policy.unwrap_or_default(),
            misfire_grace_ms: request.misfire_grace_ms.unwrap_or(MISFIRE_GRACE_MS_DEFAULT),
            max_catch_up: request.max_catch_up.unwrap_or(MAX_CATCH_UP_DEFAULT),
            paused: false,
            next_run_at_ms: None,
            last_triggered_at_ms: None,
            last_occurrence_id: None,
            pending_occurrence: None,
            trigger_count: 0,
            schema_version: SCHEDULE_SCHEMA_VERSION,
        }
    }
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
        let mut watches = request.watches;
        if let Some(watch) = request.watch {
            watches.push(watch);
        }
        let mut delivery = request
            .delivery
            .filter(|delivery| !delivery.channels.is_empty() || delivery.remote);
        let has_watches = !watches.is_empty();
        if has_watches {
            delivery.get_or_insert_with(Default::default).remote = true;
        }
        let mut retry = request.retry.map_or_else(TaskRetryPolicy::default, |r| {
            TaskRetryPolicy::sanitized(r.max_attempts, r.backoff_ms)
        });
        if has_watches {
            retry.max_attempts = 1;
        }
        Self {
            id: String::new(),
            name: request.name,
            description: request.description,
            agent_id: request.agent_id,
            goal: request.goal,
            instructions: request.instructions,
            priority: request.priority.unwrap_or_default(),
            output_policy: request.output_policy.unwrap_or_default(),
            delivery,
            execution_target: request.execution_target.unwrap_or_default(),
            cloud_copy_of: None,
            workflow_id: request.workflow_id,
            workflow_revision: request.workflow_revision,
            constraints: request
                .constraints
                .map_or_else(TaskConstraints::default, |c| {
                    TaskConstraints::sanitized(c.timeout_ms, c.required_engine)
                }),
            retry,
            depends_on: request.depends_on,
            recording_id: request.recording_id,
            schedule: None,
            watches,
            deprecated_schedule_id: None,
            status: crate::tasks::model::TaskStatus::Draft,
            version: 1,
            created_at_ms: now,
            updated_at_ms: now,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
    let tasks = state.workspace().tasks.clone();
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
    let tasks = state.workspace().tasks.clone();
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
    let tasks = state.workspace().tasks.clone();
    let watches = state.workspace().watches.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let active = tasks
            .get(&task_id)
            .map(|task| {
                matches!(
                    task.status,
                    crate::tasks::model::TaskStatus::Running
                        | crate::tasks::model::TaskStatus::Cancelling
                )
            })
            .unwrap_or(false);
        if !active {
            let _ = watches.disarm(&task_id);
        }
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
    let tasks = state.workspace().tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.validate(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task validate task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Validates (DRAFT → READY) without queueing. This is the arming step for
/// tasks that gain their trigger later — e.g. scheduled tasks.
#[tauri::command]
pub async fn task_activate(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.activate",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.activate(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task activate task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Validates (DRAFT → READY) then queues. This is the manual "Run now"
/// trigger; scheduled triggers arrive through the Stage 24 scanner.
#[tauri::command]
pub async fn task_run(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
            | crate::tasks::model::TaskStatus::Cancelled
            | crate::tasks::model::TaskStatus::Expired => {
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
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

/// Copies the definition into a fresh task (new id, empty history; a
/// scheduled source stays scheduled). Registration in the ownership
/// registry happens on success (idempotent) — without it the copy is
/// listed but every guarded operation denies with "does not exist".
///
/// `target` (ADR-071) lets the copy-to-cloud flow create the copy directly
/// as a cloud task, so it is never armed for desktop dispatch.
#[tauri::command]
pub async fn task_duplicate(
    state: State<'_, AppState>,
    task_id: String,
    target: Option<ExecutionTarget>,
    include_schedule: Option<bool>,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let copy =
            enterprise.guarded("task.duplicate", Permission::TaskCreate, None, None, || {
                tasks.duplicate_with_target(&task_id, target, include_schedule.unwrap_or(true))
            })?;
        let _ = enterprise.register_resource(ResourceKind::Task, &copy.id);
        Ok::<_, KeresError>(copy)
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
    let tasks = state.workspace().tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.attempts(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task attempts task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn task_attempt_trace(
    state: State<'_, AppState>,
    task_id: String,
    attempt_id: String,
    limit: Option<usize>,
    after_seq: Option<u64>,
) -> Result<serde_json::Value, KeresErrorDto> {
    validate_task_id(&task_id)?;
    if attempt_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "attempt_id must not be empty",
        )));
    }
    let tasks = state.workspace().tasks.clone();
    let limit = limit.unwrap_or(200);
    let after_seq = after_seq.unwrap_or(0);
    tauri::async_runtime::spawn_blocking(move || {
        tasks.read_attempt_trace(&task_id, &attempt_id, limit, after_seq)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task attempt trace task panicked: {error}"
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
    let tasks = state.workspace().tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.attempt(&task_id, &attempt_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task attempt get task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

/// Private failure screenshot/context for a finished attempt. The execution id
/// comes from the stored attempt; callers cannot supply an arbitrary path.
#[tauri::command]
pub async fn task_attempt_failure_artifact(
    state: State<'_, AppState>,
    task_id: String,
    attempt_id: String,
) -> Result<AttemptFailureArtifact, KeresErrorDto> {
    validate_task_id(&task_id)?;
    if attempt_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "attempt_id must not be empty",
        )));
    }
    let tasks = state.workspace().tasks.clone();
    let root = state.workspace().storage.ai_files_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let attempt = tasks.attempt(&task_id, &attempt_id)?;
        let execution_id = attempt
            .agent_execution_id
            .filter(|value| !value.is_empty())
            .ok_or_else(|| KeresError::page_not_found("This attempt has no failure capture."))?;
        if !execution_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
            return Err(KeresError::invalid_argument("invalid failure capture id"));
        }
        let dir = root.join("failures");
        let json_path = dir.join(format!("{execution_id}.json"));
        let text = std::fs::read_to_string(&json_path).map_err(|_| {
            KeresError::page_not_found("No failure screenshot was captured for this attempt.")
        })?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| KeresError::storage(format!("invalid failure capture: {error}")))?;
        let text_field = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let mut screenshot_base64 = String::new();
        if json_path.exists() {
            let png_path = dir.join(format!("{execution_id}.png"));
            if png_path.exists() {
                let bytes = std::fs::read(&png_path).map_err(|error| {
                    KeresError::io("unable to read the failure screenshot", error)
                })?;
                screenshot_base64 = base64::engine::general_purpose::STANDARD.encode(bytes);
            }
        }
        Ok(AttemptFailureArtifact {
            execution_id,
            profile_id: text_field("profileId"),
            failure_url: text_field("failureUrl"),
            start_url: text_field("startUrl"),
            error_code: text_field("errorCode"),
            summary: text_field("summary"),
            captured_at_ms: value
                .get("capturedAtMs")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0),
            screenshot_mime: "image/png".to_string(),
            screenshot_base64,
        })
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "failure artifact task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Launch the attempt's saved profile and navigate to its failure/start URL.
/// The profile and URL come only from the stored artifact; callers cannot pass
/// arbitrary paths or URLs.
#[tauri::command]
pub async fn task_attempt_open_failure(
    state: State<'_, AppState>,
    task_id: String,
    attempt_id: String,
) -> Result<String, KeresErrorDto> {
    validate_task_id(&task_id)?;
    if attempt_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "attempt_id must not be empty",
        )));
    }
    let tasks = state.workspace().tasks.clone();
    let root = state.workspace().storage.ai_files_dir.clone();
    let enterprise = state.workspace().enterprise.clone();
    let profiles = state.workspace().profiles.clone();
    let runtime = state.runtime.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let attempt = tasks.attempt(&task_id, &attempt_id)?;
        let execution_id = attempt
            .agent_execution_id
            .filter(|value| !value.is_empty())
            .ok_or_else(|| KeresError::page_not_found("This attempt has no failure capture."))?;
        if !execution_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
            return Err(KeresError::invalid_argument("invalid failure capture id"));
        }
        let text =
            std::fs::read_to_string(root.join("failures").join(format!("{execution_id}.json")))
                .map_err(|_| {
                    KeresError::page_not_found("No failure page was captured for this attempt.")
                })?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|error| KeresError::storage(format!("invalid failure capture: {error}")))?;
        let field = |key: &str| {
            value
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let profile_id = field("profileId");
        if profile_id.is_empty()
            || !profile_id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
            return Err(KeresError::invalid_argument("invalid failure profile"));
        }
        let url = if !field("failureUrl").is_empty() {
            field("failureUrl")
        } else {
            field("startUrl")
        };
        let lower_url = url.to_ascii_lowercase();
        if !lower_url.starts_with("http://") && !lower_url.starts_with("https://") {
            return Err(KeresError::invalid_argument(
                "The failure capture has no safe http(s) page URL to open.",
            ));
        }
        enterprise.guarded(
            "profile.launch",
            Permission::ProfileLaunch,
            Some(ResourceKind::Profile),
            Some(&profile_id),
            || profiles.launch(&profile_id),
        )?;
        let active = (0..40).find_map(|_| {
            let found = runtime.find_active_runtime_for_profile(&profile_id);
            if found.is_none() {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            found
        });
        let active = active.ok_or_else(|| {
            KeresError::page_not_found("The profile browser did not become ready.")
        })?;
        let session = sessions.create_session(
            &active.runtime_id,
            crate::session::model::SessionOwner::User { id: None },
        )?;
        let pages = sessions.list_pages(&session.session_id)?;
        let page_id = match pages.first() {
            Some(page) => page.page_id.clone(),
            None => sessions.create_page(&session.session_id)?.page_id,
        };
        automation.execute(crate::automation::model::AutomationRequest {
            session_id: session.session_id,
            action_id: None,
            operation: crate::automation::model::AutomationOperation::Navigate {
                page_id,
                url: url.clone(),
                wait_until: None,
            },
        })?;
        Ok(url)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "open failure task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Delivery history for one task, oldest first. Records are decoupled from
/// task status: a COMPLETED task may still show a FAILED delivery.
#[tauri::command]
pub async fn task_deliveries(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<Vec<crate::tasks::delivery::DeliveryRecord>, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    tauri::async_runtime::spawn_blocking(move || tasks.deliveries(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "task deliveries task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

// --- Stage 24: schedules ----------------------------------------------------
// Schedule controls edit the definition's WHEN half, so they guard as
// TaskUpdate like every other definition edit (ADR-024 D7: the RBAC matrix
// is unchanged in this stage).

/// Attaches (or replaces) a schedule and arms the task: READY → SCHEDULED.
#[tauri::command]
pub async fn task_set_schedule(
    state: State<'_, AppState>,
    task_id: String,
    schedule: ScheduleRequest,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.set",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.set_schedule(&task_id, Schedule::from(schedule)),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task set schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Removes the schedule: SCHEDULED/DISABLED → READY. History is kept.
#[tauri::command]
pub async fn task_clear_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.clear",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.clear_schedule(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task clear schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Freezes the schedule in place (kept, ignored by the scanner).
#[tauri::command]
pub async fn task_pause_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.pause",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.pause_schedule(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task pause schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Unfreezes the schedule, recomputing the next run from now.
#[tauri::command]
pub async fn task_resume_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.resume",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.resume_schedule(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task resume schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Switches the schedule off while retaining it: SCHEDULED → DISABLED.
#[tauri::command]
pub async fn task_disable_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.disable",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.disable_schedule(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task disable schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Switches a retained schedule back on: DISABLED → SCHEDULED.
#[tauri::command]
pub async fn task_enable_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let tasks = state.workspace().tasks.clone();
    let enterprise = state.workspace().enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.schedule.enable",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || tasks.enable_schedule(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task enable schedule task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

/// Read-only preview of upcoming runs, computed by the same engine the
/// scanner uses. Unguarded like other task reads.
#[tauri::command]
pub async fn task_schedule_preview(
    schedule: ScheduleRequest,
    count: Option<usize>,
) -> Result<Vec<u64>, KeresErrorDto> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::tasks::TaskManager::preview_schedule(&Schedule::from(schedule), count.unwrap_or(5))
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "task schedule preview task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_creation_forces_one_attempt_per_event() {
        let request: CreateTaskRequest = serde_json::from_value(serde_json::json!({
            "name": "Watch a page",
            "agentId": "local",
            "goal": "Tell me when it changes",
            "executionTarget": "workflow",
            "workflowId": "wf_1",
            "watches": [{
                "watcherId": "w1",
                "profileId": "profile_1",
                "pageUrl": "https://example.test/",
                "target": { "selector": "#list" },
                "event": "child_added"
            }]
        }))
        .unwrap();

        let definition: TaskDefinition = request.into();
        assert_eq!(definition.retry.max_attempts, 1);
        assert_eq!(definition.retry.backoff_ms, 5000);
    }
}
