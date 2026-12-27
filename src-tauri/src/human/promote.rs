//! Post-replay promotion ("Save actions as steps").
//!
//! A successful AI step proves its browser actions work on the live page
//! TODAY. Promotion converts that proof into deterministic replay steps so
//! the next replay pays nothing — but only values with a proven DYNAMIC
//! source convert:
//!
//! - `{{var}}` templates re-resolve at replay (dynamic by construction);
//! - literals the human drove (prompt text, other steps' constants) freeze
//!   as user-provided constants;
//! - page-produced values rebind to the deterministic step that produces
//!   them (`{{var}}`) or to a verified anonymous tool (Transform step);
//! - model-composed values (summaries, rewritten text, emails) NEVER freeze
//!   as literals: freezing yesterday's summary as today's answer is exactly
//!   the stale-cache trap. They convert only through a [`ValueTransform`]
//!   the promoter has already executed byte-equal against the recorded
//!   inputs, or the AI step stays AI-driven with the reason named.
//!
//! Single-sample honesty limit: a transform verified against ONE recorded
//! run is a strong hint, not a proof — the auto-battery below tries
//! low-risk cleanups first (trim, case, first line) and refuses to guess
//! separators or markers. Anything it cannot prove stays AI-driven; the
//! receipt shows exactly how much stayed AI, which scopes future work.

use std::collections::HashMap;

use serde::Serialize;

use crate::errors::KeresError;
use crate::human::playback::{materialization_gate, MaterializedStep, RecorderAction};
use crate::human::recording::{HumanRecording, HumanStep, HumanStepKind};
use crate::human::transform::{eval_transform, ValueTransform, MAX_TRANSFORM_CHARS};

/// One AI step's captured run, retained at replay finish for promotion.
/// Actions die with the browser session, so promotion reads this — never a
/// re-execution.
pub(crate) struct AiRunCapture {
    pub seq: u32,
    pub prompt: String,
    pub label: String,
    /// True only when this AI subtask completed and produced its final answer.
    pub succeeded: bool,
    /// Comma-joined output spec as written on the step (`output` or `a, b`).
    pub var_names: String,
    pub actions: Vec<RecorderAction>,
    pub record_kinds: Vec<String>,
    pub goto_seq: Option<u32>,
    pub answer: String,
}

/// One promoted replay step: the materialized browser action plus where its
/// data comes from (shown in the UI so the cache is inspectable, never magic).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotedStep {
    #[serde(flatten)]
    pub step: MaterializedStep,
    /// `Runs free` (user constant or locator-only) |
    /// `Re-reads live: {{var}}` | `Cleans: <op>` | `Re-reads live page`.
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<ValueTransform>,
}

/// One AI step's promotion verdict.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromotedCandidate {
    pub step_seq: u32,
    /// Original AI prompt and label: applying refuses if the step changed.
    #[serde(default)]
    pub source_prompt: String,
    #[serde(default)]
    pub source_label: String,
    pub steps: Vec<PromotedStep>,
    pub convertible: bool,
    /// Present-tense reason when `convertible` is false (what stayed AI and why).
    pub reason: String,
    /// Present-tense caveat on convertible verdicts (e.g. the AI's answer
    /// text is not reproduced). Empty when nothing needs saying.
    #[serde(default)]
    pub note: String,
    /// True when the cached copy keeps the original AI step after the
    /// promoted prefix: the run's judgment (discovered destinations, composed
    /// values) re-decides live from the prefix end-state while the transport
    /// replays free.
    #[serde(default)]
    pub residual_ai: bool,
}

/// Builds promotion verdicts for every captured AI run. Pure: needs only the
/// recording, the captures, and the run's final variable table.
pub(crate) fn build_candidates(
    recording: &HumanRecording,
    ai_runs: &[AiRunCapture],
    final_vars: &HashMap<String, String>,
) -> Vec<PromotedCandidate> {
    // Variables produced by DETERMINISTIC steps before each AI step: the only
    // names a promoted plan may reference (they exist in the cached copy).
    let mut det_producers: HashMap<String, u32> = HashMap::new();
    for step in &recording.steps {
        if !matches!(step.kind, HumanStepKind::Ai) {
            if let Some(var) = step.variable.as_deref().map(str::trim) {
                if !var.is_empty() {
                    det_producers.entry(var.to_string()).or_insert(step.seq);
                }
            }
        }
    }
    // Literals the human drove (prompts + deterministic steps' constants):
    // safe to freeze, they do not change between replays.
    let mut user_literals: Vec<String> = Vec::new();
    for step in &recording.steps {
        for literal in [&step.value, &step.url, &step.key] {
            if let Some(text) = literal.as_deref() {
                if !text.trim().is_empty() {
                    user_literals.push(text.to_string());
                }
            }
        }
    }

    ai_runs
        .iter()
        .filter(|run| run.succeeded)
        .map(|run| promote_one(run, recording, &det_producers, &user_literals, final_vars))
        .collect()
}

fn promote_one(
    run: &AiRunCapture,
    recording: &HumanRecording,
    det_producers: &HashMap<String, u32>,
    user_literals: &[String],
    final_vars: &HashMap<String, String>,
) -> PromotedCandidate {
    let fail = |reason: String| PromotedCandidate {
        step_seq: run.seq,
        source_prompt: run.prompt.clone(),
        source_label: run.label.clone(),
        steps: Vec::new(),
        convertible: false,
        reason,
        note: String::new(),
        residual_ai: false,
    };
    let names = output_names(&run.var_names);
    let answered = !run.answer.trim().is_empty();
    // AI-decides mode (no declared output): the answer evaporates unless a
    // later step reads it. Model-named JSON keys are checkable; free text
    // with later steps is not — that stays AI-driven.
    let mut answer_note = String::new();
    if names.is_empty() && answered {
        match answer_keys(&run.answer) {
            Some(keys) => {
                if let Some((step, key)) = later_reader(recording, run.seq, &keys) {
                    return fail(format!(
                        "step {step} still reads the AI's answer '{{{{{key}}}}}' — that judgment stays live."
                    ));
                }
                answer_note =
                    "the AI's answer values are not reproduced — the browsing is.".to_string();
            }
            None => {
                if recording.steps.iter().any(|step| step.seq > run.seq) {
                    return fail("the AI's free-text answer may feed later steps — that judgment stays live.".to_string());
                }
                answer_note =
                    "the AI's answer text is not reproduced — the browsing is.".to_string();
            }
        }
    }
    // Failed calls drop out: on a fully successful run (the only runs that
    // reach promotion), a failed browser call contributed nothing — either
    // a transient prelude to a later success on the same target, or a dead
    // end the model routed around. The success proves the goal without it,
    // so the cached plan holds only proven actions. Pairs drop together so
    // the gate's count check holds.
    let (actions, record_kinds) = drop_failed_actions(&run.actions, &run.record_kinds);
    let mut retry_note = String::new();
    if actions.len() != run.actions.len() {
        retry_note = "failed calls excluded — the run succeeded without them.".to_string();
    }
    if !answer_note.is_empty() && !retry_note.is_empty() {
        answer_note = format!("{answer_note} {retry_note}");
    } else if !retry_note.is_empty() {
        answer_note = retry_note;
    }
    let materialized = materialization_gate(
        run.goto_seq,
        &record_kinds,
        &actions,
        &run.var_names,
        &run.answer,
        true,
    );
    if materialized.is_empty() {
        return fail(gate_diagnosis(run, &actions, &record_kinds));
    }
    let ctx = ClassifyCtx {
        ai_seq: run.seq,
        prompt: run.prompt.clone(),
        user_literals: user_literals.to_vec(),
        det_vars: det_producers
            .iter()
            .filter(|(_, seq)| **seq < run.seq)
            .filter_map(|(name, _)| {
                final_vars
                    .get(name)
                    .map(|value| (name.clone(), value.clone()))
            })
            .collect(),
    };
    // Partition: cache the deterministic prefix (transport + live reads),
    // keep a residual AI step for the judgment remainder. The first
    // unprovable point stops the prefix — everything from there re-decides
    // live. An empty prefix means nothing safely cacheable: fail with the
    // boundary reason instead of saving a copy that changes nothing.
    let mut steps: Vec<PromotedStep> = Vec::new();
    let mut cache_counter = 0u32;
    let mut residual_ai = false;
    for material in materialized {
        match promote_material(&material, &ctx, &mut cache_counter) {
            Ok(mut promoted) => steps.append(&mut promoted),
            Err(reason) => {
                if steps.is_empty() {
                    return fail(format!("nothing safely cacheable yet: {reason}"));
                }
                residual_ai = true;
                // The residual AI produces the answer itself: drop the
                // page-extract the gate appended for exactly that variable
                // (never a genuine page read — those carry other origins).
                let answer_var = single_output_var(&run.var_names);
                if let (Some(answer_var), Some(last)) = (answer_var, steps.last()) {
                    if last.step.kind == "extract"
                        && last.step.variable.as_deref() == Some(answer_var)
                    {
                        steps.pop();
                    }
                }
                break;
            }
        }
    }
    PromotedCandidate {
        step_seq: run.seq,
        source_prompt: run.prompt.clone(),
        source_label: run.label.clone(),
        steps,
        convertible: true,
        reason: String::new(),
        note: answer_note,
        residual_ai,
    }
}

/// The single declared output, if exactly one (`output` but not `a, b`).
fn single_output_var(var_names: &str) -> Option<&str> {
    let mut names = var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let first = names.next()?;
    if names.next().is_none() {
        Some(first)
    } else {
        None
    }
}

/// Declared output names on an AI step (`output` or `a, b`; empty = decides mode).
fn output_names(var_names: &str) -> Vec<String> {
    var_names
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

/// Model-named answer keys in AI-decides mode: only a JSON object has
/// checkable keys; free text does not.
fn answer_keys(answer: &str) -> Option<Vec<String>> {
    let value: serde_json::Value = serde_json::from_str(answer.trim()).ok()?;
    let object = value.as_object()?;
    Some(object.keys().cloned().collect())
}

/// First later step reading one of the answer keys via `{{key}}`, if any.
fn later_reader(recording: &HumanRecording, ai_seq: u32, keys: &[String]) -> Option<(u32, String)> {
    for step in recording.steps.iter().filter(|step| step.seq > ai_seq) {
        for field in [&step.value, &step.url, &step.key] {
            if let Some(text) = field.as_deref() {
                for key in keys {
                    if text.contains(format!("{{{{{key}}}}}").as_str()) {
                        return Some((step.seq, key.clone()));
                    }
                }
            }
        }
    }
    None
}

/// Drops failed browser pairs (action + its record). Promotion only runs on
/// fully successful replays, so a failed call is either a transient prelude
/// to a later success or a dead end the model routed around — in both cases
/// the success proves the goal without it, and the cached plan holds only
/// proven actions. Records and actions zip in call order (verified by the
/// count check), so the nth browser record belongs to the nth action and
/// pairs drop together, keeping the gate's count check exact.
fn drop_failed_actions(
    actions: &[RecorderAction],
    record_kinds: &[String],
) -> (Vec<RecorderAction>, Vec<String>) {
    if !actions.iter().any(|action| !action.succeeded) {
        return (actions.to_vec(), record_kinds.to_vec());
    }
    let browser_total = record_kinds
        .iter()
        .filter(|kind| kind.as_str() == "browser")
        .count();
    if actions.len() != browser_total {
        return (actions.to_vec(), record_kinds.to_vec());
    }
    let kept_actions: Vec<RecorderAction> = actions
        .iter()
        .filter(|action| action.succeeded)
        .cloned()
        .collect();
    let mut seen = 0usize;
    let kept_kinds: Vec<String> = record_kinds
        .iter()
        .filter(|kind| {
            if kind.as_str() != "browser" {
                return true;
            }
            let keep = actions[seen].succeeded;
            seen += 1;
            keep
        })
        .cloned()
        .collect();
    (kept_actions, kept_kinds)
}

/// Why the lossless gate refused, with the numbers that prove it — a bare
/// "could not be recovered" sends nobody anywhere.
fn gate_diagnosis(
    run: &AiRunCapture,
    actions: &[RecorderAction],
    record_kinds: &[String],
) -> String {
    if run.goto_seq.is_some() {
        return "the AI jumped between steps — branching needs the brain each run.".to_string();
    }
    let browser_records = record_kinds
        .iter()
        .filter(|kind| kind.as_str() == "browser")
        .count();
    if actions.len() != browser_records {
        return format!(
            "the run made {browser_records} browser calls but only {} were captured — one call the recorder never saw blocks caching (replaying a subset would silently skip work).",
            actions.len()
        );
    }
    let failed: Vec<&str> = actions
        .iter()
        .filter(|action| !action.succeeded && !is_observer_tool(&action.tool))
        .map(|action| action.tool.as_str())
        .collect();
    if !failed.is_empty() {
        return format!(
            "these browser calls failed during the run, so there is no proven plan to cache: {}.",
            failed.join(", ")
        );
    }
    let unconvertible: Vec<&str> = actions
        .iter()
        .filter(|action| action.succeeded && !converts_cleanly(action))
        .map(|action| action.tool.as_str())
        .collect();
    if !unconvertible.is_empty() {
        return format!(
            "these calls have no replay form (missing target or unsupported): {} — the run stays AI-driven rather than replaying half a flow.",
            unconvertible.join(", ")
        );
    }
    let names = output_names(&run.var_names);
    if names.len() > 1 && !run.answer.trim().is_empty() {
        return "the AI produced several answers at once — that judgment stays live.".to_string();
    }
    "the run left no convertible browser work (observers only) — there is nothing to cache."
        .to_string()
}

fn is_observer_tool(tool: &str) -> bool {
    matches!(
        tool,
        "snapshot"
            | "list_tabs"
            | "get_text"
            | "get_attribute"
            | "get_html"
            | "evaluate"
            | "wait_for_load"
    )
}

/// Mirrors `materialize_ai_actions` convertibility: success + a stable replay
/// form (locator for element tools, URL for navigations/switches).
fn converts_cleanly(action: &RecorderAction) -> bool {
    match action.tool.as_str() {
        _ if is_observer_tool(&action.tool) => true,
        "navigate" => action
            .arguments
            .get("url")
            .and_then(|v| v.as_str())
            .is_some_and(|url| !url.trim().is_empty()),
        "click" | "fill" | "press_key" | "hover" | "select_option" | "upload_file" => {
            action.locator.is_some()
        }
        "screenshot" | "scroll" => true,
        "switch_tab" => action
            .tab_url
            .as_deref()
            .is_some_and(|url| !url.trim().is_empty()),
        _ => false,
    }
}

struct ClassifyCtx {
    ai_seq: u32,
    prompt: String,
    user_literals: Vec<String>,
    /// (name, recorded value) for deterministic-producer vars.
    det_vars: Vec<(String, String)>,
}

/// Promotes one materialized browser action into replay steps: verified
/// Transform synths first, then the action itself with dynamic fields.
/// Every data field (value, url) must resolve dynamic or the whole AI step
/// stays AI-driven — half a cached flow is worse than none.
fn promote_material(
    material: &MaterializedStep,
    ctx: &ClassifyCtx,
    cache_counter: &mut u32,
) -> Result<Vec<PromotedStep>, String> {
    // Answer extracts re-read the live page (raw text, not the AI's summary
    // — the summary is judgment and stays AI-side).
    if material.kind == "extract" {
        return Ok(vec![PromotedStep {
            step: material.clone(),
            origin: "Re-reads live page".to_string(),
            transform: None,
        }]);
    }
    // Mechanical steps carry parameters, not data: scroll offsets, wait
    // durations, pressed keys, tab operations, upload paths, screenshots.
    // Freezing `300px` replays the same motion, not yesterday's answer —
    // these never enter provenance classification.
    if is_mechanical_kind(&material.kind) {
        return Ok(vec![PromotedStep {
            step: material.clone(),
            origin: "Runs free".to_string(),
            transform: None,
        }]);
    }
    // Discovered destinations stop the prefix: a thread, profile, or search
    // result the run found live is judgment, not transport. The residual AI
    // re-decides it from the prefix end-state.
    let nav_url: Option<&str> = match material.kind.as_str() {
        "navigate" | "tabOpen" => material.url.as_deref(),
        // Tab-switch carries its URL hint in `value`.
        "tabSwitch" => material.value.as_deref(),
        _ => None,
    };
    if let Some(url) = nav_url {
        if !url.contains("{{") {
            if let Some(reason) = discovery_reason(url, ctx) {
                return Err(reason);
            }
        }
    }
    let mut step = material.clone();
    let mut origins: Vec<String> = Vec::new();
    let mut synths: Vec<PromotedStep> = Vec::new();
    for field in ["value", "url"] {
        let current = match field {
            "value" => step.value.clone(),
            _ => step.url.clone(),
        };
        let Some(text) = current else { continue };
        if text.trim().is_empty() {
            continue;
        }
        // Tab-switch carries its URL hint in `value`, not `url` — it gets
        // the same domain-aware matching as navigation targets.
        let is_url = field == "url" || (field == "value" && step.kind == "tabSwitch");
        match classify_value(&text, ctx, cache_counter, is_url) {
            FieldPlan::Template(plan) => {
                if let Some(synth) = plan.synth {
                    synths.push(synth);
                }
                match field {
                    "value" => step.value = Some(plan.rewritten),
                    _ => step.url = Some(plan.rewritten),
                }
                push_origin(&mut origins, plan.origin);
            }
            FieldPlan::Frozen(origin) => push_origin(&mut origins, origin),
            FieldPlan::Unproven(reason) => {
                // A model-composed value stops the prefix too: the residual
                // AI recomposes it live from the prefix end-state.
                return Err(format!(
                    "step {} needs live judgment: {}",
                    describe_material(material),
                    reason
                ));
            }
        }
    }
    if synths.is_empty() && origins.is_empty() {
        // No data fields (clicks, presses): the locator IS the cache.
        origins.push("Runs free".to_string());
    }
    synths.push(PromotedStep {
        step,
        origin: origins.join(" · "),
        transform: None,
    });
    Ok(synths)
}

/// Step kinds whose fields are behavior parameters, not page data.
/// Navigation is NOT here (its URL gets domain matching); fills, types,
/// and selects are NOT here (their values are real data under strict rules).
fn is_mechanical_kind(kind: &str) -> bool {
    matches!(
        kind,
        "scroll" | "wait" | "press" | "screenshot" | "hover" | "tabOpen" | "tabClose" | "upload"
    )
}

/// Names why a navigation target is discovery rather than transport, or
/// `None` when the destination is user-nameable (host driven + every path
/// segment a prompt/user word + no query). Templated URLs never reach here.
fn discovery_reason(url: &str, ctx: &ClassifyCtx) -> Option<String> {
    let host = registrable_host(url)?;
    if !is_user_domain(url, ctx) {
        return Some(format!(
            "goes to {host}, somewhere the run found live — pinned finds go stale, so that choice stays AI-decided."
        ));
    }
    let words: std::collections::HashSet<String> = ctx
        .prompt
        .split(|c: char| !c.is_alphanumeric())
        .chain(
            ctx.user_literals
                .iter()
                .flat_map(|lit| lit.split(|c: char| !c.is_alphanumeric())),
        )
        .map(|word| word.to_ascii_lowercase())
        .filter(|word| !word.is_empty())
        .collect();
    let after_host = url
        .to_ascii_lowercase()
        .split(&host)
        .nth(1)
        .unwrap_or_default()
        .to_string();
    let (path, query) = match after_host.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (after_host, String::new()),
    };
    if !query.trim().is_empty() {
        return Some(format!(
            "carries a search/filter state ({}) — live state, re-decided each run.",
            truncate_preview(url)
        ));
    }
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        let segment_words: Vec<String> = segment
            .split(|c: char| !c.is_alphanumeric())
            .map(|word| word.to_ascii_lowercase())
            .filter(|word| !word.is_empty())
            .collect();
        if segment_words.is_empty() || segment_words.iter().any(|word| !words.contains(word)) {
            return Some(format!(
                "goes to {}, somewhere the run found live — pinned finds go stale, so that choice stays AI-decided.",
                truncate_preview(url)
            ));
        }
    }
    None
}

fn push_origin(origins: &mut Vec<String>, origin: String) {
    if !origins.iter().any(|existing| existing == &origin) {
        origins.push(origin);
    }
}

fn describe_material(material: &MaterializedStep) -> String {
    material
        .value
        .as_deref()
        .or(material.url.as_deref())
        .map(|v| format!("{} '{}'", material.kind, truncate_preview(v)))
        .unwrap_or_else(|| material.kind.clone())
}

fn truncate_preview(text: &str) -> String {
    const LIMIT: usize = 60;
    if text.chars().count() <= LIMIT {
        return text.to_string();
    }
    format!("{}…", text.chars().take(LIMIT).collect::<String>())
}

struct TemplatePlan {
    rewritten: String,
    origin: String,
    synth: Option<PromotedStep>,
}

enum FieldPlan {
    /// Rewritten value with live references, its origin label, and an
    /// optional verified Transform synth to splice ahead of the step.
    /// Boxed: the variants differ wildly in size.
    Template(Box<TemplatePlan>),
    /// Frozen user constant + origin label.
    Frozen(String),
    /// Cannot prove dynamic: stays AI, with the reason.
    Unproven(String),
}

/// Decides one field's fate. `cache_counter` mints `__cache_*` variables for
/// verified anonymous tools. `is_url` selects domain-aware matching for
/// navigation targets (see below); filled content stays strict.
fn classify_value(
    text: &str,
    ctx: &ClassifyCtx,
    cache_counter: &mut u32,
    is_url: bool,
) -> FieldPlan {
    // Already dynamic: templates re-resolve at replay.
    if text.contains("{{") {
        return FieldPlan::Template(Box::new(TemplatePlan {
            rewritten: text.to_string(),
            origin: "Re-reads live".to_string(),
            synth: None,
        }));
    }
    // Rebind page-produced values to their deterministic producer.
    let mut candidates = ctx.det_vars.clone();
    candidates.sort_by_key(|(_, value)| std::cmp::Reverse(value.len()));
    let mut rewritten = text.to_string();
    let mut bound: Vec<String> = Vec::new();
    for (name, value) in candidates
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
    {
        if rewritten.contains(value.as_str()) {
            rewritten = rewritten.replace(value.as_str(), &format!("{{{{{name}}}}}"));
            bound.push(name.clone());
        }
    }
    if !bound.is_empty() {
        let remainder = strip_templates(&rewritten);
        if remainder.trim().is_empty() || is_user_driven(&remainder, ctx) {
            return FieldPlan::Template(Box::new(TemplatePlan {
                rewritten,
                origin: format!("Re-reads live: {}", bound.join(", ")),
                synth: None,
            }));
        }
        // Partially rebound — the rest must still prove dynamic.
        return FieldPlan::Unproven(format!(
            "'{}' mixes fresh data with model-composed text no cached tool reproduces — that judgment stays live.",
            truncate_preview(text)
        ));
    }
    // User-driven literals freeze safely.
    if is_user_driven(text, ctx) {
        return FieldPlan::Frozen("Runs free".to_string());
    }
    // Navigation targets get domain-aware matching: the model normalizes
    // ("nairaland.com" → "https://www.nairaland.com/") but the SITE is the
    // human's choice — freezing the address replays the same destination,
    // not yesterday's data. Never applied to filled content, where a typed
    // URL may itself be page-composed (that stays strict above).
    if is_url && is_user_domain(text, ctx) {
        return FieldPlan::Frozen("Runs free".to_string());
    }
    // Anonymous-tool battery: verified cleanups over one fresh variable.
    if let Some((spec, var)) = auto_transform(text, ctx, cache_counter) {
        let synth = PromotedStep {
            step: MaterializedStep {
                kind: "transform".to_string(),
                url: None,
                selector: None,
                locator: None,
                value: None,
                key: None,
                meta: None,
                variable: Some(var.clone()),
                attribute: None,
            },
            origin: format!("Cleans: {}", spec.op),
            transform: Some(spec),
        };
        let op = synth
            .transform
            .as_ref()
            .map(|t| t.op.clone())
            .unwrap_or_else(|| "?".to_string());
        return FieldPlan::Template(Box::new(TemplatePlan {
            rewritten: format!("{{{{{var}}}}}"),
            origin: format!("Cleans: {op}"),
            synth: Some(synth),
        }));
    }
    FieldPlan::Unproven(format!(
        "'{}' was composed by the model from live page data — freezing it would replay yesterday's answer. It stays AI-driven.",
        truncate_preview(text)
    ))
}

fn strip_templates(text: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find("{{") {
        if let Some(rel) = out[start..].find("}}") {
            out.replace_range(start..start + rel + 2, "");
        } else {
            break;
        }
    }
    out
}

/// True when a navigation target's site is something the human drove: the
/// registrable host appears in the prompt or a step constant. Scheme, `www`,
/// path, and query are the model's normalization, not its judgment.
/// Either side containing the other counts only around a dotted host, so a
/// page-composed cousin (`nairaland.com.evil.test`) never matches.
fn is_user_domain(text: &str, ctx: &ClassifyCtx) -> bool {
    let Some(host) = registrable_host(text) else {
        return false;
    };
    let mut haystacks = vec![ctx.prompt.as_str()];
    haystacks.extend(ctx.user_literals.iter().map(|lit| lit.as_str()));
    // Tokens compare as parsed hosts — exact equality only. A plain
    // substring check would bless cousins (`nairaland.com.evil.test`
    // contains `nairaland.com`), so there isn't one.
    haystacks.iter().any(|hay| {
        hay.to_ascii_lowercase()
            .split_whitespace()
            .filter_map(registrable_host)
            .any(|token_host| token_host == host)
    })
}

/// Lowercased host of a URL-ish value with `www.` stripped. Returns `None`
/// for non-URLs and bare words, so only real addresses match.
fn registrable_host(text: &str) -> Option<String> {
    let trimmed = text.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
        return None;
    }
    let without_scheme = trimmed.rsplit("://").next().unwrap_or(trimmed.as_str());
    let host = without_scheme
        .split('/')
        .next()
        .unwrap_or(without_scheme)
        .split('@')
        .next_back()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let host = host.trim_matches(|c: char| !(c.is_alphanumeric() || c == '.' || c == '-'));
    if host.contains('.') && !host.starts_with('.') && !host.ends_with('.') {
        Some(host.to_string())
    } else {
        None
    }
}

/// True when the text is something the human drove: prompt words or another
/// step's constant. Never true for page-composed content.
fn is_user_driven(text: &str, ctx: &ClassifyCtx) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if ctx.prompt.contains(trimmed) {
        return true;
    }
    ctx.user_literals.iter().any(|lit| lit.contains(trimmed))
}

/// Anonymous-tool battery: tries low-risk cleanups of ONE fresh variable and
/// keeps the first that reproduces the recorded value byte-equal. Order is
/// risk order (identity-class first). Returns the spec plus the minted
/// variable the caller must reference.
fn auto_transform(
    text: &str,
    ctx: &ClassifyCtx,
    cache_counter: &mut u32,
) -> Option<(ValueTransform, String)> {
    for (name, value) in &ctx.det_vars {
        if value.len() > MAX_TRANSFORM_CHARS {
            continue;
        }
        let attempts: Vec<(&str, Vec<String>)> = vec![
            ("trim", vec![format!("{{{{{name}}}}}")]),
            ("lower", vec![format!("{{{{{name}}}}}")]),
            ("upper", vec![format!("{{{{{name}}}}}")]),
            ("lines", vec![format!("{{{{{name}}}}}"), "1".to_string()]),
        ];
        for (op, template_args) in attempts {
            let resolved: Vec<String> = template_args
                .iter()
                .map(|t| t.replace(&format!("{{{{{name}}}}}"), value))
                .collect();
            if let Ok(output) = eval_transform(op, &resolved) {
                if output == text {
                    *cache_counter += 1;
                    let var = format!("__cache_{}_{}", ctx.ai_seq, cache_counter);
                    return Some((
                        ValueTransform {
                            op: op.to_string(),
                            args: template_args,
                        },
                        var,
                    ));
                }
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn ctx() -> ClassifyCtx {
        ClassifyCtx {
            ai_seq: 3,
            prompt: "go to example.com and summarize".to_string(),
            user_literals: vec!["admin@example.com".to_string()],
            det_vars: vec![("topics".to_string(), "  Rust\nGo\n".to_string())],
        }
    }

    #[test]
    fn templates_and_user_literals_pass_through() {
        let mut counter = 0;
        let c = ctx();
        assert!(matches!(
            classify_value("hi {{topics}}", &c, &mut counter, false),
            FieldPlan::Template(_)
        ));
        assert!(matches!(
            classify_value("admin@example.com", &c, &mut counter, false),
            FieldPlan::Frozen(_)
        ));
        // Only exact prompt-driven text freezes: the prompt says
        // "example.com", so a full URL with a model-added scheme does not.
        assert!(matches!(
            classify_value("example.com", &c, &mut counter, false),
            FieldPlan::Frozen(_)
        ));
        assert!(matches!(
            classify_value("https://example.com", &c, &mut counter, false),
            FieldPlan::Unproven(_)
        ));
    }

    #[test]
    fn page_values_rebind_to_their_producer_var() {
        let mut counter = 0;
        let c = ctx();
        match classify_value("  Rust\nGo\n", &c, &mut counter, false) {
            FieldPlan::Template(plan) => {
                assert!(plan.rewritten.contains("{{topics}}"));
                assert!(plan.origin.contains("topics"));
            }
            FieldPlan::Frozen(_) | FieldPlan::Unproven(_) => {
                panic!("expected template rebind")
            }
        }
        // Mixed content (fresh data + model-composed words) stays AI: the
        // remainder "see !" is judgment, not data.
        assert!(matches!(
            classify_value("see   Rust\nGo\n!", &c, &mut counter, false),
            FieldPlan::Unproven(_)
        ));
    }

    #[test]
    fn cleaned_values_gain_a_verified_anonymous_tool() {
        let mut counter = 0;
        let c = ClassifyCtx {
            det_vars: vec![("raw".to_string(), "  Hello  ".to_string())],
            ..ctx()
        };
        match classify_value("Hello", &c, &mut counter, false) {
            FieldPlan::Template(plan) => {
                assert!(plan.rewritten.starts_with("{{__cache_"));
                assert!(plan.origin.contains("trim"));
                let synth = plan.synth.expect("battery emits the transform step");
                assert_eq!(synth.transform.as_ref().unwrap().op, "trim");
            }
            FieldPlan::Frozen(_) | FieldPlan::Unproven(_) => {
                panic!("expected verified trim")
            }
        }
    }

    #[test]
    fn navigation_targets_match_on_domain_not_spelling() {
        let mut counter = 0;
        let c = ctx();
        // The model normalized "example.com" → full URL: the SITE is the
        // human's choice, so a navigate target freezes.
        assert!(matches!(
            classify_value(
                "https://www.example.com/programming",
                &c,
                &mut counter,
                true
            ),
            FieldPlan::Frozen(_)
        ));
        // Same text as filled content stays strict: a typed URL may itself
        // be page-composed.
        assert!(matches!(
            classify_value(
                "https://www.example.com/programming",
                &c,
                &mut counter,
                false
            ),
            FieldPlan::Unproven(_)
        ));
        // Cousin domains never match.
        assert!(matches!(
            classify_value("https://example.com.evil.test/", &c, &mut counter, true),
            FieldPlan::Unproven(_)
        ));
        // Bare words are not addresses ("nairaland" appears nowhere here).
        assert!(matches!(
            classify_value("nairaland", &c, &mut counter, true),
            FieldPlan::Unproven(_)
        ));
    }

    #[test]
    fn model_composed_text_stays_ai_with_reason() {
        let mut counter = 0;
        let c = ctx();
        match classify_value(
            "Rust is a systems language with ownership",
            &c,
            &mut counter,
            false,
        ) {
            FieldPlan::Unproven(reason) => assert!(reason.contains("stays AI-driven")),
            FieldPlan::Template(_) | FieldPlan::Frozen(_) => {
                panic!("must not freeze a summary")
            }
        }
    }

    #[test]
    fn decides_mode_promotes_when_no_later_step_reads_the_answer() {
        use crate::human::playback::RecorderAction;
        let run = AiRunCapture {
            seq: 1,
            label: String::new(),
            succeeded: true,
            prompt: "visit https://example.com and report".to_string(),
            var_names: String::new(),
            actions: vec![RecorderAction {
                tool: "navigate".to_string(),
                arguments: serde_json::json!({"url": "https://example.com"}),
                locator: None,
                tab_url: None,
                succeeded: true,
            }],
            record_kinds: vec!["browser".to_string()],
            goto_seq: None,
            answer: r#"{"title": "Example"}"#.to_string(),
        };
        let rec = HumanRecording {
            schema_version: 1,
            recording_id: "h".to_string(),
            name: "n".to_string(),
            profile_id: "p".to_string(),
            engine: None,
            status: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
            duration_ms: 0,
            steps: vec![ai_step(1)],
            ai_fix_budget: None,
            warnings: Vec::new(),
        };
        let out = build_candidates(&rec, &[run], &HashMap::new());
        assert!(out[0].convertible);
        assert!(out[0].note.contains("not reproduced"));
        assert_eq!(out[0].steps.len(), 1);
    }

    fn ai_step(seq: u32) -> crate::human::recording::HumanStep {
        use crate::human::recording::HumanStepKind;
        crate::human::recording::HumanStep {
            dynamic: None,
            alert: None,
            seq,
            kind: HumanStepKind::Ai,
            label: None,
            selector: None,
            locator: None,
            tag: None,
            role: None,
            name: None,
            text: None,
            value: Some("visit https://example.com and report".to_string()),
            url: None,
            variable: None,
            attribute: None,
            key: None,
            condition: None,
            resilience: None,
            page_url: None,
            frame_selector: None,
            meta: Default::default(),
            transform: None,
            script: None,
            run_recording: None,
        }
    }

    fn capture(
        actions: Vec<crate::human::playback::RecorderAction>,
        kinds: Vec<String>,
    ) -> AiRunCapture {
        AiRunCapture {
            seq: 1,
            label: String::new(),
            succeeded: true,
            prompt: String::new(),
            var_names: "output".to_string(),
            actions,
            record_kinds: kinds,
            goto_seq: None,
            answer: String::new(),
        }
    }

    fn failed_action(tool: &str) -> crate::human::playback::RecorderAction {
        crate::human::playback::RecorderAction {
            tool: tool.to_string(),
            arguments: serde_json::json!({}),
            locator: None,
            tab_url: None,
            succeeded: false,
        }
    }

    #[test]
    fn diagnosis_names_counts_and_failed_tools() {
        let run = capture(vec![failed_action("click")], vec!["browser".to_string()]);
        let reason = gate_diagnosis(&run, &run.actions, &run.record_kinds);
        assert!(reason.contains("click"), "names the failed tool: {reason}");

        let gap = capture(
            Vec::new(),
            vec!["browser".to_string(), "browser".to_string()],
        );
        let reason = gate_diagnosis(&gap, &gap.actions, &gap.record_kinds);
        assert!(reason.contains('2'), "states the call count: {reason}");
        assert!(reason.contains('0'), "states the captured count: {reason}");
    }

    fn click_action(selector: &str, succeeded: bool) -> crate::human::playback::RecorderAction {
        crate::human::playback::RecorderAction {
            tool: "click".to_string(),
            arguments: serde_json::json!({}),
            locator: Some(crate::automation::model::Locator::Css {
                selector: selector.to_string(),
            }),
            tab_url: None,
            succeeded,
        }
    }

    #[test]
    fn failed_calls_drop_out_on_successful_runs() {
        // On a fully successful run a failed call contributed nothing: the
        // retried #go is covered by its success, and the untwinned #other
        // is a dead end the run routed around. Only proven actions cache.
        let actions = vec![
            click_action("#go", false),
            click_action("#go", true),
            click_action("#other", false),
        ];
        let kinds = vec![
            "browser".to_string(),
            "browser".to_string(),
            "browser".to_string(),
        ];
        let (kept_actions, kept_kinds) = drop_failed_actions(&actions, &kinds);
        assert_eq!(kept_actions.len(), 1);
        assert!(kept_actions[0].succeeded);
        assert_eq!(kept_kinds.len(), 1);
    }

    #[test]
    fn drop_keeps_non_browser_records_untouched() {
        let actions = vec![click_action("#go", false), click_action("#go", true)];
        let kinds = vec![
            "browser".to_string(),
            "connector".to_string(),
            "browser".to_string(),
        ];
        let (kept_actions, kept_kinds) = drop_failed_actions(&actions, &kinds);
        assert_eq!(kept_actions.len(), 1);
        assert_eq!(
            kept_kinds,
            vec!["connector".to_string(), "browser".to_string()]
        );
    }

    fn material(kind: &str, value: Option<&str>, url: Option<&str>) -> MaterializedStep {
        MaterializedStep {
            kind: kind.to_string(),
            url: url.map(str::to_string),
            selector: None,
            locator: None,
            value: value.map(str::to_string),
            key: None,
            meta: None,
            variable: None,
            attribute: None,
        }
    }

    #[test]
    fn mechanical_parameters_skip_provenance() {
        let mut counter = 0;
        let c = ctx();
        // A scroll offset is motion, not data — it freezes as Runs free.
        let promoted = promote_material(&material("scroll", Some("300"), None), &c, &mut counter)
            .expect("scroll promotes");
        assert_eq!(promoted.len(), 1);
        assert_eq!(promoted[0].origin, "Runs free");
        // A tab-switch URL hint gets navigation-grade domain matching.
        let promoted = promote_material(
            &material("tabSwitch", Some("https://www.example.com"), None),
            &c,
            &mut counter,
        )
        .expect("tabSwitch promotes");
        assert!(
            promoted[0].origin.contains("Runs free") || promoted[0].origin.contains("Re-reads")
        );
    }

    fn board_ctx() -> ClassifyCtx {
        ClassifyCtx {
            ai_seq: 1,
            prompt: "visit nairaland.com go to programming section".to_string(),
            user_literals: vec![],
            det_vars: vec![],
        }
    }

    #[test]
    fn discovery_stops_at_found_pages_but_keeps_transport() {
        let c = board_ctx();
        // Board: every path word is a prompt word → transport.
        assert!(discovery_reason("https://www.nairaland.com/programming", &c).is_none());
        // Homepage: no path → transport.
        assert!(discovery_reason("https://www.nairaland.com", &c).is_none());
        // Topic with numeric id + unknown slug → found live.
        assert!(discovery_reason(
            "https://www.nairaland.com/8756545/cybersecurity-reconnaissance",
            &c
        )
        .is_some());
        // External host never mentioned → found live.
        assert!(discovery_reason("https://example.com/x", &c).is_some());
        // Search/filter state → live state.
        assert!(discovery_reason("https://www.nairaland.com/programming?q=x", &c).is_some());
    }

    fn nav_action(url: &str) -> crate::human::playback::RecorderAction {
        crate::human::playback::RecorderAction {
            tool: "navigate".to_string(),
            arguments: serde_json::json!({"url": url}),
            locator: None,
            tab_url: None,
            succeeded: true,
        }
    }

    fn single_ai_recording(prompt: &str) -> HumanRecording {
        let mut rec = HumanRecording {
            schema_version: 1,
            recording_id: "h".to_string(),
            name: "n".to_string(),
            profile_id: "p".to_string(),
            engine: None,
            status: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
            duration_ms: 0,
            steps: vec![ai_step(1)],
            ai_fix_budget: None,
            warnings: Vec::new(),
        };
        rec.steps[0].value = Some(prompt.to_string());
        rec
    }

    #[test]
    fn prefix_caches_and_residual_ai_continues() {
        let prompt = "visit nairaland.com go to programming section";
        let run = AiRunCapture {
            seq: 1,
            label: String::new(),
            succeeded: true,
            prompt: prompt.to_string(),
            var_names: String::new(),
            actions: vec![
                nav_action("https://www.nairaland.com/programming"),
                nav_action("https://www.nairaland.com/8756545/some-topic"),
            ],
            record_kinds: vec!["browser".to_string(), "browser".to_string()],
            goto_seq: None,
            answer: String::new(),
        };
        let rec = single_ai_recording(prompt);
        let out = build_candidates(&rec, &[run], &HashMap::new());
        assert!(out[0].convertible);
        assert!(out[0].residual_ai, "discovery continues live");
        assert_eq!(out[0].steps.len(), 1, "only the transport prefix caches");
        assert_eq!(out[0].steps[0].step.kind, "navigate");
    }

    #[test]
    fn empty_prefix_fails_instead_of_saving_nothing() {
        let prompt = "visit nairaland.com go to programming section";
        let run = AiRunCapture {
            seq: 1,
            label: String::new(),
            succeeded: true,
            prompt: prompt.to_string(),
            var_names: String::new(),
            actions: vec![nav_action("https://www.nairaland.com/8756545/some-topic")],
            record_kinds: vec!["browser".to_string()],
            goto_seq: None,
            answer: String::new(),
        };
        let rec = single_ai_recording(prompt);
        let out = build_candidates(&rec, &[run], &HashMap::new());
        assert!(!out[0].convertible);
        assert!(out[0].reason.contains("nothing safely cacheable"));
    }

    #[test]
    fn failed_ai_subtask_is_not_promotable() {
        let prompt = "visit https://example.com and report";
        let mut run = capture(
            vec![crate::human::playback::RecorderAction {
                tool: "navigate".to_string(),
                arguments: serde_json::json!({"url": "https://example.com"}),
                locator: None,
                tab_url: None,
                succeeded: true,
            }],
            vec!["browser".to_string()],
        );
        run.prompt = prompt.to_string();
        run.succeeded = false;
        let rec = single_ai_recording(prompt);
        let out = build_candidates(&rec, &[run], &HashMap::new());
        assert!(out.is_empty(), "a failed subtask proves nothing");
    }

    #[test]
    fn gate_refusal_names_branching() {
        let run = AiRunCapture {
            seq: 1,
            label: String::new(),
            succeeded: true,
            prompt: String::new(),
            var_names: "output".to_string(),
            actions: Vec::new(),
            record_kinds: Vec::new(),
            goto_seq: Some(4),
            answer: "done".to_string(),
        };
        let rec = HumanRecording {
            schema_version: 1,
            recording_id: "h".to_string(),
            name: "n".to_string(),
            profile_id: "p".to_string(),
            engine: None,
            status: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
            duration_ms: 0,
            steps: Vec::new(),
            ai_fix_budget: None,
            warnings: Vec::new(),
        };
        let out = build_candidates(&rec, &[run], &HashMap::new());
        assert!(!out[0].convertible);
        assert!(out[0].reason.contains("branching"));
    }
}

/// Anchors a residual AI prompt to the cached prefix end-state. The anchor
/// states established facts (steps that ran, with their targets) and orders
/// continuation from the CURRENT page — it never rewrites the user's task,
/// which follows verbatim. Idempotent: an already-anchored prompt is left
/// alone so re-promotion never stacks anchors.
pub(crate) fn anchor_residual_prompt(original: &str, prefix: &[HumanStep]) -> String {
    const MARKER: &str = "[Continuing from cached steps";
    if original.contains(MARKER) {
        return original.to_string();
    }
    let mut done: Vec<String> = Vec::new();
    for (index, step) in prefix.iter().enumerate().take(10) {
        done.push(format!("{}. {}", index + 1, describe_prefix_step(step)));
    }
    if prefix.len() > 10 {
        done.push(format!("…and {} more", prefix.len() - 10));
    }
    // Do-not-revisit list: every destination the prefix already reached.
    // Names beat disclaimers — a model told "don't redo" still re-surveys;
    // a model told "do not navigate to /programming" has nothing to obey
    // except the order.
    let mut visited: Vec<String> = Vec::new();
    for step in prefix.iter() {
        if matches!(
            step.kind,
            HumanStepKind::Navigate | HumanStepKind::TabSwitch | HumanStepKind::TabOpen
        ) {
            if let Some(url) = step.url.as_deref().or(step.value.as_deref()) {
                let short = url.chars().take(100).collect::<String>();
                if !visited.iter().any(|seen| seen == &short) {
                    visited.push(short);
                }
            }
        }
    }
    // Fresh data: variables the prefix just produced. The residual must use
    // these, not re-read the pages they came from.
    let mut fresh: Vec<String> = Vec::new();
    for step in prefix.iter() {
        if matches!(
            step.kind,
            HumanStepKind::Extract | HumanStepKind::Transform | HumanStepKind::SetVariable
        ) {
            if let Some(var) = step.variable.as_deref() {
                if !fresh.iter().any(|seen| seen == var) {
                    fresh.push(var.to_string());
                }
            }
        }
    }
    let mut orders =
        String::from("[You are on the resulting page now. Continue from the CURRENT page state.]");
    if !visited.is_empty() {
        orders.push_str(&format!(
            "\n[Do not navigate to these again — you are already past them: {}]",
            visited.join(", ")
        ));
    }
    if !fresh.is_empty() {
        orders.push_str(&format!(
            "\n[Fresh data already available, use it, do not re-read the pages: {}]",
            fresh
                .iter()
                .map(|var| format!("{{{{{var}}}}}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    format!(
        "{MARKER} — already done, do not redo:]\n{}\n{orders}\n\nTask:\n{original}",
        done.join("\n")
    )
}

/// One functional line per cached prefix step for the residual anchor.
fn describe_prefix_step(step: &HumanStep) -> String {
    let target = step
        .url
        .as_deref()
        .or(step.value.as_deref())
        .or(step.key.as_deref())
        .unwrap_or_default();
    let target = target.chars().take(120).collect::<String>();
    match step.kind {
        HumanStepKind::Navigate => format!("Navigated to {target}"),
        HumanStepKind::Extract => match step.variable.as_deref() {
            Some(var) => format!("Read page content into {{{{{var}}}}}"),
            None => "Read page content".to_string(),
        },
        HumanStepKind::Transform => match step.variable.as_deref() {
            Some(var) => format!("Computed {{{{{var}}}}}"),
            None => "Cleaned a value".to_string(),
        },
        HumanStepKind::Click => "Clicked onward".to_string(),
        HumanStepKind::Fill | HumanStepKind::Type => "Filled a field".to_string(),
        HumanStepKind::Wait => "Waited for load".to_string(),
        _ => format!("Ran {}", format!("{:?}", step.kind).to_ascii_lowercase()),
    }
}

pub fn promoted_to_step(
    promoted: &PromotedStep,
    seq: u32,
    ai_seq: u32,
) -> Result<HumanStep, KeresError> {
    let kind = match promoted.step.kind.as_str() {
        "navigate" => HumanStepKind::Navigate,
        "click" => HumanStepKind::Click,
        "doubleClick" | "double_click" => HumanStepKind::DoubleClick,
        "fill" => HumanStepKind::Fill,
        "type" => HumanStepKind::Type,
        "press" => HumanStepKind::Press,
        "select" => HumanStepKind::Select,
        "scroll" => HumanStepKind::Scroll,
        "hover" => HumanStepKind::Hover,
        "extract" => HumanStepKind::Extract,
        "wait" => HumanStepKind::Wait,
        "tabOpen" | "tab_open" => HumanStepKind::TabOpen,
        "tabSwitch" | "tab_switch" => HumanStepKind::TabSwitch,
        "tabClose" | "tab_close" => HumanStepKind::TabClose,
        "clipboardCopy" | "clipboard_copy" => HumanStepKind::ClipboardCopy,
        "clipboardPaste" | "clipboard_paste" => HumanStepKind::ClipboardPaste,
        "upload" => HumanStepKind::Upload,
        "screenshot" => HumanStepKind::Screenshot,
        "read" => HumanStepKind::Read,
        "write" => HumanStepKind::Write,
        "setVariable" | "set_variable" => HumanStepKind::SetVariable,
        "transform" => HumanStepKind::Transform,
        other => {
            return Err(KeresError::invalid_argument(format!(
                "promoted step kind '{other}' has no replay form — keeping the AI step"
            )))
        }
    };
    let mut meta = promoted.step.meta.clone().unwrap_or_default();
    meta.insert("promoted".to_string(), format!("ai:{ai_seq}"));
    meta.insert("cache_origin".to_string(), promoted.origin.clone());
    Ok(HumanStep {
        dynamic: None,
        alert: None,
        seq,
        kind,
        // Visible provenance in step strips: the cached copy reads as what
        // it is (transport, live re-reads, cleanups) instead of mysterious
        // frozen actions.
        label: Some(format!("Cached — {}", promoted.origin)),
        selector: promoted.step.selector.clone(),
        locator: promoted.step.locator.clone(),
        tag: None,
        role: None,
        name: None,
        text: None,
        value: promoted.step.value.clone(),
        url: promoted.step.url.clone(),
        variable: promoted.step.variable.clone(),
        attribute: promoted.step.attribute.clone(),
        key: promoted.step.key.clone(),
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta,
        transform: promoted.transform.clone(),
        script: None,
        run_recording: None,
    })
}
