//! Task definitions and attempt records (Stage 23).
//!
//! A task is the durable description of work (TASK_ARCHITECTURE §1): what
//! should happen, for which agent, under which goal. An attempt is one
//! execution of that work. The two never merge — the task survives every
//! attempt, and attempts are immutable history once finished.
//!
//! Tasks deliberately carry no permission policy of their own (ADR-024 D4):
//! they run strictly under the referenced agent's Stage 22 approval policy,
//! so a task can never grant or loosen authority.

use serde::{Deserialize, Serialize};

use crate::agent::model::FailureInfo;
use crate::tasks::delivery::TaskDelivery;
use crate::tasks::schedule::Schedule;

pub const TASK_SCHEMA_VERSION: u32 = 5;

/// Reserved task owner for deterministic replays that need no AI agent. A
/// recording task may be owned by "local": the profile comes from the
/// recording, and no provider/agent is required to replay it. Real agents use
/// generated `agent_*` ids, so this can never collide.
pub const LOCAL_REPLAY_AGENT_ID: &str = "local";

/// Bounds for user-editable retry behavior. Ceilings keep a misbehaving
/// definition from producing unbounded work.
pub const MAX_ATTEMPTS_DEFAULT: u32 = 1;
pub const MAX_ATTEMPTS_CEILING: u32 = 5;
pub const RETRY_BACKOFF_MS_DEFAULT: u64 = 5_000;
pub const RETRY_BACKOFF_MS_CEILING: u64 = 300_000;
/// Per-attempt wall-clock ceiling; `None` inherits the agent's own limits.
pub const ATTEMPT_TIMEOUT_MS_CEILING: u64 = 60 * 60 * 1000;

/// Durable task lifecycle (stage23.md §5 + Stage 24 scheduler). SCHEDULED
/// means an active schedule owns future runs (idle between occurrences);
/// DISABLED keeps the definition + history while the schedule is off;
/// EXPIRED means the schedule produced its last occurrence (one-time fired
/// or the end of the window passed). WAITING_FOR_APPROVAL/WAITING_FOR_USER
/// remain attempt-level phases surfaced through the agent layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Created but not yet validated.
    Draft,
    /// Validated and eligible to be queued.
    Ready,
    /// An active schedule owns future runs; idle between occurrences.
    Scheduled,
    /// Schedule retained but switched off; never triggers.
    Disabled,
    /// Schedule exhausted (one-time fired, window closed); re-armable.
    Expired,
    /// Waiting in the local queue for dispatch.
    Queued,
    /// An attempt is executing right now.
    Running,
    /// The user paused the running attempt at its next safe point.
    Paused,
    /// Cancellation requested; propagating downward through existing contracts.
    Cancelling,
    /// A retryable failure occurred; waiting out the backoff before requeueing.
    Retrying,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Draft => "draft",
            TaskStatus::Ready => "ready",
            TaskStatus::Scheduled => "scheduled",
            TaskStatus::Disabled => "disabled",
            TaskStatus::Expired => "expired",
            TaskStatus::Queued => "queued",
            TaskStatus::Running => "running",
            TaskStatus::Paused => "paused",
            TaskStatus::Cancelling => "cancelling",
            TaskStatus::Retrying => "retrying",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
        }
    }
}

/// One attempt's terminal/live status. Attempts persist only when finished —
/// except the interrupted shape produced by startup recovery, which records
/// honestly that Keres crashed mid-run (stage23.md §25: never fake COMPLETED).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    /// Killed by an application restart; classified like a crash.
    Interrupted,
}

impl AttemptStatus {
    #[allow(dead_code)]
    pub fn is_terminal(self) -> bool {
        !matches!(self, AttemptStatus::Running)
    }
}

/// Queue ordering weight (stage23.md §20). Priority influences dequeue order
/// only; it never bypasses permissions, limits, profile locking, or policies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    #[default]
    Normal,
    High,
    Critical,
}

/// Retry policy (stage23.md §14). The task system decides WHETHER another
/// execution is created; the agent runtime keeps ownership of how one
/// execution recovers internally.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskRetryPolicy {
    /// Total attempts allowed per queue request (1 = no retries).
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u32,
    /// Wait between attempt N and N+1 (fixed; exponential backoff is the
    /// agent runtime's job inside one execution).
    #[serde(default = "default_retry_backoff_ms")]
    pub backoff_ms: u64,
}

fn default_max_attempts() -> u32 {
    MAX_ATTEMPTS_DEFAULT
}

fn default_retry_backoff_ms() -> u64 {
    RETRY_BACKOFF_MS_DEFAULT
}

impl Default for TaskRetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: MAX_ATTEMPTS_DEFAULT,
            backoff_ms: RETRY_BACKOFF_MS_DEFAULT,
        }
    }
}

impl TaskRetryPolicy {
    pub fn sanitized(max_attempts: u32, backoff_ms: u64) -> Self {
        Self {
            max_attempts: max_attempts.clamp(1, MAX_ATTEMPTS_CEILING),
            backoff_ms: backoff_ms.clamp(0, RETRY_BACKOFF_MS_CEILING),
        }
    }
}

/// Portable execution constraints (stage23.md §12). Infrastructure details
/// (container ids, paths, ports) are unrepresentable here by construction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskConstraints {
    /// Hard per-attempt wall clock. `None` defers to the agent's own limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// Refuse to queue unless the agent's bound profile runs this engine.
    /// Engine identity, not infrastructure (stage23.md §12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required_engine: Option<String>,
}

impl TaskConstraints {
    pub fn sanitized(timeout_ms: Option<u64>, required_engine: Option<String>) -> Self {
        Self {
            timeout_ms: timeout_ms.map(|ms| ms.clamp(1_000, ATTEMPT_TIMEOUT_MS_CEILING)),
            required_engine: required_engine.filter(|engine| !engine.trim().is_empty()),
        }
    }
}

/// Where results go (stage23.md §23). Delivery itself belongs to the Stage 25
/// output system; v1 only records the choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputPolicy {
    #[default]
    SaveResult,
}

/// Where the work may execute (stage23.md §11). Only AUTO/DESKTOP resolve
/// today; the portable definition survives future environments unchanged.
/// `Recording` routes dispatch to the LLM-free playback runner.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionTarget {
    #[default]
    Auto,
    Desktop,
    /// Scheduled/executed by the Keres Cloud runner (Stage 31, ADR-060).
    Cloud,
    /// A canonical workflow replay (ADR-074). `Recording` remains as a legacy
    /// alias for old tasks.
    Workflow,
    Recording,
}

/// The persistent task configuration (schema v1). References agents by id —
/// never duplicates their definition (stage23.md §9) — and inherits their
/// bound browser profile (ADR-024 D3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub agent_id: String,
    /// The primary objective handed to the agent runtime (stage23.md §7).
    pub goal: String,
    /// Optional task-specific constraints for the agent (stage23.md §8).
    /// Part of the task definition, distinct from permissions and from the
    /// agent's own instructions.
    #[serde(default)]
    pub instructions: String,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default)]
    pub output_policy: OutputPolicy,
    /// Stage 25 external delivery: where a finished attempt's result goes
    /// outside Keres (Slack, email, … via Composio). `None` = Keres-only.
    /// Delivery never rewrites task status (OUTPUT_ARCHITECTURE §53).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<TaskDelivery>,
    #[serde(default)]
    pub execution_target: ExecutionTarget,
    /// For a cloud copy (ADR-071): the id of the desktop task it was copied
    /// from. `None` for normal tasks and for legacy cloud tasks that were
    /// moved rather than copied. Set only on copies; never inherited by a
    /// further desktop duplicate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud_copy_of: Option<String>,
    /// Canonical workflow reference (ADR-074). New workflow tasks set this;
    /// `recording_id` remains as a compatibility mirror during migration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow_revision: Option<u32>,
    #[serde(default)]
    pub constraints: TaskConstraints,
    #[serde(default)]
    pub retry: TaskRetryPolicy,
    /// Data-model-only dependency references (stage23.md §22): validated for
    /// existence/cycles, never used to gate execution in this stage.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Optional task-recording reference: when set with
    /// `execution_target = Recording` or `Cloud`, dispatch replays the
    /// recording LLM-free instead of starting an agent (recording/playback
    /// stage, including scheduled cloud runs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording_id: Option<String>,
    /// The Stage 24 schedule: WHAT stays here, WHEN lives here too, as one
    /// embedded definition (ADR-029). `None` = manual run-now task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// Live page triggers. Multiple areas may be watched by one task; they
    /// share the same browser profile and page.
    #[serde(
        default,
        alias = "watch",
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "deserialize_watch_list"
    )]
    pub watches: Vec<crate::watch::model::WatchTrigger>,
    /// Deprecated v1 reservation (`scheduleId`, always null in practice).
    /// Tolerated on read for forward/backward compatibility, never written.
    #[serde(default, skip_serializing, rename = "scheduleId")]
    pub deprecated_schedule_id: Option<serde_json::Value>,
    pub status: TaskStatus,
    /// Bumped on every edit; attempts pin the version they ran (§58–59).
    #[serde(default)]
    pub version: u32,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub schema_version: u32,
    /// Additive capability envelope (ADR-100). Absent = local user authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authority: Option<crate::workflows::authority::WorkflowAuthority>,
}

/// Maximum composed prompt size — mirrors the agent runtime's own guard so
/// oversized tasks fail validation instead of mid-dispatch.
pub const MAX_TASK_TEXT_CHARS: usize = 50_000;
const MAX_NAME_CHARS: usize = 100;
const MAX_DESCRIPTION_CHARS: usize = 500;

/// Accepts both the historical single `watch` object and the current
/// `watches` array so existing task files keep loading after the migration.
fn deserialize_watch_list<'de, D>(
    deserializer: D,
) -> Result<Vec<crate::watch::model::WatchTrigger>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    #[allow(clippy::large_enum_variant)]
    enum OneOrMany {
        One(crate::watch::model::WatchTrigger),
        Many(Vec<crate::watch::model::WatchTrigger>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(watch) => vec![watch],
        OneOrMany::Many(watches) => watches,
    })
}

impl TaskDefinition {
    /// Persisted documents may come from another Keres version. Unknown keys
    /// are tolerated for forward compatibility, but a newer schema is refused
    /// explicitly instead of being misread.
    pub fn check_schema(&self) -> Result<(), crate::errors::KeresError> {
        if self.schema_version > TASK_SCHEMA_VERSION {
            return Err(crate::errors::KeresError::task_schema_unsupported(
                self.schema_version,
                TASK_SCHEMA_VERSION,
            ));
        }
        Ok(())
    }

    /// Storage-independent field checks shared by create/update/import.
    /// Referential checks (agent/profile/engine) live in [`crate::tasks::validation`].
    pub fn validate(&self) -> Result<(), crate::errors::KeresError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(crate::errors::KeresError::task_invalid(
                "a task needs a name",
            ));
        }
        if name.len() > MAX_NAME_CHARS {
            return Err(crate::errors::KeresError::task_invalid(
                "the task name must be 100 characters or fewer",
            ));
        }
        if self.description.len() > MAX_DESCRIPTION_CHARS {
            return Err(crate::errors::KeresError::task_invalid(
                "the task description must be 500 characters or fewer",
            ));
        }
        if self.agent_id.trim().is_empty()
            && self.workflow_id.is_none()
            && self.execution_target != ExecutionTarget::Workflow
        {
            return Err(crate::errors::KeresError::task_invalid(
                "a task needs an agent",
            ));
        }
        if self.goal.trim().is_empty() && self.workflow_id.is_none() {
            return Err(crate::errors::KeresError::task_invalid(
                "a task needs a goal — describe what Keres should do",
            ));
        }
        if self.goal.len() > MAX_TASK_TEXT_CHARS {
            return Err(crate::errors::KeresError::task_invalid(
                "the task goal is too long",
            ));
        }
        if self.instructions.len() > MAX_TASK_TEXT_CHARS {
            return Err(crate::errors::KeresError::task_invalid(
                "the task instructions are too long",
            ));
        }
        if let Some(workflow_id) = self.workflow_id.as_deref() {
            crate::workflows::validate_workflow_id(workflow_id.trim())?;
            if self.workflow_revision == Some(0) {
                return Err(crate::errors::KeresError::task_invalid(
                    "a workflow revision must be at least 1",
                ));
            }
        } else if self.execution_target == ExecutionTarget::Workflow {
            return Err(crate::errors::KeresError::task_invalid(
                "a Workflow task needs a workflow_id to replay",
            ));
        }
        if self.execution_target == ExecutionTarget::Recording
            && self
                .recording_id
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
        {
            return Err(crate::errors::KeresError::task_invalid(
                "a Recording task needs a recording_id to replay",
            ));
        }
        if self.execution_target != ExecutionTarget::Recording
            && self.execution_target != ExecutionTarget::Cloud
            && self.execution_target != ExecutionTarget::Workflow
            && self.recording_id.is_some()
        {
            return Err(crate::errors::KeresError::task_invalid(
                "recording_id is only valid on a Recording or Cloud task",
            ));
        }
        if !self.watches.is_empty() {
            if self.watches.len() > 8 {
                return Err(crate::errors::KeresError::task_invalid(
                    "at most 8 watched areas per task",
                ));
            }
            let first = &self.watches[0];
            let mut watcher_ids = std::collections::HashSet::new();
            for watch in &self.watches {
                watch.validate()?;
                if watch.profile_id != first.profile_id || watch.page_url != first.page_url {
                    return Err(crate::errors::KeresError::task_invalid(
                        "all watched areas must use the same profile and page",
                    ));
                }
                if watch.target.frame_selector != first.target.frame_selector {
                    return Err(crate::errors::KeresError::task_invalid(
                        "all watched areas must use the same frame",
                    ));
                }
                if !watcher_ids.insert(crate::watch::model::watcher_id_for(&self.id, watch)) {
                    return Err(crate::errors::KeresError::task_invalid(
                        "watched areas must have unique ids",
                    ));
                }
            }
            if self.workflow_id.is_none() && self.recording_id.is_none() {
                return Err(crate::errors::KeresError::task_invalid(
                    "a live watch needs a recorded workflow to run",
                ));
            }
            if self.retry.max_attempts != 1 {
                return Err(crate::errors::KeresError::task_invalid(
                    "a live watch runs once per event; retries must stay at 1",
                ));
            }
        }
        if let Some(delivery) = &self.delivery {
            if delivery.channels.len() > super::delivery::MAX_DELIVERY_CHANNELS {
                return Err(crate::errors::KeresError::task_invalid(format!(
                    "at most {} delivery destinations per task",
                    super::delivery::MAX_DELIVERY_CHANNELS
                )));
            }
            let mut seen = std::collections::HashSet::new();
            for channel in &delivery.channels {
                channel.validate()?;
                if !seen.insert(channel.id.clone()) {
                    return Err(crate::errors::KeresError::task_invalid(
                        "delivery channel ids must be unique",
                    ));
                }
            }
        }
        Ok(())
    }

    /// The exact prompt dispatched to the agent runtime: goal as the primary
    /// objective, instructions appended as bounded task context. Composed once
    /// per attempt so the attempt record captures what actually ran (§60).
    pub fn compose_prompt(&self) -> String {
        let mut prompt = self.goal.trim().to_string();
        let instructions = self.instructions.trim();
        if !instructions.is_empty() {
            prompt.push_str("\n\nTask instructions:\n");
            prompt.push_str(instructions);
        }
        prompt
    }

    /// IPC-safe list item: identifiers and choices only.
    #[allow(dead_code)]
    pub fn summary(&self) -> TaskSummary {
        TaskSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            agent_id: self.agent_id.clone(),
            status: self.status,
            priority: self.priority,
            version: self.version,
            created_at_ms: self.created_at_ms,
            updated_at_ms: self.updated_at_ms,
        }
    }
}

/// Wire-shape list item for the frontend.
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub agent_id: String,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub version: u32,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Why an attempt exists: an explicit user action or a schedule occurrence.
/// Manual runs never shift `next_run_at` (SCHEDULER_ARCHITECTURE §137).
/// Absent (`None`) on pre-Stage-24 attempts means manual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptTrigger {
    pub source: TriggerSource,
    /// The scheduled instant that caused this attempt, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_for_ms: Option<u64>,
    /// `"{task_id}:{scheduled_utc_ms:013}"` occurrence identity, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watcher_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_event_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_event_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerSource {
    Manual,
    Scheduled,
    Watch,
    Event,
}

/// A live session/page a watch-triggered replay should use instead of opening
/// its own. Runtime-only; never persisted with the task definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayTarget {
    pub session_id: String,
    pub page_id: String,
    /// The item tab was pre-opened by the watch runtime; the dynamic click
    /// step is already satisfied and playback must skip it.
    pub skip_first_step: bool,
    /// Close this page after the attempt (container new-tab close policy).
    pub close_after: bool,
}

/// One recorded execution attempt (stage23.md §13). Immutable once terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptRecord {
    pub attempt_id: String,
    pub task_id: String,
    /// Definition version this attempt ran against (§58: executions reference
    /// the version they were created from).
    pub task_version: u32,
    /// 1-based ordinal within one queue request's retry budget.
    pub attempt_number: u32,
    pub agent_id: String,
    /// Set while the underlying agent execution is live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_execution_id: Option<String>,
    /// The exact prompt executed (goal + instructions snapshot, §60).
    pub prompt: String,
    /// Why this attempt was created (Stage 24). `None` = pre-scheduler manual.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger: Option<AttemptTrigger>,
    pub status: AttemptStatus,
    pub queued_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
    /// Structured failure preserving the original source (stage23.md §24):
    /// category/code/message from the agent layer, never flattened into
    /// a generic "task failed".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<FailureInfo>,
    /// The agent's final answer via the finish tool, when provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_summary: Option<String>,
    /// Step-by-step run history for this attempt (structural lines only —
    /// never prompts, answers, or page content; AGENTS.md §22). Scheduled
    /// replays fill it from playback progress; agent runs leave it empty.
    /// `#[serde(default)]` so history written before it reads back as empty.
    #[serde(default)]
    pub run_log: Vec<String>,
    /// Provider-billed tokens copied from the underlying execution record
    /// at finalize time (zero for LLM-free recording replays).
    #[serde(default)]
    pub usage: crate::agent::model::ModelUsage,
    /// Billing model id + provider wire id, copied with the usage.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub provider: String,
    /// Billed cost in micro-dollars at finish-time list prices; `None` =
    /// no known price (UI shows tokens only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_micro_usd: Option<u64>,
    /// False when approximate (marketplace route or unmeasured calls).
    #[serde(default = "cost_exact_default")]
    pub cost_exact: bool,
}

fn cost_exact_default() -> bool {
    true
}

impl AttemptRecord {
    /// True when the failure class may legitimately produce another attempt
    /// (stage23.md §14: transient failures retry; policy/permission/validation
    /// failures never do).
    pub fn failure_is_retryable(&self) -> bool {
        match &self.error {
            Some(failure) => matches!(
                failure.category,
                crate::agent::model::FailureCategory::NetworkError
                    | crate::agent::model::FailureCategory::BrowserError
                    | crate::agent::model::FailureCategory::ProfileUnavailable
                    | crate::agent::model::FailureCategory::ModelError
            ),
            // Statuses without a structured failure: timeouts/limits behave
            // like transient failures; cancellations never retry.
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::{FailureCategory, FailureInfo};

    fn sample() -> TaskDefinition {
        TaskDefinition {
            id: crate::runtime::id::next_task_id(),
            name: "Daily research".to_string(),
            description: String::new(),
            agent_id: "agent_1".to_string(),
            goal: "Research 20 companies".to_string(),
            instructions: String::new(),
            priority: TaskPriority::Normal,
            output_policy: OutputPolicy::SaveResult,
            delivery: None,
            execution_target: ExecutionTarget::Auto,
            cloud_copy_of: None,
            workflow_id: None,
            workflow_revision: None,
            constraints: TaskConstraints::default(),
            retry: TaskRetryPolicy::default(),
            depends_on: Vec::new(),
            recording_id: None,
            schedule: None,
            watches: Vec::new(),
            deprecated_schedule_id: None,
            status: TaskStatus::Draft,
            version: 1,
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        }
    }

    fn watch_trigger() -> crate::watch::model::WatchTrigger {
        crate::watch::model::WatchTrigger {
            watcher_id: String::new(),
            profile_id: "profile_1".into(),
            page_url: "https://example.com/inbox".into(),
            target: crate::watch::model::WatchTarget {
                selector: "#list".into(),
                locator: None,
                frame_selector: None,
            },
            event: crate::watch::model::WatchEventKind::ChildAdded,
            filter: None,
            cooldown_ms: 1_500,
            alert_include_text: true,
            health: crate::watch::model::WatchHealth::default(),
            attribute: "class".into(),
            item_key_attribute: "href".into(),
            open_mode: crate::watch::model::WatchOpenMode::SameTab,
            item_selector: None,
            list_edge: crate::watch::model::WatchListEdge::Any,
            ignore_scroll_ms: 0,
            fields: Vec::new(),
        }
    }

    #[test]
    fn live_watch_needs_a_workflow_and_single_attempts() {
        let mut definition = sample();
        definition.watches = vec![watch_trigger()];
        assert!(definition.validate().is_err());

        definition.workflow_id = Some("wf_1".into());
        definition.execution_target = ExecutionTarget::Workflow;
        definition.validate().unwrap();

        definition.retry.max_attempts = 2;
        assert!(definition.validate().is_err());
    }

    #[test]
    fn multi_watch_requires_same_page_and_frame() {
        let mut definition = sample();
        definition.workflow_id = Some("wf_1".into());
        definition.execution_target = ExecutionTarget::Workflow;
        let first = watch_trigger();
        let mut second = watch_trigger();
        second.watcher_id = "second".into();
        second.target.selector = "#other".into();
        definition.watches = vec![first.clone(), second];
        definition.validate().unwrap();

        let mut different_page = watch_trigger();
        different_page.watcher_id = "third".into();
        different_page.page_url = "https://example.com/other".into();
        definition.watches = vec![first.clone(), different_page];
        assert!(definition.validate().is_err());

        let mut different_frame = watch_trigger();
        different_frame.watcher_id = "fourth".into();
        different_frame.target.frame_selector = Some("#frame".into());
        definition.watches = vec![first, different_frame];
        assert!(definition.validate().is_err());
    }

    #[test]
    fn legacy_single_watch_field_loads_as_a_list() {
        let value = serde_json::json!({
            "watch": {
                "profileId": "profile_1",
                "pageUrl": "https://example.com/inbox",
                "target": { "selector": "#list" },
                "event": "child_added",
                "cooldownMs": 1500,
                "attribute": "class",
                "itemKeyAttribute": "href"
            }
        });
        let definition: TaskDefinition = serde_json::from_value(serde_json::json!({
            "id": "task_1",
            "name": "Task",
            "description": "",
            "agentId": "agent_1",
            "goal": "Goal",
            "instructions": "",
            "priority": "normal",
            "outputPolicy": "save_result",
            "executionTarget": "auto",
            "status": "draft",
            "version": 1,
            "createdAtMs": 1,
            "updatedAtMs": 1,
            "schemaVersion": TASK_SCHEMA_VERSION,
            "watch": value["watch"].clone()
        }))
        .unwrap();
        assert_eq!(definition.watches.len(), 1);
        assert_eq!(definition.watches[0].target.selector, "#list");
        let serialized = serde_json::to_value(&definition).unwrap();
        assert!(serialized.get("watch").is_none());
        assert_eq!(serialized["watches"][0]["target"]["selector"], "#list");
    }

    #[test]
    fn definition_serializes_camel_case_with_schema_version() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["schemaVersion"], TASK_SCHEMA_VERSION);
        assert_eq!(json["agentId"], "agent_1");
        assert_eq!(json["status"], "draft");
        assert_eq!(json["priority"], "normal");
        assert_eq!(json["retry"]["maxAttempts"], 1);
        assert_eq!(json["executionTarget"], "auto");
    }

    #[test]
    fn unknown_fields_are_tolerated_but_newer_schemas_are_refused() {
        let raw = serde_json::json!({
            "id": "task_1", "name": "x", "agentId": "a", "goal": "g",
            "status": "draft", "createdAtMs": 1, "updatedAtMs": 1,
            "schemaVersion": 1, "surprise": true
        });
        let parsed: TaskDefinition = serde_json::from_value(raw).unwrap();
        assert!(parsed.check_schema().is_ok());

        let newer = serde_json::json!({
            "id": "task_1", "name": "x", "agentId": "a", "goal": "g",
            "status": "draft", "createdAtMs": 1, "updatedAtMs": 1,
            "schemaVersion": 99
        });
        let parsed: TaskDefinition = serde_json::from_value(newer).unwrap();
        assert_eq!(
            parsed.check_schema().unwrap_err().code,
            "TASK_SCHEMA_UNSUPPORTED"
        );
    }

    #[test]
    fn minimal_v1_document_parses_with_defaults() {
        let raw = serde_json::json!({
            "id": "task_1", "name": "x", "agentId": "a", "goal": "g",
            "status": "ready", "createdAtMs": 1, "updatedAtMs": 1,
            "schemaVersion": 1
        });
        let parsed: TaskDefinition = serde_json::from_value(raw).unwrap();
        assert_eq!(parsed.priority, TaskPriority::Normal);
        assert_eq!(parsed.retry, TaskRetryPolicy::default());
        assert_eq!(parsed.version, 0); // pre-versioning documents parse as v0
        assert!(parsed.depends_on.is_empty());
        assert!(parsed.schedule.is_none());
        assert!(parsed.cloud_copy_of.is_none());
    }

    #[test]
    fn cloud_copy_link_round_trips_and_legacy_documents_load_without_it() {
        let mut definition = sample();
        definition.execution_target = ExecutionTarget::Cloud;
        definition.cloud_copy_of = Some("task_origin".to_string());
        let json = serde_json::to_value(&definition).unwrap();
        assert_eq!(json["cloudCopyOf"], "task_origin");
        let decoded: TaskDefinition = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(decoded.cloud_copy_of.as_deref(), Some("task_origin"));

        // A pre-ADR-071 definition has no `cloudCopyOf` key at all.
        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("cloudCopyOf");
        let decoded: TaskDefinition = serde_json::from_value(legacy).unwrap();
        assert!(decoded.cloud_copy_of.is_none());
    }

    #[test]
    fn v1_reserved_schedule_id_is_tolerated() {
        // Schema v1's reserved `scheduleId` (always null in practice) must
        // not break v2 parsing; any other unknown key is still refused.
        let raw = serde_json::json!({
            "id": "task_1", "name": "x", "agentId": "a", "goal": "g",
            "status": "ready", "createdAtMs": 1, "updatedAtMs": 1,
            "schemaVersion": 1, "scheduleId": serde_json::Value::Null
        });
        let parsed: TaskDefinition = serde_json::from_value(raw).unwrap();
        assert!(parsed.schedule.is_none());
        // …and never written back.
        let rewritten = serde_json::to_value(&parsed).unwrap();
        assert!(rewritten.get("scheduleId").is_none());
    }

    #[test]
    fn validation_requires_name_agent_goal() {
        let mut def = sample();
        assert!(def.validate().is_ok());
        def.name = "  ".to_string();
        assert!(def.validate().is_err());
        def.name = "ok".into();
        def.agent_id = String::new();
        assert!(def.validate().is_err());
        def.agent_id = "agent_1".into();
        def.goal = "".into();
        assert!(def.validate().is_err());
    }

    #[test]
    fn prompt_composition_appends_instructions_once() {
        let mut def = sample();
        assert_eq!(def.compose_prompt(), "Research 20 companies");
        def.instructions = "Only public information.".into();
        assert_eq!(
            def.compose_prompt(),
            "Research 20 companies\n\nTask instructions:\nOnly public information."
        );
    }

    #[test]
    fn retry_and_constraints_sanitize_into_ceiling_bounds() {
        let retry = TaskRetryPolicy::sanitized(u32::MAX, u64::MAX);
        assert_eq!(retry.max_attempts, MAX_ATTEMPTS_CEILING);
        assert_eq!(retry.backoff_ms, RETRY_BACKOFF_MS_CEILING);
        let constraints = TaskConstraints::sanitized(Some(u64::MAX), Some("  ".into()));
        assert_eq!(constraints.timeout_ms, Some(ATTEMPT_TIMEOUT_MS_CEILING));
        assert_eq!(constraints.required_engine, None);
    }

    fn failed_attempt(category: FailureCategory) -> AttemptRecord {
        AttemptRecord {
            attempt_id: crate::runtime::id::next_attempt_id(),
            task_id: "task_1".into(),
            task_version: 1,
            attempt_number: 1,
            agent_id: "agent_1".into(),
            agent_execution_id: None,
            prompt: "p".into(),
            trigger: None,
            status: AttemptStatus::Failed,
            queued_at_ms: 1,
            started_at_ms: Some(2),
            finished_at_ms: Some(3),
            error: Some(FailureInfo {
                category,
                code: None,
                message: "m".into(),
            }),
            result_summary: None,
            run_log: Vec::new(),
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        }
    }

    #[test]
    fn retry_classification_matches_stage_contract() {
        // Retryable: transient failures.
        assert!(failed_attempt(FailureCategory::NetworkError).failure_is_retryable());
        assert!(failed_attempt(FailureCategory::BrowserError).failure_is_retryable());
        assert!(failed_attempt(FailureCategory::ProfileUnavailable).failure_is_retryable());
        assert!(failed_attempt(FailureCategory::ModelError).failure_is_retryable());
        // Never retry: permission/policy/validation/cancel shapes.
        assert!(!failed_attempt(FailureCategory::PermissionDenied).failure_is_retryable());
        assert!(!failed_attempt(FailureCategory::ValidationError).failure_is_retryable());
        assert!(!failed_attempt(FailureCategory::Cancelled).failure_is_retryable());
    }

    #[test]
    fn attempt_run_log_defaults_empty_for_older_history() {
        // Attempts persisted before run_log existed must read back, not fail.
        let raw = serde_json::json!({
            "attemptId": "att_1", "taskId": "task_1", "taskVersion": 1,
            "attemptNumber": 1, "agentId": "agent_1", "prompt": "p",
            "status": "completed", "queuedAtMs": 1,
        });
        let parsed: AttemptRecord = serde_json::from_value(raw).unwrap();
        assert!(parsed.run_log.is_empty());
        let mut with_log = failed_attempt(FailureCategory::BrowserError);
        with_log.run_log = vec!["Step 1/2: Opening https://a.example".to_string()];
        let json = serde_json::to_value(&with_log).unwrap();
        assert_eq!(json["runLog"][0], "Step 1/2: Opening https://a.example");
    }

    #[test]
    fn statuses_round_trip_as_snake_case() {
        for status in [
            TaskStatus::Draft,
            TaskStatus::Ready,
            TaskStatus::Scheduled,
            TaskStatus::Disabled,
            TaskStatus::Expired,
            TaskStatus::Queued,
            TaskStatus::Running,
            TaskStatus::Paused,
            TaskStatus::Cancelling,
            TaskStatus::Retrying,
            TaskStatus::Completed,
            TaskStatus::Failed,
            TaskStatus::Cancelled,
        ] {
            let json = serde_json::to_string(&status).unwrap();
            let back: TaskStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(back, status);
        }
        assert_eq!(
            serde_json::to_string(&AttemptStatus::Interrupted).unwrap(),
            "\"interrupted\""
        );
    }
}
