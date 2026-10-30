//! AI-authored Rhai recipes over fixed Rust primitives (Script steps).
//!
//! The contract, from the architecture decision: **Rust is the kitchen,
//! Rhai is the recipe.** The engine below exposes exactly the registered
//! primitives — file ops inside one sandboxed directory, data parsing,
//! CSV, regex, randomness, capped HTTP, time, and Keres handoffs — and
//! nothing else. Scripts inherit their recording's authority (like
//! Transform and Loop steps, they never prompt); safety comes from the
//! primitive boundaries, the operations budget, and the authoring gate
//! that only stores a script after executing it byte-equal against live
//! inputs. Replay therefore costs zero model calls: execution, not
//! judgment.
//!
//! Deliberately NOT exposed: filesystem outside the script root (every
//! path goes through the workspace sandbox resolver), raw sockets,
//! processes, module imports, or `eval` (all disabled at engine build).
//!
//! Recipe idiom the AI guidance must teach: Rhai string calls MUTATE in
//! place and return unit (`s.trim()`, `s.replace(a, b)`, `s.make_upper()`
//! change `s`; there is no string `to_upper()`). Recipes copy-then-mutate:
//! `let clean = raw; clean.replace("$", ""); clean.trim();`.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc, Mutex,
};
use std::time::Duration;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use rhai::{Dynamic, Engine, EvalAltResult, ImmutableString, Map, Scope};
use serde_json::Value;

use crate::agent::workspace::{resolve_sandboxed, MAX_COLUMNS, MAX_FILE_BYTES};
use crate::errors::{ErrorCategory, KeresError};

/// Version of the registered primitive surface. Stored on every Script
/// step; a bump marks existing scripts for re-verification instead of
/// silently changing what their source means.
///
/// v2 (Oct-16): BeautifulSoup-parity HTML operations added — `element_text`,
/// `element_tag`, `element_attrs`, `element_classes`, `element_has_class`,
/// `find_within`, `find_containing`, `clean_html`, `normalize_text`,
/// `unescape_html`, `join_url`, `dedupe`, plus `:contains()` support in
/// `parse_html`. Additive only: v1 scripts keep their exact meaning.
///
/// v3 (Oct-20): document data and folder operations added — `read_document`,
/// `read_spreadsheet`, `read_json_file`, `write_markdown`,
/// `write_spreadsheet` (csv or xlsx), plus `create_dir`, `delete_file`,
/// `delete_dir`, `rename_file`, `copy_file`, `move_file`, `list_dir`,
/// `file_size`, `path_exists`. Additive only: v1/v2 scripts keep their exact
/// meaning.
///
/// v4 (Oct-23): data-cleaning tools — non-mutating text functions
/// (`text_trim`, `text_replace`, `text_split`, `text_join`, `slugify`,
/// `slug_to_title`, `strip_html_tags`, …), advanced regex
/// (`regex_extract_all`, `regex_captures`, `regex_captures_all`,
/// `regex_split`, `regex_count`, `regex_replace_first`, `regex_escape`),
/// URL decomposition (`is_url`, `url_host`, `url_path`, `url_segments`,
/// `url_shape`, `url_query`, `url_basename`, `extract_urls`, `strip_urls`,
/// `url_decode`, `url_encode`), and row cleaning (`filter_rows`,
/// `dedupe_rows`, `select_columns`, `sort_rows`, `pluck_column`,
/// `count_by`, `flatten`). Additive only: v1–v3 scripts keep their exact
/// meaning.
pub const SCRIPT_PRIMITIVES_VERSION: u32 = 4;

/// Oldest recipe version this runtime still executes. v2 only ADDED
/// primitives, so v1 recipes keep their exact meaning and must not be
/// invalidated on upgrade (backward compatibility is a product promise,
/// not a nicety). Raise this floor only when a bump actually changes the
/// meaning of an existing primitive — and migrate those recipes then, not
/// by breaking replay.
pub const SCRIPT_MIN_COMPATIBLE_VERSION: u32 = 1;

/// Engine budgets: an infinite loop dies on operations, a giant allocation
/// dies on size caps, deep recursion dies on call levels. These are
/// anti-hang engineering, not permissions — scripts already run with
/// their recording's authority.
pub const SCRIPT_MAX_OPERATIONS: u64 = 500_000;
pub const SCRIPT_MAX_CALL_LEVELS: usize = 32;
pub const SCRIPT_MAX_STRING_SIZE: usize = 500_000;
pub const SCRIPT_MAX_ARRAY_SIZE: usize = 5_000;
pub const SCRIPT_MAX_MAP_SIZE: usize = 1_000;
pub const SCRIPT_MAX_VARIABLES: usize = 256;
/// Per-execution HTTP call ceiling (abuse control for replay loops).
pub const SCRIPT_MAX_HTTP_CALLS: u32 = 5;
pub const SCRIPT_HTTP_TIMEOUT_SECS: u64 = 15;
pub const SCRIPT_MAX_HTTP_BYTES: usize = 1024 * 1024;
/// CSV bounds mirror the workspace table caps.
pub const SCRIPT_MAX_CSV_ROWS: usize = 2000;
pub const SCRIPT_MAX_CELL_CHARS: usize = 2000;
/// Regex guard: one pattern compiles per call, input capped, no backtrack
/// bombs survive the operations budget anyway.
pub const SCRIPT_MAX_REGEX_INPUT: usize = 200_000;
/// HTML input cap for parse primitives.
pub const SCRIPT_MAX_HTML_BYTES: usize = 1024 * 1024;
/// Random string length cap.
pub const SCRIPT_MAX_RANDOM_LEN: usize = 256;

/// The AI-authored recipe stored on a Script step. `verified_output_hash`
/// is the SHA-256 of the authoring run's output — replay trusts verified
/// scripts (like cached Transforms), and a primitive-surface bump
/// re-verifies instead of re-running blindly.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSpec {
    pub source: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_output_hash: Option<String>,
}

/// External-effect sender (Composio handoff). Injected by hosts that own
/// the integration; playback passes `None` and the primitive fails
/// honestly naming the missing wiring instead of pretending to send.
pub type ExternalSender = Arc<dyn Fn(&str, &str) -> Result<String, String> + Send + Sync>;

/// Execution context: the sandbox root, determinism seed, and budgets.
/// Shared across a single execution's primitive closures.
pub struct ScriptCtx {
    pub files_root: PathBuf,
    pub seed: u64,
    pub composio: Option<ExternalSender>,
    http_used: AtomicU32,
    rng: Mutex<StdRng>,
}

impl ScriptCtx {
    pub fn new(files_root: PathBuf, seed: u64) -> Self {
        Self {
            files_root,
            seed,
            composio: None,
            http_used: AtomicU32::new(0),
            rng: Mutex::new(StdRng::seed_from_u64(seed)),
        }
    }

    pub fn with_composio(mut self, sender: ExternalSender) -> Self {
        self.composio = Some(sender);
        self
    }
}

fn script_error(code: &'static str, message: String) -> KeresError {
    KeresError::new(code, ErrorCategory::Agent, message)
}

fn runtime_error(message: String) -> Box<EvalAltResult> {
    message.into()
}

/// Map-key constructor without naming Rhai's private key alias: the target
/// type is inferred at each insert site.
fn ident<K>(key: &str) -> K
where
    K: for<'a> From<&'a str>,
{
    key.into()
}

fn dyn_str(value: &Dynamic) -> Option<String> {
    value
        .clone()
        .try_cast::<ImmutableString>()
        .map(|text| text.to_string())
}

fn map_get<'a>(map: &'a Map, key: &str) -> Option<&'a Dynamic> {
    // Map keys are Rhai's private alias (unnameable, and generic lookup
    // will not infer); a linear scan sidesteps both. Script maps are
    // tiny — no perf concern.
    map.iter()
        .find(|(existing, _)| existing.as_str() == key)
        .map(|(_, value)| value)
}

/// Attribute read off an element map: missing attributes are "" (never
/// an error), names match case-insensitively. Pure — shared by the
/// `extract_attribute` primitive and unit tests.
fn element_attr(element: &Map, attr: &str) -> String {
    if attr.trim().is_empty() {
        return String::new();
    }
    let wanted = attr.trim().to_ascii_lowercase();
    map_get(element, "attrs")
        .and_then(|attrs| attrs.clone().try_cast::<Map>())
        .and_then(|attrs| map_get(&attrs, &wanted).and_then(dyn_str))
        .unwrap_or_default()
}

/// Maps engine failures to Keres codes. Budget exhaustion gets its own
/// code (it means "script too heavy", not "script wrong"); everything
/// else rides the engine's message, which already names the cause.
fn map_engine_error(error: &EvalAltResult) -> KeresError {
    if matches!(error, EvalAltResult::ErrorTooManyOperations(..)) {
        return script_error(
            "SCRIPT_BUDGET_EXCEEDED",
            format!("script exceeded the operations budget: {error}"),
        );
    }
    let text = error.to_string();
    if text.contains("syntax error") || text.contains("Syntax error") || text.contains("expecting")
    {
        return script_error("SCRIPT_SYNTAX", format!("script does not parse: {text}"));
    }
    script_error("SCRIPT_RUNTIME", format!("script failed: {text}"))
}

// --- Dynamic <-> JSON ---------------------------------------------------------

fn dynamic_to_json(value: Dynamic) -> Result<Value, String> {
    if value.is_unit() {
        return Ok(Value::Null);
    }
    if let Some(text) = dyn_str(&value) {
        return Ok(Value::String(text));
    }
    if let Ok(num) = value.as_int() {
        return Ok(Value::Number(num.into()));
    }
    if let Ok(flag) = value.as_bool() {
        return Ok(Value::Bool(flag));
    }
    if let Ok(float) = value.as_float() {
        return Ok(Value::Number(
            serde_json::Number::from_f64(float)
                .ok_or_else(|| "non-finite numbers cannot leave a script".to_string())?,
        ));
    }
    if value.is_array() {
        let array = value
            .try_cast::<rhai::Array>()
            .ok_or_else(|| "script array unreadable".to_string())?;
        let mut out = Vec::with_capacity(array.len().min(SCRIPT_MAX_ARRAY_SIZE));
        for entry in array {
            out.push(dynamic_to_json(entry)?);
        }
        return Ok(Value::Array(out));
    }
    if value.is_map() {
        let map = value
            .try_cast::<Map>()
            .ok_or_else(|| "script map unreadable".to_string())?;
        let mut out = serde_json::Map::with_capacity(map.len());
        for (key, entry) in map {
            out.insert(key.to_string(), dynamic_to_json(entry)?);
        }
        return Ok(Value::Object(out));
    }
    Err(
        "unsupported script value (only null/bool/number/string/array/map cross the boundary)"
            .to_string(),
    )
}

fn json_to_dynamic(value: &Value) -> Dynamic {
    match value {
        Value::Null => Dynamic::UNIT,
        Value::Bool(flag) => Dynamic::from(*flag),
        Value::Number(num) => {
            if let Some(int) = num.as_i64() {
                Dynamic::from(int)
            } else if let Some(float) = num.as_f64() {
                Dynamic::from(float)
            } else {
                Dynamic::UNIT
            }
        }
        Value::String(text) => Dynamic::from(text.clone()),
        Value::Array(items) => Dynamic::from(
            items
                .iter()
                .take(SCRIPT_MAX_ARRAY_SIZE)
                .map(json_to_dynamic)
                .collect::<Vec<Dynamic>>(),
        ),
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, entry) in map.iter().take(SCRIPT_MAX_MAP_SIZE) {
                out.insert(ident(key.as_str()), json_to_dynamic(entry));
            }
            Dynamic::from(out)
        }
    }
}

/// Result rendering for `step.variable`: strings stay raw (a variable
/// holding `a,b,c`, not `"a,b,c"`); structures serialize compactly.
pub fn render_result(value: Dynamic) -> Result<String, String> {
    if let Some(text) = dyn_str(&value) {
        return Ok(text);
    }
    serde_json::to_string(&dynamic_to_json(value)?)
        .map_err(|error| format!("script result is not serializable: {error}"))
}

/// Empty-result sniff for the generate-and-prove loop: a draft that runs
/// but finds nothing usually missed its selectors (the observed topics
/// failure), so it earns a repair attempt instead of shipping as
/// "verified". Explicit user verifies keep rule 7 (empty can be correct —
/// the user judges). Pure, unit-tested.
pub fn is_empty_result(output: &str) -> bool {
    let text = output.trim();
    text.is_empty() || text == "[]" || text == "{}" || text == "null"
}

// --- engine -------------------------------------------------------------------

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(text.as_bytes());
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest.as_slice() {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn el_text(element: &scraper::ElementRef<'_>) -> String {
    element
        .text()
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn element_map(element: &scraper::ElementRef<'_>) -> Map {
    let mut attrs = Map::new();
    for (name, value) in element.value().attrs() {
        attrs.insert(ident(name), Dynamic::from(value.to_string()));
    }
    let mut map = Map::new();
    map.insert(
        ident("tag"),
        Dynamic::from(element.value().name().to_string()),
    );
    map.insert(ident("html"), Dynamic::from(element.html()));
    map.insert(ident("text"), Dynamic::from(el_text(element)));
    map.insert(ident("attrs"), Dynamic::from(attrs));
    map
}

fn element_texts(elements: &[Map]) -> String {
    elements
        .iter()
        .filter_map(|element| map_get(element, "text").and_then(dyn_str))
        .collect::<Vec<_>>()
        .join("\n")
}

fn select_elements(html: &str, selector: &str) -> Result<Vec<Map>, Box<EvalAltResult>> {
    if html.len() > SCRIPT_MAX_HTML_BYTES {
        return Err(runtime_error(format!(
            "HTML input exceeds the {} byte script limit",
            SCRIPT_MAX_HTML_BYTES
        )));
    }
    let document = scraper::Html::parse_document(html);
    // Empty selector reads the whole document (BeautifulSoup-style):
    // one handle with the full text, so extract_text(html, "") just works
    // instead of failing on an unparseable selector.
    if selector.trim().is_empty() {
        let body = scraper::Selector::parse("body").expect("static selector");
        let text = document
            .select(&body)
            .next()
            .map(|element| el_text(&element))
            .unwrap_or_default();
        let mut doc = Map::new();
        doc.insert(ident("tag"), Dynamic::from("document"));
        doc.insert(ident("html"), Dynamic::from(html.to_string()));
        doc.insert(ident("text"), Dynamic::from(text));
        doc.insert(ident("attrs"), Dynamic::from(Map::new()));
        return Ok(vec![doc]);
    }
    let sel = scraper::Selector::parse(selector).map_err(|error| {
        runtime_error(format!(
            "selector '{selector}' does not parse ({error}) — use standard CSS (tag, [id=], .class, [attr], [attr=value], [attr^=], [attr$=], [attr*=], descendant, >, +, ~, :first-child, :nth-of-type(), comma lists); read text with element_text/extract_text, filter text with find_containing(html, selector, \"text\")"
        ))
    })?;
    Ok(document
        .select(&sel)
        .take(1000)
        .map(|element| element_map(&element))
        .collect())
}

fn check_http_budget(ctx: &Arc<ScriptCtx>) -> Result<(), Box<EvalAltResult>> {
    let used = ctx.http_used.fetch_add(1, Ordering::SeqCst);
    if used >= SCRIPT_MAX_HTTP_CALLS {
        return Err(runtime_error(format!(
            "HTTP call ceiling reached ({} per execution)",
            SCRIPT_MAX_HTTP_CALLS
        )));
    }
    Ok(())
}

fn http_result(status: u16, body: String) -> Dynamic {
    let mut map = Map::new();
    map.insert(ident("status"), Dynamic::from(i64::from(status)));
    map.insert(ident("body"), Dynamic::from(body));
    Dynamic::from(map)
}

fn http_call(
    ctx: &Arc<ScriptCtx>,
    method: &str,
    url: &str,
    body: Option<&str>,
) -> Result<Dynamic, Box<EvalAltResult>> {
    check_http_budget(ctx)?;
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err(runtime_error(
            "http primitives only speak http(s) — pass a full URL".to_string(),
        ));
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(SCRIPT_HTTP_TIMEOUT_SECS))
        .build();
    let response = match method {
        "GET" => agent.get(url).call(),
        "POST" => agent
            .post(url)
            .set("Content-Type", "application/json")
            .send_string(body.unwrap_or("")),
        _ => return Err(runtime_error("unreachable http method".to_string())),
    };
    // ureq errors on 4xx/5xx — but the STATUS is the answer for scripts
    // (retry/skip logic needs it), so recover status + body either way.
    let (status, text) = match response {
        Ok(ok) => {
            let status = ok.status();
            let text = ok.into_string().unwrap_or_default();
            (status, text)
        }
        Err(ureq::Error::Status(code, resp)) => (code, resp.into_string().unwrap_or_default()),
        Err(ureq::Error::Transport(transport)) => {
            return Err(runtime_error(format!(
                "request failed in transport: {transport}"
            )));
        }
    };
    if text.len() > SCRIPT_MAX_HTTP_BYTES {
        return Err(runtime_error(format!(
            "response exceeds the {} byte script limit",
            SCRIPT_MAX_HTTP_BYTES
        )));
    }
    Ok(http_result(status, text))
}

fn csv_rows_from_dynamic(rows: Dynamic) -> Result<Vec<Vec<String>>, Box<EvalAltResult>> {
    let array = rows
        .try_cast::<rhai::Array>()
        .ok_or_else(|| runtime_error("csv rows must be an array of arrays".to_string()))?;
    if array.len() > SCRIPT_MAX_CSV_ROWS {
        return Err(runtime_error(format!(
            "csv exceeds the {SCRIPT_MAX_CSV_ROWS} row script limit"
        )));
    }
    let mut out = Vec::with_capacity(array.len());
    for row in array {
        let cells = row
            .try_cast::<rhai::Array>()
            .ok_or_else(|| runtime_error("each csv row must be an array of cells".to_string()))?;
        if cells.len() > MAX_COLUMNS {
            return Err(runtime_error(format!(
                "csv rows may carry at most {MAX_COLUMNS} columns"
            )));
        }
        let mut line = Vec::with_capacity(cells.len());
        for cell in cells {
            let text = match dyn_str(&cell) {
                Some(text) => text,
                None => render_result(cell).map_err(runtime_error)?,
            };
            if text.len() > SCRIPT_MAX_CELL_CHARS {
                return Err(runtime_error(format!(
                    "csv cells may carry at most {SCRIPT_MAX_CELL_CHARS} characters"
                )));
            }
            line.push(text);
        }
        out.push(line);
    }
    Ok(out)
}

/// One flat row of cells (a header line) — accepts an array of strings.
fn csv_row_from_dynamic(cells: Dynamic) -> Result<Vec<String>, Box<EvalAltResult>> {
    let array = cells
        .try_cast::<rhai::Array>()
        .ok_or_else(|| runtime_error("a header row must be an array of cells".to_string()))?;
    let mut line = Vec::with_capacity(array.len());
    for cell in array {
        let text = match dyn_str(&cell) {
            Some(text) => text,
            None => render_result(cell).map_err(runtime_error)?,
        };
        line.push(text);
    }
    Ok(line)
}

/// Writes rows to a CSV or an XLSX, chosen by the file extension.
fn write_table_file(
    target: &Path,
    display: &str,
    header: &[String],
    rows: &[Vec<String>],
) -> Result<usize, Box<EvalAltResult>> {
    let extension = target
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if extension == "xlsx" {
        let mut workbook = rust_xlsxwriter::Workbook::new();
        let sheet = workbook.add_worksheet();
        for (column, title) in header.iter().enumerate() {
            sheet
                .write(0, column as u16, title)
                .map_err(|error| runtime_error(format!("unable to write header: {error}")))?;
        }
        for (row_index, row) in rows.iter().enumerate() {
            for (column, cell) in row.iter().enumerate() {
                sheet
                    .write_string(row_index as u32 + 1, column as u16, cell)
                    .map_err(|error| runtime_error(format!("unable to write cell: {error}")))?;
            }
        }
        workbook
            .save(target)
            .map_err(|error| runtime_error(format!("unable to save the workbook: {error}")))?;
        return Ok(rows.len());
    }
    // The CSV writer takes plain rows — the header is just the first one.
    let mut all: Vec<Vec<String>> = Vec::with_capacity(rows.len() + 1);
    if !header.is_empty() {
        all.push(header.to_vec());
    }
    all.extend_from_slice(rows);
    write_csv_rows(target, display, &all, false)?;
    Ok(rows.len())
}

fn write_csv_rows(
    target: &Path,
    display: &str,
    rows: &[Vec<String>],
    append: bool,
) -> Result<usize, Box<EvalAltResult>> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
    }
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .append(append)
        .truncate(!append)
        .open(target)
        .map_err(|error| runtime_error(format!("unable to open '{display}': {error}")))?;
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(file);
    let mut count = 0usize;
    for row in rows {
        writer
            .write_record(row.iter().map(String::as_str))
            .map_err(|error| runtime_error(format!("unable to write csv: {error}")))?;
        count += 1;
    }
    writer
        .flush()
        .map_err(|error| runtime_error(format!("unable to flush csv: {error}")))?;
    Ok(count)
}

/// Builds the locked-down engine: budgets on, `eval`/`import` off, print
/// routed to debug logs, and exactly the registered primitives callable.
/// Anything else a script tries is a compile-time unknown-function error.
fn build_engine(ctx: Arc<ScriptCtx>) -> Engine {
    let mut engine = Engine::new();
    engine.set_max_call_levels(SCRIPT_MAX_CALL_LEVELS);
    engine.set_max_operations(SCRIPT_MAX_OPERATIONS);
    engine.set_max_string_size(SCRIPT_MAX_STRING_SIZE);
    engine.set_max_array_size(SCRIPT_MAX_ARRAY_SIZE);
    engine.set_max_map_size(SCRIPT_MAX_MAP_SIZE);
    engine.set_max_variables(SCRIPT_MAX_VARIABLES);
    engine.disable_symbol("eval");
    engine.disable_symbol("import");
    engine.on_print(|text| {
        log::debug!(target: "keres::script", "script print: {text}");
    });

    register_files(&mut engine, &ctx);
    register_data(&mut engine);
    register_documents(&mut engine, &ctx);
    register_html(&mut engine);
    register_text_tools(&mut engine);
    register_url_tools(&mut engine);
    register_row_tools(&mut engine);
    register_regex(&mut engine);
    register_random(&mut engine, &ctx);
    register_csv(&mut engine, &ctx);
    register_http(&mut engine, &ctx);
    register_system(&mut engine);
    register_keres(&mut engine, &ctx);
    engine
}

/// File primitives: everything resolves under the script root, traversal
/// refused by the workspace resolver.
fn register_files(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "read_file",
        move |path: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let bytes = std::fs::read(&target).map_err(|_| {
                runtime_error(format!(
                    "file '{path}' does not exist in the script workspace"
                ))
            })?;
            if bytes.len() > MAX_FILE_BYTES {
                return Err(runtime_error(format!(
                    "file exceeds the {MAX_FILE_BYTES} byte limit"
                )));
            }
            String::from_utf8(bytes)
                .map_err(|_| runtime_error("file is not valid UTF-8 text".to_string()))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_file",
        move |path: &str, content: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if content.len() > MAX_FILE_BYTES {
                return Err(runtime_error(format!(
                    "content exceeds the {MAX_FILE_BYTES} byte limit"
                )));
            }
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::write(&target, content)
                .map_err(|error| runtime_error(format!("unable to write file: {error}")))?;
            Ok(format!("wrote {} bytes to {path}", content.len()))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "append_file",
        move |path: &str, content: &str| -> Result<String, Box<EvalAltResult>> {
            use std::io::Write;
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&target)
                .map_err(|error| runtime_error(format!("unable to open '{path}': {error}")))?;
            file.write_all(content.as_bytes())
                .map_err(|error| runtime_error(format!("unable to append: {error}")))?;
            Ok(format!("appended {} bytes to {path}", content.len()))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "file_exists",
        move |path: &str| -> Result<bool, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            Ok(target.is_file())
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "list_files",
        move |dir: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, dir)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let entries = std::fs::read_dir(&target)
                .map_err(|_| runtime_error(format!("'{dir}' is not a readable folder")))?;
            let mut names: Vec<Dynamic> = Vec::new();
            for entry in entries.flatten().take(500) {
                if let Some(name) = entry.file_name().to_str() {
                    names.push(Dynamic::from(name.to_string()));
                }
            }
            names.sort_by(|a, b| {
                dyn_str(a)
                    .unwrap_or_default()
                    .cmp(&dyn_str(b).unwrap_or_default())
            });
            Ok(Dynamic::from(names))
        },
    );
    register_paths(engine, ctx);
}

/// Path and folder primitives: the saved-files sandbox behaves like a small
/// filesystem — make folders, move, copy, rename, delete. Every path goes
/// through the same resolver, so nothing escapes the sandbox.
fn register_paths(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "path_exists",
        move |path: &str| -> Result<bool, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            Ok(target.exists())
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "file_size",
        move |path: &str| -> Result<rhai::INT, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let metadata = std::fs::metadata(&target)
                .map_err(|_| runtime_error(format!("'{path}' does not exist")))?;
            Ok(metadata.len() as rhai::INT)
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "create_dir",
        move |path: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            std::fs::create_dir_all(&target)
                .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            Ok(format!("created folder {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "delete_file",
        move |path: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            std::fs::remove_file(&target)
                .map_err(|error| runtime_error(format!("unable to delete '{path}': {error}")))?;
            Ok(format!("deleted {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "delete_dir",
        move |path: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            std::fs::remove_dir_all(&target).map_err(|error| {
                runtime_error(format!("unable to delete folder '{path}': {error}"))
            })?;
            Ok(format!("deleted folder {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "rename_file",
        move |from: &str, to: &str| -> Result<String, Box<EvalAltResult>> {
            let source = resolve_sandboxed(&files.files_root, from)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let destination = resolve_sandboxed(&files.files_root, to)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::rename(&source, &destination).map_err(|error| {
                runtime_error(format!("unable to rename '{from}' to '{to}': {error}"))
            })?;
            Ok(format!("renamed {from} to {to}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "copy_file",
        move |from: &str, to: &str| -> Result<String, Box<EvalAltResult>> {
            let source = resolve_sandboxed(&files.files_root, from)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let destination = resolve_sandboxed(&files.files_root, to)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::copy(&source, &destination).map_err(|error| {
                runtime_error(format!("unable to copy '{from}' to '{to}': {error}"))
            })?;
            Ok(format!("copied {from} to {to}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "move_file",
        move |from: &str, to: &str| -> Result<String, Box<EvalAltResult>> {
            let source = resolve_sandboxed(&files.files_root, from)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let destination = resolve_sandboxed(&files.files_root, to)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::rename(&source, &destination).map_err(|error| {
                runtime_error(format!("unable to move '{from}' to '{to}': {error}"))
            })?;
            Ok(format!("moved {from} to {to}"))
        },
    );
    // A folder listing WITH sizes — `list_files` gives names only.
    let files = Arc::clone(ctx);
    engine.register_fn(
        "list_dir",
        move |dir: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, dir)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let entries = std::fs::read_dir(&target)
                .map_err(|_| runtime_error(format!("'{dir}' is not a readable folder")))?;
            let mut rows: Vec<Dynamic> = Vec::new();
            for entry in entries.flatten().take(500) {
                let name = entry.file_name().to_string_lossy().to_string();
                let metadata = entry.metadata().ok();
                let is_dir = metadata.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
                let mut map = Map::new();
                map.insert(ident("name"), Dynamic::from(name));
                map.insert(ident("is_dir"), Dynamic::from(is_dir));
                map.insert(ident("size"), Dynamic::from(size as rhai::INT));
                rows.push(Dynamic::from(map));
            }
            rows.sort_by(|a, b| {
                let key = |value: &Dynamic| {
                    value
                        .clone()
                        .try_cast::<Map>()
                        .and_then(|map| map_get(&map, "name").and_then(dyn_str))
                        .unwrap_or_default()
                };
                key(a).cmp(&key(b))
            });
            Ok(Dynamic::from(rows))
        },
    );
}

/// Document primitives: read the DATA out of a file, whatever it is.
/// `read_document` is the generic door (it sniffs the format); the named
/// helpers exist so a recipe can be explicit.
fn register_documents(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "read_document",
        move |path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let data = crate::documents::read_document(&target, None).map_err(|error| {
                runtime_error(format!("unable to read '{path}': {}", error.message))
            })?;
            Ok(json_to_dynamic(&data.to_json()))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "read_spreadsheet",
        move |path: &str, sheet: Option<String>| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let data =
                crate::documents::read_document(&target, sheet.as_deref()).map_err(|error| {
                    runtime_error(format!("unable to read '{path}': {}", error.message))
                })?;
            Ok(json_to_dynamic(&data.to_json()))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "read_json_file",
        move |path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let value = crate::documents::read_json(&target).map_err(|error| {
                runtime_error(format!("unable to read '{path}': {}", error.message))
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_markdown",
        move |path: &str, content: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::write(&target, content)
                .map_err(|error| runtime_error(format!("unable to write file: {error}")))?;
            Ok(format!(
                "wrote {} bytes of Markdown to {path}",
                content.len()
            ))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_spreadsheet",
        move |path: &str, columns: Dynamic, rows: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let header = csv_row_from_dynamic(columns)?;
            let body = csv_rows_from_dynamic(rows)?;
            let count = write_table_file(&target, path, &header, &body)?;
            Ok(format!("wrote {count} rows to {path}"))
        },
    );
    register_table_edits(engine, ctx);
}

/// Editing an existing table: the "update a certain file" primitives.
/// Every one of them reads the table, changes it, and writes it back — so
/// a spreadsheet becomes editable without the recipe hand-rolling CSV
/// quoting or losing the header row.
///
/// Note: an edited `.xlsx` is REWRITTEN, so cell formatting is not
/// preserved. A `.csv` keeps everything it had.
fn register_table_edits(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "update_cell",
        move |path: &str,
              row: rhai::INT,
              column: Dynamic,
              value: Dynamic|
              -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let (header, mut rows) = read_table_for_edit(&target, path)?;
            if row < 0 || row as usize >= rows.len() {
                return Err(runtime_error(format!(
                    "'{path}' has no row {row} (it has {} data rows)",
                    rows.len()
                )));
            }
            let index = resolve_column(&header, &column)?;
            let cell = cell_text(&value)?;
            rows[row as usize][index] = cell.clone();
            write_table_file(&target, path, &header, &rows)?;
            Ok(format!(
                "set {path} row {row} column {} to {cell}",
                column_label(&header, index)
            ))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "set_cell",
        move |path: &str,
              column: Dynamic,
              value: Dynamic,
              match_column: Dynamic,
              match_value: Dynamic|
              -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let (header, mut rows) = read_table_for_edit(&target, path)?;
            let index = resolve_column(&header, &column)?;
            let matcher = resolve_column(&header, &match_column)?;
            let wanted = cell_text(&match_value)?;
            let replacement = cell_text(&value)?;
            let hit = rows.iter_mut().find(|row| {
                row.get(matcher)
                    .map(|cell| cell == &wanted)
                    .unwrap_or(false)
            });
            let Some(row) = hit else {
                return Err(runtime_error(format!(
                    "'{path}' has no row where {} is '{wanted}'",
                    column_label(&header, matcher)
                )));
            };
            if index >= row.len() {
                row.resize(index + 1, String::new());
            }
            row[index] = replacement.clone();
            write_table_file(&target, path, &header, &rows)?;
            Ok(format!(
                "set {path} {} to {replacement} where {} is '{wanted}'",
                column_label(&header, index),
                column_label(&header, matcher)
            ))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "append_row",
        move |path: &str, cells: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let (header, mut rows) = read_table_for_edit(&target, path)?;
            let mut line = csv_row_from_dynamic(cells)?;
            while line.len() < header.len() {
                line.push(String::new());
            }
            line.truncate(header.len().max(line.len().min(MAX_COLUMNS)));
            rows.push(line);
            write_table_file(&target, path, &header, &rows)?;
            Ok(format!("appended 1 row to {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_json",
        move |path: &str, value: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let json = dynamic_to_json(value).map_err(runtime_error)?;
            let text = serde_json::to_string_pretty(&json)
                .map_err(|error| runtime_error(format!("not serializable: {error}")))?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| runtime_error(format!("unable to create folder: {error}")))?;
            }
            std::fs::write(&target, text)
                .map_err(|error| runtime_error(format!("unable to write file: {error}")))?;
            Ok(format!("wrote JSON to {path}"))
        },
    );
}

/// A table read off disk: the header row and the data rows.
type TableData = (Vec<String>, Vec<Vec<String>>);

/// Reads a csv/xlsx table as (header, rows) of plain strings.
fn read_table_for_edit(target: &Path, display: &str) -> Result<TableData, Box<EvalAltResult>> {
    let data = crate::documents::read_document(target, None)
        .map_err(|error| runtime_error(format!("unable to read '{display}': {}", error.message)))?;
    Ok((data.columns, data.rows))
}

/// Resolves a column reference: a 0-based index, or the column's name.
fn resolve_column(header: &[String], column: &Dynamic) -> Result<usize, Box<EvalAltResult>> {
    if let Some(text) = dyn_str(column) {
        let wanted = text.trim().to_ascii_lowercase();
        if let Some(index) = header
            .iter()
            .position(|name| name.trim().to_ascii_lowercase() == wanted)
        {
            return Ok(index);
        }
        // A numeric name still means "that column".
        if let Ok(index) = wanted.parse::<usize>() {
            if index < header.len() {
                return Ok(index);
            }
        }
        return Err(runtime_error(format!(
            "'{wanted}' is not a column — available: {}",
            header.join(", ")
        )));
    }
    let index = column
        .clone()
        .try_cast::<rhai::INT>()
        .ok_or_else(|| runtime_error("a column must be an index or a column name".to_string()))?;
    if index < 0 || index as usize >= header.len() {
        return Err(runtime_error(format!(
            "column {index} is out of range (0..{})",
            header.len()
        )));
    }
    Ok(index as usize)
}

fn column_label(header: &[String], index: usize) -> String {
    match header.get(index) {
        Some(name) if !name.trim().is_empty() => name.clone(),
        _ => format!("column {index}"),
    }
}

/// A cell value as text: strings stay raw, everything else serializes.
fn cell_text(value: &Dynamic) -> Result<String, Box<EvalAltResult>> {
    match dyn_str(value) {
        Some(text) => Ok(text),
        None => render_result(value.clone()).map_err(runtime_error),
    }
}

/// Data-parsing primitives: JSON round-trips plus HTML select/extract.
fn register_data(engine: &mut Engine) {
    engine.register_fn(
        "parse_json",
        |text: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value: Value = serde_json::from_str(text)
                .map_err(|error| runtime_error(format!("not valid JSON: {error}")))?;
            Ok(json_to_dynamic(&value))
        },
    );
    engine.register_fn(
        "stringify_json",
        |value: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let json = dynamic_to_json(value).map_err(runtime_error)?;
            serde_json::to_string(&json)
                .map_err(|error| runtime_error(format!("not serializable: {error}")))
        },
    );
    engine.register_fn(
        "parse_html",
        |html: &str, selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            // `:contains("…")` is BeautifulSoup syntax scraper lacks, so
            // every select goes through the compatibility path.
            let elements = select_with_contains(html, selector).map_err(runtime_error)?;
            Ok(Dynamic::from(
                elements
                    .into_iter()
                    .map(Dynamic::from)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );
    engine.register_fn(
        "extract_text",
        |source: Dynamic, selector: &str| -> Result<String, Box<EvalAltResult>> {
            if source.is_map() {
                let map = source
                    .try_cast::<Map>()
                    .ok_or_else(|| runtime_error("element handle unreadable".to_string()))?;
                // Element handle: a selector scopes within it; empty selects itself.
                if selector.trim().is_empty() {
                    return Ok(map_get(&map, "text").and_then(dyn_str).unwrap_or_default());
                }
                let html = map_get(&map, "html").and_then(dyn_str).unwrap_or_default();
                return Ok(element_texts(&select_elements(&html, selector)?));
            }
            match dyn_str(&source) {
                Some(html) => Ok(element_texts(&select_elements(&html, selector)?)),
                None => Err(runtime_error(
                    "extract_text needs an element handle or HTML string plus a selector"
                        .to_string(),
                )),
            }
        },
    );
    engine.register_fn(
        "extract_attribute",
        |element: Map, attr: &str| -> Result<String, Box<EvalAltResult>> {
            if attr.trim().is_empty() {
                return Err(runtime_error(
                    "extract_attribute needs an attribute name".to_string(),
                ));
            }
            Ok(element_attr(&element, attr))
        },
    );
    engine.register_fn(
        "extract_table",
        |html: &str, selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            if html.len() > SCRIPT_MAX_HTML_BYTES {
                return Err(runtime_error(
                    "HTML input exceeds the script limit".to_string(),
                ));
            }
            let sel = scraper::Selector::parse(selector)
                .map_err(|_| runtime_error(format!("selector '{selector}' does not parse")))?;
            let document = scraper::Html::parse_document(html);
            let table = document
                .select(&sel)
                .next()
                .ok_or_else(|| runtime_error(format!("no table matches '{selector}'")))?;
            let row_sel = scraper::Selector::parse("tr").expect("static selector");
            let cell_sel = scraper::Selector::parse("th, td").expect("static selector");
            let mut rows: Vec<Dynamic> = Vec::new();
            for row in table.select(&row_sel).take(SCRIPT_MAX_CSV_ROWS) {
                let cells: Vec<Dynamic> = row
                    .select(&cell_sel)
                    .take(MAX_COLUMNS)
                    .map(|cell| Dynamic::from(el_text(&cell)))
                    .collect();
                if !cells.is_empty() {
                    rows.push(Dynamic::from(cells));
                }
            }
            Ok(Dynamic::from(rows))
        },
    );
}

/// Regex primitives: one pattern compiles per call, input capped.
fn register_regex(engine: &mut Engine) {
    engine.register_fn(
        "regex_match",
        |text: &str, pattern: &str| -> Result<bool, Box<EvalAltResult>> {
            if text.len() > SCRIPT_MAX_REGEX_INPUT {
                return Err(runtime_error(
                    "regex input exceeds the script limit".to_string(),
                ));
            }
            let re = regex::Regex::new(pattern)
                .map_err(|error| runtime_error(format!("bad pattern: {error}")))?;
            Ok(re.is_match(text))
        },
    );
    engine.register_fn(
        "regex_replace",
        |text: &str, pattern: &str, replacement: &str| -> Result<String, Box<EvalAltResult>> {
            if text.len() > SCRIPT_MAX_REGEX_INPUT {
                return Err(runtime_error(
                    "regex input exceeds the script limit".to_string(),
                ));
            }
            let re = regex::Regex::new(pattern)
                .map_err(|error| runtime_error(format!("bad pattern: {error}")))?;
            Ok(re.replace_all(text, replacement).to_string())
        },
    );
    engine.register_fn(
        "regex_extract",
        |text: &str, pattern: &str| -> Result<String, Box<EvalAltResult>> {
            if text.len() > SCRIPT_MAX_REGEX_INPUT {
                return Err(runtime_error(
                    "regex input exceeds the script limit".to_string(),
                ));
            }
            let re = regex::Regex::new(pattern)
                .map_err(|error| runtime_error(format!("bad pattern: {error}")))?;
            Ok(re
                .captures(text)
                .and_then(|captures| captures.get(1).or_else(|| captures.get(0)))
                .map(|hit| hit.as_str().to_string())
                .unwrap_or_default())
        },
    );
    // --- advanced regex: every match, capture maps, split, count ---------
    engine.register_fn(
        "regex_extract_all",
        |text: &str, pattern: &str| -> Result<Vec<Dynamic>, Box<EvalAltResult>> {
            let hits = regex_hits(text, pattern)?;
            Ok(hits
                .into_iter()
                .map(Dynamic::from)
                .collect::<Vec<Dynamic>>())
        },
    );
    engine.register_fn(
        "regex_captures",
        |text: &str, pattern: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let re = regex_for(text, pattern)?;
            let map = re
                .captures(text)
                .map(|captures| captures_to_map(&re, &captures))
                .unwrap_or_default();
            Ok(Dynamic::from(map))
        },
    );
    engine.register_fn(
        "regex_captures_all",
        |text: &str, pattern: &str| -> Result<Vec<Dynamic>, Box<EvalAltResult>> {
            let re = regex_for(text, pattern)?;
            Ok(re
                .captures_iter(text)
                .map(|captures| Dynamic::from(captures_to_map(&re, &captures)))
                .collect::<Vec<Dynamic>>())
        },
    );
    engine.register_fn(
        "regex_split",
        |text: &str, pattern: &str| -> Result<Vec<Dynamic>, Box<EvalAltResult>> {
            let re = regex_for(text, pattern)?;
            Ok(re
                .split(text)
                .map(|part| Dynamic::from(part.to_string()))
                .collect::<Vec<Dynamic>>())
        },
    );
    engine.register_fn(
        "regex_count",
        |text: &str, pattern: &str| -> Result<rhai::INT, Box<EvalAltResult>> {
            let re = regex_for(text, pattern)?;
            Ok(re.find_iter(text).count() as rhai::INT)
        },
    );
    engine.register_fn(
        "regex_replace_first",
        |text: &str, pattern: &str, replacement: &str| -> Result<String, Box<EvalAltResult>> {
            let re = regex_for(text, pattern)?;
            Ok(re.replace(text, replacement).to_string())
        },
    );
    engine.register_fn("regex_escape", |text: &str| -> String {
        regex::escape(text)
    });
}

/// Regex input/pattern guard shared by the advanced calls: the same byte
/// cap as `regex_match`, so a pathological pattern or a giant text can
/// never turn a data-cleaning script into a hang.
fn regex_for(text: &str, pattern: &str) -> Result<regex::Regex, Box<EvalAltResult>> {
    if text.len() > SCRIPT_MAX_REGEX_INPUT {
        return Err(runtime_error(
            "regex input exceeds the script limit".to_string(),
        ));
    }
    regex::Regex::new(pattern).map_err(|error| runtime_error(format!("bad pattern: {error}")))
}

/// Every hit's first capture group, else the whole match — the list form
/// of `regex_extract` (extract all emails/ids/topics in one pass).
fn regex_hits(text: &str, pattern: &str) -> Result<Vec<String>, Box<EvalAltResult>> {
    let re = regex_for(text, pattern)?;
    Ok(re
        .captures_iter(text)
        .map(|captures| {
            captures
                .get(1)
                .or_else(|| captures.get(0))
                .map(|hit| hit.as_str().to_string())
                .unwrap_or_default()
        })
        .collect())
}

/// One captures map: numbered groups ("0" = whole match), plus named
/// groups. Missing optional groups are omitted (never ""), so a recipe
/// can test `caps.contains("year")`.
fn captures_to_map(re: &regex::Regex, captures: &regex::Captures<'_>) -> Map {
    let mut map = Map::new();
    for (index, hit) in captures.iter().enumerate() {
        if let Some(hit) = hit {
            map.insert(
                ident(index.to_string().as_str()),
                Dynamic::from(hit.as_str().to_string()),
            );
        }
    }
    for (index, name) in re.capture_names().enumerate() {
        let Some(name) = name else { continue };
        if let Some(hit) = captures.get(index) {
            map.insert(ident(name), Dynamic::from(hit.as_str().to_string()));
        }
    }
    map
}

/// Text cleaning: non-mutating functions that RETURN the new value, so a
/// recipe reads left-to-right instead of Rhai's copy-then-mutate dance.
/// Data cleaning is the most common reason a Script step exists.
fn register_text_tools(engine: &mut Engine) {
    engine.register_fn("text_trim", |s: &str| -> String { s.trim().to_string() });
    engine.register_fn("text_trim_start", |s: &str| -> String {
        s.trim_start().to_string()
    });
    engine.register_fn("text_trim_end", |s: &str| -> String {
        s.trim_end().to_string()
    });
    engine.register_fn("text_upper", |s: &str| -> String { s.to_uppercase() });
    engine.register_fn("text_lower", |s: &str| -> String { s.to_lowercase() });
    engine.register_fn("text_title_case", |s: &str| -> String {
        text_title_case(s)
    });
    engine.register_fn("text_replace", |s: &str, from: &str, to: &str| -> String {
        if from.is_empty() {
            s.to_string()
        } else {
            s.replace(from, to)
        }
    });
    engine.register_fn(
        "text_replace_first",
        |s: &str, from: &str, to: &str| -> String {
            if from.is_empty() {
                s.to_string()
            } else {
                s.replacen(from, to, 1)
            }
        },
    );
    engine.register_fn("text_split", |s: &str, separator: &str| -> Vec<Dynamic> {
        if separator.is_empty() {
            return s.chars().map(|ch| Dynamic::from(ch.to_string())).collect();
        }
        s.split(separator)
            .map(|part| Dynamic::from(part.to_string()))
            .collect()
    });
    engine.register_fn("text_split_lines", |s: &str| -> Vec<Dynamic> {
        s.lines()
            .map(|line| Dynamic::from(line.trim_end_matches('\r').to_string()))
            .collect()
    });
    engine.register_fn("text_split_whitespace", |s: &str| -> Vec<Dynamic> {
        s.split_whitespace()
            .map(|part| Dynamic::from(part.to_string()))
            .collect()
    });
    engine.register_fn(
        "text_join",
        |values: Vec<Dynamic>, separator: &str| -> String {
            values
                .iter()
                .map(dynamic_text)
                .collect::<Vec<_>>()
                .join(separator)
        },
    );
    engine.register_fn("text_contains", |s: &str, needle: &str| -> bool {
        s.contains(needle)
    });
    engine.register_fn("text_starts_with", |s: &str, prefix: &str| -> bool {
        s.starts_with(prefix)
    });
    engine.register_fn("text_ends_with", |s: &str, suffix: &str| -> bool {
        s.ends_with(suffix)
    });
    engine.register_fn("text_is_blank", |s: &str| -> bool { s.trim().is_empty() });
    engine.register_fn("text_truncate", |s: &str, max: rhai::INT| -> String {
        if max <= 0 {
            return String::new();
        }
        let max = max as usize;
        if s.chars().count() <= max {
            return s.to_string();
        }
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    });
    engine.register_fn("slugify", |s: &str| -> String { slugify(s) });
    engine.register_fn("slug_to_title", |s: &str| -> String { slug_to_title(s) });
    engine.register_fn("strip_html_tags", |html: &str| -> String {
        strip_html_tags(html)
    });
}

fn dynamic_text(value: &Dynamic) -> String {
    dyn_str(value).unwrap_or_else(|| value.to_string())
}

/// Title-case words while keeping the rest of each word's case (so
/// "iPhone" survives, and a lower-case slug becomes "Hello World").
pub fn text_title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut new_word = true;
    for ch in text.chars() {
        if ch.is_whitespace() {
            new_word = true;
            out.push(ch);
        } else if new_word {
            for upper in ch.to_uppercase() {
                out.push(upper);
            }
            new_word = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// URL-safe slug: lower-case alphanumerics joined by single dashes.
pub fn slugify(text: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Turns a URL slug ("shirt-for-sale.html") into a readable title
/// ("Shirt For Sale") — the usual way a link becomes a topic name.
pub fn slug_to_title(slug: &str) -> String {
    let decoded = percent_decode(slug.trim());
    let mut text = decoded.replace(['-', '_', '+'], " ");
    let lower = text.to_ascii_lowercase();
    for extension in [".html", ".htm", ".php", ".aspx"] {
        if lower.ends_with(extension) {
            text.truncate(text.len() - extension.len());
            break;
        }
    }
    text_title_case(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Readable text out of an HTML fragment/string (script/head/styles
/// dropped implicitly by parsing the document body).
pub fn strip_html_tags(html: &str) -> String {
    let document = scraper::Html::parse_document(html);
    let selector = scraper::Selector::parse("body").expect("static selector");
    if let Some(body) = document.select(&selector).next() {
        return el_text(&body);
    }
    document
        .tree
        .nodes()
        .filter_map(|node| node.value().as_text())
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// --- URL decomposition -----------------------------------------------------
// Filtering "topics, not every link" is a URL-shape judgment: detail pages
// have a path (/8767162/shirt-for-sale), furniture is "/", "/login" or a
// one-segment section. These helpers expose that shape to a recipe.

struct UrlParts {
    host: String,
    path: String,
    query: String,
}

fn split_url_parts(url: &str) -> UrlParts {
    let mut rest = url.trim();
    let mut host = String::new();
    if let Some(index) = rest.find("://") {
        rest = &rest[index + 3..];
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        host = rest[..end].to_string();
        rest = &rest[end..];
    } else if let Some(stripped) = rest.strip_prefix("//") {
        rest = stripped;
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        host = rest[..end].to_string();
        rest = &rest[end..];
    }
    let rest = rest.split('#').next().unwrap_or("");
    let (path, query) = match rest.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (rest.to_string(), String::new()),
    };
    UrlParts { host, path, query }
}

/// A path segment that is really an id (digits, a uuid, or a long hex
/// token) is normalised to ":id" so shapes stay comparable across rows.
fn is_id_segment(segment: &str) -> bool {
    if segment.is_empty() {
        return false;
    }
    let digits = segment.chars().all(|ch| ch.is_ascii_digit());
    if digits {
        return true;
    }
    let hexish = segment.len() >= 8 && segment.chars().all(|ch| ch.is_ascii_hexdigit());
    let dashed = segment.len() >= 8
        && segment
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() || ch == '-')
        && segment.chars().filter(|ch| *ch == '-').count() >= 2;
    hexish || dashed
}

pub fn url_host(url: &str) -> String {
    split_url_parts(url).host
}

pub fn url_path(url: &str) -> String {
    split_url_parts(url).path
}

/// Decoded non-empty path segments ("/t/8767/x" -> ["t", "8767", "x"]).
pub fn url_segments(url: &str) -> Vec<String> {
    split_url_parts(url)
        .path
        .split('/')
        .map(percent_decode)
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// The comparable path template: numeric/uuid segments become ":id", so
/// "/news/1234/shirt" and "/news/5678/hat" both read "/news/:id/:slug".
/// This is the signal that separates detail pages from menu rails.
pub fn url_shape(url: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for segment in url_segments(url) {
        if is_id_segment(&segment) {
            parts.push(":id".to_string());
        } else {
            parts.push(segment);
        }
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

pub fn url_basename(url: &str) -> String {
    url_segments(url).pop().unwrap_or_default()
}

pub fn url_strip_query(url: &str) -> String {
    let trimmed = url.trim();
    let end = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
    trimmed[..end].to_string()
}

/// Query parameters as a map, percent-decoded (`+` becomes a space).
pub fn url_query(url: &str) -> Map {
    let mut map = Map::new();
    for pair in split_url_parts(url).query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        map.insert(
            ident(percent_decode_query(key).as_str()),
            Dynamic::from(percent_decode_query(value)),
        );
    }
    map
}

/// True for absolute, scheme-relative and site-relative links — the three
/// shapes a scraped href arrives in.
pub fn is_url(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("//")
        || (trimmed.starts_with('/') && !trimmed.starts_with("//"))
}

/// Every http(s) URL in a text, with trailing punctuation trimmed.
pub fn extract_urls(text: &str) -> Vec<String> {
    let Ok(re) = regex::Regex::new(r#"https?://[^\s"'<>]+"#) else {
        return Vec::new();
    };
    re.find_iter(text)
        .map(|hit| {
            hit.as_str()
                .trim_end_matches(|ch: char| {
                    matches!(ch, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}')
                })
                .to_string()
        })
        .filter(|url| !url.is_empty())
        .collect()
}

pub fn strip_urls(text: &str) -> String {
    let Ok(re) = regex::Regex::new(r#"https?://[^\s"'<>]+"#) else {
        return text.to_string();
    };
    normalize_text(&re.replace_all(text, " "))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_decode_query(text: &str) -> String {
    percent_decode(&text.replace('+', " "))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Percent-encodes everything except RFC 3986 unreserved characters.
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if keep {
            out.push(*byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn register_url_tools(engine: &mut Engine) {
    engine.register_fn("is_url", |text: &str| -> bool { is_url(text) });
    engine.register_fn("url_host", |url: &str| -> String { url_host(url) });
    engine.register_fn("url_path", |url: &str| -> String { url_path(url) });
    engine.register_fn("url_shape", |url: &str| -> String { url_shape(url) });
    engine.register_fn("url_basename", |url: &str| -> String { url_basename(url) });
    engine.register_fn("url_strip_query", |url: &str| -> String {
        url_strip_query(url)
    });
    engine.register_fn("url_segments", |url: &str| -> Vec<Dynamic> {
        url_segments(url).into_iter().map(Dynamic::from).collect()
    });
    engine.register_fn("url_query", |url: &str| -> Dynamic {
        Dynamic::from(url_query(url))
    });
    engine.register_fn("extract_urls", |text: &str| -> Vec<Dynamic> {
        extract_urls(text).into_iter().map(Dynamic::from).collect()
    });
    engine.register_fn("strip_urls", |text: &str| -> String { strip_urls(text) });
    engine.register_fn("url_decode", |text: &str| -> String {
        percent_decode(text)
    });
    engine.register_fn("url_encode", |text: &str| -> String {
        percent_encode(text)
    });
}

// --- row-shaped data cleaning ---------------------------------------------

/// The cell a row exposes for a column reference. Maps address by column
/// name (the shape `parse_csv` returns); arrays address by index (the shape
/// `read_document(...).rows` returns).
fn row_cell(row: &Dynamic, column: &Dynamic) -> Option<String> {
    if let Some(map) = row.clone().try_cast::<Map>() {
        let key = dyn_str(column)?;
        return map_get(&map, key.trim()).map(dynamic_text);
    }
    if let Some(array) = row.clone().try_cast::<rhai::Array>() {
        let index = match column.clone().try_cast::<rhai::INT>() {
            Some(index) => index,
            None => dyn_str(column)?.trim().parse::<rhai::INT>().ok()?,
        };
        if index < 0 || index as usize >= array.len() {
            return None;
        }
        return Some(dynamic_text(&array[index as usize]));
    }
    None
}

fn filter_rows_inner(
    rows: Vec<Dynamic>,
    column: Dynamic,
    pattern: &str,
) -> Result<Vec<Dynamic>, Box<EvalAltResult>> {
    let re = if pattern.is_empty() {
        None
    } else {
        Some(
            regex::Regex::new(pattern)
                .map_err(|error| runtime_error(format!("bad pattern: {error}")))?,
        )
    };
    Ok(rows
        .into_iter()
        .filter(|row| {
            let cell = row_cell(row, &column).unwrap_or_default();
            match &re {
                Some(re) => re.is_match(&cell),
                None => !cell.trim().is_empty(),
            }
        })
        .collect())
}

fn register_row_tools(engine: &mut Engine) {
    engine.register_fn(
        "filter_rows",
        |rows: Vec<Dynamic>,
         column: Dynamic,
         pattern: &str|
         -> Result<Vec<Dynamic>, Box<EvalAltResult>> {
            filter_rows_inner(rows, column, pattern)
        },
    );
    engine.register_fn(
        "dedupe_rows",
        |rows: Vec<Dynamic>, column: Dynamic| -> Vec<Dynamic> {
            let key_for = |row: &Dynamic| -> String {
                row_cell(row, &column).unwrap_or_else(|| {
                    render_result(row.clone()).unwrap_or_else(|_| row.to_string())
                })
            };
            let mut seen: HashSet<String> = HashSet::new();
            rows.into_iter()
                .filter(|row| seen.insert(key_for(row)))
                .collect()
        },
    );
    engine.register_fn(
        "select_columns",
        |rows: Vec<Dynamic>, columns: Vec<Dynamic>| -> Vec<Dynamic> {
            rows.into_iter()
                .map(|row| {
                    if let Some(map) = row.clone().try_cast::<Map>() {
                        let mut out = Map::new();
                        for column in columns.iter().take(MAX_COLUMNS) {
                            let Some(key) = dyn_str(column) else { continue };
                            let value = map_get(&map, key.trim())
                                .cloned()
                                .unwrap_or_else(|| Dynamic::from(String::new()));
                            out.insert(ident(key.trim()), value);
                        }
                        return Dynamic::from(out);
                    }
                    if let Some(array) = row.clone().try_cast::<rhai::Array>() {
                        let mut out: Vec<Dynamic> = Vec::new();
                        for column in columns.iter().take(MAX_COLUMNS) {
                            let index = match column.clone().try_cast::<rhai::INT>() {
                                Some(index) => index,
                                None => dyn_str(column)
                                    .and_then(|text| text.trim().parse::<rhai::INT>().ok())
                                    .unwrap_or(-1),
                            };
                            if index >= 0 && (index as usize) < array.len() {
                                out.push(array[index as usize].clone());
                            }
                        }
                        return Dynamic::from(out);
                    }
                    row
                })
                .collect()
        },
    );
    engine.register_fn(
        "sort_rows",
        |rows: Vec<Dynamic>, column: Dynamic, descending: bool| -> Vec<Dynamic> {
            let mut rows = rows;
            rows.sort_by(|a, b| {
                let left = row_cell(a, &column).unwrap_or_default();
                let right = row_cell(b, &column).unwrap_or_default();
                let order = left.cmp(&right);
                if descending {
                    order.reverse()
                } else {
                    order
                }
            });
            rows
        },
    );
    engine.register_fn(
        "pluck_column",
        |rows: Vec<Dynamic>, column: Dynamic| -> Vec<Dynamic> {
            rows.iter()
                .filter_map(|row| row_cell(row, &column).map(Dynamic::from))
                .collect()
        },
    );
    engine.register_fn(
        "count_by",
        |rows: Vec<Dynamic>, column: Dynamic| -> Dynamic {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for row in &rows {
                let key = row_cell(row, &column).unwrap_or_default();
                if key.trim().is_empty() {
                    continue;
                }
                *counts.entry(key).or_default() += 1;
            }
            let mut map = Map::new();
            for (key, count) in counts {
                map.insert(ident(key.as_str()), Dynamic::from(count as rhai::INT));
            }
            Dynamic::from(map)
        },
    );
    engine.register_fn("flatten", |values: Vec<Dynamic>| -> Vec<Dynamic> {
        let mut out: Vec<Dynamic> = Vec::new();
        for value in values {
            if let Some(array) = value.clone().try_cast::<rhai::Array>() {
                out.extend(array);
            } else {
                out.push(value);
            }
        }
        out
    });
}

/// Random primitives: seeded per execution, so the same seed replays the
/// same stream (uuid/number/string deterministic; date windows use the
/// thread stream and are documented as such).
fn register_random(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let random = Arc::clone(ctx);
    engine.register_fn(
        "random_string",
        move |len: rhai::INT| -> Result<String, Box<EvalAltResult>> {
            if len < 0 || len as usize > SCRIPT_MAX_RANDOM_LEN {
                return Err(runtime_error(format!(
                    "random_string length must be 0–{SCRIPT_MAX_RANDOM_LEN}"
                )));
            }
            let mut rng = random.rng.lock().expect("script rng lock");
            const ALPHABET: &[u8] =
                b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
            Ok((0..len)
                .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
                .collect())
        },
    );
    let random = Arc::clone(ctx);
    engine.register_fn(
        "random_number",
        move |min: rhai::INT, max: rhai::INT| -> Result<rhai::INT, Box<EvalAltResult>> {
            if min > max {
                return Err(runtime_error("random_number needs min <= max".to_string()));
            }
            let mut rng = random.rng.lock().expect("script rng lock");
            Ok(rng.gen_range(min..=max))
        },
    );
    let random = Arc::clone(ctx);
    engine.register_fn("random_uuid", move || -> Result<String, Box<EvalAltResult>> {
        let mut rng = random.rng.lock().expect("script rng lock");
        let mut bytes = [0u8; 16];
        rng.fill(&mut bytes);
        bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
        bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant 10
        Ok(format!(
            "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
        ))
    });
    engine.register_fn(
        "random_date",
        |start: &str, end: &str| -> Result<String, Box<EvalAltResult>> {
            fn parse_bound(raw: &str) -> Result<i64, Box<EvalAltResult>> {
                if let Ok(ms) = raw.trim().parse::<i64>() {
                    return Ok(ms);
                }
                chrono::NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
                    .map(|date| {
                        date.and_hms_opt(0, 0, 0)
                            .expect("static time")
                            .and_utc()
                            .timestamp_millis()
                    })
                    .map_err(|_| {
                        runtime_error(format!("'{raw}' is neither epoch-ms nor YYYY-MM-DD"))
                    })
            }
            let from = parse_bound(start)?;
            let to = parse_bound(end)?;
            if from > to {
                return Err(runtime_error("random_date needs start <= end".to_string()));
            }
            // Date bounds come from the script (test data windows), so the
            // thread stream is fine here — replay determinism for seeded
            // primitives (string/number/uuid) is unaffected.
            let mut thread_rng = rand::thread_rng();
            let picked = thread_rng.gen_range(from..=to);
            Ok(chrono::DateTime::from_timestamp_millis(picked)
                .map(|date| date.format("%Y-%m-%d").to_string())
                .unwrap_or_default())
        },
    );
}

/// CSV primitives: escaping lives in Rust (the csv crate) — scripts pass
/// rows, never hand-rolled delimiters.
fn register_csv(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_csv",
        move |path: &str, rows: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let rows = csv_rows_from_dynamic(rows)?;
            let count = write_csv_rows(&target, path, &rows, false)?;
            Ok(format!("wrote {count} rows to {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "append_csv",
        move |path: &str, rows: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let rows = csv_rows_from_dynamic(rows)?;
            let count = write_csv_rows(&target, path, &rows, true)?;
            Ok(format!("appended {count} rows to {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "parse_csv",
        move |path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unreadable path: {error}")))?;
            let mut reader = csv::ReaderBuilder::new()
                .has_headers(false)
                .from_path(&target)
                .map_err(|error| {
                    runtime_error(format!("unable to parse '{path}' as CSV: {error}"))
                })?;
            let mut records: Vec<Vec<String>> = Vec::new();
            for record in reader.records().take(SCRIPT_MAX_CSV_ROWS + 1) {
                let record =
                    record.map_err(|error| runtime_error(format!("bad CSV record: {error}")))?;
                records.push(
                    record
                        .iter()
                        .take(MAX_COLUMNS)
                        .map(|cell| cell.chars().take(SCRIPT_MAX_CELL_CHARS).collect())
                        .collect(),
                );
            }
            if records.len() > SCRIPT_MAX_CSV_ROWS {
                return Err(runtime_error(format!(
                    "csv exceeds the {SCRIPT_MAX_CSV_ROWS} row script limit"
                )));
            }
            // First row is the header (workspace table semantics); rows become
            // maps so scripts read row["price"] instead of indices.
            let mut out: Vec<Dynamic> = Vec::new();
            if let Some((header, body)) = records.split_first() {
                for row in body {
                    let mut map = Map::new();
                    for (index, key) in header.iter().enumerate() {
                        let value = row.get(index).cloned().unwrap_or_default();
                        map.insert(ident(key.as_str()), Dynamic::from(value));
                    }
                    out.push(Dynamic::from(map));
                }
            }
            Ok(Dynamic::from(out))
        },
    );
}

/// HTTP primitives: http(s) only, timed out, byte-capped, call-ceilinged.
/// Non-2xx is data, not failure: status rides along for retry/skip logic.
fn register_http(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let http = Arc::clone(ctx);
    engine.register_fn(
        "http_get",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            http_call(&http, "GET", url, None)
        },
    );
    let http = Arc::clone(ctx);
    engine.register_fn(
        "http_post",
        move |url: &str, body: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            http_call(&http, "POST", url, Some(body))
        },
    );
}

/// System primitives: wall clock and date formatting.
fn register_system(engine: &mut Engine) {
    engine.register_fn("current_time", || -> rhai::INT {
        chrono::Utc::now().timestamp_millis()
    });
    engine.register_fn(
        "format_date",
        |ms: rhai::INT, fmt: &str| -> Result<String, Box<EvalAltResult>> {
            if fmt.len() > 200 {
                return Err(runtime_error("format string too long".to_string()));
            }
            let date = chrono::DateTime::from_timestamp_millis(ms)
                .ok_or_else(|| runtime_error("timestamp out of range".to_string()))?;
            Ok(date.format(fmt).to_string().chars().take(500).collect())
        },
    );
}

/// Keres primitives: audit logging, honest stop, and the optional
/// external-effect sender injected by hosts that own the integration.
fn register_keres(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    engine.register_fn("log", |message: &str| {
        log::info!(target: "keres::script", "script: {message}");
    });
    engine.register_fn("fail", |reason: &str| -> Result<(), Box<EvalAltResult>> {
        Err(runtime_error(format!("script stopped: {reason}")))
    });
    let external = Arc::clone(ctx);
    engine.register_fn(
        "send_to_composio",
        move |tool: &str, args_json: &str| -> Result<String, Box<EvalAltResult>> {
            if tool.trim().is_empty() {
                return Err(runtime_error("send_to_composio needs a tool name".to_string()));
            }
            if args_json.len() > 64 * 1024 {
                return Err(runtime_error("composio arguments too large".to_string()));
            }
            match external.composio.as_ref() {
                Some(sender) => sender(tool, args_json).map_err(runtime_error),
                None => Err(runtime_error(
                    "send_to_composio is not wired in this replay context — hand the file to a delivery step instead".to_string(),
                )),
            }
        },
    );
}

/// Runs a script with run variables in scope; returns the rendered result
/// string (raw for strings, compact JSON otherwise) for `step.variable`.
/// Deterministic for a fixed seed: same source + seed + inputs = same
/// output, which is what makes replay cost zero tokens.
pub fn run_script(
    source: &str,
    vars: &BTreeMap<String, String>,
    ctx: Arc<ScriptCtx>,
) -> Result<String, KeresError> {
    if source.trim().is_empty() {
        return Err(script_error(
            "SCRIPT_EMPTY",
            "script step has no source".to_string(),
        ));
    }
    if source.len() > MAX_FILE_BYTES {
        return Err(script_error(
            "SCRIPT_TOO_LARGE",
            "script source exceeds the workspace size limit".to_string(),
        ));
    }
    let seed = ctx.seed as rhai::INT;
    let engine = build_engine(ctx);
    let mut scope = Scope::new();
    // Provenance for debugging: the determinism seed rides along visibly.
    scope.push("SCRIPT_SEED", seed);
    for (name, value) in vars {
        scope.push(name.as_str(), value.clone());
    }
    let output = engine
        .eval_with_scope::<Dynamic>(&mut scope, source)
        .map_err(|error| map_engine_error(&error))?;
    let rendered = render_result(output).map_err(|reason| {
        script_error("SCRIPT_RESULT", format!("script result unusable: {reason}"))
    })?;
    if rendered.len() > MAX_FILE_BYTES {
        return Err(script_error(
            "SCRIPT_RESULT",
            "script output exceeds the workspace size limit".to_string(),
        ));
    }
    Ok(rendered)
}

/// Authoring/promote gate: runs the candidate and, when `expected` is
/// given, accepts only a byte-equal reproduction (the Transform-step
/// rule). Returns the rendered output either way so the UI can show it.
pub fn verify_script(
    source: &str,
    vars: &BTreeMap<String, String>,
    ctx: Arc<ScriptCtx>,
    expected: Option<&str>,
) -> Result<String, KeresError> {
    let rendered = run_script(source, vars, ctx)?;
    if let Some(want) = expected {
        if rendered != want {
            return Err(script_error(
                "SCRIPT_UNVERIFIED",
                format!(
                    "script output does not reproduce the recorded value (got {} chars, want {} chars)",
                    rendered.len(),
                    want.len()
                ),
            ));
        }
    }
    Ok(rendered)
}

/// Output fingerprint stored on the step at authoring time.
pub fn hash_output(rendered: &str) -> String {
    sha256_hex(rendered)
}

/// Parse-only check for generated drafts: proves the source compiles
/// without executing it (no side effects). The authoring UI reports the
/// message so generation can iterate before anything runs.
pub fn check_syntax(source: &str) -> Result<(), String> {
    if source.trim().is_empty() {
        return Err("empty script".to_string());
    }
    Engine::new()
        .compile(source)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Strips markdown fences models love to add despite RULES-1, so the
/// authoring loop accepts the draft instead of failing it.
pub fn strip_fences(raw: &str) -> String {
    let mut text = raw.trim().to_string();
    if text.starts_with("```") {
        if let Some(first_newline) = text.find('\n') {
            text = text[first_newline + 1..].to_string();
        }
    }
    if text.ends_with("```") {
        text = text[..text.len() - 3].to_string();
    }
    text.trim().to_string()
}

/// Identifiers a draft may reference that are NOT run variables: Rhai
/// keywords, the registered primitives, and the built-ins the guide teaches.
/// Used to tell "the model invented a variable" apart from "the model used
/// the language". Anything outside this list and outside the caller's scope
/// is a name that will fail at runtime.
const RESERVED_IDENTIFIERS: &[&str] = &[
    // Rhai keywords / control flow / literals
    "let",
    "const",
    "if",
    "else",
    "while",
    "for",
    "in",
    "loop",
    "break",
    "continue",
    "return",
    "true",
    "false",
    "null",
    "switch",
    "do",
    "until",
    "continue",
    "import",
    "export",
    "fn",
    "throw",
    "try",
    "catch",
    "print",
    "debug",
    // data + regex + random + csv + http + system + keres primitives
    "parse_json",
    "stringify_json",
    "parse_html",
    "extract_text",
    "extract_attribute",
    "extract_table",
    "regex_match",
    "regex_replace",
    "regex_extract",
    "regex_extract_all",
    "regex_captures",
    "regex_captures_all",
    "regex_split",
    "regex_count",
    "regex_replace_first",
    "regex_escape",
    // text cleaning (v4)
    "text_trim",
    "text_trim_start",
    "text_trim_end",
    "text_upper",
    "text_lower",
    "text_title_case",
    "text_replace",
    "text_replace_first",
    "text_split",
    "text_split_lines",
    "text_split_whitespace",
    "text_join",
    "text_contains",
    "text_starts_with",
    "text_ends_with",
    "text_is_blank",
    "text_truncate",
    "slugify",
    "slug_to_title",
    "strip_html_tags",
    // URL decomposition (v4)
    "is_url",
    "url_host",
    "url_path",
    "url_shape",
    "url_basename",
    "url_strip_query",
    "url_segments",
    "url_query",
    "extract_urls",
    "strip_urls",
    "url_decode",
    "url_encode",
    // row-shaped data cleaning (v4)
    "filter_rows",
    "dedupe_rows",
    "select_columns",
    "sort_rows",
    "pluck_column",
    "count_by",
    "flatten",
    // file + document primitives (the file-cleaning path uses these)
    "read_document",
    "read_spreadsheet",
    "read_json_file",
    "write_json",
    "write_markdown",
    "write_spreadsheet",
    "update_cell",
    "set_cell",
    "append_row",
    "create_dir",
    "list_dir",
    "delete_dir",
    "rename_file",
    "copy_file",
    "move_file",
    "delete_file",
    "file_size",
    "path_exists",
    // page/link helpers the guide names
    "content_links",
    "link_inventory",
    "random_string",
    "random_number",
    "random_uuid",
    "random_date",
    "write_csv",
    "append_csv",
    "parse_csv",
    "read_file",
    "write_file",
    "append_file",
    "file_exists",
    "list_files",
    "http_get",
    "http_post",
    "current_time",
    "format_date",
    "log",
    "fail",
    "send_to_composio",
    // BeautifulSoup-parity HTML operations
    "element_text",
    "element_tag",
    "element_attrs",
    "element_classes",
    "element_has_class",
    "find_within",
    "find_containing",
    "clean_html",
    "normalize_text",
    "unescape_html",
    "join_url",
    "dedupe",
    // commonly-used natives / methods the guide names
    "len",
    "push",
    "contains",
    "starts_with",
    "ends_with",
    "split",
    "trim",
    "replace",
    "make_upper",
    "make_lower",
    "to_upper",
    "to_lower",
    "type_of",
    "len",
    "keys",
    "values",
    "contains",
    "abs",
    "floor",
    "ceil",
    "round",
    "min",
    "max",
    "sum",
    "range",
    "to_string",
    "parse_int",
    "pad_start",
    "sub_string",
    "index_of",
    "char_at",
    "is_empty",
    "map",
    "filter",
];

/// Variable names a draft references that do not exist in the caller's
/// scope. This is the single most damaging draft bug observed live: the
/// model copies an example name (`pageHtml`) instead of the real one
/// (`page_source`), so the script can never work yet still "runs" into a
/// proof failure that burns every retry. Detecting it statically turns a
/// silent wrong answer into one precise repair instruction. Pure.
///
/// Skips string literals, comments, and map keys so a key named `tag` or a
/// printed word never counts as a variable reference.
pub fn unknown_var_references(source: &str, scope: &[String]) -> Vec<String> {
    let known: Vec<&str> = scope.iter().map(String::as_str).collect();
    let mut found: Vec<String> = Vec::new();
    for line in source.lines() {
        let code = strip_literals_and_comments(line);
        let mut chars = code.char_indices().peekable();
        while let Some((index, ch)) = chars.next() {
            if !(ch.is_alphabetic() || ch == '_') {
                continue;
            }
            let mut end = index + ch.len_utf8();
            for (next_index, next) in chars.by_ref() {
                if next.is_alphanumeric() || next == '_' {
                    end = next_index + next.len_utf8();
                } else {
                    break;
                }
            }
            let word = &code[index..end];
            let is_field = code[..index].ends_with('.');
            if is_field
                || RESERVED_IDENTIFIERS.contains(&word)
                || known.contains(&word)
                || found.iter().any(|f| f == word)
            {
                continue;
            }
            // Skip Rhai call arguments that are definitely locals: the word
            // is assigned somewhere in this draft (`let x = ...`, `x = ...`).
            if is_assigned_anywhere(source, word) {
                continue;
            }
            found.push(word.to_string());
        }
    }
    found
}

/// True when `word` is bound as a local anywhere in the draft.
fn is_assigned_anywhere(source: &str, word: &str) -> bool {
    let needle = format!("let {word}");
    source.contains(&needle)
        || source.contains(&format!(" {word} ="))
        || source.contains(&format!(" {word}="))
        || source.contains(&format!("for {word} "))
        || source.contains(&format!("for {word} in"))
}

/// Drops `"..."` / `'...'` / backtick literals and `//` comments so
/// identifier scanning never trips over data the draft merely mentions.
fn strip_literals_and_comments(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == '"' || ch == '\'' || ch == '`' {
                    quote = Some(ch);
                } else if ch == '/' && chars.peek() == Some(&'/') {
                    break;
                } else {
                    out.push(ch);
                }
            }
        }
    }
    out
}

/// One-line structural summary of a run variable, so the model can pick a
/// real selector instead of guessing (observed live: a 120-char preview made
/// models conclude the page "is truncated" and invent class names). Names the
/// kind, the size, the dominant tags/attributes, and a few real samples.
/// Pure, unit-tested; never returns the whole value.
pub fn summarize_var(name: &str, value: &str) -> String {
    let len = value.chars().count();
    let trimmed = value.trim_start();
    if trimmed.is_empty() {
        return format!("{name}: EMPTY (0 chars) — no live value yet");
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return format!("{name}: JSON ({len} chars) — keys: {}", json_keys(trimmed));
    }
    let lower = value.to_ascii_lowercase();
    let tag_like = lower.matches('<').count() >= 8 && lower.contains("</");
    if tag_like {
        let document = scraper::Html::parse_document(value);
        let tags = top_tags(&document, 6);
        let (hrefs, texts) = anchor_samples(&document);
        let mut parts = vec![format!("HTML page source ({len} chars)")];
        if !tags.is_empty() {
            parts.push(format!("tag counts: {}", tags.join(", ")));
        }
        // Link shape: the evidence that separates content items from the
        // menu rail (the live "all topics" failure).
        parts.push(link_inventory(value));
        if !hrefs.is_empty() {
            parts.push(format!("sample hrefs: {}", hrefs.join(" | ")));
        }
        if !texts.is_empty() {
            parts.push(format!("sample link texts: {}", texts.join(" | ")));
        }
        return format!("{name}: {}", parts.join(" — "));
    }
    let lines = value.lines().filter(|l| !l.trim().is_empty()).count();
    if lines >= 2 && value.contains(',') {
        if let Some((columns, rows)) = parse_csv_text(value) {
            return analyze_table(name, "CSV-like text", &columns, &rows);
        }
    }
    let preview: String = value.chars().take(240).collect();
    format!("{name}: text ({len} chars) — starts: {preview}")
}

/// Most frequent tag names with counts (e.g. `<a=412, <div=1203`) — the
/// evidence a selector must be chosen from. Reads the PARSED tree, not a
/// regex, so unclosed tags and attributes never corrupt the counts.
fn top_tags(document: &scraper::Html, limit: usize) -> Vec<String> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for node in document.tree.nodes() {
        if let Some(element) = node.value().as_element() {
            *counts
                .entry(element.name().to_ascii_lowercase())
                .or_default() += 1;
        }
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.into_iter()
        .take(limit)
        .map(|(tag, count)| format!("<{tag}={count}"))
        .collect()
}

/// First few anchor hrefs and labels as PLAIN TEXT, read off the parsed
/// tree — BeautifulSoup `soup.find_all("a")` semantics. A hand-written
/// scanner got this wrong on real pages (it only matched `<a `, stopped at
/// the first unclosed anchor, and picked up `<link href>` CSS files as
/// "link urls"); the parser has no such failure modes. Pure.
fn anchor_samples(document: &scraper::Html) -> (Vec<String>, Vec<String>) {
    let Ok(selector) = scraper::Selector::parse("a[href]") else {
        return (Vec::new(), Vec::new());
    };
    let mut hrefs: Vec<String> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for anchor in document.select(&selector).take(400) {
        if hrefs.len() < 4 {
            if let Some(href) = anchor.value().attr("href") {
                let href = normalize_text(href);
                if !href.is_empty() && !hrefs.contains(&href) {
                    hrefs.push(href);
                }
            }
        }
        if texts.len() < 4 {
            let text = normalize_text(&anchor.text().collect::<Vec<_>>().join(" "));
            if !text.is_empty() && text.len() <= 80 && !texts.contains(&text) {
                texts.push(text);
            }
        }
        if hrefs.len() >= 4 && texts.len() >= 4 {
            break;
        }
    }
    (hrefs, texts)
}

/// Top-level JSON keys, for "what shape is this data" questions.
fn json_keys(text: &str) -> String {
    let parsed: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return "(unparseable JSON)".to_string(),
    };
    match parsed {
        serde_json::Value::Object(map) => {
            map.keys().take(24).cloned().collect::<Vec<_>>().join(", ")
        }
        serde_json::Value::Array(items) => format!(
            "array[{}] of {}",
            items.len(),
            match items.first() {
                Some(serde_json::Value::Object(map)) =>
                    map.keys().take(16).cloned().collect::<Vec<_>>().join(", "),
                _ => "scalars".to_string(),
            }
        ),
        other => format!("scalar: {}", truncate_for_prompt(&other.to_string(), 60)),
    }
}

fn truncate_for_prompt(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{cut}…")
}

/// The variable catalog sent with every generate/repair call: structural
/// summaries (not raw dumps), so selectors can be chosen from real evidence
/// and names cannot be invented. Pure, unit-tested.
pub fn build_var_catalog(scope: &std::collections::BTreeMap<String, String>) -> String {
    if scope.is_empty() {
        return "(none)".to_string();
    }
    scope
        .iter()
        .map(|(name, value)| summarize_var(name, value))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The naming contract appended to every prompt: these EXACT names exist,
/// every other variable name is an instant runtime failure. Pure.
pub fn var_names_contract(scope: &[String]) -> String {
    if scope.is_empty() {
        return String::new();
    }
    format!(
        "EXACT variable names that exist (copy them character for character): {}\nAny other variable name does NOT exist and will fail instantly. Do not rename, do not translate, do not reuse a name from an example (e.g. never write pageHtml when the list above does not include it).",
        scope.join(", ")
    )
}

// --- saved-file analysis (the AI must SEE the data before writing code) ----
// A script that only reads a saved file has no run variable to describe.
// Dumping the file into the prompt is both unsafe and useless; instead these
// helpers measure the REAL data — columns, samples, URL path shapes — and
// hand the model a compact catalog it can choose filters from. This is the
// difference between "clean todays_topics.csv" producing actual topics and
// it producing every link again.

const FILE_CATALOG_MAX_FILES: usize = 3;
const FILE_CATALOG_MAX_ROWS: usize = 400;

fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default()
}

fn analyzable_extension(name: &str) -> bool {
    matches!(
        extension_of(name).as_str(),
        "csv"
            | "tsv"
            | "xlsx"
            | "xlsm"
            | "xls"
            | "ods"
            | "json"
            | "jsonl"
            | "ndjson"
            | "md"
            | "markdown"
            | "txt"
            | "log"
            | "html"
            | "htm"
            | "xml"
            | "yaml"
            | "yml"
            | "toml"
    )
}

/// True when the request is plausibly about working on stored data. Used
/// only to decide whether to attach a saved-file analysis when the user did
/// not type a file name ("the csv from the last step").
pub fn prompt_mentions_file_work(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    [
        "file",
        "csv",
        "spreadsheet",
        "table",
        "dataset",
        "data",
        "clean",
        "filter",
        "rows",
        "column",
        "json",
        "document",
        "saved",
        "workspace",
        "xlsx",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// True when the request explicitly names stored-file work (not just generic
/// "data"/"clean" language). Only this permits sampling an UNNAMED file, so a
/// vague page request never ships unrelated documents' contents.
fn prompt_mentions_saved_file(prompt: &str) -> bool {
    let lower = prompt.to_ascii_lowercase();
    [
        "file",
        "csv",
        "spreadsheet",
        "xlsx",
        "xls",
        "document",
        "saved",
        "workspace",
        "json",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// File names the request names explicitly (exact name or its stem).
pub fn referenced_saved_files(prompt: &str, available: &[String]) -> Vec<String> {
    let lower = prompt.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    for name in available {
        let name_lower = name.to_ascii_lowercase();
        let stem = name_lower
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(name_lower.as_str());
        let matched = lower.contains(&name_lower) || (stem.len() >= 4 && lower.contains(stem));
        if matched && !out.iter().any(|seen| seen.eq_ignore_ascii_case(name)) {
            out.push(name.clone());
        }
    }
    out
}

/// True when the request names something that looks like a file. A missing
/// file is then the user's intent (list the workspace, do not silently read
/// an unrelated "latest" file instead).
fn prompt_names_a_file_token(prompt: &str) -> bool {
    regex::Regex::new(
        r"(?i)\b[\w.-]+\.(csv|tsv|json|md|markdown|txt|log|xls|xlsx|ods|pdf|docx|odt|pptx|epub|html?|xml|ya?ml|toml)\b",
    )
    .is_ok_and(|re| re.is_match(prompt))
}

/// The saved-file catalog sent with generation: workspace names plus a
/// measured data analysis of the files the request actually references (or
/// the newest analyzable files when the request clearly works on stored
/// data but names none). Names are sorted for determinism; the analysis is
/// capped so a giant workbook cannot flood the prompt.
/// Catalog of the saved-files workspace for the prompt. A file the request
/// NAMES is always analysed (explicit intent). Unnamed files are sampled only
/// when `sample_unreferenced` is true — i.e. the run scope carries no live
/// data and the request talks about files — so a page task never ships the
/// user's unrelated private documents to the model. Names are always listed.
pub struct SavedFileCatalog {
    pub text: String,
    /// Files whose real contents were measured into `text` (unreadable files
    /// are reported but not counted).
    pub measured_files: usize,
}

pub fn build_saved_file_catalog(
    root: &Path,
    prompt: &str,
    sample_unreferenced: bool,
) -> SavedFileCatalog {
    let mut available: Vec<(String, std::time::SystemTime)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            available.push((name, modified));
        }
    }
    if available.is_empty() {
        return SavedFileCatalog {
            text: "(the saved-files workspace is empty — there is no file to read)".to_string(),
            measured_files: 0,
        };
    }
    available.sort_by(|a, b| a.0.cmp(&b.0));
    let names: Vec<String> = available.iter().map(|(name, _)| name.clone()).collect();
    let mut selected = referenced_saved_files(prompt, &names);
    let named_file = prompt_names_a_file_token(prompt);
    if selected.is_empty()
        && !named_file
        && sample_unreferenced
        && prompt_mentions_saved_file(prompt)
    {
        let mut candidates: Vec<&(String, std::time::SystemTime)> = available
            .iter()
            .filter(|(name, _)| analyzable_extension(name))
            .collect();
        candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        selected = candidates
            .into_iter()
            .take(FILE_CATALOG_MAX_FILES)
            .map(|(name, _)| name.clone())
            .collect();
    }
    // A page-only request must not even learn the user's file names.
    let file_context = !selected.is_empty()
        || named_file
        || (sample_unreferenced && prompt_mentions_file_work(prompt));
    if !file_context {
        return SavedFileCatalog {
            text: "(saved files are not relevant to this request)".to_string(),
            measured_files: 0,
        };
    }
    let mut blocks = vec![format!(
        "Saved files in the workspace (exact names): {}",
        names
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    )];
    let mut analyzed: Vec<String> = Vec::new();
    let mut measured_files = 0usize;
    for name in selected.into_iter().take(FILE_CATALOG_MAX_FILES) {
        let Ok(path) = resolve_sandboxed(root, &name) else {
            continue;
        };
        if !path.is_file() {
            continue;
        }
        match crate::documents::read_document(&path, None) {
            Ok(data) => {
                analyzed.push(analyze_document(&name, &data));
                measured_files += 1;
            }
            Err(error) => analyzed.push(format!(
                "{name}: unreadable ({})",
                truncate_for_prompt(&error.message, 120)
            )),
        }
    }
    if !analyzed.is_empty() {
        blocks.push(format!(
            "DATA ANALYSIS — measured from the real file(s). Choose column names and filters from this, never from a guess:\n{}",
            analyzed.join("\n")
        ));
    }
    SavedFileCatalog {
        text: blocks.join("\n"),
        measured_files,
    }
}

fn analyze_document(name: &str, data: &crate::documents::DocumentData) -> String {
    match data.kind.as_str() {
        "csv" | "spreadsheet" => analyze_table(name, &data.kind, &data.columns, &data.rows),
        "json" => format!("{name} (json): {}", json_shape(&data.text)),
        "html" => {
            let mut parts = vec![format!(
                "{name} (html): {} chars",
                data.text.chars().count()
            )];
            if let Some(title) = &data.title {
                parts.push(format!("title: {title}"));
            }
            parts.push(link_inventory(&data.text));
            parts.join(" — ")
        }
        _ => {
            let non_empty: Vec<&str> = data
                .text
                .lines()
                .filter(|line| !line.trim().is_empty())
                .collect();
            let samples = non_empty
                .iter()
                .take(8)
                .map(|line| truncate_for_prompt(line.trim(), 100))
                .collect::<Vec<_>>()
                .join(" | ");
            format!(
                "{name} ({}): {} non-empty lines — first lines: {}",
                data.kind,
                non_empty.len(),
                if samples.is_empty() {
                    "(blank)"
                } else {
                    &samples
                }
            )
        }
    }
}

/// Measured table profile: header, per-column cardinality/emptiness/URL
/// shape, and real sample rows. This is what tells the model that a URL
/// column holds "/news/:id/:slug" detail pages, not the menu.
pub fn analyze_table(name: &str, kind: &str, columns: &[String], rows: &[Vec<String>]) -> String {
    let mut out: Vec<String> = Vec::new();
    let header = if columns.is_empty() {
        "(no header row)".to_string()
    } else {
        columns
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };
    out.push(format!(
        "{name} ({kind}): {} data rows, {} columns — columns: {header}",
        rows.len(),
        columns.len()
    ));
    for (index, column) in columns.iter().take(12).enumerate() {
        let values: Vec<String> = rows
            .iter()
            .take(FILE_CATALOG_MAX_ROWS)
            .filter_map(|row| row.get(index).cloned())
            .collect();
        out.push(format!("  {}", profile_column(column, &values)));
    }
    if !rows.is_empty() {
        let samples = rows
            .iter()
            .take(5)
            .map(|row| {
                let pairs = if columns.is_empty() {
                    row.iter()
                        .take(10)
                        .enumerate()
                        .map(|(index, value)| {
                            format!("[{index}]=\"{}\"", truncate_for_prompt(value.trim(), 60))
                        })
                        .collect::<Vec<_>>()
                } else {
                    columns
                        .iter()
                        .take(10)
                        .enumerate()
                        .filter_map(|(index, column)| {
                            row.get(index).map(|value| {
                                format!("{}=\"{}\"", column, truncate_for_prompt(value.trim(), 60))
                            })
                        })
                        .collect::<Vec<_>>()
                };
                format!("{{{}}}", pairs.join(", "))
            })
            .collect::<Vec<_>>()
            .join(" | ");
        out.push(format!("  sample rows: {samples}"));
    }
    out.join("\n")
}

fn profile_column(name: &str, values: &[String]) -> String {
    let non_empty: Vec<&str> = values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    let mut distinct: HashSet<&str> = HashSet::new();
    for value in &non_empty {
        distinct.insert(value);
    }
    let urls = non_empty.iter().filter(|value| is_url(value)).count();
    let mut parts = vec![format!(
        "{name}: {} values, {} distinct, {} empty",
        non_empty.len(),
        distinct.len(),
        values.len().saturating_sub(non_empty.len())
    )];
    if !non_empty.is_empty() && urls * 2 >= non_empty.len() {
        parts.push(format!("url-like {}%", urls * 100 / non_empty.len()));
        let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
        for value in &non_empty {
            *shapes.entry(url_shape(value)).or_default() += 1;
        }
        let mut ranked: Vec<(String, usize)> = shapes.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        parts.push(format!(
            "path shapes: {}",
            ranked
                .iter()
                .take(6)
                .map(|(shape, count)| format!("{shape} x{count}"))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
        parts.push(format!(
            "samples: {}",
            non_empty
                .iter()
                .take(3)
                .map(|value| truncate_for_prompt(value, 90))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    } else {
        let mut samples: Vec<&str> = Vec::new();
        for value in &non_empty {
            if !samples.contains(value) {
                samples.push(value);
            }
            if samples.len() >= 5 {
                break;
            }
        }
        parts.push(format!(
            "samples: {}",
            samples
                .iter()
                .map(|value| format!("\"{}\"", truncate_for_prompt(value, 70)))
                .collect::<Vec<_>>()
                .join(" | ")
        ));
    }
    parts.join(", ")
}

fn json_shape(text: &str) -> String {
    let parsed: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return "(unparseable JSON)".to_string(),
    };
    match parsed {
        serde_json::Value::Array(items) => {
            let keys = match items.first() {
                Some(serde_json::Value::Object(map)) => {
                    map.keys().take(16).cloned().collect::<Vec<_>>().join(", ")
                }
                _ => "scalars".to_string(),
            };
            let sample = items
                .first()
                .map(|item| truncate_for_prompt(&item.to_string(), 400))
                .unwrap_or_else(|| "(empty)".to_string());
            format!(
                "array[{}] of objects — item keys: {keys} — first item: {sample}",
                items.len()
            )
        }
        serde_json::Value::Object(map) => {
            let sample = serde_json::Value::Object(map.clone()).to_string();
            format!(
                "object — keys: {} — sample: {}",
                map.keys().take(24).cloned().collect::<Vec<_>>().join(", "),
                truncate_for_prompt(&sample, 400)
            )
        }
        other => format!("scalar: {}", truncate_for_prompt(&other.to_string(), 120)),
    }
}

fn parse_csv_text(text: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers = reader.headers().ok()?.clone();
    let columns: Vec<String> = headers
        .iter()
        .take(MAX_COLUMNS)
        .map(str::to_string)
        .collect();
    if columns.iter().all(|column| column.trim().is_empty()) {
        return None;
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    for record in reader.records().take(FILE_CATALOG_MAX_ROWS) {
        let record = record.ok()?;
        rows.push(
            record
                .iter()
                .take(MAX_COLUMNS)
                .map(str::to_string)
                .collect(),
        );
    }
    Some((columns, rows))
}

// --- BeautifulSoup-grade HTML navigation and text handling ----------------
// `scraper` (html5ever) already parses real-world markup as well as BS4
// does — including broken nesting, unquoted attributes, and mis-nested tags
// — so the gap is never the parser: it is the *operations* BS4 gives you
// around the parse (`el.select`, `el.get_text`, `class_=`, `soup(...)`,
// `unescape`, `urljoin`, dedupe). These primitives close that gap without
// adding a dependency, and each one has a unit test plus a live
// nairaland.com proof.

/// Splits a BeautifulSoup `:contains("…")` pseudo out of a selector so
/// `a:contains("Topic")` keeps working (scraper has no such pseudo).
/// Returns the CSS selector plus the needle. Pure.
pub fn split_contains(selector: &str) -> (String, Option<String>) {
    let Some(index) = selector.find(":contains(") else {
        return (selector.trim().to_string(), None);
    };
    let after = &selector[index + ":contains(".len()..];
    let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
    let (body_start, closing) = match quote {
        Some(q) => (1, q),
        None => (0, ')'),
    };
    let Some(end) = after[body_start..].find(closing) else {
        return (selector.trim().to_string(), None);
    };
    let needle = after[body_start..body_start + end].to_string();
    // Tail after the closing delimiter, then the pseudo's own `)`.
    let mut tail = after[body_start + end + 1..].trim();
    if let Some(stripped) = tail.strip_prefix(')') {
        tail = stripped.trim();
    }
    let mut base = selector[..index].trim().to_string();
    base.push_str(tail);
    let base = base.trim().to_string();
    (
        if base.is_empty() {
            "*".to_string()
        } else {
            base
        },
        Some(needle),
    )
}

/// Selects with BeautifulSoup semantics: `:contains()` support plus a
/// parse error that names the position (models repair from detail, not
/// from "does not parse"). Pure.
pub fn select_with_contains(html: &str, selector: &str) -> Result<Vec<Map>, String> {
    let (base, needle) = split_contains(selector);
    let elements = select_elements(html, &base).map_err(|error| error.to_string())?;
    Ok(match needle {
        None => elements,
        Some(needle) => {
            let needle = needle.to_lowercase();
            elements
                .into_iter()
                .filter(|element| {
                    map_get(element, "text")
                        .and_then(dyn_str)
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&needle)
                })
                .collect()
        }
    })
}

/// Whitespace-collapsed, trimmed text — BS4's `get_text(strip=True)` /
/// `get_text(" ", strip=True)` idiom, applied to any string. Pure.
pub fn normalize_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// HTML entity decoding for strings that did not come from the parser
/// (regex captures, manual splitting, CSV cells) — BS4's `unescape()`.
pub fn unescape_html(text: &str) -> String {
    let document = scraper::Html::parse_fragment(text);
    document.root_element().text().collect::<Vec<_>>().join("")
}

/// Removes the nodes that never contain page content (`script`, `style`,
/// `head`, `noscript`, `svg`, `template`) so text extraction and word
/// counts stop seeing JS and CSS — BS4's
/// `soup(["script","style"]).decompose()`. Returns cleaned HTML so it can
/// be re-parsed. Pure.
/// BS4's `soup(["script","style"]).decompose()`: serializes the parsed
/// tree while dropping the nodes that never contain page content. Walks
/// the html5ever tree directly (scraper 0.27 has no element removal), so
/// nested junk (a `<script>` inside a `<div>`) is dropped too. Pure.
pub fn clean_html(html: &str) -> String {
    const JUNK: &[&str] = &["script", "style", "head", "noscript", "svg", "template"];
    let document = scraper::Html::parse_document(html);
    let mut out = String::with_capacity(html.len() / 2);
    serialize_clean(&document.tree.root(), JUNK, &mut out);
    if out.trim().is_empty() {
        html.to_string()
    } else {
        out
    }
}

/// Recursive serializer used by `clean_html`; skips junk subtrees and
/// comments (BS4 leaves comments in, but page text never needs them).
fn serialize_clean(node: &ego_tree::NodeRef<scraper::Node>, junk: &[&str], out: &mut String) {
    let value = node.value();
    if let Some(element) = value.as_element() {
        let name = element.name().to_ascii_lowercase();
        if junk.contains(&name.as_str()) {
            return;
        }
        out.push('<');
        out.push_str(&name);
        for (attr_name, attr_value) in element.attrs() {
            out.push(' ');
            out.push_str(attr_name);
            out.push_str("=\"");
            out.push_str(attr_value);
            out.push('"');
        }
        out.push('>');
        for child in node.children() {
            serialize_clean(&child, junk, out);
        }
        out.push_str("</");
        out.push_str(&name);
        out.push('>');
        return;
    }
    if let Some(text) = value.as_text() {
        out.push_str(text);
        return;
    }
    // Document / fragment roots: descend into the real content.
    for child in node.children() {
        serialize_clean(&child, junk, out);
    }
}

/// Resolves `href` against `base` the way `urllib.parse.urljoin` does —
/// the single most common thing BS4 scripts need for link harvesting
/// (`<a href="/topic/1">` → absolute). Absolute and non-navigational
/// hrefs (`#`, `mailto:`, `javascript:`, `tel:`, `data:`) pass through.
/// Pure, unit-tested; no new dependency.
pub fn join_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty() {
        return String::new();
    }
    let href_lower = href.to_ascii_lowercase();
    if href.starts_with('#') {
        return href.to_string();
    }
    if [
        "http://",
        "https://",
        "mailto:",
        "tel:",
        "javascript:",
        "data:",
        "ftp://",
        "//",
    ]
    .iter()
    .any(|scheme| href_lower.starts_with(scheme))
    {
        if let Some(rest) = href.strip_prefix("//") {
            // Protocol-relative: inherit the base scheme.
            let scheme = base
                .split_once("://")
                .map(|(scheme, _)| scheme)
                .unwrap_or("https");
            return format!("{scheme}://{rest}");
        }
        return href.to_string();
    }
    let (scheme, rest) = match base.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => return href.to_string(),
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    let resolved = if href.starts_with('/') {
        href.to_string()
    } else {
        let directory = match path.rfind('/') {
            Some(index) => &path[..index + 1],
            None => "/",
        };
        let joined = format!("{directory}{href}");
        collapse_dot_segments(&joined)
    };
    format!("{scheme}://{authority}{resolved}")
}

/// RFC 3986 dot-segment removal for relative-path resolution. Pure.
fn collapse_dot_segments(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    let mut joined = out.join("/");
    if !joined.starts_with('/') {
        joined.insert(0, '/');
    }
    if path.ends_with('/') && !joined.ends_with('/') {
        joined.push('/');
    }
    joined
}

/// Stable de-duplication (order preserved) — nav bars and footers repeat
/// the same links, so every harvested list needs it. Pure.
pub fn dedupe_values(values: Vec<Dynamic>) -> Vec<Dynamic> {
    let mut seen: Vec<ImmutableString> = Vec::new();
    let mut out: Vec<Dynamic> = Vec::new();
    for value in values {
        let key = value
            .clone()
            .try_cast::<ImmutableString>()
            .map(|text| text.to_string())
            .unwrap_or_else(|| value.to_string());
        if !seen.iter().any(|existing| *existing == key) {
            seen.push(ImmutableString::from(key));
            out.push(value);
        }
    }
    out
}

/// HTML/element navigation primitives (BeautifulSoup parity). Every
/// argument accepts either an element handle or a raw HTML string, the
/// same way the data primitives do.
fn register_html(engine: &mut Engine) {
    // element_text(el) / (el, sep) / (el, sep, strip) — BS4 get_text.
    let text_of = |map: &Map, separator: &str, strip: bool| -> String {
        let raw = map_get(map, "text").and_then(dyn_str).unwrap_or_default();
        let cleaned = if strip {
            raw.split_whitespace().collect::<Vec<_>>().join(separator)
        } else {
            raw
        };
        if strip {
            cleaned.trim().to_string()
        } else {
            cleaned
        }
    };
    engine.register_fn("element_text", move |el: Map| -> String {
        text_of(&el, " ", true)
    });
    engine.register_fn("element_text", move |el: Map, separator: &str| -> String {
        text_of(&el, separator, true)
    });
    engine.register_fn(
        "element_text",
        move |el: Map, separator: &str, strip: bool| -> String { text_of(&el, separator, strip) },
    );

    // element_classes(el) -> array of class tokens (BS4 el["class"]).
    engine.register_fn("element_classes", |el: Map| -> Dynamic {
        let classes = element_attr(&el, "class")
            .split_whitespace()
            .map(|token| Dynamic::from(token.to_string()))
            .collect::<Vec<Dynamic>>();
        Dynamic::from(classes)
    });
    // element_has_class(el, name) — BS4 class_="name" multi-token match.
    engine.register_fn("element_has_class", |el: Map, name: &str| -> bool {
        let wanted = name.trim().to_ascii_lowercase();
        if wanted.is_empty() {
            return false;
        }
        element_attr(&el, "class")
            .split_whitespace()
            .any(|token| token.eq_ignore_ascii_case(&wanted))
    });
    // element_attrs(el) -> every attribute as a map (BS4 el.attrs).
    engine.register_fn("element_attrs", |el: Map| -> Dynamic {
        map_get(&el, "attrs")
            .cloned()
            .unwrap_or_else(|| Dynamic::from(Map::new()))
    });
    // element_tag(el) -> tag name.
    engine.register_fn("element_tag", |el: Map| -> String {
        map_get(&el, "tag").and_then(dyn_str).unwrap_or_default()
    });

    // find_within(el_or_html, selector) — BS4 el.select(...).
    engine.register_fn(
        "find_within",
        |source: Dynamic, selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let html = source_html_of(&source)?;
            let elements = select_with_contains(&html, selector).map_err(runtime_error)?;
            Ok(Dynamic::from(
                elements
                    .into_iter()
                    .map(Dynamic::from)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );
    // find_containing(el_or_html, selector, needle) — BS4 find_all(string=…).
    engine.register_fn(
        "find_containing",
        |source: Dynamic, selector: &str, needle: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let html = source_html_of(&source)?;
            let combined = format!("{selector}:contains(\"{needle}\")");
            let elements = select_with_contains(&html, &combined).map_err(runtime_error)?;
            Ok(Dynamic::from(
                elements
                    .into_iter()
                    .map(Dynamic::from)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );
    // clean_html(html) — drop script/style/head/noscript/svg/template.
    engine.register_fn("clean_html", |html: &str| -> String { clean_html(html) });
    // content_links(html) — page links minus site chrome, preferring
    // detail-shaped urls (the listing items, not the menu).
    engine.register_fn(
        "content_links",
        |html: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let elements = content_links(html)?;
            Ok(Dynamic::from(
                elements
                    .into_iter()
                    .map(Dynamic::from)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );
    // link_inventory(html) — how many content vs chrome links the page has.
    engine.register_fn("link_inventory", |html: &str| -> String {
        link_inventory(html)
    });
    // normalize_text(s) / unescape_html(s) / join_url(base, href).
    engine.register_fn("normalize_text", |text: &str| -> String {
        normalize_text(text)
    });
    engine.register_fn("unescape_html", |text: &str| -> String {
        unescape_html(text)
    });
    engine.register_fn("join_url", |base: &str, href: &str| -> String {
        join_url(base, href)
    });
    // dedupe(array) — order-preserving unique.
    engine.register_fn("dedupe", |values: Vec<Dynamic>| -> Vec<Dynamic> {
        dedupe_values(values)
    });
}

/// The HTML an element handle or string carries (handles re-parse their
/// own markup, so scoped selects behave like `el.select`).
fn source_html_of(source: &Dynamic) -> Result<String, Box<EvalAltResult>> {
    if source.is_map() {
        let map = source
            .clone()
            .try_cast::<Map>()
            .ok_or_else(|| runtime_error("element handle unreadable".to_string()))?;
        return Ok(map_get(&map, "html").and_then(dyn_str).unwrap_or_default());
    }
    dyn_str(source)
        .ok_or_else(|| runtime_error("expected an element handle or an HTML string".to_string()))
}

/// Class/id words that mark site CHROME — navigation, menus, footers,
/// category rails, social rows, cookie banners. Crawlers have always
/// stripped these before extracting content (BeautifulSoup scripts do it
/// by hand); this is the same list, applied to ancestors. Generic, not
/// site-specific. Pure.
const CHROME_WORDS: &[&str] = &[
    "nav",
    "navbar",
    "navigation",
    "menu",
    "header",
    "masthead",
    "footer",
    "sidebar",
    "side-bar",
    "breadcrumb",
    "crumbs",
    "category",
    "categories",
    "cats",
    "tabs",
    "dropdown",
    "submenu",
    "social",
    "share",
    "sharing",
    "search",
    "language",
    "theme",
    "logo",
    "cookie",
    "cookies",
    "consent",
    "banner",
    "promo",
    "advert",
    "adverts",
    "ads",
    "subscribe",
    "pagination",
    "pager",
    "toolbar",
    "skip",
];

/// True when a tag + class/id pair reads as site chrome. Takes plain
/// strings rather than scraper types: scraper re-exports `Element` as the
/// selector TRAIT, not the concrete struct. Pure.
fn is_chrome_markup(tag: &str, classes: &str, id: &str) -> bool {
    let name = tag.trim().to_ascii_lowercase();
    if ["nav", "header", "footer", "aside", "menu"].contains(&name.as_str()) {
        return true;
    }
    let haystack = format!("{} {}", classes, id).to_ascii_lowercase();
    CHROME_WORDS.iter().any(|word| haystack.contains(word))
}

/// Walks the document once, returning for every `<a href>` whether it sits
/// inside site chrome (itself or an ancestor). A single tree pass instead
/// of a per-link parent walk: one document parse, no repeated lookups.
/// Pure.
fn anchor_chrome_flags(document: &scraper::Html) -> Vec<bool> {
    fn walk(node: &ego_tree::NodeRef<scraper::Node>, inside_chrome: bool, out: &mut Vec<bool>) {
        let value = node.value();
        if let Some(element) = value.as_element() {
            let classes = element.classes().collect::<Vec<_>>().join(" ");
            let chrome = inside_chrome
                || is_chrome_markup(element.name(), &classes, element.id().unwrap_or(""));
            if element.name().eq_ignore_ascii_case("a") && element.attr("href").is_some() {
                out.push(chrome);
            }
            for child in node.children() {
                walk(&child, chrome, out);
            }
            return;
        }
        for child in node.children() {
            walk(&child, inside_chrome, out);
        }
    }
    let mut out = Vec::new();
    walk(&document.tree.root(), false, &mut out);
    out
}

/// Path shape of an href: how many real segments does it have? Section
/// links have one (`/politics`), detail links have an id + slug
/// (`/8767162/shirt-for-sale`). Counting segments — not matching a site —
/// is what keeps this generic. Pure.
fn href_path_segments(href: &str) -> usize {
    let without_scheme = href.split_once("://").map(|(_, rest)| rest).unwrap_or(href);
    let path = without_scheme.split(['?', '#']).next().unwrap_or("");
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .count()
}

/// True when the href is worth keeping at all (anchors, `javascript:`,
/// empty targets are never content items).
fn is_navigable_href(href: &str) -> bool {
    let trimmed = href.trim();
    !trimmed.is_empty()
        && !trimmed.starts_with('#')
        && !trimmed.starts_with("javascript:")
        && !trimmed.starts_with("mailto:")
        && !trimmed.starts_with("tel:")
}

/// Content links of a page: the links a scraper would actually want —
/// navigation furniture removed, detail-shaped links preferred. Returns
/// element maps so scripts read `link.text` / `extract_attribute` exactly
/// like `parse_html` results.
///
/// Robustness ladder, so no page is ever emptied by a heuristic:
/// 1. non-chrome links that have a detail-shaped url (id + slug);
/// 2. otherwise every non-chrome link;
/// 3. otherwise every link at all — some sites wrap their content in
///    header/menu-named containers, and returning the links beats
///    returning nothing.
///
/// Pure, unit-tested.
pub fn content_links(html: &str) -> Result<Vec<Map>, Box<EvalAltResult>> {
    if html.len() > SCRIPT_MAX_HTML_BYTES {
        return Err(runtime_error(format!(
            "HTML input exceeds the {} byte script limit",
            SCRIPT_MAX_HTML_BYTES
        )));
    }
    let document = scraper::Html::parse_document(html);
    let Ok(selector) = scraper::Selector::parse("a[href]") else {
        return Err(runtime_error("link selector does not parse".to_string()));
    };
    let flags = anchor_chrome_flags(&document);
    let mut detail: Vec<Map> = Vec::new();
    let mut section: Vec<Map> = Vec::new();
    let mut all: Vec<Map> = Vec::new();
    for (index, link) in document.select(&selector).take(1000).enumerate() {
        let href = link.value().attr("href").unwrap_or("").to_string();
        if !is_navigable_href(&href) {
            continue;
        }
        let map = element_map(&link);
        all.push(map.clone());
        if flags.get(index).copied().unwrap_or(false) {
            continue;
        }
        if href_path_segments(&href) >= 2 {
            detail.push(map);
        } else {
            section.push(map);
        }
    }
    Ok(if !detail.is_empty() {
        detail
    } else if !section.is_empty() {
        section
    } else {
        all
    })
}

/// Page link census, measured from the page itself — never guessed from
/// URL shape or site knowledge. Two independent views, because either
/// alone misleads:
/// * furniture: anchors inside nav-ish elements (tag or class/id) —
///   the classic menu/footer/rail;
/// * landmark: anchors inside the document's main content region
///   (`<main>`, `<article>`, `[role=main]`) versus everything else.
///   Landmark is what separates "this page's items" from "the site's
///   furniture" on pages whose menu carries no telling class names.
///
/// Pure, unit-tested.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LinkCounts {
    pub total: usize,
    pub content: usize,
    pub chrome: usize,
    pub section: usize,
    pub dead: usize,
    /// Links inside the main landmark (`<main>` / `<article>` /
    /// `[role=main]`); 0 when the page has no such landmark.
    pub in_main: usize,
    /// Navigable links outside that landmark.
    pub outside_main: usize,
}

/// Census of an HTML page's links. Nothing here is site-specific, so it
/// holds for forums, shops, blogs, and dashboards alike.
pub fn link_counts(html: &str) -> LinkCounts {
    let document = scraper::Html::parse_document(html);
    let Ok(selector) = scraper::Selector::parse("a[href]") else {
        return LinkCounts::default();
    };
    let chrome_flags = anchor_chrome_flags(&document);
    let landmark_flags = anchor_in_main_flags(&document);
    let mut counts = LinkCounts::default();
    for (index, link) in document.select(&selector).enumerate() {
        counts.total += 1;
        let href = link.value().attr("href").unwrap_or("").trim().to_string();
        if !is_navigable_href(&href) {
            counts.dead += 1;
            continue;
        }
        if landmark_flags.get(index).copied().unwrap_or(false) {
            counts.in_main += 1;
            counts.outside_main += 0;
        } else {
            counts.outside_main += 1;
        }
        if chrome_flags.get(index).copied().unwrap_or(false) {
            counts.chrome += 1;
            continue;
        }
        if href_path_segments(&href) >= 2 {
            counts.content += 1;
        } else {
            counts.section += 1;
        }
    }
    counts
}

/// True when this page is mostly furniture around a small content
/// landmark — the situation where "return every link" cannot be what the
/// user wanted. Two guards keep it honest: the page must actually have a
/// `<main>`-style landmark (no landmark, no judgement), and at least 60%
/// of its navigable links must sit outside it. A page whose items are
/// half the page (a shop grid next to a small nav) is therefore never
/// condemned. Pure, unit-tested.
pub fn page_is_furniture_heavy(counts: &LinkCounts) -> bool {
    let navigable = counts.in_main + counts.outside_main;
    counts.total >= 10
        && counts.in_main > 0
        && navigable > 0
        && counts.outside_main * 10 >= navigable * 6
}

/// For every `<a href>`, whether it sits inside the page's main content
/// landmark (`<main>`, `<article>`, `[role=main]`). Modern markup always
/// marks the content region; everything outside it is navigation,
/// sidebar, or footer. This is the structural signal that works even on
/// sites whose menu rails carry no telling class names. Single tree
/// pass, one document parse. Pure.
fn anchor_in_main_flags(document: &scraper::Html) -> Vec<bool> {
    fn walk(node: &ego_tree::NodeRef<scraper::Node>, in_main: bool, out: &mut Vec<bool>) {
        let value = node.value();
        if let Some(element) = value.as_element() {
            let name = element.name().to_ascii_lowercase();
            let is_main = in_main
                || matches!(name.as_str(), "main" | "article")
                || element
                    .attr("role")
                    .map(|role| role.eq_ignore_ascii_case("main"))
                    .unwrap_or(false);
            if name == "a" && element.attr("href").is_some() {
                out.push(is_main);
            }
            for child in node.children() {
                walk(&child, is_main, out);
            }
            return;
        }
        for child in node.children() {
            walk(&child, in_main, out);
        }
    }
    let mut out = Vec::new();
    walk(&document.tree.root(), false, &mut out);
    out
}

/// Link shape summary for the variable catalog: the evidence that lets a
/// model tell page furniture from content items instead of guessing.
/// Pure, unit-tested.
pub fn link_inventory(html: &str) -> String {
    let counts = link_counts(html);
    let document = scraper::Html::parse_document(html);
    let Ok(selector) = scraper::Selector::parse("a[href]") else {
        return "links: 0".to_string();
    };
    let flags = anchor_chrome_flags(&document);
    let mut samples: Vec<String> = Vec::new();
    for (index, link) in document.select(&selector).enumerate() {
        let href = link.value().attr("href").unwrap_or("").trim().to_string();
        if !is_navigable_href(&href) || flags.get(index).copied().unwrap_or(false) {
            continue;
        }
        if href_path_segments(&href) >= 2 && samples.len() < 4 {
            let text = normalize_text(&link.text().collect::<Vec<_>>().join(" "));
            samples.push(format!(
                "{} -> {}",
                if text.is_empty() { "(no text)" } else { &text },
                href
            ));
        }
    }
    let mut parts = vec![format!("links: {} total", counts.total)];
    if counts.in_main > 0 {
        parts.push(format!(
            "{} links inside the page's main content (<main>/<article>)",
            counts.in_main
        ));
        parts.push(format!(
            "{} links outside it (menus, sidebars, footers, rails)",
            counts.outside_main
        ));
    } else {
        parts.push(format!(
            "{} links outside nav/menu/header/footer, {} in furniture elements",
            counts.content + counts.section,
            counts.chrome
        ));
    }
    if counts.dead > 0 {
        parts.push(format!("{} non-navigational (#/javascript:)", counts.dead));
    }
    if !samples.is_empty() {
        parts.push(format!("content samples: {}", samples.join(" | ")));
    }
    parts.join(" — ")
}

/// True when a draft takes EVERY link on the page instead of a scoped
/// set — the structural mistake behind "all topics" returning the menu.
/// Recognises the unscoped forms (`a`, `a[href]`, `"a[href], a"` with no
/// container/context qualifier) and treats `content_links(...)` and any
/// qualified selector (`main a[href]`, `.topic-list a`, `article > a`)
/// as scoped. Pure, unit-tested.
pub fn is_unscoped_link_sweep(source: &str) -> bool {
    if source.contains("content_links") {
        return false;
    }
    for line in source.lines() {
        let line = line.trim();
        let Some(rest) = line.split_once('(') else {
            continue;
        };
        if !rest.0.ends_with("parse_html") && !rest.0.ends_with("find_within") {
            continue;
        }
        let Some((_, args)) = line.split_once(',') else {
            continue;
        };
        // The selector argument: quote it, then decide whether it names a
        // bare anchor sweep or something qualified.
        let quote = args.find('"').or_else(|| args.find('\''));
        let Some(start) = quote else { continue };
        let rest_args = &args[start + 1..];
        let Some(end) = rest_args.find(['"', '\'']) else {
            continue;
        };
        let selector = &rest_args[..end];
        // An empty selector reads the whole document as ONE handle, not as
        // a list of links — never a sweep.
        let bare = selector
            .split(',')
            .map(str::trim)
            .all(|part| matches!(part, "a" | "a[href]" | "*" | "[href]"));
        if bare {
            return true;
        }
    }
    // A scoped selector anywhere wins over nothing found at all.
    false
}

/// True when the request itself really is "every link on the page", which
/// makes an unscoped sweep the correct answer rather than a mistake.
pub fn request_wants_every_link(request: &str) -> bool {
    let lowered = request.to_ascii_lowercase();
    [
        "all links",
        "every link",
        "all the links",
        "every url",
        "all urls",
        "all hrefs",
        "list every link",
        "all links on the page",
    ]
    .iter()
    .any(|phrase| lowered.contains(phrase))
}

/// Why a verified link result is furniture rather than an answer, or
/// `None` when it is acceptable.
///
/// The verdict is structural, never cosmetic: it fires only when the
/// draft swept every link on a page whose links are mostly navigation
/// chrome. A scoped script, a page with no chrome, or a request that
/// really is "every link" all pass — so a correct result is never
/// blocked, on any site. Pure, unit-tested.
pub fn link_result_problem(
    source: &str,
    request: &str,
    scope: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    if request_wants_every_link(request) || !is_unscoped_link_sweep(source) {
        return None;
    }
    // Judge the page the draft actually reads.
    let html = scope
        .values()
        .find(|value| value.contains('<'))
        .map(String::as_str)?;
    let counts = link_counts(html);
    if !page_is_furniture_heavy(&counts) {
        return None;
    }
    Some(format!(
        "your script returned EVERY link on the page, but this page is mostly furniture: only {} of its {} links sit in the page's main content region (<main>/<article>), and {} more sit outside it in menus, sidebars, rails and footers. The request asked for the page's items, so this output is the site's furniture, not an answer.\nFix it structurally: either take the content links with `content_links(<variable>)`, or scope to the region that holds the items — e.g. `parse_html(<variable>, \"main a[href]\")`, `article a[href]`, `[itemprop] a[href]`, `tr td a[href]` — and read the fields from each match.",
        counts.in_main, counts.total, counts.outside_main
    ))
}

/// System prompt for AI script authoring (plain English → recipe). This
/// text is the robustness contract: it names every primitive with exact
/// signatures, the mutate-in-place idiom most models get wrong on the
/// first try, and the output discipline (script only, no prose). The
/// authoring loop is generate → verify → iterate: the model never needs
/// to be perfect, because `human_script_verify` executes every draft
/// against live inputs before it can become a step.
pub const SCRIPT_GENERATION_GUIDE: &str = r#"You write Rhai recipes for the Keres browser automation recorder. A recipe runs inside recordings at replay with ZERO model calls, so it must be fully self-contained: all data comes from its inputs (run variables, visible by name) and the fixed primitives below. There is no network except http_get/http_post, no shell, no other libraries.

CRITICAL — Rhai's NATIVE string calls MUTATE in place and return nothing. There is NO string to_upper()/tostring chaining. Always copy-then-mutate:
  let clean = raw; clean.replace("$", ""); clean.trim(); clean.make_upper();
  let upper = name; upper.make_upper();
  PREFER the non-mutating text_* primitives below — they RETURN the new value and compose:
  let clean = text_trim(text_replace(raw, "$", "")); let upper = text_upper(name);

PRIMITIVES (exact names and signatures — call nothing else):
Files (sandboxed saved-files workspace; paths are bare names like "out.csv"):
  read_file(path) -> string | write_file(path, content) -> string
  append_file(path, content) -> string | file_exists(path) -> bool
  list_files(dir) -> array of names
  list_dir(dir) -> array of maps {name, is_dir, size}
  path_exists(path) -> bool | file_size(path) -> bytes
  create_dir(path) | delete_file(path) | delete_dir(path)
  rename_file(from, to) | copy_file(from, to) | move_file(from, to)
Documents (read the DATA out of any file — the format is detected for you):
  read_document(path) -> map {kind, text, pages, sheets, columns, rows, headings, links, title}
    kind is one of: pdf, word, spreadsheet, csv, markdown, json, html, xml, yaml, toml, text, presentation, epub, rtf.
    pdf also carries `pages`; spreadsheets/csv carry `columns` + `rows`; markdown carries `headings` + `links`; html carries `title` + `links`.
  read_spreadsheet(path[, sheet_name]) -> map (xlsx/xlsm/xls/ods/csv — header in `columns`, data in `rows`)
  read_json_file(path) -> value (the parsed JSON, not text)
  write_markdown(path, content) -> string
  write_spreadsheet(path, columns_array, rows_array_of_arrays) -> string (writes .xlsx when the path ends in .xlsx, else .csv)
  write_json(path, value) -> string
Editing a table (read → change → write; an edited .xlsx is rewritten, so cell formatting is not kept — a .csv keeps everything):
  update_cell(path, row_index, column, value) -> string (row_index counts DATA rows, 0-based; column is an index OR the column name)
  set_cell(path, column, value, match_column, match_value) -> string (the first row where match_column equals match_value gets the new value)
  append_row(path, cells_array) -> string
Data:
  parse_json(text) -> value | stringify_json(value) -> string
  parse_html(html, selector) -> array of element maps {tag, html, text, attrs{...}} ("" selector = one whole-document handle; :contains("word") filters by text, BeautifulSoup style)
  extract_text(html_or_element, selector) -> string (newline-joined; "" selector = the element/document itself)
  extract_attribute(element, attr) -> string ("" when absent; case-insensitive)
  extract_table(html, selector) -> array of string-arrays (first match; th+td)
Element maps (BeautifulSoup parity — the parser handles broken markup as well as BS4):
  element_text(el) | element_text(el, sep) | element_text(el, sep, strip) -> string (get_text)
  element_tag(el) | element_attrs(el) | element_classes(el) -> array | element_has_class(el, name) -> bool
  find_within(el_or_html, selector) -> array of element maps (el.select(...))
  find_containing(el_or_html, selector, "text") -> array (find_all(string=...))
HTML hygiene (real pages carry JS/CSS/entities/relative links):
  content_links(html) -> array of element maps — the page's CONTENT links: menu/header/footer/category-rail links removed, detail-shaped urls (two or more path segments, like /id/slug) preferred over section links. USE THIS for "all topics / all products / all articles" — `a[href]` also returns the whole navigation.
  link_inventory(html) -> string ("links: 140 total — 36 content … 58 site chrome …")
  clean_html(html) -> string (drops script/style/head/noscript/svg/template — BS4 decompose)
  normalize_text(s) -> string (collapse whitespace, trim)
  unescape_html(s) -> string (resolve &amp; &quot; &#39; … — BS4 unescape)
  join_url(base, href) -> string (absolute URL, urllib urljoin semantics)
  dedupe(array) -> array (order-preserving unique; nav/footer repeat links)
Element pattern (parse ONCE, read fields — no re-selecting per item):
  let links = content_links(source_html);
  for link in links { let name = link.text; let url = extract_attribute(link, "href"); }
Text cleaning (NON-mutating — each RETURNS the new string, so they compose):
  text_trim(s) | text_trim_start(s) | text_trim_end(s) -> string
  text_upper(s) | text_lower(s) | text_title_case(s) -> string
  text_replace(s, from, to) -> string (every occurrence) | text_replace_first(s, from, to) -> string
  text_split(s, separator) -> array | text_split_lines(s) -> array | text_split_whitespace(s) -> array
  text_join(array, separator) -> string
  text_contains(s, needle) -> bool | text_starts_with(s, prefix) -> bool | text_ends_with(s, suffix) -> bool
  text_is_blank(s) -> bool | text_truncate(s, max_chars) -> string
  slugify(s) -> string ("Hello, World!" -> "hello-world")
  slug_to_title(s) -> string ("shirt-for-sale.html" -> "Shirt For Sale")
  strip_html_tags(html) -> string (readable text, markup removed)
Advanced regex (one pattern, input capped; use these for parsing messy values):
  regex_match(text, pattern) -> bool | regex_replace(text, pattern, replacement) -> string
  regex_replace_first(text, pattern, replacement) -> string
  regex_extract(text, pattern) -> string (first capture group, else whole match, else "")
  regex_extract_all(text, pattern) -> array (EVERY match: first group, else whole match)
  regex_captures(text, pattern) -> map {"0": whole, "1": group1, ..., plus named groups; missing = absent}
  regex_captures_all(text, pattern) -> array of those maps
  regex_split(text, pattern) -> array | regex_count(text, pattern) -> int | regex_escape(literal) -> string
URL decomposition (the evidence that separates topics/detail pages from menu links):
  is_url(s) -> bool | extract_urls(text) -> array | strip_urls(text) -> string
  url_host(url) | url_path(url) | url_basename(url) | url_strip_query(url) -> string
  url_segments(url) -> array (decoded path segments)
  url_shape(url) -> string ("/news/1234/shirt" -> "/news/:id/shirt"; "/" and "/login" stay shallow)
  url_query(url) -> map (decoded query parameters)
  join_url(base, href) | url_decode(s) | url_encode(s) -> string
Row-shaped data cleaning (works on parse_csv maps AND read_document rows arrays):
  filter_rows(rows, column, pattern) -> rows whose cell matches the regex (empty pattern = non-empty cell)
  dedupe_rows(rows, column) -> rows unique by that column ("" = whole row)
  select_columns(rows, array_of_columns) -> rows reduced to those columns
  sort_rows(rows, column, descending_bool) -> rows sorted by that cell
  pluck_column(rows, column) -> array of that column's values
  count_by(rows, column) -> map {value: count}
  flatten(array_of_arrays) -> array
Random (seeded per execution — same seed replays identically):
  random_string(len) | random_number(min, max) | random_uuid() | random_date("YYYY-MM-DD"|epoch_ms, same)
CSV (escaping handled in Rust — pass rows, never hand-roll delimiters):
  write_csv(path, array_of_arrays) | append_csv(path, array_of_arrays)
  parse_csv(path) -> array of maps (FIRST ROW IS THE HEADER; read row["col"])
HTTP (http/https only, timed out, max 5 calls): http_get(url) | http_post(url, json_body)
  both return {status, body} — branch on status, never assume 2xx.
System: current_time() -> epoch ms | format_date(ms, "chrono format")
Keres: log(msg) | fail(reason) (honest stop) | send_to_composio(tool, args_json)
Rhai natives you may use: for/in, while, if/else, arrays disparity push()/len(), maps #{}, string len()/contains()/starts_with()/ends_with()/split(), numbers, string interpolation `Hello ${name}`.

RULES:
1. Reply with ONLY the Rhai script — no markdown fences, no prose, no explanation.
2. Inputs arrive as variables (names given in the request). Reference them directly — use ONLY those exact names, never invent a variable name. When an example below shows a placeholder name that differs from the request's list, THE REQUEST WINS: substitute the request's exact name. If NO variables are in scope, do not reference any variable: work from the saved files by exact name (e.g. `parse_csv("data.csv")`). Only reply `fail("need ...")` when the request truly needs page data that no saved file and no variable holds.
3. The script's LAST expression is its result (stored into the step variable): a string stays raw, anything else serializes to JSON.
4. Prefer selectors over URLs: never freeze a dynamic link into the script when a click/locator step drives the navigation.
5. Keep it short and linear; one job per script. If the request is impossible with these primitives, reply `fail("reason")` as the whole script.
6. CSV outputs always start with a header row. File paths are bare names.
7. Never invent data: empty extraction yields "" or [] and the script still succeeds; use fail() only when the request itself cannot be satisfied.
8. This is Rhai, NOT JavaScript: there is NO C-style for(;;) loop, NO let inside loop headers, NO arrow functions. Iterate with `for item in list` (or `for i in 0..n` over ranges) or `while` only.
9. Documents: use read_document(path) for ANY file (pdf, xlsx, docx, md, csv, json, html...) — it detects the format. It returns a MAP: read doc.text, doc.rows, doc.columns, doc.headings, doc.links. Loop over doc.rows with `for row in doc.rows { row[0] }` (each row is an array of cells).
10. Editing an existing file: use update_cell / set_cell / append_row for tables (they keep the header row), write_json for JSON, write_markdown for Markdown, write_spreadsheet for a fresh sheet. Never rebuild a CSV by hand — append_csv and the table editors handle the quoting.
11. ANALYSE BEFORE CODING. The request carries a measured DATA ANALYSIS of the live values/files: real columns, sample rows, distinct/empty counts and URL path shapes. Read it first. Choose column names, filters and regexes from that evidence. Never guess a column name, a class name or a URL pattern the catalog does not show.
12. CLEANING MEANS FILTERING, NORMALISING THEN EMITTING. For "only topics / only products / only the real items" requests: read the rows, keep the rows whose URL shape/value is a detail item, drop furniture (homepage "/", "/login", one-segment section links, duplicates), normalise the label (text_trim / normalize_text / slug_to_title), then emit the requested fields. Returning every row is not cleaning. When the ranked shapes show a dominant numeric-id detail shape (`/:id/:slug`), require that shape and treat `/news/:id` pagination, `/hopto/...` rails and one-segment sections as furniture.
13. A FILE request needs no run variable. `parse_csv("name.csv")` returns array-of-maps keyed by the header (row["col"]); `read_document("name.xlsx")` returns {columns, rows} where each row is an array (row[0]). Use the exact file name from the catalog.
14. When output is a table, prefer writing it with write_csv/write_spreadsheet (header row first) and return a short summary or the rows; do not hand-roll CSV quoting.

EXAMPLE (topic names + urls — canonical list scrape; `source_html` below is a PLACEHOLDER — replace it with the exact variable name the request lists, e.g. `page_source`):
  let links = content_links(source_html);
  let rows = [];
  for link in links {
      let name = text_trim(link.text);
      let url = extract_attribute(link, "href");
      if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
  }
  rows

EXAMPLE (clean an EXISTING links file into topics — the "todays_topics.csv" case; use the EXACT column names the catalog prints, here Topic/Link):
  let rows = parse_csv("todays_topics.csv");
  let seen = [];
  let topics = [];
  let csv = [["topic", "url"]];
  for row in rows {
      let label = text_trim(row["Topic"]);
      let link = text_trim(row["Link"]);
      // The ranked shapes in the catalog name the item shape. If detail items
      // are "/:id/:slug", require that shape: "/news/2" pagination,
      // "/hopto/..." rails and one-segment sections are NOT topics.
      let shape = url_shape(link);
      let item = shape.starts_with("/:id/") || shape == "/:id";
      let furniture = regex_match(link, "(?i)/(login|register|privacy|terms|about|contact)(/|$)");
      if item && !furniture {
          let key = text_lower(label);
          if label.len() > 0 && !seen.contains(key) {
              seen.push(key);
              topics.push(#{"topic": label, "url": link});
              csv.push([label, link]);
          }
      }
  }
  write_csv("todays_topics_clean.csv", csv);
  topics

SELECTORS — choose them from the variable catalog in the request, never from memory:
  The catalog shows real tag counts (e.g. "<a=412"), the real link inventory, and real link texts. If it shows "<a href=408", then "a[href]" matches and a guessed class name like ".topic-title" does not. Prefer the broad attribute selector ("a[href]", "[itemprop]", "tr td") and let the script skip what it does not need, rather than inventing a specific class.

SITE FURNITURE vs PAGE CONTENT — the difference between a useful script and a menu dump:
  Almost every real page mixes three kinds of link: furniture (logo, sign-in, category rail, footer, social, breadcrumbs), section links (one path segment, e.g. "/politics"), and content items (a detail url, e.g. "/8767162/shirt-for-sale"). `parse_html(html, "a[href]")` returns ALL of them, so when the request names the page's actual ITEMS (topics, products, articles, listings, results, threads) an `a[href]` sweep answers with the site's furniture — it runs, it is non-empty, and it is wrong.
  Pick the narrowest selector that still matches the items:
    - `content_links(html)` — page links minus furniture, detail-shaped urls preferred. The general default for item lists that are links.
    - a scoped container selector when you can see one in the catalog's tag counts or content samples: `parse_html(html, "main a[href]")`, `article a[href]`, `[itemprop] a[href]`, `tr td a[href]`, `ul.results > li > a`.
    - when the items are NOT links (cards, rows, table cells), select the container and read fields from it: `parse_html(html, "main article, li.product, tr")`, then `element_text(el)`, `element_attrs(el)`, `find_within(el, "a[href]")`.
  Use a bare `a[href]` sweep ONLY when the request really is every link on the page (then say so by keeping the sweep — it will be accepted).
  The catalog line "links: N total — M content links outside the nav/menu/header/footer — K site chrome" tells you the ratio: when content is a small share of a large total, a full sweep is certainly the wrong selector.

DATA ANALYSIS vs GUESSING — cleaning existing files:
  When the request works on a saved file, the catalog contains a DATA ANALYSIS block: the real file name, columns, row count, per-column distinct/empty counts, sample values, and (for URL columns) the actual path shapes with counts (e.g. "/news/:id/:slug x30 | /politics x8 | / x2").
  Use it as the specification:
    - Use the exact column names it prints (row["url"], not row["link"]).
    - Choose the filter from the shapes: deep item shapes are content; "/" and one-segment shapes are furniture.
    - Prefer shape/completeness tests over a hard-coded site name or an invented class.
    - If a column's samples are labels, do not run them through slug_to_title; if they are slugs, do.
  A cleaning script that keeps every row has not cleaned anything. If the catalog shows duplicates, dedupe_rows; if it shows empty cells, skip them with text_is_blank; if labels are encoded, decode with slug_to_title/url_decode.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Arc<ScriptCtx> {
        Arc::new(ScriptCtx::new(
            std::env::temp_dir().join(format!("keres-script-test-{}", std::process::id())),
            42,
        ))
    }

    fn run(source: &str) -> Result<String, KeresError> {
        run_script(source, &BTreeMap::new(), ctx())
    }

    #[test]
    fn control_flow_over_primitives() {
        let out = run(r#"
            let rows = [];
            for i in 0..3 {
                rows.push(["name" + i, i * 2]);
            }
            rows
            "#)
        .unwrap();
        assert_eq!(out, "[[\"name0\",0],[\"name1\",2],[\"name2\",4]]");
    }

    #[test]
    fn flagship_extraction_flow() {
        // Rhai string calls MUTATE in place (replace/trim/make_upper
        // return unit) — recipes copy-then-mutate. This is the idiom the
        // editor starter and AI guidance teach.
        let out = run(
            r#"
            let html = "<div class='product'><span class='name'>Widget</span><span class='price'>$42.00</span></div>";
            let names = extract_text(html, ".name");
            names.trim();
            let prices = extract_text(html, ".price");
            prices.replace("$", "");
            prices.trim();
            stringify_json(#{"name": names, "price": prices})
            "#,
        )
        .unwrap();
        assert_eq!(out, r#"{"name":"Widget","price":"42.00"}"#);
    }

    #[test]
    fn string_mutation_idiom() {
        // Rhai string calls mutate the variable (unit return) — plain
        // `s.trim()` as a final expression yields the mutated value.
        let out = run(r#"let s = "  hi  "; s.trim(); s"#).unwrap();
        assert_eq!(out, "hi");
    }

    #[test]
    fn table_and_csv_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let rendered = run_script(
            r#"
            let html = "<table><tr><th>n</th><th>p</th></tr><tr><td>a</td><td>1</td></tr></table>";
            let rows = extract_table(html, "table");
            write_csv("out.csv", rows);
            let back = parse_csv("out.csv");
            back[0]["p"]
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "1");
    }

    #[test]
    fn same_seed_same_randomness() {
        let first = run_script("random_uuid()", &BTreeMap::new(), ctx()).unwrap();
        let second = run_script("random_uuid()", &BTreeMap::new(), ctx()).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.len(), 36);
    }

    #[test]
    fn folders_are_created_and_files_moved_inside_the_sandbox() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let rendered = run_script(
            r#"
            create_dir("reports");
            write_file("reports/one.txt", "hello");
            move_file("reports/one.txt", "reports/two.txt");
            list_files("reports")[0]
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "two.txt");
        assert!(dir.path().join("reports").join("two.txt").exists());
    }

    #[test]
    fn a_table_can_be_read_updated_and_written_back() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        run_script(
            r#"write_csv("prices.csv", [["item", "price"], ["widget", "10"], ["gadget", "20"]]);"#,
            &BTreeMap::new(),
            ctx.clone(),
        )
        .unwrap();
        let rendered = run_script(
            r#"
            set_cell("prices.csv", "price", "25", "item", "gadget");
            let table = read_document("prices.csv");
            table.rows[1][1]
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "25");
    }

    #[test]
    fn update_cell_takes_a_column_name_or_an_index() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        run_script(
            r#"write_csv("t.csv", [["a", "b"], ["1", "2"], ["3", "4"]]);"#,
            &BTreeMap::new(),
            ctx.clone(),
        )
        .unwrap();
        run_script(
            r#"update_cell("t.csv", 0, "b", "ninety");"#,
            &BTreeMap::new(),
            ctx.clone(),
        )
        .unwrap();
        let rendered = run_script(
            r#"read_document("t.csv").rows[0][1]"#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "ninety");
    }

    #[test]
    fn markdown_documents_expose_their_headings_and_links() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("note.md"),
            "# Title\n\nSee [docs](https://example.test/docs).\n\n## Next\n\nBody.\n",
        )
        .unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let rendered =
            run_script(r#"read_document("note.md").title"#, &BTreeMap::new(), ctx).unwrap();
        assert_eq!(rendered, "Title");
    }

    #[test]
    fn json_files_round_trip_through_the_primitives() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let rendered = run_script(
            r#"
            write_json("data.json", #{"name": "widget", "count": 2});
            read_json_file("data.json").count
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "2");
    }

    #[test]
    fn hostile_loop_dies_on_budget() {
        let err = run("let x = 0; while true { x += 1; }").unwrap_err();
        assert_eq!(err.code, "SCRIPT_BUDGET_EXCEEDED");
    }

    #[test]
    fn import_and_eval_are_disabled() {
        let err = run(r#"import "x.rhai";"#).unwrap_err();
        assert!(err.message.contains("import") || err.message.contains("disabled"));
        // Disabled symbols die at parse time, not runtime.
        let err = run(r#"eval("1+1");"#).unwrap_err();
        assert!(err.message.contains("eval"));
    }

    #[test]
    fn path_traversal_refused() {
        let err = run(r#"read_file("../../secret");"#).unwrap_err();
        assert_eq!(err.code, "SCRIPT_RUNTIME");
    }

    #[test]
    fn non_http_scheme_refused() {
        let err = run(r#"http_get("file:///etc/passwd");"#).unwrap_err();
        assert_eq!(err.code, "SCRIPT_RUNTIME");
    }

    #[test]
    fn fail_is_honest() {
        let err = run(r#"fail("nothing to do");"#).unwrap_err();
        assert!(err.message.contains("nothing to do"));
    }

    #[test]
    fn verify_gate_accepts_byte_equal_only() {
        let source = r#"let s = "hi"; s.make_lower(); s"#;
        let out = verify_script(source, &BTreeMap::new(), ctx(), Some("hi")).unwrap();
        assert_eq!(out, "hi");
        let err = verify_script(source, &BTreeMap::new(), ctx(), Some("BYE")).unwrap_err();
        assert_eq!(err.code, "SCRIPT_UNVERIFIED");
    }

    #[test]
    fn hash_is_stable_hex() {
        assert_eq!(hash_output("abc").len(), 64);
        assert_eq!(hash_output("abc"), hash_output("abc"));
    }

    #[test]
    fn fences_strip_and_syntax_checks() {
        assert_eq!(strip_fences("```rhai\nlet x = 1;\nx\n```"), "let x = 1;\nx");
        assert_eq!(strip_fences("  plain  "), "plain");
        assert!(check_syntax("let x = 1; x").is_ok());
        assert!(check_syntax("").is_err());
        assert!(check_syntax("let = broken((").is_err());
        // Every primitive in the guide resolves in the engine: the guide
        // and the registration cannot drift apart silently.
        for name in [
            "read_file",
            "write_file",
            "append_file",
            "file_exists",
            "list_files",
            "parse_json",
            "stringify_json",
            "parse_html",
            "extract_text",
            "extract_attribute",
            "extract_table",
            "regex_match",
            "regex_replace",
            "regex_extract",
            "regex_extract_all",
            "regex_captures",
            "regex_captures_all",
            "regex_split",
            "regex_count",
            "regex_replace_first",
            "regex_escape",
            "text_trim",
            "text_replace",
            "text_split",
            "text_join",
            "text_title_case",
            "slugify",
            "slug_to_title",
            "strip_html_tags",
            "is_url",
            "url_shape",
            "url_segments",
            "url_query",
            "extract_urls",
            "strip_urls",
            "filter_rows",
            "dedupe_rows",
            "select_columns",
            "sort_rows",
            "pluck_column",
            "count_by",
            "flatten",
            "random_string",
            "random_number",
            "random_uuid",
            "random_date",
            "write_csv",
            "append_csv",
            "parse_csv",
            "http_get",
            "http_post",
            "current_time",
            "format_date",
            "send_to_composio",
            "log",
            "fail",
        ] {
            assert!(
                SCRIPT_GENERATION_GUIDE.contains(name),
                "guide documents {name}"
            );
        }
    }

    /// Messy forum-style HTML: unclosed tags, entities, mixed case attrs,
    /// nested markup inside links — the advanced-page gauntlet.
    fn forum_fixture() -> &'static str {
        r#"<html><head><title>Board</title></head><body>
<div class="topics"><a HREF="/t/1"><b>First &amp; Best</b><span> (12)</span></a>
<a href='/t/2'>Second topic
<a href="/t/3"><img src="x.png">Third</a>
<a>No href here</a></div></body></html>"#
    }

    #[test]
    fn topics_flow_returns_names_and_urls() {
        // The exact user scenario: page source in, topic names + urls out.
        let mut vars = BTreeMap::new();
        vars.insert("page_source".to_string(), forum_fixture().to_string());
        let out = run_script(
            r#"
let links = parse_html(page_source, "a[href]");
            let rows = [];
        for link in links {
            let name = link.text;
            name.trim();
            let url = extract_attribute(link, "href");
            if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
        }
        rows
        "#,
            &vars,
            ctx(),
        )
        .expect("topics script runs");
        assert!(out.contains("First & Best"), "{out}");
        assert!(out.contains("/t/1"), "{out}");
        assert!(out.contains("Second topic"), "{out}");
        assert!(out.contains("/t/2"), "{out}");
        assert!(out.contains("Third"), "{out}");
        assert!(!out.contains("No href here"), "{out}");
    }

    #[test]
    fn invented_variable_name_is_caught_statically() {
        // The live script_test failure: the draft said `pageHtml` while the
        // scope held `page_source`. Caught BEFORE the proof runs, so the
        // repair cycle spends its retries on a real fix.
        let scope = vec!["page_source".to_string()];
        let draft = r#"
        let links = parse_html(pageHtml, "a[href]");
        let rows = [];
        for link in links {
            let name = link.text;
            name.trim();
            let url = extract_attribute(link, "href");
            if name.len() > 0 && url.len() > 0 { rows.push(#{"name": name, "url": url}); }
        }
        rows
        "#;
        assert_eq!(unknown_var_references(draft, &scope), vec!["pageHtml"]);
    }

    #[test]
    fn in_scope_names_locals_and_primitives_are_not_flagged() {
        let scope = vec!["page_source".to_string(), "items".to_string()];
        let draft = r#"
        // pageHtml appears only in this comment
        let title = "pageHtml as a literal is fine";
        let rows = [];
        for item in items {
            let link = parse_html(page_source, "a[href]")[item];
            rows.push(#{"t": link.text, "u": extract_attribute(link, "href")});
        }
        log("tag: pageHtml");
        if rows.len() > 0 { rows.push(#{"n": title}); }
        rows
        "#;
        assert!(
            unknown_var_references(draft, &scope).is_empty(),
            "flagged: {:?}",
            unknown_var_references(draft, &scope)
        );
    }

    #[test]
    fn file_and_document_primitives_are_not_reported_as_invented() {
        // Regression lock: these primitives are registered but were missing
        // from RESERVED_IDENTIFIERS, so a correct file-cleaning draft was
        // rejected as using "invented variables" and burned its repairs.
        let source = r#"
        let doc = read_document("data.pdf");
        let sheet = read_spreadsheet("data.xlsx");
        let json = read_json_file("data.json");
        write_json("out.json", json);
        write_markdown("out.md", doc.text);
        write_spreadsheet("out.xlsx", sheet.rows);
        update_cell("out.csv", 0, "name", "x");
        set_cell("out.csv", "name", "x", "url", "/a");
        append_row("out.csv", [1, 2]);
        create_dir("x");
        list_dir("x");
        delete_dir("x");
        rename_file("a", "b");
        copy_file("a", "b");
        move_file("a", "b");
        delete_file("a");
        file_size("a");
        path_exists("a");
        let links = content_links(page_source);
        link_inventory(page_source);
        links
        "#;
        let scope = vec!["page_source".to_string()];
        assert!(
            unknown_var_references(source, &scope).is_empty(),
            "flagged: {:?}",
            unknown_var_references(source, &scope)
        );
    }

    #[test]
    fn content_links_drops_the_menu_and_keeps_the_topics() {
        // Modelled on the real nairaland.com page shape observed live: a
        // category rail + header chrome first, then detail-shaped topic
        // urls (/id/slug). `a[href]` returns all of them.
        let html = r#"<html><body>
          <header class="site-header"><a href="/">Forum</a><a href="/login">Login</a><a href="/register">Register</a></header>
          <nav class="category-rail"><a href="/politics">Politics</a><a href="/jobs">Jobs</a><a href="/romance">Romance</a></nav>
          <main><div class="topics">
            <article><a href="https://nairaland.com/8767162/shirt-for-sale">Shirt For Sale</a></article>
            <article><a href="https://nairaland.com/8767122/need-a-laptop">Need A Laptop</a></article>
            <article><a href="https://nairaland.com/8767000/anyone-around">Anyone Around</a></article>
          </div></main>
          <footer><a href="/terms">Terms</a><a href="/privacy">Privacy</a></footer>
        </body></html>"#;
        let all = select_elements(html, "a[href]").expect("all links");
        assert_eq!(all.len(), 11, "a[href] really does return the whole menu");
        let content = content_links(html).expect("content links");
        let labels: Vec<String> = content
            .iter()
            .filter_map(|el| map_get(el, "text").and_then(dyn_str))
            .collect();
        assert_eq!(labels.len(), 3, "only the three topics: {labels:?}");
        assert!(labels.contains(&"Shirt For Sale".to_string()), "{labels:?}");
        assert!(
            !labels.iter().any(|l| l == "Login" || l == "Politics"),
            "{labels:?}"
        );

        // Same answer through the script primitive, rows included.
        let out = run_script(
            r#"
            let rows = [];
            for link in content_links(page_source) {
                rows.push(#{"name": link.text, "url": extract_attribute(link, "href")});
            }
            rows
            "#,
            &BTreeMap::from([("page_source".to_string(), html.to_string())]),
            ctx(),
        )
        .expect("content_links script runs");
        assert!(out.contains("Shirt For Sale"), "{out}");
        assert!(out.contains("8767162"), "{out}");
        assert!(!out.contains("\"Login\""), "{out}");
        assert!(!out.contains("Politics"), "{out}");
    }

    #[test]
    fn content_links_falls_back_when_a_page_has_no_detail_urls() {
        // A plain listing page whose items are single-segment links must
        // still return its items — the fallback keeps this general.
        let html = r#"<main><a href="/alpha">Alpha</a><a href="/beta">Beta</a></main>"#;
        let content = content_links(html).expect("content links");
        assert_eq!(content.len(), 2, "fallback keeps the non-chrome links");
    }

    #[test]
    fn link_inventory_counts_content_chrome_and_sections() {
        let html = r#"<body>
          <nav><a href="/politics">Politics</a><a href="/jobs">Jobs</a></nav>
          <main><a href="/1/alpha">Alpha</a><a href="/2/beta">Beta</a><a href="/gamma">Gamma</a><a href="javascript:void(0);">Top</a></main>
        </body>"#;
        let inventory = link_inventory(html);
        assert!(inventory.contains("links: 6 total"), "{inventory}");
        assert!(
            inventory.contains("3 links inside the page's main content"),
            "{inventory}"
        );
        assert!(inventory.contains("2 links outside it"), "{inventory}");
        assert!(inventory.contains("1 non-navigational"), "{inventory}");
        assert!(inventory.contains("Alpha -> /1/alpha"), "{inventory}");
    }

    #[test]
    fn unscoped_link_sweeps_are_recognised_scope_is_not() {
        // The structural mistake, in every spelling a model uses.
        assert!(is_unscoped_link_sweep(
            "let links = parse_html(page_source, \"a[href]\");\nlinks"
        ));
        assert!(is_unscoped_link_sweep(
            "let links = parse_html(page_source, \"a\"); links"
        ));
        assert!(is_unscoped_link_sweep(
            "let l = parse_html(page, \"a[href]\"); l.len()"
        ));
        // Deliberate, scoped, or furniture-aware selections are fine.
        assert!(!is_unscoped_link_sweep(
            "let links = content_links(page_source); links"
        ));
        assert!(!is_unscoped_link_sweep(
            "let links = parse_html(page_source, \"main a[href]\"); links"
        ));
        assert!(!is_unscoped_link_sweep(
            "let rows = parse_html(page_source, \"article .post-title\"); rows"
        ));
        assert!(!is_unscoped_link_sweep(
            "let links = parse_html(page_source, \"\"); links"
        ));
        assert!(!is_unscoped_link_sweep(
            "let t = extract_text(page, \"title\"); t"
        ));
    }

    #[test]
    fn a_menu_dump_is_rejected_but_real_results_never_are() {
        // A nav-heavy page: most links are furniture, so a full sweep cannot be
        // the answer to "give me the items".
        let nav_heavy = r#"<html><body>
      <header><a href="/">Home</a><a href="/login">Login</a><a href="/register">Register</a><a href="/help">Help</a></header>
      <nav class="menu"><a href="/a">A</a><a href="/b">B</a><a href="/c">C</a><a href="/d">D</a><a href="/e">E</a><a href="/f">F</a></nav>
      <main><article><a href="/1/alpha">Alpha</a></article><article><a href="/2/beta">Beta</a></article></main>
      <footer><a href="/terms">Terms</a><a href="/privacy">Privacy</a><a href="/contact">Contact</a></footer>
    </body></html>"#;
        let scope: BTreeMap<String, String> = [("page_source".to_string(), nav_heavy.to_string())]
            .into_iter()
            .collect();

        // The live failure: the whole page swept.
        let reason = link_result_problem(
            "let links = parse_html(page_source, \"a[href]\");\nlinks",
            "give me all topics",
            &scope,
        )
        .expect("a full sweep on a nav-heavy page is rejected");
        assert!(reason.contains("EVERY link"), "{reason}");
        assert!(reason.contains("content_links"), "{reason}");
        assert!(reason.contains("scope"), "{reason}");

        // Asking for every link is a legitimate reason to sweep.
        assert!(link_result_problem(
            "let links = parse_html(page_source, \"a[href]\");\nlinks",
            "list every link on the page",
            &scope
        )
        .is_none());
        // A scoped selector is always accepted.
        assert!(link_result_problem(
            "let links = parse_html(page_source, \"main a[href]\");\nlinks",
            "give me all topics",
            &scope
        )
        .is_none());
        assert!(link_result_problem(
            "let links = content_links(page_source);\nlinks",
            "give me all topics",
            &scope
        )
        .is_none());
    }

    #[test]
    fn single_segment_content_pages_are_never_rejected() {
        // Items that live at one-segment urls ("shop.com/12345"): a full
        // sweep is the only way to get them, and the furniture count alone
        // must not condemn the result.
        let shop = r#"<html><body>
      <nav><a href="/cart">Cart</a><a href="/account">Account</a><a href="/sell">Sell</a><a href="/help">Help</a><a href="/about">About</a></nav>
      <main><a href="/12345">Widget</a><a href="/12346">Gadget</a><a href="/12347">Doohickey</a><a href="/12348">Thing</a><a href="/12349">Gizmo</a></main>
    </body></html>"#;
        let scope: BTreeMap<String, String> = [("page_source".to_string(), shop.to_string())]
            .into_iter()
            .collect();
        let counts = link_counts(shop);
        assert!(counts.chrome >= 5, "{counts:?}");
        // Detail-shaped counting alone finds nothing here — which is exactly
        // why the verdict uses the <main> landmark instead.
        assert_eq!(counts.content, 0, "{counts:?}");
        // Half the page is content, so a full sweep is a legitimate answer.
        let reason = link_result_problem(
            "let links = parse_html(page_source, \"a[href]\");\nlinks",
            "give me all products",
            &scope,
        );
        assert!(
            reason.is_none(),
            "single-segment item pages must pass: {reason:?}"
        );
    }

    #[test]
    fn unnamed_navigation_rails_are_caught_by_the_main_landmark() {
        // The exact real-world failure shape: the rail carries no nav tag and
        // no telling class name, so only the <main> landmark separates the
        // page's items from its furniture.
        let mut page = String::from("<html><body><div><ul>");
        for (index, label) in [
            "Politics",
            "Crime",
            "Jobs",
            "Career",
            "Business",
            "Investment",
        ]
        .iter()
        .enumerate()
        {
            page.push_str(&format!("<li><a href=\"/s/{index}\">{label}</a></li>"));
        }
        page.push_str("</ul></div><main><ul>");
        for index in 0..6 {
            page.push_str(&format!(
                "<li><a href=\"/{}/thread-{index}\">Thread {index}</a></li>",
                8700000 + index
            ));
        }
        page.push_str("</ul></main></body></html>");
        let counts = link_counts(&page);
        assert_eq!(counts.in_main, 6, "{counts:?}");
        assert_eq!(counts.outside_main, 6, "{counts:?}");
        // A 50/50 page is not furniture-heavy: never block a real answer.
        assert!(!page_is_furniture_heavy(&counts), "{counts:?}");

        // Now the realistic ratio: a long rail, a short list of items.
        let mut skewed = String::from("<html><body><div><ul>");
        for index in 0..30 {
            skewed.push_str(&format!(
                "<li><a href=\"/s/{index}\">Section {index}</a></li>"
            ));
        }
        skewed.push_str("</ul></div><main><ul>");
        for index in 0..8 {
            skewed.push_str(&format!(
                "<li><a href=\"/{}/thread-{index}\">Thread {index}</a></li>",
                8700000 + index
            ));
        }
        skewed.push_str("</ul></main></body></html>");
        let counts = link_counts(&skewed);
        assert!(page_is_furniture_heavy(&counts), "{counts:?}");
        let scope: BTreeMap<String, String> =
            [("page_source".to_string(), skewed)].into_iter().collect();
        assert!(link_result_problem(
            "let links = parse_html(page_source, \"a[href]\");\nlinks",
            "give me all topics",
            &scope
        )
        .is_some());
        assert!(link_result_problem(
            "let links = parse_html(page_source, \"main a[href]\");\nlinks",
            "give me all topics",
            &scope
        )
        .is_none());
    }

    #[test]
    fn variable_catalog_shows_real_shape_not_a_truncated_head() {
        // The model must see evidence a selector can be chosen from — the
        // 120-char preview is what produced "the page source is truncated".
        let mut scope = BTreeMap::new();
        scope.insert("page_source".to_string(), forum_fixture().to_string());
        let catalog = build_var_catalog(&scope);
        assert!(catalog.contains("page_source:"), "{catalog}");
        assert!(catalog.contains("HTML page source"), "{catalog}");
        assert!(catalog.contains("tag counts: <a="), "{catalog}");
        assert!(catalog.contains("sample hrefs: /t/1"), "{catalog}");
        assert!(catalog.contains("sample link texts:"), "{catalog}");
        // Link labels are plain text: no nested markup, entities resolved.
        assert!(
            !catalog.contains("<b>") && !catalog.contains("&amp;"),
            "link labels must be plain text: {catalog}"
        );
        assert!(catalog.contains("First & Best"), "{catalog}");
        assert!(
            !catalog.contains("is truncated"),
            "catalog must not read as truncated: {catalog}"
        );
    }

    #[test]
    fn variable_catalog_labels_json_csv_text_and_empty() {
        let mut scope = BTreeMap::new();
        scope.insert(
            "payload".to_string(),
            r#"{"name":"a","url":"b"}"#.to_string(),
        );
        scope.insert("rows".to_string(), "a,b\n1,2\n".to_string());
        scope.insert("note".to_string(), "just words here".to_string());
        scope.insert("blank".to_string(), "   ".to_string());
        let catalog = build_var_catalog(&scope);
        assert!(catalog.contains("payload: JSON"), "{catalog}");
        assert!(catalog.contains("keys: name, url"), "{catalog}");
        assert!(catalog.contains("rows (CSV-like text)"), "{catalog}");
        assert!(catalog.contains("columns: a, b"), "{catalog}");
        assert!(catalog.contains("note: text"), "{catalog}");
        assert!(catalog.contains("blank: EMPTY"), "{catalog}");
        assert!(build_var_catalog(&BTreeMap::new()) == "(none)");
    }

    #[test]
    fn naming_contract_names_the_only_real_variables() {
        let contract = var_names_contract(&["page_source".to_string()]);
        assert!(contract.contains("page_source"), "{contract}");
        assert!(contract.contains("never write pageHtml"), "{contract}");
        assert!(var_names_contract(&[]).is_empty());
    }

    #[test]
    fn generation_guide_never_teaches_a_bogus_variable_name() {
        // Regression lock: the guide poisoned every draft with `pageHtml`,
        // which does not exist in the user's scope.
        assert!(
            !SCRIPT_GENERATION_GUIDE.contains("pageHtml"),
            "guide must not teach a variable name that may not exist"
        );
        assert!(SCRIPT_GENERATION_GUIDE.contains("THE REQUEST WINS"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("SELECTORS"));
    }

    #[test]
    fn contains_pseudo_selects_by_text_like_beautifulsoup() {
        // BS4 `soup.select("a:contains('Topic')")` — scraper has no such
        // pseudo, so Keres implements it instead of failing the script.
        let html = forum_fixture();
        let (base, needle) = split_contains("a:contains(\"Topic\")");
        assert_eq!(base, "a");
        assert_eq!(needle.as_deref(), Some("Topic"));
        let hits = select_with_contains(html, "a:contains('topic')").expect("contains select");
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|el| {
            map_get(el, "text")
                .and_then(dyn_str)
                .unwrap_or_default()
                .to_lowercase()
                .contains("topic")
        }));
        // Bare :contains selects everything, matching the text.
        let all = select_with_contains(html, ":contains(\"Second\")").expect("bare contains");
        assert!(!all.is_empty(), "bare :contains must still select");
        // Plain selectors keep working untouched.
        assert_eq!(split_contains("a[href]").1, None);
    }

    #[test]
    fn scoped_selection_and_text_helpers_match_beautifulsoup() {
        // el.select(...) + get_text + class_= on a nested element.
        let html = r#"<div id="wrap" class="row wide"><p class="lead  big"> Hello   <b>World</b> &amp; more </p><span class="tag">x</span></div>"#;
        let scoped = run_script(
            r#"
            let wrap = parse_html(page_source, "[id=wrap]")[0];
            let ps = find_within(wrap, "p");
            let text = element_text(ps[0]);
            let classes = element_classes(ps[0]);
            let has = element_has_class(ps[0], "big");
            let tag = element_tag(ps[0]);
            #{"text": text, "n": classes.len(), "has": has, "tag": tag}
            "#,
            &BTreeMap::from([("page_source".to_string(), html.to_string())]),
            ctx(),
        )
        .expect("scoped selection runs");
        assert!(scoped.contains("Hello World & more"), "{scoped}");
        assert!(scoped.contains("\"has\":true"), "{scoped}");
        assert!(scoped.contains("\"n\":2"), "{scoped}");
        assert!(scoped.contains("\"tag\":\"p\""), "{scoped}");
    }

    #[test]
    fn find_containing_filters_matches_by_text() {
        let html = forum_fixture();
        let out = run_script(
            r#"parse_html(find_within(page_source, "div")[0].html, "a").len()"#,
            &BTreeMap::from([("page_source".to_string(), html.to_string())]),
            ctx(),
        );
        // sanity: scoped select works even when the inner shape is odd
        assert!(out.is_ok(), "{out:?}");
        let hits = select_with_contains(html, "a:contains(\"Third\")").expect("text filter");
        assert_eq!(hits.len(), 1, "{hits:?}");
    }

    #[test]
    fn real_page_hygiene_primitives() {
        let html = r#"<html><head><title>T</title><style>.a{color:red}</style><script>var x = 1;</script></head><body><noscript>enable js</noscript><div>Body   text
          here</div><a href="/t/1?a=1&amp;b=2">Tom &amp; Jerry</a></body></html>"#;
        // clean_html drops the noise BS4's decompose() removes.
        let cleaned = clean_html(html);
        assert!(!cleaned.contains("var x = 1"), "{cleaned}");
        assert!(!cleaned.contains("color:red"), "{cleaned}");
        assert!(!cleaned.contains("enable js"), "{cleaned}");
        assert!(cleaned.contains("Body"), "{cleaned}");
        // normalize_text collapses the way BS4 get_text(strip=True) does.
        assert_eq!(normalize_text("  a\n b\t c  "), "a b c");
        // unescape_html fixes entities from regex/CSV strings.
        assert_eq!(
            unescape_html("Tom &amp; Jerry &#39;99&#39;"),
            "Tom & Jerry '99'"
        );
        assert!(unescape_html("plain").contains("plain"));
    }

    #[test]
    fn relative_urls_resolve_like_urllib_urljoin() {
        let base = "https://nairaland.com/forum/3";
        assert_eq!(
            join_url(base, "/topic/12"),
            "https://nairaland.com/topic/12"
        );
        assert_eq!(
            join_url(base, "topic/12"),
            "https://nairaland.com/forum/topic/12"
        );
        assert_eq!(
            join_url(base, "../topic/12"),
            "https://nairaland.com/topic/12"
        );
        assert_eq!(join_url(base, "./next"), "https://nairaland.com/forum/next");
        assert_eq!(join_url(base, "https://x.test/a"), "https://x.test/a");
        assert_eq!(join_url(base, "//cdn.test/a"), "https://cdn.test/a");
        assert_eq!(join_url(base, "mailto:a@b.test"), "mailto:a@b.test");
        assert_eq!(join_url(base, "#top"), "#top");
        assert_eq!(join_url(base, "  "), "");
        // Origin-only base still resolves absolute paths.
        assert_eq!(
            join_url("https://nairaland.com", "/x"),
            "https://nairaland.com/x"
        );
    }

    #[test]
    fn dedupe_keeps_order_and_removes_repeats() {
        let out = run_script(
            r#"dedupe(["a", "b", "a", "c", "b"])"#,
            &BTreeMap::new(),
            ctx(),
        )
        .expect("dedupe runs");
        assert_eq!(out, r#"["a","b","c"]"#);
    }

    #[test]
    fn selector_errors_name_the_position_for_repair() {
        let err = select_with_contains(forum_fixture(), "a::text").expect_err("pseudo fails");
        assert!(err.contains("does not parse"), "{err}");
        assert!(err.contains("find_containing"), "{err}");
        assert!(err.contains("standard CSS"), "{err}");
    }

    #[test]
    fn empty_selector_reads_the_whole_document() {
        // extract_text(html, "") must return document text, not a
        // selector-parse error — the observed "empty argument" failure.
        let out = run_script(
            r#"extract_text(page_source, "")"#,
            &BTreeMap::from([("page_source".to_string(), forum_fixture().to_string())]),
            ctx(),
        )
        .expect("empty selector reads the document");
        assert!(out.contains("First"), "{out}");
        let elements =
            select_elements(forum_fixture(), "  ").expect("blank selector is a document handle");
        assert_eq!(elements.len(), 1);
        assert_eq!(
            map_get(&elements[0], "tag").and_then(dyn_str).as_deref(),
            Some("document")
        );
    }

    #[test]
    fn element_maps_carry_tag_text_and_attrs() {
        let elements = select_elements(forum_fixture(), "a").expect("links parse");
        assert!(elements.len() >= 4, "all anchors incl. the href-less one");
        let first = &elements[0];
        assert_eq!(
            map_get(first, "tag").and_then(dyn_str).as_deref(),
            Some("a")
        );
        let text = map_get(first, "text").and_then(dyn_str).unwrap_or_default();
        assert!(text.contains("First & Best"), "{text}");
        // Mixed-case HREF resolves case-insensitively.
        assert_eq!(element_attr(&elements[0], "HREF"), "/t/1");
        // Missing attribute is "" (never an error) — safe field reads.
        assert_eq!(element_attr(&elements[0], "title"), "");
    }

    #[test]
    fn empty_results_sniff() {
        assert!(is_empty_result(""));
        assert!(is_empty_result("   "));
        assert!(is_empty_result("[]"));
        assert!(is_empty_result("{}"));
        assert!(!is_empty_result("[1]"));
        assert!(is_empty_result("null"));
        assert!(!is_empty_result("done"));
    }

    #[test]
    fn text_cleaning_primitives_are_non_mutating_and_composable() {
        let out = run(r#"
            let parts = text_split(" a, b ,c ", ",");
            let clean = [];
            for part in parts { clean.push(text_trim(part)); }
            let joined = text_join(clean, "|");
            stringify_json(#{
                "joined": joined,
                "slug": slugify("Hello, World!"),
                "title": slug_to_title("shirt-for-sale.html"),
                "upper": text_upper("abc"),
                "replaced": text_replace("a-b-c", "-", " "),
                "blank": text_is_blank("   "),
                "tags": strip_html_tags("<p>Hello <b>World</b></p>")
            })
            "#)
        .unwrap();
        assert!(out.contains(r#""joined":"a|b|c""#), "{out}");
        assert!(out.contains(r#""slug":"hello-world""#), "{out}");
        assert!(out.contains(r#""title":"Shirt For Sale""#), "{out}");
        assert!(out.contains(r#""upper":"ABC""#), "{out}");
        assert!(out.contains(r#""replaced":"a b c""#), "{out}");
        assert!(out.contains(r#""blank":true"#), "{out}");
        assert!(out.contains(r#""tags":"Hello World""#), "{out}");
    }

    #[test]
    fn advanced_regex_enumerates_matches_and_captures() {
        let out = run(r#"
            let ids = regex_extract_all("id=1 id=22 id=333", "id=(\\d+)");
            let caps = regex_captures("/news/1234/shirt", "/([a-z]+)/(\\d+)/([a-z-]+)");
            let all = regex_captures_all("a=1 b=2", "([a-z])=(\\d)");
            stringify_json(#{
                "ids": ids,
                "count": regex_count("id=1 id=22", "id=\\d+"),
                "split": regex_split("a1b22c", "\\d+"),
                "group2": caps["2"],
                "all": all.len(),
                "replaced": regex_replace_first("one one one", "one", "two"),
                "escaped": regex_escape("a.b*c")
            })
            "#)
        .unwrap();
        assert!(out.contains(r#""ids":["1","22","333"]"#), "{out}");
        assert!(out.contains(r#""count":2"#), "{out}");
        assert!(out.contains(r#""split":["a","b","c"]"#), "{out}");
        assert!(out.contains(r#""group2":"1234""#), "{out}");
        assert!(out.contains(r#""all":2"#), "{out}");
        assert!(out.contains(r#""replaced":"two one one""#), "{out}");
        assert!(out.contains(r#""escaped":"a\\.b\\*c""#), "{out}");
    }

    #[test]
    fn url_decomposition_names_the_detail_shape() {
        let out = run(r#"
            stringify_json(#{
                "shape": url_shape("https://nairaland.com/8767162/shirt-for-sale?utm=x"),
                "login": url_shape("/login"),
                "home": url_shape("/"),
                "segs": url_segments("/news/1234/shirt"),
                "host": url_host("https://example.com/a/b"),
                "base": url_basename("https://example.com/news/1234/shirt.html"),
                "query": url_query("https://x.test/p?a=1&b=hello+world"),
                "urls": extract_urls("see https://a.test/x, and http://b.test/y."),
                "no_urls": strip_urls("go to https://a.test/x now")
            })
            "#)
        .unwrap();
        assert!(out.contains(r#""shape":"/:id/shirt-for-sale""#), "{out}");
        assert!(out.contains(r#""login":"/login""#), "{out}");
        assert!(out.contains(r#""home":"/""#), "{out}");
        assert!(out.contains(r#""segs":["news","1234","shirt"]"#), "{out}");
        assert!(out.contains(r#""host":"example.com""#), "{out}");
        assert!(out.contains(r#""base":"shirt.html""#), "{out}");
        assert!(out.contains(r#""a":"1""#), "{out}");
        assert!(out.contains(r#""b":"hello world""#), "{out}");
        assert!(out.contains("https://a.test/x"), "{out}");
        assert!(out.contains("http://b.test/y"), "{out}");
        assert!(out.contains(r#""no_urls":"go to now""#), "{out}");
    }

    #[test]
    fn row_cleaning_filters_dedupes_and_selects_columns() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        run_script(
            r#"write_csv("links.csv", [["name","url"],["Login","/login"],["Shirt","/8767/shirt"],["Shirt","/8768/shirt"],["Politics","/politics"]]);"#,
            &BTreeMap::new(),
            ctx.clone(),
        )
        .unwrap();
        let out = run_script(
            r#"
            let rows = parse_csv("links.csv");
            let deep = filter_rows(rows, "url", "^/[0-9]+/");
            let unique = dedupe_rows(deep, "name");
            stringify_json(#{
                "deep": pluck_column(deep, "url"),
                "names": pluck_column(unique, "name"),
                "counts": count_by(rows, "name"),
                "selected": select_columns(unique, ["name"]),
                "flat": flatten([["a"],["b","c"]])
            })
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert!(
            out.contains(r#""deep":["/8767/shirt","/8768/shirt"]"#),
            "{out}"
        );
        assert!(out.contains(r#""names":["Shirt"]"#), "{out}");
        assert!(out.contains(r#""Shirt":2"#), "{out}");
        assert!(out.contains(r#""selected":[{"name":"Shirt"}]"#), "{out}");
        assert!(out.contains(r#""flat":["a","b","c"]"#), "{out}");
    }

    #[test]
    fn saved_file_catalog_measures_the_real_columns_and_url_shapes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("todays_topics.csv"),
            "name,url\nHome,/\nLogin,/login\nShirt For Sale,https://nairaland.com/8767162/shirt-for-sale\nPolitics,/politics\n",
        )
        .unwrap();
        // A named file is explicit intent: analyse it.
        let catalog = build_saved_file_catalog(
            dir.path(),
            "read todays_topics.csv and keep only topics",
            false,
        );
        let text = &catalog.text;
        assert_eq!(catalog.measured_files, 1);
        assert!(text.contains("todays_topics.csv"), "{text}");
        assert!(text.contains("columns: name, url"), "{text}");
        assert!(text.contains("url-like"), "{text}");
        assert!(text.contains("path shapes:"), "{text}");
        assert!(text.contains("/:id/shirt-for-sale x1"), "{text}");
        assert!(text.contains("/login"), "{text}");
        assert!(text.contains("Shirt For Sale"), "{text}");
        // A page task with live data must not ship unrelated private documents
        // to the model — not even their names.
        let private = build_saved_file_catalog(dir.path(), "clean the data", false);
        assert_eq!(private.measured_files, 0);
        assert!(
            !private.text.contains("todays_topics.csv"),
            "{}",
            private.text
        );
        assert!(!private.text.contains("DATA ANALYSIS"), "{}", private.text);
        assert!(private.text.contains("not relevant"), "{}", private.text);
        // With no live scope data, an explicitly file-ish request may sample
        // an unnamed file ("the csv from the last step").
        let sampled = build_saved_file_catalog(dir.path(), "clean the csv", true);
        assert_eq!(sampled.measured_files, 1);
        assert!(sampled.text.contains("DATA ANALYSIS"), "{}", sampled.text);
        // Generic "data" language alone never samples content.
        let vague = build_saved_file_catalog(dir.path(), "clean the data", true);
        assert_eq!(vague.measured_files, 0);
        assert!(vague.text.contains("todays_topics.csv"), "{}", vague.text);
        assert!(!vague.text.contains("DATA ANALYSIS"), "{}", vague.text);
        // A named-but-missing file lists the workspace instead of silently
        // sampling some unrelated "latest" file.
        let missing = build_saved_file_catalog(dir.path(), "clean missing.csv", true);
        assert_eq!(missing.measured_files, 0);
        assert!(
            missing.text.contains("todays_topics.csv"),
            "{}",
            missing.text
        );
        assert!(!missing.text.contains("DATA ANALYSIS"), "{}", missing.text);
        // No file to analyze is stated honestly, never invented.
        let empty = tempfile::tempdir().unwrap();
        let catalog = build_saved_file_catalog(empty.path(), "clean sales.csv", true);
        assert_eq!(catalog.measured_files, 0);
        assert!(catalog.text.contains("empty"), "{}", catalog.text);
    }

    #[test]
    fn guide_file_cleaning_example_actually_runs_and_keeps_topics() {
        // The guide's canonical "clean an existing links file" example is a
        // contract: if it does not run, every generated cleaning script is
        // poisoned. Lock it byte-for-byte against a real file.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("todays_topics.csv"),
            "Topic,Link\nHome,/\nLogin,/login\nShirt,https://site.test/8767/shirt\nShirt,https://site.test/8768/shirt\nPolitics,/politics\nNews,https://site.test/news/1234/front-page\nHop,https://site.test/hopto/home/9\nAnother story,https://site.test/9001/another-story\n",
        )
        .unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let script = r#"
            let rows = parse_csv("todays_topics.csv");
            let seen = [];
            let topics = [];
            let csv = [["topic", "url"]];
            for row in rows {
                let label = text_trim(row["Topic"]);
                let link = text_trim(row["Link"]);
                let shape = url_shape(link);
                let item = shape.starts_with("/:id/") || shape == "/:id";
                let furniture = regex_match(link, "(?i)/(login|register|privacy|terms|about|contact)(/|$)");
                if item && !furniture {
                    let key = text_lower(label);
                    if label.len() > 0 && !seen.contains(key) {
                        seen.push(key);
                        topics.push(#{"topic": label, "url": link});
                        csv.push([label, link]);
                    }
                }
            }
            write_csv("todays_topics_clean.csv", csv);
            topics
            "#;
        // The static gate the generator runs must not call a primitive or a
        // local an "invented variable" either.
        assert!(
            unknown_var_references(script, &[]).is_empty(),
            "flagged: {:?}",
            unknown_var_references(script, &[])
        );
        let out = run_script(script, &BTreeMap::new(), ctx).expect("guide cleaning example runs");
        assert!(out.contains("Shirt"), "{out}");
        assert!(out.contains("Another story"), "{out}");
        assert!(!out.contains("\"topic\":\"Home\""), "{out}");
        assert!(!out.contains("\"topic\":\"Login\""), "{out}");
        assert!(!out.contains("Politics"), "{out}");
        // Pagination and hopto rails have multiple segments but are not items.
        assert!(!out.contains("\"topic\":\"News\""), "{out}");
        assert!(!out.contains("\"topic\":\"Hop\""), "{out}");
        // The duplicate Shirt row is collapsed by the seen-key list.
        assert_eq!(out.matches("\"Shirt\"").count(), 1, "{out}");
        let written = std::fs::read_to_string(dir.path().join("todays_topics_clean.csv"))
            .expect("cleaned csv written");
        assert!(written.starts_with("topic,url"), "{written}");
        assert_eq!(written.lines().count(), 3, "{written}");
    }

    #[test]
    fn csv_variable_summary_includes_path_shapes() {
        let summary = summarize_var(
            "links",
            "name,url\nShirt,https://site.test/1/shirt\nHat,https://site.test/2/hat\n",
        );
        assert!(summary.contains("CSV-like text"), "{summary}");
        assert!(summary.contains("data rows"), "{summary}");
        assert!(summary.contains("path shapes:"), "{summary}");
        assert!(summary.contains("/:id/shirt"), "{summary}");
    }
}
