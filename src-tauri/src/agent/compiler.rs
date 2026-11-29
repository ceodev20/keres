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
/// v5 (ADR-027 Blueprint IR v2): locator regeneration prefers semantic live
/// selectors (id / data-testid / aria-label hooks) over positional chains.
/// v6 (ADR-037): value provenance + step modes + planning-read skipping.
/// v7: structural arguments (selectors, keys, local paths) never force AI
/// judgment. Stale artifacts recompile automatically.
pub const COMPILED_SCHEMA_VERSION: u32 = 7;

/// Tool calls that are planning-time discovery, never replayed. Their
/// results (catalog listings) describe the world at plan time; replay pins
/// the recorded `tool_slug` on the executing step instead (ADR-037 D5).
pub const PLANNING_READ_TOOLS: &[&str] = &["composio_list_tools"];

/// Where a replayed argument value came from (ADR-037 D2). Decided by pure
/// comparison at compile time: query results first, then the goal text —
/// anything else the model invented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueProvenance {
    /// Verbatim from the task goal. Replays literally (or substituted when
    /// the re-run starts with a different goal value).
    UserProvided,
    /// Read from a query step and embedded. Re-read live via [`FlowEdge`].
    PageProduced,
    /// Neither: the model made it up. Regenerated or escalated on replay.
    ModelInvented,
}

/// One classified argument value on a replayed step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvenanceEntry {
    pub seq: u32,
    pub arg_path: String,
    pub provenance: ValueProvenance,
    /// Semantic role for invented values (drives regeneration policy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The recorded literal (substitution key; live values are never
    /// stored in the artifact).
    pub recorded_value: String,
}

/// Replay behavior class of one recorded step (ADR-037 D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepMode {
    /// Replays literally (locators regenerated, values substituted).
    Deterministic,
    /// Re-runs its expression against the live page.
    Query,
    /// Carries model-invented values: regenerate what's regenerable, else
    /// hand off to a full agent run.
    Intelligence,
    /// Planning-time discovery: skipped silently on replay.
    SkippedPlanningRead,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepModeEntry {
    pub seq: u32,
    pub mode: StepMode,
}

/// Which run source a compiled artifact came from (ADR-037 D1: one compile
/// target for agent runs and human recordings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompiledSource {
    #[default]
    AgentRun,
    HumanRecording,
}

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
    /// Static text immediately before the embedded value inside the produced
    /// blob, for blob-embedded flows only (the produced value contained the
    /// argument rather than being equal to it). On replay the fresh value is
    /// extracted from the live blob between this and [`FlowEdge::anchor_after`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_before: Option<String>,
    /// Static text immediately after the embedded value inside the produced
    /// blob; the matching live side bounds the extracted value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_after: Option<String>,
    /// The produced leaf was HTML-escaped (`&amp;` etc.) while the consumer
    /// embedded the decoded form (the agent reads browser-rendered text). On
    /// replay the live leaf is decoded the same way before substitution.
    #[serde(default)]
    pub html_entities: bool,
}

/// The compiled form of a recording. Declarative, versioned, re-compilable;
/// the raw recording stays the authoritative source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledTask {
    pub schema_version: u32,
    pub recording_id: String,
    pub compiled_at_ms: u64,
    #[serde(default)]
    pub source: CompiledSource,
    pub nodes: Vec<QueryNode>,
    pub edges: Vec<FlowEdge>,
    /// Every snapshot target's semantic identity (flattened from the steps).
    #[serde(default)]
    pub locators: Vec<RefSelector>,
    /// Per-value provenance for replayed argument leaves (ADR-037 D2).
    #[serde(default)]
    pub provenance: Vec<ProvenanceEntry>,
    /// Per-step replay behavior (ADR-037 D4).
    #[serde(default)]
    pub step_modes: Vec<StepModeEntry>,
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
    #[serde(default)]
    pub provenance_count: usize,
    #[serde(default)]
    pub intelligence_count: usize,
}

impl CompiledTask {
    /// True when replay would hit an Intelligence step carrying generated
    /// content that cannot be regenerated deterministically (for example the
    /// summaries embedded in a `write_file` step). A scheduled task should
    /// hand this run to its agent instead of failing with
    /// `REPLAY_INTELLIGENCE_REQUIRED`.
    pub fn requires_ai_handoff(&self) -> bool {
        self.step_modes
            .iter()
            .filter(|entry| entry.mode == StepMode::Intelligence)
            .any(|mode| {
                self.provenance
                    .iter()
                    .filter(|entry| {
                        entry.seq == mode.seq
                            && entry.provenance == ValueProvenance::ModelInvented
                            && !is_structural_arg(&entry.arg_path)
                            && is_generated_content_arg(&entry.arg_path)
                    })
                    .any(|entry| {
                        regenerate_value(entry.role.as_deref(), &entry.recorded_value).is_none()
                    })
            })
    }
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
        // Planning-time discovery is never replayed (ADR-037 D5): the
        // recorded tool_slug on the executing step is the replay contract.
        if PLANNING_READ_TOOLS.contains(&step.tool.as_str()) {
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
            for m in matching_producers(&producers, step.seq, &arg_value) {
                let role = infer_role(&m.from_path, &m.embedded);
                edges.push(FlowEdge {
                    from_seq: m.from_seq,
                    to_seq: step.seq,
                    from_path: m.from_path,
                    to_arg_path: arg_path.clone(),
                    role,
                    transform: m.transform,
                    recorded_value: m.embedded,
                    anchor_before: m.anchor_before,
                    anchor_after: m.anchor_after,
                    html_entities: m.html_entities,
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

    // Provenance + modes (ADR-037 D2/D4): every substantial string leaf on
    // a replayed consumer step is classified — query-produced (has an edge),
    // goal-provided, or model-invented. Steps carrying invented non-link
    // values become intelligence steps; planning reads are marked skipped.
    let goal_lower = recording.goal.to_lowercase();
    let mut provenance = Vec::new();
    let mut step_modes = Vec::new();
    for step in &recording.steps {
        if step.status != StepStatus::Completed {
            continue;
        }
        if PLANNING_READ_TOOLS.contains(&step.tool.as_str()) {
            step_modes.push(StepModeEntry {
                seq: step.seq,
                mode: StepMode::SkippedPlanningRead,
            });
            continue;
        }
        if query_kind(&step.tool).is_some() {
            step_modes.push(StepModeEntry {
                seq: step.seq,
                mode: StepMode::Query,
            });
            continue;
        }
        if step.tool == "finish" {
            step_modes.push(StepModeEntry {
                seq: step.seq,
                mode: StepMode::Deterministic,
            });
            continue;
        }
        let mut arg_leaves = Vec::new();
        collect_leaves(&step.arguments, "", &mut arg_leaves);
        let mut has_invented = false;
        for (arg_path, arg_value) in arg_leaves {
            if arg_value.chars().count() < MIN_PROVENANCE_CHARS {
                continue;
            }
            let edge_role = edges
                .iter()
                .find(|edge| edge.to_seq == step.seq && edge.to_arg_path == arg_path)
                .and_then(|edge| edge.role.clone());
            let (kind, role) = if edge_role.is_some() {
                (ValueProvenance::PageProduced, edge_role)
            } else if goal_lower.contains(&arg_value.to_lowercase()) {
                (ValueProvenance::UserProvided, None)
            } else {
                let role = infer_role(&arg_path, &arg_value);
                // Invented page addresses replay literally: a derived URL is
                // stable by nature, not a judgment call (locator regeneration
                // never applied to addresses anyway).
                if role.as_deref() == Some("link") || is_structural_arg(&arg_path) {
                    (ValueProvenance::ModelInvented, role)
                } else {
                    has_invented = true;
                    (ValueProvenance::ModelInvented, role)
                }
            };
            provenance.push(ProvenanceEntry {
                seq: step.seq,
                arg_path,
                provenance: kind,
                role,
                recorded_value: arg_value,
            });
        }
        step_modes.push(StepModeEntry {
            seq: step.seq,
            mode: if has_invented {
                StepMode::Intelligence
            } else {
                StepMode::Deterministic
            },
        });
    }

    let intelligence_count = step_modes
        .iter()
        .filter(|entry| entry.mode == StepMode::Intelligence)
        .count();
    let stats = CompileStats {
        source_steps: recording.steps.len(),
        query_count: nodes.len(),
        edge_count: edges.len(),
        role_count,
        locator_count: locators.len(),
        provenance_count: provenance.len(),
        intelligence_count,
    };

    CompiledTask {
        schema_version: COMPILED_SCHEMA_VERSION,
        recording_id: recording.recording_id.clone(),
        compiled_at_ms: crate::runtime::model::now_millis(),
        source: CompiledSource::AgentRun,
        nodes,
        edges,
        locators,
        provenance,
        step_modes,
        stats,
    }
}

/// Minimum string length for provenance classification: shorter fragments
/// ("OK", "12") match goal text and query results spuriously.
pub(crate) const MIN_PROVENANCE_CHARS: usize = 4;

/// Deterministic regeneration for model-invented values (ADR-037 D3).
/// Passwords and one-time codes get fresh values with the recorded shape
/// (all-digit → digits, else alphanumeric, same length, capped); every
/// other role returns `None` so replay escalates to a full agent run
/// instead of guessing.
pub fn regenerate_value(role: Option<&str>, recorded: &str) -> Option<String> {
    match role {
        Some("password") | Some("code") => {
            let len = recorded.chars().count().clamp(4, 64);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos() as u64 ^ (d.as_secs() << 32))
                .unwrap_or(0x9E37_79B9_7F4A_7C15);
            let mut state = nanos | 1;
            let mut out = String::with_capacity(len);
            let digits_only = recorded.chars().all(|c| c.is_ascii_digit());
            for _ in 0..len {
                // splitmix64: std-only, good enough for throwaway secrets.
                state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^= z >> 31;
                if digits_only {
                    out.push((b'0' + (z % 10) as u8) as char);
                } else {
                    const ALPHABET: &[u8] =
                        b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
                    out.push(ALPHABET[(z % ALPHABET.len() as u64) as usize] as char);
                }
            }
            Some(out)
        }
        _ => None,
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
                if matches!(
                    parsed,
                    serde_json::Value::Object(_) | serde_json::Value::Array(_)
                ) {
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

/// A produced value matched to a consumer's argument: the exact shape the
/// arguments embedded and how the live value must be normalized to match it.
/// Blob-embedded flows also carry the static text that surrounds the value so
/// replay can extract the fresh value from the live blob.
#[derive(Debug, Clone, PartialEq)]
struct ProducerMatch {
    from_seq: u32,
    from_path: String,
    /// The embedded value exactly as the consumer's arguments held it.
    embedded: String,
    transform: Option<Transform>,
    anchor_before: Option<String>,
    anchor_after: Option<String>,
    /// The produced leaf was HTML-escaped (`&amp;` etc.) and the agent used the
    /// decoded form; the live value must be decoded the same way on replay.
    html_entities: bool,
}

/// Every produced value (with its producer step + path) that an argument
/// value embeds, restricted to producers that ran earlier than the consumer.
/// The matched `(embedded, transform)` describes the exact shape in the
/// arguments and how the live value must be normalized to match it. Exact and
/// case-normalized matches always qualify; containment matches need a
/// substantial produced value (≥6 chars) so short common words never create
/// spurious edges. Produced leaves are HTML-decoded first (a browser renders
/// page text before the agent reads it), so a URL stored in an email body as
/// `&amp;validcode=` matches the `&validcode=` the agent navigated to.
fn matching_producers(
    producers: &[(u32, Vec<(String, String)>)],
    to_seq: u32,
    arg_value: &str,
) -> Vec<ProducerMatch> {
    let mut matches = Vec::new();
    for (from_seq, leaves) in producers {
        if *from_seq >= to_seq {
            continue;
        }
        for (path, produced_raw) in leaves {
            let produced = decode_html_entities(produced_raw);
            let has_entities = produced != *produced_raw;
            let (score, matched) = match_score(&produced, arg_value);
            let Some((embedded, transform, anchors)) = matched else {
                continue;
            };
            let qualifies = score == 3 || score == 2 || (score == 1 && produced.len() >= 6);
            if qualifies {
                // Blob-embedded (reverse-containment) edges demand a strong
                // role signal: the embedded value must be a recognizable
                // dynamic value (email/link/code/password/username), never a
                // common word that merely appears inside a page-text dump.
                // Without this, "nairaland.com" sitting inside an email or URL
                // in the blob would create spurious flows.
                if anchors.is_some() && infer_role(path, &embedded).is_none() {
                    continue;
                }
                matches.push(ProducerMatch {
                    from_seq: *from_seq,
                    from_path: path.clone(),
                    embedded,
                    transform,
                    anchor_before: anchors.as_ref().map(|(before, _)| before.clone()),
                    anchor_after: anchors.as_ref().map(|(_, after)| after.clone()),
                    html_entities: has_entities,
                });
            }
        }
    }
    matches
}

/// How strongly a produced leaf accounts for an argument value, returning the
/// exact shape the arguments embedded (`embedded`) plus the transform mapping
/// The static text that brackets a value inside a produced blob.
type BlobAnchors = (String, String);

/// A matched relationship between a produced value and an argument: the
/// value itself, the transform that produced it, and (for blob-embedded
/// values) the static anchors around it.
type MatchedRelation = (String, Option<Transform>, Option<BlobAnchors>);

/// A match result: the strength score and the optional relationship.
type MatchResult = (i32, Option<MatchedRelation>);

/// a live value onto that shape. The third element, when present, is the
/// `(anchor_before, anchor_after)` static text that brackets the value inside
/// a produced blob, enabling live extraction of blob-embedded values.
/// `0` = no relationship; higher = stronger.
fn match_score(produced: &str, arg_value: &str) -> MatchResult {
    if produced == arg_value {
        return (3, Some((produced.to_string(), None, None)));
    }
    if produced.len() >= 3 && arg_value.len() >= 3 && produced.eq_ignore_ascii_case(arg_value) {
        let transform = if arg_value == produced.to_lowercase() {
            Transform::Lower
        } else {
            Transform::Upper
        };
        return (2, Some((arg_value.to_string(), Some(transform), None)));
    }
    if produced.len() >= 4 && arg_value.contains(produced) {
        return (1, Some((produced.to_string(), None, None)));
    }
    if produced.len() >= 4 {
        let encoded = url_encode(produced);
        if arg_value.contains(&encoded) {
            return (1, Some((encoded, Some(Transform::UrlEncode), None)));
        }
    }
    // Blob-embedded value: the produced value CONTAINS the argument (a
    // generated email, code, or link sits inside a larger page-text dump the
    // query returned). The produced leaf is already HTML-decoded by the caller;
    // the static text around the value anchors replay-time extraction from the
    // live blob. Both sides must be substantial so short common words inside
    // long page text never create spurious edges.
    if produced.len() >= 6 && arg_value.len() >= 6 && produced.contains(arg_value) {
        if let Some(anchors) = anchor_text(produced, arg_value) {
            return (1, Some((arg_value.to_string(), None, Some(anchors))));
        }
    }
    (0, None)
}

/// Length of each static anchor kept around a blob-embedded value.
const ANCHOR_LEN: usize = 24;

/// The static text immediately before and after `embedded` inside `blob`,
/// which stays constant while the dynamic value between them changes between
/// runs. `None` when either side is empty (nothing to anchor to).
fn anchor_text(blob: &str, embedded: &str) -> Option<(String, String)> {
    let start = blob.find(embedded)?;
    let before: String = blob[..start]
        .chars()
        .rev()
        .take(ANCHOR_LEN)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let after_start = start + embedded.len();
    let after: String = blob[after_start..].chars().take(ANCHOR_LEN).collect();
    if before.is_empty() || after.is_empty() {
        return None;
    }
    Some((before, after))
}

/// Percent-encodes a value the way a URL query string would (RFC 3986
/// unreserved characters pass through; everything else becomes `%XX`).
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

/// Decodes the common HTML character entities in page text the agent reads.
/// A browser renders these before presenting text, so a URL inside an email
/// body arrives to the agent as `...&amp;validcode=...` and is used as
/// `...&validcode=...`. Replay matches and extracts in the same decoded space
/// so the freshly generated link flows verbatim like the agent used it.
/// Identity for text without entities, so decoding is safe to apply broadly.
pub(crate) fn decode_html_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(chars.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '&' {
            if let Some(relative_end) = chars[i + 1..].iter().position(|&c| c == ';') {
                let end = i + 1 + relative_end;
                if end + 1 - i <= 14 {
                    let name: String = chars[i + 1..end].iter().collect();
                    if let Some(decoded) = decode_entity_name(&name) {
                        out.push(decoded);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Maps one HTML entity name (without the surrounding `&…;`) to its character.
fn decode_entity_name(name: &str) -> Option<char> {
    match name.to_ascii_lowercase().as_str() {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        "nbsp" => return Some(' '),
        _ => {}
    }
    let digits = name.strip_prefix('#')?;
    let (radix, body) = if let Some(hex) = digits.strip_prefix('x') {
        (16, hex)
    } else {
        (10, digits)
    };
    let value = u32::from_str_radix(body, radix).ok()?;
    char::from_u32(value)
}

/// Conservative semantic role inference from the produced value's path and
/// shape. Soft signal — replay falls back to exact/path matching regardless.
/// Structural arguments locate or shape an action; they are not generated
/// content. A selector the model chose (`body`, `#email`, ...) must replay
/// literally, with the normal not-found repair path, instead of making the
/// whole step require AI judgment.
pub(crate) fn is_structural_arg(path: &str) -> bool {
    matches!(
        path,
        "selector"
            | "target.selector"
            | "target.role"
            | "target.name"
            | "target.text"
            | "target.testId"
            | "target.testid"
            | "target.tag"
            | "target.placeholder"
            | "target.frameSelector"
            | "frameSelector"
            | "tag"
            | "role"
            | "attribute"
            | "key"
            | "path"
    )
}

fn is_generated_content_arg(path: &str) -> bool {
    path == "content" || path.starts_with("content.") || path.ends_with(".content")
}

pub(crate) fn infer_role(path: &str, value: &str) -> Option<String> {
    let normalized_path = path.to_lowercase();
    let normalized_value = value.to_lowercase();
    if normalized_path.contains("email")
        || (!normalized_path.contains("pass")
            && normalized_value.contains('@')
            && normalized_value.contains('.'))
    {
        return Some("email".into());
    }
    if normalized_value.starts_with("http://") || normalized_value.starts_with("https://") {
        return Some("link".into());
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
    if normalized_path.contains("link")
        || normalized_path.contains("url")
        || normalized_path.contains("href")
    {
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
        // Blob-embedded edges produced a whole containing blob; extract the
        // fresh value from the live blob via the static anchors so the value
        // flows, not the blob. If the anchors cannot bracket a live value the
        // edge degrades (the recorded literal stands) rather than substituting
        // the entire blob into a consumer that embedded only a slice of it.
        // The live blob is HTML-decoded first because the anchors were derived
        // from the decoded recorded blob (a URL in an email body is stored
        // escaped as `&amp;`). Extracted values are re-validated against the
        // edge's role so a partial token sitting inside a longer URL/email
        // never substitutes.
        let (live, blob_extracted) = match (&edge.anchor_before, &edge.anchor_after) {
            (Some(before), Some(after)) => {
                let decoded = decode_html_entities(live);
                match extract_live_value(&decoded, before, after) {
                    Some(value) => (value, true),
                    None => continue,
                }
            }
            _ => (live.clone(), false),
        };
        // Clean-leaf edges whose produced leaf was HTML-escaped (the consumer
        // used the decoded form the agent read) must decode the live leaf too;
        // blob-extracted values were already decoded during extraction.
        let live = if blob_extracted {
            live
        } else if edge.html_entities {
            decode_html_entities(&live)
        } else {
            live
        };
        let live = apply_transform(&live, edge.transform);
        if live != edge.recorded_value {
            if blob_extracted {
                if let Some(role) = &edge.role {
                    if !value_matches_role(role, &live) {
                        continue;
                    }
                }
            }
            crate::agent::recording::merge_substitutions(
                substitutions,
                vec![(edge.recorded_value.clone(), live)],
            );
        }
    }
}

/// Whether an extracted live value plausibly satisfies its semantic role. Used
/// to reject anchor-extracted values that drifted onto unrelated text (e.g. a
/// bare domain name extracted where the recorded value was an email).
fn value_matches_role(role: &str, value: &str) -> bool {
    match role {
        "email" => value.contains('@') && value.contains('.'),
        "password" => value.len() >= 6,
        "username" => value.len() >= 3,
        "code" => value.len() >= 4,
        "link" => value.starts_with("http://") || value.starts_with("https://"),
        _ => true,
    }
}

/// Extracts the live equivalent of a blob-embedded value. `anchor_before` and
/// `anchor_after` are the static text immediately surrounding the recorded
/// value inside the produced blob; the live blob re-presents the same static
/// text around the fresh value, so the text between the first `anchor_before`
/// and the following `anchor_after` is the live value. Length changes between
/// runs are absorbed by the anchors. `None` when the anchors do not bracket a
/// non-empty value (the edge then degrades to the recorded literal).
fn extract_live_value(live_blob: &str, anchor_before: &str, anchor_after: &str) -> Option<String> {
    let value_start = live_blob.find(anchor_before)? + anchor_before.len();
    let rest = &live_blob[value_start..];
    let value_end = rest.find(anchor_after)?;
    let live_value = rest[..value_end].to_string();
    if live_value.is_empty() {
        return None;
    }
    Some(live_value)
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
            KeresError::storage("unable to serialize compiled task").with_context(error.to_string())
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
    use crate::agent::model::StepStatus;
    use crate::agent::recording::{RecordingStatus, RecordingWriter};

    fn writer_for(
        steps: Vec<(u32, String, serde_json::Value, Option<serde_json::Value>)>,
    ) -> TaskRecording {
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
        writer.begin_step(
            "evaluate",
            serde_json::json!({"script": "return document.querySelector('#email').value;"}),
            Some("page_1".into()),
            vec![],
        );
        writer.complete_step(
            StepStatus::Completed,
            None,
            Some(serde_json::json!("hes.hu.l.ala@googlemail.com")),
            1,
            Some("page_1".into()),
            Some("https://x.test".into()),
        );
        writer.begin_step(
            "click",
            serde_json::json!({"target": {"ref": "el_1"}}),
            Some("page_1".into()),
            vec![],
        );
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
        assert_eq!(
            compiled.nodes.len(),
            1,
            "only the completed query is a node"
        );
        assert_eq!(
            compiled.locators.len(),
            0,
            "failed steps contribute no locators"
        );
        assert_eq!(
            compiled.edges.len(),
            1,
            "the fill still consumes the produced email"
        );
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
        assert_eq!(
            paths.get("email").map(String::as_str),
            Some("new@googlemail.com")
        );
    }

    #[test]
    fn live_paths_handles_stringified_results() {
        let paths = live_paths_of(r#""{\"emailMatches\":[\"a@b.c\"],\"lsEmail\":\"a@b.c\"}""#);
        assert_eq!(
            paths.get("emailMatches.0").map(String::as_str),
            Some("a@b.c")
        );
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
    fn compile_blob_embedded_value_flows_to_consumer() {
        // An evaluate returned a page-text blob containing the generated email
        // (the emailnator "Disposable Gmail Address" dump). The blob also
        // carries other text, so the email is not an equal leaf — the compiler
        // must create a blob-embedded edge anchored by the surrounding text.
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return {inputs: [], matches: ['Now Available on Emailnator10 Minute Mail', 'Disposable Gmail AddressLiveAddresshes.hu.l.ala@googlemail.comGo !Domain+G']};"}),
                Some(
                    serde_json::json!({"inputs": [], "matches": ["Now Available on Emailnator10 Minute Mail", "Disposable Gmail AddressLiveAddresshes.hu.l.ala@googlemail.comGo !Domain+G"]}),
                ),
            ),
            (
                2,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);

        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 2)
            .expect("fill must consume the blob-embedded email");
        assert_eq!(edge.from_seq, 1);
        assert_eq!(edge.from_path, "matches.1");
        assert_eq!(edge.recorded_value, "hes.hu.l.ala@googlemail.com");
        let before = edge.anchor_before.as_deref().expect("anchor before");
        let after = edge.anchor_after.as_deref().expect("anchor after");
        assert!(before.contains("Address"));
        assert_eq!(after, "Go !Domain+G");
    }

    #[test]
    fn resolve_step_substitutions_extracts_blob_embedded_live_value() {
        // On replay the blob re-presents the fresh email (different length) in
        // the same static surroundings; the anchor extraction must recover it
        // and flow the fresh value, not the whole blob, into the consumer.
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'blob';"}),
                Some(
                    serde_json::json!({"inputs": [], "matches": ["Disposable Gmail AddressLiveAddresshes.hu.l.ala@googlemail.comGo !Domain+G"]}),
                ),
            ),
            (
                2,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        assert_eq!(compiled.edges.len(), 1);

        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(
            1u32,
            live_paths_of(r#"{"inputs":[],"matches":["Disposable Gmail AddressLiveAddressnew.fresh.99@googlemail.comGo !Domain+G"]}"#),
        );
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.contains(&(
            "hes.hu.l.ala@googlemail.com".into(),
            "new.fresh.99@googlemail.com".into()
        )));
    }

    #[test]
    fn blob_embedded_edge_degrades_when_anchor_missing() {
        // A blob-embedded edge whose anchors cannot bracket a value on replay
        // falls back to the recorded literal (no substitution).
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'blob';"}),
                Some(serde_json::json!({"matches": ["prehes.hu.l.ala@googlemail.compost"]})),
            ),
            (
                2,
                "fill".into(),
                serde_json::json!({"target": {"selector": "#mail"}, "value": "hes.hu.l.ala@googlemail.com"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        assert_eq!(compiled.edges.len(), 1);

        // Live blob dropped the "pre"/"post" anchors entirely: no extraction,
        // so no substitution is learned (the recorded literal stays).
        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(
            1u32,
            live_paths_of(r#"{"matches":["other.new@googlemail.com"]}"#),
        );
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.is_empty());
    }

    #[test]
    fn blob_embedded_common_words_do_not_create_edges() {
        // A produced blob containing a URL/email must not flow a common token
        // like the bare domain "nairaland.com" into a consumer: without a role
        // signal the anchor-extraction would over-extract the whole URL/email.
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return 'body';"}),
                Some(
                    serde_json::json!({"body": "confirm at https://www.nairaland.com/register noreply@nairaland.com"}),
                ),
            ),
            (
                2,
                "write_file".into(),
                serde_json::json!({"path": "creds.json", "content": "{\"site\": \"nairaland.com\"}"}),
                Some(serde_json::json!({"ok": true})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        assert!(
            compiled
                .edges
                .iter()
                .all(|edge| edge.anchor_before.is_none()),
            "no blob-embedded edge may flow a bare common word"
        );
    }

    #[test]
    fn store_round_trips_and_deletes_compiled_artifacts() {
        let dir = tempfile::tempdir().unwrap();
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
        assert_eq!(infer_role("email", "x@y.test").as_deref(), Some("email"));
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
                locator_kind: crate::agent::recording::LocatorKind::Semantic,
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
        assert_eq!(
            compiled.locators[0].text.as_deref(),
            Some("Join Nairaland!")
        );
        assert_eq!(compiled.locators[0].tag.as_deref(), Some("button"));
    }

    #[test]
    fn decode_html_entities_handles_common_and_numeric_entities() {
        assert_eq!(
            decode_html_entities("a&amp;b&lt;c&gt;d&quot;e&#39;f&#65;&#x42;g"),
            "a&b<c>d\"e'fABg".to_string()
        );
        assert_eq!(decode_html_entities("no entities here"), "no entities here");
        assert_eq!(decode_html_entities("a&b no semicolon"), "a&b no semicolon");
        assert_eq!(decode_html_entities("&#65;&#x42;"), "AB");
    }

    #[test]
    fn infer_role_recognizes_urls_by_value_shape() {
        assert_eq!(
            infer_role(
                "bodyText",
                "https://www.nairaland.com/register?email=a%40b.c&validcode=XYZ"
            )
            .as_deref(),
            Some("link")
        );
        assert_eq!(infer_role("bodyText", "http://x.test"), Some("link".into()));
        assert_eq!(infer_role("bodyText", "nairaland.com"), None);
    }

    #[test]
    fn compile_blob_embedded_html_escaped_link_flows_to_consumer() {
        // The email body stores the confirmation URL HTML-escaped (`&amp;`)
        // while the agent navigates to the decoded URL. The compiler must
        // decode the blob so the escaped link flows to the navigate.
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return document.body.innerHTML;"}),
                Some(serde_json::json!("Please click here to complete your registration: https://www.nairaland.com/register?email=hes.hu.l.ala%40googlemail.com&amp;validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq\n    (You must complete your registration within a few days)")),
            ),
            (
                2,
                "navigate".into(),
                serde_json::json!({"url": "https://www.nairaland.com/register?email=hes.hu.l.ala%40googlemail.com&validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 2)
            .expect("navigate must consume the HTML-escaped confirmation link");
        assert_eq!(edge.from_seq, 1);
        assert_eq!(edge.from_path, "");
        assert_eq!(edge.role.as_deref(), Some("link"));
        assert_eq!(
            edge.recorded_value,
            "https://www.nairaland.com/register?email=hes.hu.l.ala%40googlemail.com&validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq"
        );
        assert!(edge.anchor_before.is_some() && edge.anchor_after.is_some());
    }

    #[test]
    fn resolve_step_substitutions_extracts_html_escaped_live_link() {
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return document.body.innerHTML;"}),
                Some(serde_json::json!("Please click here to complete your registration: https://www.nairaland.com/register?email=old%40googlemail.com&amp;validcode=OLDTKN\n    (You must complete your registration within a few days)")),
            ),
            (
                2,
                "navigate".into(),
                serde_json::json!({"url": "https://www.nairaland.com/register?email=old%40googlemail.com&validcode=OLDTKN"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
        ]);
        let compiled = compile_recording(&recording);

        // Live body carries the FRESH link (longer validcode), still escaped.
        // The JSON text `\n` decodes to a real newline, matching the recorded
        // blob's real newline after the URL.
        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(
            1u32,
            live_paths_of(r#""Please click here to complete your registration: https://www.nairaland.com/register?email=new.fresh%40googlemail.com&amp;validcode=NEWLONGTKN0001\n    (You must complete your registration within a few days)""#),
        );
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.contains(&(
            "https://www.nairaland.com/register?email=old%40googlemail.com&validcode=OLDTKN".into(),
            "https://www.nairaland.com/register?email=new.fresh%40googlemail.com&validcode=NEWLONGTKN0001".into()
        )));
    }

    #[test]
    fn compile_clean_html_escaped_leaf_flows_as_exact_decoded_edge() {
        // The agent's step-30 script returned `nairalandMatches` — an array
        // whose first element IS the confirmation URL (HTML-escaped `&amp;`).
        // With the FULL structured result preserved, the leaf addresses
        // `nairalandMatches.0` and decodes to exactly the navigate URL → a
        // precise exact edge (no anchors, `html_entities` drives replay decode).
        let recording = writer_for(vec![
            (
                1,
                "evaluate".into(),
                serde_json::json!({"script": "return {afterDelete: 'Delete <svg>…', nairalandMatches: ['https://www.nairaland.com/register?email=digos.chris.ti.ann%40googlemail.com&amp;validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq']};"}),
                Some(
                    serde_json::json!({"afterDelete": "Delete <svg>…", "nairalandMatches": ["https://www.nairaland.com/register?email=digos.chris.ti.ann%40googlemail.com&amp;validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq"]}),
                ),
            ),
            (
                2,
                "navigate".into(),
                serde_json::json!({"url": "https://www.nairaland.com/register?email=digos.chris.ti.ann%40googlemail.com&validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
        ]);
        let compiled = compile_recording(&recording);
        let edge = compiled
            .edges
            .iter()
            .find(|edge| edge.to_seq == 2)
            .expect("navigate must consume the clean confirmation link leaf");
        assert_eq!(edge.from_seq, 1);
        assert_eq!(edge.from_path, "nairalandMatches.0");
        assert!(edge.anchor_before.is_none(), "exact edge needs no anchors");
        assert!(edge.html_entities, "leaf was HTML-escaped");

        // Replay re-runs the query; the live `nairalandMatches.0` is escaped
        // with the FRESH link; resolution decodes it and flows the decoded URL.
        let mut substitutions = Vec::new();
        let mut live_paths = HashMap::new();
        live_paths.insert(
            1u32,
            live_paths_of(r#"{"afterDelete":"Delete <svg>…","nairalandMatches":["https://www.nairaland.com/register?email=new.fresh%40googlemail.com&amp;validcode=NEWTKNZYXWVU"]}"#),
        );
        resolve_step_substitutions(&mut substitutions, &compiled, 2, &live_paths);
        assert!(substitutions.contains(&(
            "https://www.nairaland.com/register?email=digos.chris.ti.ann%40googlemail.com&validcode=Oym1pRT6Gz7qLZOnnYRvhzgQWYKE5TKq".into(),
            "https://www.nairaland.com/register?email=new.fresh%40googlemail.com&validcode=NEWTKNZYXWVU".into()
        )));
    }

    #[test]
    fn structural_target_selector_does_not_force_intelligence() {
        let recording = writer_for(vec![(
            1,
            "get_text".into(),
            serde_json::json!({"target": {"selector": "body"}}),
            Some(serde_json::json!("some page text")),
        )]);
        let compiled = compile_recording(&recording);
        assert_eq!(mode_of(&compiled, 1), StepMode::Deterministic);
    }

    #[test]
    fn generated_write_content_requires_ai_handoff_but_passwords_do_not() {
        let write = writer_for(vec![(
            1,
            "write_file".into(),
            serde_json::json!({
                "path": "report.json",
                "content": "A generated summary of the article that must be regenerated."
            }),
            Some(serde_json::json!({"bytes": 64, "path": "report.json"})),
        )]);
        assert!(compile_recording(&write).requires_ai_handoff());

        let password = writer_for(vec![(
            1,
            "fill".into(),
            serde_json::json!({
                "target": {"selector": "#password"},
                "value": "Qz7!vR4$mN9@xL2p"
            }),
            Some(serde_json::json!({"ok": true})),
        )]);
        assert!(!compile_recording(&password).requires_ai_handoff());
    }

    fn provenance_recording() -> TaskRecording {
        let mut writer = RecordingWriter::new(
            "exec_1",
            "agent_1",
            "A",
            "profile_1",
            "Register an account for boss@company.com",
        );
        let steps = vec![
            (
                1,
                "evaluate",
                serde_json::json!({"script": "return inbox()"}),
                Some(serde_json::json!({"inboxEmail": "fresh@tempmail.test"})),
            ),
            (
                2,
                "fill",
                serde_json::json!({"value": "fresh@tempmail.test"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                3,
                "fill",
                serde_json::json!({"value": "boss@company.com"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                4,
                "fill",
                serde_json::json!({"value": "JohnDoe99"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                5,
                "fill",
                serde_json::json!({"credentials": {"password": "s3cr3t!!"}}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                6,
                "navigate",
                serde_json::json!({"url": "https://x.test/derived?token=abc"}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
            (
                7,
                "composio_list_tools",
                serde_json::json!({"toolkit": "slack"}),
                Some(serde_json::json!({"tools": []})),
            ),
            (
                8,
                "finish",
                serde_json::json!({"success": true}),
                Some(serde_json::json!({"status": "COMPLETED"})),
            ),
        ];
        for (seq, tool, arguments, result) in steps {
            assert_eq!(seq, writer.steps_len() as u32 + 1);
            writer.begin_step(tool, arguments, Some("page_1".into()), vec![]);
            writer.complete_step(
                StepStatus::Completed,
                None,
                result,
                1,
                Some("page_1".into()),
                Some("https://x.test".into()),
            );
        }
        writer.finalize(
            RecordingStatus::Completed,
            crate::runtime::model::now_millis(),
        )
    }

    fn provenance_of(compiled: &CompiledTask, seq: u32) -> Vec<&ProvenanceEntry> {
        compiled
            .provenance
            .iter()
            .filter(|entry| entry.seq == seq)
            .collect()
    }

    fn mode_of(compiled: &CompiledTask, seq: u32) -> StepMode {
        compiled
            .step_modes
            .iter()
            .find(|entry| entry.seq == seq)
            .expect("every completed step gets a mode")
            .mode
    }

    #[test]
    fn provenance_classifies_user_page_and_invented_values() {
        let compiled = compile_recording(&provenance_recording());
        assert_eq!(compiled.schema_version, COMPILED_SCHEMA_VERSION);
        assert_eq!(compiled.source, CompiledSource::AgentRun);

        // Query-produced value flows via an edge → PageProduced.
        let step2 = provenance_of(&compiled, 2);
        assert_eq!(step2.len(), 1);
        assert_eq!(step2[0].provenance, ValueProvenance::PageProduced);

        // Goal-provided value → UserProvided.
        let step3 = provenance_of(&compiled, 3);
        assert_eq!(step3.len(), 1);
        assert_eq!(step3[0].provenance, ValueProvenance::UserProvided);

        // Hallucinated handle → ModelInvented.
        let step4 = provenance_of(&compiled, 4);
        assert_eq!(step4.len(), 1);
        assert_eq!(step4[0].provenance, ValueProvenance::ModelInvented);

        // Nested password leaf keeps its role.
        let step5 = provenance_of(&compiled, 5);
        assert_eq!(step5.len(), 1);
        assert_eq!(step5[0].provenance, ValueProvenance::ModelInvented);
        assert_eq!(step5[0].role.as_deref(), Some("password"));

        // Derived URL: invented but a link → recorded, not intelligence.
        let step6 = provenance_of(&compiled, 6);
        assert_eq!(step6.len(), 1);
        assert_eq!(step6[0].provenance, ValueProvenance::ModelInvented);
        assert_eq!(step6[0].role.as_deref(), Some("link"));
    }

    #[test]
    fn step_modes_mark_intelligence_and_skip_discovery() {
        let compiled = compile_recording(&provenance_recording());
        assert_eq!(mode_of(&compiled, 1), StepMode::Query);
        assert_eq!(mode_of(&compiled, 2), StepMode::Deterministic);
        assert_eq!(mode_of(&compiled, 3), StepMode::Deterministic);
        assert_eq!(mode_of(&compiled, 4), StepMode::Intelligence);
        assert_eq!(mode_of(&compiled, 5), StepMode::Intelligence);
        assert_eq!(
            mode_of(&compiled, 6),
            StepMode::Deterministic,
            "invented links replay literally"
        );
        assert_eq!(mode_of(&compiled, 7), StepMode::SkippedPlanningRead);
        assert_eq!(mode_of(&compiled, 8), StepMode::Deterministic);
        assert_eq!(compiled.stats.intelligence_count, 2);
        assert_eq!(compiled.stats.provenance_count, compiled.provenance.len());
    }

    #[test]
    fn planning_read_steps_contribute_no_edges() {
        let compiled = compile_recording(&provenance_recording());
        assert!(
            compiled
                .edges
                .iter()
                .all(|edge| edge.to_seq != 7 && edge.from_seq != 7),
            "discovery must not wire value flow"
        );
    }

    #[test]
    fn regenerate_value_refreshes_secrets_and_refuses_the_rest() {
        let password = regenerate_value(Some("password"), "s3cr3t!!").expect("password");
        assert_eq!(password.chars().count(), 8);
        assert_ne!(password, "s3cr3t!!");
        assert!(password.chars().all(|c| c.is_ascii_alphanumeric()));

        let code = regenerate_value(Some("code"), "424242").expect("code");
        assert_eq!(code.chars().count(), 6);
        assert!(code.chars().all(|c| c.is_ascii_digit()));
        assert_ne!(code, "424242");

        assert!(regenerate_value(Some("username"), "JohnDoe99").is_none());
        assert!(regenerate_value(Some("email"), "a@b.c").is_none());
        assert!(regenerate_value(Some("link"), "https://x.test").is_none());
        assert!(regenerate_value(None, "whatever").is_none());
    }

    #[test]
    fn v5_artifacts_deserialize_with_v6_defaults() {
        // Old artifacts (no provenance/modes/source) load with empty
        // additions so compile_or_load recompiles them by version.
        let raw = serde_json::json!({
            "schemaVersion": 5,
            "recordingId": "rec_old",
            "compiledAtMs": 0,
            "nodes": [],
            "edges": [],
            "stats": {
                "sourceSteps": 0,
                "queryCount": 0,
                "edgeCount": 0,
                "roleCount": 0,
                "locatorCount": 0
            }
        });
        let compiled: CompiledTask = serde_json::from_value(raw).expect("v5 loads");
        assert!(compiled.provenance.is_empty());
        assert!(compiled.step_modes.is_empty());
        assert_eq!(compiled.source, CompiledSource::AgentRun);
    }
}
