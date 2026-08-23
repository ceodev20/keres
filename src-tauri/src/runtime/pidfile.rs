//! PID records for Keres-spawned browser processes (Stage 15).
//!
//! After a successful spawn each provider writes one small JSON record into
//! its engine-owned scratch root: `<runtime_dir>/<engine>/scratch/<id>.pid.json`.
//! The record is removed on normal cleanup. If the Keres process dies hard,
//! surviving records are the input for the startup orphan sweep
//! ([`crate::runtime::orphan`]).
//!
//! The files live only in Keres-managed directories and contain no secrets:
//! ids, the pid, and the binary image name used for ownership validation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::model::{now_millis, Engine};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PidRecord {
    pub runtime_id: String,
    pub engine: Engine,
    pub profile_id: Option<String>,
    pub pid: u32,
    /// Image name of the spawned executable (e.g. `chrome.exe`). The sweep
    /// refuses to act when a live process at this pid does not match.
    pub image_name: String,
    pub created_at_ms: u64,
}

impl PidRecord {
    pub fn new(
        runtime_id: &str,
        engine: Engine,
        profile_id: Option<&str>,
        pid: u32,
        exe_path: &Path,
    ) -> Self {
        Self {
            runtime_id: runtime_id.to_string(),
            engine,
            profile_id: profile_id.map(str::to_string),
            pid,
            image_name: exe_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            created_at_ms: now_millis(),
        }
    }
}

fn record_path(dir: &Path, runtime_id: &str) -> PathBuf {
    dir.join(format!("{runtime_id}.pid.json"))
}

/// Writes (or overwrites) the PID record for a runtime.
pub fn write(dir: &Path, record: &PidRecord) -> Result<PathBuf, KeresError> {
    std::fs::create_dir_all(dir)
        .map_err(|error| KeresError::io(format!("create pid-file dir {}", dir.display()), error))?;
    let path = record_path(dir, &record.runtime_id);
    let temp = dir.join(format!(
        "{}.pid.json.{}",
        record.runtime_id,
        std::process::id()
    ));
    let body = serde_json::to_vec_pretty(record)
        .map_err(|error| KeresError::io("serialize pid record", error))?;
    std::fs::write(&temp, body)
        .map_err(|error| KeresError::io(format!("write pid file {}", temp.display()), error))?;
    std::fs::rename(&temp, &path)
        .map_err(|error| KeresError::io(format!("publish pid file {}", path.display()), error))?;
    Ok(path)
}

/// Loads every parseable record in `dir`. Corrupt files are reported as
/// `(path, None)` so the sweep can clean them without guessing their contents.
pub fn read_all(dir: &Path) -> Vec<(PathBuf, Option<PidRecord>)> {
    let mut records = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return records;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let parsed = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<PidRecord>(&bytes).ok());
        records.push((path, parsed));
    }
    records.sort_by(|a, b| a.0.cmp(&b.0));
    records
}

/// Removes the PID record of a runtime (normal stop/cleanup path).
pub fn remove(dir: &Path, runtime_id: &str) {
    let path = record_path(dir, runtime_id);
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => log::warn!("unable to remove pid file {}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_round_trips_through_disk() {
        let temp = tempfile::tempdir().unwrap();
        let record = PidRecord::new(
            "rt_1",
            Engine::Chromium,
            Some("profile_1"),
            4242,
            Path::new("C:/browsers/chrome.exe"),
        );
        write(temp.path(), &record).unwrap();
        let all = read_all(temp.path());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].1.as_ref().unwrap(), &record);
        remove(temp.path(), "rt_1");
        assert!(read_all(temp.path()).is_empty());
    }

    #[test]
    fn corrupt_records_are_surfaced_for_cleanup() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("rt_bad.pid.json"), "garbage{").unwrap();
        let all = read_all(temp.path());
        assert_eq!(all.len(), 1);
        assert!(all[0].1.is_none(), "corrupt record must parse to None");
    }

    #[test]
    fn missing_directory_reads_empty() {
        let temp = tempfile::tempdir().unwrap();
        assert!(read_all(&temp.path().join("nope")).is_empty());
    }

    #[test]
    fn image_name_is_extracted_from_exe_path() {
        let record = PidRecord::new(
            "rt_2",
            Engine::Camoufox,
            None,
            7,
            Path::new("/opt/camoufox/camoufox.exe"),
        );
        assert_eq!(record.image_name, "camoufox.exe");
    }

    #[test]
    fn write_creates_missing_directories() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("nested").join("scratch");
        let record = PidRecord::new("rt_3", Engine::Gecko, None, 9, Path::new("firefox.exe"));
        write(&dir, &record).unwrap();
        assert!(dir.join("rt_3.pid.json").exists());
    }
}
