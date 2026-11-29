//! Dry-runnable migration from legacy recording stores into canonical
//! workflows. Migrated artifacts keep their original id, so no task, cloud
//! bundle, MCP caller, or older client has to change.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::agent::recording::RecordingStore;
use crate::errors::KeresError;
use crate::human::recording::HumanRecordingStore;

use super::convert;
use super::model::WorkflowDefinition;
use super::store::WorkflowStore;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowMigrationFailure {
    pub source: String,
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowMigrationReport {
    pub dry_run: bool,
    pub human_created: usize,
    pub agent_created: usize,
    pub existing: usize,
    pub failed: Vec<WorkflowMigrationFailure>,
}

impl WorkflowMigrationReport {
    #[allow(dead_code)]
    pub fn created(&self) -> usize {
        self.human_created + self.agent_created
    }
}

fn record_failure(
    report: &mut WorkflowMigrationReport,
    source: &str,
    id: &str,
    error: impl ToString,
) {
    report.failed.push(WorkflowMigrationFailure {
        source: source.to_string(),
        id: id.to_string(),
        error: error.to_string(),
    });
}

/// Canonicalizes legacy recordings without touching the legacy files.
///
/// In dry-run mode every candidate is converted and validated, but nothing is
/// written. Re-running after a successful migration is idempotent: existing
/// canonical ids are counted as `existing`, never overwritten.
pub fn migrate_legacy(
    store: &WorkflowStore,
    human: &HumanRecordingStore,
    agent: &RecordingStore,
    dry_run: bool,
) -> Result<WorkflowMigrationReport, KeresError> {
    let mut report = WorkflowMigrationReport {
        dry_run,
        ..Default::default()
    };
    let mut known: HashSet<String> = store
        .list()?
        .into_iter()
        .map(|workflow| workflow.workflow_id)
        .collect();

    for recording in human.list()? {
        if known.contains(&recording.recording_id) {
            report.existing += 1;
            continue;
        }
        let workflow = WorkflowDefinition::from_human(recording);
        if workflow.steps.is_empty() {
            record_failure(
                &mut report,
                "human",
                &workflow.workflow_id,
                "the recording has no steps",
            );
            continue;
        }
        if let Err(error) = workflow.validate() {
            record_failure(&mut report, "human", &workflow.workflow_id, error);
            continue;
        }
        if dry_run {
            report.human_created += 1;
            known.insert(workflow.workflow_id);
            continue;
        }
        match store.save(&workflow) {
            Ok(()) => {
                report.human_created += 1;
                known.insert(workflow.workflow_id);
            }
            Err(error) => record_failure(&mut report, "human", &workflow.workflow_id, error),
        }
    }

    for recording in agent.list()? {
        if known.contains(&recording.recording_id) {
            report.existing += 1;
            continue;
        }
        let workflow = convert::from_agent(recording);
        if workflow.steps.is_empty() {
            record_failure(
                &mut report,
                "agent",
                &workflow.workflow_id,
                "the recording has no convertible steps",
            );
            continue;
        }
        if let Err(error) = workflow.validate() {
            record_failure(&mut report, "agent", &workflow.workflow_id, error);
            continue;
        }
        if dry_run {
            report.agent_created += 1;
            known.insert(workflow.workflow_id);
            continue;
        }
        match store.save(&workflow) {
            Ok(()) => {
                report.agent_created += 1;
                known.insert(workflow.workflow_id);
            }
            Err(error) => record_failure(&mut report, "agent", &workflow.workflow_id, error),
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::StepStatus;
    use crate::agent::recording::{RecordingStatus, RecordingStep, RecordingStore, TaskRecording};
    use crate::human::recording::{HumanRecording, HumanRecordingStore, HumanStepKind};
    use crate::workflows::model::step_map;

    fn human_store() -> (tempfile::TempDir, HumanRecordingStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = HumanRecordingStore::new(dir.path().join("human_recordings"));
        let mut recording = HumanRecording::new("Human task", "profile_1");
        recording.recording_id = "hrec_1".into();
        recording.steps.push(step_map(1, HumanStepKind::Navigate));
        store.save(&recording).unwrap();
        (dir, store)
    }

    fn agent_store() -> (tempfile::TempDir, RecordingStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = RecordingStore::new(dir.path().join("recordings"));
        store
            .save(&TaskRecording {
                schema_version: 3,
                recording_id: "rec_1".into(),
                source_execution_id: "exec_1".into(),
                agent_id: "agent_1".into(),
                agent_name: "Agent".into(),
                profile_id: "profile_1".into(),
                engine: Some("chromium".into()),
                engine_version: None,
                permission_preset: None,
                approval_policy: None,
                viewport: None,
                storage_snapshot_id: None,
                goal: "Agent task".into(),
                status: RecordingStatus::Completed,
                recorded_at_ms: 10,
                started_at_ms: 10,
                finished_at_ms: 20,
                duration_ms: 10,
                steps: vec![RecordingStep {
                    seq: 1,
                    tool: "navigate".into(),
                    arguments: serde_json::json!({"url": "https://example.com"}),
                    result: None,
                    status: StepStatus::Completed,
                    error_code: None,
                    duration_ms: 0,
                    page_id: None,
                    page_url: None,
                    ref_selectors: Vec::new(),
                    delay_before_ms: 0,
                    viewport: None,
                }],
            })
            .unwrap();
        (dir, store)
    }

    #[test]
    fn dry_run_reports_without_writing() {
        let (_hdir, human) = human_store();
        let (_adir, agent) = agent_store();
        let dir = tempfile::tempdir().unwrap();
        let workflows = WorkflowStore::new(dir.path().join("workflows"));
        let report = migrate_legacy(&workflows, &human, &agent, true).unwrap();
        assert_eq!(report.human_created, 1);
        assert_eq!(report.agent_created, 1);
        assert!(report.failed.is_empty());
        assert!(workflows.list().unwrap().is_empty());
    }

    #[test]
    fn migration_is_idempotent_and_preserves_legacy_ids() {
        let (_hdir, human) = human_store();
        let (_adir, agent) = agent_store();
        let dir = tempfile::tempdir().unwrap();
        let workflows = WorkflowStore::new(dir.path().join("workflows"));
        let first = migrate_legacy(&workflows, &human, &agent, false).unwrap();
        assert_eq!(first.created(), 2);
        let second = migrate_legacy(&workflows, &human, &agent, false).unwrap();
        assert_eq!(second.created(), 0);
        assert_eq!(second.existing, 2);
        assert!(workflows.exists("hrec_1"));
        assert!(workflows.exists("rec_1"));
    }
}
