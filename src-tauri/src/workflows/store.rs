//! Canonical workflow persistence.
//!
//! Layout:
//!   workflows/<id>/workflow.json
//!   workflows/<id>/revisions/<revision>.json
//!
//! Legacy recording stores are untouched. Callers resolve legacy fallbacks in
//! the catalog/command layer so this store never silently rewrites user data.

use std::path::{Path, PathBuf};

use crate::errors::KeresError;
use crate::storage::atomic_write;

use super::model::{validate_workflow_id, WorkflowDefinition};

pub struct WorkflowStore {
    dir: PathBuf,
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

impl WorkflowStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    #[allow(dead_code)]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn load_deployment(
        &self,
        id: &str,
    ) -> Result<super::deployment::WorkflowDeployment, KeresError> {
        validate_workflow_id(id)?;
        super::deployment::load(&self.dir, id)
    }

    pub fn save_deployment(
        &self,
        id: &str,
        deployment: &super::deployment::WorkflowDeployment,
    ) -> Result<(), KeresError> {
        validate_workflow_id(id)?;
        super::deployment::save(&self.dir, id, deployment)
    }

    /// Resolves a floating task's effective revision using deployment pointers;
    /// explicit task pins always win.
    pub fn resolve_deployment_revision(
        &self,
        id: &str,
        task_id: &str,
        explicit: Option<u32>,
    ) -> Result<Option<u32>, KeresError> {
        if explicit.is_some() {
            return Ok(explicit);
        }
        let current = self.load(id)?.revision;
        let deployment = self.load_deployment(id)?;
        if deployment.stable_revision.is_none() && deployment.canary_revision.is_none() {
            return Ok(None);
        }
        Ok(Some(super::deployment::resolve_revision(
            id,
            task_id,
            current,
            &deployment,
            None,
        )))
    }

    fn workflow_dir(&self, id: &str) -> Result<PathBuf, KeresError> {
        validate_workflow_id(id)?;
        Ok(self.dir.join(id))
    }

    fn current_path(&self, id: &str) -> Result<PathBuf, KeresError> {
        Ok(self.workflow_dir(id)?.join("workflow.json"))
    }

    fn revision_path(&self, id: &str, revision: u32) -> Result<PathBuf, KeresError> {
        Ok(self
            .workflow_dir(id)?
            .join("revisions")
            .join(format!("{revision}.json")))
    }

    pub fn exists(&self, id: &str) -> bool {
        self.current_path(id)
            .map(|path| path.is_file())
            .unwrap_or(false)
    }

    pub fn save(&self, workflow: &WorkflowDefinition) -> Result<(), KeresError> {
        workflow.validate()?;
        let current = self.current_path(&workflow.workflow_id)?;
        let parent = current
            .parent()
            .ok_or_else(|| KeresError::storage("unable to resolve workflow directory"))?;
        std::fs::create_dir_all(parent).map_err(|error| {
            KeresError::storage("unable to create workflow directory")
                .with_context(error.to_string())
        })?;
        let bytes = serde_json::to_vec_pretty(workflow).map_err(|error| {
            KeresError::storage("unable to serialize workflow").with_context(error.to_string())
        })?;
        atomic_write(&current, &bytes)?;

        let revision = self.revision_path(&workflow.workflow_id, workflow.revision)?;
        if let Some(parent) = revision.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                KeresError::storage("unable to create workflow revision directory")
                    .with_context(error.to_string())
            })?;
        }
        atomic_write(&revision, &bytes)?;
        Ok(())
    }

    pub fn load(&self, id: &str) -> Result<WorkflowDefinition, KeresError> {
        let path = self.current_path(id)?;
        let bytes = std::fs::read(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::new(
                    "WORKFLOW_NOT_FOUND",
                    crate::errors::ErrorCategory::Agent,
                    format!("workflow '{id}' was not found"),
                )
            } else {
                KeresError::storage("unable to read workflow").with_context(error.to_string())
            }
        })?;
        serde_json::from_slice(strip_bom(&bytes)).map_err(|error| {
            KeresError::storage("workflow is unreadable").with_context(error.to_string())
        })
    }

    pub fn load_revision(&self, id: &str, revision: u32) -> Result<WorkflowDefinition, KeresError> {
        let path = self.revision_path(id, revision)?;
        let bytes = std::fs::read(&path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                KeresError::new(
                    "WORKFLOW_REVISION_NOT_FOUND",
                    crate::errors::ErrorCategory::Agent,
                    format!("workflow '{id}' revision {revision} was not found"),
                )
            } else {
                KeresError::storage("unable to read workflow revision")
                    .with_context(error.to_string())
            }
        })?;
        serde_json::from_slice(strip_bom(&bytes)).map_err(|error| {
            KeresError::storage("workflow revision is unreadable").with_context(error.to_string())
        })
    }

    /// Available revision numbers, newest first.
    pub fn list_revisions(&self, id: &str) -> Result<Vec<u32>, KeresError> {
        let dir = self.workflow_dir(id)?.join("revisions");
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => {
                return Err(KeresError::storage("unable to read workflow revisions")
                    .with_context(error.to_string()))
            }
        };
        let mut revisions: Vec<u32> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                    return None;
                }
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(|stem| stem.parse::<u32>().ok())
            })
            .collect();
        revisions.sort_unstable_by(|a, b| b.cmp(a));
        Ok(revisions)
    }

    pub fn list(&self) -> Result<Vec<WorkflowDefinition>, KeresError> {
        let mut out = Vec::new();
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(out),
            Err(error) => {
                return Err(KeresError::storage("unable to read workflows directory")
                    .with_context(error.to_string()))
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let current = path.join("workflow.json");
            if !current.is_file() {
                continue;
            }
            match std::fs::read(&current)
                .map_err(|error| error.to_string())
                .and_then(|bytes| {
                    serde_json::from_slice::<WorkflowDefinition>(strip_bom(&bytes))
                        .map_err(|error| error.to_string())
                }) {
                Ok(workflow) => out.push(workflow),
                Err(error) => log::warn!(
                    "skipping unreadable workflow at {}: {error}",
                    current.display()
                ),
            }
        }
        out.sort_by_key(|workflow| std::cmp::Reverse(workflow.updated_at_ms));
        Ok(out)
    }

    pub fn delete(&self, id: &str) -> Result<bool, KeresError> {
        let dir = self.workflow_dir(id)?;
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => {
                Err(KeresError::storage("unable to delete workflow")
                    .with_context(error.to_string()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::recording::HumanStepKind;
    use crate::workflows::model::{
        step_map, WorkflowDefinition, WorkflowRequirements, WorkflowSettings, WorkflowSource,
        WORKFLOW_SCHEMA_VERSION,
    };

    fn workflow() -> WorkflowDefinition {
        WorkflowDefinition {
            schema_version: WORKFLOW_SCHEMA_VERSION,
            workflow_id: "hrec_1".into(),
            revision: 1,
            name: "Task".into(),
            goal: "Do the task".into(),
            source: WorkflowSource::human("hrec_1"),
            steps: vec![step_map(1, HumanStepKind::Click)],
            variables: Vec::new(),
            settings: WorkflowSettings::default(),
            requirements: WorkflowRequirements::default(),
            default_profile_id: Some("profile_1".into()),
            warnings: Vec::new(),
            created_at_ms: 1,
            updated_at_ms: 2,
            authority: None,
        }
    }

    #[test]
    fn saves_loads_lists_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let store = WorkflowStore::new(dir.path().join("workflows"));
        let w = workflow();
        store.save(&w).unwrap();
        assert!(store.exists("hrec_1"));
        assert_eq!(store.load("hrec_1").unwrap(), w);
        assert_eq!(store.load_revision("hrec_1", 1).unwrap(), w);
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.delete("hrec_1").unwrap());
        assert!(!store.exists("hrec_1"));
        assert!(!store.delete("hrec_1").unwrap());
    }

    #[test]
    fn rejects_traversal_and_bad_ids() {
        let dir = tempfile::tempdir().unwrap();
        let store = WorkflowStore::new(dir.path().to_path_buf());
        assert!(store.load("../escape").is_err());
        assert!(store
            .save(&{
                let mut w = workflow();
                w.workflow_id = "../escape".into();
                w
            })
            .is_err());
    }

    #[test]
    fn missing_workflow_is_a_typed_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = WorkflowStore::new(dir.path().to_path_buf());
        let error = store.load("hrec_missing").unwrap_err();
        assert_eq!(error.code, "WORKFLOW_NOT_FOUND");
    }
}
