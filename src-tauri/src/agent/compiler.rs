//! The replay compiler (recording/playback stage, ADR-026).
//!
//! A recording is the observed behaviour of an agent run; the compiler is a
//! pure, offline pass that turns it into a [`CompiledTask`] — the executable
//! IR replay runs against live page state. The IR is declarative data (JSON,
//! stored at `recordings/<id>.compiled.json`); the interpreter
//! (`RunContext::playback_steps`) supplies the executable semantics: branching
//! on live state, retries, and fallbacks. JSON never "runs" — the runtime
//! evaluates the recorded rules.
//!
//! The two pillars that make replay behave like the agent's brain:
//!
//!  1. **Value flow** — which query produced each dynamic value (fresh temp
//!     emails, generated passwords, confirmation links) and where it was
//!     consumed. Replay re-runs the same query expression, reads the live
//!     value at the recorded path, and flows it through every dependent action
//!     instead of the compiled literal.
//!  2. **Locator regeneration** — the semantic identity (tag/role/name/text)
//!     of every snapshot target, so a drifted page can be re-queried the way
//!     the agent finds elements rather than dying on a stale positional
//!     selector.
//!
//! SECURITY (AGENTS.md §22): the compiled artifact is declarative — it holds
//! the recorded values only as references for fallback, never live credentials.
//! It is an opt-in local artifact beside profile data and is never committed
//! or surfaced in traces.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::agent::model::StepStatus;
use crate::agent::recording::{RecordingStep, RefSelector, TaskRecording};
use crate::errors::KeresError;
use crate::storage::atomic_write;

/// The compiled-artifact format version. Bump + migrate on structural change
/// (AGENTS.md §42).
/// Bumped when the compiled-model semantics change so stale cached artifacts
/// are regenerated rather than silently reused.
pub const COMPILED_SCHEMA_VERSION: u32 = 2;

/// The class of a re-runnable query step: an operation whose result is a
/// function of the live page and which therefore regenerates its values on
/// replay (the agent's evaluate scripts, snapshots, and reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryKind {
    Evaluate,
    Snapshot,
    ReadTable,
    ReadFile,
    ListTabs,
}

/// A compiled query: the expression replay re-runs against the live page and
/// the semantic roles its produced values carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryNode {
    pub seq: u32,
    pub kind: QueryKind,
    /// The re-runnable expression (`evaluate` `script`, or `None` for
    /// snapshot-style reads that re-run themselves).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    /// Semantic roles inferred for values this query produces.
    #[serde(default)]
    pub roles: Vec<String>,
}

/// A normalization applied to a live value before substitution (covers the
/// agent transforming a produced value before embedding it, e.g. lowercasing
/// a username or URL-encoding an email in a query string).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transform {
    Lower,
    Upper,
    Trim,
    UrlEncode,
}

/// A dataflow edge: the value at `from_path` of query step `from_seq`
/// (`recorded_value`, in the exact shape the consuming arguments embedded) was
/// embedded in `to_arg_path` of action step `to_seq`. On replay the live value
/// at `from_seq`/`from_path` is transformed and substituted in place of it, so
/// the freshly generated value flows where the compiled one did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowEdge {
    pub from_seq: u32,
    pub to_seq: u32,
    /// Path of the produced value inside the query result (after unquoting
    /// stringified JSON), e.g. `email` or `emailMatches.0`.
    pub from_path: String,
    /// Path inside the consuming arguments that embedded the value.
    pub to_arg_path: String,
    /// Inferred semantic role of the produced value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    /// The recorded value exactly as the consumer embedded it (the substitution
    /// key; live values are never stored in the artifact).
    pub recorded_value: String,
}

/// The compiled form of a recording. Declarative, versioned, re-compilable;
/// the raw recording stays the authoritative source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledTask {
    pub schema_version: u32,
    pub recording_id: String,
    pub compiled_at_ms: u64,
    pub nodes: Vec<QueryNode>,
    pub edges: Vec<FlowEdge>,
    /// Every snapshot target's semantic identity (flattened from the steps).
    #[serde(default)]
    pub locators: Vec<RefSelector>,
    pub stats: CompileStats,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompileStats {
    pub source_steps: usize,
    pub query_count: usize,
    pub edge_count: usize,
    pub role_count: usize,
    pub locator_count: usize,
}

/// Pure compilation pass: `TaskRecording` → `CompiledTask`. No I/O, no side
/// effects; deterministic for a given recording so re-compilation is safe.
pub fn compile_recording(recording: &TaskRecording) -> CompiledTask {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let mut locators = Vec::new();
    // (seq, produced leaves with paths) for every completed query step.
    let mut producers: Vec<(u32, Vec<(String, String)>)> = Vec::new();
    let mut role_count = 0usize;

    for step in &recording.steps {
        // The compiled model follows the flow that worked: steps that failed
        // (or were denied) during recording belong to the agent's recovery
        // path and are not replayed, so they contribute neither queries,
        // locators, nor edges.
        if step.status != StepStatus::Completed {
            continue;
        }
        if let Some(kind) = query_kind(&step.tool) {
            let (leaves, roles) = produced_leaves(step);
            role_count += roles.len();
            producers.push((step.seq, leaves));
            nodes.push(QueryNode {
                seq: step.seq,
                kind,
                expr: query_expr(step),
                roles,
            });
        }
        for selector in &step.ref_selectors {
            if !locators.contains(selector) {
                locators.push(selector.clone());
            }
        }
    }

    for step in &recording.steps {
        if step.status != StepStatus::Completed {
            continue;
        }
        if query_kind(&step.tool).is_some() || step.tool == "finish" {
            continue;
        }
        let mut arg_leaves = Vec::new();
        collect_leaves(&step.arguments, "", &mut arg_leaves);
        for (arg_path, arg_value) in arg_leaves {
            // Every produced value that a consumer embedded becomes an edge
            // (an arg may embed several: a credentials string carries
            // username + password + email). Exact/case matches always qualify;
            // containment requires a substantial produced value so short
            // common words never create spurious edges.
            for (from_seq, from_path, embedded, transform) in
                matching_producers(&producers, step.seq, &arg_value)
            {
                let role = infer_role(&from_path, &embedded);
                edges.push(FlowEdge {
                    from_seq,
                    to_seq: step.seq,
                    from_path,
                    to_arg_path: arg_path.clone(),
                    role,
                    transform,
                    recorded_value: embedded,
                });
            }
        }
    }

    edges.sort_by_key(|edge| (edge.to_seq, edge.from_seq));
    edges.dedup_by(|a, b| {
        a.to_seq == b.to_seq
            && a.to_arg_path == b.to_arg_path
            && a.recorded_value == b.recorded_value
            && a.from_seq == b.from_seq
    });

    let stats = CompileStats {
        source_steps: recording.steps.len(),
        query_count: nodes.len(),
        edge_count: edges.len(),
        role_count,
        locator_count: locators.len(),
    };

    CompiledTask {
        schema_version: COMPILED_SCHEMA_VERSION,
        recording_id: recording.recording_id.clone(),
        compiled_at_ms: crate::runtime::model::now_millis(),
        nodes,
        edges,
        locators,
        stats,
    }
}

/// Classifies a tool call as a re-runnable query (or not).
pub(crate) fn query_kind(tool: &str) -> Option<QueryKind> {
    match tool {
        "evaluate" => Some(QueryKind::Evaluate),
        "snapshot" => Some(QueryKind::Snapshot),
        "read_table" => Some(QueryKind::ReadTable),
        "read_file" => Some(QueryKind::ReadFile),
        "list_tabs" => Some(QueryKind::ListTabs),
        _ => None,
    }
}

/// The re-runnable expression of a query step.
fn query_expr(step: &RecordingStep) -> Option<String> {
    match step.tool.as_str() {
        "evaluate" => step
            .arguments
            .get("script")
            .and_then(|value| value.as_str())
            .map(str::to_string),
        _ => None,
    }
}

/// The produced string leaves (path → value) of a completed query step's
/// result, plus the semantic roles they carry.
fn produced_leaves(step: &RecordingStep) -> (Vec<(String, String)>, Vec<String>) {
    let mut leaves = Vec::new();
    if step.status == StepStatus::Completed {
        if let Some(result) = &step.result {
            collect_leaves(result, "", &mut leaves);
        }
    }
    let mut roles = leaves
        .iter()
        .filter_map(|(path, value)| infer_role(path, value))
        .collect::<Vec<_>>();
    roles.sort();
    roles.dedup();
    (leaves, roles)
}

/// Walks a JSON value collecting every string leaf with its dot path.
/// Evaluate results are often JSON-encoded strings (the script stringified its
/// answer); one level of unquoting is applied so nested generated values
/// (emails, codes, passwords) are addressed leaf-by-leaf.
fn collect_leaves(value: &serde_json::Value, prefix: &str, out: &mut Vec<(String, String)>) {
    match value {
        serde_json::Value::String(text) => {
            if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(text) {
                if matches!(parsed, serde_json::Value::Object(_) | serde_json::Value::Array(_)) {
                    collect_leaves(&parsed, prefix, out);
                    return;
                }
            }
            out.push((prefix.to_string(), text.clone()));
        }
        serde_json::Value::Object(map) => {
            for (key, child) in map {
                let path = join_path(prefix, key);
                collect_leaves(child, &path, out);
            }
        }
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let path = if prefix.is_empty() {
                    index.to_string()
                } else {
                    format!("{prefix}.{index}")
                };
                collect_leaves(item, &path, out);
            }
        }
        _ => {}
    }
}

fn join_path(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_string()
    } else {
        format!("{prefix}.{key}")
    }
}

/// Every produced value (with its producer step + path) that an argument
/// value embeds, restricted to producers that ran earlier than the consumer.
/// The matched `(embedded, transform)` describes the exact shape in the
/// arguments and how the live value must be normalized to match it. Exact and
/// case-normalized matches always qualify; containment matches need a
/// substantial produced value (≥6 chars) so short common words never create
/// spurious edges.
fn matching_producers(
    producers: &[(u32, Vec<(String, String)>)],
    to_seq: u32,
    arg_value: &str,
) -> Vec<(u32, String, String, Option<Transform>)> {
    let mut matches = Vec::new();
    for (from_seq, leaves) in producers {
        if *from_seq >= to_seq {
            continue;
        }
        for (path, produced) in leaves {
            let (score, embedded) = match_score(produced, arg_value);
            let qualifies = score == 3 || score == 2 || (score == 1 && produced.len() >= 6);
            if qualifies {
                if let Some((embedded, transform)) = embedded {
                    matches.push((*from_seq, path.clone(), embedded, transform));
                }
            }
        }
    }
    matches
}

/// How strongly a produced leaf accounts for an argument value, returning the
/// exact shape the arguments embedded (`embedded`) plus the transform mapping
/// a live value onto that shape. `0` = no relationship; higher = stronger.
fn match_score(produced: &str, arg_value: &str) -> (i32, Option<(String, Option<Transform>)>) {
    if produced == arg_value {
        return (3, Some((produced.to_string(), None)));
    }
    if produced.len() >= 3
        && arg_value.len() >= 3
        && produced.eq_ignore_ascii_case(arg_value)
    {
        let transform = if arg_value == produced.to_lowercase() {
            Transform::Lower
        } else {
            Transform::Upper
        };
        return (2, Some((arg_value.to_string(), Some(transform))));
    }
    if produced.len() >= 4 && arg_value.contains(produced) {
        return (1, Some((produced.to_string(), None)));
    }
    if produced.len() >= 4 {
        let encoded = url_encode(produced);
        if arg_value.contains(&encoded) {
            return (1, Some((encoded, Some(Transform::UrlEncode))));
        }
    }
    (0, None)
}

/// Percent-encodes a value the way a URL query string would (RFC 3986
/// unreserved characters pass through; everything else becomes `%XX`).
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~' => out.push(byte as char),
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

/// Conservative semantic role inference from the produced value's path and
/// shape. Soft signal — replay falls back to exact/path matching regardless.
fn infer_role(path: &str, value: &str) -> Option<String> {
    let normalized_path = path.to_lowercase();
    let normalized_value = value.to_lowercase();
    if normalized_path.contains("email")
        || (!normalized_path.contains("pass")
            && normalized_value.contains('@')
            && normalized_value.contains('.'))
    {
        return Some("email".into());
    }
    if normalized_path.contains("pass")
        || normalized_path.contains("password")
        || normalized_path.contains("secret")
        || normalized_path.contains("pw")
    {
        return Some("password".into());
    }
    if normalized_path.contains("user") || normalized_path.contains("login") {
        return Some("username".into());
    }
    if normalized_path.contains("code")
        || normalized_path.contains("token")
        || normalized_path.contains("valid")
        || normalized_path.contains("key")
    {
        return Some("code".into());
    }
    if normalized_path.contains("link") || normalized_path.contains("url") || normalized_path.contains("href") {
        return Some("link".into());
    }
    None
}

/// Applies a recorded transform to a live value.
pub(crate) fn apply_transform(value: &str, transform: Option<Transform>) -> String {
    match transform {
        None => value.to_string(),
        Some(Transform::Lower) => value.to_lowercase(),
        Some(Transform::Upper) => value.to_uppercase(),
        Some(Transform::Trim) => value.trim().to_string(),
        Some(Transform::UrlEncode) => url_encode(value),
    }
}

/// Resolves the compiled value-flow edges that terminate at `step_seq` into
/// `(recorded_value, live_value)` substitutions, using the live values re-run
/// query steps already produced (`live_paths`: seq → path → live string).
/// This is the precise, path-addressed counterpart to the positional diff
/// fallback: a role-tagged value extracted by its recorded path flows into
/// every step that consumed it.
pub(crate) fn resolve_step_substitutions(
    substitutions: &mut Vec<(String, String)>,
    compiled: &CompiledTask,
    step_seq: u32,
    live_paths: &HashMap<u32, HashMap<String, String>>,
) {
    for edge in compiled.edges.iter().filter(|edge| edge.to_seq == step_seq) {
        let Some(paths) = live_paths.get(&edge.from_seq) else {
            continue;
        };
        let Some(live) = paths.get(&edge.from_path) else {
            continue;
        };
        let live = apply_transform(live, edge.transform);
        if live != edge.recorded_value {
            crate::agent::recording::merge_substitutions(
                substitutions,
                vec![(edge.recorded_value.clone(), live)],
            );
        }
    }
}

// --- live-path resolution for replay ---------------------------------------

/// Builds the `path → live string` map for a re-run query's live result text
/// (same unquoting + path walk as [`collect_leaves`]). The interpreter keys it
/// by the query step's seq so edges resolve live values by recorded path.
pub(crate) fn live_paths_of(result_text: &str) -> HashMap<String, String> {
    let value = serde_json::from_str::<serde_json::Value>(result_text)
        .unwrap_or_else(|_| serde_json::Value::String(result_text.to_string()));
    let mut leaves = Vec::new();
    collect_leaves(&value, "", &mut leaves);
    leaves.into_iter().collect()
}

/// Versioned persistence for compiled artifacts, beside the raw recordings.
/// Compiled files use the `.compiled.json` suffix and are skipped by
/// [`RecordingStore::list`].
pub struct CompiledStore {
    dir: PathBuf,
}

fn validate_id(id: &str) -> Result<(), KeresError> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if valid {
        Ok(())
    } else {
        Err(KeresError::invalid_argument("recording id is not valid"))
    }
}

impl CompiledStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, recording_id: &str) -> Result<PathBuf, KeresError> {
        validate_id(recording_id)?;
        Ok(self.dir.join(format!("{recording_id}.compiled.json")))
    }

    pub fn save(&self, compiled: &CompiledTask) -> Result<(), KeresError> {
        let path = self.path(&compiled.recording_id)?;
        let bytes = serde_json::to_vec_pretty(compiled).map_err(|error| {
            KeresError::storage("unable to serialize compiled task")
                .with_context(error.to_string())
        })?;
        atomic_write(&path, &bytes)
    }

    /// Loads the compiled artifact, or `None` when it has not been compiled.
    pub fn load(&self, recording_id: &str) -> Result<Option<CompiledTask>, KeresError> {
        let path = self.path(recording_id)?;
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(KeresError::storage("unable to read compiled task")
                    .with_context(error.to_string()))
            }
        };
        match serde_json::from_slice(&bytes) {
            Ok(compiled) => Ok(Some(compiled)),
            Err(error) => {
                log::warn!(
                    "compiled task '{recording_id}' is unreadable (schema drift?); recompiling: {error}"
                );
                Ok(None)
            }
        }
    }

    /// Loads a previously compiled artifact, or compiles + persists it.
    pub fn compile_or_load(&self, recording: &TaskRecording) -> Result<CompiledTask, KeresError> {
        if let Some(existing) = self.load(&recording.recording_id)? {
            if existing.schema_version == COMPILED_SCHEMA_VERSION {
                return Ok(existing);
            }
            log::info!(
                "compiled task '{}' is from an older schema ({}); recompiling",
                recording.recording_id,
                existing.schema_version
            );
        }
        let compiled = compile_recording(recording);
        self.save(&compiled)?;
        Ok(compiled)
    }

    pub fn delete(&self, recording_id: &str) -> Result<bool, KeresError> {
        let path = self.path(recording_id)?;
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(KeresError::storage("unable to delete compiled task")
                .with_context(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::recording::{RecordingStatus, RecordingWriter};
    use crate::agent::model::StepStatus;

    fn writer_for(steps: Vec<(u32, String, serde_json::Value, Option<serde_json::Value>)>) -> TaskRecording {
        let mut writer = RecordingWriter::new("exec_1", "agent_1", "A", "profile_1", "goal");
        for (seq, tool, arguments, result) in steps {
            assert_eq!(seq, writer.steps_len() as u32 + 1);
            writer.begin_step(&tool, arguments, Some("page_1".into()), vec![]);
            writer.complete_step(
                StepStatus::Completed,
                None,
                result,
                1,
                Some("page_1".into()),
                Some("https://x.test".into()),
            );
        }
        writer.finalize(RecordingStatus::Completed, 100)
    }

    #[test]
    fn compile_identifies_queries_and_flows_values_to_consumers() {
        let recording = writer_for(vec![
            (
                1,
                "navigate".into(),
                serde_json::json!({"url": "https://emailnator.test"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                2,
                "evaluate".into(),
                serde_json::json!({"script": "return document.querySelector('#email').value;"}),
                Some(serde_json::json!("hes.hu.l.ala@googlemail.com")),
            ),
            (
                3,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        assert_eq!(compiled.stats.query_count, 1);
        assert_eq!(compiled.nodes[0].kind, QueryKind::Evaluate);
        assert_eq!(
            compiled.nodes[0].expr.as_deref(),
            Some("return document.querySelector('#email').value;")
        );
        assert!(compiled.nodes[0].roles.contains(&"email".to_string()));

        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 3)
            .expect("fill must consume the produced email");
        assert_eq!(edge.from_seq, 2);
        assert_eq!(edge.from_path, "");
        assert_eq!(edge.to_arg_path, "value");
        assert_eq!(edge.recorded_value, "hes.hu.l.ala@googlemail.com");
        assert_eq!(edge.role.as_deref(), Some("email"));
        assert_eq!(edge.transform, None);
    }

    #[test]
    fn compile_unquotes_stringified_json_results_and_finds_embedded_values() {
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return JSON.stringify({name:'TempaUser7281',pass:'Qz7!vR4$mN9@xL2p',email:'hes.hu.l.ala@googlemail.com'});"}),
                Some(serde_json::json!(
                    "{\"name\":\"TempaUser7281\",\"pass\":\"Qz7!vR4$mN9@xL2p\",\"email\":\"hes.hu.l.ala@googlemail.com\"}"
                )),
            ),
            (
                2,
                "write_file".into(),
                serde_json::json!({"path": "creds.txt", "content": "user=TempaUser7281\npass=Qz7!vR4$mN9@xL2p\nemail=hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.role.as_deref() == Some("password"))
            .expect("password must flow into the file write");
        assert_eq!(edge.from_seq, 1);
        assert_eq!(edge.from_path, "pass");
        assert_eq!(edge.recorded_value, "Qz7!vR4$mN9@xL2p");
        assert_eq!(edge.to_seq, 2);
        let email_edge = compiled
            .edges
            .iter()
            .find(|edge| edge.role.as_deref() == Some("email"))
            .expect("email must flow into the file write");
        assert_eq!(email_edge.from_path, "email");
    }

    #[test]
    fn compile_records_transforms_for_case_normalized_consumers() {
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'TempUser123';"}),
                Some(serde_json::json!("TempUser123")),
            ),
            (
                2,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#u"}, "value": "tempuser123"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 2)
            .expect("fill must consume the produced username");
        assert_eq!(edge.transform, Some(Transform::Lower));
    }

    #[test]
    fn compile_skips_queries_after_the_consumer() {
        // The produced value must come from an EARLIER step; a fill before the
        // query that produces the value is not a flow edge.
        let recording = writer_for(vec![
            (
                1,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
            (
                2,
                "evaluate".into(),
                serde_json::json!({"script": "return 'hes.hu.l.ala@googlemail.com';"}),
                Some(serde_json::json!("hes.hu.l.ala@googlemail.com")),
            ),
        ]);
        let compiled = compile_recording(&recording);
        assert!(
            compiled.edges.is_empty(),
            "no edge may flow backward in time"
        );
    }

    #[test]
    fn compile_ignores_steps_that_did_not_complete() {
        // A failed step (e.g. a click the agent recovered from) captures no
        // selector and must not be replayed: the compiled model skips it
        // entirely so the replay follows the flow that actually worked.
        let mut writer = RecordingWriter::new("exec_1", "agent_1", "A", "profile_1", "goal");
        writer.begin_step("evaluate", serde_json::json!({"script": "return document.querySelector('#email').value;"}), Some("page_1".into()), vec![]);
        writer.complete_step(
            StepStatus::Completed,
            None,
            Some(serde_json::json!("hes.hu.l.ala@googlemail.com")),
            1,
            Some("page_1".into()),
            Some("https://x.test".into()),
        );
        writer.begin_step("click", serde_json::json!({"target": {"ref": "el_1"}}), Some("page_1".into()), vec![]);
        writer.complete_step(
            StepStatus::Failed,
            Some("ELEMENT_NOT_FOUND".into()),
            None,
            1,
            Some("page_1".into()),
            Some("https://x.test".into()),
        );
        writer.begin_step("fill", serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}), Some("page_1".into()), vec![]);
        writer.complete_step(
            StepStatus::Completed,
            None,
            Some(serde_json::json!({"ok": true})),
            1,
            Some("page_1".into()),
            Some("https://x.test".into()),
        );
        let recording = writer.finalize(RecordingStatus::Completed, 100);

        let compiled = compile_recording(&recording);
        assert_eq!(compiled.stats.source_steps, 3);
        assert_eq!(compiled.nodes.len(), 1, "only the completed query is a node");
        assert_eq!(compiled.locators.len(), 0, "failed steps contribute no locators");
        assert_eq!(compiled.edges.len(), 1, "the fill still consumes the produced email");
        assert_eq!(compiled.edges[0].from_seq, 1);
        assert_eq!(compiled.edges[0].to_seq, 3);
    }

    #[test]
    fn live_paths_unquotes_and_addresses_leaves() {
        let paths = live_paths_of(
            r#"{"name":"NewUser99","pass":"A1!b2@C3#","email":"new@googlemail.com"}"#,
        );
        assert_eq!(paths.get("name").map(String::as_str), Some("NewUser99"));
        assert_eq!(paths.get("pass").map(String::as_str), Some("A1!b2@C3#"));
        assert_eq!(paths.get("email").map(String::as_str), Some("new@googlemail.com"));
    }

    #[test]
    fn live_paths_handles_stringified_results() {
        let paths = live_paths_of(
            r#""{\"emailMatches\":[\"a@b.c\"],\"lsEmail\":\"a@b.c\"}""#,
        );
        assert_eq!(paths.get("emailMatches.0").map(String::as_str), Some("a@b.c"));
        assert_eq!(paths.get("lsEmail").map(String::as_str), Some("a@b.c"));
    }

    #[test]
    fn resolve_step_substitutions_uses_live_paths_and_transforms() {
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'TempUser123';"}),
                Some(serde_json::json!("TempUser123")),
            ),
            (
                2,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#u"}, "value": "tempuser123"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(1u32, live_paths_of(r#""LiveUser456""#));

        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        // The consumer embedded a lowercased username, so the substitution key
        // is the exact shape the arguments hold and the live value is
        // lowercased to replace it in place.
        assert!(substitutions.contains(&("tempuser123".into(), "liveuser456".into())));

        // The producer has not re-run yet (live_paths empty) → no resolution.
        let mut substitutions = Vec::new();
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &HashMap::new());
        assert!(substitutions.is_empty());
    }

    #[test]
    fn resolve_step_substitutions_url_encodes_embedded_values() {
        // A produced email is embedded URL-encoded in a query string (`@` →
        // `%40`); the live email must be encoded the same way to substitute in
        // place of the recorded encoded value.
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'hes.hu.l.ala@googlemail.com';"}),
                Some(serde_json::json!("hes.hu.l.ala@googlemail.com")),
            ),
            (
                2,
                "open_tab".into(),
                serde_json::json!({"url": "https://www.nairaland.com/register?email=hes.hu.l.ala%40googlemail.com&validcode=abc"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 2)
            .expect("open_tab must consume the produced email");
        assert_eq!(edge.transform, Some(Transform::UrlEncode));
        assert_eq!(edge.recorded_value, "hes.hu.l.ala%40googlemail.com");

        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(1u32, live_paths_of(r#""live.new@googlemail.com""#));
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.contains(&(
            "hes.hu.l.ala%40googlemail.com".into(),
            "live.new%40googlemail.com".into()
        )));
    }

    #[test]
    fn resolve_step_substitutions_skips_unchanged_values() {
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'stable';"}),
                Some(serde_json::json!("stable")),
            ),
            (
                2,
                "write_file".into(),
                serde_json::json!({"content": "stable"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(1u32, live_paths_of(r#""stable""#));
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.is_empty());
    }

    #[test]
    fn store_round_trips_and_deletes_compiled_artifacts() {        let dir = tempfile::tempdir().unwrap();
        let store = CompiledStore::new(dir.path().to_path_buf());
        assert!(store.load("rec_1").unwrap().is_none());
        let recording = writer_for(vec![(
            1,
            "evaluate".into(),
            serde_json::json!({"script": "1+1"}),
            Some(serde_json::json!("2")),
        )]);
        let compiled = store.compile_or_load(&recording).unwrap();
        assert_eq!(compiled.recording_id, recording.recording_id);
        // compile_or_load is cached.
        let loaded = store.load(&recording.recording_id).unwrap().unwrap();
        assert_eq!(loaded.edges, compiled.edges);
        assert!(store.delete(&recording.recording_id).unwrap());
        assert!(!store.delete(&recording.recording_id).unwrap());
        assert!(store.load(&recording.recording_id).unwrap().is_none());
    }

    #[test]
    fn role_inference_is_conservative() {
        assert_eq!(
            infer_role("email", "x@y.test").as_deref(),
            Some("email")
        );
        assert_eq!(
            infer_role("registration.password", "hunter2").as_deref(),
            Some("password")
        );
        assert_eq!(
            infer_role("links.0", "https://nairaland.test/register?validcode=ABC").as_deref(),
            Some("link")
        );
        assert_eq!(infer_role("bodySnippet", "some page text"), None);
        assert_eq!(infer_role("title", "Welcome"), None);
    }

    #[test]
    fn recording_steps_with_ref_selectors_are_collected_as_locators() {
        let mut writer = RecordingWriter::new("exec_1", "agent_1", "A", "profile_1", "goal");
        writer.begin_step(
            "click",
            serde_json::json!({"target": {"ref": "el_9"}}),
            Some("page_1".into()),
            vec![RefSelector {
                ref_id: "el_9".into(),
                selector: "#deep > .btn".into(),
                tag: Some("button".into()),
                role: Some("button".into()),
                name: None,
                text: Some("Join Nairaland!".into()),
            }],
        );
        writer.complete_step(
            StepStatus::Completed,
            None,
            Some(serde_json::json!({"ok": true})),
            1,
            Some("page_1".into()),
            None,
        );
        writer.record_finish("done", true);
        let recording = writer.finalize(RecordingStatus::Completed, 100);
        let compiled = compile_recording(&recording);
        assert_eq!(compiled.stats.locator_count, 1);
        assert_eq!(compiled.locators[0].text.as_deref(), Some("Join Nairaland!"));
        assert_eq!(compiled.locators[0].tag.as_deref(), Some("button"));
    }
}
