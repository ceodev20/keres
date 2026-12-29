//! Task, schedule, watch, and promotion handlers for the authoring service.

use serde_json::{json, Value};

use crate::commands::task::ScheduleRequest;
use crate::enterprise::authz::Permission;
use crate::errors::{ErrorCategory, KeresError};
use crate::tasks::model::{
    ExecutionTarget, OutputPolicy, TaskConstraints, TaskDefinition, TaskPriority, TaskRetryPolicy,
    LOCAL_REPLAY_AGENT_ID, TASK_SCHEMA_VERSION,
};
use crate::tasks::schedule::Schedule;
use crate::watch::model::WatchTrigger;

use super::support::*;
use super::WorkflowAuthoring;

impl WorkflowAuthoring {
    pub(crate) fn dispatch_task_method(
        &self,
        method: &str,
        args: Value,
        ctx: &CallCtx,
    ) -> Result<Value, KeresError> {
        match method {
            "task_create" | "task_create_from_workflow" => self.create_task(args, ctx),
            "task_update" => self.update_task(args, ctx),
            "task_delete" => {
                let id = required_str(&args, "taskId")?;
                self.enterprise.enforce_local(
                    Permission::TaskUpdate,
                    Some((&crate::enterprise::model::ResourceKind::Task, id)),
                )?;
                let _ = self.watches.disarm(id);
                self.tasks.delete(id)?;
                Ok(json!({ "deleted": id }))
            }
            "task_list" => Ok(json!({ "tasks": self.tasks.list()? })),
            "task_get" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.get(id)? }))
            }
            "task_studio_state" => self.task_studio_state(args),
            "task_validate" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "issues": self.tasks.validate(id)? }))
            }
            "task_activate" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.activate(id)? }))
            }
            "task_run" => {
                let id = required_str(&args, "taskId")?;
                self.enterprise.enforce_local(
                    Permission::TaskCreate,
                    Some((&crate::enterprise::model::ResourceKind::Task, id)),
                )?;
                let current = self.tasks.get(id)?;
                match current.status {
                    crate::tasks::model::TaskStatus::Draft => {
                        self.tasks.activate(id)?;
                    }
                    crate::tasks::model::TaskStatus::Completed
                    | crate::tasks::model::TaskStatus::Failed
                    | crate::tasks::model::TaskStatus::Cancelled
                    | crate::tasks::model::TaskStatus::Expired => {
                        self.tasks.rearm(id)?;
                    }
                    _ => {}
                }
                Ok(json!({ "task": self.tasks.queue(id)? }))
            }
            "task_cancel" => {
                Ok(json!({ "task": self.tasks.cancel(required_str(&args, "taskId")?)? }))
            }
            "task_pause" => {
                Ok(json!({ "task": self.tasks.pause(required_str(&args, "taskId")?)? }))
            }
            "task_resume" => {
                Ok(json!({ "task": self.tasks.resume(required_str(&args, "taskId")?)? }))
            }
            "task_rearm" => {
                Ok(json!({ "task": self.tasks.rearm(required_str(&args, "taskId")?)? }))
            }
            "task_duplicate" => {
                let copy = self.tasks.duplicate(required_str(&args, "taskId")?)?;
                let _ = self
                    .enterprise
                    .register_resource(crate::enterprise::model::ResourceKind::Task, &copy.id);
                Ok(json!({ "task": copy }))
            }
            "task_attempts" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "attempts": self.tasks.attempts(id)? }))
            }
            "task_attempt_trace" => {
                let task_id = required_str(&args, "taskId")?;
                let attempt_id = required_str(&args, "attemptId")?;
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(200) as usize;
                let after_seq = args.get("afterSeq").and_then(Value::as_u64).unwrap_or(0);
                self.tasks
                    .read_attempt_trace(task_id, attempt_id, limit, after_seq)
            }
            "task_attempt_get" => {
                let id = required_str(&args, "taskId")?;
                let attempt_id = required_str(&args, "attemptId")?;
                Ok(json!({ "attempt": self.tasks.attempt(id, attempt_id)? }))
            }
            "task_set_schedule" => self.task_set_schedule(args, ctx),
            "task_clear_schedule" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.clear_schedule(id)? }))
            }
            "task_pause_schedule" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.pause_schedule(id)? }))
            }
            "task_resume_schedule" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.resume_schedule(id)? }))
            }
            "task_enable_schedule" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.enable_schedule(id)? }))
            }
            "task_disable_schedule" => {
                let id = required_str(&args, "taskId")?;
                Ok(json!({ "task": self.tasks.disable_schedule(id)? }))
            }
            "task_schedule_preview" => self.task_schedule_preview(args),
            "watch_configure" => self.watch_configure(args, ctx),
            "watch_arm" => {
                Ok(json!({ "watch": self.watches.arm(required_str(&args, "taskId")?)? }))
            }
            "watch_disarm" => {
                Ok(json!({ "watch": self.watches.disarm(required_str(&args, "taskId")?)? }))
            }
            "watch_pause" => {
                Ok(json!({ "watch": self.watches.pause(required_str(&args, "taskId")?)? }))
            }
            "watch_resume" => {
                Ok(json!({ "watch": self.watches.resume(required_str(&args, "taskId")?)? }))
            }
            "local_trigger_list" => Ok(crate::tasks::local_triggers::list(&self.storage.tasks_dir)),
            "local_trigger_create" => {
                let task_id = required_str(&args, "taskId")?;
                self.tasks.get(task_id)?;
                let (trigger, token) = crate::tasks::local_triggers::create(
                    &self.storage.tasks_dir,
                    &self.storage.data_dir,
                    args.get("name").and_then(Value::as_str).unwrap_or(""),
                    task_id,
                    args.get("kind").and_then(Value::as_str).unwrap_or("file"),
                    args.get("path").and_then(Value::as_str),
                    args.get("url").and_then(Value::as_str),
                    args.get("intervalMs").and_then(Value::as_u64),
                )?;
                let hook = token.map(|token| {
                    let port = std::env::var("KERES_LOCAL_TRIGGER_PORT")
                        .unwrap_or_else(|_| "9381".to_string());
                    format!("http://127.0.0.1:{port}/hooks/{token}")
                });
                Ok(json!({ "trigger": trigger, "hookUrl": hook }))
            }
            "local_trigger_delete" => {
                let id = required_str(&args, "triggerId")?;
                Ok(
                    json!({ "deleted": crate::tasks::local_triggers::delete(&self.storage.tasks_dir, id)? }),
                )
            }
            "local_trigger_set_enabled" => {
                let id = required_str(&args, "triggerId")?;
                let active = args.get("active").and_then(Value::as_bool).unwrap_or(true);
                let trigger =
                    crate::tasks::local_triggers::set_active(&self.storage.tasks_dir, id, active)?;
                match trigger {
                    Some(trigger) => Ok(json!({ "trigger": trigger })),
                    None => Err(invalid(format!("local trigger '{id}' was not found"))),
                }
            }
            "watch_refresh" => {
                Ok(json!({ "watch": self.watches.refresh(required_str(&args, "taskId")?)? }))
            }
            "watch_restore" => {
                Ok(json!({ "watch": self.watches.restore(required_str(&args, "taskId")?)? }))
            }
            "watch_reset_baseline" => {
                Ok(json!({ "watch": self.watches.reset_baseline(required_str(&args, "taskId")?)? }))
            }
            "watch_test" => {
                let task_id = required_str(&args, "taskId")?;
                let mode = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("simulate");
                if mode.eq_ignore_ascii_case("deliver") {
                    Ok(json!({ "watch": self.watches.test_deliver(task_id)?, "mode": "deliver" }))
                } else {
                    Ok(json!({ "watch": self.watches.test(task_id)?, "mode": "simulate" }))
                }
            }
            "watch_list" => Ok(json!({ "watches": self.watches.list() })),
            "watch_status" => {
                Ok(json!({ "status": self.watches.status(required_str(&args, "taskId")?)? }))
            }
            "watch_history" => {
                let id = required_str(&args, "taskId")?;
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
                Ok(json!({ "history": self.watches.history(id, limit.clamp(1, 100)) }))
            }
            "watch_analyze_page" => self.watch_analyze_page(args),
            "workspace_file_list" => self.files_list(args),
            "workspace_file_read" => self.files_read(args),
            "workspace_file_write" => self.files_write(args, ctx),
            "workspace_file_delete" => self.files_delete(args, ctx),
            "workspace_file_mkdir" => self.files_mkdir(args, ctx),
            "workflow_promote_preview" => self.promote_preview(args),
            "workflow_promote_apply" => self.promote_apply(args, ctx),
            other => Err(KeresError::new(
                "AUTHORING_UNKNOWN_METHOD",
                ErrorCategory::Agent,
                format!("unknown workflow authoring method: {other}"),
            )),
        }
    }

    /// Task Studio view for agents: task + workflow/proofs + validation +
    /// attempts/run logs + schedule + watch status/history, all redacted.
    pub(crate) fn task_studio_state(&self, args: Value) -> Result<Value, KeresError> {
        let task_id = args
            .get("taskId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let workflow_filter = args
            .get("workflowId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let mut tasks = if let Some(id) = task_id {
            vec![self.tasks.get(id)?]
        } else {
            self.tasks.list()?
        };
        if let Some(workflow_id) = workflow_filter {
            tasks.retain(|task| {
                task.workflow_id.as_deref() == Some(workflow_id)
                    || task.recording_id.as_deref() == Some(workflow_id)
            });
        }
        let mut studios = Vec::new();
        for task in tasks.into_iter().take(25) {
            let validation = self.tasks.validate(&task.id).unwrap_or_default();
            let attempts = self.tasks.attempts(&task.id).unwrap_or_default();
            let attempts = attempts.into_iter().rev().take(10).collect::<Vec<_>>();
            let watch_status = self.watches.status(&task.id).ok();
            let watch_history = self.watches.history(&task.id, 10);
            let workflow = task
                .workflow_id
                .as_deref()
                .and_then(|id| self.resolve_workflow(id).ok())
                .map(|workflow| {
                    let proofs = step_proofs(&workflow.steps);
                    let workflow = redact_workflow(workflow);
                    (workflow, proofs)
                });
            let (workflow_view, proofs) = match workflow {
                Some((workflow, proofs)) => (Some(workflow), proofs),
                None => (None, Vec::new()),
            };
            studios.push(json!({
                "task": task.clone(),
                "workflow": workflow_view,
                "proofs": proofs,
                "validation": validation,
                "attempts": serde_json::to_value(&attempts).unwrap_or(Value::Null),
                "watchStatus": watch_status,
                "watchHistory": watch_history,
                "schedule": task.schedule,
            }));
        }
        if task_id.is_some() && studios.len() == 1 {
            let mut studio = studios.remove(0);
            if let Some(object) = studio.as_object_mut() {
                object.insert("ok".to_string(), json!(true));
            }
            return Ok(studio);
        }
        Ok(json!({ "tasks": studios, "count": studios.len() }))
    }

    pub(crate) fn create_task(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        self.enterprise
            .enforce_local(Permission::TaskCreate, None)?;
        let mut workflow_id = args
            .get("workflowId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let mut recording_id = args
            .get("recordingId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let workflow = if let Some(id) = workflow_id.clone() {
            let workflow = self.resolve_workflow(&id)?;
            let revision = args
                .get("workflowRevision")
                .and_then(Value::as_u64)
                .map(|value| value as u32)
                .unwrap_or(workflow.revision);
            if revision != workflow.revision {
                Some(self.workflows.load_revision(&id, revision)?)
            } else {
                Some(workflow)
            }
        } else if let Some(id) = recording_id.clone() {
            Some(self.resolve_workflow(&id)?)
        } else {
            None
        };
        if let Some(workflow) = workflow.as_ref() {
            workflow_id = Some(workflow.workflow_id.clone());
            if recording_id.is_none() {
                recording_id = None;
            }
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| workflow.as_ref().map(|workflow| workflow.name.clone()))
            .unwrap_or_else(|| "New task".to_string());
        let goal = args
            .get("goal")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| workflow.as_ref().map(|workflow| workflow.goal.clone()))
            .unwrap_or_else(|| name.clone());
        let agent_id = args
            .get("agentId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| LOCAL_REPLAY_AGENT_ID.to_string());
        let profile_id = args
            .get("profileId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| {
                workflow
                    .as_ref()
                    .and_then(|workflow| workflow.default_profile_id.clone())
            });
        let mut authority = workflow
            .as_ref()
            .and_then(|workflow| workflow.authority.clone());
        if authority.is_none() && ctx.is_mcp {
            authority = Some(ctx.authority(profile_id.as_deref(), false));
        }
        if let (Some(profile), Some(authority)) = (profile_id.as_deref(), authority.as_ref()) {
            authority.check_profile(profile).map_err(|message| {
                KeresError::new("PERMISSION_DENIED", ErrorCategory::Security, message)
            })?;
        }
        let watches = self.parse_watches(&args, profile_id.as_deref())?;
        let delivery: Option<crate::tasks::delivery::TaskDelivery> = args
            .get("delivery")
            .filter(|value| !value.is_null())
            .cloned()
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| invalid(format!("invalid delivery: {error}")))?;
        let now = crate::runtime::model::now_millis();
        let definition = TaskDefinition {
            id: String::new(),
            name,
            description: args
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            agent_id,
            goal,
            instructions: args
                .get("instructions")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            priority: TaskPriority::default(),
            output_policy: OutputPolicy::default(),
            delivery,
            execution_target: if workflow_id.is_some() || recording_id.is_some() {
                ExecutionTarget::Workflow
            } else {
                ExecutionTarget::default()
            },
            cloud_copy_of: None,
            workflow_id,
            workflow_revision: workflow.as_ref().map(|workflow| workflow.revision),
            constraints: TaskConstraints::default(),
            retry: TaskRetryPolicy::default(),
            depends_on: Vec::new(),
            recording_id,
            schedule: None,
            watches,
            deprecated_schedule_id: None,
            status: crate::tasks::model::TaskStatus::Draft,
            version: 1,
            created_at_ms: now,
            updated_at_ms: now,
            schema_version: TASK_SCHEMA_VERSION,
            authority,
        };
        if let Some(delivery) = args.get("delivery").filter(|value| !value.is_null()) {
            if let Some(channels) = delivery.get("channels").and_then(Value::as_array) {
                for channel in channels {
                    let parsed: crate::tasks::delivery::DeliveryChannel =
                        serde_json::from_value(channel.clone()).map_err(|error| {
                            invalid(format!("invalid delivery channel: {error}"))
                        })?;
                    parsed.validate()?;
                }
            }
        }
        let mut task = self.tasks.create(definition)?;
        let _ = self
            .enterprise
            .register_resource(crate::enterprise::model::ResourceKind::Task, &task.id);
        if args
            .get("activate")
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            task = self.tasks.activate(&task.id)?;
        }
        if let Some(schedule) = args.get("schedule").filter(|value| !value.is_null()) {
            let request: ScheduleRequest = serde_json::from_value(schedule.clone())
                .map_err(|error| invalid(format!("invalid schedule: {error}")))?;
            task = self.tasks.set_schedule(&task.id, Schedule::from(request))?;
        }
        let mut watch = Value::Null;
        let mut watch_error: Option<String> = None;
        if !task.watches.is_empty() {
            match self.watches.arm(&task.id) {
                Ok(status) => watch = serde_json::to_value(status).unwrap_or(Value::Null),
                Err(error) => watch_error = Some(error.message),
            }
        }
        Ok(json!({
            "task": task,
            "watch": watch,
            "watchError": watch_error,
        }))
    }

    fn update_task(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let task_id = required_str(&args, "taskId")?.to_string();
        self.enterprise.enforce_local(
            Permission::TaskUpdate,
            Some((&crate::enterprise::model::ResourceKind::Task, &task_id)),
        )?;
        let current = self.tasks.get(&task_id)?;
        let mut updated = current.clone();
        if let Some(name) = args.get("name").and_then(Value::as_str) {
            updated.name = name.trim().to_string();
        }
        if let Some(description) = args.get("description").and_then(Value::as_str) {
            updated.description = description.to_string();
        }
        if let Some(goal) = args.get("goal").and_then(Value::as_str) {
            updated.goal = goal.trim().to_string();
        }
        if let Some(instructions) = args.get("instructions").and_then(Value::as_str) {
            updated.instructions = instructions.to_string();
        }
        if let Some(workflow_id) = args.get("workflowId").and_then(Value::as_str) {
            let workflow = self.resolve_workflow(workflow_id)?;
            if let Some(profile) = updated
                .workflow_id
                .as_deref()
                .and_then(|_| workflow.default_profile_id.clone())
            {
                if let Some(authority) = workflow.authority.as_ref() {
                    authority.check_profile(&profile).map_err(|message| {
                        KeresError::new("PERMISSION_DENIED", ErrorCategory::Security, message)
                    })?;
                }
            }
            updated.workflow_id = Some(workflow.workflow_id.clone());
            updated.workflow_revision = Some(workflow.revision);
            updated.execution_target = ExecutionTarget::Workflow;
            if workflow.authority.is_some() {
                updated.authority = workflow.authority.clone();
            }
        }
        if let Some(watches) = args.get("watches") {
            updated.watches = serde_json::from_value(watches.clone())
                .map_err(|error| invalid(format!("invalid watches: {error}")))?;
            for watch in &mut updated.watches {
                if watch.watcher_id.trim().is_empty() {
                    watch.watcher_id = format!("watch_{}", crate::runtime::model::now_millis());
                }
                watch.validate()?;
            }
        }
        let _ = ctx;
        Ok(json!({ "task": self.tasks.update(&task_id, updated)? }))
    }

    fn parse_watches(
        &self,
        args: &Value,
        profile_id: Option<&str>,
    ) -> Result<Vec<WatchTrigger>, KeresError> {
        let mut watches = Vec::new();
        if let Some(one) = args.get("watch") {
            if !one.is_null() {
                watches.push(
                    serde_json::from_value::<WatchTrigger>(one.clone())
                        .map_err(|error| invalid(format!("invalid watch: {error}")))?,
                );
            }
        }
        if let Some(many) = args.get("watches").and_then(Value::as_array) {
            for item in many {
                watches.push(
                    serde_json::from_value::<WatchTrigger>(item.clone())
                        .map_err(|error| invalid(format!("invalid watch: {error}")))?,
                );
            }
        }
        for watch in &mut watches {
            if watch.watcher_id.trim().is_empty() {
                watch.watcher_id = format!("watch_{}", crate::runtime::model::now_millis());
            }
            if watch.profile_id.trim().is_empty() {
                if let Some(profile) = profile_id {
                    watch.profile_id = profile.to_string();
                }
            }
            watch.validate()?;
        }
        Ok(watches)
    }

    fn task_set_schedule(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let task_id = required_str(&args, "taskId")?.to_string();
        self.enterprise.enforce_local(
            Permission::TaskUpdate,
            Some((&crate::enterprise::model::ResourceKind::Task, &task_id)),
        )?;
        let _ = ctx;
        let schedule_value = args
            .get("schedule")
            .cloned()
            .ok_or_else(|| invalid("schedule is required"))?;
        let request: ScheduleRequest = serde_json::from_value(schedule_value)
            .map_err(|error| invalid(format!("invalid schedule: {error}")))?;
        Ok(json!({ "task": self.tasks.set_schedule(&task_id, Schedule::from(request))? }))
    }

    fn task_schedule_preview(&self, args: Value) -> Result<Value, KeresError> {
        let schedule_value = args
            .get("schedule")
            .cloned()
            .ok_or_else(|| invalid("schedule is required"))?;
        let request: ScheduleRequest = serde_json::from_value(schedule_value)
            .map_err(|error| invalid(format!("invalid schedule: {error}")))?;
        let count = args.get("count").and_then(Value::as_u64).unwrap_or(5) as usize;
        Ok(
            json!({ "occurrences": crate::tasks::TaskManager::preview_schedule(&Schedule::from(request), count)? }),
        )
    }

    fn watch_configure(&self, args: Value, ctx: &CallCtx) -> Result<Value, KeresError> {
        let task_id = required_str(&args, "taskId")?.to_string();
        self.enterprise.enforce_local(
            Permission::TaskUpdate,
            Some((&crate::enterprise::model::ResourceKind::Task, &task_id)),
        )?;
        let _ = ctx;
        let profile_id = self
            .tasks
            .get(&task_id)
            .ok()
            .and_then(|task| task.watches.first().map(|watch| watch.profile_id.clone()));
        let watches = self.parse_watches(&args, profile_id.as_deref())?;
        let _ = self.watches.disarm(&task_id);
        Ok(json!({ "task": self.tasks.set_watches(&task_id, watches)? }))
    }

    fn watch_analyze_page(&self, args: Value) -> Result<Value, KeresError> {
        // An active MCP-owned session can be inspected directly. Otherwise
        // use the watch preview target (which requires no competing session).
        if let (Some(session_id), Some(page_id)) = (
            args.get("sessionId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty()),
            args.get("pageId")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        ) {
            let outline = self.watches.outline_page(session_id, page_id)?;
            return Ok(json!({ "outline": outline, "sessionId": session_id, "pageId": page_id }));
        }
        let profile_id = required_str(&args, "profileId")?.to_string();
        let page_url = required_str(&args, "pageUrl")?.to_string();
        let outline = self.watches.outline_area(&profile_id, &page_url)?;
        self.watches.release_preview(&profile_id, &page_url);
        Ok(json!({ "outline": outline }))
    }

    pub(crate) fn promote_preview(&self, args: Value) -> Result<Value, KeresError> {
        let workflow_id =
            required_str(&args, "workflowId").or_else(|_| required_str(&args, "recordingId"))?;
        let stash = self.promote_stash.lock().map_err(|_| lock_error())?;
        let candidates = stash.get(workflow_id).cloned().ok_or_else(|| {
            invalid("run this workflow successfully first - promotion reads the run that just proved each action")
        })?;
        Ok(json!({ "candidates": candidates }))
    }

    pub(crate) fn promote_apply(&self, args: Value, _ctx: &CallCtx) -> Result<Value, KeresError> {
        use crate::human::promote::{anchor_residual_prompt, promoted_to_step};
        use crate::human::recording::HumanStepKind;
        let workflow_id = required_str(&args, "workflowId")
            .or_else(|_| required_str(&args, "recordingId"))?
            .to_string();
        let step_seq = args
            .get("stepSeq")
            .and_then(Value::as_u64)
            .ok_or_else(|| invalid("stepSeq is required"))? as u32;
        let candidate = {
            let stash = self.promote_stash.lock().map_err(|_| lock_error())?;
            stash
                .get(&workflow_id)
                .and_then(|candidates| {
                    candidates
                        .iter()
                        .find(|candidate| candidate.step_seq == step_seq)
                })
                .cloned()
                .ok_or_else(|| {
                    invalid("no promotion for that step - run the workflow successfully first")
                })?
        };
        if !candidate.convertible || candidate.steps.is_empty() {
            return Err(invalid(format!(
                "step {step_seq} stays AI-driven: {}",
                candidate.reason
            )));
        }
        let mut workflow = self.workflows.load(&workflow_id)?;
        workflow.repair_legacy_save_variable_links();
        let ai_step = workflow
            .steps
            .iter()
            .find(|step| step.seq == step_seq && matches!(step.kind, HumanStepKind::Ai))
            .cloned()
            .ok_or_else(|| invalid(format!("step {step_seq} is not an AI step anymore")))?;
        if !candidate.source_prompt.is_empty()
            && ai_step.value.as_deref().unwrap_or("").trim() != candidate.source_prompt.trim()
        {
            return Err(invalid(
                "this subtask changed after the run - run the task again before making it deterministic",
            ));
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
                            return Err(invalid(format!(
                                "step {} still reads {{{{{var}}}}}: promotion only works when later steps do not need this AI answer",
                                step.seq
                            )));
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
        self.workflows.save(&workflow)?;
        if let Ok(mut stash) = self.promote_stash.lock() {
            stash.remove(&workflow_id);
        }
        Ok(json!({ "workflow": workflow }))
    }
}
