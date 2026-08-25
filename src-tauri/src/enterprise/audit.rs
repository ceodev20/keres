//! Enterprise audit log (Stage 18).
//!
//! Enterprise actions must generate structured, machine-readable audit
//! events representing the *actual outcome* (stage18.md §20/§52). The store
//! is append-only JSONL under `<data_dir>/enterprise/audit/`:
//!
//! ```text
//! audit/
//! └── events-20260824.jsonl     one JSON object per line
//! ```
//!
//! Rules:
//! - Sensitive values never enter an audit event. Metadata keys matching the
//!   cross-language `SENSITIVE_KEYS` contract are dropped before writing.
//! - Rotation: a new file per UTC day; when a day's file exceeds
//!   `max_file_bytes`, a numbered sibling (`-1`, `-2`, …) continues it.
//! - Retention: only the newest `retention_files` files are kept; older
//!   files are pruned after successful appends.
//! - Reads tolerate a torn trailing line (a crash mid-append) by skipping
//!   malformed lines and reporting how many were skipped.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

/// Upper bound for a single query page. The UI never needs more, and a hard
/// cap keeps IPC responses bounded.
pub const AUDIT_QUERY_MAX_LIMIT: u32 = 500;
const DEFAULT_MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const DEFAULT_RETENTION_FILES: usize = 30;

static EVENT_COUNTER: AtomicU64 = AtomicU64::new(0);

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn next_event_id(timestamp_ms: u64) -> String {
    let counter = EVENT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("evt_{timestamp_ms}_{counter}")
}

/// What actually happened (stage18.md §52: the event represents the actual
/// outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditResult {
    Allowed,
    Denied,
    Failed,
}

/// One structured audit event (stage18.md §21). Never contains sensitive
/// values — metadata is filtered on write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    pub event_id: String,
    pub timestamp_ms: u64,
    pub organization_id: String,
    #[serde(default)]
    pub workspace_id: Option<String>,
    pub actor_id: String,
    #[serde(default)]
    pub resource_type: Option<String>,
    #[serde(default)]
    pub resource_id: Option<String>,
    /// The permission-style action name (`profile.launch`, `policy.set`…).
    pub action: String,
    pub result: AuditResult,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub metadata: serde_json::Map<String, serde_json::Value>,
}

impl AuditEvent {
    /// Builds an event stamped now. Metadata passes through
    /// [`sanitize_metadata`] — callers cannot accidentally persist secrets.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        organization_id: &str,
        workspace_id: Option<&str>,
        actor_id: &str,
        resource_type: Option<&str>,
        resource_id: Option<&str>,
        action: &str,
        result: AuditResult,
        metadata: serde_json::Map<String, serde_json::Value>,
    ) -> Self {
        let timestamp_ms = now_millis();
        Self {
            event_id: next_event_id(timestamp_ms),
            timestamp_ms,
            organization_id: organization_id.to_string(),
            workspace_id: workspace_id.map(str::to_string),
            actor_id: actor_id.to_string(),
            resource_type: resource_type.map(str::to_string),
            resource_id: resource_id.map(str::to_string),
            action: action.to_string(),
            result,
            request_id: None,
            metadata: sanitize_metadata(metadata),
        }
    }
}

/// Drops any metadata entry whose key matches the shared sensitive-key list
/// (the same cross-language contract as log redaction). Matching is
/// case-insensitive; removal uses each entry's original key.
pub fn sanitize_metadata(
    mut metadata: serde_json::Map<String, serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    let sensitive_hits: Vec<String> = metadata
        .keys()
        .filter(|key| {
            let lowered = key.to_lowercase();
            crate::logging::SENSITIVE_KEYS
                .iter()
                .any(|sensitive| lowered.contains(sensitive))
        })
        .cloned()
        .collect();
    for key in sensitive_hits {
        metadata.remove(&key);
    }
    metadata
}

/// Filter + pagination for [`AuditStore::query`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AuditQuery {
    pub resource_type: Option<String>,
    /// Prefix match, so `"profile."` returns every profile action.
    pub action_prefix: Option<String>,
    pub result: Option<AuditResult>,
    /// Clamped to [`AUDIT_QUERY_MAX_LIMIT`]; default 100.
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditPage {
    pub events: Vec<AuditEvent>,
    /// Malformed lines skipped while reading (torn trailing writes).
    pub skipped_malformed: u32,
    /// True when more matching events exist beyond this page.
    pub has_more: bool,
}

/// Append-only JSONL audit store with daily rotation, size rollover, and
/// retention pruning.
pub struct AuditStore {
    dir: PathBuf,
    max_file_bytes: u64,
    retention_files: usize,
}

impl AuditStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            retention_files: DEFAULT_RETENTION_FILES,
        }
    }

    /// Test constructor with tiny bounds so rotation and retention are
    /// exercised hermetically.
    #[cfg(test)]
    pub fn with_limits(dir: PathBuf, max_file_bytes: u64, retention_files: usize) -> Self {
        Self {
            dir,
            max_file_bytes,
            retention_files,
        }
    }

    fn file_stem(&self, date_stamp: &str) -> String {
        format!("events-{date_stamp}")
    }

    /// Appends one event. Creates the directory on first use.
    pub fn append(&self, event: &AuditEvent) -> Result<(), KeresError> {
        let date_stamp = utc_date_stamp(event.timestamp_ms);
        let stem = self.file_stem(&date_stamp);
        std::fs::create_dir_all(&self.dir).map_err(|error| {
            KeresError::audit_write_failed("unable to create the audit directory")
                .with_context(error.to_string())
        })?;

        // Pick the active segment for today: base file unless it already
        // exceeds the size cap, then the highest numbered continuation.
        let mut path = self.dir.join(format!("{stem}.jsonl"));
        if path.exists() && file_len(&path)? >= self.max_file_bytes {
            let mut index = 1u32;
            loop {
                let candidate = self.dir.join(format!("{stem}-{index}.jsonl"));
                if !candidate.exists() || file_len(&candidate)? < self.max_file_bytes {
                    path = candidate;
                    break;
                }
                index += 1;
            }
        }

        let line = serde_json::to_string(event)
            .map_err(|error| KeresError::audit_write_failed(error.to_string()))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|error| {
                KeresError::audit_write_failed("unable to open the audit file")
                    .with_context(error.to_string())
            })?;
        writeln!(file, "{line}").map_err(|error| {
            KeresError::audit_write_failed("unable to append the audit event")
                .with_context(error.to_string())
        })?;

        self.prune_old_segments(&stem)?;
        Ok(())
    }

    /// Removes dated segments beyond the retention window (oldest dates
    /// first). Date stamps sort lexicographically, so the current day is
    /// always the newest and is never pruned. Only called after a
    /// successful append.
    fn prune_old_segments(&self, _current_stem: &str) -> Result<(), KeresError> {
        let mut segments: Vec<PathBuf> = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension().and_then(|ext| ext.to_str()) == Some("jsonl")
                        && path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with("events-"))
                })
                .collect(),
            Err(_) => return Ok(()), // nothing stored yet
        };
        if segments.len() <= self.retention_files {
            return Ok(());
        }
        segments.sort();
        let excess = segments.len() - self.retention_files;
        for path in segments.into_iter().take(excess) {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    /// Queries events, newest file first, oldest-first within each file is
    /// preserved but pages are taken from the end (most recent wins).
    /// Pagination is stable for append-only logs read between appends.
    pub fn query(&self, filter: &AuditQuery) -> Result<AuditPage, KeresError> {
        let limit = filter.limit.unwrap_or(100).clamp(1, AUDIT_QUERY_MAX_LIMIT) as usize;
        let offset = filter.offset as usize;

        let mut paths: Vec<PathBuf> = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("jsonl"))
                .collect(),
            Err(_) => {
                return Ok(AuditPage {
                    events: Vec::new(),
                    skipped_malformed: 0,
                    has_more: false,
                });
            }
        };
        paths.sort();
        paths.reverse(); // newest date first

        let mut matched_rev: Vec<AuditEvent> = Vec::new();
        let mut skipped: u32 = 0;
        'files: for path in &paths {
            let file = match std::fs::File::open(path) {
                Ok(file) => file,
                Err(_) => continue,
            };
            let mut lines: Vec<String> = Vec::new();
            let reader = std::io::BufReader::new(file);
            for line in reader.lines() {
                match line {
                    Ok(line) => lines.push(line),
                    Err(_) => break 'files,
                }
            }
            // Reverse within the file too: most recent lines first.
            for line in lines.iter().rev() {
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(event) = serde_json::from_str::<AuditEvent>(line) else {
                    skipped += 1;
                    continue;
                };
                if !matches_filter(filter, &event) {
                    continue;
                }
                matched_rev.push(event);
            }
        }

        let page: Vec<AuditEvent> = matched_rev
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect();
        let has_more = matched_rev.len() > offset + limit;
        Ok(AuditPage {
            events: page,
            skipped_malformed: skipped,
            has_more,
        })
    }
}

fn matches_filter(filter: &AuditQuery, event: &AuditEvent) -> bool {
    if let Some(kind) = &filter.resource_type {
        if event.resource_type.as_deref() != Some(kind.as_str()) {
            return false;
        }
    }
    if let Some(prefix) = &filter.action_prefix {
        if !event.action.starts_with(prefix.as_str()) {
            return false;
        }
    }
    if let Some(result) = filter.result {
        if event.result != result {
            return false;
        }
    }
    true
}

fn file_len(path: &std::path::Path) -> Result<u64, KeresError> {
    std::fs::metadata(path)
        .map(|meta| meta.len())
        .map_err(|error| {
            KeresError::audit_write_failed("unable to inspect the audit file")
                .with_context(error.to_string())
        })
}

/// Formats a millisecond timestamp as a UTC `YYYYMMDD` stamp used for
/// rotation. Std-only civil-date conversion (Howard Hinnant's algorithm).
pub fn utc_date_stamp(timestamp_ms: u64) -> String {
    let days = timestamp_ms / 86_400_000;
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}{month:02}{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::model::{LOCAL_USER_ID, PERSONAL_ORG_ID};

    fn event(timestamp_ms: u64, action: &str) -> AuditEvent {
        AuditEvent {
            event_id: format!("evt_{timestamp_ms}_test"),
            timestamp_ms,
            organization_id: PERSONAL_ORG_ID.to_string(),
            workspace_id: None,
            actor_id: LOCAL_USER_ID.to_string(),
            resource_type: Some("profile".to_string()),
            resource_id: Some("profile_1".to_string()),
            action: action.to_string(),
            result: AuditResult::Allowed,
            request_id: None,
            metadata: serde_json::Map::new(),
        }
    }

    #[test]
    fn date_stamp_matches_known_utc_days() {
        // 1970-01-01
        assert_eq!(utc_date_stamp(0), "19700101");
        // 2026-08-24 00:00:00 UTC == 1787529600000 ms (20689 days)
        assert_eq!(utc_date_stamp(1_787_529_600_000), "20260824");
        // 2000-02-29 (leap day) == 951782400000 ms
        assert_eq!(utc_date_stamp(951_782_400_000), "20000229");
        // Day boundary: the last millisecond of 2026-08-23 stays on 0823.
        assert_eq!(utc_date_stamp(1_787_529_599_999), "20260823");
    }

    #[test]
    fn sanitize_drops_sensitive_metadata_keys_case_insensitively() {
        let mut metadata = serde_json::Map::new();
        metadata.insert("engine".to_string(), json_str("chromium"));
        metadata.insert("Token".to_string(), json_str("super-secret"));
        metadata.insert("proxy_url".to_string(), json_str("socks5://x"));
        metadata.insert("note".to_string(), json_str("fine"));
        let clean = sanitize_metadata(metadata);
        assert!(clean.contains_key("engine"));
        assert!(clean.contains_key("note"));
        assert!(!clean.contains_key("Token"));
        assert!(!clean.contains_key("proxy_url"));
    }

    fn json_str(value: &str) -> serde_json::Value {
        serde_json::Value::String(value.to_string())
    }

    #[test]
    fn append_then_query_round_trips_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::new(dir.path().to_path_buf());
        store.append(&event(1_000, "profile.create")).unwrap();
        store.append(&event(2_000, "profile.launch")).unwrap();
        store.append(&event(3_000, "profile.delete")).unwrap();

        let page = store.query(&AuditQuery::default()).unwrap();
        assert_eq!(page.events.len(), 3);
        assert_eq!(page.events[0].action, "profile.delete");
        assert_eq!(page.events[2].action, "profile.create");
        assert!(!page.has_more);
    }

    #[test]
    fn query_filters_by_action_prefix_and_result() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::new(dir.path().to_path_buf());
        store.append(&event(1_000, "profile.create")).unwrap();
        let mut denied = event(2_000, "profile.delete");
        denied.result = AuditResult::Denied;
        store.append(&denied).unwrap();
        store.append(&event(3_000, "policy.set")).unwrap();

        let profiles = store
            .query(&AuditQuery {
                action_prefix: Some("profile.".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(profiles.events.len(), 2);

        let denials = store
            .query(&AuditQuery {
                result: Some(AuditResult::Denied),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(denials.events.len(), 1);
        assert_eq!(denials.events[0].result, AuditResult::Denied);
    }

    #[test]
    fn query_paginates_and_reports_has_more() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::new(dir.path().to_path_buf());
        for millis in 1..=5 {
            store
                .append(&event(millis * 1_000, "profile.launch"))
                .unwrap();
        }
        let page_one = store
            .query(&AuditQuery {
                limit: Some(2),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page_one.events.len(), 2);
        assert!(page_one.has_more);
        assert_eq!(page_one.events[0].timestamp_ms, 5_000);

        let page_three = store
            .query(&AuditQuery {
                limit: Some(2),
                offset: 4,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(page_three.events.len(), 1);
        assert!(!page_three.has_more);
    }

    #[test]
    fn torn_trailing_line_is_skipped_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::new(dir.path().to_path_buf());
        store.append(&event(1_000, "profile.create")).unwrap();
        // Simulate a crash mid-append.
        let path = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        write!(file, "{{\"eventId\": \"evt_torn").unwrap();

        let page = store.query(&AuditQuery::default()).unwrap();
        assert_eq!(page.events.len(), 1);
        assert_eq!(page.skipped_malformed, 1);
    }

    #[test]
    fn oversized_day_rolls_over_to_a_numbered_segment() {
        let dir = tempfile::tempdir().unwrap();
        // Tiny cap: one event per segment.
        let store = AuditStore::with_limits(dir.path().to_path_buf(), 1, 30);
        store.append(&event(1_000, "a.one")).unwrap();
        store.append(&event(2_000, "a.two")).unwrap();
        store.append(&event(3_000, "a.three")).unwrap();

        let segments: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert!(
            segments.len() >= 3,
            "expected rollover into numbered segments, found {segments:?}"
        );
        let page = store.query(&AuditQuery::default()).unwrap();
        assert_eq!(page.events.len(), 3);
    }

    #[test]
    fn retention_prunes_oldest_dates_first() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::with_limits(dir.path().to_path_buf(), u64::MAX, 2);
        // Three distinct days.
        let day = 86_400_000u64;
        store.append(&event(day, "d1")).unwrap();
        store.append(&event(2 * day, "d2")).unwrap();
        store.append(&event(3 * day, "d3")).unwrap();

        let remaining: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
            .collect();
        assert_eq!(
            remaining.len(),
            2,
            "retention should keep 2 files, kept {remaining:?}"
        );
        assert!(!remaining
            .iter()
            .any(|name| name.contains("events-19700101")));
        // Newest data still readable.
        let page = store.query(&AuditQuery::default()).unwrap();
        assert_eq!(page.events.len(), 2);
    }

    #[test]
    fn missing_directory_queries_to_an_empty_page() {
        let dir = tempfile::tempdir().unwrap();
        let store = AuditStore::new(dir.path().join("never_created"));
        let page = store.query(&AuditQuery::default()).unwrap();
        assert!(page.events.is_empty());
        assert!(!page.has_more);
    }
}
