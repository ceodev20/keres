//! Task validation (Stage 23).
//!
//! Pre-activation gate (stage23.md §30–31): a task becomes READY only when
//! its references resolve and its constraints are satisfiable. Validation is
//! read-only — it never starts anything. Issues come back as human-readable
//! strings (TASK_ARCHITECTURE §138) alongside the structured error.

use crate::errors::KeresError;
use crate::tasks::model::{TaskDefinition, LOCAL_REPLAY_AGENT_ID, MAX_TASK_TEXT_CHARS};
use crate::tasks::runner::TaskRunner;

/// Validates everything the task store cannot know: that the agent exists,
/// that its bound profile satisfies a required engine, and that dependency
/// references form an acyclic, existing set. `all_tasks` supplies sibling
/// definitions for dependency checks.
///
/// Returns the human-readable issue list; empty means valid.
pub fn validate_task(
    definition: &TaskDefinition,
    runner: &dyn TaskRunner,
    all_tasks: &[TaskDefinition],
) -> Vec<String> {
    let mut issues = Vec::new();

    // Deterministic local replays need no agent or provider: the profile
    // travels with the recording. Canonical workflow tasks are the same class
    // (ADR-074). Real agents must still exist and be usable.
    let deterministic_replay =
        definition.recording_id.is_some() || definition.workflow_id.is_some();
    let local_replay = deterministic_replay
        && (definition.agent_id == LOCAL_REPLAY_AGENT_ID || definition.agent_id.trim().is_empty());
    if !local_replay {
        match runner.agent_info(&definition.agent_id) {
            Ok(agent) => {
                if let Some(required) = definition.constraints.required_engine.as_deref() {
                    match runner.profile_engine(&agent.profile_id) {
                        Ok(engine) => {
                            if !engine.eq_ignore_ascii_case(required.trim()) {
                                issues.push(format!(
                                    "the selected agent uses the {engine} browser, but this task requires {required}"
                                ));
                            }
                        }
                        Err(_) => issues.push(
                            "the agent's browser profile could not be checked; fix the agent first"
                                .to_string(),
                        ),
                    }
                }
            }
            Err(_) => issues.push("the selected agent does not exist".to_string()),
        }
    }

    // Schedule references (Stage 24): a present schedule must be internally
    // valid. Referential checks stay minimal — the agent/profile gate below
    // still applies at activation and again at every dispatch.
    if let Some(schedule) = definition.schedule.as_ref() {
        for issue in schedule.validate() {
            issues.push(issue);
        }
    }

    // Dependencies (data-model boundary only, stage23.md §22).
    for dep in &definition.depends_on {
        if dep == &definition.id {
            issues.push("a task cannot depend on itself".to_string());
            continue;
        }
        if !all_tasks.iter().any(|task| &task.id == dep) {
            issues.push(format!(
                "this task depends on '{dep}', which does not exist"
            ));
        }
    }
    if has_cycle(definition, all_tasks) {
        issues.push("task dependencies form a cycle".to_string());
    }

    issues
}

/// Cycle check over the depends_on graph (DFS with in-stack coloring). A
/// cycle anywhere reachable from this task's references is a validation
/// issue; the check never follows cycles forever by construction.
fn has_cycle(start: &TaskDefinition, all_tasks: &[TaskDefinition]) -> bool {
    fn dfs(
        id: &str,
        all_tasks: &[TaskDefinition],
        colors: &mut std::collections::HashMap<String, u8>, // 1 = in stack, 2 = done
    ) -> bool {
        match colors.get(id) {
            Some(1) => return true, // back edge: cycle found
            Some(2) => return false,
            _ => {}
        }
        colors.insert(id.to_string(), 1);
        let deps = all_tasks
            .iter()
            .find(|task| task.id == id)
            .map(|task| task.depends_on.clone())
            .unwrap_or_default();
        for dep in deps {
            if dfs(&dep, all_tasks, colors) {
                return true;
            }
        }
        colors.insert(id.to_string(), 2);
        false
    }

    let mut colors = std::collections::HashMap::new();
    // The task under validation may not be persisted yet; include it so
    // cycles that run back through it are visible.
    let mut graph: Vec<TaskDefinition> = all_tasks.to_vec();
    if !graph.iter().any(|task| task.id == start.id) {
        graph.push(start.clone());
    }
    dfs(&start.id.clone(), &graph, &mut colors)
}

/// Queue-time re-check: cheaper than full validation and catches drift
/// between validation and dispatch (agent deleted, text grown past bounds).
pub fn preflight_for_dispatch(
    definition: &TaskDefinition,
    runner: &dyn TaskRunner,
) -> Result<(), KeresError> {
    let deterministic_replay =
        definition.recording_id.is_some() || definition.workflow_id.is_some();
    let local_replay = deterministic_replay
        && (definition.agent_id == LOCAL_REPLAY_AGENT_ID || definition.agent_id.trim().is_empty());
    if !local_replay && runner.agent_info(&definition.agent_id).is_err() {
        return Err(KeresError::task_validation_failed(&[
            "the selected agent no longer exists".to_string(),
        ]));
    }
    if (definition.goal.trim().is_empty() && definition.workflow_id.is_none())
        || definition.goal.len() > MAX_TASK_TEXT_CHARS
    {
        return Err(KeresError::task_invalid(
            "the task goal must be present and within the size limit",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::model::{
        ExecutionTarget, OutputPolicy, TaskConstraints, TaskPriority, TaskRetryPolicy, TaskStatus,
        TASK_SCHEMA_VERSION,
    };

    struct FakeRunner;
    impl TaskRunner for FakeRunner {
        fn start(
            &self,
            _agent_id: &str,
            _prompt: &str,
        ) -> Result<crate::agent::runtime::ExecutionDescriptor, KeresError> {
            unreachable!("validation never starts work")
        }
        fn cancel(&self, _execution_id: &str) -> Result<(), KeresError> {
            unreachable!()
        }
        fn pause(&self, _execution_id: &str) -> Result<(), KeresError> {
            unreachable!()
        }
        fn resume(&self, _execution_id: &str) -> Result<(), KeresError> {
            unreachable!()
        }
        fn list_running(&self) -> Vec<crate::agent::runtime::ExecutionDescriptor> {
            Vec::new()
        }
        fn load_record(
            &self,
            _agent_id: &str,
            _execution_id: &str,
        ) -> Result<crate::agent::model::ExecutionRecord, KeresError> {
            unreachable!()
        }
        fn agent_info(
            &self,
            agent_id: &str,
        ) -> Result<crate::agent::model::AgentSummary, KeresError> {
            if agent_id == "agent_1" {
                Ok(crate::agent::model::AgentSummary {
                    id: agent_id.to_string(),
                    name: "Research Assistant".into(),
                    description: String::new(),
                    profile_id: "profile_1".into(),
                    provider_id: crate::agent::model::ProviderKind::OpenAiCompatible,
                    model: "m".into(),
                    permission_preset: crate::config::McpAccessPreset::BrowseAndInteract,
                    approval_policy: Default::default(),
                    created_at_ms: 0,
                    updated_at_ms: 0,
                })
            } else {
                Err(KeresError::agent_not_found(agent_id))
            }
        }
        fn profile_engine(&self, _profile_id: &str) -> Result<String, KeresError> {
            Ok("chromium".into())
        }
    }

    fn sample() -> TaskDefinition {
        TaskDefinition {
            id: "task_a".into(),
            name: "t".into(),
            description: String::new(),
            agent_id: "agent_1".into(),
            goal: "g".into(),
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
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        }
    }

    #[test]
    fn valid_task_has_no_issues() {
        assert!(validate_task(&sample(), &FakeRunner, &[]).is_empty());
    }

    #[test]
    fn missing_agent_is_reported_in_human_terms() {
        let mut def = sample();
        def.agent_id = "agent_gone".into();
        let issues = validate_task(&def, &FakeRunner, &[]);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("does not exist"));
    }

    #[test]
    fn local_replay_owner_skips_the_agent_requirement() {
        let mut def = sample();
        def.agent_id = LOCAL_REPLAY_AGENT_ID.into();
        def.recording_id = Some("hrec_1".into());
        def.execution_target = ExecutionTarget::Recording;
        assert!(validate_task(&def, &FakeRunner, &[]).is_empty());
        assert!(preflight_for_dispatch(&def, &FakeRunner).is_ok());

        // The sentinel is only valid for recording replays.
        let mut plain = sample();
        plain.agent_id = LOCAL_REPLAY_AGENT_ID.into();
        assert!(!validate_task(&plain, &FakeRunner, &[]).is_empty());
    }

    #[test]
    fn workflow_tasks_need_no_agent_and_preflight_skips_the_agent_lookup() {
        let mut def = sample();
        def.agent_id = String::new();
        def.goal = String::new();
        def.workflow_id = Some("wf_1".into());
        def.workflow_revision = Some(1);
        def.execution_target = ExecutionTarget::Workflow;
        assert!(validate_task(&def, &FakeRunner, &[]).is_empty());
        assert!(preflight_for_dispatch(&def, &FakeRunner).is_ok());
        def.validate().unwrap();
    }

    #[test]
    fn workflow_target_without_a_workflow_id_is_refused() {
        let mut def = sample();
        def.execution_target = ExecutionTarget::Workflow;
        assert!(def.validate().is_err());
    }

    #[test]
    fn required_engine_mismatch_blocks_readiness() {
        let mut def = sample();
        def.constraints.required_engine = Some("gecko".into());
        let issues = validate_task(&def, &FakeRunner, &[]);
        assert!(issues[0].contains("chromium"), "{issues:?}");
    }

    #[test]
    fn invalid_schedules_are_reported_in_human_terms() {
        use crate::tasks::schedule::{
            MonthDayPolicy, Schedule, ScheduleKind, MAX_CATCH_UP_DEFAULT, MISFIRE_GRACE_MS_DEFAULT,
            SCHEDULE_SCHEMA_VERSION,
        };

        let mut def = sample();
        def.schedule = Some(Schedule {
            kind: ScheduleKind::Daily,
            timezone: " ".into(),
            utc_offset_minutes: 60,
            run_at_ms: None,
            hour: Some(9),
            minute: Some(0),
            days_of_week: vec![],
            day_of_month: None,
            month_policy: MonthDayPolicy::Skip,
            interval_ms: None,
            anchor_ms: None,
            cron_expr: None,
            start_at_ms: None,
            end_at_ms: None,
            missed_policy: Default::default(),
            misfire_grace_ms: MISFIRE_GRACE_MS_DEFAULT,
            max_catch_up: MAX_CATCH_UP_DEFAULT,
            paused: false,
            next_run_at_ms: None,
            last_triggered_at_ms: None,
            last_occurrence_id: None,
            pending_occurrence: None,
            trigger_count: 0,
            schema_version: SCHEDULE_SCHEMA_VERSION,
        });
        assert!(validate_task(&def, &FakeRunner, &[])
            .iter()
            .any(|issue| issue.contains("timezone")));
    }

    #[test]
    fn dependencies_validate_existence_self_reference_and_cycles() {
        let mut other = sample();
        other.id = "task_b".into();

        let mut missing = sample();
        missing.depends_on = vec!["task_ghost".into()];
        assert!(validate_task(&missing, &FakeRunner, &[other.clone()])
            .iter()
            .any(|issue| issue.contains("does not exist")));

        let mut self_dep = sample();
        self_dep.depends_on = vec!["task_a".into()];
        assert!(validate_task(&self_dep, &FakeRunner, &[self_dep.clone()])
            .iter()
            .any(|issue| issue.contains("cannot depend on itself")));

        // A ↔ B cycle.
        let mut b = other.clone();
        b.depends_on = vec!["task_a".into()];
        let mut a = sample();
        a.depends_on = vec!["task_b".into()];
        let issues = validate_task(&a, &FakeRunner, &[b]);
        assert!(issues.iter().any(|issue| issue.contains("cycle")));
    }

    #[test]
    fn preflight_rejects_missing_agents_before_dispatch() {
        let mut def = sample();
        def.agent_id = "agent_gone".into();
        let error = preflight_for_dispatch(&def, &FakeRunner).unwrap_err();
        assert_eq!(error.code, "TASK_VALIDATION_FAILED");
    }
}
