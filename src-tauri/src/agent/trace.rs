//! Execution traces (Stage 20, ADR-020 D4).
//!
//! One JSONL file per execution under
//! `<data>/agents/<id>/executions/<execution_id>.trace.jsonl`, appended as
//! events happen so a crash leaves a *partial* record of what actually
//! occurred instead of nothing. Sanitization is structural: [`TraceEvent`]
//! has no field capable of holding prompts, page content, or credentials —
//! only identifiers, kinds, statuses, durations, and error codes.
//!
//! Reads are tolerant: a torn trailing line (crash mid-write) is skipped and
//! counted, never fatal.

use serde::{Deserialize, Serialize};

/// One sanitized trace event. `kind` values: `started`, `phase`,
/// `observation`, `model_completed`, `tool_requested`,
/// `tool_completed`, `tool_failed`, `recovery_started`,
/// `recovery_completed`, `finished`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceEvent {
    /// Monotonic sequence within one execution's trace.
    pub seq: u64,
    pub ts_ms: u64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Non-error target reference (e.g. a memory item id) for events that
    /// point at a stored object. Still metadata-only — never content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
}

impl TraceEvent {
    pub fn new(seq: u64, kind: &str) -> Self {
        Self {
            seq,
            ts_ms: crate::runtime::model::now_millis(),
            kind: kind.to_string(),
            phase: None,
            tool: None,
            status: None,
            duration_ms: None,
            error_code: None,
            target_id: None,
        }
    }

    pub fn with_target(mut self, target_id: &str) -> Self {
        self.target_id = Some(target_id.to_string());
        self
    }

    pub fn with_phase(mut self, phase: &str) -> Self {
        self.phase = Some(phase.to_string());
        self
    }

    pub fn with_tool(mut self, tool: &str) -> Self {
        self.tool = Some(tool.to_string());
        self
    }

    pub fn with_status(mut self, status: &str) -> Self {
        self.status = Some(status.to_string());
        self
    }

    pub fn with_duration(mut self, duration_ms: u64) -> Self {
        self.duration_ms = Some(duration_ms);
        self
    }

    pub fn with_error(mut self, code: &str) -> Self {
        self.error_code = Some(code.to_string());
        self
    }

    pub fn to_line(&self) -> String {
        // Serialization is infallible for this plain-data struct; the unwrap
        // guards against future field types breaking that invariant.
        serde_json::to_string(self).expect("trace event serializes")
    }
}

/// Parses a full trace file body. Returns the well-formed prefix plus how
/// many lines were skipped as torn/unreadable (expected only after a crash).
pub fn parse_trace_lines(body: &str) -> (Vec<TraceEvent>, usize) {
    let mut events = Vec::new();
    let mut skipped = 0usize;
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<TraceEvent>(line) {
            Ok(event) => events.push(event),
            Err(_) => skipped += 1,
        }
    }
    (events, skipped)
}

/// Append-only writer for one execution's trace file. Sequence numbers are
/// assigned here so callers cannot produce duplicates. Appends are
/// best-effort: a write failure is logged and dropped because observability
/// must never fail (or slow down) a run.
pub struct TraceWriter {
    file: std::fs::File,
    next_seq: u64,
}

impl TraceWriter {
    /// Creates (or appends to) the trace file at `path`, creating parent
    /// directories as needed.
    pub fn create(path: std::path::PathBuf) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        Ok(Self { file, next_seq: 0 })
    }

    pub fn append(&mut self, event: &mut TraceEvent) {
        event.seq = self.next_seq;
        self.next_seq += 1;
        use std::io::Write;
        let mut line = event.to_line();
        line.push('\n');
        // Write + explicit flush keeps each line atomic enough for tolerant
        // readers even under an abrupt process exit.
        if let Err(error) = self
            .file
            .write_all(line.as_bytes())
            .and_then(|()| self.file.flush())
        {
            log::warn!("agent trace append failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_serializes_camel_case_with_optional_fields_omitted() {
        let event = TraceEvent::new(3, "tool_completed")
            .with_tool("navigate")
            .with_status("completed")
            .with_duration(120);
        let value: serde_json::Value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["kind"], "tool_completed");
        assert_eq!(value["tool"], "navigate");
        assert_eq!(value["durationMs"], 120);
        assert!(value.get("phase").is_none());
        assert!(value.get("errorCode").is_none());
    }

    #[test]
    fn round_trip_preserves_all_fields() {
        let event = TraceEvent::new(1, "started").with_phase("initializing");
        let line = event.to_line();
        let parsed: TraceEvent = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed, event);
    }

    #[test]
    fn torn_lines_are_skipped_and_counted_not_fatal() {
        let good = TraceEvent::new(1, "phase").with_phase("running").to_line();
        let body = format!("{good}\n{{torn\n\n{good}\n");
        let (events, skipped) = parse_trace_lines(&body);
        assert_eq!(events.len(), 2);
        assert_eq!(skipped, 1);
    }

    #[test]
    fn no_field_carries_free_page_or_prompt_content_by_design() {
        // The struct's fields are enumerated here deliberately: adding a
        // free-text payload field must update this test.
        let json = serde_json::to_value(TraceEvent::new(0, "observation")).unwrap();
        let allowed = [
            "seq",
            "tsMs",
            "kind",
            "phase",
            "tool",
            "status",
            "durationMs",
            "errorCode",
            "targetId",
        ];
        for key in json.as_object().unwrap().keys() {
            assert!(
                allowed.contains(&key.as_str()),
                "unexpected trace field {key}"
            );
        }
    }

    #[test]
    fn writer_assigns_monotonic_sequence_numbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("exec_x.trace.jsonl");
        let mut writer = TraceWriter::create(path.clone()).unwrap();
        writer.append(&mut TraceEvent::new(99, "started"));
        writer.append(&mut TraceEvent::new(99, "phase"));
        let (events, skipped) = parse_trace_lines(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(skipped, 0);
        assert_eq!(
            events.iter().map(|event| event.seq).collect::<Vec<_>>(),
            vec![0, 1]
        );
    }
}
