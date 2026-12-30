//! Persisted structured replay traces (sanitized JSONL).
//!
//! Traces are a bounded, structural view of a replay: event kind, step
//! position, status, duration and an allowlisted human summary derived from
//! `scheduled_run_log_line`. Page content, form values, prompts, AI answers,
//! cookies and full URLs are never written here.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use crate::errors::KeresError;

pub const TRACE_SCHEMA_VERSION: u32 = 1;
pub const MAX_TRACE_LINES: usize = 500;

fn safe_execution_id(execution_id: &str) -> Result<&str, KeresError> {
    if execution_id.is_empty()
        || execution_id.len() > 80
        || !execution_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(KeresError::invalid_argument("invalid trace execution id"));
    }
    Ok(execution_id)
}

pub fn trace_path(tasks_dir: &Path, execution_id: &str) -> Result<PathBuf, KeresError> {
    let id = safe_execution_id(execution_id)?;
    Ok(tasks_dir.join("traces").join(format!("{id}.trace.jsonl")))
}

/// Appends one sanitized trace event. Failures are logged by callers and never
/// fail the replay itself.
pub fn append_event(
    tasks_dir: &Path,
    execution_id: &str,
    seq: &AtomicU64,
    mut event: Value,
) -> std::io::Result<u64> {
    let path = trace_path(tasks_dir, execution_id)
        .map_err(|error| std::io::Error::other(error.message))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let seq_no = seq.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(object) = event.as_object_mut() {
        object.insert("schemaVersion".to_string(), json!(TRACE_SCHEMA_VERSION));
        object.insert("seq".to_string(), json!(seq_no));
        object.insert("traceId".to_string(), json!(execution_id));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let line = serde_json::to_vec(&event).map_err(std::io::Error::other)?;
    file.write_all(&line)?;
    file.write_all(b"\n")?;
    Ok(seq_no)
}

/// Reads a bounded, ordered trace. Missing trace files return an empty list
/// (legacy attempts predate tracing); malformed trailing lines are tolerated.
pub fn read_trace(
    tasks_dir: &Path,
    execution_id: &str,
    limit: usize,
    after_seq: u64,
) -> Result<Value, KeresError> {
    let path = trace_path(tasks_dir, execution_id)?;
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(json!({
                "executionId": execution_id,
                "events": [],
                "returned": 0,
                "truncated": false,
                "missing": true,
            }))
        }
        Err(error) => {
            return Err(
                KeresError::storage("unable to read replay trace").with_context(error.to_string())
            )
        }
    };
    let limit = limit.clamp(1, MAX_TRACE_LINES);
    let text = String::from_utf8_lossy(&bytes);
    let mut events = Vec::new();
    let mut truncated = false;
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let seq = value.get("seq").and_then(Value::as_u64).unwrap_or(0);
        if seq <= after_seq {
            continue;
        }
        if events.len() >= limit {
            truncated = true;
            break;
        }
        events.push(value);
    }
    Ok(json!({
        "executionId": execution_id,
        "events": events,
        "returned": events.len(),
        "truncated": truncated,
        "missing": false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_is_bounded_and_tolerates_bad_lines() {
        let temp = tempfile::tempdir().unwrap();
        let seq = AtomicU64::new(0);
        append_event(
            temp.path(),
            "hrexec_test",
            &seq,
            json!({"kind":"run_started"}),
        )
        .unwrap();
        append_event(
            temp.path(),
            "hrexec_test",
            &seq,
            json!({"kind":"step_finished","stepSeq":1}),
        )
        .unwrap();
        let path = trace_path(temp.path(), "hrexec_test").unwrap();
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        file.write_all(b"{not json\n").unwrap();
        let read = read_trace(temp.path(), "hrexec_test", 1, 0).unwrap();
        assert_eq!(read["events"].as_array().unwrap().len(), 1);
        assert_eq!(read["truncated"], true);
        let after = read_trace(temp.path(), "hrexec_test", 10, 1).unwrap();
        assert_eq!(after["events"].as_array().unwrap().len(), 1);
    }
}
