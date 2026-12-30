//! Dispatch seam between the task system and the agent runtime (Stage 23).
//!
//! The task system NEVER executes browser work itself — it composes the
//! prompt, starts an agent execution through this trait, and observes the
//! outcome through the same records the desktop UI reads (stage23.md §2:
//! "the Task System describes and manages the work"). The production
//! implementation wraps [`crate::agent::AgentService`]; hermetic tests inject
//! fakes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::agent::model::{AgentSummary, ExecutionRecord};
use crate::agent::recording::RecordingStore;
use crate::agent::runtime::ExecutionDescriptor;
use crate::errors::KeresError;

/// Cap for the per-run step history a scheduled replay persists (workstream:
/// scheduled runs keep the same step lines a manual replay streams live).
const SCHEDULED_RUN_LOG_CAP: usize = 80;

/// Formats one playback progress event as a persisted history line. Returns
/// `None` for events that must never land in stored history: AI call/answer
/// payloads can carry prompts, answers, and page snippets (AGENTS.md §22),
/// while step/run markers are structural metadata. Pure, unit-tested.
fn scheduled_run_log_line(event: &crate::human::playback::PlaybackProgress) -> Option<String> {
    if !matches!(
        event.event.as_str(),
        "started" | "step" | "healing" | "finished" | "cancelled"
    ) {
        return None;
    }
    let line = event.message.trim().to_string();
    if line.is_empty() {
        return None;
    }
    Some(match event.ok {
        Some(true) => format!("✓ {line}"),
        Some(false) => format!("✗ {line}"),
        None => line,
    })
}

fn capture_failure_artifact(
    automation: &crate::automation::manager::AutomationManager,
    storage: &crate::storage::StoragePaths,
    session_id: &str,
    page_id: &str,
    execution_id: &str,
    profile_id: Option<&str>,
    recording: &crate::human::recording::HumanRecording,
    summary: &str,
) {
    use base64::Engine;
    let request = |operation| crate::automation::model::AutomationRequest {
        session_id: session_id.to_string(),
        action_id: None,
        operation,
    };
    let failure_url = automation
        .execute(request(
            crate::automation::model::AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script: "location.href".to_string(),
            },
        ))
        .ok()
        .and_then(|result| result.data)
        .and_then(|data| {
            data.as_str().map(str::to_string).or_else(|| {
                data.get("value")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            })
        })
        .unwrap_or_default();
    let screenshot = automation.execute(request(
        crate::automation::model::AutomationOperation::Screenshot {
            page_id: page_id.to_string(),
            options: crate::automation::model::ScreenshotOptions {
                mode: crate::automation::model::ScreenshotMode::Viewport,
                format: crate::automation::model::ScreenshotFormat::Png,
                quality: None,
                full_page: false,
            },
        },
    ));
    let mut screenshot_path = String::new();
    if let Ok(outcome) = screenshot {
        if let Some(data) = outcome.data {
            if let Ok(shot) =
                serde_json::from_value::<crate::automation::model::ScreenshotData>(data)
            {
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&shot.base64) {
                    let rel = format!("failures/{execution_id}.png");
                    let target = storage.ai_files_dir.join(&rel);
                    if let Some(parent) = target.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if crate::storage::atomic_write(&target, &bytes).is_ok() {
                        screenshot_path = rel;
                    }
                }
            }
        }
    }
    let start_url = recording
        .steps
        .iter()
        .find_map(|step| step.url.clone())
        .unwrap_or_default();
    let context = serde_json::json!({
        "executionId": execution_id,
        "profileId": profile_id.unwrap_or(&recording.profile_id),
        "startUrl": start_url,
        "failureUrl": failure_url,
        "screenshotPath": screenshot_path,
        "summary": summary.chars().take(500).collect::<String>(),
        "errorCode": "HUMAN_REPLAY_FAILED",
        "capturedAtMs": crate::runtime::model::now_millis(),
    });
    let target = storage
        .ai_files_dir
        .join("failures")
        .join(format!("{execution_id}.json"));
    if let Some(parent) = target.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = crate::storage::atomic_write(&target, context.to_string().as_bytes());
}

fn failed_human_replay_record(
    execution_id: &str,
    agent_id: &str,
    recording_name: &str,
    started_ms: u64,
    error: KeresError,
) -> ExecutionRecord {
    let message = error.message.clone();
    let code = if error.code.trim().is_empty() {
        "HUMAN_REPLAY_FAILED".to_string()
    } else {
        error.code.to_string()
    };
    ExecutionRecord {
        execution_id: execution_id.to_string(),
        agent_id: agent_id.to_string(),
        agent_name: "Scheduled replay".to_string(),
        goal: recording_name.to_string(),
        status: crate::agent::model::ExecutionStatus::Failed,
        started_at_ms: started_ms,
        finished_at_ms: crate::runtime::model::now_millis(),
        steps: Vec::new(),
        result_summary: Some(message.clone()),
        run_log: Vec::new(),
        failure: Some(crate::agent::model::FailureInfo {
            category: crate::agent::model::FailureCategory::BrowserError,
            code: Some(code),
            message,
        }),
        limit_hit: None,
        usage: crate::agent::model::ModelUsage::default(),
        model: String::new(),
        provider: String::new(),
        cost_micro_usd: None,
        cost_exact: true,
    }
}

pub trait TaskRunner: Send + Sync {
    /// Starts one agent execution. Returns the live descriptor.
    fn start(&self, agent_id: &str, prompt: &str) -> Result<ExecutionDescriptor, KeresError>;

    /// Starts an LLM-free replay of a compiled task recording. Default
    /// implementation refuses: only recording-aware runners (Stage 24
    /// scheduler path) implement this. `agent_id` names the task's agent so
    /// human-recording replays can borrow its profile when the recording
    /// itself names none.
    fn start_recording(
        &self,
        _recording_id: &str,
        _profile_override: Option<&str>,
        _agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        Err(KeresError::task_validation_failed(&[
            "this runner cannot replay recordings".to_string(),
        ]))
    }

    /// Starts a canonical workflow replay (ADR-074). Default refuses; the
    /// recording-aware runner implements it through the same native loop.
    fn start_workflow(
        &self,
        _workflow_id: &str,
        _profile_override: Option<&str>,
        _agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        Err(KeresError::task_validation_failed(&[
            "this runner cannot replay workflows".to_string(),
        ]))
    }

    fn start_recording_with_vars(
        &self,
        recording_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        _vars: &std::collections::HashMap<String, String>,
        _target: Option<&crate::tasks::model::ReplayTarget>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        self.start_recording(recording_id, profile_override, agent_id)
    }

    /// Resolves the workflow revision for one task attempt. Default keeps
    /// the explicit pin; recording-aware runners apply workflow deployment
    /// pointers for floating tasks.
    fn resolve_workflow_revision(
        &self,
        _workflow_id: &str,
        _task_id: &str,
        explicit: Option<u32>,
    ) -> Result<Option<u32>, KeresError> {
        Ok(explicit)
    }

    fn start_workflow_with_vars(
        &self,
        workflow_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        _vars: &std::collections::HashMap<String, String>,
        _target: Option<&crate::tasks::model::ReplayTarget>,
        _workflow_revision: Option<u32>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        self.start_workflow(workflow_id, profile_override, agent_id)
    }

    /// Cooperative cancellation of a live execution.
    fn cancel(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Pause at the next safe point.
    fn pause(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Resume a paused execution.
    fn resume(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Live descriptors for eligibility checks and completion polling.
    fn list_running(&self) -> Vec<ExecutionDescriptor>;

    /// Loads one FINISHED execution record (records exist only at terminal
    /// states; a crash leaves no record by contract).
    fn load_record(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError>;

    /// Referential info for validation (id/name/profile binding). Errors mean
    /// "does not exist / unreadable" — never partial data.
    fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError>;

    /// The engine family bound to a profile ("chromium" | "gecko" |
    /// "camoufox"), used to check `required_engine`.
    fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError>;
}

/// Production adapter over the Stage 19 service plus the profile manager
/// (engine lookups for `required_engine` checks).
pub struct AgentServiceRunner {
    service: std::sync::Arc<crate::agent::AgentService>,
    profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
}

impl AgentServiceRunner {
    pub fn new(
        service: std::sync::Arc<crate::agent::AgentService>,
        profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
    ) -> Self {
        Self { service, profiles }
    }
}

impl TaskRunner for AgentServiceRunner {
    fn start(&self, agent_id: &str, prompt: &str) -> Result<ExecutionDescriptor, KeresError> {
        self.service.run(agent_id, prompt)
    }

    fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.cancel(execution_id)
    }

    fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.pause(execution_id)
    }

    fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.resume(execution_id)
    }

    fn list_running(&self) -> Vec<ExecutionDescriptor> {
        self.service.list_running()
    }

    fn load_record(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError> {
        self.service.store.load_execution(agent_id, execution_id)
    }

    fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError> {
        self.service
            .store
            .load(agent_id)
            .map(|definition| definition.summary())
    }

    fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError> {
        let descriptor = self.profiles.get(profile_id)?;
        Ok(descriptor.engine.to_string())
    }
}

struct ActiveReplay {
    cancel: Arc<AtomicBool>,
    agent_id: String,
}

/// Production dispatch seam for all execution modes: model executions run
/// through the wrapped [`AgentServiceRunner`]; compiled agent recordings
/// replay through the agent runtime's `playback` entry; human (recorder)
/// recordings replay through the human playback loop on the task agent's
/// profile. The task manager stays single-runner - one seam, three modes.
/// Human replays run on a detached worker so the dispatcher stays responsive
/// and `cancel()` can set the playback cancel flag cooperatively.
pub struct RecordingRunner {
    agent: AgentServiceRunner,
    service: std::sync::Arc<crate::agent::AgentService>,
    profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
    recordings: std::sync::Arc<RecordingStore>,
    human: std::sync::Arc<crate::human::recording::HumanRecordingStore>,
    sessions: std::sync::Arc<crate::session::manager::SessionManager>,
    automation: std::sync::Arc<crate::automation::manager::AutomationManager>,
    storage: crate::storage::StoragePaths,
    composio: std::sync::Arc<crate::integrations::composio::ComposioManager>,
    alerts: Option<std::sync::Arc<dyn crate::tasks::alert::KeresAlertSink>>,
    workflows: std::sync::Arc<crate::workflows::WorkflowStore>,
    promote_stash: std::sync::Arc<
        std::sync::Mutex<
            std::collections::HashMap<String, Vec<crate::human::promote::PromotedCandidate>>,
        >,
    >,
    events: Arc<crate::tasks::events::TaskEventBus>,
    finished: Arc<std::sync::Mutex<std::collections::HashMap<String, ExecutionRecord>>>,
    active: Arc<std::sync::Mutex<std::collections::HashMap<String, ActiveReplay>>>,
}

impl RecordingRunner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        service: std::sync::Arc<crate::agent::AgentService>,
        profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
        recordings: std::sync::Arc<RecordingStore>,
        human: std::sync::Arc<crate::human::recording::HumanRecordingStore>,
        sessions: std::sync::Arc<crate::session::manager::SessionManager>,
        automation: std::sync::Arc<crate::automation::manager::AutomationManager>,
        storage: crate::storage::StoragePaths,
        composio: std::sync::Arc<crate::integrations::composio::ComposioManager>,
        alerts: Option<std::sync::Arc<dyn crate::tasks::alert::KeresAlertSink>>,
        workflows: std::sync::Arc<crate::workflows::WorkflowStore>,
        promote_stash: std::sync::Arc<
            std::sync::Mutex<
                std::collections::HashMap<String, Vec<crate::human::promote::PromotedCandidate>>,
            >,
        >,
        events: Arc<crate::tasks::events::TaskEventBus>,
    ) -> Self {
        Self {
            agent: AgentServiceRunner::new(
                std::sync::Arc::clone(&service),
                std::sync::Arc::clone(&profiles),
            ),
            service,
            profiles,
            recordings,
            human,
            sessions,
            automation,
            storage,
            composio,
            alerts,
            workflows,
            promote_stash,
            events,
            finished: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            active: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        }
    }

    fn clone_for_worker(&self) -> Self {
        Self {
            agent: AgentServiceRunner::new(Arc::clone(&self.service), Arc::clone(&self.profiles)),
            service: Arc::clone(&self.service),
            profiles: Arc::clone(&self.profiles),
            recordings: Arc::clone(&self.recordings),
            human: Arc::clone(&self.human),
            sessions: Arc::clone(&self.sessions),
            automation: Arc::clone(&self.automation),
            storage: self.storage.clone(),
            composio: Arc::clone(&self.composio),
            alerts: self.alerts.clone(),
            workflows: Arc::clone(&self.workflows),
            promote_stash: Arc::clone(&self.promote_stash),
            events: Arc::clone(&self.events),
            finished: Arc::clone(&self.finished),
            active: Arc::clone(&self.active),
        }
    }

    /// Converts a canonical workflow into the transient human-recording shape
    /// the existing playback loop consumes. This is a compatibility bridge;
    /// the canonical definition remains the source of truth.
    fn workflow_as_recording(
        &self,
        mut workflow: crate::workflows::WorkflowDefinition,
    ) -> crate::human::recording::HumanRecording {
        workflow.repair_legacy_save_variable_links();
        crate::human::recording::HumanRecording {
            schema_version: 2,
            recording_id: workflow.workflow_id,
            name: workflow.name,
            profile_id: workflow.default_profile_id.unwrap_or_default(),
            engine: workflow.requirements.engine,
            status: "completed".to_string(),
            created_at_ms: workflow.created_at_ms,
            updated_at_ms: workflow.updated_at_ms,
            duration_ms: 0,
            steps: workflow.steps,
            ai_fix_budget: workflow.settings.ai_fix_budget,
            warnings: workflow.warnings,
        }
    }

    fn start_workflow(
        &self,
        workflow_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        self.start_workflow_with_vars(
            workflow_id,
            profile_override,
            agent_id,
            &std::collections::HashMap::new(),
            None,
            None,
        )
    }

    fn start_workflow_with_vars(
        &self,
        workflow_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        vars: &std::collections::HashMap<String, String>,
        target: Option<&crate::tasks::model::ReplayTarget>,
        workflow_revision: Option<u32>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        let workflow = match workflow_revision {
            Some(revision) => self.workflows.load_revision(workflow_id, revision)?,
            None => self.workflows.load(workflow_id)?,
        };
        let authority = workflow.authority.clone();
        let mut seeded = vars.clone();
        for variable in &workflow.variables {
            if let Some(default) = variable.default.as_deref() {
                seeded
                    .entry(variable.name.clone())
                    .or_insert_with(|| default.to_string());
            }
        }
        self.run_human_recording(
            self.workflow_as_recording(workflow),
            profile_override,
            agent_id,
            &seeded,
            target,
            authority,
        )
    }

    /// Replays a human (recorder) recording synchronously: launches the
    /// profile when needed, takes a session + page, runs the same playback
    /// loop manual replays use, and stores the finished record for
    /// `load_record`. Returns the descriptor the dispatcher tracks.
    #[allow(dead_code)]
    fn start_human_recording(
        &self,
        recording_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        let recording = self.human.load(recording_id)?;
        self.run_human_recording(
            recording,
            profile_override,
            agent_id,
            &std::collections::HashMap::new(),
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_human_recording(
        &self,
        recording: crate::human::recording::HumanRecording,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        seed_vars: &std::collections::HashMap<String, String>,
        target: Option<&crate::tasks::model::ReplayTarget>,
        authority: Option<crate::workflows::authority::WorkflowAuthority>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        if recording.steps.is_empty() {
            return Err(KeresError::task_validation_failed(&[
                "the recording has no steps and cannot be replayed".to_string(),
            ]));
        }
        let started_ms = crate::runtime::model::now_millis();
        let execution_id = format!("hrexec_{started_ms}");
        let agent_label = agent_id.unwrap_or("scheduler").to_string();
        let recording_name = recording.name.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.active
            .lock()
            .map_err(|_| KeresError::internal("active replay registry unavailable"))?
            .insert(
                execution_id.clone(),
                ActiveReplay {
                    cancel: Arc::clone(&cancel),
                    agent_id: agent_label.clone(),
                },
            );
        let worker = self.clone_for_worker();
        let profile_owned = profile_override.map(str::to_string);
        let seed_owned = seed_vars.clone();
        let target_owned = target.cloned();
        let authority_owned = authority.clone();
        let finished = Arc::clone(&self.finished);
        let active = Arc::clone(&self.active);
        let worker_execution_id = execution_id.clone();
        let worker_agent_id = agent_label.clone();
        let worker_cancel = Arc::clone(&cancel);
        let spawn = std::thread::Builder::new()
            .name(format!("human-replay-{execution_id}"))
            .spawn(move || {
                let record = worker
                    .execute_human_recording(
                        worker_execution_id.clone(),
                        started_ms,
                        worker_cancel,
                        recording,
                        profile_owned.as_deref(),
                        Some(worker_agent_id.as_str()),
                        &seed_owned,
                        target_owned.as_ref(),
                        authority_owned,
                    )
                    .unwrap_or_else(|error| {
                        failed_human_replay_record(
                            &worker_execution_id,
                            &worker_agent_id,
                            &recording_name,
                            started_ms,
                            error,
                        )
                    });
                if let Ok(mut finished) = finished.lock() {
                    finished.insert(worker_execution_id.clone(), record);
                }
                if let Ok(mut active) = active.lock() {
                    active.remove(&worker_execution_id);
                }
            });
        if let Err(error) = spawn {
            if let Ok(mut active) = self.active.lock() {
                active.remove(&execution_id);
            }
            return Err(KeresError::internal(format!(
                "could not start replay worker: {error}"
            )));
        }
        Ok(ExecutionDescriptor {
            execution_id,
            agent_id: agent_label,
            status: "running".to_string(),
            phase: "replay".to_string(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_human_recording(
        &self,
        execution_id: String,
        started_ms: u64,
        cancel: Arc<AtomicBool>,
        recording: crate::human::recording::HumanRecording,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        seed_vars: &std::collections::HashMap<String, String>,
        target: Option<&crate::tasks::model::ReplayTarget>,
        authority: Option<crate::workflows::authority::WorkflowAuthority>,
    ) -> Result<ExecutionRecord, KeresError> {
        if let Some(authority) = authority.as_ref() {
            let allow_ai = authority.allow_generative_ai;
            authority
                .check_steps(&recording.steps, allow_ai)
                .map_err(|message| {
                    KeresError::new(
                        "TASK_AUTHORITY_DENIED",
                        crate::errors::ErrorCategory::Security,
                        message,
                    )
                })?;
        }
        let needs_browser =
            crate::human::recording::recording_requires_live_page(&recording, &|id| {
                self.human.load(id).ok()
            });
        if !needs_browser {
            log::info!("scheduled replay: no live page needed - running locally");
            return self.finish_local_human_recording(
                execution_id,
                started_ms,
                cancel,
                recording,
                agent_id,
                seed_vars,
                authority,
            );
        }
        let target_skip_first = target.map(|item| item.skip_first_step).unwrap_or(false);
        let target_close_after = target.map(|item| item.close_after).unwrap_or(false);
        let (session_id, page_id, owns_session, launched_here, stop_profile) = if let Some(target) =
            target
        {
            (
                target.session_id.clone(),
                target.page_id.clone(),
                false,
                false,
                None,
            )
        } else {
            let mut profile_id: Option<String> = profile_override
                .filter(|p| !p.trim().is_empty())
                .map(|p| p.to_string());
            if profile_id.is_none() && !recording.profile_id.trim().is_empty() {
                profile_id = Some(recording.profile_id.clone());
            }
            if profile_id.is_none() {
                if let Some(agent) = agent_id {
                    if let Ok(summary) = self.service.store.load(agent) {
                        if !summary.profile_id.trim().is_empty() {
                            profile_id = Some(summary.profile_id.clone());
                        }
                    }
                }
            }
            let Some(profile_id) = profile_id else {
                return Err(KeresError::task_validation_failed(&[
                        "the scheduled replay needs a profile - open the recording and replay it once with a profile first".to_string(),
                    ]));
            };
            let profile = self.profiles.get(&profile_id)?;
            let launched_here = profile.runtime_id.is_none();
            let runtime_id = match profile.runtime_id.clone() {
                Some(rid) => rid,
                None => {
                    log::info!("scheduled replay: launching profile {profile_id} ...");
                    self.profiles
                        .launch(&profile_id)?
                        .runtime_id
                        .ok_or_else(|| {
                            KeresError::internal("profile failed to launch for scheduled replay")
                        })?
                }
            };
            let session = self.sessions.create_session_with_permissions(
                &runtime_id,
                crate::session::model::SessionOwner::Task {
                    id: execution_id.clone(),
                },
                crate::session::model::SessionPermissions::full(),
            )?;
            let page_id = match self
                .sessions
                .list_pages(&session.session_id)?
                .into_iter()
                .next()
            {
                Some(page) => page.page_id,
                None => self.sessions.create_page(&session.session_id)?.page_id,
            };
            (
                session.session_id,
                page_id,
                true,
                launched_here,
                Some(profile_id),
            )
        };
        log::info!(
            "scheduled replay: recording {} on session {} page {page_id}",
            recording.recording_id,
            session_id
        );
        // Step-by-step history for this run (the same lines a manual replay
        // streams live). Structural events only — AI call/answer payloads
        // stay out because they can carry prompts, answers, and page
        // snippets, which must never land in persisted history (§22).
        // Capped so a chatty run cannot grow the task store unboundedly.
        if let Some(authority) = authority.as_ref() {
            let session_profile = self
                .sessions
                .get_session(&session_id)
                .ok()
                .and_then(|session| session.profile_id);
            if let Some(profile) = session_profile.as_deref().filter(|p| !p.trim().is_empty()) {
                authority.check_profile(profile).map_err(|message| {
                    KeresError::new(
                        "TASK_AUTHORITY_DENIED",
                        crate::errors::ErrorCategory::Security,
                        message,
                    )
                })?;
            }
        }
        let run_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log_sink = std::sync::Arc::clone(&run_log);
        let trace_tasks_dir = self.storage.tasks_dir.clone();
        let trace_execution_id = execution_id.clone();
        let trace_seq = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let trace_seq_sink = std::sync::Arc::clone(&trace_seq);
        let progress_events = Arc::clone(&self.events);
        let progress_execution_id = execution_id.clone();
        let progress: crate::human::playback::PlaybackProgressSink =
            std::sync::Arc::new(move |event: crate::human::playback::PlaybackProgress| {
                let Some(marked) = scheduled_run_log_line(&event) else {
                    return;
                };
                let summary: String = marked.chars().take(240).collect();
                if let Ok(seq) = crate::tasks::trace::append_event(
                    &trace_tasks_dir,
                    &trace_execution_id,
                    &trace_seq_sink,
                    serde_json::json!({
                        "tsMs": crate::runtime::model::now_millis(),
                        "kind": event.event,
                        "stepSeq": event.step_seq,
                        "stepIndex": event.step_index,
                        "stepTotal": event.step_total,
                        "ok": event.ok,
                        "summary": summary,
                    }),
                ) {
                    progress_events.publish(crate::tasks::events::TaskEvent::AttemptProgress {
                        execution_id: progress_execution_id.clone(),
                        seq,
                        kind: event.event.clone(),
                        step_seq: event.step_seq,
                        step_index: event.step_index,
                        step_total: event.step_total,
                        ok: event.ok,
                        summary,
                    });
                }
                let mut log = log_sink.lock().expect("scheduled run log lock");
                if log.len() < SCHEDULED_RUN_LOG_CAP {
                    log.push(marked);
                }
            });
        let options = crate::human::playback::PlaybackRunOptions {
            run_id: execution_id.clone(),
            cancel: Arc::clone(&cancel),
            progress: Some(progress),
            // Scheduled runs are unattended, but the browser is visible: a
            // short window covers the "user happens to be at the machine"
            // case, then the run fails honestly instead of stalling the
            // dispatcher.
            human_wait_secs: 120,
            alert_sink: self.alerts.clone(),
            authority: authority.clone(),
        };
        let mut seeded_vars = seed_vars.clone();
        if target_skip_first {
            seeded_vars.insert("event_preopened".to_string(), "1".to_string());
        }
        let outcome = crate::human::playback::playback_recording_with_ai(
            &recording,
            &self.automation,
            &self.sessions,
            &session_id,
            &page_id,
            Some(self.service.providers()),
            &seeded_vars,
            Some(std::sync::Arc::clone(&self.composio)),
            Some(self.storage.clone()),
            &options,
        );
        if let Ok(mut stash) = self.promote_stash.lock() {
            if outcome.promotables.is_empty() {
                stash.remove(&recording.recording_id);
            } else {
                stash.insert(recording.recording_id.clone(), outcome.promotables.clone());
            }
        }
        // AI interventions as metadata-only lines (kind + step, never the
        // detail payload — same sensitivity rule as above).
        {
            let mut log = run_log.lock().expect("scheduled run log lock");
            for fix in &outcome.ai_fixes {
                if log.len() >= SCHEDULED_RUN_LOG_CAP {
                    break;
                }
                let what = match fix.kind.as_str() {
                    "repaired" => "AI repaired",
                    "skipped" => "Skipped optional",
                    other => other,
                };
                log.push(format!("{what} step {}", fix.step_seq));
            }
        }
        let stopped = outcome.error.as_deref() == Some(crate::human::playback::REPLAY_STOPPED_MSG);
        let failed = outcome.error.is_some() && !stopped;
        let summary = if stopped {
            "Stopped by the user.".to_string()
        } else {
            match (&outcome.error, outcome.failed_step) {
                (Some(message), Some(seq)) => {
                    format!("replay stopped at step {seq}: {message}")
                }
                (Some(message), None) => message.clone(),
                (None, _) => format!(
                    "replay completed {}/{} steps",
                    outcome.completed,
                    recording.steps.len()
                ),
            }
        };
        let _ = crate::tasks::trace::append_event(
            &self.storage.tasks_dir,
            &execution_id,
            &trace_seq,
            serde_json::json!({
                "tsMs": crate::runtime::model::now_millis(),
                "kind": if stopped { "run_cancelled" } else { "run_finished" },
                "status": if stopped { "cancelled" } else if failed { "failed" } else { "completed" },
                "failedStep": outcome.failed_step,
                "errorCode": if failed { Some("HUMAN_REPLAY_FAILED") } else { None },
                "summary": summary.chars().take(240).collect::<String>(),
            }),
        );
        if failed && needs_browser {
            capture_failure_artifact(
                &self.automation,
                &self.storage,
                &session_id,
                &page_id,
                &execution_id,
                stop_profile.as_deref(),
                &recording,
                &summary,
            );
        }
        log::info!(
            "scheduled replay: recording {} finished: {summary}",
            recording.recording_id
        );
        let run_log = run_log.lock().expect("scheduled run log lock").clone();
        let record = ExecutionRecord {
            execution_id: execution_id.clone(),
            agent_id: agent_id.unwrap_or("scheduler").to_string(),
            agent_name: "Scheduled replay".to_string(),
            goal: recording.name.clone(),
            status: if stopped {
                crate::agent::model::ExecutionStatus::Cancelled
            } else if failed {
                crate::agent::model::ExecutionStatus::Failed
            } else {
                crate::agent::model::ExecutionStatus::Completed
            },
            started_at_ms: started_ms,
            finished_at_ms: crate::runtime::model::now_millis(),
            steps: Vec::new(),
            result_summary: Some(summary),
            run_log,
            failure: if stopped {
                None
            } else {
                outcome
                    .error
                    .map(|message| crate::agent::model::FailureInfo {
                        category: crate::agent::model::FailureCategory::BrowserError,
                        code: Some("HUMAN_REPLAY_FAILED".to_string()),
                        message,
                    })
            },
            limit_hit: None,
            // Scheduled replays are LLM-free: zero usage, no model, no cost.
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        };
        // Leave no trace: close every tab this run opened, drop its session,
        // and stop the profile when this run launched it. Everything here is
        // best-effort — cleanup must never flip a finished run into a
        // failure, so errors are logged, never returned.
        if owns_session {
            let replay_pages: Vec<String> = self
                .sessions
                .list_pages(&session_id)
                .map(|pages| pages.into_iter().map(|page| page.page_id).collect())
                .unwrap_or_default();
            for page in replay_pages {
                if let Err(error) = self.sessions.close_page(&session_id, &page) {
                    log::warn!("scheduled replay: cleanup could not close tab {page}: {error}");
                }
            }
            if let Err(error) = self.sessions.close_session(&session_id) {
                log::warn!(
                    "scheduled replay: cleanup could not close session {session_id}: {error}"
                );
            }
        }
        if target_close_after && !owns_session {
            if let Err(error) = self.sessions.close_page(&session_id, &page_id) {
                log::warn!("watched item tab {page_id} could not be closed: {error}");
            }
        }
        if launched_here {
            if let Some(profile_id) = stop_profile.as_deref() {
                match self.profiles.stop(profile_id) {
                    Ok(_) => log::info!(
                        "scheduled replay: stopped profile {profile_id} (this run launched it)"
                    ),
                    Err(error) => log::warn!(
                        "scheduled replay: cleanup could not stop profile {profile_id}: {error}"
                    ),
                }
            }
        }
        Ok(record)
    }

    /// Runs a local-only recording (scripts/files/variables/page-blind AI)
    /// without a profile, session, page, or browser window. The result still
    /// lands in the normal finished-record path.
    #[allow(clippy::too_many_arguments)]
    fn finish_local_human_recording(
        &self,
        execution_id: String,
        started_ms: u64,
        cancel: Arc<AtomicBool>,
        recording: crate::human::recording::HumanRecording,
        agent_id: Option<&str>,
        seed_vars: &std::collections::HashMap<String, String>,
        authority: Option<crate::workflows::authority::WorkflowAuthority>,
    ) -> Result<ExecutionRecord, KeresError> {
        let run_log = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log_sink = std::sync::Arc::clone(&run_log);
        let progress: crate::human::playback::PlaybackProgressSink =
            std::sync::Arc::new(move |event: crate::human::playback::PlaybackProgress| {
                let Some(marked) = scheduled_run_log_line(&event) else {
                    return;
                };
                let mut log = log_sink.lock().expect("scheduled run log lock");
                if log.len() < SCHEDULED_RUN_LOG_CAP {
                    log.push(marked);
                }
            });
        let options = crate::human::playback::PlaybackRunOptions {
            run_id: execution_id.clone(),
            cancel: Arc::clone(&cancel),
            progress: Some(progress),
            human_wait_secs: 0,
            alert_sink: self.alerts.clone(),
            authority,
        };
        let outcome = crate::human::playback::playback_recording_with_ai(
            &recording,
            &self.automation,
            &self.sessions,
            "",
            "",
            Some(self.service.providers()),
            seed_vars,
            Some(std::sync::Arc::clone(&self.composio)),
            Some(self.storage.clone()),
            &options,
        );
        if let Ok(mut stash) = self.promote_stash.lock() {
            if outcome.promotables.is_empty() {
                stash.remove(&recording.recording_id);
            } else {
                stash.insert(recording.recording_id.clone(), outcome.promotables.clone());
            }
        }
        {
            let mut log = run_log.lock().expect("scheduled run log lock");
            for fix in &outcome.ai_fixes {
                if log.len() >= SCHEDULED_RUN_LOG_CAP {
                    break;
                }
                log.push(format!("AI {} step {}", fix.kind, fix.step_seq));
            }
        }
        let stopped = outcome.error.as_deref() == Some(crate::human::playback::REPLAY_STOPPED_MSG);
        let failed = outcome.error.is_some() && !stopped;
        let summary = if stopped {
            "Stopped by the user.".to_string()
        } else {
            match (&outcome.error, outcome.failed_step) {
                (Some(message), Some(seq)) => {
                    format!("local replay stopped at step {seq}: {message}")
                }
                (Some(message), None) => message.clone(),
                (None, _) => format!(
                    "local replay completed {}/{} steps (no browser)",
                    outcome.completed,
                    recording.steps.len()
                ),
            }
        };
        let run_log = run_log.lock().expect("scheduled run log lock").clone();
        Ok(ExecutionRecord {
            execution_id: execution_id.clone(),
            agent_id: agent_id.unwrap_or("scheduler").to_string(),
            agent_name: "Scheduled replay".to_string(),
            goal: recording.name.clone(),
            status: if stopped {
                crate::agent::model::ExecutionStatus::Cancelled
            } else if failed {
                crate::agent::model::ExecutionStatus::Failed
            } else {
                crate::agent::model::ExecutionStatus::Completed
            },
            started_at_ms: started_ms,
            finished_at_ms: crate::runtime::model::now_millis(),
            steps: Vec::new(),
            result_summary: Some(summary),
            run_log,
            failure: if stopped {
                None
            } else {
                outcome
                    .error
                    .map(|message| crate::agent::model::FailureInfo {
                        category: crate::agent::model::FailureCategory::BrowserError,
                        code: Some("HUMAN_REPLAY_FAILED".to_string()),
                        message,
                    })
            },
            limit_hit: None,
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        })
    }
}

impl TaskRunner for RecordingRunner {
    fn start(&self, agent_id: &str, prompt: &str) -> Result<ExecutionDescriptor, KeresError> {
        self.agent.start(agent_id, prompt)
    }

    fn start_recording(
        &self,
        recording_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        self.start_recording_with_vars(
            recording_id,
            profile_override,
            agent_id,
            &std::collections::HashMap::new(),
            None,
        )
    }

    fn start_recording_with_vars(
        &self,
        recording_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        vars: &std::collections::HashMap<String, String>,
        target: Option<&crate::tasks::model::ReplayTarget>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        // Canonical workflows use `wf_*`. Migrated human recordings keep
        // their `hrec_*` id and become canonical when present. Agent
        // recordings (`rec_*`) stay on the compiled playback path for full
        // fidelity.
        if recording_id.starts_with("wf_") {
            return self.start_workflow_with_vars(
                recording_id,
                profile_override,
                agent_id,
                vars,
                target,
                None,
            );
        }
        if recording_id.starts_with("hrec_") {
            if self.workflows.exists(recording_id) {
                return self.start_workflow_with_vars(
                    recording_id,
                    profile_override,
                    agent_id,
                    vars,
                    target,
                    None,
                );
            }
            let recording = self.human.load(recording_id)?;
            return self.run_human_recording(
                recording,
                profile_override,
                agent_id,
                vars,
                target,
                None,
            );
        }
        let recording = self.recordings.load(recording_id)?;
        // Early dispatch-time check with the task's own taxonomy; the runtime
        // re-validates before the worker spawns.
        if recording.status != crate::agent::recording::RecordingStatus::Completed {
            return Err(KeresError::task_validation_failed(&[
                "the recording is not completed and cannot be replayed".to_string(),
            ]));
        }
        // A recording whose replay contains unreplayable generated content
        // (the real case: `write_file` carrying model-written summaries) must
        // not fail with REPLAY_INTELLIGENCE_REQUIRED. Hand the run to the
        // task's agent so it produces fresh content; without an agent the
        // playback path still reports the structured reason.
        if self
            .service
            .runtime
            .replay_requires_ai_handoff(&recording)?
        {
            if let Some(agent_id) = agent_id.filter(|id| !id.trim().is_empty()) {
                let prompt = if recording.goal.trim().is_empty() {
                    recording.agent_name.clone()
                } else {
                    recording.goal.clone()
                };
                log::info!(
                    "scheduled replay: {} needs AI judgment; continuing with agent {}",
                    recording_id,
                    agent_id
                );
                return self.agent.start(agent_id, &prompt);
            }
            log::warn!(
                "scheduled replay: {} needs AI judgment but the task has no agent; replay will report it",
                recording_id
            );
        }
        self.agent
            .service
            .runtime
            .playback(recording_id, profile_override)
    }

    fn start_workflow(
        &self,
        workflow_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        RecordingRunner::start_workflow(self, workflow_id, profile_override, agent_id)
    }

    fn resolve_workflow_revision(
        &self,
        workflow_id: &str,
        task_id: &str,
        explicit: Option<u32>,
    ) -> Result<Option<u32>, KeresError> {
        self.workflows
            .resolve_deployment_revision(workflow_id, task_id, explicit)
    }

    fn start_workflow_with_vars(
        &self,
        workflow_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
        vars: &std::collections::HashMap<String, String>,
        target: Option<&crate::tasks::model::ReplayTarget>,
        workflow_revision: Option<u32>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        RecordingRunner::start_workflow_with_vars(
            self,
            workflow_id,
            profile_override,
            agent_id,
            vars,
            target,
            workflow_revision,
        )
    }

    fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
        if execution_id.starts_with("hrexec_") {
            crate::human::playback::set_run_paused(execution_id, false);
            if let Ok(active) = self.active.lock() {
                if let Some(entry) = active.get(execution_id) {
                    entry.cancel.store(true, Ordering::SeqCst);
                }
            }
            return Ok(());
        }
        self.agent.cancel(execution_id)
    }

    fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
        if execution_id.starts_with("hrexec_") {
            crate::human::playback::set_run_paused(execution_id, true);
            return Ok(());
        }
        self.agent.pause(execution_id)
    }

    fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
        if execution_id.starts_with("hrexec_") {
            crate::human::playback::set_run_paused(execution_id, false);
            return Ok(());
        }
        self.agent.resume(execution_id)
    }

    fn list_running(&self) -> Vec<ExecutionDescriptor> {
        let mut running = self.agent.list_running();
        if let Ok(active) = self.active.lock() {
            for (execution_id, entry) in active.iter() {
                running.push(ExecutionDescriptor {
                    execution_id: execution_id.clone(),
                    agent_id: entry.agent_id.clone(),
                    status: "running".to_string(),
                    phase: "replay".to_string(),
                });
            }
        }
        running
    }

    fn load_record(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError> {
        if let Some(record) = self
            .finished
            .lock()
            .expect("finished replay records lock")
            .get(execution_id)
        {
            return Ok(record.clone());
        }
        self.agent.load_record(agent_id, execution_id)
    }

    fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError> {
        self.agent.agent_info(agent_id)
    }

    fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError> {
        self.agent.profile_engine(profile_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::playback::PlaybackProgress;

    fn event(kind: &str, message: &str, ok: Option<bool>) -> PlaybackProgress {
        PlaybackProgress {
            run_id: "hrexec_1".to_string(),
            event: kind.to_string(),
            message: message.to_string(),
            step_seq: None,
            step_index: None,
            step_total: None,
            ok,
        }
    }

    #[test]
    fn run_log_keeps_structural_lines_with_outcome_marks() {
        assert_eq!(
            scheduled_run_log_line(&event("started", "Replaying “x” — 2 steps", None)).as_deref(),
            Some("Replaying “x” — 2 steps")
        );
        assert_eq!(
            scheduled_run_log_line(&event("step", "Step 1/2: Opening https://a.example", None))
                .as_deref(),
            Some("Step 1/2: Opening https://a.example")
        );
        assert_eq!(
            scheduled_run_log_line(&event("finished", "Done — 2 steps completed.", Some(true)))
                .as_deref(),
            Some("✓ Done — 2 steps completed.")
        );
        assert_eq!(
            scheduled_run_log_line(&event("finished", "Stopped at step 2: boom", Some(false)))
                .as_deref(),
            Some("✗ Stopped at step 2: boom")
        );
    }

    #[test]
    fn run_log_drops_ai_payloads_and_blank_lines() {
        // AI call/answer events can carry prompts, answers, and page
        // snippets — never persisted (AGENTS.md §22).
        assert!(
            scheduled_run_log_line(&event("ai_call", "browser_navigate — done.", Some(true)))
                .is_none()
        );
        assert!(scheduled_run_log_line(&event("ai_answer", "Result: s3cr3t", None)).is_none());
        assert!(scheduled_run_log_line(&event("step", "   ", None)).is_none());
        assert!(scheduled_run_log_line(&event("mystery", "hello", None)).is_none());
    }

    #[test]
    fn run_log_keeps_healing_lines() {
        // Self-healing narrates itself in scheduled history too — a
        // recovered run must not look like healing never ran.
        assert_eq!(
            scheduled_run_log_line(&event(
                "healing",
                "Step 10/14: target moved — recovered with the other locator form.",
                Some(true)
            ))
            .as_deref(),
            Some("✓ Step 10/14: target moved — recovered with the other locator form.")
        );
        assert_eq!(
            scheduled_run_log_line(&event(
                "healing",
                "Step 10/14: AI could not find the target — stopping.",
                Some(false)
            ))
            .as_deref(),
            Some("✗ Step 10/14: AI could not find the target — stopping.")
        );
    }
}
