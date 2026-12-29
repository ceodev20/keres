//! Workflow deployment pointers and deterministic canary selection.
//!
//! `WorkflowDefinition` and revision files stay unchanged; deployment metadata
//! lives beside them (`workflows/<id>/deployment.json`). Pinned tasks ignore
//! this pointer; floating tasks resolve it once per attempt.

use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::errors::KeresError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowDeployment {
    #[serde(default = "default_environment")]
    pub environment: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stable_revision: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canary_revision: Option<u32>,
    #[serde(default)]
    pub canary_percent: u8,
    #[serde(default)]
    pub updated_at_ms: u64,
}

fn default_environment() -> String {
    "production".to_string()
}

impl Default for WorkflowDeployment {
    fn default() -> Self {
        Self {
            environment: default_environment(),
            stable_revision: None,
            canary_revision: None,
            canary_percent: 0,
            updated_at_ms: 0,
        }
    }
}

pub fn deployment_path(workflows_dir: &Path, workflow_id: &str) -> std::path::PathBuf {
    workflows_dir.join(workflow_id).join("deployment.json")
}

pub fn load(workflows_dir: &Path, workflow_id: &str) -> Result<WorkflowDeployment, KeresError> {
    let path = deployment_path(workflows_dir, workflow_id);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(WorkflowDeployment::default())
        }
        Err(_) => return Err(KeresError::storage("unable to read workflow deployment")),
    };
    serde_json::from_slice(&bytes)
        .map_err(|_| KeresError::storage("workflow deployment is unreadable"))
}

pub fn save(
    workflows_dir: &Path,
    workflow_id: &str,
    deployment: &WorkflowDeployment,
) -> Result<(), KeresError> {
    let path = deployment_path(workflows_dir, workflow_id);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|_| KeresError::storage("unable to create workflow folder"))?;
    }
    let bytes = serde_json::to_vec_pretty(deployment)
        .map_err(|_| KeresError::storage("unable to encode workflow deployment"))?;
    crate::storage::atomic_write(&path, &bytes)
}

/// Stable 0-99 bucket for deterministic canary assignment: a task stays in the
/// same lane across retries and restarts.
pub fn canary_bucket(workflow_id: &str, environment: &str, task_id: &str) -> u8 {
    let mut hasher = Sha256::new();
    hasher.update(workflow_id.as_bytes());
    hasher.update(b":");
    hasher.update(environment.as_bytes());
    hasher.update(b":");
    hasher.update(task_id.as_bytes());
    let digest = hasher.finalize();
    (digest[0] as u16 % 100) as u8
}

/// Resolves the effective revision for one floating task run. Explicit pins
/// always win and never enter canary.
pub fn resolve_revision(
    workflow_id: &str,
    task_id: &str,
    current_revision: u32,
    deployment: &WorkflowDeployment,
    explicit: Option<u32>,
) -> u32 {
    if let Some(pin) = explicit {
        return pin;
    }
    if let Some(canary) = deployment.canary_revision {
        if deployment.canary_percent > 0
            && canary_bucket(workflow_id, &deployment.environment, task_id)
                < deployment.canary_percent
        {
            return canary;
        }
    }
    deployment.stable_revision.unwrap_or(current_revision)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canary_bucketing_is_deterministic_and_pins_win() {
        let bucket = canary_bucket("wf_1", "production", "task_1");
        assert_eq!(bucket, canary_bucket("wf_1", "production", "task_1"));
        let deployment = WorkflowDeployment {
            environment: "production".into(),
            stable_revision: Some(2),
            canary_revision: Some(3),
            canary_percent: 100,
            updated_at_ms: 1,
        };
        assert_eq!(
            resolve_revision("wf_1", "task_1", 4, &deployment, Some(1)),
            1
        );
        assert_eq!(resolve_revision("wf_1", "task_1", 4, &deployment, None), 3);
        let stable = WorkflowDeployment {
            canary_percent: 0,
            ..deployment
        };
        assert_eq!(resolve_revision("wf_1", "task_1", 4, &stable, None), 2);
    }
}
