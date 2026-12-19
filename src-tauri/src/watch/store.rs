//! Per-task watch runtime state (never part of the portable task definition).

use std::path::{Path, PathBuf};

use crate::errors::KeresError;
use crate::storage::atomic_write;
use crate::watch::model::WatchState;

const STATE_FILE: &str = "watch_state.json";

#[derive(Clone)]
pub struct WatchStore {
    tasks_dir: PathBuf,
}

impl WatchStore {
    pub fn new(tasks_dir: PathBuf) -> Self {
        Self { tasks_dir }
    }

    fn state_path(&self, task_id: &str) -> PathBuf {
        self.tasks_dir.join(task_id).join(STATE_FILE)
    }

    pub fn save(&self, state: &WatchState) -> Result<(), KeresError> {
        if !is_safe_id(&state.task_id) {
            return Err(KeresError::invalid_argument("invalid watch task id"));
        }
        let path = self.state_path(&state.task_id);
        let bytes = serde_json::to_vec_pretty(state).map_err(|error| {
            KeresError::storage(format!("watch state serialization failed: {error}"))
        })?;
        atomic_write(&path, &bytes)
    }

    pub fn load(&self, task_id: &str) -> Option<WatchState> {
        if !is_safe_id(task_id) {
            return None;
        }
        let bytes = std::fs::read(self.state_path(task_id)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn delete(&self, task_id: &str) -> Result<(), KeresError> {
        if !is_safe_id(task_id) {
            return Ok(());
        }
        let path = self.state_path(task_id);
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|error| KeresError::io("unable to remove watch state", error))?;
        }
        Ok(())
    }

    pub fn list(&self) -> Vec<WatchState> {
        let Ok(entries) = std::fs::read_dir(&self.tasks_dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let Some(task_id) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if let Some(state) = self.load(&task_id) {
                out.push(state);
            }
        }
        out
    }
}

fn is_safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
        && !Path::new(value).is_absolute()
}
