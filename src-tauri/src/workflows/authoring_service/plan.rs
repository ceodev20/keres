//! AI planning jobs and server-side provider/agent route resolution (ADR-100).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::agent::model::{
    AgentDefinition, ExecutionLimits, ObservationLevel, ProviderKind, AGENT_SCHEMA_VERSION,
};
use crate::config::McpAccessPreset;
use crate::errors::{ErrorCategory, KeresError};

use super::support::*;
use super::{AuthoringJob, WorkflowAuthoring};

impl WorkflowAuthoring {
    pub(crate) fn resolve_authoring_agent(
        &self,
        explicit: Option<&str>,
        profile_id: Option<&str>,
        label: &str,
    ) -> Result<String, KeresError> {
        if let Some(id) = explicit.map(str::trim).filter(|id| !id.is_empty()) {
            self.agents.store.load(id)?;
            return Ok(id.to_string());
        }
        let profile = profile_id
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                KeresError::new(
                    "AI_PROVIDER_REQUIRED",
                    ErrorCategory::Agent,
                    "workflow planning needs a profileId or an agentId",
                )
            })?;
        let existing = self.agents.store.list()?;
        if let Some(agent) = existing.iter().find(|agent| agent.profile_id == profile) {
            return Ok(agent.id.clone());
        }
        let statuses = self.agents.provider_status();
        let Some(status) = statuses
            .iter()
            .find(|status| status.configured && status.provider_id != ProviderKind::Mock)
        else {
            return Err(KeresError::new(
                "AI_PROVIDER_REQUIRED",
                ErrorCategory::Agent,
                "Connect an AI provider in Keres Settings before using Build with AI",
            ));
        };
        let model = status
            .selected_model
            .clone()
            .or_else(|| status.models.first().map(|model| model.id.clone()))
            .unwrap_or_else(|| "auto".to_string());
        let now = crate::runtime::model::now_millis();
        let definition = AgentDefinition {
            id: crate::runtime::id::next_agent_id(),
            name: format!("{} runner", label.chars().take(70).collect::<String>()),
            description: String::new(),
            profile_id: profile.to_string(),
            provider_id: status.provider_id,
            model,
            permission_preset: McpAccessPreset::BrowseAndInteract,
            limits: ExecutionLimits::default(),
            observation_level: ObservationLevel::Standard,
            memory_policy: crate::agent::memory::MemoryPolicy::default(),
            approval_policy: crate::agent::policy::ApprovalPolicy::default(),
            created_at_ms: now,
            updated_at_ms: now,
            schema_version: AGENT_SCHEMA_VERSION,
        };
        let created = self.agents.store.create(definition)?;
        Ok(created.id)
    }

    pub(crate) fn start_plan(
        self: &Arc<Self>,
        args: Value,
        ctx: &CallCtx,
    ) -> Result<Value, KeresError> {
        let prompt = required_str(&args, "prompt")?.trim().to_string();
        if prompt.is_empty() {
            return Err(invalid("prompt is required"));
        }
        let profile_id = args
            .get("profileId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let allow_ai = args
            .get("allowKeresAi")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if !allow_ai {
            return Err(invalid(
                "workflow_plan uses Keres AI; pass allowKeresAi: true or compose/capture manually",
            ));
        }
        let agent = self.resolve_authoring_agent(
            args.get("agentId").and_then(Value::as_str),
            profile_id.as_deref(),
            "Keres workflow planner",
        )?;
        let urls: Vec<String> = args
            .get("urls")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let target = crate::workflows::apps::PlanTarget::from_request(
            args.get("target").and_then(Value::as_str),
        );
        let use_connected_apps = args
            .get("useConnectedApps")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let allow_vision = args
            .get("allowVision")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let requested_name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let job_id = new_id("job");
        let now = crate::runtime::model::now_millis();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut state = self.state.lock().map_err(|_| lock_error())?;
            if state.jobs.len() >= MAX_JOBS {
                state
                    .jobs
                    .retain(|_, job| job.status == "running" || job.status == "queued");
            }
            state.jobs.insert(
                job_id.clone(),
                AuthoringJob {
                    job_id: job_id.clone(),
                    kind: "plan".to_string(),
                    status: "running".to_string(),
                    draft_id: None,
                    progress: vec!["Planning the workflow...".to_string()],
                    result: None,
                    error: None,
                    created_at_ms: now,
                    updated_at_ms: now,
                },
            );
            state
                .job_cancels
                .insert(job_id.clone(), Arc::clone(&cancel));
        }
        let service = Arc::clone(self);
        let job_for_thread = job_id.clone();
        let ctx_owned = ctx.clone();
        let profile_for_ctx = profile_id.clone();
        let prompt_for_ctx = prompt.clone();
        std::thread::Builder::new()
            .name("keres-workflow-plan".to_string())
            .spawn(move || {
                let phase = |message: String| {
                    if let Ok(mut state) = service.state.lock() {
                        if let Some(job) = state.jobs.get_mut(&job_for_thread) {
                            job.progress.push(message.chars().take(300).collect());
                            if job.progress.len() > 60 {
                                job.progress.remove(0);
                            }
                            job.updated_at_ms = crate::runtime::model::now_millis();
                        }
                    }
                };
                let mut recon = Vec::new();
                if let Some(profile) = profile_for_ctx.as_deref() {
                    if !urls.is_empty() {
                        phase(format!("Reading {} page(s)...", urls.len()));
                        match crate::workflows::recon::inspect_urls(
                            &service.profiles,
                            &service.sessions,
                            &service.automation,
                            profile,
                            &urls,
                            &|message| phase(message),
                        ) {
                            Ok(pages) => recon = pages,
                            Err(error) => phase(format!("Page read skipped: {}", error.message)),
                        }
                    }
                } else if !urls.is_empty() {
                    phase("No profileId supplied; planning without page recon.".to_string());
                }
                let app_catalog = if use_connected_apps {
                    Some(crate::workflows::apps::build_catalog(
                        &service.composio,
                        &prompt_for_ctx,
                    ))
                } else {
                    None
                };
                let result = service.agents.plan_workflow(
                    &agent,
                    &prompt_for_ctx,
                    &recon,
                    allow_vision,
                    target,
                    app_catalog.as_ref(),
                    use_connected_apps,
                    None,
                    &|message| phase(message),
                );
                if cancel.load(Ordering::SeqCst) {
                    if let Ok(mut state) = service.state.lock() {
                        if let Some(job) = state.jobs.get_mut(&job_for_thread) {
                            job.status = "cancelled".to_string();
                            job.updated_at_ms = crate::runtime::model::now_millis();
                        }
                    }
                    return;
                }
                match result {
                    Ok(plan) => {
                        let mut workflow = plan.workflow.clone();
                        workflow.authority =
                            Some(ctx_owned.authority(profile_for_ctx.as_deref(), true));
                        if let Some(name) = requested_name.clone() {
                            workflow.name = name;
                        }
                        let mut draft = service.new_draft_from_workflow(
                            workflow,
                            &ctx_owned,
                            "plan",
                            profile_for_ctx.clone(),
                        );
                        draft.warnings.extend(plan.warnings.clone());
                        draft.add_mode("plan");
                        let saved = service.persist_draft(&draft);
                        if let Err(error) = saved {
                            if let Ok(mut state) = service.state.lock() {
                                if let Some(job) = state.jobs.get_mut(&job_for_thread) {
                                    job.status = "failed".to_string();
                                    job.error = Some(error.message.clone());
                                    job.updated_at_ms = crate::runtime::model::now_millis();
                                }
                            }
                            return;
                        }
                        if let Ok(mut state) = service.state.lock() {
                            state.drafts.insert(draft.draft_id.clone(), draft.clone());
                            if let Some(job) = state.jobs.get_mut(&job_for_thread) {
                                job.status = "completed".to_string();
                                job.draft_id = Some(draft.draft_id.clone());
                                job.result = Some(json!({ "plan": plan, "draft": draft }));
                                job.updated_at_ms = crate::runtime::model::now_millis();
                            }
                        }
                        service.emit(
                            "plan_completed",
                            json!({ "jobId": job_for_thread, "draft": draft }),
                        );
                    }
                    Err(error) => {
                        if let Ok(mut state) = service.state.lock() {
                            if let Some(job) = state.jobs.get_mut(&job_for_thread) {
                                job.status = "failed".to_string();
                                job.error = Some(error.message.clone());
                                job.updated_at_ms = crate::runtime::model::now_millis();
                            }
                        }
                        service.emit(
                            "plan_failed",
                            json!({ "jobId": job_for_thread, "error": error.message }),
                        );
                    }
                }
            })
            .map_err(|error| {
                KeresError::internal(format!("unable to start workflow planning job: {error}"))
            })?;
        Ok(json!({ "jobId": job_id, "status": "running" }))
    }
}
