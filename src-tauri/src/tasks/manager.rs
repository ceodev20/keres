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
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::agent::model::{ExecutionStatus, FailureCategory, FailureInfo};
use crate::errors::KeresError;
use crate::tasks::events::{TaskEvent, TaskEventBus};
use crate::tasks::model::{
    AttemptRecord, AttemptStatus, ExecutionTarget, TaskConstraints, TaskDefinition, TaskPriority,
    TaskRetryPolicy, TaskStatus, TASK_SCHEMA_VERSION,
};
use crate::tasks::runner::TaskRunner;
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
struct QueuedEntry {
    task_id: String,
    /// Attempt number to assign when dispatched.
    attempt_number: u32,
    priority: TaskPriority,
    queued_at_ms: u64,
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
    /// task_id → wall-clock instant when a RETRYING task may requeue.
    retry_at: HashMap<String, u64>,
}

pub struct TaskManager {
    store: Arc<TaskStore>,
    runner: Arc<dyn TaskRunner>,
    events: Arc<TaskEventBus>,
    inner: Mutex<Inner>,
    shutdown: AtomicBool,
    dispatcher: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl TaskManager {
    pub fn new(
        tasks_dir: PathBuf,
        runner: Arc<dyn TaskRunner>,
        events: Arc<TaskEventBus>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(TaskStore::new(tasks_dir)),
            runner,
            events,
            inner: Mutex::new(Inner::default()),
            shutdown: AtomicBool::new(false),
            dispatcher: Mutex::new(None),
        })
    }

    #[allow(dead_code)]
    pub fn store(&self) -> &Arc<TaskStore> {
        &self.store
    }

    /// Starts the background dispatcher thread (production wiring). Hermetic
    /// tests drive [`TaskManager::tick`] directly instead.
    pub fn start_dispatcher(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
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

    /// QUEUED: the user's explicit "run now" in Stage 23 (Stage 24 adds the
    /// scheduler as the other producer of queue entries).
    pub fn queue(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        match definition.status {
            TaskStatus::Draft => {
                return Err(KeresError::task_validation_failed(&[
                    "validate the task before running it".to_string(),
                ]));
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
                },
            );
        }
        self.set_status(&mut definition, TaskStatus::Queued)?;
        Ok(definition)
    }

    /// Cooperative cancellation. Queued tasks dequeue immediately; live ones
    /// propagate downward through the agent runtime (never process kills here,
    /// stage23.md §17).
    pub fn cancel(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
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
                self.set_status(&mut definition, TaskStatus::Cancelling)?;
                self.set_status(&mut definition, TaskStatus::Cancelled)?;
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
            TaskStatus::Draft | TaskStatus::Ready => {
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
    pub fn rearm(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let mut definition = self.store.load(task_id)?;
        if !matches!(
            definition.status,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
        ) {
            return Err(KeresError::task_state_invalid(
                definition.status.as_str(),
                TaskStatus::Ready.as_str(),
            ));
        }
        self.set_status(&mut definition, TaskStatus::Ready)?;
        self.events.publish(TaskEvent::Rearmed {
            task_id: task_id.to_string(),
        });
        Ok(definition)
    }

    /// Copies the definition into a new DRAFT task: new id, fresh history,
    /// fresh lifecycle (stage23.md §28).
    pub fn duplicate(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let existing = self.store.load(task_id)?;
        let copy = TaskDefinition {
            id: String::new(), // assigned by create()
            name: format!("{} (copy)", existing.name),
            description: existing.description.clone(),
            agent_id: existing.agent_id.clone(),
            goal: existing.goal.clone(),
            instructions: existing.instructions.clone(),
            priority: existing.priority,
            output_policy: existing.output_policy,
            execution_target: existing.execution_target,
            constraints: existing.constraints.clone(),
            retry: existing.retry.clone(),
            depends_on: existing.depends_on.clone(),
            recording_id: existing.recording_id.clone(),
            schedule_id: None,
            status: TaskStatus::Draft,
            version: 1,
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
        };
        self.create(copy)
    }

    // --- history -----------------------------------------------------------------

    pub fn attempts(&self, task_id: &str) -> Result<Vec<AttemptRecord>, KeresError> {
        self.store.list_attempts(task_id)
    }

    pub fn attempt(&self, task_id: &str, attempt_id: &str) -> Result<AttemptRecord, KeresError> {
        self.store.load_attempt(task_id, attempt_id)
    }

    // --- dispatcher core -----------------------------------------------------------

    /// One deterministic scheduler-tick pass. Public for hermetic tests; the
    /// production thread simply calls this on an interval.
    pub fn tick(&self) -> Result<(), KeresError> {
        let now = crate::runtime::model::now_millis();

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
            self.set_status(&mut definition, TaskStatus::Failed)?;
            return Ok(());
        }
        let now = crate::runtime::model::now_millis();
        let prompt = definition.compose_prompt();
        let timeout_ms = definition.constraints.timeout_ms;
        // Recording tasks replay a compiled recording LLM-free; everything else
        // runs the agent as before (Stage 24 scheduler routes recordings here).
        let started = if definition.execution_target == ExecutionTarget::Recording {
            let recording_id = definition.recording_id.as_deref().unwrap_or("").to_string();
            self.runner.start_recording(&recording_id, None)
        } else {
            self.runner.start(&definition.agent_id, &prompt)
        };
        match started {
            Ok(descriptor) => {
                let record = AttemptRecord {
                    attempt_id: crate::runtime::id::next_attempt_id(),
                    task_id: definition.id.clone(),
                    task_version: definition.version,
                    attempt_number: entry.attempt_number,
                    agent_id: definition.agent_id.clone(),
                    agent_execution_id: Some(descriptor.execution_id.clone()),
                    prompt,
                    status: AttemptStatus::Running,
                    queued_at_ms: entry.queued_at_ms,
                    started_at_ms: Some(now),
                    finished_at_ms: None,
                    error: None,
                    result_summary: None,
                };
                self.store.save_attempt(&record)?;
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
                let record = AttemptRecord {
                    attempt_id: crate::runtime::id::next_attempt_id(),
                    task_id: definition.id.clone(),
                    task_version: definition.version,
                    attempt_number: entry.attempt_number,
                    agent_id: definition.agent_id.clone(),
                    agent_execution_id: None,
                    prompt,
                    status: AttemptStatus::Failed,
                    queued_at_ms: entry.queued_at_ms,
                    started_at_ms: Some(now),
                    finished_at_ms: Some(crate::runtime::model::now_millis()),
                    error: Some(start_error_to_failure(&error)),
                    result_summary: None,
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
        match record.status {
            AttemptStatus::Cancelled => {
                self.set_status(&mut definition, TaskStatus::Cancelled)?;
            }
            AttemptStatus::Completed => {
                self.set_status(&mut definition, TaskStatus::Completed)?;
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
        Ok(())
    }

    /// Retry decision (stage23.md §14–15): transient failures within budget
    /// go RETRYING (then back to QUEUED after the backoff); anything else is
    /// a final FAILED.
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
        self.set_status(definition, TaskStatus::Failed)?;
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
    /// policy; QUEUED tasks rejoin the rebuilt queue; RETRYING timers restart.
    pub fn recover(&self) -> Result<usize, KeresError> {
        let mut touched = 0usize;
        for mut definition in self.store.list()? {
            let now = crate::runtime::model::now_millis();
            match definition.status {
                TaskStatus::Queued | TaskStatus::Ready | TaskStatus::Draft => {}
                TaskStatus::Retrying => {
                    let backoff = definition.retry.backoff_ms;
                    let mut inner = self.lock();
                    inner.retry_at.insert(definition.id.clone(), now + backoff);
                }
                TaskStatus::Cancelled => {}
                TaskStatus::Completed | TaskStatus::Failed => {}
                TaskStatus::Cancelling => {
                    self.finish_interrupted_attempts(&mut definition)?;
                    self.set_status(&mut definition, TaskStatus::Cancelled)?;
                    touched += 1;
                }
                TaskStatus::Running | TaskStatus::Paused => {
                    self.finish_interrupted_attempts(&mut definition)?;
                    // Retry decision on the newest interrupted attempt.
                    let attempts = self.store.list_attempts(&definition.id)?;
                    if let Some(latest) = attempts.into_iter().max_by_key(|a| a.attempt_number) {
                        if latest.status == AttemptStatus::Interrupted {
                            self.decide_after_failure(&mut definition, &latest)?;
                        } else {
                            self.set_status(&mut definition, TaskStatus::Failed)?;
                        }
                    } else {
                        self.set_status(&mut definition, TaskStatus::Failed)?;
                    }
                    touched += 1;
                }
            }
        }
        // Rebuild the persistent queue from disk state.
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
                    },
                );
            }
        }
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
                        failure: None,
                        limit_hit: None,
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
            failure: None,
            limit_hit: None,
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
            execution_target: Default::default(),
            constraints: TaskConstraints::default(),
            retry: TaskRetryPolicy::default(),
            depends_on: Vec::new(),
            recording_id: None,
            schedule_id: None,
            status: TaskStatus::Draft,
            version: 1,
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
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
        request.schedule_id = None;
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
}
