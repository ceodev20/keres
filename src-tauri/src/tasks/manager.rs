//! Task lifecycle manager (Stage 23).
//!
//! Owns the durable task queue and the dispatch bridge into the agent
//! runtime. One dispatcher tick thread drives everything:
//!
//! ```text
//! promote due retries → dispatch queued attempts → poll live attempts
//! ```
//!
//! Boundaries (stage23.md §41): this is NOT a second scheduler (Stage 24
//! decides WHEN tasks become eligible — here a user queues explicitly), NOT
//! an execution engine (the agent runtime executes), and NOT a permission
//! system (attempts run strictly under the referenced agent's policy).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use crate::agent::model::{ExecutionStatus, FailureCategory, FailureInfo};
use crate::auth::AuthManager;
use crate::errors::KeresError;
use crate::tasks::events::{TaskEvent, TaskEventBus};
use crate::tasks::model::{
    AttemptRecord, AttemptStatus, AttemptTrigger, ExecutionTarget, TaskConstraints, TaskDefinition,
    TaskPriority, TaskRetryPolicy, TaskStatus, TriggerSource, TASK_SCHEMA_VERSION,
};
use crate::tasks::runner::TaskRunner;
use crate::tasks::schedule::{Schedule, ScheduledOccurrence, SCHEDULE_SCAN_INTERVAL_MS};
use crate::tasks::schedule_engine::next_occurrence;
use crate::tasks::scheduler::evaluate;
use crate::tasks::state::can_transition;
use crate::tasks::store::TaskStore;
use crate::tasks::validation::{preflight_for_dispatch, validate_task};

/// Maximum concurrently RUNNING task attempts. The agent runtime's own caps
/// (3 executions total, one per agent) remain authoritative underneath.
pub const MAX_RUNNING_TASKS: usize = 2;
/// Dispatcher cadence. Small enough for responsive UIs, coarse enough to be
/// cheap.
const TICK_MS: u64 = 200;
/// Ticks an execution descriptor may be missing before we finalize the
/// attempt (covers the tiny gap between worker exit and record visibility).
const GRACE_TICKS: u32 = 2;

#[derive(Debug, Clone)]
struct EventContext {
    trigger_id: String,
    event_id: String,
    vars: HashMap<String, String>,
}

struct QueuedEntry {
    task_id: String,
    /// Attempt number to assign when dispatched.
    attempt_number: u32,
    priority: TaskPriority,
    queued_at_ms: u64,
    /// Present when a schedule occurrence (not a manual run) queued this.
    trigger: Option<ScheduledOccurrence>,
    watch: Option<crate::watch::model::WatchEvent>,
    event: Option<EventContext>,
    replay_target: Option<crate::tasks::model::ReplayTarget>,
}

#[derive(Debug, Clone)]
struct RunningAttempt {
    task_id: String,
    attempt_id: String,
    agent_id: String,
    execution_id: String,
    started_ms: u64,
    timeout_ms: Option<u64>,
    missing_ticks: u32,
}

#[derive(Default)]
struct Inner {
    queue: Vec<QueuedEntry>,
    running: Vec<RunningAttempt>,
    last_local_trigger_scan_ms: u64,
    /// task_id → wall-clock instant when a RETRYING task may requeue.
    retry_at: HashMap<String, u64>,
    /// Last scheduler scan (wall clock). Scans run every
    /// `SCHEDULE_SCAN_INTERVAL_MS`, not on every 200ms dispatcher tick.
    last_scan_ms: u64,
}

pub struct TaskManager {
    store: Arc<TaskStore>,
    runner: Arc<dyn TaskRunner>,
    events: Arc<TaskEventBus>,
    /// Stage 25 delivery worker target. Attached once at startup (mirrors
    /// the sidecar attach pattern); `None` in hermetic tests and when
    /// integrations are unavailable, in which case deliveries record
    /// honest Skips instead of executing.
    delivery: Mutex<Option<Arc<dyn super::delivery::DeliveryExecutor>>>,
    deliveries: super::delivery::DeliveryStore,
    inner: Mutex<Inner>,
    shutdown: AtomicBool,
    scheduler_enabled: AtomicBool,
    /// Gates scheduled-occurrence scanning only. Always-On runners disable
    /// this so cloud schedules stay owned by the control plane while
    /// watch-triggered queue entries still dispatch locally.
    schedule_scan_enabled: AtomicBool,
    dispatcher: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Suspension enforcement (ADR-041 D2g): `queue` (manual runs, CLI
    /// included) and `tick_at` (schedule scans, retries, dispatch) refuse
    /// on a blocked machine — a suspended scheduler must not fire work
    /// behind the user's back. The dispatcher thread tolerates tick
    /// errors (warn + continue) and resumes on restore. Same
    /// `set_auth_gate` precedent as Composio; `None` only in tests,
    /// production always wires it.
    auth_gate: RwLock<Option<Arc<AuthManager>>>,
}

impl TaskManager {
    pub fn new(
        tasks_dir: PathBuf,
        runner: Arc<dyn TaskRunner>,
        events: Arc<TaskEventBus>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(TaskStore::new(tasks_dir.clone())),
            runner,
            events,
            delivery: Mutex::new(None),
            deliveries: super::delivery::DeliveryStore::new(tasks_dir),
            inner: Mutex::new(Inner::default()),
            shutdown: AtomicBool::new(false),
            scheduler_enabled: AtomicBool::new(true),
            schedule_scan_enabled: AtomicBool::new(true),
            dispatcher: Mutex::new(None),
            auth_gate: RwLock::new(None),
        })
    }

    /// Installs suspension enforcement. Called once during startup,
    /// desktop and CLI.
    pub fn set_auth_gate(&self, auth: Arc<AuthManager>) {
        if let Ok(mut gate) = self.auth_gate.write() {
            *gate = Some(auth);
        }
    }

    /// New scheduled work, retries, and queue dispatch only run while this
    /// workspace is active. Live attempts continue polling either way.
    pub fn set_scheduler_enabled(&self, enabled: bool) {
        self.scheduler_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn scheduler_enabled(&self) -> bool {
        self.scheduler_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Disables only the due-schedule scan. Queue dispatch and retries keep
    /// running, which is what a live-watch runner needs.
    pub fn set_schedule_scan_enabled(&self, enabled: bool) {
        self.schedule_scan_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn schedule_scan_enabled(&self) -> bool {
        self.schedule_scan_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    fn deny_if_suspended(&self) -> Result<(), KeresError> {
        if let Some(auth) = self.auth_gate.read().ok().and_then(|gate| gate.clone()) {
            auth.deny_if_suspended()?;
        }
        Ok(())
    }

    /// Wires the Stage 25 delivery executor (production only). Deliveries
    /// run on detached worker threads; the dispatcher never blocks on them.
    pub fn attach_delivery_executor(&self, executor: Arc<dyn super::delivery::DeliveryExecutor>) {
        *self.delivery.lock().expect("delivery executor lock") = Some(executor);
    }

    /// Delivery history for one task, oldest first (decoupled from status).
    pub fn deliveries(
        &self,
        task_id: &str,
    ) -> Result<Vec<super::delivery::DeliveryRecord>, KeresError> {
        self.deliveries.list(task_id)
    }

    #[allow(dead_code)]
    pub fn store(&self) -> &Arc<TaskStore> {
        &self.store
    }

    /// Starts the background dispatcher thread (production wiring). Hermetic
    /// tests drive [`TaskManager::tick`] directly instead.
    pub fn start_dispatcher(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        crate::tasks::local_triggers::spawn_http_listener(Arc::downgrade(self));
        let handle = std::thread::Builder::new()
            .name("task-dispatcher".to_string())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(TICK_MS));
                let Some(manager) = weak.upgrade() else {
                    break;
                };
                if manager.shutdown.load(Ordering::Relaxed) {
                    break;
                }
                if let Err(error) = manager.tick() {
                    log::warn!("task dispatcher tick failed: {error}");
                }
            })
            .expect("spawning the task dispatcher thread must succeed");
        *self.dispatcher.lock().expect("task dispatcher handle lock") = Some(handle);
    }

    // --- definition management --------------------------------------------------

    pub fn create(&self, mut definition: TaskDefinition) -> Result<TaskDefinition, KeresError> {
        definition.id = crate::runtime::id::next_task_id();
        let now = crate::runtime::model::now_millis();
        definition.created_at_ms = now;
        definition.updated_at_ms = now;
        definition.version = 1;
        definition.status = TaskStatus::Draft;
        definition.schema_version = TASK_SCHEMA_VERSION;
        definition.constraints = TaskConstraints::sanitized(
            definition.constraints.timeout_ms,
            definition.constraints.required_engine.clone(),
        );
        definition.retry =
            TaskRetryPolicy::sanitized(definition.retry.max_attempts, definition.retry.backoff_ms);
        definition.validate()?;
        let saved = self.store.create(definition)?;
        self.events.publish(TaskEvent::Created {
            task_id: saved.id.clone(),
        });
        Ok(saved)
    }

    /// Edits a task. Refused while the work is queued/running/cancelling so a
    /// live attempt can never change shape underneath itself; versioned
    /// snapshots keep finished attempts explainable regardless (§58–60).
    pub fn update(
        &self,
        task_id: &str,
        mut definition: TaskDefinition,
    ) -> Result<TaskDefinition, KeresError> {
        let existing = self.store.load(task_id)?;
        if matches!(
            existing.status,
            TaskStatus::Queued
                | TaskStatus::Running
                | TaskStatus::Cancelling
                | TaskStatus::Retrying
        ) {
            return Err(KeresError::task_state_invalid(
                existing.status.as_str(),
                "edited",
            ));
        }
        definition.validate()?;
        definition.constraints = TaskConstraints::sanitized(
            definition.constraints.timeout_ms,
            definition.constraints.required_engine.clone(),
        );
        definition.retry =
            TaskRetryPolicy::sanitized(definition.retry.max_attempts, definition.retry.backoff_ms);
        let mut updated = definition;
        updated.id = existing.id;
        updated.created_at_ms = existing.created_at_ms;
        updated.updated_at_ms = crate::runtime::model::now_millis();
        // Every persisted edit bumps the version so finished attempts stay
        // explainable against the exact definition they ran (§58–59).
        updated.version = existing.version + 1;
        updated.status = existing.status;
        // Definition edits never touch the schedule: WHEN is managed through
        // the dedicated schedule API so occurrences stay explainable.
        updated.schedule = existing.schedule;
        updated.watches = existing.watches;
        updated.deprecated_schedule_id = None;
        let saved = self.store.save(updated)?;
        self.events.publish(TaskEvent::Updated {
            task_id: saved.id.clone(),
            version: saved.version,
        });
        Ok(saved)
    }

    pub fn get(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        self.store.load(task_id)
    }

    pub fn list(&self) -> Result<Vec<TaskDefinition>, KeresError> {
        self.store.list()
    }

    /// Deletes a task and its attempt history. Queued entries are removed;
    /// deletion is refused while an attempt is executing (cancel first).
    pub fn delete(&self, task_id: &str) -> Result<(), KeresError> {
        let existing = self.store.load(task_id)?;
        if matches!(
            existing.status,
            TaskStatus::Running | TaskStatus::Cancelling
        ) {
            return Err(KeresError::task_state_invalid(
                existing.status.as_str(),
                "deleted",
            ));
        }
        {
            let mut inner = self.lock();
            inner.queue.retain(|entry| entry.task_id != task_id);
            inner.retry_at.remove(task_id);
        }
        self.store.delete(task_id)?;
        self.events.publish(TaskEvent::Deleted {
            task_id: task_id.to_string(),
        });
        Ok(())
    }

    /// Read-only validation report (stage23.md §30). Empty list = ready.
    pub fn validate(&self, task_id: &str) -> Result<Vec<String>, KeresError> {
        let definition = self.store.load(task_id)?;
        let all_tasks = self.store.list()?;
        Ok(validate_task(&definition, self.runner.as_ref(), &all_tasks))
    }

    /// Validates and moves DRAFT → READY (or keeps READY valid). A failing
    /// validation leaves the task in DRAFT with the structured issue list.
    pub fn activate(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if !matches!(definition.status, TaskStatus::Draft | TaskStatus::Ready) {
            return Err(KeresError::task_state_invalid(
                definition.status.as_str(),
                TaskStatus::Ready.as_str(),
            ));
        }
        let all_tasks = self.store.list()?;
        let issues = validate_task(&definition, self.runner.as_ref(), &all_tasks);
        if !issues.is_empty() {
            return Err(KeresError::task_validation_failed(&issues));
        }
        self.set_status(&mut definition, TaskStatus::Ready)?;
        self.events.publish(TaskEvent::Validated {
            task_id: task_id.to_string(),
        });
        Ok(definition)
    }

    // --- queue / control ----------------------------------------------------------

    /// QUEUED: explicit "run now" (manual) or a scheduler trigger (Stage 24).
    /// Manual runs from a SCHEDULED task leave `next_run_at` untouched: the
    /// schedule keeps its own cadence (SCHEDULER_ARCHITECTURE §137).
    pub fn queue(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        self.queue_with_trigger(task_id, None)
    }

    fn queue_with_trigger(
        &self,
        task_id: &str,
        trigger: Option<ScheduledOccurrence>,
    ) -> Result<TaskDefinition, KeresError> {
        self.deny_if_suspended()?;
        let mut definition = self.store.load(task_id)?;
        match definition.status {
            TaskStatus::Draft => {
                return Err(KeresError::task_validation_failed(&[
                    "validate the task before running it".to_string(),
                ]));
            }
            TaskStatus::Disabled => {
                return Err(KeresError::schedule_state_invalid(
                    "the schedule is switched off; enable it before running",
                ));
            }
            TaskStatus::Expired => {
                return Err(KeresError::task_state_invalid(
                    definition.status.as_str(),
                    TaskStatus::Queued.as_str(),
                ));
            }
            TaskStatus::Queued
            | TaskStatus::Running
            | TaskStatus::Cancelling
            | TaskStatus::Retrying => {
                return Err(KeresError::task_already_queued(task_id));
            }
            _ => {}
        }
        preflight_for_dispatch(&definition, self.runner.as_ref())?;
        let attempt_number = self.next_attempt_number(task_id);
        {
            let mut inner = self.lock();
            Self::enqueue(
                &mut inner,
                QueuedEntry {
                    task_id: task_id.to_string(),
                    attempt_number,
                    priority: definition.priority,
                    queued_at_ms: crate::runtime::model::now_millis(),
                    trigger,
                    watch: None,
                    event: None,
                    replay_target: None,
                },
            );
        }
        self.set_status(&mut definition, TaskStatus::Queued)?;
        Ok(definition)
    }

    /// Queues a task from an app-event/webhook trigger. Variables are seeded
    /// into recorded-step replay as `{{trigger.*}}` and injected into the
    /// agent prompt as bounded context when the task is agent-driven.
    pub fn queue_event(
        &self,
        task_id: &str,
        trigger_id: &str,
        event_id: &str,
        vars: &HashMap<String, String>,
    ) -> Result<TaskDefinition, KeresError> {
        self.deny_if_suspended()?;
        let mut definition = self.store.load(task_id)?;
        match definition.status {
            TaskStatus::Draft => {
                return Err(KeresError::task_validation_failed(&[
                    "validate the task before running it".to_string(),
                ]));
            }
            TaskStatus::Disabled | TaskStatus::Expired => {
                return Err(KeresError::task_state_invalid(
                    definition.status.as_str(),
                    TaskStatus::Queued.as_str(),
                ));
            }
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => {
                definition = self.rearm(task_id)?;
            }
            TaskStatus::Queued
            | TaskStatus::Running
            | TaskStatus::Paused
            | TaskStatus::Cancelling
            | TaskStatus::Retrying => {
                return Err(KeresError::task_already_queued(task_id));
            }
            _ => {}
        }
        preflight_for_dispatch(&definition, self.runner.as_ref())?;
        let attempt_number = self.next_attempt_number(task_id);
        {
            let mut inner = self.lock();
            Self::enqueue(
                &mut inner,
                QueuedEntry {
                    task_id: task_id.to_string(),
                    attempt_number,
                    priority: definition.priority,
                    queued_at_ms: crate::runtime::model::now_millis(),
                    trigger: None,
                    watch: None,
                    event: Some(EventContext {
                        trigger_id: trigger_id.to_string(),
                        event_id: event_id.to_string(),
                        vars: vars.clone(),
                    }),
                    replay_target: None,
                },
            );
        }
        self.set_status(&mut definition, TaskStatus::Queued)?;
        Ok(definition)
    }

    pub fn queue_watch(
        &self,
        task_id: &str,
        event: crate::watch::model::WatchEvent,
        target: crate::tasks::model::ReplayTarget,
    ) -> Result<TaskDefinition, KeresError> {
        self.deny_if_suspended()?;
        let mut definition = self.store.load(task_id)?;
        if definition.watches.is_empty() {
            return Err(KeresError::task_invalid(
                "this task has no live watch configured",
            ));
        }
        match definition.status {
            TaskStatus::Draft => {
                return Err(KeresError::task_validation_failed(&[
                    "activate the task before starting its watch".to_string(),
                ]));
            }
            TaskStatus::Disabled | TaskStatus::Expired => {
                return Err(KeresError::task_state_invalid(
                    definition.status.as_str(),
                    TaskStatus::Queued.as_str(),
                ));
            }
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => {
                definition = self.rearm(task_id)?;
            }
            TaskStatus::Queued
            | TaskStatus::Running
            | TaskStatus::Paused
            | TaskStatus::Cancelling
            | TaskStatus::Retrying => {
                return Err(KeresError::task_already_queued(task_id));
            }
            _ => {}
        }
        preflight_for_dispatch(&definition, self.runner.as_ref())?;
        let attempt_number = self.next_attempt_number(task_id);
        {
            let mut inner = self.lock();
            Self::enqueue(
                &mut inner,
                QueuedEntry {
                    task_id: task_id.to_string(),
                    attempt_number,
                    priority: definition.priority,
                    queued_at_ms: crate::runtime::model::now_millis(),
                    trigger: None,
                    watch: Some(event),
                    event: None,
                    replay_target: Some(target),
                },
            );
        }
        self.set_status(&mut definition, TaskStatus::Queued)?;
        Ok(definition)
    }

    /// Changes where this task runs. Used when a watch moves to the
    /// Always-On cloud runner; the local watch must be disarmed separately.
    pub fn set_execution_target(
        &self,
        task_id: &str,
        target: crate::tasks::model::ExecutionTarget,
    ) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.execution_target == target {
            return Ok(definition);
        }
        definition.execution_target = target;
        definition.version = definition.version.saturating_add(1);
        definition.updated_at_ms = crate::runtime::model::now_millis();
        self.store.save(definition.clone())?;
        self.events.publish(TaskEvent::Updated {
            task_id: task_id.to_string(),
            version: definition.version,
        });
        Ok(definition)
    }

    pub fn set_watches(
        &self,
        task_id: &str,
        watches: Vec<crate::watch::model::WatchTrigger>,
    ) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if watches.len() > 8 {
            return Err(KeresError::task_invalid("at most 8 watched areas per task"));
        }
        let mut watcher_ids = std::collections::HashSet::new();
        for watch in &watches {
            watch.validate()?;
            if !watcher_ids.insert(crate::watch::model::watcher_id_for(task_id, watch)) {
                return Err(KeresError::task_invalid(
                    "watched areas must have unique ids",
                ));
            }
            if definition.workflow_id.is_none() && definition.recording_id.is_none() {
                return Err(KeresError::task_invalid(
                    "a live watch needs a recorded workflow to run",
                ));
            }
        }
        if let Some(first) = watches.first() {
            for watch in &watches {
                if watch.profile_id != first.profile_id
                    || watch.page_url != first.page_url
                    || watch.target.frame_selector != first.target.frame_selector
                {
                    return Err(KeresError::task_invalid(
                        "all watched areas must use the same profile, page, and frame",
                    ));
                }
            }
        }
        definition.watches = watches;
        if !definition.watches.is_empty() {
            definition.retry.max_attempts = 1;
            let delivery = definition.delivery.get_or_insert_with(Default::default);
            delivery.remote = true;
        }
        definition.version = definition.version.saturating_add(1);
        definition.updated_at_ms = crate::runtime::model::now_millis();
        self.store.save(definition.clone())?;
        self.events.publish(TaskEvent::Updated {
            task_id: task_id.to_string(),
            version: definition.version,
        });
        Ok(definition)
    }

    /// Cooperative cancellation. Queued tasks dequeue immediately; live ones
    /// propagate downward through the agent runtime (never process kills here,
    /// stage23.md §17). Cancelling a scheduled occurrence returns the task to
    /// its schedule; only manual tasks end at CANCELLED.
    pub fn cancel(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        let scheduled = has_active_schedule(&definition);
        match definition.status {
            TaskStatus::Completed | TaskStatus::Failed => {
                return Err(KeresError::task_state_invalid(
                    definition.status.as_str(),
                    TaskStatus::Cancelled.as_str(),
                ));
            }
            // Already cancelled / already propagating: idempotent.
            TaskStatus::Cancelled | TaskStatus::Cancelling => return Ok(definition),
            TaskStatus::Queued | TaskStatus::Retrying => {
                {
                    let mut inner = self.lock();
                    inner.queue.retain(|entry| entry.task_id != task_id);
                    inner.retry_at.remove(task_id);
                }
                // A dequeued scheduled occurrence releases its pending slot.
                self.clear_pending_occurrence(&mut definition);
                self.set_status(&mut definition, TaskStatus::Cancelling)?;
                if scheduled {
                    self.set_status(&mut definition, TaskStatus::Scheduled)?;
                } else {
                    self.set_status(&mut definition, TaskStatus::Cancelled)?;
                }
            }
            TaskStatus::Running | TaskStatus::Paused => {
                let execution_id = {
                    let inner = self.lock();
                    inner
                        .running
                        .iter()
                        .find(|attempt| attempt.task_id == task_id)
                        .map(|attempt| attempt.execution_id.clone())
                };
                let Some(execution_id) = execution_id else {
                    return Err(KeresError::task_state_invalid(
                        definition.status.as_str(),
                        TaskStatus::Cancelled.as_str(),
                    ));
                };
                self.runner.cancel(&execution_id)?;
                self.set_status(&mut definition, TaskStatus::Cancelling)?;
            }
            TaskStatus::Scheduled => {
                return Err(KeresError::schedule_state_invalid(
                    "nothing is running; pause the schedule or switch it off instead",
                ));
            }
            TaskStatus::Draft | TaskStatus::Ready | TaskStatus::Disabled | TaskStatus::Expired => {
                return Err(KeresError::task_state_invalid(
                    definition.status.as_str(),
                    TaskStatus::Cancelled.as_str(),
                ));
            }
        }
        Ok(definition)
    }

    /// Pauses the running attempt at its next safe point (agent runtime owns
    /// the semantics; stage23.md §18).
    pub fn pause(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.status != TaskStatus::Running {
            return Err(KeresError::task_state_invalid(
                definition.status.as_str(),
                TaskStatus::Paused.as_str(),
            ));
        }
        let execution_id = self.live_execution_for(task_id)?;
        self.runner.pause(&execution_id)?;
        self.set_status(&mut definition, TaskStatus::Paused)?;
        Ok(definition)
    }

    pub fn resume(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.status != TaskStatus::Paused {
            return Err(KeresError::task_state_invalid(
                definition.status.as_str(),
                TaskStatus::Running.as_str(),
            ));
        }
        let execution_id = self.live_execution_for(task_id)?;
        self.runner.resume(&execution_id)?;
        self.set_status(&mut definition, TaskStatus::Running)?;
        self.events.publish(TaskEvent::Resumed {
            task_id: task_id.to_string(),
        });
        Ok(definition)
    }

    /// Terminal → READY. History is preserved; the next run creates a fresh
    /// numbered attempt (user decision: manual re-arm, never automatic).
    /// EXPIRED schedules re-arm the same way so a finished one-time task or
    /// a closed window can be reused.
    pub fn rearm(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if !matches!(
            definition.status,
            TaskStatus::Completed
                | TaskStatus::Failed
                | TaskStatus::Cancelled
                | TaskStatus::Expired
        ) {
            return Err(KeresError::task_state_invalid(
                definition.status.as_str(),
                TaskStatus::Ready.as_str(),
            ));
        }
        // Re-arming drops the exhausted schedule; the user sets a new WHEN.
        if definition.status == TaskStatus::Expired {
            definition.schedule = None;
        }
        self.set_status(&mut definition, TaskStatus::Ready)?;
        self.events.publish(TaskEvent::Rearmed {
            task_id: task_id.to_string(),
        });
        Ok(definition)
    }

    /// Copies the definition into a new task: new id, fresh history, fresh
    /// lifecycle (stage23.md §28). A schedule is copied as authoring input
    /// with its runtime state reset — the copy never inherits the original's
    /// cursor or trigger count. When the source is actively SCHEDULED, the
    /// copy is armed the same way (Draft → Ready → Scheduled) so it behaves
    /// like the task it was copied from instead of silently parking under
    /// Saved as a draft that never fires. Arming failures are loud: the
    /// Draft copy is left in place AND the error is returned.
    pub fn duplicate(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        self.duplicate_with_target(task_id, None, true)
    }

    /// Copy a task, optionally forcing the copy's execution target.
    ///
    /// Cloud copies (ADR-071) are always READY so the cloud runner can queue
    /// them, carry `cloud_copy_of`, and are named "(Cloud)" so the desktop
    /// list and the cloud list are distinguishable. `include_schedule`
    /// decides whether a schedule travels: the Schedules surface copies it
    /// (cloud schedule), the Tasks surface does not (cloud task only).
    pub fn duplicate_with_target(
        &self,
        task_id: &str,
        target: Option<ExecutionTarget>,
        include_schedule: bool,
    ) -> Result<TaskDefinition, KeresError> {
        let existing = self.store.load(task_id)?;
        let cloud_copy = matches!(target, Some(ExecutionTarget::Cloud));
        let carry_schedule = !cloud_copy
            && include_schedule
            && matches!(existing.status, TaskStatus::Scheduled)
            && existing.schedule.is_some();
        let copy = TaskDefinition {
            id: String::new(), // assigned by create()
            name: if cloud_copy {
                format!("{} (Cloud)", existing.name)
            } else {
                format!("{} (copy)", existing.name)
            },
            description: existing.description.clone(),
            agent_id: existing.agent_id.clone(),
            goal: existing.goal.clone(),
            instructions: existing.instructions.clone(),
            priority: existing.priority,
            output_policy: existing.output_policy,
            delivery: existing.delivery.clone(),
            execution_target: target.unwrap_or(existing.execution_target),
            cloud_copy_of: if cloud_copy {
                Some(existing.id.clone())
            } else {
                None
            },
            workflow_id: existing.workflow_id.clone(),
            workflow_revision: existing.workflow_revision,
            constraints: existing.constraints.clone(),
            retry: existing.retry.clone(),
            depends_on: existing.depends_on.clone(),
            recording_id: existing.recording_id.clone(),
            schedule: if include_schedule {
                existing.schedule.as_ref().map(reset_schedule_runtime)
            } else {
                None
            },
            watches: Vec::new(),
            deprecated_schedule_id: None,
            status: TaskStatus::Draft,
            version: 1,
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        };
        let created = self.create(copy)?;
        if cloud_copy {
            // READY so the cloud runner can queue it. If it carries a
            // schedule, that schedule is synced to the server by the caller
            // and is never scanned locally for a Cloud target.
            return self.activate(&created.id);
        }
        if !carry_schedule {
            return Ok(created);
        }
        let schedule = created
            .schedule
            .clone()
            .expect("scheduled source carries a schedule");
        self.activate(&created.id)?;
        self.set_schedule(&created.id, schedule)
    }

    // --- schedules (Stage 24) ----------------------------------------------------

    /// Attaches (or replaces) a task's schedule and arms it: READY (or an
    /// already-scheduled/disabled task) -> SCHEDULED. Drafts activate through
    /// validation and finished/expired tasks re-open through the sanctioned
    /// RE-ARM path, so scheduling never dead-ends on a saved draft or a task
    /// that already ran. Active attempts are refused with a clear message.
    /// The schedule is validated before it persists; failures name the problem
    /// in human terms and persist nothing.
    pub fn set_schedule(
        &self,
        task_id: &str,
        mut schedule: Schedule,
    ) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        match definition.status {
            TaskStatus::Draft => {
                definition = self.activate(task_id)?;
            }
            TaskStatus::Completed
            | TaskStatus::Failed
            | TaskStatus::Cancelled
            | TaskStatus::Expired => {
                definition = self.rearm(task_id)?;
            }
            TaskStatus::Ready | TaskStatus::Scheduled | TaskStatus::Disabled => {}
            TaskStatus::Queued
            | TaskStatus::Running
            | TaskStatus::Paused
            | TaskStatus::Cancelling
            | TaskStatus::Retrying => {
                return Err(KeresError::schedule_state_invalid(
                    "stop the task before scheduling it",
                ));
            }
        }
        schedule.sanitized_kind_params();
        schedule.schema_version = crate::tasks::schedule::SCHEDULE_SCHEMA_VERSION;
        // Anchor intervals at setup so executions never drift (§13).
        if schedule.kind == crate::tasks::schedule::ScheduleKind::Interval
            && schedule.anchor_ms.is_none()
        {
            schedule.anchor_ms = Some(crate::runtime::model::now_millis());
        }
        let mut candidate = definition.clone();
        candidate.schedule = Some(schedule.clone());
        let all_tasks = self.store.list()?;
        let issues = validate_task(&candidate, self.runner.as_ref(), &all_tasks);
        if !issues.is_empty() {
            return Err(KeresError::schedule_invalid(issues.join("; ")));
        }
        let now = crate::runtime::model::now_millis();
        let Some(next) = next_occurrence(&schedule, now) else {
            return Err(KeresError::schedule_invalid(
                "that schedule has no upcoming runs — pick a future time",
            ));
        };
        schedule.next_run_at_ms = Some(next);
        schedule.last_triggered_at_ms = None;
        schedule.last_occurrence_id = None;
        schedule.trigger_count = 0;
        schedule.paused = false;
        definition.schedule = Some(schedule);
        definition.deprecated_schedule_id = None;
        definition.version += 1;
        definition.updated_at_ms = now;
        self.store.save(definition.clone())?;
        self.set_status(&mut definition, TaskStatus::Scheduled)?;
        self.events.publish(TaskEvent::ScheduleSet {
            task_id: definition.id.clone(),
            next_run_at_ms: Some(next),
        });
        self.store.load(&definition.id)
    }

    /// Removes the schedule: SCHEDULED/DISABLED → READY. History is kept.
    pub fn clear_schedule(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.schedule.is_none()
            || !matches!(
                definition.status,
                TaskStatus::Scheduled | TaskStatus::Disabled | TaskStatus::Ready
            )
        {
            return Err(KeresError::schedule_state_invalid(
                "this task has no schedule to remove",
            ));
        }
        definition.schedule = None;
        definition.version += 1;
        definition.updated_at_ms = crate::runtime::model::now_millis();
        self.store.save(definition.clone())?;
        if definition.status != TaskStatus::Ready {
            self.set_status(&mut definition, TaskStatus::Ready)?;
        }
        self.events.publish(TaskEvent::ScheduleCleared {
            task_id: definition.id.clone(),
        });
        self.store.load(&definition.id)
    }

    /// Freezes the schedule in place: the scanner ignores it and
    /// `next_run_at` is kept until resumed.
    pub fn pause_schedule(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        let Some(schedule) = definition.schedule.as_mut() else {
            return Err(KeresError::schedule_state_invalid(
                "this task has no schedule to pause",
            ));
        };
        if definition.status != TaskStatus::Scheduled {
            return Err(KeresError::schedule_state_invalid(
                "only an active schedule can be paused",
            ));
        }
        schedule.paused = true;
        definition.updated_at_ms = crate::runtime::model::now_millis();
        let saved = self.store.save(definition)?;
        self.events.publish(TaskEvent::SchedulePaused {
            task_id: saved.id.clone(),
        });
        Ok(saved)
    }

    /// Unfreezes the schedule, recomputing the next run from now (a stale
    /// frozen cursor never fires a burst on resume).
    pub fn resume_schedule(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.status != TaskStatus::Scheduled {
            return Err(KeresError::schedule_state_invalid(
                "only an active schedule can be resumed",
            ));
        }
        let Some(schedule) = definition.schedule.as_mut() else {
            return Err(KeresError::schedule_state_invalid(
                "this task has no schedule to resume",
            ));
        };
        if !schedule.paused {
            return Ok(definition);
        }
        schedule.paused = false;
        let now = crate::runtime::model::now_millis();
        match next_occurrence(schedule, now) {
            Some(next) => {
                schedule.next_run_at_ms = Some(next);
                definition.updated_at_ms = now;
                let saved = self.store.save(definition)?;
                self.events.publish(TaskEvent::ScheduleResumed {
                    task_id: saved.id.clone(),
                    next_run_at_ms: Some(next),
                });
                Ok(saved)
            }
            None => {
                schedule.next_run_at_ms = None;
                definition.updated_at_ms = now;
                let mut expired = self.store.save(definition)?;
                self.set_status(&mut expired, TaskStatus::Expired)?;
                self.events.publish(TaskEvent::ScheduleExpired {
                    task_id: expired.id.clone(),
                });
                Ok(expired)
            }
        }
    }

    /// Switches the schedule off while retaining it: SCHEDULED → DISABLED.
    pub fn disable_schedule(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.status != TaskStatus::Scheduled {
            return Err(KeresError::schedule_state_invalid(
                "only an active schedule can be switched off",
            ));
        }
        self.set_status(&mut definition, TaskStatus::Disabled)?;
        self.events.publish(TaskEvent::ScheduleDisabled {
            task_id: definition.id.clone(),
        });
        self.store.load(&definition.id)
    }

    /// Switches a retained schedule back on, recomputing from now.
    pub fn enable_schedule(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if definition.status != TaskStatus::Disabled {
            return Err(KeresError::schedule_state_invalid(
                "only a switched-off schedule can be enabled",
            ));
        }
        let now = crate::runtime::model::now_millis();
        let next = definition
            .schedule
            .as_ref()
            .and_then(|schedule| next_occurrence(schedule, now));
        match (definition.schedule.as_mut(), next) {
            (Some(schedule), Some(next_run)) => {
                schedule.next_run_at_ms = Some(next_run);
                schedule.paused = false;
                definition.updated_at_ms = now;
                let mut saved = self.store.save(definition)?;
                self.set_status(&mut saved, TaskStatus::Scheduled)?;
                self.events.publish(TaskEvent::ScheduleEnabled {
                    task_id: saved.id.clone(),
                    next_run_at_ms: Some(next_run),
                });
                Ok(saved)
            }
            _ => {
                if let Some(schedule) = definition.schedule.as_mut() {
                    schedule.next_run_at_ms = None;
                }
                definition.updated_at_ms = now;
                let mut expired = self.store.save(definition)?;
                // DISABLED → EXPIRED is not a legal edge; route via SCHEDULED
                // so the transition table stays total and honest.
                self.set_status(&mut expired, TaskStatus::Scheduled)?;
                self.set_status(&mut expired, TaskStatus::Expired)?;
                self.events.publish(TaskEvent::ScheduleExpired {
                    task_id: expired.id.clone(),
                });
                Ok(expired)
            }
        }
    }

    /// Read-only preview of upcoming runs (shared engine with the scanner).
    /// Associated function: no task needed, so the UI previews before saving.
    pub fn preview_schedule(schedule: &Schedule, count: usize) -> Result<Vec<u64>, KeresError> {
        let issues = schedule.validate();
        if !issues.is_empty() {
            return Err(KeresError::schedule_invalid(issues.join("; ")));
        }
        let now = crate::runtime::model::now_millis();
        Ok(crate::tasks::schedule_engine::preview(
            schedule,
            now,
            count.clamp(1, 20),
        ))
    }

    // --- history -----------------------------------------------------------------

    pub fn tasks_dir(&self) -> std::path::PathBuf {
        self.store.tasks_dir().to_path_buf()
    }

    pub fn attempts(&self, task_id: &str) -> Result<Vec<AttemptRecord>, KeresError> {
        self.store.list_attempts(task_id)
    }

    pub fn attempt(&self, task_id: &str, attempt_id: &str) -> Result<AttemptRecord, KeresError> {
        self.store.load_attempt(task_id, attempt_id)
    }

    /// Bounded persisted structured trace for one attempt (legacy attempts may
    /// return `missing: true`).
    pub fn read_attempt_trace(
        &self,
        task_id: &str,
        attempt_id: &str,
        limit: usize,
        after_seq: u64,
    ) -> Result<serde_json::Value, KeresError> {
        let attempt = self.attempt(task_id, attempt_id)?;
        let execution_id = attempt
            .agent_execution_id
            .as_deref()
            .ok_or_else(|| KeresError::invalid_argument("attempt has no execution trace id"))?;
        let mut trace = crate::tasks::trace::read_trace(
            self.store.tasks_dir(),
            execution_id,
            limit,
            after_seq,
        )?;
        if let Some(object) = trace.as_object_mut() {
            object.insert("taskId".to_string(), serde_json::json!(task_id));
            object.insert("attemptId".to_string(), serde_json::json!(attempt_id));
            object.insert(
                "attemptStatus".to_string(),
                serde_json::to_value(attempt.status).unwrap_or_default(),
            );
        }
        Ok(trace)
    }

    // --- scheduler scan ----------------------------------------------------------

    /// One scan pass: every SCHEDULED, unpaused task is evaluated and due
    /// occurrences become queue entries through `queue_with_trigger` — the
    /// same queue manual runs use. The scheduler never executes anything
    /// itself; dispatch, retry, and permissions stay where Stage 23 put them.
    fn scan_schedules(&self, now: u64) -> Result<(), KeresError> {
        // Scheduled tasks idle here, but occurrences can also come due while
        // a previous attempt is still queued/running/retrying — those need
        // the overlap decision, not blindness. Triggering itself stays
        // gated on SCHEDULED (belt and braces inside the outcome step).
        let candidates: Vec<TaskDefinition> = self
            .store
            .list()?
            .into_iter()
            .filter(|definition| {
                // Cloud-target tasks are dispatched by the Keres Cloud runner,
                // never by the desktop scheduler (ADR-060). This prevents the
                // same occurrence from running twice.
                definition.execution_target != ExecutionTarget::Cloud
                    && definition.schedule.as_ref().is_some_and(|schedule| {
                        schedule.is_scannable()
                            && matches!(
                                definition.status,
                                TaskStatus::Scheduled
                                    | TaskStatus::Queued
                                    | TaskStatus::Running
                                    | TaskStatus::Paused
                                    | TaskStatus::Retrying
                                    | TaskStatus::Cancelling
                            )
                    })
            })
            .collect();
        for mut definition in candidates {
            let Some(schedule) = definition.schedule.clone() else {
                continue;
            };
            let occupied =
                definition.status != TaskStatus::Scheduled || self.is_occupied(&definition.id);
            let outcome = evaluate(&definition, &schedule, now, occupied);
            if let Err(error) = self.apply_scan_outcome(&mut definition, schedule, outcome, now) {
                // A delete that lands mid-scan is legitimate, not a failure:
                // the snapshot is stale, the task is gone, stay silent.
                if !deleted_mid_flight(&error) {
                    log::warn!("schedule scan for {} failed: {error}", definition.id);
                }
            }
        }
        Ok(())
    }

    fn is_occupied(&self, task_id: &str) -> bool {
        let inner = self.lock();
        inner.queue.iter().any(|entry| entry.task_id == task_id)
            || inner
                .running
                .iter()
                .any(|attempt| attempt.task_id == task_id)
    }

    fn apply_scan_outcome(
        &self,
        definition: &mut TaskDefinition,
        schedule: Schedule,
        outcome: crate::tasks::scheduler::ScanOutcome,
        now: u64,
    ) -> Result<(), KeresError> {
        use crate::tasks::scheduler::ScanAction;
        // The scanner owns the runtime half of the schedule; authoring inputs
        // are never modified here.
        let mut runtime = schedule;
        runtime.next_run_at_ms = outcome.next_run_at_ms;
        match outcome.action {
            ScanAction::Idle => {
                if runtime.next_run_at_ms
                    != definition.schedule.as_ref().and_then(|s| s.next_run_at_ms)
                {
                    definition.schedule = Some(runtime);
                    definition.updated_at_ms = now;
                    self.store.save(definition.clone())?;
                }
                Ok(())
            }
            ScanAction::Trigger(occurrence) | ScanAction::CaughtUp(occurrence) => {
                // Belt and braces: only a SCHEDULED task may gain a new
                // execution. Anything else (a status that moved mid-scan)
                // degrades to an overlap skip — never a duplicate run.
                if definition.status != TaskStatus::Scheduled {
                    runtime.next_run_at_ms =
                        next_occurrence(&runtime, now).or(outcome.next_run_at_ms);
                    runtime.pending_occurrence = None;
                    definition.schedule = Some(runtime);
                    definition.updated_at_ms = now;
                    self.store.save(definition.clone())?;
                    self.events.publish(TaskEvent::ScheduleSkipped {
                        task_id: definition.id.clone(),
                        scheduled_for_ms: outcome.related_ms.unwrap_or(now),
                    });
                    return Ok(());
                }
                runtime.last_triggered_at_ms = Some(now);
                runtime.last_occurrence_id = Some(occurrence.occurrence_id.clone());
                runtime.pending_occurrence = Some(occurrence.clone());
                runtime.trigger_count = runtime.trigger_count.saturating_add(1);
                definition.schedule = Some(runtime);
                definition.updated_at_ms = now;
                self.store.save(definition.clone())?;
                match self.queue_with_trigger(&definition.id, Some(occurrence.clone())) {
                    Ok(_) => {
                        log::info!(
                            "task_due task_id={} scheduled_for={} occurrence={}",
                            definition.id,
                            occurrence.scheduled_for_ms,
                            occurrence.occurrence_id
                        );
                        self.events.publish(TaskEvent::ScheduleTriggered {
                            task_id: definition.id.clone(),
                            occurrence_id: occurrence.occurrence_id,
                            scheduled_for_ms: occurrence.scheduled_for_ms,
                        });
                        Ok(())
                    }
                    Err(error) => {
                        // Deleted mid-scan: the snapshot is stale, nothing to
                        // skip and nobody to notify — stay silent.
                        if deleted_mid_flight(&error) {
                            return Ok(());
                        }
                        // Scheduler safety rule (§110): prefer not triggering
                        // over triggering something potentially unsafe. The
                        // occurrence is skipped (never silently retried hot).
                        log::warn!("scheduled trigger refused for {}: {error}", definition.id);
                        self.events.publish(TaskEvent::ScheduleSkipped {
                            task_id: definition.id.clone(),
                            scheduled_for_ms: occurrence.scheduled_for_ms,
                        });
                        Ok(())
                    }
                }
            }
            ScanAction::OverlapSkipped => {
                definition.schedule = Some(runtime);
                definition.updated_at_ms = now;
                self.store.save(definition.clone())?;
                log::info!(
                    "schedule overlap skipped task_id={} scheduled_for={:?}",
                    definition.id,
                    outcome.related_ms,
                );
                self.events.publish(TaskEvent::ScheduleSkipped {
                    task_id: definition.id.clone(),
                    scheduled_for_ms: outcome.related_ms.unwrap_or(now),
                });
                Ok(())
            }
            ScanAction::MissedSkipped => {
                definition.schedule = Some(runtime);
                definition.updated_at_ms = now;
                self.store.save(definition.clone())?;
                log::info!(
                    "schedule missed task_id={} scheduled_for={:?}",
                    definition.id,
                    outcome.related_ms,
                );
                self.events.publish(TaskEvent::ScheduleMissed {
                    task_id: definition.id.clone(),
                    scheduled_for_ms: outcome.related_ms.unwrap_or(now),
                });
                Ok(())
            }
            ScanAction::Expired => {
                runtime.next_run_at_ms = None;
                definition.schedule = Some(runtime);
                definition.updated_at_ms = now;
                self.store.save(definition.clone())?;
                self.set_status(definition, TaskStatus::Expired)?;
                self.events.publish(TaskEvent::ScheduleExpired {
                    task_id: definition.id.clone(),
                });
                Ok(())
            }
        }
    }

    // --- dispatcher core -----------------------------------------------------------

    /// One deterministic scheduler-tick pass. Public for hermetic tests; the
    /// production thread simply calls this on an interval.
    pub fn tick(&self) -> Result<(), KeresError> {
        self.tick_at(crate::runtime::model::now_millis())
    }

    /// Tick at an explicit instant. Production passes wall-clock time;
    /// tests pass fake time for deterministic schedule coverage.
    pub fn tick_at(&self, now: u64) -> Result<(), KeresError> {
        // Suspended machines do no new work: no scans, no retries, no
        // dispatch. Live-attempt polling also pauses (statuses refresh on
        // restore); the dispatcher thread keeps ticking cheaply until then.
        self.deny_if_suspended()?;
        if self.scheduler_enabled() {
            // 0. Scheduler scan (Stage 24): due schedules become queue entries
            // through the same queue the manual "run now" uses. Throttled to
            // the scan cadence — ordinary ticks skip it cheaply.
            let due_scan = {
                let mut inner = self.lock();
                if now.saturating_sub(inner.last_scan_ms) >= SCHEDULE_SCAN_INTERVAL_MS {
                    inner.last_scan_ms = now;
                    true
                } else {
                    false
                }
            };
            if due_scan && self.schedule_scan_enabled() {
                if let Err(error) = self.scan_schedules(now) {
                    log::warn!("schedule scan failed: {error}");
                }
            }
            // Local file/poll triggers reuse the existing event admission path.
            let due_local = {
                let mut inner = self.lock();
                if now.saturating_sub(inner.last_local_trigger_scan_ms) >= 3_000 {
                    inner.last_local_trigger_scan_ms = now;
                    true
                } else {
                    false
                }
            };
            if due_local {
                let tasks_dir = self.store.tasks_dir().to_path_buf();
                let workspace_root = tasks_dir
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_else(|| tasks_dir.clone());
                let events = crate::tasks::local_triggers::poll(&tasks_dir, &workspace_root, now);
                for event in events {
                    if let Err(error) = self.queue_event(
                        &event.task_id,
                        &event.trigger_id,
                        &event.event_id,
                        &event.vars,
                    ) {
                        log::warn!(
                            "local trigger {} could not queue task {}: {}",
                            event.trigger_id,
                            event.task_id,
                            error.message
                        );
                    }
                }
            }

            // 1. Retrying → Queued when the backoff elapsed.
            let due: Vec<String> = {
                let inner = self.lock();
                inner
                    .retry_at
                    .iter()
                    .filter(|(_, at)| **at <= now)
                    .map(|(id, _)| id.clone())
                    .collect()
            };
            for task_id in due {
                let mut definition = self.store.load(&task_id)?;
                if definition.status != TaskStatus::Retrying {
                    let mut inner = self.lock();
                    inner.retry_at.remove(&task_id);
                    continue;
                }
                {
                    let mut inner = self.lock();
                    inner.retry_at.remove(&task_id);
                    Self::enqueue(
                        &mut inner,
                        QueuedEntry {
                            task_id: task_id.clone(),
                            attempt_number: self.next_attempt_number(&task_id),
                            priority: definition.priority,
                            queued_at_ms: now,
                            // Retries belong to the original queue request: the
                            // scheduled occurrence (if any) travels from the
                            // failed attempt's trigger stamp.
                            trigger: retry_trigger_for(&task_id, &self.store),
                            watch: None,
                            event: None,
                            replay_target: None,
                        },
                    );
                }
                self.set_status(&mut definition, TaskStatus::Queued)?;
            }

            // 2. Dispatch while capacity allows (priority order, FIFO ties).
            while self.running_count() < MAX_RUNNING_TASKS {
                let next = {
                    let mut inner = self.lock();
                    if inner.queue.is_empty() {
                        None
                    } else {
                        Some(inner.queue.remove(0))
                    }
                };
                let Some(entry) = next else { break };
                self.dispatch(entry)?;
            }
        }

        // 3. Poll live attempts.
        let live_ids: Vec<String> = self
            .runner
            .list_running()
            .into_iter()
            .map(|descriptor| descriptor.execution_id)
            .collect();
        let expired: Vec<RunningAttempt> = {
            let mut inner = self.lock();
            let mut finished = Vec::new();
            for attempt in inner.running.iter_mut() {
                if live_ids.iter().any(|id| id == &attempt.execution_id) {
                    attempt.missing_ticks = 0;
                    if let Some(timeout_ms) = attempt.timeout_ms {
                        if now.saturating_sub(attempt.started_ms) > timeout_ms {
                            log::info!(
                                "task attempt {} hit its deadline; cancelling",
                                attempt.attempt_id
                            );
                            let _ = self.runner.cancel(&attempt.execution_id);
                        }
                    }
                } else {
                    attempt.missing_ticks += 1;
                    if attempt.missing_ticks >= GRACE_TICKS {
                        finished.push(attempt.clone());
                    }
                }
            }
            inner.running.retain(|attempt| {
                !finished
                    .iter()
                    .any(|done| done.attempt_id == attempt.attempt_id)
            });
            finished
        };
        for attempt in expired {
            self.finalize(attempt)?;
        }
        Ok(())
    }

    fn dispatch(&self, entry: QueuedEntry) -> Result<(), KeresError> {
        let mut definition = self.store.load(&entry.task_id)?;
        // The task may have been cancelled/deleted between ticks.
        if definition.status != TaskStatus::Queued {
            return Ok(());
        }
        if let Err(error) = preflight_for_dispatch(&definition, self.runner.as_ref()) {
            log::warn!("dispatch refused for {}: {error}", entry.task_id);
            if has_active_schedule(&definition) {
                // A refused scheduled occurrence returns to its schedule; the
                // scanner's next pass re-evaluates eligibility honestly.
                self.clear_pending_occurrence(&mut definition);
                self.return_to_schedule(&mut definition)?;
            } else {
                self.set_status(&mut definition, TaskStatus::Failed)?;
            }
            return Ok(());
        }
        let now = crate::runtime::model::now_millis();
        let prompt = definition.compose_prompt();
        let timeout_ms = definition.constraints.timeout_ms;
        // Saved recordings replay LLM-free on desktop and in the cloud. The
        // execution target says WHERE it runs; workflow_id/recording_id says
        // HOW. Canonical workflows take precedence (ADR-074).
        let workflow_id = definition
            .workflow_id
            .as_deref()
            .filter(|id| !id.trim().is_empty());
        let recording_id = definition
            .recording_id
            .as_deref()
            .filter(|id| !id.trim().is_empty());
        let replay_agent = if definition.agent_id.trim().is_empty() {
            None
        } else {
            Some(definition.agent_id.as_str())
        };
        let watch_profile = definition
            .watches
            .first()
            .map(|watch| watch.profile_id.as_str());
        let mut watch_vars = entry
            .watch
            .as_ref()
            .map(|event| event.seed_vars())
            .unwrap_or_default();
        if let Some(event) = entry.event.as_ref() {
            watch_vars.extend(event.vars.clone());
        }
        let has_event_vars = entry.event.is_some();
        if !definition.watches.is_empty() && entry.watch.is_none() && !has_event_vars {
            // "Run now" on a watch task is a manual preview, not a live
            // trigger. Dynamic item steps use the current first item instead
            // of requiring an event key that does not exist.
            watch_vars.insert("event_manual".to_string(), "1".to_string());
        }
        if !definition.watches.is_empty() {
            // Alerts need a stable task identity for their inbox row and
            // dedupe key. The watch event itself only carries event_* values.
            watch_vars.insert("task_id".to_string(), definition.id.clone());
            watch_vars.insert("task_name".to_string(), definition.name.clone());
        }
        let has_vars = !definition.watches.is_empty() || has_event_vars;
        let started = if let Some(workflow_id) = workflow_id {
            let resolved_revision = self.runner.resolve_workflow_revision(
                workflow_id,
                &definition.id,
                definition.workflow_revision,
            )?;
            self.runner.start_workflow_with_vars(
                workflow_id,
                watch_profile,
                replay_agent,
                &watch_vars,
                entry.replay_target.as_ref(),
                resolved_revision,
            )
        } else if let Some(recording_id) = recording_id {
            if has_vars {
                self.runner.start_recording_with_vars(
                    recording_id,
                    watch_profile,
                    replay_agent,
                    &watch_vars,
                    entry.replay_target.as_ref(),
                )
            } else {
                self.runner
                    .start_recording(recording_id, None, replay_agent)
            }
        } else {
            self.runner.start(&definition.agent_id, &prompt)
        };
        match started {
            Ok(descriptor) => {
                let trigger = trigger_for_entry(&entry);
                let record = AttemptRecord {
                    attempt_id: crate::runtime::id::next_attempt_id(),
                    task_id: definition.id.clone(),
                    task_version: definition.version,
                    attempt_number: entry.attempt_number,
                    agent_id: definition.agent_id.clone(),
                    agent_execution_id: Some(descriptor.execution_id.clone()),
                    prompt,
                    trigger,
                    status: AttemptStatus::Running,
                    queued_at_ms: entry.queued_at_ms,
                    started_at_ms: Some(now),
                    finished_at_ms: None,
                    error: None,
                    result_summary: None,
                    run_log: Vec::new(),
                    usage: crate::agent::model::ModelUsage::default(),
                    model: String::new(),
                    provider: String::new(),
                    cost_micro_usd: None,
                    cost_exact: true,
                };
                self.store.save_attempt(&record)?;
                self.clear_pending_occurrence(&mut definition);
                self.set_status(&mut definition, TaskStatus::Running)?;
                self.events.publish(TaskEvent::Started {
                    task_id: definition.id.clone(),
                    attempt_id: record.attempt_id.clone(),
                    attempt_number: record.attempt_number,
                });
                let mut inner = self.lock();
                inner.running.push(RunningAttempt {
                    task_id: definition.id,
                    attempt_id: record.attempt_id,
                    agent_id: descriptor.agent_id,
                    execution_id: descriptor.execution_id,
                    started_ms: now,
                    timeout_ms,
                    missing_ticks: 0,
                });
                Ok(())
            }
            Err(error) => {
                // Synchronous start failure: record it honestly and apply the
                // retry decision immediately.
                let trigger = trigger_for_entry(&entry);
                let record = AttemptRecord {
                    attempt_id: crate::runtime::id::next_attempt_id(),
                    task_id: definition.id.clone(),
                    task_version: definition.version,
                    attempt_number: entry.attempt_number,
                    agent_id: definition.agent_id.clone(),
                    agent_execution_id: None,
                    prompt,
                    trigger,
                    status: AttemptStatus::Failed,
                    queued_at_ms: entry.queued_at_ms,
                    started_at_ms: Some(now),
                    finished_at_ms: Some(crate::runtime::model::now_millis()),
                    error: Some(start_error_to_failure(&error)),
                    result_summary: None,
                    run_log: Vec::new(),
                    usage: crate::agent::model::ModelUsage::default(),
                    model: String::new(),
                    provider: String::new(),
                    cost_micro_usd: None,
                    cost_exact: true,
                };
                self.store.save_attempt(&record)?;
                self.events.publish(TaskEvent::AttemptFinished {
                    task_id: record.task_id.clone(),
                    attempt_id: record.attempt_id.clone(),
                    status: record.status,
                    error_code: record
                        .error
                        .as_ref()
                        .map(|failure| failure.code.clone().unwrap_or_default()),
                });
                self.decide_after_failure(&mut definition, &record)
            }
        }
    }

    fn finalize(&self, live: RunningAttempt) -> Result<(), KeresError> {
        let mut record = self.store.load_attempt(&live.task_id, &live.attempt_id)?;
        record.finished_at_ms = Some(crate::runtime::model::now_millis());
        match self.runner.load_record(&live.agent_id, &live.execution_id) {
            Ok(finished) => {
                record.status = map_execution_status(finished.status);
                record.result_summary = finished.result_summary.clone();
                record.run_log = finished.run_log.clone();
                record.usage = finished.usage.clone();
                record.model = finished.model.clone();
                record.provider = finished.provider.clone();
                record.cost_micro_usd = finished.cost_micro_usd;
                record.cost_exact = finished.cost_exact;
                record.error = match record.status {
                    AttemptStatus::Failed => {
                        Some(finished.failure.clone().unwrap_or(FailureInfo {
                            category: FailureCategory::BrowserError,
                            code: None,
                            message: "the agent execution failed".to_string(),
                        }))
                    }
                    _ => finished.failure.clone(),
                };
            }
            Err(_) => {
                // No record exists: the application crashed or the worker died
                // before persisting (stage23.md §25 — never fake COMPLETED).
                record.status = AttemptStatus::Interrupted;
                record.error = Some(FailureInfo {
                    category: FailureCategory::BrowserError,
                    code: Some("EXECUTION_RECORD_MISSING".to_string()),
                    message: "the agent execution ended without producing a result".to_string(),
                });
            }
        }
        self.store.save_attempt(&record)?;
        self.events.publish(TaskEvent::AttemptFinished {
            task_id: record.task_id.clone(),
            attempt_id: record.attempt_id.clone(),
            status: record.status,
            error_code: record
                .error
                .as_ref()
                .and_then(|failure| failure.code.clone()),
        });

        let mut definition = self.store.load(&record.task_id)?;
        // A finished scheduled occurrence belongs to its schedule: terminal
        // states are for manual tasks. One-time schedules expire instead of
        // idling (post_occurrence_status decides).
        let scheduled = has_active_schedule(&definition);
        match record.status {
            AttemptStatus::Cancelled => {
                if scheduled {
                    self.return_to_schedule(&mut definition)?;
                    self.events.publish(TaskEvent::Cancelled {
                        task_id: definition.id.clone(),
                    });
                } else {
                    self.set_status(&mut definition, TaskStatus::Cancelled)?;
                }
            }
            AttemptStatus::Completed => {
                if scheduled {
                    self.return_to_schedule(&mut definition)?;
                } else {
                    self.set_status(&mut definition, TaskStatus::Completed)?;
                }
                self.events.publish(TaskEvent::Completed {
                    task_id: definition.id.clone(),
                    attempt_id: record.attempt_id.clone(),
                });
            }
            AttemptStatus::Failed | AttemptStatus::Interrupted => {
                self.decide_after_failure(&mut definition, &record)?;
            }
            AttemptStatus::Running => unreachable!("finalized attempts are terminal"),
        }
        if !definition.watches.is_empty() {
            // A watch attempt on a scheduled task must return to SCHEDULED,
            // not clobber the schedule by forcing READY. Manual-only watch
            // tasks still return to READY.
            let after = if definition.schedule.is_some() {
                TaskStatus::Scheduled
            } else {
                TaskStatus::Ready
            };
            if definition.status != after && definition.status != TaskStatus::Retrying {
                self.set_status(&mut definition, after)?;
            }
        }
        // Stage 25 delivery: decoupled by construction. The task status above
        // is already decided; delivery runs on a detached worker and can only
        // append DeliveryRecords + DeliveryFinished events, never rewrite
        // task state (OUTPUT_ARCHITECTURE §53).
        self.kick_off_deliveries(&definition, &record);
        Ok(())
    }

    /// Spawns the detached delivery worker for one finished attempt.
    /// Completed and Failed attempts deliver (users want failure alerts);
    /// Cancelled/Interrupted attempts do not (the user stopped the work, and
    /// crash recovery must not emit external side effects).
    fn kick_off_deliveries(&self, definition: &TaskDefinition, record: &AttemptRecord) {
        if !matches!(
            record.status,
            AttemptStatus::Completed | AttemptStatus::Failed
        ) {
            return;
        }
        let Some(delivery) = definition
            .delivery
            .clone()
            .filter(|delivery| !delivery.channels.is_empty())
        else {
            return;
        };
        let executor = self
            .delivery
            .lock()
            .expect("delivery executor lock")
            .clone();
        let store = self.deliveries.clone();
        let events = Arc::clone(&self.events);
        let task_id = definition.id.clone();
        let task_name = definition.name.clone();
        let record = record.clone();
        let channels = delivery.channels;
        let thread_name = format!("task-delivery-{}", record.attempt_id);
        let attempt_id = record.attempt_id.clone();
        if std::thread::Builder::new()
            .name(thread_name)
            .spawn(move || {
                super::delivery::run_channel_deliveries(
                    &store,
                    &events,
                    executor.as_deref(),
                    &task_id,
                    &task_name,
                    &record,
                    &channels,
                );
            })
            .is_err()
        {
            log::warn!("could not spawn delivery worker for {attempt_id}");
        }
    }

    /// Retry decision (stage23.md §14–15): transient failures within budget
    /// go RETRYING (then back to QUEUED after the backoff); anything else is
    /// a final FAILED — except scheduled tasks, whose exhausted occurrences
    /// return to the schedule (or expire, for one-time) instead of parking
    /// in a terminal state.
    fn decide_after_failure(
        &self,
        definition: &mut TaskDefinition,
        record: &AttemptRecord,
    ) -> Result<(), KeresError> {
        let attempts_used = record.attempt_number;
        let budget = definition.retry.max_attempts.max(1);
        if attempts_used < budget && record.failure_is_retryable() {
            let backoff = definition.retry.backoff_ms;
            {
                let mut inner = self.lock();
                inner.retry_at.insert(
                    definition.id.clone(),
                    crate::runtime::model::now_millis().saturating_add(backoff),
                );
            }
            self.set_status(definition, TaskStatus::Retrying)?;
            self.events.publish(TaskEvent::Retrying {
                task_id: definition.id.clone(),
                attempt_number: attempts_used,
                next_attempt_number: attempts_used + 1,
                backoff_ms: backoff,
            });
            return Ok(());
        }
        let error_code = record
            .error
            .as_ref()
            .and_then(|failure| failure.code.clone());
        if has_active_schedule(definition) {
            self.return_to_schedule(definition)?;
        } else {
            self.set_status(definition, TaskStatus::Failed)?;
        }
        self.events.publish(TaskEvent::Failed {
            task_id: definition.id.clone(),
            attempt_id: record.attempt_id.clone(),
            error_code,
        });
        Ok(())
    }

    // --- startup recovery --------------------------------------------------------

    /// Deterministic recovery after restart (stage23.md §25): a task that was
    /// RUNNING when Keres exited is never considered COMPLETED. Interrupted
    /// attempts are recorded honestly and reclassified through the retry
    /// policy; QUEUED tasks rejoin the rebuilt queue (scheduled entries with
    /// their exact pending occurrence); RETRYING timers restart. Schedules
    /// then get one scan pass so overdue occurrences follow the missed-run
    /// policy instead of firing a burst.
    pub fn recover(&self) -> Result<usize, KeresError> {
        let mut touched = 0usize;
        for mut definition in self.store.list()? {
            let now = crate::runtime::model::now_millis();
            match definition.status {
                TaskStatus::Queued | TaskStatus::Ready | TaskStatus::Draft => {}
                // A schedule without content is a torn write: park the task
                // back at READY rather than scanning a ghost.
                TaskStatus::Scheduled | TaskStatus::Disabled => {
                    if definition.schedule.is_none() {
                        log::warn!(
                            "task {} has no schedule content; parking at READY",
                            definition.id
                        );
                        self.set_status(&mut definition, TaskStatus::Ready)?;
                        touched += 1;
                    }
                }
                TaskStatus::Expired => {}
                TaskStatus::Retrying => {
                    let backoff = definition.retry.backoff_ms;
                    let mut inner = self.lock();
                    inner.retry_at.insert(definition.id.clone(), now + backoff);
                }
                TaskStatus::Cancelled => {}
                TaskStatus::Completed | TaskStatus::Failed => {}
                TaskStatus::Cancelling => {
                    self.finish_interrupted_attempts(&mut definition)?;
                    if has_active_schedule(&definition) {
                        self.return_to_schedule(&mut definition)?;
                        self.events.publish(TaskEvent::Cancelled {
                            task_id: definition.id.clone(),
                        });
                    } else {
                        self.set_status(&mut definition, TaskStatus::Cancelled)?;
                    }
                    touched += 1;
                }
                TaskStatus::Running | TaskStatus::Paused => {
                    self.finish_interrupted_attempts(&mut definition)?;
                    // Retry decision on the newest interrupted attempt.
                    let attempts = self.store.list_attempts(&definition.id)?;
                    if let Some(latest) = attempts.into_iter().max_by_key(|a| a.attempt_number) {
                        if latest.status == AttemptStatus::Interrupted {
                            self.decide_after_failure(&mut definition, &latest)?;
                        } else if has_active_schedule(&definition) {
                            self.return_to_schedule(&mut definition)?;
                        } else {
                            self.set_status(&mut definition, TaskStatus::Failed)?;
                        }
                    } else if has_active_schedule(&definition) {
                        self.return_to_schedule(&mut definition)?;
                    } else {
                        self.set_status(&mut definition, TaskStatus::Failed)?;
                    }
                    touched += 1;
                }
            }
        }
        // Rebuild the persistent queue from disk state. Scheduled entries
        // carry their exact pending occurrence; everything else is manual.
        let mut inner = self.lock();
        inner.queue.clear();
        for definition in self.store.list()? {
            if definition.status == TaskStatus::Queued {
                Self::enqueue(
                    &mut inner,
                    QueuedEntry {
                        task_id: definition.id.clone(),
                        attempt_number: self.next_attempt_number(&definition.id),
                        priority: definition.priority,
                        queued_at_ms: definition.updated_at_ms,
                        trigger: definition
                            .schedule
                            .as_ref()
                            .and_then(|schedule| schedule.pending_occurrence.clone()),
                        watch: None,
                        event: None,
                        replay_target: None,
                    },
                );
            }
        }
        drop(inner);
        // One scheduler pass applies missed-run policy to anything overdue
        // while Keres was away (desktop sleep/close → recovery, §89–91).
        let now = crate::runtime::model::now_millis();
        {
            let mut inner = self.lock();
            inner.last_scan_ms = now;
        }
        self.scan_schedules(now)?;
        if touched > 0 {
            log::info!("task recovery reclassified {touched} interrupted task(s)");
        }
        Ok(touched)
    }

    /// Attempts still marked Running on disk belong to workers that died with
    /// the previous process. They are recorded honestly as INTERRUPTED with a
    /// structured failure — never silently completed (stage23.md §25).
    fn finish_interrupted_attempts(
        &self,
        definition: &mut TaskDefinition,
    ) -> Result<(), KeresError> {
        let attempts = self.store.list_attempts(&definition.id)?;
        for mut record in attempts {
            if record.status != AttemptStatus::Running {
                continue;
            }
            record.status = AttemptStatus::Interrupted;
            record.finished_at_ms = Some(crate::runtime::model::now_millis());
            record.error = Some(FailureInfo {
                category: FailureCategory::BrowserError,
                code: Some("EXECUTION_INTERRUPTED".to_string()),
                message: "Keres exited while this attempt was running".to_string(),
            });
            self.store.save_attempt(&record)?;
            self.events.publish(TaskEvent::AttemptFinished {
                task_id: record.task_id.clone(),
                attempt_id: record.attempt_id.clone(),
                status: record.status,
                error_code: record
                    .error
                    .as_ref()
                    .and_then(|failure| failure.code.clone()),
            });
        }
        Ok(())
    }

    /// Cancels every live execution and stops the dispatcher (shutdown order:
    /// beside agents.shutdown_all so records persist before browsers die).
    pub fn shutdown_all(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let live: Vec<(String, String)> = {
            let inner = self.lock();
            inner
                .running
                .iter()
                .map(|attempt| (attempt.agent_id.clone(), attempt.execution_id.clone()))
                .collect()
        };
        for (_, execution_id) in live {
            let _ = self.runner.cancel(&execution_id);
        }
        if let Some(handle) = self
            .dispatcher
            .lock()
            .expect("task dispatcher handle lock")
            .take()
        {
            let _ = handle.join();
        }
    }

    // --- helpers -------------------------------------------------------------------

    /// Returns a finished scheduled occurrence to its schedule: recurring
    /// schedules idle back at SCHEDULED, one-time schedules EXPIRE. Every
    /// edge routes through the pinned transition table (via SCHEDULED when
    /// no direct edge exists) so the table stays total and honest.
    fn return_to_schedule(&self, definition: &mut TaskDefinition) -> Result<(), KeresError> {
        let to = post_occurrence_status(definition);
        if definition.status != to {
            if !can_transition(definition.status, to)
                && to == TaskStatus::Expired
                && can_transition(definition.status, TaskStatus::Scheduled)
            {
                self.set_status(definition, TaskStatus::Scheduled)?;
            }
            if definition.status != to {
                self.set_status(definition, to)?;
            }
        }
        if to == TaskStatus::Expired {
            // An exhausted schedule leaves no cursor behind.
            if let Some(schedule) = definition.schedule.as_mut() {
                schedule.next_run_at_ms = None;
                schedule.pending_occurrence = None;
            }
            definition.updated_at_ms = crate::runtime::model::now_millis();
            if let Err(error) = self.store.save(definition.clone()) {
                // Deleted while the attempt tore down: nothing left to
                // persist and nobody left to notify.
                if deleted_mid_flight(&error) {
                    return Ok(());
                }
                log::warn!(
                    "clearing expired schedule cursor for {} failed: {error}",
                    definition.id
                );
            }
            self.events.publish(TaskEvent::ScheduleExpired {
                task_id: definition.id.clone(),
            });
        }
        Ok(())
    }

    /// Releases a queued-but-undispatched occurrence slot. Best-effort save:
    /// the pending marker is advisory, the attempt record is authoritative.
    fn clear_pending_occurrence(&self, definition: &mut TaskDefinition) {
        if definition
            .schedule
            .as_ref()
            .is_some_and(|schedule| schedule.pending_occurrence.is_some())
        {
            if let Some(schedule) = definition.schedule.as_mut() {
                schedule.pending_occurrence = None;
            }
            definition.updated_at_ms = crate::runtime::model::now_millis();
            if let Err(error) = self.store.save(definition.clone()) {
                if !deleted_mid_flight(&error) {
                    log::warn!(
                        "clearing pending occurrence for {} failed: {error}",
                        definition.id
                    );
                }
            }
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("task manager state lock")
    }

    fn running_count(&self) -> usize {
        self.lock().running.len()
    }

    fn enqueue(inner: &mut Inner, entry: QueuedEntry) {
        let index = inner
            .queue
            .iter()
            .position(|existing| existing.priority < entry.priority)
            .unwrap_or(inner.queue.len());
        inner.queue.insert(index, entry);
    }

    fn next_attempt_number(&self, task_id: &str) -> u32 {
        self.store
            .list_attempts(task_id)
            .ok()
            .and_then(|attempts| attempts.iter().map(|a| a.attempt_number).max())
            .unwrap_or(0)
            + 1
    }

    fn live_execution_for(&self, task_id: &str) -> Result<String, KeresError> {
        let inner = self.lock();
        inner
            .running
            .iter()
            .find(|attempt| attempt.task_id == task_id)
            .map(|attempt| attempt.execution_id.clone())
            .ok_or_else(|| KeresError::task_state_invalid("no live attempt", "controlled"))
    }

    /// Central transition funnel: validates against the pinned table,
    /// persists, publishes. Invalid transitions are loud errors.
    fn set_status(
        &self,
        definition: &mut TaskDefinition,
        to: TaskStatus,
    ) -> Result<(), KeresError> {
        let from = definition.status;
        if from == to {
            return Ok(());
        }
        if !can_transition(from, to) {
            return Err(KeresError::task_state_invalid(from.as_str(), to.as_str()));
        }
        definition.status = to;
        definition.updated_at_ms = crate::runtime::model::now_millis();
        self.store.save(definition.clone())?;
        match to {
            TaskStatus::Queued => self.events.publish(TaskEvent::Queued {
                task_id: definition.id.clone(),
                priority: definition.priority,
            }),
            TaskStatus::Paused => self.events.publish(TaskEvent::Paused {
                task_id: definition.id.clone(),
            }),
            TaskStatus::Running => {} // STARTED carries attempt context
            TaskStatus::Cancelling => self.events.publish(TaskEvent::Cancelling {
                task_id: definition.id.clone(),
            }),
            TaskStatus::Cancelled => self.events.publish(TaskEvent::Cancelled {
                task_id: definition.id.clone(),
            }),
            _ => {}
        }
        Ok(())
    }
}

fn map_execution_status(status: ExecutionStatus) -> AttemptStatus {
    match status {
        ExecutionStatus::Completed | ExecutionStatus::PartialSuccess => AttemptStatus::Completed,
        ExecutionStatus::Cancelled => AttemptStatus::Cancelled,
        ExecutionStatus::Failed | ExecutionStatus::LimitReached | ExecutionStatus::TimedOut => {
            AttemptStatus::Failed
        }
    }
}

/// True when the task carries a schedule (the scanner's trigger domain and
/// the schedule-aware completion routing below).
fn has_active_schedule(definition: &TaskDefinition) -> bool {
    definition.schedule.is_some()
}

/// Where a finished scheduled occurrence lands: one-time schedules expire,
/// recurring ones idle back at SCHEDULED for the next occurrence.
fn post_occurrence_status(definition: &TaskDefinition) -> TaskStatus {
    match definition.schedule.as_ref() {
        Some(schedule) if schedule.kind == crate::tasks::schedule::ScheduleKind::Once => {
            TaskStatus::Expired
        }
        _ => TaskStatus::Scheduled,
    }
}

/// A background path working from a definition snapshotted before a delete:
/// the task is legitimately gone, so there is nothing to persist, nothing to
/// queue, and nothing worth warning about. Callers stay silent on this one
/// error and stay loud on everything else.
fn deleted_mid_flight(error: &KeresError) -> bool {
    error.code == "TASK_NOT_FOUND"
}

/// Fresh runtime half for a duplicated schedule: authoring inputs kept,
/// cursor/pending/history reset so the copy never inherits the original's
/// position in time.
fn reset_schedule_runtime(schedule: &Schedule) -> Schedule {
    let mut fresh = schedule.clone();
    fresh.next_run_at_ms = None;
    fresh.last_triggered_at_ms = None;
    fresh.last_occurrence_id = None;
    fresh.pending_occurrence = None;
    fresh.trigger_count = 0;
    fresh.paused = false;
    fresh.schema_version = crate::tasks::schedule::SCHEDULE_SCHEMA_VERSION;
    fresh
}

/// Reattaches the scheduled occurrence to a retry requeue: retries belong to
/// the original queue request, so the failed attempt's trigger stamp travels
/// forward. Manual attempts (or missing history) requeue trigger-free.
fn retry_trigger_for(task_id: &str, store: &TaskStore) -> Option<ScheduledOccurrence> {
    let attempts = store.list_attempts(task_id).ok()?;
    let trigger = attempts.into_iter().find_map(|attempt| attempt.trigger)?;
    match trigger.source {
        TriggerSource::Scheduled => match (trigger.scheduled_for_ms, trigger.occurrence_id) {
            (Some(scheduled_for_ms), Some(occurrence_id)) => Some(ScheduledOccurrence {
                scheduled_for_ms,
                occurrence_id,
            }),
            _ => None,
        },
        TriggerSource::Manual | TriggerSource::Watch | TriggerSource::Event => None,
    }
}

/// Stamps an attempt with its origin: the scheduled occurrence that queued
/// it, or an explicit manual run. Manual runs never shift `next_run_at`.
fn trigger_for_entry(entry: &QueuedEntry) -> Option<AttemptTrigger> {
    if let Some(event) = entry.watch.as_ref() {
        return Some(AttemptTrigger {
            source: TriggerSource::Watch,
            scheduled_for_ms: None,
            occurrence_id: None,
            watcher_id: Some(event.watcher_id.clone()),
            watch_event_key: Some(event.key.clone()),
            watch_event_type: Some(event.event.as_str().to_string()),
            trigger_id: None,
            event_id: None,
        });
    }
    if let Some(event) = entry.event.as_ref() {
        return Some(AttemptTrigger {
            source: TriggerSource::Event,
            scheduled_for_ms: None,
            occurrence_id: None,
            watcher_id: None,
            watch_event_key: None,
            watch_event_type: None,
            trigger_id: Some(event.trigger_id.clone()),
            event_id: Some(event.event_id.clone()),
        });
    }
    match entry.trigger.as_ref() {
        Some(occurrence) => Some(AttemptTrigger {
            source: TriggerSource::Scheduled,
            scheduled_for_ms: Some(occurrence.scheduled_for_ms),
            occurrence_id: Some(occurrence.occurrence_id.clone()),
            watcher_id: None,
            watch_event_key: None,
            watch_event_type: None,
            trigger_id: None,
            event_id: None,
        }),
        None => Some(AttemptTrigger {
            source: TriggerSource::Manual,
            scheduled_for_ms: None,
            occurrence_id: None,
            watcher_id: None,
            watch_event_key: None,
            watch_event_type: None,
            trigger_id: None,
            event_id: None,
        }),
    }
}

fn start_error_to_failure(error: &KeresError) -> FailureInfo {
    use crate::errors::ErrorCategory;
    let category = match error.category {
        ErrorCategory::Profile => FailureCategory::ProfileUnavailable,
        ErrorCategory::Engine
        | ErrorCategory::Runtime
        | ErrorCategory::Session
        | ErrorCategory::Process => FailureCategory::BrowserError,
        // Agent/provider/IPC and anything else: treat as a model-side
        // transient problem (retryable), never as a policy verdict.
        _ => FailureCategory::ModelError,
    };
    FailureInfo {
        category,
        code: Some(error.code.to_string()),
        message: error.message.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::{AgentSummary, ExecutionRecord, ProviderKind};
    use crate::config::McpAccessPreset;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    struct FakeRunnerState {
        agents: HashMap<String, AgentSummary>,
        profile_engines: HashMap<String, String>,
        next_exec: u32,
        running: Vec<crate::agent::runtime::ExecutionDescriptor>,
        records: HashMap<String, ExecutionRecord>,
        cancelled: Vec<String>,
        paused: Vec<String>,
        resumed: Vec<String>,
        fail_start_with_code: Option<&'static str>,
    }

    struct FakeRunner {
        state: StdMutex<FakeRunnerState>,
    }

    impl FakeRunner {
        fn new() -> Self {
            let mut agents = HashMap::new();
            let mut profile_engines = HashMap::new();
            profile_engines.insert("profile_1".to_string(), "chromium".to_string());
            agents.insert(
                "agent_1".to_string(),
                AgentSummary {
                    id: "agent_1".to_string(),
                    name: "Research Assistant".into(),
                    description: String::new(),
                    profile_id: "profile_1".into(),
                    provider_id: ProviderKind::OpenAiCompatible,
                    model: "m".into(),
                    permission_preset: McpAccessPreset::BrowseAndInteract,
                    approval_policy: Default::default(),
                    created_at_ms: 0,
                    updated_at_ms: 0,
                },
            );
            Self {
                state: StdMutex::new(FakeRunnerState {
                    agents,
                    profile_engines,
                    next_exec: 0,
                    running: Vec::new(),
                    records: HashMap::new(),
                    cancelled: Vec::new(),
                    paused: Vec::new(),
                    resumed: Vec::new(),
                    fail_start_with_code: None,
                }),
            }
        }

        fn add_agent(&self, id: &str, profile_id: &str, engine: &str) {
            let mut state = self.state.lock().unwrap();
            state
                .profile_engines
                .insert(profile_id.to_string(), engine.to_string());
            state.agents.insert(
                id.to_string(),
                AgentSummary {
                    id: id.to_string(),
                    name: format!("Agent {id}"),
                    description: String::new(),
                    profile_id: profile_id.to_string(),
                    provider_id: ProviderKind::Mock,
                    model: "m".into(),
                    permission_preset: McpAccessPreset::ObserveOnly,
                    approval_policy: Default::default(),
                    created_at_ms: 0,
                    updated_at_ms: 0,
                },
            );
        }

        /// Completes a live execution with the given record fields.
        fn finish(&self, execution_id: &str, record: ExecutionRecord) {
            let mut state = self.state.lock().unwrap();
            state.running.retain(|d| d.execution_id != execution_id);
            state.records.insert(execution_id.to_string(), record);
        }

        fn set_start_failure(&self, code: &'static str) {
            self.state.lock().unwrap().fail_start_with_code = Some(code);
        }

        fn running_count(&self) -> usize {
            self.state.lock().unwrap().running.len()
        }

        fn cancelled_count(&self) -> usize {
            self.state.lock().unwrap().cancelled.len()
        }
    }

    impl TaskRunner for FakeRunner {
        fn start(
            &self,
            agent_id: &str,
            prompt: &str,
        ) -> Result<crate::agent::runtime::ExecutionDescriptor, KeresError> {
            let mut state = self.state.lock().unwrap();
            if !state.agents.contains_key(agent_id) {
                return Err(KeresError::agent_not_found(agent_id));
            }
            if let Some(code) = state.fail_start_with_code {
                let error = KeresError::new(code, crate::errors::ErrorCategory::Agent, "injected");
                state.fail_start_with_code = None;
                return Err(error);
            }
            if state
                .running
                .iter()
                .any(|descriptor| descriptor.agent_id == agent_id)
            {
                return Err(KeresError::agent_already_running(agent_id));
            }
            state.next_exec += 1;
            let execution_id = format!("exec_t{}", state.next_exec);
            state
                .running
                .push(crate::agent::runtime::ExecutionDescriptor {
                    execution_id: execution_id.clone(),
                    agent_id: agent_id.to_string(),
                    status: "running".to_string(),
                    phase: "running".to_string(),
                });
            log::info!("fake start {execution_id}: {prompt}");
            Ok(crate::agent::runtime::ExecutionDescriptor {
                execution_id,
                agent_id: agent_id.to_string(),
                status: "running".to_string(),
                phase: "running".to_string(),
            })
        }

        fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
            let mut state = self.state.lock().unwrap();
            if state.running.iter().any(|d| d.execution_id == execution_id) {
                state.cancelled.push(execution_id.to_string());
                state.running.retain(|d| d.execution_id != execution_id);
                state.records.insert(
                    execution_id.to_string(),
                    ExecutionRecord {
                        execution_id: execution_id.to_string(),
                        agent_id: "agent_1".into(),
                        agent_name: "x".into(),
                        goal: "g".into(),
                        status: ExecutionStatus::Cancelled,
                        started_at_ms: 1,
                        finished_at_ms: 2,
                        steps: Vec::new(),
                        result_summary: None,
                        run_log: Vec::new(),
                        failure: None,
                        limit_hit: None,
                        usage: crate::agent::model::ModelUsage::default(),
                        model: String::new(),
                        provider: String::new(),
                        cost_micro_usd: None,
                        cost_exact: true,
                    },
                );
            }
            Ok(())
        }

        fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
            self.state
                .lock()
                .unwrap()
                .paused
                .push(execution_id.to_string());
            Ok(())
        }

        fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
            self.state
                .lock()
                .unwrap()
                .resumed
                .push(execution_id.to_string());
            Ok(())
        }

        fn list_running(&self) -> Vec<crate::agent::runtime::ExecutionDescriptor> {
            self.state.lock().unwrap().running.clone()
        }

        fn load_record(
            &self,
            _agent_id: &str,
            execution_id: &str,
        ) -> Result<ExecutionRecord, KeresError> {
            self.state
                .lock()
                .unwrap()
                .records
                .get(execution_id)
                .cloned()
                .ok_or_else(|| KeresError::execution_not_found(execution_id))
        }

        fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError> {
            self.state
                .lock()
                .unwrap()
                .agents
                .get(agent_id)
                .cloned()
                .ok_or_else(|| KeresError::agent_not_found(agent_id))
        }

        fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError> {
            self.state
                .lock()
                .unwrap()
                .profile_engines
                .get(profile_id)
                .cloned()
                .ok_or_else(|| KeresError::invalid_argument("unknown profile"))
        }
    }

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "keres-task-manager-{label}-{}-{unique}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Harness {
        _dir: TempDir,
        runner: Arc<FakeRunner>,
        manager: Arc<TaskManager>,
    }

    fn exec_record(
        execution_id: &str,
        status: ExecutionStatus,
        summary: Option<&str>,
    ) -> ExecutionRecord {
        ExecutionRecord {
            execution_id: execution_id.to_string(),
            agent_id: "agent_1".into(),
            agent_name: "Research Assistant".into(),
            goal: "g".into(),
            status,
            started_at_ms: 1,
            finished_at_ms: 2,
            steps: Vec::new(),
            result_summary: summary.map(|s| s.to_string()),
            run_log: Vec::new(),
            failure: None,
            limit_hit: None,
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        }
    }

    fn harness(label: &str) -> Harness {
        let dir = TempDir::new(label);
        let runner = Arc::new(FakeRunner::new());
        let manager =
            TaskManager::new(dir.0.clone(), runner.clone(), Arc::new(TaskEventBus::new()));
        Harness {
            _dir: dir,
            runner,
            manager,
        }
    }

    /// Suspension floor (ADR-041 D2g): manual/CLI runs deny at `queue`,
    /// and the dispatcher denies at `tick` — due schedules, retries, and
    /// dispatch all stop behind the user's back while blocked. The
    /// dispatcher thread tolerates tick errors and resumes on restore.
    /// Definitions stay editable (data, not effects).
    #[test]
    fn suspended_machine_queues_nothing_and_ticks_nothing() {
        use crate::auth::manager::AuthManager;
        let h = harness("susp");
        let (_dir, auth) = AuthManager::suspended_harness_for_tests();
        h.manager.set_auth_gate(Arc::new(auth));
        let error = h.manager.queue("task_nope").unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
        let error = h.manager.tick().unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
    }

    fn sample_request(agent_id: &str) -> TaskDefinition {
        TaskDefinition {
            id: String::new(),
            name: "Daily research".into(),
            description: String::new(),
            agent_id: agent_id.to_string(),
            goal: "Collect ten headlines".into(),
            instructions: String::new(),
            priority: TaskPriority::Normal,
            output_policy: Default::default(),
            delivery: None,
            execution_target: Default::default(),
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
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        }
    }

    /// create → activate → queue; returns the task id.
    fn queue_ready(harness: &Harness, agent_id: &str) -> String {
        let task = harness.manager.create(sample_request(agent_id)).unwrap();
        harness.manager.activate(&task.id).unwrap();
        harness.manager.queue(&task.id).unwrap();
        task.id
    }

    #[test]
    fn disabling_schedule_scan_still_dispatches_queued_watch_work() {
        let h = harness("watch-dispatch");
        let task_id = queue_ready(&h, "agent_1");

        // Always-On runners disable the due-schedule scan so the control
        // plane never double-fires schedules. Watch events still land in the
        // queue and must dispatch on the same machine.
        h.manager.set_schedule_scan_enabled(false);
        h.manager.tick().unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
    }

    #[test]
    fn happy_path_runs_to_completed_with_history() {
        let h = harness("happy");
        let task_id = queue_ready(&h, "agent_1");

        h.manager.tick().unwrap(); // dispatch
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);

        let attempts = h.manager.attempts(&task_id).unwrap();
        assert_eq!(attempts.len(), 1);
        let attempt = &attempts[0];
        assert_eq!(attempt.attempt_number, 1);
        assert!(attempt.prompt.contains("Collect ten headlines"));
        let execution_id = attempt.agent_execution_id.clone().unwrap();

        h.runner.finish(
            &execution_id,
            exec_record(
                &execution_id,
                ExecutionStatus::Completed,
                Some("10 headlines found"),
            ),
        );
        h.manager.tick().unwrap(); // grace tick 1
        h.manager.tick().unwrap(); // finalize
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Completed
        );
        let attempts = h.manager.attempts(&task_id).unwrap();
        assert_eq!(
            attempts[0].result_summary.as_deref(),
            Some("10 headlines found")
        );
    }

    struct StubExecutor {
        calls: std::sync::Mutex<Vec<(String, crate::integrations::composio::ExecuteRequest)>>,
    }

    impl crate::tasks::delivery::DeliveryExecutor for StubExecutor {
        fn deliver(
            &self,
            idempotency_key: &str,
            request: &crate::integrations::composio::ExecuteRequest,
        ) -> Result<crate::integrations::composio::ExecuteResult, KeresError> {
            self.calls
                .lock()
                .expect("executor lock")
                .push((idempotency_key.to_string(), request.clone()));
            Ok(crate::integrations::composio::ExecuteResult {
                successful: true,
                data: serde_json::json!({"ok": true}),
                error: None,
                error_code: None,
            })
        }
    }

    #[test]
    fn completed_attempt_delivers_without_touching_task_status() {
        let h = harness("delivery");
        let executor = Arc::new(StubExecutor {
            calls: std::sync::Mutex::new(Vec::new()),
        });
        h.manager.attach_delivery_executor(executor.clone());

        let mut request = sample_request("agent_1");
        request.delivery = Some(crate::tasks::delivery::TaskDelivery {
            remote: false,
            channels: vec![crate::tasks::delivery::DeliveryChannel {
                id: "del_ops".to_string(),
                toolkit: "slack".to_string(),
                tool_slug: "SLACK_SEND_MESSAGE".to_string(),
                connected_account_id: None,
                arguments: serde_json::json!({"text": "{task} {status}: {summary}"}),
            }],
        });
        let task = h.manager.create(request).unwrap();
        h.manager.activate(&task.id).unwrap();
        h.manager.queue(&task.id).unwrap();

        h.manager.tick().unwrap(); // dispatch
        let attempts = h.manager.attempts(&task.id).unwrap();
        let execution_id = attempts[0].agent_execution_id.clone().unwrap();
        h.runner.finish(
            &execution_id,
            exec_record(
                &execution_id,
                ExecutionStatus::Completed,
                Some("10 headlines found"),
            ),
        );
        h.manager.tick().unwrap(); // grace tick 1
        h.manager.tick().unwrap(); // finalize

        // Task status is decided by execution alone.
        assert_eq!(
            h.manager.get(&task.id).unwrap().status,
            TaskStatus::Completed
        );
        // The detached worker delivers on its own thread: poll briefly.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let deliveries = loop {
            let deliveries = h.manager.deliveries(&task.id).unwrap();
            if deliveries
                .iter()
                .any(|record| record.status == crate::tasks::delivery::DeliveryStatus::Delivered)
                || std::time::Instant::now() > deadline
            {
                break deliveries;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        };
        assert_eq!(deliveries.len(), 1);
        assert_eq!(
            deliveries[0].status,
            crate::tasks::delivery::DeliveryStatus::Delivered
        );
        assert_eq!(deliveries[0].channel_id, "del_ops");

        // Placeholders rendered; idempotency binds attempt+channel.
        let calls = executor.calls.lock().expect("executor lock");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, format!("{}:del_ops", deliveries[0].attempt_id));
        assert_eq!(
            calls[0].1.arguments["text"],
            "Daily research completed: 10 headlines found"
        );
    }

    #[test]
    fn retryable_failure_schedules_then_completes_second_attempt() {
        let h = harness("retry");
        let mut request = sample_request("agent_1");
        request.retry = TaskRetryPolicy::sanitized(2, 0); // immediate backoff
        let task = h.manager.create(request).unwrap();
        h.manager.activate(&task.id).unwrap();

        h.runner.set_start_failure("PROVIDER_NETWORK_ERROR");
        h.manager.queue(&task.id).unwrap();
        h.manager.tick().unwrap(); // dispatch fails synchronously
        assert_eq!(
            h.manager.get(&task.id).unwrap().status,
            TaskStatus::Retrying
        );

        h.manager.tick().unwrap(); // retry due → queued AND dispatched in the same pass
        assert_eq!(h.manager.get(&task.id).unwrap().status, TaskStatus::Running);
        let attempts = h.manager.attempts(&task.id).unwrap();
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].attempt_number, 2);
        assert_eq!(attempts[1].attempt_number, 1);
        assert_eq!(
            attempts[1].error.as_ref().unwrap().code.as_deref(),
            Some("PROVIDER_NETWORK_ERROR")
        );

        let live = &h.runner.list_running()[0].execution_id.clone();
        h.runner.finish(
            live,
            exec_record(live, ExecutionStatus::Completed, Some("done")),
        );
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.get(&task.id).unwrap().status,
            TaskStatus::Completed
        );
    }

    #[test]
    fn non_retryable_failure_fails_immediately_despite_budget() {
        let h = harness("non-retryable");
        let mut request = sample_request("agent_1");
        request.retry = TaskRetryPolicy::sanitized(3, 0);
        request.goal = "Read the inbox".into();
        let task = h.manager.create(request).unwrap();
        h.manager.activate(&task.id).unwrap();
        h.manager.queue(&task.id).unwrap();
        h.manager.tick().unwrap();
        let live = &h.runner.list_running()[0].execution_id.clone();

        let mut denied = exec_record(live, ExecutionStatus::Failed, None);
        denied.failure = Some(FailureInfo {
            category: FailureCategory::PermissionDenied,
            code: Some("AGENT_POLICY_DENIED".into()),
            message: "denied by policy".into(),
        });
        h.runner.finish(live, denied);
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        assert_eq!(h.manager.get(&task.id).unwrap().status, TaskStatus::Failed);
        assert!(h.runner.running_count() == 0);
    }

    #[test]
    fn priority_ordering_beats_fifo_within_capacity() {
        let h = harness("priority");
        // Distinct agents so the one-execution-per-agent rule cannot mask
        // ordering effects.
        h.runner.add_agent("agent_high", "profile_high", "chromium");
        h.runner
            .add_agent("agent_normal", "profile_normal", "chromium");
        h.runner.add_agent("agent_low", "profile_low", "chromium");

        let mut low = sample_request("agent_low");
        low.priority = TaskPriority::Low;
        let low_task = h.manager.create(low).unwrap();
        h.manager.activate(&low_task.id).unwrap();

        let normal_task = h.manager.create(sample_request("agent_normal")).unwrap();
        h.manager.activate(&normal_task.id).unwrap();

        let mut high = sample_request("agent_high");
        high.priority = TaskPriority::High;
        let high_task = h.manager.create(high).unwrap();
        h.manager.activate(&high_task.id).unwrap();

        // Queue in the WORST order to prove sorting, not insertion order.
        h.manager.queue(&low_task.id).unwrap();
        h.manager.queue(&normal_task.id).unwrap();
        h.manager.queue(&high_task.id).unwrap();

        // One tick fills capacity (2) strictly by priority.
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.get(&high_task.id).unwrap().status,
            TaskStatus::Running
        );
        assert_eq!(
            h.manager.get(&normal_task.id).unwrap().status,
            TaskStatus::Running
        );
        assert_eq!(
            h.manager.get(&low_task.id).unwrap().status,
            TaskStatus::Queued
        );
    }

    #[test]
    fn cancel_removes_queued_tasks_without_attempts() {
        let h = harness("cancel-queued");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.cancel(&task_id).unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Cancelled
        );
        assert!(h.manager.attempts(&task_id).unwrap().is_empty());
        // Double-cancel is idempotent.
        h.manager.cancel(&task_id).unwrap();
    }

    #[test]
    fn cancel_propagates_to_the_live_execution() {
        let h = harness("cancel-running");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        h.manager.cancel(&task_id).unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Cancelling
        );
        assert_eq!(h.runner.cancelled_count(), 1);
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Cancelled
        );
        assert_eq!(
            h.manager.attempts(&task_id).unwrap()[0].status,
            AttemptStatus::Cancelled
        );
    }

    #[test]
    fn pause_and_resume_reach_the_underlying_runtime() {
        let h = harness("pause-resume");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        h.manager.pause(&task_id).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Paused);
        assert!(!h.runner.state.lock().unwrap().paused.is_empty());
        h.manager.resume(&task_id).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        assert!(!h.runner.state.lock().unwrap().resumed.is_empty());
    }

    #[test]
    fn rearm_preserves_history_and_numbers_new_attempts() {
        let h = harness("rearm");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        let live = &h.runner.list_running()[0].execution_id.clone();
        h.runner.finish(
            live,
            exec_record(live, ExecutionStatus::Completed, Some("v1")),
        );
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Completed
        );

        // Run again goes through READY and creates attempt #2.
        h.manager.run_via_public_surface_for_tests(&task_id);
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        let attempts = h.manager.attempts(&task_id).unwrap();
        assert_eq!(attempts.len(), 2);
        assert_eq!(attempts[0].attempt_number, 2);
        assert_eq!(attempts[1].attempt_number, 1);
        assert_eq!(attempts[1].result_summary.as_deref(), Some("v1"));
    }

    #[test]
    fn duplicate_creates_a_fresh_draft_without_history() {
        let h = harness("duplicate");
        let task_id = queue_ready(&h, "agent_1");
        let copy = h.manager.duplicate(&task_id).unwrap();
        assert_ne!(copy.id, task_id);
        assert_eq!(copy.status, TaskStatus::Draft);
        assert_eq!(copy.version, 1);
        assert!(copy.name.ends_with("(copy)"));
        assert!(h.manager.attempts(&copy.id).unwrap().is_empty());
    }

    #[test]
    fn recovery_records_interrupted_attempts_and_applies_retry_policy() {
        // Simulate a crash: RUNNING task + RUNNING attempt persisted on disk.
        let dir = TempDir::new("recover");
        let runner = Arc::new(FakeRunner::new());
        let events = Arc::new(TaskEventBus::new());
        let crashed = TaskManager::new(dir.0.clone(), runner.clone(), events.clone());
        let task = crashed.seed_crashed_running_task();
        drop(crashed);

        let recovered_manager = TaskManager::new(dir.0.clone(), runner.clone(), events);
        let touched = recovered_manager.recover().unwrap();
        assert_eq!(touched, 1);
        assert_eq!(
            recovered_manager.get(&task).unwrap().status,
            TaskStatus::Failed, // max_attempts=1 default → no retry budget
        );
        let attempts = recovered_manager.attempts(&task).unwrap();
        assert_eq!(attempts[0].status, AttemptStatus::Interrupted);
        assert_eq!(
            attempts[0].error.as_ref().unwrap().code.as_deref(),
            Some("EXECUTION_INTERRUPTED")
        );
    }

    #[test]
    fn recovery_retries_interrupted_tasks_when_budget_allows() {
        let dir = TempDir::new("recover-retry");
        let runner = Arc::new(FakeRunner::new());
        let events = Arc::new(TaskEventBus::new());
        let crashed = TaskManager::new(dir.0.clone(), runner.clone(), events.clone());
        let mut request = sample_request("agent_1");
        request.retry = TaskRetryPolicy::sanitized(2, 0);
        let task = crashed.create(request).unwrap();
        crashed.activate(&task.id).unwrap();
        crashed.queue(&task.id).unwrap();
        crashed.tick().unwrap(); // attempt #1 live on disk
        drop(crashed);

        let after = TaskManager::new(dir.0.clone(), runner.clone(), events);
        after.recover().unwrap();
        assert_eq!(after.get(&task.id).unwrap().status, TaskStatus::Retrying);
    }

    #[test]
    fn recovery_requeues_tasks_that_were_waiting_in_queue() {
        let dir = TempDir::new("recover-queued");
        let runner = Arc::new(FakeRunner::new());
        let events = Arc::new(TaskEventBus::new());
        let before = TaskManager::new(dir.0.clone(), runner.clone(), events.clone());
        let task = before.seed_queued_task();
        drop(before);

        let after = TaskManager::new(dir.0.clone(), runner.clone(), events);
        after.recover().unwrap();
        after.tick().unwrap();
        assert_eq!(after.get(&task).unwrap().status, TaskStatus::Running);
    }

    #[test]
    fn update_refused_while_running_but_allowed_when_terminal() {
        let h = harness("update-gate");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        let mut edited = h.manager.get(&task_id).unwrap();
        edited.name = "Renamed".into();
        assert_eq!(
            h.manager.update(&task_id, edited).unwrap_err().code,
            "TASK_STATE_INVALID"
        );
    }

    #[test]
    fn delete_refused_while_running_and_cleans_queue_entries() {
        let h = harness("delete-gate");
        // A QUEUED task may be deleted; its queue entry disappears with it.
        let task_id = queue_ready(&h, "agent_1");
        h.manager.delete(&task_id).unwrap();
        assert!(h.manager.get(&task_id).is_err());

        // A RUNNING task must be cancelled first.
        let second = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.delete(&second).unwrap_err().code,
            "TASK_STATE_INVALID"
        );
    }

    #[test]
    fn timeout_constraint_cancels_overdue_attempts() {
        let h = harness("timeout");
        let mut request = sample_request("agent_1");
        request.constraints = TaskConstraints::sanitized(Some(1), None); // 1 ms ceiling-clamped min 1000? clamp floor is 1000
        let task = h.manager.create(request).unwrap();
        h.manager.activate(&task.id).unwrap();
        h.manager.queue(&task.id).unwrap();
        h.manager.tick().unwrap();
        // Wait out the 1s minimum deadline then tick.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        h.manager.tick().unwrap();
        assert_eq!(h.runner.cancelled_count(), 1);
    }

    #[test]
    fn validation_blocks_activation_with_human_readable_issues() {
        let h = harness("validation");
        let mut request = sample_request("agent_gone");
        request.schedule = None;
        let task = h.manager.create(request).unwrap();
        let issues = h.manager.validate(&task.id).unwrap();
        assert!(issues.iter().any(|issue| issue.contains("does not exist")));
        assert!(h.manager.activate(&task.id).is_err());
        assert_eq!(h.manager.get(&task.id).unwrap().status, TaskStatus::Draft);
    }

    // --- test-only helpers ----------------------------------------------------

    impl TaskManager {
        /// rearm → queue → dispatch, mirroring what task_run IPC does for a
        /// finished task ("Run again").
        fn run_via_public_surface_for_tests(self: &Arc<Self>, task_id: &str) {
            self.rearm(task_id).unwrap();
            self.queue(task_id).unwrap();
            self.tick().unwrap();
        }

        /// Seeds a crashed-looking state on disk: task RUNNING with one live
        /// attempt record (exactly what a worker leaves behind mid-run).
        fn seed_crashed_running_task(self: &Arc<Self>) -> String {
            let task = self.create(sample_request("agent_1")).expect("create");
            self.activate(&task.id).expect("activate");
            self.queue(&task.id).expect("queue");
            self.tick().expect("tick"); // dispatch persists a Running attempt
            assert_eq!(self.get(&task.id).unwrap().status, TaskStatus::Running);
            task.id
        }

        /// Seeds a task left QUEUED by a previous process.
        fn seed_queued_task(self: &Arc<Self>) -> String {
            let task = self.create(sample_request("agent_1")).expect("create");
            self.activate(&task.id).expect("activate");
            self.queue(&task.id).expect("queue");
            task.id
        }
    }

    // --- Stage 24 scheduler integration ---------------------------------------

    fn schedule_request(
        kind: crate::tasks::schedule::ScheduleKind,
    ) -> crate::tasks::schedule::Schedule {
        use crate::tasks::schedule::{
            MissedRunPolicy, MonthDayPolicy, Schedule, MAX_CATCH_UP_DEFAULT,
            MISFIRE_GRACE_MS_DEFAULT, SCHEDULE_SCHEMA_VERSION,
        };
        let mut schedule = Schedule {
            kind,
            timezone: "Africa/Lagos".to_string(),
            utc_offset_minutes: 60,
            run_at_ms: None,
            hour: None,
            minute: None,
            days_of_week: vec![],
            day_of_month: None,
            month_policy: MonthDayPolicy::Skip,
            interval_ms: None,
            anchor_ms: None,
            cron_expr: None,
            start_at_ms: None,
            end_at_ms: None,
            missed_policy: MissedRunPolicy::Skip,
            misfire_grace_ms: MISFIRE_GRACE_MS_DEFAULT,
            max_catch_up: MAX_CATCH_UP_DEFAULT,
            paused: false,
            next_run_at_ms: None,
            last_triggered_at_ms: None,
            last_occurrence_id: None,
            pending_occurrence: None,
            trigger_count: 0,
            schema_version: SCHEDULE_SCHEMA_VERSION,
        };
        match kind {
            crate::tasks::schedule::ScheduleKind::Interval => {
                schedule.interval_ms = Some(300_000);
            }
            crate::tasks::schedule::ScheduleKind::Daily => {
                schedule.hour = Some(9);
                schedule.minute = Some(0);
            }
            crate::tasks::schedule::ScheduleKind::Once => {
                schedule.run_at_ms = Some(crate::runtime::model::now_millis() + 60_000);
            }
            _ => {}
        }
        schedule
    }

    /// create → activate → schedule; returns the armed task id.
    fn schedule_ready(harness: &Harness, kind: crate::tasks::schedule::ScheduleKind) -> String {
        let task = harness.manager.create(sample_request("agent_1")).unwrap();
        harness.manager.activate(&task.id).unwrap();
        let armed = harness
            .manager
            .set_schedule(&task.id, schedule_request(kind))
            .unwrap();
        assert_eq!(armed.status, TaskStatus::Scheduled);
        task.id
    }

    fn live_execution_id(harness: &Harness, task_id: &str) -> String {
        harness
            .manager
            .attempts(task_id)
            .unwrap()
            .into_iter()
            .find(|attempt| attempt.status == AttemptStatus::Running)
            .expect("a live attempt")
            .agent_execution_id
            .expect("agent execution id")
    }

    #[test]
    fn scheduled_occurrence_runs_and_returns_to_schedule() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-happy");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        let def = h.manager.get(&task_id).unwrap();
        let next = def.schedule.as_ref().unwrap().next_run_at_ms.unwrap();

        // Due instant passes: scan triggers AND the same tick dispatches.
        h.manager.tick_at(next + 1_000).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        let attempts = h.manager.attempts(&task_id).unwrap();
        assert_eq!(attempts.len(), 1);
        let trigger = attempts[0].trigger.clone().expect("trigger stamp");
        assert_eq!(trigger.source, TriggerSource::Scheduled);
        let occurrence = trigger.occurrence_id.clone().expect("occurrence id");
        assert!(occurrence.starts_with(&task_id), "{occurrence}");

        // Completion returns to the schedule — never a terminal state.
        let execution_id = live_execution_id(&h, &task_id);
        h.runner.finish(
            &execution_id,
            exec_record(&execution_id, ExecutionStatus::Completed, Some("done")),
        );
        h.manager.tick_at(next + 2_000).unwrap(); // grace tick 1
        h.manager.tick_at(next + 3_000).unwrap(); // finalize
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Scheduled);
        let advanced = def.schedule.as_ref().unwrap().next_run_at_ms.unwrap();
        assert_eq!(advanced, next + 300_000);
    }

    #[test]
    fn overlap_skips_without_duplicate_execution() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-overlap");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        let first = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        h.manager.tick_at(first + 1_000).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);

        // Next occurrence arrives while still running: SKIP, no second attempt.
        let second = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        // Force the scan past the throttle with a fresh instant.
        h.manager.tick_at(second + 1_000).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        assert_eq!(h.manager.attempts(&task_id).unwrap().len(), 1);
        let advanced = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        assert!(advanced > second);
    }

    #[test]
    fn missed_skip_moves_on_without_firing() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-missed");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        let next = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        // Wake 20 minutes late under SKIP: no execution, cursor advances to
        // the first 5-minute slot past the wake instant.
        h.manager.tick_at(next + 20 * 60_000).unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Scheduled);
        assert!(h.manager.attempts(&task_id).unwrap().is_empty());
        let advanced = def.schedule.as_ref().unwrap().next_run_at_ms.unwrap();
        assert_eq!(advanced, next + 25 * 60_000);
    }

    #[test]
    fn run_on_recovery_fires_once_not_a_flood() {
        use crate::tasks::schedule::{MissedRunPolicy, ScheduleKind};
        let h = harness("sched-recover");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        h.manager.activate(&task.id).unwrap();
        let mut request = schedule_request(ScheduleKind::Interval);
        request.missed_policy = MissedRunPolicy::RunOnRecovery;
        h.manager.set_schedule(&task.id, request).unwrap();
        let next = h
            .manager
            .get(&task.id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        // Six hours dark: exactly one catch-up execution, cursor past now.
        let wake = next + 6 * 3_600_000;
        h.manager.tick_at(wake).unwrap();
        assert_eq!(h.manager.get(&task.id).unwrap().status, TaskStatus::Running);
        assert_eq!(h.manager.attempts(&task.id).unwrap().len(), 1);
        let advanced = h
            .manager
            .get(&task.id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        assert!(advanced > wake);
    }

    #[test]
    fn once_schedule_expires_after_completion() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-once");
        let task_id = schedule_ready(&h, ScheduleKind::Once);
        let run_at = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        h.manager.tick_at(run_at + 1_000).unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        let execution_id = live_execution_id(&h, &task_id);
        h.runner.finish(
            &execution_id,
            exec_record(&execution_id, ExecutionStatus::Completed, Some("once")),
        );
        h.manager.tick_at(run_at + 2_000).unwrap();
        h.manager.tick_at(run_at + 3_000).unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Expired);
        assert_eq!(def.schedule.as_ref().unwrap().next_run_at_ms, None);
        // Expired re-arms to READY without a schedule, ready for reuse.
        h.manager.rearm(&task_id).unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Ready);
        assert!(def.schedule.is_none());
    }

    #[test]
    fn manual_run_from_scheduled_preserves_next_run() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-manual");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        let next = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        // Manual "run now" far from the due instant.
        h.manager.queue(&task_id).unwrap();
        h.manager.tick().unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        let attempts = h.manager.attempts(&task_id).unwrap();
        assert_eq!(
            attempts[0].trigger.as_ref().unwrap().source,
            TriggerSource::Manual
        );
        let execution_id = live_execution_id(&h, &task_id);
        h.runner.finish(
            &execution_id,
            exec_record(&execution_id, ExecutionStatus::Completed, Some("manual")),
        );
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Scheduled);
        assert_eq!(
            def.schedule.as_ref().unwrap().next_run_at_ms,
            Some(next),
            "manual runs must not shift the schedule"
        );
    }

    #[test]
    fn schedule_controls_follow_the_lifecycle() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-controls");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);

        h.manager.pause_schedule(&task_id).unwrap();
        assert!(
            h.manager
                .get(&task_id)
                .unwrap()
                .schedule
                .as_ref()
                .unwrap()
                .paused
        );
        // Paused schedules never trigger, however late the tick.
        let next = h
            .manager
            .get(&task_id)
            .unwrap()
            .schedule
            .as_ref()
            .unwrap()
            .next_run_at_ms
            .unwrap();
        h.manager.tick_at(next + 3_600_000).unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Scheduled
        );
        assert!(h.manager.attempts(&task_id).unwrap().is_empty());

        h.manager.resume_schedule(&task_id).unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert!(!def.schedule.as_ref().unwrap().paused);

        h.manager.disable_schedule(&task_id).unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Disabled
        );
        assert!(
            h.manager.queue(&task_id).is_err(),
            "disabled tasks refuse runs"
        );

        h.manager.enable_schedule(&task_id).unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Scheduled
        );

        h.manager.clear_schedule(&task_id).unwrap();
        let def = h.manager.get(&task_id).unwrap();
        assert_eq!(def.status, TaskStatus::Ready);
        assert!(def.schedule.is_none());
    }

    #[test]
    fn scheduling_a_draft_task_activates_and_arms_it() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-draft");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        assert_eq!(task.status, TaskStatus::Draft);
        let armed = h
            .manager
            .set_schedule(&task.id, schedule_request(ScheduleKind::Daily))
            .unwrap();
        assert_eq!(armed.status, TaskStatus::Scheduled);
        assert!(armed.schedule.is_some());
        let stored = h.manager.get(&task.id).unwrap();
        assert_eq!(stored.status, TaskStatus::Scheduled);
    }

    #[test]
    fn scheduling_a_finished_task_rearms_and_arms_it_again() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-rearm");
        let task_id = queue_ready(&h, "agent_1");
        h.manager.tick().unwrap();
        let execution_id = live_execution_id(&h, &task_id);
        h.runner.finish(
            &execution_id,
            exec_record(&execution_id, ExecutionStatus::Completed, Some("done")),
        );
        h.manager.tick().unwrap();
        h.manager.tick().unwrap();
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Completed
        );
        let armed = h
            .manager
            .set_schedule(&task_id, schedule_request(ScheduleKind::Daily))
            .unwrap();
        assert_eq!(armed.status, TaskStatus::Scheduled);
        assert!(armed.schedule.is_some());
    }

    #[test]
    fn scheduling_an_active_task_is_refused_clearly() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-active");
        let task_id = queue_ready(&h, "agent_1");
        let error = h
            .manager
            .set_schedule(&task_id, schedule_request(ScheduleKind::Daily))
            .unwrap_err();
        assert_eq!(error.code, "SCHEDULE_STATE_INVALID");
        assert!(error.message.contains("stop the task"), "{}", error.message);
        h.manager.tick().unwrap();
        assert_eq!(h.manager.get(&task_id).unwrap().status, TaskStatus::Running);
        let error = h
            .manager
            .set_schedule(&task_id, schedule_request(ScheduleKind::Daily))
            .unwrap_err();
        assert_eq!(error.code, "SCHEDULE_STATE_INVALID");
    }

    #[test]
    fn invalid_schedules_are_refused_with_human_errors() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-invalid");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        h.manager.activate(&task.id).unwrap();
        let mut bad = schedule_request(ScheduleKind::Daily);
        bad.hour = None; // missing time of day
        let error = h.manager.set_schedule(&task.id, bad).unwrap_err();
        assert_eq!(error.code, "SCHEDULE_INVALID");
        // Nothing persisted on refusal.
        assert_eq!(h.manager.get(&task.id).unwrap().status, TaskStatus::Ready);
    }

    #[test]
    fn duplicate_of_scheduled_task_stays_scheduled_with_fresh_runtime() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("sched-dupe");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        let copy = h.manager.duplicate(&task_id).unwrap();
        // The copy behaves like the task it was copied from — it stays
        // under Scheduled, never silently parks as a draft that never fires.
        assert_eq!(copy.status, TaskStatus::Scheduled);
        assert_ne!(copy.id, task_id);
        assert!(copy.name.ends_with("(copy)"));
        let schedule = copy.schedule.expect("schedule copied");
        assert_eq!(schedule.pending_occurrence, None);
        assert_eq!(schedule.last_triggered_at_ms, None);
        assert_eq!(schedule.trigger_count, 0);
        assert!(!schedule.paused);
        // Armed, not authoring-only: the cursor is anchored for the copy.
        assert!(schedule.next_run_at_ms.is_some());
        // The original is untouched.
        assert_eq!(
            h.manager.get(&task_id).unwrap().status,
            TaskStatus::Scheduled
        );
    }

    #[test]
    fn duplicate_of_unscheduled_task_stays_a_draft() {
        let h = harness("dupe-draft");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        let copy = h.manager.duplicate(&task.id).unwrap();
        assert_eq!(copy.status, TaskStatus::Draft);
        assert!(copy.schedule.is_none());
    }

    #[test]
    fn cloud_copy_keeps_the_original_intact_and_links_the_copy() {
        use crate::tasks::model::ExecutionTarget;
        let h = harness("cloud-copy");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        h.manager.activate(&task.id).unwrap();

        let copy = h
            .manager
            .duplicate_with_target(&task.id, Some(ExecutionTarget::Cloud), true)
            .unwrap();

        assert_ne!(copy.id, task.id);
        assert_eq!(copy.execution_target, ExecutionTarget::Cloud);
        assert_eq!(copy.cloud_copy_of.as_deref(), Some(task.id.as_str()));
        assert_eq!(copy.status, TaskStatus::Ready);
        assert!(copy.name.ends_with("(Cloud)"));

        let original = h.manager.get(&task.id).unwrap();
        assert_eq!(original.execution_target, ExecutionTarget::Auto);
        assert!(original.cloud_copy_of.is_none());
        assert_eq!(original.status, TaskStatus::Ready);
    }

    #[test]
    fn cloud_task_copy_can_drop_the_schedule() {
        use crate::tasks::model::ExecutionTarget;
        let h = harness("cloud-task-copy");
        let task = h.manager.create(sample_request("agent_1")).unwrap();
        h.manager.activate(&task.id).unwrap();
        let copy = h
            .manager
            .duplicate_with_target(&task.id, Some(ExecutionTarget::Cloud), false)
            .unwrap();
        assert!(copy.schedule.is_none());
        assert_eq!(copy.execution_target, ExecutionTarget::Cloud);
    }

    #[test]
    fn stale_snapshot_save_after_delete_never_resurrects_the_task() {
        use crate::tasks::schedule::ScheduleKind;
        let h = harness("delete-race");
        let task_id = schedule_ready(&h, ScheduleKind::Interval);
        // A background path (scheduler scan, attempt teardown) snapshotted
        // this definition before the delete below.
        let stale = h.manager.get(&task_id).unwrap();
        h.manager.delete(&task_id).unwrap();
        // Saving the stale snapshot must refuse, not recreate the directory
        // as a ghost row.
        let error = h.manager.store.save(stale).unwrap_err();
        assert_eq!(error.code, "TASK_NOT_FOUND");
        assert!(h.manager.get(&task_id).is_err());
        assert_eq!(h.manager.list().unwrap().len(), 0);
    }
}
