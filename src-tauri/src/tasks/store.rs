//! Task persistence (Stage 23).
//!
//! Layout mirrors the agent store (ADR-024 D2):
//!
//! ```text
//! <tasks_dir>/<task_id>/task.json
//! <tasks_dir>/<task_id>/attempts/<attempt_id>.json
//! ```
//!
//! Definitions and attempts are separate stores so history growth never
//! rewrites definitions (TASK_ARCHITECTURE §110). Writes are atomic; a
//! corrupt definition is a loud error, never silently rewritten. Torn attempt
//! files (crash mid-write) are skipped with a warning on list, matching the
//! agent execution-store contract.

use std::path::{Path, PathBuf};

use crate::errors::KeresError;
use crate::storage::atomic_write;
use crate::tasks::model::{AttemptRecord, TaskDefinition, TASK_SCHEMA_VERSION};

pub struct TaskStore {
    tasks_dir: PathBuf,
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF {
        &bytes[3..]
    } else {
        bytes
    }
}

impl TaskStore {
    pub fn new(tasks_dir: PathBuf) -> Self {
        Self { tasks_dir }
    }

    #[allow(dead_code)]
    pub fn tasks_dir(&self) -> &Path {
        &self.tasks_dir
    }

    fn task_dir(&self, task_id: &str) -> Result<PathBuf, KeresError> {
        validate_task_id(task_id)?;
        Ok(self.tasks_dir.join(task_id))
    }

    fn task_file(&self, task_id: &str) -> Result<PathBuf, KeresError> {
        Ok(self.task_dir(task_id)?.join("task.json"))
    }

    fn attempts_dir(&self, task_id: &str) -> Result<PathBuf, KeresError> {
        Ok(self.task_dir(task_id)?.join("attempts"))
    }

    // --- definitions ----------------------------------------------------------

    /// Persists a new task. Refuses to overwrite an existing id.
    pub fn create(&self, definition: TaskDefinition) -> Result<TaskDefinition, KeresError> {
        let path = self.task_file(&definition.id)?;
        if path.exists() {
            return Err(KeresError::task_invalid(format!(
                "a task with id {} already exists",
                definition.id
            )));
        }
        self.write_definition(&definition)?;
        Ok(definition)
    }

    /// Upsert used for edits and lifecycle transitions. Refuses to write
    /// when the task file is gone (TASK_NOT_FOUND): background paths — the
    /// scheduler scan, attempt teardown — work from definitions snapshotted
    /// before a delete, and saving one must never resurrect the deleted
    /// task as a ghost row (`atomic_write` would recreate the directory).
    pub fn save(&self, mut definition: TaskDefinition) -> Result<TaskDefinition, KeresError> {
        definition.schema_version = TASK_SCHEMA_VERSION;
        let path = self.task_file(&definition.id)?;
        if !path.exists() {
            return Err(KeresError::task_not_found(&definition.id));
        }
        self.write_definition(&definition)?;
        Ok(definition)
    }

    fn write_definition(&self, definition: &TaskDefinition) -> Result<(), KeresError> {
        let path = self.task_file(&definition.id)?;
        let bytes = serde_json::to_vec_pretty(definition)
            .map_err(|error| KeresError::storage(error.to_string()))?;
        atomic_write(&path, &bytes).map_err(|error| error.with_context("saving task definition"))
    }

    pub fn load(&self, task_id: &str) -> Result<TaskDefinition, KeresError> {
        let path = self.task_file(task_id)?;
        if !path.exists() {
            return Err(KeresError::task_not_found(task_id));
        }
        let bytes = std::fs::read(&path)
            .map_err(|error| KeresError::io(format!("reading {task_id} definition"), error))?;
        let definition =
            serde_json::from_slice::<TaskDefinition>(strip_bom(&bytes)).map_err(|error| {
                KeresError::task_data_corrupted(error.to_string())
                    .with_context(format!("task {task_id}"))
            })?;
        definition
            .check_schema()
            .map_err(|error| error.with_context(format!("task {task_id}")))?;
        Ok(definition)
    }

    /// All definitions oldest-first by creation time; corrupt entries sort
    /// last instead of failing the whole listing.
    pub fn list(&self) -> Result<Vec<TaskDefinition>, KeresError> {
        if !self.tasks_dir.exists() {
            return Ok(Vec::new());
        }
        let mut tasks = Vec::new();
        for entry in std::fs::read_dir(&self.tasks_dir)
            .map_err(|error| KeresError::io("listing tasks directory", error))?
        {
            let entry =
                entry.map_err(|error| KeresError::io("reading tasks directory entry", error))?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            match std::fs::read(path.join("task.json"))
                .map_err(|error| KeresError::io("reading task file", error))
                .and_then(|bytes| {
                    let definition = serde_json::from_slice::<TaskDefinition>(strip_bom(&bytes))
                        .map_err(|error| KeresError::task_data_corrupted(error.to_string()))?;
                    definition.check_schema()?;
                    Ok(definition)
                }) {
                Ok(definition) => tasks.push(definition),
                Err(error) => {
                    log::warn!("skipping unreadable task directory: {error}");
                }
            }
        }
        tasks.sort_by_key(|task| task.created_at_ms);
        Ok(tasks)
    }

    /// Removes the task directory including its attempt history. Callers own
    /// authorization and refuse deletion of running/queued tasks.
    pub fn delete(&self, task_id: &str) -> Result<(), KeresError> {
        let dir = self.task_dir(task_id)?;
        if !dir.exists() {
            return Err(KeresError::task_not_found(task_id));
        }
        std::fs::remove_dir_all(&dir)
            .map_err(|error| KeresError::io(format!("deleting task {task_id}"), error))
    }

    // --- attempts ---------------------------------------------------------------

    pub fn save_attempt(&self, record: &AttemptRecord) -> Result<(), KeresError> {
        let dir = self.attempts_dir(&record.task_id)?;
        std::fs::create_dir_all(&dir)
            .map_err(|error| KeresError::io("creating attempts directory", error))?;
        let path = dir.join(format!("{}.json", record.attempt_id));
        let bytes = serde_json::to_vec_pretty(record)
            .map_err(|error| KeresError::storage(error.to_string()))?;
        atomic_write(&path, &bytes).map_err(|error| error.with_context("saving task attempt"))
    }

    pub fn load_attempt(
        &self,
        task_id: &str,
        attempt_id: &str,
    ) -> Result<AttemptRecord, KeresError> {
        let path = self
            .attempts_dir(task_id)?
            .join(format!("{attempt_id}.json"));
        if !path.exists() {
            return Err(KeresError::task_attempt_not_found(attempt_id));
        }
        let bytes = std::fs::read(&path)
            .map_err(|error| KeresError::io(format!("reading attempt {attempt_id}"), error))?;
        serde_json::from_slice::<AttemptRecord>(strip_bom(&bytes)).map_err(|error| {
            KeresError::task_data_corrupted(error.to_string())
                .with_context(format!("attempt {attempt_id}"))
        })
    }

    /// Attempts newest first; torn/corrupt files are skipped with a warning.
    pub fn list_attempts(&self, task_id: &str) -> Result<Vec<AttemptRecord>, KeresError> {
        let dir = self.attempts_dir(task_id)?;
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut attempts = Vec::new();
        for entry in
            std::fs::read_dir(&dir).map_err(|error| KeresError::io("listing attempts", error))?
        {
            let entry = entry.map_err(|error| KeresError::io("reading attempts entry", error))?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            match std::fs::read(&path)
                .map_err(|error| KeresError::io("reading attempt file", error))
                .and_then(|bytes| {
                    serde_json::from_slice::<AttemptRecord>(strip_bom(&bytes))
                        .map_err(|error| KeresError::task_data_corrupted(error.to_string()))
                }) {
                Ok(record) => attempts.push(record),
                Err(error) => {
                    log::warn!(
                        "skipping unreadable attempt file {}: {error}",
                        path.display()
                    );
                }
            }
        }
        attempts.sort_by_key(|attempt| std::cmp::Reverse(attempt.attempt_number));
        Ok(attempts)
    }
}

/// Task ids are directory names — strict charset keeps them traversal-proof,
/// exactly like agent/profile ids. Shared with the delivery store, which
/// nests under the same task directories.
pub(crate) fn validate_task_id(id: &str) -> Result<(), KeresError> {
    if id.is_empty() || id.len() > 64 {
        return Err(KeresError::invalid_argument("invalid task id"));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err(KeresError::invalid_argument("invalid task id"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::model::{
        AttemptStatus, ExecutionTarget, OutputPolicy, TaskConstraints, TaskPriority,
        TaskRetryPolicy, TaskStatus,
    };

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "keres-task-store-{label}-{}-{unique}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample(id: &str) -> TaskDefinition {
        TaskDefinition {
            id: id.to_string(),
            name: "Research".into(),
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
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        }
    }

    #[test]
    fn create_load_round_trip_and_duplicate_refusal() {
        let temp = TempDir::new("roundtrip");
        let store = TaskStore::new(temp.0.clone());
        store.create(sample("task_a")).unwrap();
        assert!(store.create(sample("task_a")).is_err());
        let loaded = store.load("task_a").unwrap();
        assert_eq!(loaded.name, "Research");
        assert_eq!(loaded.schema_version, TASK_SCHEMA_VERSION);
    }

    #[test]
    fn load_missing_is_structured_error() {
        let temp = TempDir::new("missing");
        let store = TaskStore::new(temp.0.clone());
        let error = store.load("task_nope").unwrap_err();
        assert_eq!(error.code, "TASK_NOT_FOUND");
    }

    #[test]
    fn bom_prefixed_task_definition_still_loads() {
        let temp = TempDir::new("bom");
        let store = TaskStore::new(temp.0.clone());
        store.create(sample("task_bom")).unwrap();
        let path = store.task_file("task_bom").unwrap();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(&std::fs::read(&path).unwrap());
        std::fs::write(&path, bytes).unwrap();

        let loaded = store.load("task_bom").unwrap();
        assert_eq!(loaded.name, "Research");
        assert_eq!(store.list().unwrap().len(), 1);
    }

    #[test]
    fn list_sorts_by_creation_and_skips_corrupt_entries() {
        let temp = TempDir::new("list");
        let store = TaskStore::new(temp.0.clone());
        let mut late = sample("task_late");
        late.created_at_ms = 5_000;
        let mut early = sample("task_early");
        early.created_at_ms = 500;
        store.create(late).unwrap();
        store.create(early).unwrap();
        // Corrupt sibling directory is skipped, not fatal.
        let bad = temp.0.join("task_bad");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("task.json"), b"{ not json").unwrap();

        let listed = store.list().unwrap();
        let ids: Vec<String> = listed.into_iter().map(|task| task.id).collect();
        assert_eq!(ids, vec!["task_early".to_string(), "task_late".to_string()]);
    }

    #[test]
    fn hostile_ids_are_refused_before_touching_the_filesystem() {
        let temp = TempDir::new("ids");
        let store = TaskStore::new(temp.0.clone());
        for hostile in ["../escape", "..", "TASK_UPPER", "", "with space", "a/b"] {
            assert!(store.load(hostile).is_err(), "{hostile} must be refused");
        }
        // Nothing escaped the tasks root.
        let entries: Vec<_> = std::fs::read_dir(&temp.0).unwrap().collect();
        assert!(entries.is_empty());
    }

    #[test]
    fn attempts_persist_newest_first_with_torn_tolerance() {
        let temp = TempDir::new("attempts");
        let store = TaskStore::new(temp.0.clone());
        store.create(sample("task_a")).unwrap();

        let mut first = crate::tasks::model::AttemptRecord {
            attempt_id: "att_1".into(),
            task_id: "task_a".into(),
            task_version: 1,
            attempt_number: 1,
            agent_id: "agent_1".into(),
            agent_execution_id: Some("exec_1".into()),
            prompt: "p".into(),
            trigger: None,
            status: AttemptStatus::Failed,
            queued_at_ms: 10,
            started_at_ms: Some(11),
            finished_at_ms: Some(12),
            error: None,
            result_summary: None,
            run_log: Vec::new(),
            usage: crate::agent::model::ModelUsage::default(),
            model: String::new(),
            provider: String::new(),
            cost_micro_usd: None,
            cost_exact: true,
        };
        let second = crate::tasks::model::AttemptRecord {
            attempt_id: "att_2".into(),
            attempt_number: 2,
            queued_at_ms: 20,
            status: AttemptStatus::Completed,
            result_summary: Some("done".into()),
            ..first.clone()
        };
        first.status = AttemptStatus::Completed;
        store.save_attempt(&first).unwrap();
        store.save_attempt(&second).unwrap();

        let listed = store.list_attempts("task_a").unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].attempt_number, 2);

        let loaded = store.load_attempt("task_a", "att_1").unwrap();
        assert_eq!(loaded.agent_execution_id, Some("exec_1".to_string()));

        // Torn file tolerated on list.
        std::fs::write(
            temp.0.join("task_a").join("attempts").join("att_x.json"),
            b"{torn",
        )
        .unwrap();
        assert_eq!(store.list_attempts("task_a").unwrap().len(), 2);
        // Missing attempts are structured errors.
        assert_eq!(
            store.load_attempt("task_a", "att_404").unwrap_err().code,
            "TASK_ATTEMPT_NOT_FOUND"
        );
    }

    #[test]
    fn delete_removes_history_too() {
        let temp = TempDir::new("delete");
        let store = TaskStore::new(temp.0.clone());
        store.create(sample("task_a")).unwrap();
        store
            .save_attempt(&crate::tasks::model::AttemptRecord {
                attempt_id: "att_1".into(),
                task_id: "task_a".into(),
                task_version: 1,
                attempt_number: 1,
                agent_id: "agent_1".into(),
                agent_execution_id: None,
                prompt: "p".into(),
                trigger: None,
                status: AttemptStatus::Completed,
                queued_at_ms: 10,
                started_at_ms: None,
                finished_at_ms: Some(12),
                error: None,
                result_summary: None,
                run_log: Vec::new(),
                usage: crate::agent::model::ModelUsage::default(),
                model: String::new(),
                provider: String::new(),
                cost_micro_usd: None,
                cost_exact: true,
            })
            .unwrap();
        store.delete("task_a").unwrap();
        assert!(store.load("task_a").is_err());
        assert!(store.list_attempts("task_a").unwrap().is_empty());
        assert_eq!(store.delete("task_a").unwrap_err().code, "TASK_NOT_FOUND");
    }

    #[test]
    fn save_after_delete_refuses_instead_of_resurrecting() {
        let temp = TempDir::new("no-resurrect");
        let store = TaskStore::new(temp.0.clone());
        let stale = store.create(sample("task_a")).unwrap();
        store.delete("task_a").unwrap();
        // A stale in-memory snapshot (scheduler scan, attempt teardown)
        // must never recreate the directory as a ghost row.
        assert_eq!(store.save(stale).unwrap_err().code, "TASK_NOT_FOUND");
        assert!(!temp.0.join("task_a").exists());
        assert!(store.list().unwrap().is_empty());
    }
}
