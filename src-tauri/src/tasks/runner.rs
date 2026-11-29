//! Dispatch seam between the task system and the agent runtime (Stage 23).
//!
//! The task system NEVER executes browser work itself — it composes the
//! prompt, starts an agent execution through this trait, and observes the
//! outcome through the same records the desktop UI reads (stage23.md §2:
//! "the Task System describes and manages the work"). The production
//! implementation wraps [`crate::agent::AgentService`]; hermetic tests inject
//! fakes.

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

/// Production dispatch seam for all execution modes: model executions run
/// through the wrapped [`AgentServiceRunner`]; compiled agent recordings
/// replay through the agent runtime's `playback` entry; human (recorder)
/// recordings replay through the human playback loop on the task agent's
/// profile. The task manager stays single-runner — one seam, three modes.
/// Human replays run synchronously on the dispatcher worker and land in
/// `finished` so `load_record` finalizes them through the normal poll path.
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
    workflows: std::sync::Arc<crate::workflows::WorkflowStore>,
    finished: std::sync::Mutex<std::collections::HashMap<String, ExecutionRecord>>,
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
        workflows: std::sync::Arc<crate::workflows::WorkflowStore>,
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
            workflows,
            finished: std::sync::Mutex::new(std::collections::HashMap::new()),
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
        let workflow = self.workflows.load(workflow_id)?;
        self.run_human_recording(
            self.workflow_as_recording(workflow),
            profile_override,
            agent_id,
        )
    }

    /// Replays a human (recorder) recording synchronously: launches the
    /// profile when needed, takes a session + page, runs the same playback
    /// loop manual replays use, and stores the finished record for
    /// `load_record`. Returns the descriptor the dispatcher tracks.
    fn start_human_recording(
        &self,
        recording_id: &str,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        let recording = self.human.load(recording_id)?;
        self.run_human_recording(recording, profile_override, agent_id)
    }

    fn run_human_recording(
        &self,
        recording: crate::human::recording::HumanRecording,
        profile_override: Option<&str>,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        if recording.steps.is_empty() {
            return Err(KeresError::task_validation_failed(&[
                "the recording has no steps and cannot be replayed".to_string(),
            ]));
        }
        let needs_browser =
            crate::human::recording::recording_requires_live_page(&recording, &|id| {
                self.human.load(id).ok()
            });
        if !needs_browser {
            log::info!("scheduled replay: no live page needed - running locally");
            return self.finish_local_human_recording(recording, agent_id);
        }
        // Profile: explicit override first, then the recording's own, then
        // the task agent's. A recording saved without a profile still runs
        // on the agent's profile instead of failing.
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
                "the scheduled replay needs a profile — open the recording and replay it once with a profile first".to_string(),
            ]));
        };
        let profile = self.profiles.get(&profile_id)?;
        // Remember whether THIS run launched the browser: only then does it
        // get to close it afterwards. A profile the user already had open is
        // left exactly as found (minus our own replay tabs).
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
        // Every scheduled replay gets a FRESH session owned by this run —
        // never a reused one. Reusing an existing session could hijack the
        // user's live tabs (replay would type/navigate in them), and a
        // Task-owned session defaults to observe-only permissions, which
        // cannot replay anything past variable/condition steps (no page
        // creation, no navigation, no input). The override below is a
        // user-authorized policy, not a silent escalation: the user picked
        // this recording, this profile, and this schedule, and the steps are
        // their own recorded actions — exactly what a manual "replay now"
        // press runs with full user permissions (AGENTS.md §19/§51; same
        // precedent as the MCP access-preset override).
        let started_ms = crate::runtime::model::now_millis();
        let execution_id = format!("hrexec_{started_ms}");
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
        log::info!(
            "scheduled replay: recording {} on session {} page {page_id}",
            recording.recording_id,
            session.session_id
        );
        // Step-by-step history for this run (the same lines a manual replay
        // streams live). Structural events only — AI call/answer payloads
        // stay out because they can carry prompts, answers, and page
        // snippets, which must never land in persisted history (§22).
        // Capped so a chatty run cannot grow the task store unboundedly.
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
            cancel: Default::default(),
            progress: Some(progress),
            // Scheduled runs are unattended, but the browser is visible: a
            // short window covers the "user happens to be at the machine"
            // case, then the run fails honestly instead of stalling the
            // dispatcher.
            human_wait_secs: 120,
        };
        let outcome = crate::human::playback::playback_recording_with_ai(
            &recording,
            &self.automation,
            &self.sessions,
            &session.session_id,
            &page_id,
            Some(self.service.providers()),
            &std::collections::HashMap::new(),
            Some(std::sync::Arc::clone(&self.composio)),
            Some(self.storage.clone()),
            &options,
        );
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
        let failed = outcome.error.is_some();
        let summary = match (&outcome.error, outcome.failed_step) {
            (Some(message), Some(seq)) => {
                format!("replay stopped at step {seq}: {message}")
            }
            (Some(message), None) => message.clone(),
            (None, _) => format!(
                "replay completed {}/{} steps",
                outcome.completed,
                recording.steps.len()
            ),
        };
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
            status: if failed {
                crate::agent::model::ExecutionStatus::Failed
            } else {
                crate::agent::model::ExecutionStatus::Completed
            },
            started_at_ms: started_ms,
            finished_at_ms: crate::runtime::model::now_millis(),
            steps: Vec::new(),
            result_summary: Some(summary),
            run_log,
            failure: outcome
                .error
                .map(|message| crate::agent::model::FailureInfo {
                    category: crate::agent::model::FailureCategory::BrowserError,
                    code: Some("HUMAN_REPLAY_FAILED".to_string()),
                    message,
                }),
            limit_hit: None,
            // Scheduled replays are LLM-free: zero usage, no model, no cost.
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        };
        self.finished
            .lock()
            .expect("finished replay records lock")
            .insert(execution_id.clone(), record);
        // Leave no trace: close every tab this run opened, drop its session,
        // and stop the profile when this run launched it. Everything here is
        // best-effort — cleanup must never flip a finished run into a
        // failure, so errors are logged, never returned.
        let replay_pages: Vec<String> = self
            .sessions
            .list_pages(&session.session_id)
            .map(|pages| pages.into_iter().map(|page| page.page_id).collect())
            .unwrap_or_default();
        for page in replay_pages {
            if let Err(error) = self.sessions.close_page(&session.session_id, &page) {
                log::warn!("scheduled replay: cleanup could not close tab {page}: {error}");
            }
        }
        if let Err(error) = self.sessions.close_session(&session.session_id) {
            log::warn!(
                "scheduled replay: cleanup could not close session {}: {error}",
                session.session_id
            );
        }
        if launched_here {
            match self.profiles.stop(&profile_id) {
                Ok(_) => log::info!(
                    "scheduled replay: stopped profile {profile_id} (this run launched it)"
                ),
                Err(error) => log::warn!(
                    "scheduled replay: cleanup could not stop profile {profile_id}: {error}"
                ),
            }
        }
        Ok(ExecutionDescriptor {
            execution_id,
            agent_id: agent_id.unwrap_or("scheduler").to_string(),
            status: "running".to_string(),
            phase: "replay".to_string(),
        })
    }

    /// Runs a local-only recording (scripts/files/variables/page-blind AI)
    /// without a profile, session, page, or browser window. The result still
    /// lands in the normal finished-record path.
    fn finish_local_human_recording(
        &self,
        recording: crate::human::recording::HumanRecording,
        agent_id: Option<&str>,
    ) -> Result<ExecutionDescriptor, KeresError> {
        let started_ms = crate::runtime::model::now_millis();
        let execution_id = format!("hrexec_{started_ms}");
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
            cancel: Default::default(),
            progress: Some(progress),
            human_wait_secs: 0,
        };
        let outcome = crate::human::playback::playback_recording_with_ai(
            &recording,
            &self.automation,
            &self.sessions,
            "",
            "",
            Some(self.service.providers()),
            &std::collections::HashMap::new(),
            Some(std::sync::Arc::clone(&self.composio)),
            Some(self.storage.clone()),
            &options,
        );
        {
            let mut log = run_log.lock().expect("scheduled run log lock");
            for fix in &outcome.ai_fixes {
                if log.len() >= SCHEDULED_RUN_LOG_CAP {
                    break;
                }
                log.push(format!("AI {} step {}", fix.kind, fix.step_seq));
            }
        }
        let failed = outcome.error.is_some();
        let summary = match (&outcome.error, outcome.failed_step) {
            (Some(message), Some(seq)) => format!("local replay stopped at step {seq}: {message}"),
            (Some(message), None) => message.clone(),
            (None, _) => format!(
                "local replay completed {}/{} steps (no browser)",
                outcome.completed,
                recording.steps.len()
            ),
        };
        let run_log = run_log.lock().expect("scheduled run log lock").clone();
        self.finished
            .lock()
            .expect("finished replay records lock")
            .insert(
                execution_id.clone(),
                ExecutionRecord {
                    execution_id: execution_id.clone(),
                    agent_id: agent_id.unwrap_or("scheduler").to_string(),
                    agent_name: "Scheduled replay".to_string(),
                    goal: recording.name.clone(),
                    status: if failed {
                        crate::agent::model::ExecutionStatus::Failed
                    } else {
                        crate::agent::model::ExecutionStatus::Completed
                    },
                    started_at_ms: started_ms,
                    finished_at_ms: crate::runtime::model::now_millis(),
                    steps: Vec::new(),
                    result_summary: Some(summary),
                    run_log,
                    failure: outcome
                        .error
                        .map(|message| crate::agent::model::FailureInfo {
                            category: crate::agent::model::FailureCategory::BrowserError,
                            code: Some("HUMAN_REPLAY_FAILED".to_string()),
                            message,
                        }),
                    limit_hit: None,
                    usage: crate::agent::model::ModelUsage::default(),
                    model: String::new(),
                    provider: String::new(),
                    cost_micro_usd: None,
                    cost_exact: true,
                },
            );
        Ok(ExecutionDescriptor {
            execution_id,
            agent_id: agent_id.unwrap_or("scheduler").to_string(),
            status: "running".to_string(),
            phase: "replay".to_string(),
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
        // Canonical workflows use `wf_*`. Migrated human recordings keep
        // their `hrec_*` id and become canonical when present. Agent
        // recordings (`rec_*`) stay on the compiled playback path for full
        // fidelity.
        if recording_id.starts_with("wf_") {
            return self.start_workflow(recording_id, profile_override, agent_id);
        }
        if recording_id.starts_with("hrec_") {
            if self.workflows.exists(recording_id) {
                return self.start_workflow(recording_id, profile_override, agent_id);
            }
            return self.start_human_recording(recording_id, profile_override, agent_id);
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

    fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
        // Human replays run synchronously to completion on the dispatcher
        // worker and cannot be interrupted mid-flight: accepting the cancel
        // is honest (the run ends on its own; the record finalizes
        // normally) while erroring would strand the task as Cancelling.
        if execution_id.starts_with("hrexec_") {
            return Ok(());
        }
        self.agent.cancel(execution_id)
    }

    fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
        self.agent.pause(execution_id)
    }

    fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
        self.agent.resume(execution_id)
    }

    fn list_running(&self) -> Vec<ExecutionDescriptor> {
        self.agent.list_running()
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
