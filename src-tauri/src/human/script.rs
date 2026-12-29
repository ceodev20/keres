//! AI-authored Rhai recipes over fixed Rust primitives (Script steps).
//!
//! The contract, from the architecture decision: **Rust is the kitchen,
//! Rhai is the recipe.** The engine below exposes exactly the registered
//! primitives — file ops inside one sandboxed directory, data parsing,
//! CSV, regex, randomness, capped HTTP, time, Keres handoffs, and a narrow
//! connected-browser bridge — and nothing else. Scripts inherit their
//! recording's authority (like Transform and Loop steps, they never prompt);
//! safety comes from the primitive boundaries, the operations budget, and the
//! authoring gate that only stores a script after executing it byte-equal
//! against live inputs. Replay therefore costs zero model calls: execution,
//! not judgment.
//!
//! Page fetching is HTTP-first (`http_get` + parser). The browser is a
//! transport sniffer for protected pages: `browser_refresh_sniff` captures the
//! real request's cookies/headers in Rust, `http_get_sniffed` replays them
//! through the HTTP client, and `browser_fetch` is the final fallback.
//!
//! Deliberately NOT exposed: filesystem outside the script root (every
//! path goes through the workspace sandbox resolver), raw sockets,
//! processes, module imports, `eval` (all disabled at engine build), or
//! cookie/header VALUES (`browser_cookies`/`browser_refresh_sniff` are
//! metadata-only; `http_get_sniffed` and `browser_fetch` consume the browser
//! context without returning secrets).
//!
//! Recipe idiom the AI guidance must teach: Rhai string calls MUTATE in
//! place and return unit (`s.trim()`, `s.replace(a, b)`, `s.make_upper()`
//! change `s`; there is no string `to_upper()`). Recipes copy-then-mutate:
//! `let clean = raw; clean.replace("$", ""); clean.trim();`.

use std::collections::{BTreeMap, HashMap, HashSet};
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
///
/// v5 (Oct-31): numeric parsing (`to_number`, `to_float(string)`,
/// `to_int(string)`, `parse_number`, `number_or`, `is_number`, `ceil`,
/// `round_to`), numeric ranking (`sort_rows_numeric`, `first_rows`), common
/// string aliases (`to_upper`, `to_lower`), and PDF report output
/// (`write_pdf`). Additive only: v1–v4 scripts keep their exact meaning.
///
/// v6 (Nov-01): generic listing extraction — `extract_items(html[, selector])`
/// detects the strongest repeated card/row container and reads its own title,
/// URL, description, price, rating, review count, seller and image. Additive:
/// v1–v5 scripts keep their exact meaning.
///
/// v7 (Nov-04): image artifacts and response capture — image_* primitives,
/// http_request, XSSI-tolerant parse_json. Additive: v1–v6 keep their meaning.
///
/// v8 (Nov-05): connected-browser inspection — `browser_visit`,
/// `browser_reload`, `browser_page_source`, `browser_inspect`,
/// `browser_network`, `browser_network_body`, `browser_cookies` (metadata
/// only), and `browser_fetch` (page-context fetch that uses the browser's
/// cookies without exposing their values). `page_source`/`page_html` are
/// filled from the live page automatically when a Script step references
/// them, so a plain "visit this site" recipe no longer needs a hand-built
/// extract step. Additive: v1–v7 keep their meaning.
///
/// v9 (Nov-05): HTTP-first transport sniffing — `browser_sniff`,
/// `browser_refresh_sniff`, `http_get_sniffed`, `is_challenge_page`, and
/// `looks_like_html`. Scripts fetch pages with `http_get` first; when that
/// returns a challenge/wrong page they refresh a real browser request and
/// replay its cookies/headers through the HTTP client. Sniffed values stay in
/// Rust and are never returned to the script. Additive: v1–v8 keep their
/// meaning.
///
/// v10 (Nov-26): live browser interaction primitives - wait/click/fill/type/
/// press/select/hover/scroll/read/back/forward. Authoring may run them live;
/// replay runs them without model calls. Additive: v1-v9 keep their meaning.
/// v11 (Dec-26): fresh account-credential primitives. Unlike random_*,
/// these use OS entropy per call so a registration loop gets new values.
/// v12 (Dec-26): sandboxed media primitives - `tts_generate` (online Edge
/// TTS + karaoke ASS) and `render_timeline` (private FFmpeg render with
/// transitions, captions and ducked music). Additive: v1-v11 keep meaning.
pub const SCRIPT_PRIMITIVES_VERSION: u32 = 12;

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
/// Rhai string ceiling. Whole-page HTML arrives as one input string (a Jumia
/// category page is ~2.1 MB), so this must exceed the HTML parser cap; the
/// operations budget still bounds runaway allocation.
pub const SCRIPT_MAX_STRING_SIZE: usize = 32 * 1024 * 1024;
pub const SCRIPT_MAX_ARRAY_SIZE: usize = 5_000;
pub const SCRIPT_MAX_MAP_SIZE: usize = 5_000;
pub const SCRIPT_MAX_VARIABLES: usize = 256;
/// Per-execution HTTP call ceiling (abuse control for replay loops).
pub const SCRIPT_MAX_HTTP_CALLS: u32 = 64;
pub const SCRIPT_HTTP_TIMEOUT_SECS: u64 = 15;
pub const SCRIPT_MAX_HTTP_BYTES: usize = 1024 * 1024;
/// CSV bounds mirror the workspace table caps.
pub const SCRIPT_MAX_CSV_ROWS: usize = 2000;
pub const SCRIPT_MAX_CELL_CHARS: usize = 2000;
/// Regex guard: one pattern compiles per call, input capped, no backtrack
/// bombs survive the operations budget anyway.
pub const SCRIPT_MAX_REGEX_INPUT: usize = 200_000;
/// HTML input cap for parse primitives. Real listing pages routinely exceed
/// 1 MB (a Jumia category page is ~2.1 MB); 8 MB keeps whole-page scraping
/// possible without allowing unbounded parser memory.
pub const SCRIPT_MAX_HTML_BYTES: usize = 32 * 1024 * 1024;
/// Above this size, the browser DOM is sanitized before it becomes a Rhai
/// string. Real search/AI pages are mostly inline scripts, so the visible
/// article/link DOM is far smaller than the raw document.
pub const SCRIPT_PAGE_SANITIZE_AT: usize = 8 * 1024 * 1024;
/// Random string length cap.
pub const SCRIPT_MAX_RANDOM_LEN: usize = 256;
/// Output ceiling for AI script drafts. Big enough for a real recipe, small
/// enough that the generator fits on modest context windows.
pub const SCRIPT_GENERATION_MAX_OUTPUT_TOKENS: u32 = 4_000;
/// Never shrink a draft below this; a shorter ceiling truncates Rhai blocks
/// mid-statement and turns a token error into a parse error.
pub const SCRIPT_GENERATION_MIN_OUTPUT_TOKENS: u32 = 1_024;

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
    /// Optional runtime batch: run the same single-row recipe once for each
    /// row of a saved file. The body sees the mapped row variables.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<ScriptBatchSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptBatchSpec {
    pub file_path: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub row_var: String,
    #[serde(default)]
    pub column_map: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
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
    /// Verification/proof mode: file writes and external sends are suppressed
    /// so a bad draft cannot corrupt the workspace or send anything before its
    /// output passes the source-grounding gate.
    pub dry_run: bool,
    /// Authoring may perform real browser interactions while file writes and
    /// external sends stay dry. Replay always runs browser effects normally.
    pub browser_effects: bool,
    /// The connected recording page. Present for replay and for authoring
    /// when the recorder has a live page; absent in hermetic/custom callers.
    pub browser: Option<BrowserContext>,
    /// Media services (FFmpeg tools dir + TTS provider), injected by hosts
    /// that own storage. Absent in hermetic tests unless media is under test.
    pub media: Option<Arc<crate::media::MediaRuntime>>,
    http_used: AtomicU32,
    rng: Mutex<StdRng>,
    /// HTML bodies fetched during this execution. The authoring proof uses
    /// them to ground output rows even when the script never receives the
    /// page as a run variable (the HTTP-first path). Bounded, memory-only.
    documents: Mutex<Vec<CapturedDocument>>,
}

#[derive(Debug, Clone)]
pub(crate) struct CapturedDocument {
    #[allow(dead_code)]
    pub url: String,
    pub html: String,
}

impl ScriptCtx {
    pub fn new(files_root: PathBuf, seed: u64) -> Self {
        Self {
            files_root,
            seed,
            composio: None,
            dry_run: false,
            browser_effects: true,
            browser: None,
            media: None,
            http_used: AtomicU32::new(0),
            rng: Mutex::new(StdRng::seed_from_u64(seed)),
            documents: Mutex::new(Vec::new()),
        }
    }

    pub fn record_document(&self, url: &str, html: &str) {
        if !html.contains('<') || html.is_empty() {
            return;
        }
        let Ok(mut documents) = self.documents.lock() else {
            return;
        };
        if documents.len() >= 8 {
            documents.remove(0);
        }
        documents.push(CapturedDocument {
            url: url.to_string(),
            html: html.chars().take(SCRIPT_MAX_HTML_BYTES).collect(),
        });
    }

    pub fn captured_html(&self) -> Vec<String> {
        self.documents
            .lock()
            .map(|documents| {
                documents
                    .iter()
                    .map(|document| document.html.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn with_composio(mut self, sender: ExternalSender) -> Self {
        self.composio = Some(sender);
        self
    }

    pub fn with_dry_run(mut self) -> Self {
        self.dry_run = true;
        self.browser_effects = false;
        self
    }

    pub fn with_browser_effects(mut self) -> Self {
        self.browser_effects = true;
        self
    }

    pub fn with_browser(mut self, browser: BrowserContext) -> Self {
        self.browser = Some(browser);
        self
    }

    pub fn with_media(mut self, media: Arc<crate::media::MediaRuntime>) -> Self {
        self.media = Some(media);
        self
    }
}

/// A live page owned by the current recording. The bridge is deliberately
/// narrow: it is not a generic shell and it has no access to arbitrary
/// managers. Every operation still goes through AutomationManager, so the
/// session's owner, permissions, and engine capabilities are enforced.
#[derive(Clone)]
pub struct BrowserContext {
    automation: Arc<crate::automation::manager::AutomationManager>,
    session_id: String,
    page_id: String,
    /// Captured transport contexts keyed by normalized URL. Values include
    /// cookies and request headers, so this map never leaves Rust and its
    /// contents are never returned by a script primitive.
    sniffed: Arc<Mutex<HashMap<String, crate::automation::model::PageRequestContext>>>,
}

impl BrowserContext {
    pub fn new(
        automation: Arc<crate::automation::manager::AutomationManager>,
        session_id: impl Into<String>,
        page_id: impl Into<String>,
    ) -> Self {
        Self {
            automation,
            session_id: session_id.into(),
            page_id: page_id.into(),
            sniffed: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn run(
        &self,
        operation: crate::automation::model::AutomationOperation,
    ) -> Result<Value, String> {
        let result = self
            .automation
            .execute(crate::automation::model::AutomationRequest {
                session_id: self.session_id.clone(),
                action_id: None,
                operation,
            })
            .map_err(|error| error.message)?;
        if result.status != crate::automation::model::ActionStatus::Completed {
            return Err(result
                .error
                .map(|error| error.message)
                .unwrap_or_else(|| "browser operation did not complete".to_string()));
        }
        Ok(result.data.unwrap_or(Value::Null))
    }

    fn evaluate(&self, script: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Evaluate {
            page_id: self.page_id.clone(),
            script: script.to_string(),
        })
    }

    fn target(selector: &str) -> crate::automation::model::ElementTarget {
        crate::automation::model::ElementTarget::Locator {
            locator: crate::automation::model::Locator::Css {
                selector: selector.to_string(),
            },
        }
    }

    fn target_locator(
        locator: crate::automation::model::Locator,
    ) -> crate::automation::model::ElementTarget {
        crate::automation::model::ElementTarget::Locator { locator }
    }

    fn click_selector(&self, selector: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Click {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
            click_count: Some(1),
        })?;
        Ok(serde_json::json!({ "clicked": selector }))
    }

    fn click_text(&self, text: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Click {
            page_id: self.page_id.clone(),
            target: Self::target_locator(crate::automation::model::Locator::Text {
                text: text.to_string(),
                exact: false,
            }),
            click_count: Some(1),
        })?;
        Ok(serde_json::json!({ "clickedText": text }))
    }

    fn fill_selector(&self, selector: &str, value: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Fill {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
            value: value.to_string(),
        })?;
        Ok(serde_json::json!({ "filled": selector }))
    }

    fn type_selector(&self, selector: &str, text: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::TypeText {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
            text: text.to_string(),
        })?;
        Ok(serde_json::json!({ "typed": selector }))
    }

    fn press_key(&self, selector: &str, key: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Press {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
            key: key.to_string(),
        })?;
        Ok(serde_json::json!({ "pressed": key, "target": selector }))
    }

    fn select_option(&self, selector: &str, value: &str) -> Result<Value, String> {
        self.run(
            crate::automation::model::AutomationOperation::SelectOption {
                page_id: self.page_id.clone(),
                target: Self::target(selector),
                values: vec![value.to_string()],
            },
        )?;
        Ok(serde_json::json!({ "selected": value, "target": selector }))
    }

    fn hover_selector(&self, selector: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Hover {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
        })?;
        Ok(serde_json::json!({ "hovered": selector }))
    }

    fn scroll_by(&self, x: i64, y: i64) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Scroll {
            page_id: self.page_id.clone(),
            x,
            y,
        })?;
        Ok(serde_json::json!({ "scrolled": { "x": x, "y": y } }))
    }

    fn wait_for_selector(
        &self,
        selector: &str,
        timeout_ms: u64,
        visible: bool,
    ) -> Result<Value, String> {
        self.run(
            crate::automation::model::AutomationOperation::WaitForSelector {
                page_id: self.page_id.clone(),
                locator: crate::automation::model::Locator::Css {
                    selector: selector.to_string(),
                },
                state: if visible {
                    crate::automation::model::WaitForSelectorState::Visible
                } else {
                    crate::automation::model::WaitForSelectorState::Attached
                },
                timeout_ms: Some(timeout_ms.clamp(1, 300_000)),
            },
        )?;
        Ok(serde_json::json!({ "found": true, "selector": selector }))
    }

    fn wait_for_text(&self, text: &str, timeout_ms: u64) -> Result<Value, String> {
        let needle = serde_json::to_string(text).map_err(|error| error.to_string())?;
        let script = format!(
            "(() => {{ try {{ const body = document.body || document.documentElement; const text = body ? (body.innerText || body.textContent || '') : ''; return String(text).indexOf({needle}) !== -1; }} catch (_) {{ return false; }} }})()"
        );
        self.run(
            crate::automation::model::AutomationOperation::WaitForFunction {
                page_id: self.page_id.clone(),
                script,
                timeout_ms: Some(timeout_ms.clamp(1, 300_000)),
            },
        )?;
        Ok(serde_json::json!({ "found": true, "text": text }))
    }

    fn wait_for_url(&self, pattern: &str, timeout_ms: u64) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::WaitForUrl {
            page_id: self.page_id.clone(),
            pattern: crate::automation::model::UrlPattern::Contains {
                value: pattern.to_string(),
            },
            timeout_ms: Some(timeout_ms.clamp(1, 300_000)),
        })?;
        Ok(serde_json::json!({ "url": self.current_url()? }))
    }

    fn get_text(&self, selector: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::GetText {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
        })
    }

    fn get_attr(&self, selector: &str, name: &str) -> Result<Value, String> {
        self.run(
            crate::automation::model::AutomationOperation::GetAttribute {
                page_id: self.page_id.clone(),
                target: Self::target(selector),
                name: name.to_string(),
            },
        )
    }

    fn get_html(&self, selector: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::GetHtml {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
        })
    }

    fn is_visible(&self, selector: &str) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::IsVisible {
            page_id: self.page_id.clone(),
            target: Self::target(selector),
        })
    }

    fn back(&self) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Back {
            page_id: self.page_id.clone(),
        })?;
        self.wait_ready();
        Ok(serde_json::json!({ "url": self.current_url()? }))
    }

    fn forward(&self) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Forward {
            page_id: self.page_id.clone(),
        })?;
        self.wait_ready();
        Ok(serde_json::json!({ "url": self.current_url()? }))
    }
    pub(crate) fn current_url_for_authoring(&self) -> Result<String, String> {
        self.current_url()
    }

    fn current_url(&self) -> Result<String, String> {
        Ok(self
            .evaluate("location.href")?
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    fn title(&self) -> Result<String, String> {
        Ok(self
            .evaluate("document.title")?
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    fn query_selector(&self, selector: &str) -> Result<Value, String> {
        let selector_json = serde_json::to_string(selector).map_err(|error| error.to_string())?;
        let script = format!(
            r#"(function(){{try{{var s={selector_json};var el=document.querySelector(s);if(!el)return {{found:false,count:0,selector:s}};var r=el.getBoundingClientRect();return {{found:true,count:1,selector:s,tag:el.tagName.toLowerCase(),text:(el.innerText||el.textContent||'').slice(0,10000),html:(el.outerHTML||'').slice(0,20000),value:(el.value==null?'':String(el.value)),href:(el.getAttribute&&el.getAttribute('href'))||'',visible:!!(r.width||r.height)}};}}catch(e){{return {{found:false,error:String(e),selector:s}};}}}})()"#,
            selector_json = selector_json
        );
        self.evaluate(&script)
    }

    fn query_selector_all(&self, selector: &str) -> Result<Value, String> {
        let selector_json = serde_json::to_string(selector).map_err(|error| error.to_string())?;
        let script = format!(
            r#"(function(){{try{{var s={selector_json};var els=Array.prototype.slice.call(document.querySelectorAll(s),0,500);return els.map(function(el,i){{var r=el.getBoundingClientRect();return {{index:i,tag:el.tagName.toLowerCase(),text:(el.innerText||el.textContent||'').slice(0,10000),html:(el.outerHTML||'').slice(0,20000),value:(el.value==null?'':String(el.value)),href:(el.getAttribute&&el.getAttribute('href'))||'',visible:!!(r.width||r.height)}};}});}}catch(e){{return {{error:String(e),items:[]}};}}}})()"#,
            selector_json = selector_json
        );
        self.evaluate(&script)
    }

    fn wait_ready(&self) {
        let _ = self.run(
            crate::automation::model::AutomationOperation::WaitForLoadState {
                page_id: self.page_id.clone(),
                state: crate::automation::model::LoadState::Load,
                timeout_ms: Some(20_000),
            },
        );
    }

    fn visit(&self, url: &str) -> Result<Value, String> {
        self.visit_with_selector(url, None)
    }

    fn visit_with_selector(&self, url: &str, selector: Option<&str>) -> Result<Value, String> {
        let url = validate_browser_url(url)?;
        self.run(crate::automation::model::AutomationOperation::Navigate {
            page_id: self.page_id.clone(),
            url: url.clone(),
            wait_until: Some(crate::automation::model::NavigationWaitUntil::DomContentLoaded),
        })?;
        self.wait_ready();
        let html = self.page_source(selector)?;
        Ok(serde_json::json!({
            "url": self.current_url()?,
            "title": self.title()?,
            "html": html,
        }))
    }

    fn reload(&self) -> Result<Value, String> {
        self.run(crate::automation::model::AutomationOperation::Reload {
            page_id: self.page_id.clone(),
        })?;
        self.wait_ready();
        Ok(serde_json::json!({
            "url": self.current_url()?,
            "title": self.title()?,
        }))
    }

    /// Capture the browser's real document request context. When `refresh` is
    /// true the page is reloaded (or navigated to `url` if it differs), which
    /// is the only browser interaction this path performs: no click, type,
    /// snapshot, or DOM read. Only a safe summary is returned to Rhai.
    fn sniff(&self, url: Option<&str>, refresh: bool) -> Result<Value, String> {
        let mut target = match url.map(str::trim).filter(|value| !value.is_empty()) {
            Some(url) => validate_browser_url(url)?,
            None => self.current_url()?,
        };
        if refresh {
            let current = self.current_url()?;
            if sniff_url_key(&current) == sniff_url_key(&target) {
                self.run(crate::automation::model::AutomationOperation::Reload {
                    page_id: self.page_id.clone(),
                })?;
            } else {
                self.run(crate::automation::model::AutomationOperation::Navigate {
                    page_id: self.page_id.clone(),
                    url: target.clone(),
                    wait_until: Some(
                        crate::automation::model::NavigationWaitUntil::DomContentLoaded,
                    ),
                })?;
            }
            self.wait_ready();
            // Follow a redirect so cookies are read for the document that
            // actually loaded.
            let resolved = self.current_url()?;
            if !resolved.is_empty() {
                target = resolved;
            }
        }
        let data = self.run(
            crate::automation::model::AutomationOperation::InspectRequestContext {
                page_id: self.page_id.clone(),
                url: Some(target),
            },
        )?;
        let context: crate::automation::model::PageRequestContext = serde_json::from_value(data)
            .map_err(|error| format!("request context unreadable: {error}"))?;
        let keys = sniff_url_keys(&context.url);
        {
            let mut store = self
                .sniffed
                .lock()
                .map_err(|_| "request context store poisoned".to_string())?;
            for key in keys {
                if store.len() >= 64 && !store.contains_key(&key) {
                    if let Some(oldest) = store.keys().next().cloned() {
                        store.remove(&oldest);
                    }
                }
                store.insert(key, context.clone());
            }
            for key in sniff_origin_keys(&context.url) {
                store.insert(key, context.clone());
            }
        }
        Ok(sniff_summary(&context, refresh))
    }

    fn lookup_sniffed_origin(
        &self,
        url: &str,
    ) -> Result<Option<crate::automation::model::PageRequestContext>, String> {
        let store = self
            .sniffed
            .lock()
            .map_err(|_| "request context store poisoned".to_string())?;
        for key in sniff_origin_keys(url) {
            if let Some(context) = store.get(&key) {
                return Ok(Some(context.clone()));
            }
        }
        Ok(None)
    }

    /// Headers plus the URL that actually produced them. A captured async URL
    /// carries fresh dynamic query tokens (`srtst`, `vet`, `xsrf`, ...), so
    /// replaying the captured URL is what makes a DevTools-cURL equivalent
    /// work; the caller's older URL may already be stale.
    fn sniffed_request(&self, url: &str) -> Result<(Vec<(String, String)>, String), String> {
        if let Some(context) = self.lookup_sniffed(url)? {
            return Ok((sniffed_request_headers(&context), context.url.clone()));
        }
        // Bulk jobs reuse one origin transport (cookies + common headers)
        // without navigating to every detail URL. No cookie value is exposed.
        if let Some(context) = self.lookup_sniffed_origin(url)? {
            return Ok((sniffed_request_headers(&context), url.to_string()));
        }
        self.sniff(Some(url), true)?;
        let context = self.lookup_sniffed(url)?.ok_or_else(|| {
            format!("no sniffed request context for {url}; call browser_refresh_sniff(url) first")
        })?;
        Ok((sniffed_request_headers(&context), context.url.clone()))
    }

    fn lookup_sniffed(
        &self,
        url: &str,
    ) -> Result<Option<crate::automation::model::PageRequestContext>, String> {
        let store = self
            .sniffed
            .lock()
            .map_err(|_| "request context store poisoned".to_string())?;
        for key in sniff_url_keys(url) {
            if let Some(context) = store.get(&key) {
                return Ok(Some(context.clone()));
            }
        }
        Ok(None)
    }

    pub fn page_source(&self, selector: Option<&str>) -> Result<String, String> {
        let script = match selector.map(str::trim).filter(|s| !s.is_empty()) {
            Some(selector) => {
                let selector = serde_json::to_string(selector)
                    .map_err(|error| format!("unreadable selector: {error}"))?;
                format!(
                    "(() => {{ const el = document.querySelector({selector}); return el ? el.outerHTML : \"\"; }})()"
                )
            }
            None => "(() => document.documentElement.outerHTML || \"\")()".to_string(),
        };
        let value = self.evaluate(&script)?;
        let raw = value.as_str().unwrap_or_default().to_string();
        let html = if raw.len() > SCRIPT_PAGE_SANITIZE_AT {
            // Search/SPA documents can be 10+ MB, mostly inline scripts. The
            // scraping DOM is the visible tree; stripping executable metadata
            // keeps whole-document recipes working without unbounded memory.
            let clean = sanitize_dom_html(&raw);
            log::debug!(
                "keres script: sanitized browser DOM {} -> {} bytes",
                raw.len(),
                clean.len()
            );
            clean
        } else {
            raw
        };
        if html.len() > SCRIPT_MAX_HTML_BYTES {
            return Err(format!(
                "page source is {} bytes after sanitization (limit {}); pass a CSS selector to read one region",
                html.len(),
                SCRIPT_MAX_HTML_BYTES
            ));
        }
        Ok(html)
    }

    fn page_text(&self) -> Result<String, String> {
        let value = self.evaluate(
            "(() => (document.body && document.body.innerText) || document.documentElement.innerText || \"\")()",
        )?;
        Ok(value
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(50_000)
            .collect())
    }

    fn cookies(&self) -> Result<Value, String> {
        let data = self.run(crate::automation::model::AutomationOperation::GetCookies {
            page_id: self.page_id.clone(),
        })?;
        let cookies: Vec<crate::automation::model::CookieModel> =
            serde_json::from_value(data).map_err(|error| format!("cookies unreadable: {error}"))?;
        let rows: Vec<Value> = cookies
            .into_iter()
            .take(500)
            .map(|cookie| {
                // Cookie VALUES are deliberately omitted. A recipe needs the
                // browser's authenticated context, not the secret itself;
                // browser_fetch/browser_network_body use it without exposing it.
                serde_json::json!({
                    "name": cookie.name,
                    "domain": cookie.domain,
                    "path": cookie.path,
                    "secure": cookie.secure,
                    "httpOnly": cookie.http_only,
                    "sameSite": cookie.same_site,
                    "expiresMs": cookie.expires_ms,
                })
            })
            .collect();
        Ok(Value::Array(rows))
    }

    fn network(&self, pattern: Option<&str>) -> Result<Value, String> {
        let data = self.run(
            crate::automation::model::AutomationOperation::ListNetworkRequests {
                page_id: self.page_id.clone(),
            },
        )?;
        let requests: Vec<crate::automation::model::NetworkRequestSummary> =
            serde_json::from_value(data)
                .map_err(|error| format!("network list unreadable: {error}"))?;
        let rows: Vec<Value> = requests
            .into_iter()
            .filter(|request| {
                pattern
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .is_none_or(|value| request.url.contains(value))
            })
            .take(200)
            .map(|request| {
                serde_json::json!({
                    "requestId": request.request_id,
                    "url": request.url,
                    "method": request.method,
                    "resourceType": request.resource_type,
                    "mime": request.mime,
                    "status": request.status,
                    "failed": request.failed,
                    "startedAtMs": request.started_at_ms,
                    "completedAtMs": request.completed_at_ms,
                })
            })
            .collect();
        Ok(Value::Array(rows))
    }

    /// Find the newest observed JSON response matching `pattern`, then read
    /// that exact response body. Pages mix JSON APIs with JS/CSS async
    /// modules; matching only the URL can pick the wrong body. Choosing by
    /// observed MIME keeps the recipe generic without hard-coding an endpoint
    /// path that changes between sessions.
    fn network_json(
        &self,
        pattern: &str,
        method: Option<&str>,
        max_bytes: Option<usize>,
    ) -> Result<Value, String> {
        fn json_body(value: &Value) -> bool {
            let body = value.get("body").and_then(Value::as_str).unwrap_or("");
            let trimmed = body.trim_start();
            let cleaned = trimmed
                .strip_prefix(")]}'")
                .map(str::trim_start)
                .unwrap_or(trimmed);
            if !(cleaned.starts_with('{') || cleaned.starts_with('[')) {
                return false;
            }
            serde_json::from_str::<Value>(cleaned).is_ok()
        }

        let requests = self.network(Some(pattern))?;
        let mut candidates: Vec<String> = Vec::new();
        let mut observed: Vec<String> = Vec::new();
        if let Some(rows) = requests.as_array() {
            for request in rows {
                let url = request.get("url").and_then(Value::as_str).unwrap_or("");
                if url.is_empty() {
                    continue;
                }
                if observed.len() < 6 {
                    observed.push(url.to_string());
                }
                if !candidates.iter().any(|seen| seen == url) {
                    candidates.push(url.to_string());
                }
            }
        }
        // Latest responses first; a page may expose several /async/ URLs.
        candidates.reverse();
        candidates.truncate(12);
        let mut last_non_json: Option<Value> = None;
        for url in &candidates {
            if let Ok(value) = self.network_body(url, method, max_bytes, true) {
                if json_body(&value) {
                    return Ok(value);
                }
                last_non_json = Some(value);
            }
        }
        // Some engines do not expose MIME/summary rows but the waiter can
        // still fetch the matching response body directly.
        if let Ok(value) = self.network_body(pattern, method, max_bytes, true) {
            if json_body(&value) {
                return Ok(value);
            }
            last_non_json = Some(value);
        }
        let detail = last_non_json
            .as_ref()
            .and_then(|value| value.get("body"))
            .and_then(Value::as_str)
            .map(|body| body.chars().take(120).collect::<String>())
            .unwrap_or_default();
        Err(format!(
            "no JSON response matched '{pattern}'. Observed endpoints: {}. Last body starts: {}. Refresh with browser_reload()/browser_visit(current_url) and inspect browser_network('{pattern}').",
            if observed.is_empty() {
                "(none)".to_string()
            } else {
                observed.join(" | ")
            },
            if detail.is_empty() {
                "(empty)".to_string()
            } else {
                detail
            }
        ))
    }

    fn network_body(
        &self,
        pattern: &str,
        method: Option<&str>,
        max_bytes: Option<usize>,
        include_existing: bool,
    ) -> Result<Value, String> {
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return Err("browser_network_body needs a URL pattern".to_string());
        }
        let data = self.run(
            crate::automation::model::AutomationOperation::WaitForResponse {
                page_id: self.page_id.clone(),
                url_pattern: pattern.to_string(),
                method: method
                    .map(str::trim)
                    .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("ANY"))
                    .map(str::to_ascii_uppercase),
                timeout_ms: Some(30_000),
                max_bytes: Some(
                    max_bytes
                        .unwrap_or(2 * 1024 * 1024)
                        .clamp(1, SCRIPT_MAX_HTML_BYTES),
                ),
                include_existing,
            },
        )?;
        let capture: crate::automation::model::NetworkCaptureData = serde_json::from_value(data)
            .map_err(|error| format!("response unreadable: {error}"))?;
        Ok(serde_json::json!({
            "url": capture.url,
            "requestId": capture.request_id,
            "method": capture.method,
            "status": capture.status,
            "mime": capture.mime,
            "body": capture.body,
            "truncated": capture.truncated,
        }))
    }

    fn inspect(&self) -> Result<Value, String> {
        Ok(serde_json::json!({
            "url": self.current_url()?,
            "title": self.title()?,
            "html": self.page_source(None)?,
            "text": self.page_text()?,
            "network": self.network(None)?,
            "cookies": self.cookies()?,
            "cookieValuesIncluded": false,
        }))
    }

    fn fetch(
        &self,
        url: &str,
        method: &str,
        headers: Option<Value>,
        body: Option<&str>,
        allow_side_effects: bool,
    ) -> Result<Value, String> {
        let url = validate_browser_url(url)?;
        let method = method.trim().to_ascii_uppercase();
        if !matches!(
            method.as_str(),
            "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE"
        ) {
            return Err(format!("browser_fetch does not allow method {method}"));
        }
        if !allow_side_effects && !matches!(method.as_str(), "GET" | "HEAD") {
            return Err(format!(
                "browser_fetch {method} is a side effect and is disabled while proving the script"
            ));
        }
        if body.is_some() && matches!(method.as_str(), "GET" | "HEAD") {
            return Err(format!("browser_fetch {method} cannot carry a body"));
        }
        let headers = headers.unwrap_or_else(|| serde_json::json!({}));
        let script = format!(
            r#"(() => {{ const controller = new AbortController(); const timer = setTimeout(() => controller.abort(), 25000); return fetch({url}, {{ method: {method}, headers: {headers}, body: {body}, credentials: "include", signal: controller.signal }}).then(async (response) => {{ const text = await response.text(); return {{ status: response.status, url: response.url, body: text.slice(0, 1048576), truncated: text.length > 1048576 }}; }}).finally(() => clearTimeout(timer)); }})()"#,
            url = serde_json::to_string(&url).map_err(|error| error.to_string())?,
            method = serde_json::to_string(&method).map_err(|error| error.to_string())?,
            headers = serde_json::to_string(&headers).map_err(|error| error.to_string())?,
            body = serde_json::to_string(&body).map_err(|error| error.to_string())?,
        );
        self.evaluate(&script)
    }
}

/// http(s) only; the same scheme rule as every other Keres navigation surface.
fn validate_browser_url(url: &str) -> Result<String, String> {
    let normalized = crate::automation::waits::normalize_navigation_url(url);
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err("missing URL".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("only http/https URLs can be opened".to_string());
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("URL contains whitespace".to_string());
    }
    Ok(trimmed.to_string())
}

/// Normalized key for matching a script URL to a captured document request.
fn sniff_url_key(url: &str) -> String {
    let mut value = url
        .trim()
        .split('#')
        .next()
        .unwrap_or(url)
        .trim()
        .to_string();
    while value.ends_with('/') && value.len() > 8 {
        value.pop();
    }
    value
}

/// Keys a captured context can be found under. A real navigation commonly
/// redirects between the bare host and `www` (and adds a slash), while the
/// script keeps using the URL it was written with. Store/look up both forms so
/// transport sniffing survives that normal redirect.
fn sniff_url_keys(url: &str) -> Vec<String> {
    let key = sniff_url_key(url);
    let mut keys = vec![key.clone()];
    let Some((scheme, rest)) = key.split_once("://") else {
        return keys;
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.split(':').next().unwrap_or(authority);
    let suffix = if path.is_empty() {
        String::new()
    } else {
        format!("/{path}")
    };
    let alternate = if let Some(bare) = host.strip_prefix("www.") {
        format!("{scheme}://{bare}{suffix}")
    } else if host.contains('.') {
        format!("{scheme}://www.{host}{suffix}")
    } else {
        return keys;
    };
    if alternate != key {
        keys.push(alternate);
    }
    keys
}

/// Origin keys for bulk transport reuse: after one browser bootstrap, many
/// detail URLs on the same host can replay raw HTTP with the same cookies and
/// common headers without navigating the browser per URL. Exact URL context
/// always wins first (async endpoints carry per-request tokens).
fn sniff_origin_keys(url: &str) -> Vec<String> {
    let key = sniff_url_key(url);
    let Some((scheme, rest)) = key.split_once("://") else {
        return Vec::new();
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    let host = authority.split(':').next().unwrap_or(authority);
    if host.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![format!("origin:{scheme}://{host}")];
    if let Some(bare) = host.strip_prefix("www.") {
        keys.push(format!("origin:{scheme}://{bare}"));
    } else if host.contains('.') {
        keys.push(format!("origin:{scheme}://www.{host}"));
    }
    keys
}

/// Safe, value-free view of a captured transport context. The script receives
/// names/counts only; cookie and header values stay in Rust.
fn sniff_summary(context: &crate::automation::model::PageRequestContext, refreshed: bool) -> Value {
    let mut headers: Vec<String> = context.request_headers.keys().cloned().collect();
    headers.sort();
    headers.dedup();
    let mut cookies: Vec<String> = context.cookies.iter().map(|c| c.name.clone()).collect();
    cookies.sort();
    cookies.dedup();
    serde_json::json!({
        "url": context.url,
        "method": context.method,
        "headerNames": headers,
        "headerCount": context.request_headers.len(),
        "cookieNames": cookies,
        "cookieCount": context.cookies.len(),
        "valuesIncluded": false,
        "refreshed": refreshed,
        "capturedAtMs": context.captured_at_ms,
    })
}

fn sniffed_host_path(url: &str) -> (String, String, bool) {
    let secure = url
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("https://");
    let rest = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split('#')
        .next()
        .unwrap_or(url);
    let mut pieces = rest.splitn(2, '/');
    let host = pieces
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let path = format!("/{}", pieces.next().unwrap_or_default());
    (host, path, secure)
}

fn cookie_matches_url(
    cookie: &crate::automation::model::CookieModel,
    host: &str,
    path: &str,
    secure: bool,
) -> bool {
    if cookie.secure && !secure {
        return false;
    }
    if let Some(expires) = cookie.expires_ms {
        if expires > 0 && expires <= crate::runtime::model::now_millis() {
            return false;
        }
    }
    let domain = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
    if !domain.is_empty() && host != domain && !host.ends_with(&format!(".{domain}")) {
        return false;
    }
    let cookie_path = if cookie.path.trim().is_empty() {
        "/"
    } else {
        cookie.path.as_str()
    };
    path.starts_with(cookie_path)
}

/// Internal request-header assembly. Existing browser headers are preserved
/// except hop-by-hop/client-managed ones; the Cookie header is rebuilt from the
/// captured jar so a stale observed Cookie header cannot win.
fn sniffed_request_headers(
    context: &crate::automation::model::PageRequestContext,
) -> Vec<(String, String)> {
    const SKIP: &[&str] = &[
        "host",
        "content-length",
        "connection",
        "proxy-connection",
        "transfer-encoding",
        "upgrade",
        "te",
        "trailer",
        "cookie",
        "accept-encoding",
    ];
    let (host, path, secure) = sniffed_host_path(&context.url);
    let mut headers: Vec<(String, String)> = context
        .request_headers
        .iter()
        .filter(|(name, value)| {
            let lower = name.to_ascii_lowercase();
            !SKIP.contains(&lower.as_str())
                && !value.contains('\r')
                && !value.contains('\n')
                && name.len() <= 200
                && value.len() <= 8_192
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    let cookie = context
        .cookies
        .iter()
        .filter(|cookie| cookie_matches_url(cookie, &host, &path, secure))
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>()
        .join("; ");
    if !cookie.is_empty() {
        headers.push(("cookie".to_string(), cookie));
    }
    headers
}

fn looks_like_html_text(text: &str) -> bool {
    let trimmed = text.trim_start();
    let lower = trimmed
        .chars()
        .take(32)
        .collect::<String>()
        .to_ascii_lowercase();
    (lower.starts_with("<!doctype") || lower.starts_with("<html") || lower.starts_with("<"))
        && (trimmed.contains("</") || trimmed.contains("/>"))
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

fn http_result(status: u16, body: String, url: &str) -> Dynamic {
    let mut map = Map::new();
    map.insert(ident("status"), Dynamic::from(i64::from(status)));
    map.insert(ident("url"), Dynamic::from(url.to_string()));
    map.insert(ident("body"), Dynamic::from(body));
    Dynamic::from(map)
}

fn http_call(
    ctx: &Arc<ScriptCtx>,
    method: &str,
    url: &str,
    body: Option<&str>,
) -> Result<Dynamic, Box<EvalAltResult>> {
    http_call_with_headers(ctx, method, url, body, &[])
}

/// Plain public HTTP fetch used only to give the authoring model real page
/// evidence. No profile cookies or headers are attached; protected pages are
/// left to an already-open recorder page or fail honestly.
pub fn fetch_public_html(url: &str) -> Result<(u16, String), String> {
    let ctx = Arc::new(ScriptCtx::new(std::env::temp_dir(), 0));
    let value = http_call(&ctx, "GET", url, None).map_err(|error| error.to_string())?;
    let value = dynamic_to_json(value)?;
    let status = value.get("status").and_then(Value::as_u64).unwrap_or(0) as u16;
    let body = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Ok((status, body))
}

fn record_fetched_value(ctx: &Arc<ScriptCtx>, value: &Value) {
    let Some(body) = value
        .get("body")
        .or_else(|| value.get("html"))
        .and_then(Value::as_str)
    else {
        return;
    };
    let url = value.get("url").and_then(Value::as_str).unwrap_or_default();
    ctx.record_document(url, body);
}

fn http_call_with_headers(
    ctx: &Arc<ScriptCtx>,
    method: &str,
    url: &str,
    body: Option<&str>,
    headers: &[(String, String)],
) -> Result<Dynamic, Box<EvalAltResult>> {
    check_http_budget(ctx)?;
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err(runtime_error(
            "http primitives only speak http(s) - pass a full URL".to_string(),
        ));
    }
    let method = method.trim().to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
        return Err(runtime_error(format!(
            "http method '{method}' is not allowed"
        )));
    }
    if headers.len() > 50 || headers.iter().any(|(key, _)| key.len() > 200) {
        return Err(runtime_error(
            "too many or too-long HTTP headers".to_string(),
        ));
    }
    if ctx.dry_run && method != "GET" && method != "HEAD" {
        return Ok(json_to_dynamic(&serde_json::json!({
            "status": 0,
            "url": url,
            "body": "",
            "dryRun": true,
            "would": method,
        })));
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(SCRIPT_HTTP_TIMEOUT_SECS))
        .build();
    let mut request = agent.request(&method, url);
    for (key, value) in headers {
        request = request.set(key, value);
    }
    let has_content_type = headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("content-type"));
    let response = if let Some(body) = body.filter(|body| !body.is_empty()) {
        if !has_content_type {
            request = request.set("Content-Type", "application/json");
        }
        request.send_string(body)
    } else {
        request.call()
    };
    // ureq errors on 4xx/5xx - but the STATUS is the answer for scripts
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
    ctx.record_document(url, &text);
    Ok(http_result(status, text, url))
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
    register_downloads(&mut engine, &ctx);
    register_state(&mut engine, &ctx);
    register_data(&mut engine);
    register_documents(&mut engine, &ctx);
    register_images(&mut engine, &ctx);
    register_media(&mut engine, &ctx);
    register_html(&mut engine);
    register_text_tools(&mut engine);
    register_numbers(&mut engine);
    register_url_tools(&mut engine);
    register_row_tools(&mut engine);
    register_regex(&mut engine);
    register_random(&mut engine, &ctx);
    register_csv(&mut engine, &ctx);
    register_http(&mut engine, &ctx);
    register_browser(&mut engine, &ctx);
    register_browser_queries(&mut engine, &ctx);
    register_system(&mut engine);
    register_keres(&mut engine, &ctx);
    engine
}

/// Durable workflow state primitives (workspace-scoped JSON KV, 2 MiB cap).
fn register_state(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "state_get",
        move |key: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = crate::agent::workspace::state_get(&files.files_root, key)
                .map_err(|error| runtime_error(error.message))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "state_set",
        move |key: &str, value: Dynamic| -> Result<bool, Box<EvalAltResult>> {
            if files.dry_run {
                return Ok(true);
            }
            let json = dynamic_to_json(value).map_err(runtime_error)?;
            crate::agent::workspace::state_set(&files.files_root, key, json)
                .map_err(|error| runtime_error(error.message))?;
            Ok(true)
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "state_delete",
        move |key: &str| -> Result<bool, Box<EvalAltResult>> {
            if files.dry_run {
                return Ok(true);
            }
            crate::agent::workspace::state_delete(&files.files_root, key)
                .map_err(|error| runtime_error(error.message))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "state_list",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = crate::agent::workspace::state_list(&files.files_root)
                .map_err(|error| runtime_error(error.message))?;
            Ok(json_to_dynamic(&value))
        },
    );
}

/// Trusted download primitives over the workspace Downloads folder. They are
/// engine-neutral (Chromium/Gecko/Camoufox all route downloads there) and
/// never expose host paths.
fn register_downloads(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn("list_downloads", move || -> Dynamic {
        let items = crate::agent::workspace::list_downloads(&files.files_root);
        Dynamic::from(
            items
                .into_iter()
                .filter_map(|item| serde_json::to_value(item).ok())
                .map(|value| json_to_dynamic(&value))
                .collect::<Vec<Dynamic>>(),
        )
    });
    let files = Arc::clone(ctx);
    engine.register_fn(
        "wait_for_download",
        move |filename_contains: &str, timeout_ms: i64| -> Result<Dynamic, Box<EvalAltResult>> {
            if files.dry_run {
                return Ok(Dynamic::from(Map::new()));
            }
            let timeout = std::time::Duration::from_millis(timeout_ms.clamp(1_000, 120_000) as u64);
            let file = crate::agent::workspace::wait_for_download(
                &files.files_root,
                0,
                Some(filename_contains),
                timeout,
            )
            .map_err(runtime_error)?;
            let value = serde_json::to_value(file).map_err(|e| runtime_error(e.to_string()))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "wait_for_download",
        move |filename_contains: &str,
              since_ms: i64,
              timeout_ms: i64|
              -> Result<Dynamic, Box<EvalAltResult>> {
            if files.dry_run {
                return Ok(Dynamic::from(Map::new()));
            }
            let timeout = std::time::Duration::from_millis(timeout_ms.clamp(1_000, 120_000) as u64);
            let file = crate::agent::workspace::wait_for_download(
                &files.files_root,
                since_ms.max(0) as u64,
                Some(filename_contains),
                timeout,
            )
            .map_err(runtime_error)?;
            let value = serde_json::to_value(file).map_err(|e| runtime_error(e.to_string()))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "verify_download",
        move |relative_path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = crate::agent::workspace::verify_download(&files.files_root, relative_path)
                .map_err(|error| runtime_error(error.message))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "extract_zip",
        move |archive: &str, destination: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            if files.dry_run {
                let mut map = Map::new();
                map.insert(ident("dryRun"), Dynamic::from(true));
                map.insert(ident("count"), Dynamic::from(0_i64));
                return Ok(Dynamic::from(map));
            }
            let value =
                crate::agent::workspace::extract_zip_safe(&files.files_root, archive, destination)
                    .map_err(|error| runtime_error(error.message))?;
            Ok(json_to_dynamic(&value))
        },
    );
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
            if files.dry_run {
                return Ok(format!(
                    "dry-run: would write {} bytes to {path}",
                    content.len()
                ));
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
            if files.dry_run {
                return Ok(format!(
                    "dry-run: would append {} bytes to {path}",
                    content.len()
                ));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would create folder {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would delete {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would delete folder {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would rename {from} to {to}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would copy {from} to {to}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would move {from} to {to}"));
            }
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

fn media_runtime(files: &ScriptCtx) -> Result<Arc<crate::media::MediaRuntime>, Box<EvalAltResult>> {
    files.media.as_ref().cloned().ok_or_else(|| {
        runtime_error("media primitives are not configured for this run".to_string())
    })
}

fn media_input(
    files: &ScriptCtx,
    path: &str,
    label: &str,
    allow_missing: bool,
) -> Result<PathBuf, Box<EvalAltResult>> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(runtime_error(format!("{label} path is empty")));
    }
    let target = resolve_sandboxed(&files.files_root, trimmed)
        .map_err(|error| runtime_error(format!("unreadable {label} path: {error}")))?;
    if target.exists() {
        if !target.is_file() {
            return Err(runtime_error(format!("{label} '{trimmed}' is not a file")));
        }
    } else if !allow_missing {
        return Err(runtime_error(format!(
            "{label} '{trimmed}' does not exist in the script workspace"
        )));
    }
    Ok(target)
}

fn media_output(
    files: &ScriptCtx,
    path: &str,
    extension: &str,
    label: &str,
) -> Result<PathBuf, Box<EvalAltResult>> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(runtime_error(format!("{label} path is empty")));
    }
    let target = resolve_sandboxed(&files.files_root, trimmed)
        .map_err(|error| runtime_error(format!("unwritable {label} path: {error}")))?;
    let extension_ok = target
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case(extension))
        .unwrap_or(false);
    if !extension_ok {
        return Err(runtime_error(format!(
            "{label} path must end in .{extension}"
        )));
    }
    if target.exists() && !target.is_file() {
        return Err(runtime_error(format!("{label} '{trimmed}' is not a file")));
    }
    if !files.dry_run {
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                runtime_error(format!("unable to create folder for {label}: {error}"))
            })?;
        }
    }
    Ok(target)
}

/// Media primitives (v12): sandboxed TTS + FFmpeg timeline rendering.
///
/// Rhai never gets shell or process access: both primitives resolve every path
/// in the saved-files workspace and delegate to private Rust helpers. Dry-run
/// verification performs validation only (no network, no download, no writes).
fn register_media(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "tts_generate",
        move |text: &str,
              voice: &str,
              out_mp3: &str,
              out_ass: &str|
              -> Result<rhai::INT, Box<EvalAltResult>> {
            let _media = media_runtime(&files)?;
            let text = crate::media::tts::validate_text(text).map_err(runtime_error)?;
            crate::media::tts::validate_voice(voice).map_err(runtime_error)?;
            let mp3 = media_output(&files, out_mp3, "mp3", "tts_generate audio")?;
            let ass = media_output(&files, out_ass, "ass", "tts_generate subtitles")?;
            if mp3 == ass {
                return Err(runtime_error(
                    "tts_generate audio and subtitle paths must differ".to_string(),
                ));
            }
            let duration_ms = if files.dry_run {
                let estimate = crate::media::tts::estimate_duration_ms(text);
                log::debug!(
                    target: "keres::media",
                    "script tts_generate dry-run: {} chars -> {} ms (voice {})",
                    text.chars().count(),
                    estimate,
                    voice.trim()
                );
                estimate
            } else {
                let media = media_runtime(&files)?;
                let duration = media
                    .generate_tts(text, voice, &mp3, &ass)
                    .map_err(runtime_error)?;
                log::info!(
                    target: "keres::media",
                    "script tts_generate wrote {} ms ({} chars, voice {})",
                    duration,
                    text.chars().count(),
                    voice.trim()
                );
                duration
            };
            Ok(duration_ms.min(rhai::INT::MAX as u64) as rhai::INT)
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "render_timeline",
        move |scenes_value: Dynamic,
              music_path: &str,
              out_mp4: &str|
              -> Result<String, Box<EvalAltResult>> {
            let _media = media_runtime(&files)?;
            let scenes_json = dynamic_to_json(scenes_value).map_err(runtime_error)?;
            let scenes = crate::media::render::parse_scenes(&scenes_json).map_err(runtime_error)?;
            let output = media_output(&files, out_mp4, "mp4", "render_timeline output")?;
            let music_raw = music_path.trim();
            let music = if music_raw.is_empty() {
                None
            } else {
                let path = media_input(&files, music_raw, "background music", false)?;
                if path == output {
                    return Err(runtime_error(
                        "render_timeline output must not overwrite the background music"
                            .to_string(),
                    ));
                }
                Some(path)
            };

            let mut resolved = Vec::with_capacity(scenes.len());
            for (index, scene) in scenes.into_iter().enumerate() {
                let number = index + 1;
                let clip = media_input(
                    &files,
                    &scene.clip_path,
                    &format!("scene {number} clip"),
                    false,
                )?;
                let audio = match scene
                    .audio_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    Some(path) => Some(media_input(
                        &files,
                        path,
                        &format!("scene {number} audio"),
                        files.dry_run,
                    )?),
                    None => None,
                };
                let ass = match scene
                    .ass_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    Some(path) => Some(media_input(
                        &files,
                        path,
                        &format!("scene {number} captions"),
                        files.dry_run,
                    )?),
                    None => None,
                };
                let transition = crate::media::render::normalize_transition(&scene.transition)
                    .map_err(runtime_error)?
                    .to_string();
                if output == clip
                    || audio.as_ref().is_some_and(|path| path == &output)
                    || ass.as_ref().is_some_and(|path| path == &output)
                {
                    return Err(runtime_error(format!(
                        "scene {number} input and render_timeline output must differ"
                    )));
                }
                resolved.push(crate::media::render::ResolvedScene {
                    clip,
                    audio,
                    ass,
                    duration_ms: scene.duration_ms,
                    transition,
                });
            }

            let total_ms = crate::media::render::total_duration_ms(&resolved);
            if files.dry_run {
                log::debug!(
                    target: "keres::media",
                    "script render_timeline dry-run: {} scene(s), {} ms",
                    resolved.len(),
                    total_ms
                );
                return Ok(format!(
                    "dry-run: would render {} scene(s) ({total_ms} ms) to {}",
                    resolved.len(),
                    out_mp4.trim()
                ));
            }
            let media = media_runtime(&files)?;
            media
                .render_timeline(&resolved, music.as_deref(), &output)
                .map_err(runtime_error)?;
            log::info!(
                target: "keres::media",
                "script render_timeline wrote {} scene(s) ({} ms) to {}",
                resolved.len(),
                total_ms,
                out_mp4.trim()
            );
            Ok(format!(
                "wrote {} scene(s) ({total_ms} ms) to {}",
                resolved.len(),
                out_mp4.trim()
            ))
        },
    );
}

/// Document primitives: read the DATA out of a file, whatever it is.
/// `read_document` is the generic door (it sniffs the format); the named
/// helpers exist so a recipe can be explicit.
/// Resolve an image source inside the same workspace as every other script
/// file primitive. No absolute paths, no `..`, no symlink escapes.
fn image_source(files: &ScriptCtx, path: &str) -> Result<std::path::PathBuf, Box<EvalAltResult>> {
    resolve_sandboxed(&files.files_root, path)
        .map_err(|error| runtime_error(format!("unreadable image path: {error}")))
}

fn image_dest(files: &ScriptCtx, path: &str) -> Result<std::path::PathBuf, Box<EvalAltResult>> {
    resolve_sandboxed(&files.files_root, path)
        .map_err(|error| runtime_error(format!("unwritable image path: {error}")))
}

fn image_box_dynamic(item: &crate::images::TextBox) -> Dynamic {
    let mut map = Map::new();
    map.insert(ident("text"), Dynamic::from(item.text.clone()));
    map.insert(ident("x"), Dynamic::from(i64::from(item.x)));
    map.insert(ident("y"), Dynamic::from(i64::from(item.y)));
    map.insert(ident("width"), Dynamic::from(i64::from(item.width)));
    map.insert(ident("height"), Dynamic::from(i64::from(item.height)));
    Dynamic::from(map)
}

/// Image primitives: decode, transform, re-encode. Effects are suppressed in
/// verification/dry-run mode exactly like every file-writing primitive.
fn register_images(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_info",
        move |path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let source = image_source(&files, path)?;
            let info = crate::images::info(&source).map_err(runtime_error)?;
            let mut map = Map::new();
            map.insert(ident("width"), Dynamic::from(i64::from(info.width)));
            map.insert(ident("height"), Dynamic::from(i64::from(info.height)));
            map.insert(ident("format"), Dynamic::from(info.format));
            Ok(Dynamic::from(map))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_crop",
        move |source: &str,
              dest: &str,
              x: i64,
              y: i64,
              width: i64,
              height: i64|
              -> Result<String, Box<EvalAltResult>> {
            if width <= 0 || height <= 0 {
                return Err(runtime_error(
                    "image_crop width and height must be greater than zero".to_string(),
                ));
            }
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                return Ok(format!("dry-run: would crop image to {dest:?}"));
            }
            let info = crate::images::crop(&source, &dest, x, y, width as u32, height as u32)
                .map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_resize",
        move |source: &str,
              dest: &str,
              width: i64,
              height: i64|
              -> Result<String, Box<EvalAltResult>> {
            if width <= 0 || height <= 0 {
                return Err(runtime_error(
                    "image_resize width and height must be greater than zero".to_string(),
                ));
            }
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                return Ok(format!("dry-run: would resize image to {dest:?}"));
            }
            let info = crate::images::resize(&source, &dest, width as u32, height as u32)
                .map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_blur",
        move |source: &str,
              dest: &str,
              x: i64,
              y: i64,
              width: i64,
              height: i64,
              sigma: f64|
              -> Result<String, Box<EvalAltResult>> {
            if width <= 0 || height <= 0 {
                return Err(runtime_error(
                    "image_blur width and height must be greater than zero".to_string(),
                ));
            }
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                return Ok(format!("dry-run: would blur image to {dest:?}"));
            }
            let info = crate::images::blur(
                &source,
                &dest,
                x,
                y,
                width as u32,
                height as u32,
                sigma as f32,
            )
            .map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_redact",
        move |source: &str,
              dest: &str,
              x: i64,
              y: i64,
              width: i64,
              height: i64|
              -> Result<String, Box<EvalAltResult>> {
            if width <= 0 || height <= 0 {
                return Err(runtime_error(
                    "image_redact width and height must be greater than zero".to_string(),
                ));
            }
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                return Ok(format!("dry-run: would redact image to {dest:?}"));
            }
            let info = crate::images::redact(&source, &dest, x, y, width as u32, height as u32)
                .map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_strip_metadata",
        move |source: &str, dest: &str| -> Result<String, Box<EvalAltResult>> {
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                return Ok(format!("dry-run: would strip metadata to {dest:?}"));
            }
            let info = crate::images::strip_metadata(&source, &dest).map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_text_boxes",
        move |path: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let source = image_source(&files, path)?;
            let boxes = crate::images::text_boxes(&source).map_err(runtime_error)?;
            Ok(Dynamic::from(
                boxes
                    .iter()
                    .map(image_box_dynamic)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_find_text",
        move |path: &str, needle: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let source = image_source(&files, path)?;
            let found = crate::images::find_text(&source, needle).map_err(runtime_error)?;
            let mut map = Map::new();
            match found {
                Some(item) => {
                    map.insert(ident("found"), Dynamic::from(true));
                    for (key, value) in [
                        ("text", item.text),
                        ("x", item.x.to_string()),
                        ("y", item.y.to_string()),
                        ("width", item.width.to_string()),
                        ("height", item.height.to_string()),
                    ] {
                        map.insert(ident(key), Dynamic::from(value));
                    }
                }
                None => {
                    map.insert(ident("found"), Dynamic::from(false));
                }
            }
            Ok(Dynamic::from(map))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_blur_text",
        move |source: &str,
              dest: &str,
              needle: &str,
              sigma: f64|
              -> Result<String, Box<EvalAltResult>> {
            if sigma <= 0.0 || sigma > 100.0 {
                return Err(runtime_error(
                    "image blur sigma must be between 0 and 100".to_string(),
                ));
            }
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                crate::images::find_text(&source, needle).map_err(runtime_error)?;
                return Ok(format!("dry-run: would blur text to {dest:?}"));
            }
            let info = crate::images::blur_text(&source, &dest, needle, sigma as f32)
                .map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );

    let files = Arc::clone(ctx);
    engine.register_fn(
        "image_redact_text",
        move |source: &str, dest: &str, needle: &str| -> Result<String, Box<EvalAltResult>> {
            let source = image_source(&files, source)?;
            let dest = image_dest(&files, dest)?;
            if files.dry_run {
                crate::images::find_text(&source, needle).map_err(runtime_error)?;
                return Ok(format!("dry-run: would redact text to {dest:?}"));
            }
            let info = crate::images::redact_text(&source, &dest, needle).map_err(runtime_error)?;
            Ok(format!(
                "wrote {}x{} image to {}",
                info.width,
                info.height,
                dest.display()
            ))
        },
    );
}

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
        "read_json",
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
            if files.dry_run {
                return Ok(format!("dry-run: would write Markdown to {path}"));
            }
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
            if files.dry_run {
                return Ok(format!(
                    "dry-run: would write {} rows to {path}",
                    body.len()
                ));
            }
            let count = write_table_file(&target, path, &header, &body)?;
            Ok(format!("wrote {count} rows to {path}"))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_pdf",
        move |path: &str, text: &str| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            if text.len() > MAX_FILE_BYTES {
                return Err(runtime_error(format!(
                    "PDF content exceeds the {MAX_FILE_BYTES} byte limit"
                )));
            }
            if files.dry_run {
                return Ok(format!("dry-run: would write PDF to {path}"));
            }
            let lines: Vec<String> = text.lines().map(|line| line.to_string()).collect();
            crate::documents::write_pdf(&target, None, &lines)
                .map_err(|error| runtime_error(error.message))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_pdf",
        move |path: &str, lines: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let lines = pdf_lines_from_dynamic(lines)?;
            let total: usize = lines.iter().map(String::len).sum();
            if total > MAX_FILE_BYTES {
                return Err(runtime_error(format!(
                    "PDF content exceeds the {MAX_FILE_BYTES} byte limit"
                )));
            }
            if files.dry_run {
                return Ok(format!("dry-run: would write PDF to {path}"));
            }
            crate::documents::write_pdf(&target, None, &lines)
                .map_err(|error| runtime_error(error.message))
        },
    );
    let files = Arc::clone(ctx);
    engine.register_fn(
        "write_pdf",
        move |path: &str, title: &str, lines: Dynamic| -> Result<String, Box<EvalAltResult>> {
            let target = resolve_sandboxed(&files.files_root, path)
                .map_err(|error| runtime_error(format!("unwritable path: {error}")))?;
            let lines = pdf_lines_from_dynamic(lines)?;
            let total: usize = lines.iter().map(String::len).sum();
            if total > MAX_FILE_BYTES {
                return Err(runtime_error(format!(
                    "PDF content exceeds the {MAX_FILE_BYTES} byte limit"
                )));
            }
            if files.dry_run {
                return Ok(format!("dry-run: would write PDF to {path}"));
            }
            crate::documents::write_pdf(&target, Some(title), &lines)
                .map_err(|error| runtime_error(error.message))
        },
    );
    register_table_edits(engine, ctx);
}

/// Converts the PDF value to lines: a string is split on newlines, an array
/// keeps one line per element. Values that are not text render as JSON.
fn pdf_lines_from_dynamic(value: Dynamic) -> Result<Vec<String>, Box<EvalAltResult>> {
    if let Some(text) = dyn_str(&value) {
        return Ok(text.lines().map(|line| line.to_string()).collect());
    }
    if let Some(array) = value.clone().try_cast::<rhai::Array>() {
        let mut lines = Vec::with_capacity(array.len());
        for item in array {
            let line = match dyn_str(&item) {
                Some(text) => text,
                None => render_result(item).map_err(runtime_error)?,
            };
            lines.push(line);
        }
        return Ok(lines);
    }
    Err(runtime_error(
        "write_pdf needs a text string or an array of lines".to_string(),
    ))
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
            if files.dry_run {
                return Ok(format!("dry-run: would update {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would update {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would append a row to {path}"));
            }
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
            if files.dry_run {
                return Ok(format!("dry-run: would write JSON to {path}"));
            }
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
            // Google/XSSI endpoints prefix JSON with `)]}'`; stripping it is
            // data hygiene, not a site rule (the same prefix is used by many
            // JSON APIs).
            let trimmed = text.trim_start();
            let cleaned = trimmed
                .strip_prefix(")]}'")
                .map(str::trim_start)
                .unwrap_or(trimmed);
            let value: Value = serde_json::from_str(cleaned)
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
        "extract_items",
        |html: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let items = extract_items(html, None)?;
            Ok(Dynamic::from(
                items
                    .into_iter()
                    .map(Dynamic::from)
                    .collect::<Vec<Dynamic>>(),
            ))
        },
    );
    engine.register_fn(
        "extract_items",
        |html: &str, selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let items = extract_items(html, Some(selector))?;
            Ok(Dynamic::from(
                items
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
        out.push('\u{2026}');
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

/// A page target written naturally ("visit nairaland.com" or "google.com ai
/// mode"), normalized to https. Bare domains are accepted for authoring
/// evidence only; a suspicious file token such as screenshot3.png is not a
/// website.
pub fn extract_authoring_url(text: &str) -> Option<String> {
    if let Some(url) = extract_urls(text).into_iter().next() {
        return Some(url);
    }
    let pattern = regex::Regex::new(r#"(?i)\b([a-z0-9-]+(?:\.[a-z0-9-]+)+)(/[^\s"'`)]*)?"#).ok()?;
    for captures in pattern.captures_iter(text) {
        let host = captures.get(1)?.as_str();
        if !host.contains('.') {
            continue;
        }
        let extension = host.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
        if image_extension(&format!("x.{extension}"))
            || matches!(extension, "csv" | "json" | "txt" | "pdf" | "docx" | "xlsx")
        {
            continue;
        }
        let path = captures.get(2).map(|hit| hit.as_str()).unwrap_or("/");
        return Some(format!("https://{host}{path}"));
    }
    None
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

/// Forgiving numeric parse for real-world cells: currency symbols, thousands
/// separators, accounting parentheses, percent signs and blanks. Returns
/// `None` when no digit is present. Pure, unit-tested.
fn parse_human_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let negative = trimmed.starts_with('(') && trimmed.ends_with(')');
    let mut cleaned = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() || matches!(ch, '.' | ',' | '-' | '+') {
            cleaned.push(ch);
        }
    }
    if cleaned.is_empty() || !cleaned.chars().any(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let dots = cleaned.matches('.').count();
    let commas = cleaned.matches(',').count();
    if dots > 0 && commas > 0 {
        let last_dot = cleaned.rfind('.').unwrap_or(0);
        let last_comma = cleaned.rfind(',').unwrap_or(0);
        if last_comma > last_dot {
            // European style: 1.234,56
            cleaned.retain(|ch| ch != '.');
            cleaned = cleaned.replacen(',', ".", 1);
            cleaned = cleaned.replace(',', "");
        } else {
            // English style: 1,234.56
            cleaned.retain(|ch| ch != ',');
        }
    } else if commas > 0 {
        if commas == 1 {
            let after = cleaned
                .split(',')
                .nth(1)
                .map(|part| part.chars().filter(|ch| ch.is_ascii_digit()).count())
                .unwrap_or(0);
            if after == 3 {
                cleaned.retain(|ch| ch != ',');
            } else {
                cleaned = cleaned.replacen(',', ".", 1);
                cleaned = cleaned.replace(',', "");
            }
        } else {
            cleaned.retain(|ch| ch != ',');
        }
    } else if dots > 1 {
        // 1.234.567 is thousands; 1.2.3 is malformed and keeps the last dot.
        let parts: Vec<&str> = cleaned.split('.').collect();
        if parts.iter().skip(1).all(|part| part.len() == 3) {
            cleaned.retain(|ch| ch != '.');
        } else if let Some(last) = cleaned.rfind('.') {
            let tail = cleaned[last..].to_string();
            cleaned = cleaned[..last].replace('.', "");
            cleaned.push_str(&tail);
        }
    }
    if negative && !cleaned.starts_with('-') {
        cleaned.insert(0, '-');
    }
    let value = cleaned.parse::<f64>().ok()?;
    value.is_finite().then_some(value)
}

fn number_or_zero(raw: &str) -> f64 {
    parse_human_number(raw).unwrap_or(0.0)
}

/// Numeric coercion and ranking. CSV/page values arrive as strings, and
/// models naturally write `to_float(row["price"])`; these aliases make that
/// safe instead of turning a type mistake into a dead generation.
fn register_numbers(engine: &mut Engine) {
    engine.register_fn("to_number", number_or_zero);
    engine.register_fn("toNumber", number_or_zero);
    engine.register_fn("parseFloat", number_or_zero);
    engine.register_fn("to_float", number_or_zero);
    engine.register_fn("number_or", |raw: &str, fallback: f64| -> f64 {
        parse_human_number(raw).unwrap_or(fallback)
    });
    engine.register_fn("is_number", |raw: &str| -> bool {
        parse_human_number(raw).is_some()
    });
    engine.register_fn(
        "parse_number",
        |raw: &str| -> Result<f64, Box<EvalAltResult>> {
            raw.trim()
                .parse::<f64>()
                .map_err(|_| runtime_error(format!("'{raw}' is not a number")))
        },
    );
    engine.register_fn(
        "to_int",
        |raw: &str| -> Result<rhai::INT, Box<EvalAltResult>> {
            let value = parse_human_number(raw)
                .ok_or_else(|| runtime_error(format!("'{raw}' is not a number")))?;
            let truncated = value.trunc();
            if !(rhai::INT::MIN as f64..=rhai::INT::MAX as f64).contains(&truncated) {
                return Err(runtime_error(format!("number out of range: '{raw}'")));
            }
            Ok(truncated as rhai::INT)
        },
    );
    engine.register_fn(
        "parseInt",
        |raw: &str| -> Result<rhai::INT, Box<EvalAltResult>> {
            let value = parse_human_number(raw)
                .ok_or_else(|| runtime_error(format!("'{raw}' is not a number")))?;
            Ok(value.trunc() as rhai::INT)
        },
    );
    engine.register_fn("ceil", |value: f64| -> f64 { value.ceil() });
    engine.register_fn("round_to", |value: f64, digits: rhai::INT| -> f64 {
        let digits = digits.clamp(0, 10) as i32;
        let factor = 10_f64.powi(digits);
        (value * factor).round() / factor
    });
    engine.register_fn("to_upper", |text: &str| -> String { text.to_uppercase() });
    engine.register_fn("to_lower", |text: &str| -> String { text.to_lowercase() });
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
    engine.register_fn(
        "sort_rows_numeric",
        |rows: Vec<Dynamic>, column: Dynamic, descending: bool| -> Vec<Dynamic> {
            let mut rows = rows;
            rows.sort_by(|a, b| {
                let left = row_cell(a, &column)
                    .map(|cell| number_or_zero(&cell))
                    .unwrap_or(0.0);
                let right = row_cell(b, &column)
                    .map(|cell| number_or_zero(&cell))
                    .unwrap_or(0.0);
                let order = left
                    .partial_cmp(&right)
                    .unwrap_or(std::cmp::Ordering::Equal);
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
        "first_rows",
        |rows: Vec<Dynamic>, count: rhai::INT| -> Vec<Dynamic> {
            if count <= 0 {
                return Vec::new();
            }
            rows.into_iter().take(count as usize).collect()
        },
    );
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
        "random_fresh_string",
        move |len: rhai::INT| -> Result<String, Box<EvalAltResult>> {
            if len < 0 || len as usize > SCRIPT_MAX_RANDOM_LEN {
                return Err(runtime_error(format!(
                    "random_fresh_string length must be 0-{SCRIPT_MAX_RANDOM_LEN}"
                )));
            }
            let mut rng = rand::thread_rng();
            const ALPHABET: &[u8] =
                b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
            Ok((0..len)
                .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
                .collect())
        },
    );
    engine.register_fn(
        "random_fresh_uuid",
        || -> Result<String, Box<EvalAltResult>> {
            let mut rng = rand::thread_rng();
            let mut bytes = [0u8; 16];
            rng.fill(&mut bytes);
            bytes[6] = (bytes[6] & 0x0f) | 0x40;
            bytes[8] = (bytes[8] & 0x3f) | 0x80;
            Ok(format!(
                "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
            ))
        },
    );
    engine.register_fn(
        "random_fresh_password",
        |len: rhai::INT| -> Result<String, Box<EvalAltResult>> {
            if len < 4 || len as usize > SCRIPT_MAX_RANDOM_LEN {
                return Err(runtime_error(format!(
                    "random_fresh_password length must be 4-{SCRIPT_MAX_RANDOM_LEN}"
                )));
            }
            let mut rng = rand::thread_rng();
            const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
            const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
            const DIGITS: &[u8] = b"0123456789";
            const SYMBOLS: &[u8] = b"!@#$%^&*";
            let mut chars: Vec<char> = [
                LOWER[rng.gen_range(0..LOWER.len())],
                UPPER[rng.gen_range(0..UPPER.len())],
                DIGITS[rng.gen_range(0..DIGITS.len())],
                SYMBOLS[rng.gen_range(0..SYMBOLS.len())],
            ]
            .iter()
            .map(|byte| *byte as char)
            .collect();
            let all: &[u8] =
                b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%^&*";
            while chars.len() < len as usize {
                chars.push(all[rng.gen_range(0..all.len())] as char);
            }
            for index in (1..chars.len()).rev() {
                let swap = rng.gen_range(0..=index);
                chars.swap(index, swap);
            }
            Ok(chars.into_iter().collect())
        },
    );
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
            if files.dry_run {
                return Ok(format!(
                    "dry-run: would write {} rows to {path}",
                    rows.len()
                ));
            }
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
            if files.dry_run {
                return Ok(format!(
                    "dry-run: would append {} rows to {path}",
                    rows.len()
                ));
            }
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
    let http = Arc::clone(ctx);
    engine.register_fn(
        "http_request",
        move |method: &str,
              url: &str,
              headers: Map,
              body: &str|
              -> Result<Dynamic, Box<EvalAltResult>> {
            let mut pairs: Vec<(String, String)> = Vec::new();
            for (key, value) in headers.iter() {
                if let Some(value) = dyn_str(value) {
                    pairs.push((key.to_string(), value));
                }
            }
            http_call_with_headers(&http, method, url, Some(body), &pairs)
        },
    );
    let http = Arc::clone(ctx);
    engine.register_fn(
        "http_request",
        move |method: &str, url: &str, headers: Map| -> Result<Dynamic, Box<EvalAltResult>> {
            let mut pairs: Vec<(String, String)> = Vec::new();
            for (key, value) in headers.iter() {
                if let Some(value) = dyn_str(value) {
                    pairs.push((key.to_string(), value));
                }
            }
            http_call_with_headers(&http, method, url, None, &pairs)
        },
    );
    engine.register_fn("is_challenge_page", |html: &str| -> bool {
        page_state_problem(html).is_some()
    });
    engine.register_fn("looks_like_html", |text: &str| -> bool {
        looks_like_html_text(text)
    });
}

/// Connected-browser primitives. The browser bridge is attached only by a
/// recording/authoring host that owns a live page; hermetic callers fail
/// honestly instead of pretending the page exists.
fn register_browser(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    fn require(ctx: &ScriptCtx) -> Result<&BrowserContext, Box<EvalAltResult>> {
        ctx.browser.as_ref().ok_or_else(|| {
            runtime_error(
                "no live browser page is attached to this script - run it in a recording with the profile browser open"
                    .to_string(),
            )
        })
    }

    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_visit",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.visit(url).map_err(runtime_error))?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_visit",
        move |url: &str, selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.visit_with_selector(url, Some(selector))
                    .map_err(runtime_error)
            })?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_reload",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.reload().map_err(runtime_error))?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_sniff",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.sniff(None, false).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_sniff",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.sniff(Some(url), false).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_refresh_sniff",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.sniff(None, true).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_refresh_sniff",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.sniff(Some(url), true).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "http_get_sniffed",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let (headers, effective_url) =
                require(&browser).and_then(|b| b.sniffed_request(url).map_err(runtime_error))?;
            match http_call_with_headers(&browser, "GET", &effective_url, None, &headers) {
                Ok(value) => Ok(value),
                // A transport failure is not proof the page is gone; return an
                // empty status so generated recipes can use browser_fetch as
                // the approved final fallback. Budget/validation errors still
                // fail loudly.
                Err(error) => {
                    let text = error.to_string();
                    if text.to_ascii_lowercase().contains("transport") {
                        Ok(json_to_dynamic(&serde_json::json!({
                            "status": 0,
                            "body": "",
                            "transportError": text,
                        })))
                    } else {
                        Err(error)
                    }
                }
            }
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_current_url",
        move || -> Result<String, Box<EvalAltResult>> {
            require(&browser).and_then(|b| b.current_url().map_err(runtime_error))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_title",
        move || -> Result<String, Box<EvalAltResult>> {
            require(&browser).and_then(|b| b.title().map_err(runtime_error))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_page_source",
        move || -> Result<String, Box<EvalAltResult>> {
            require(&browser).and_then(|b| b.page_source(None).map_err(runtime_error))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_page_source",
        move |selector: &str| -> Result<String, Box<EvalAltResult>> {
            require(&browser).and_then(|b| b.page_source(Some(selector)).map_err(runtime_error))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_inspect",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.inspect().map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_cookies",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.cookies().map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.network(None).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network",
        move |pattern: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.network(Some(pattern)).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_body",
        move |pattern: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_body(pattern, None, None, true)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_body",
        move |pattern: &str, method: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_body(pattern, Some(method), None, true)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_body",
        move |pattern: &str,
              method: &str,
              max_bytes: rhai::INT|
              -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_body(pattern, Some(method), Some(max_bytes.max(1) as usize), true)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_body",
        move |pattern: &str,
              method: &str,
              max_bytes: rhai::INT,
              include_existing: bool|
              -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_body(
                    pattern,
                    Some(method),
                    Some(max_bytes.max(1) as usize),
                    include_existing,
                )
                .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );

    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_json",
        move |pattern: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser)
                .and_then(|b| b.network_json(pattern, None, None).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_json",
        move |pattern: &str, method: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_json(pattern, Some(method), None)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_network_json",
        move |pattern: &str,
              method: &str,
              max_bytes: rhai::INT|
              -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.network_json(pattern, Some(method), Some(max_bytes.max(1) as usize))
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );

    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_fetch",
        move |url: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            let value = require(&browser).and_then(|b| {
                b.fetch(url, "GET", None, None, !guard.dry_run)
                    .map_err(runtime_error)
            })?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_fetch",
        move |url: &str, method: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            let value = require(&browser).and_then(|b| {
                b.fetch(url, method, None, None, !guard.dry_run)
                    .map_err(runtime_error)
            })?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_fetch",
        move |url: &str, method: &str, headers: Map| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            let headers = dynamic_to_json(Dynamic::from(headers)).map_err(runtime_error)?;
            let value = require(&browser).and_then(|b| {
                b.fetch(url, method, Some(headers), None, !guard.dry_run)
                    .map_err(runtime_error)
            })?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_fetch",
        move |url: &str,
              method: &str,
              headers: Map,
              body: &str|
              -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            let headers = dynamic_to_json(Dynamic::from(headers)).map_err(runtime_error)?;
            let value = require(&browser).and_then(|b| {
                b.fetch(url, method, Some(headers), Some(body), !guard.dry_run)
                    .map_err(runtime_error)
            })?;
            record_fetched_value(&browser, &value);
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_click",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "click", "selector": selector
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.click_selector(selector).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_click_text",
        move |text: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "clickText", "text": text
                })));
            }
            let value =
                require(&browser).and_then(|b| b.click_text(text).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_fill",
        move |selector: &str, value: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "fill", "selector": selector, "value": value
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.fill_selector(selector, value).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_type",
        move |selector: &str, text: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "type", "selector": selector, "text": text
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.type_selector(selector, text).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_press",
        move |selector: &str, key: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "press", "selector": selector, "key": key
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.press_key(selector, key).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_select",
        move |selector: &str, value: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "select", "selector": selector, "value": value
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.select_option(selector, value).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_hover",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "hover", "selector": selector
                })));
            }
            let value = require(&browser)
                .and_then(|b| b.hover_selector(selector).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_scroll",
        move |x: rhai::INT, y: rhai::INT| -> Result<Dynamic, Box<EvalAltResult>> {
            let guard = Arc::clone(&browser);
            if !guard.browser_effects {
                return Ok(json_to_dynamic(&serde_json::json!({
                    "dryRun": true, "would": "scroll", "x": x, "y": y
                })));
            }
            let value = require(&browser).and_then(|b| b.scroll_by(x, y).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_wait_selector",
        move |selector: &str, timeout_ms: rhai::INT| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.wait_for_selector(selector, timeout_ms.max(1) as u64, false)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_wait_text",
        move |text: &str, timeout_ms: rhai::INT| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.wait_for_text(text, timeout_ms.max(1) as u64)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_wait_url",
        move |pattern: &str, timeout_ms: rhai::INT| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| {
                b.wait_for_url(pattern, timeout_ms.max(1) as u64)
                    .map_err(runtime_error)
            })?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_get_text",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.get_text(selector).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_get_attr",
        move |selector: &str, name: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser)
                .and_then(|b| b.get_attr(selector, name).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_get_html",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.get_html(selector).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_is_visible",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let value =
                require(&browser).and_then(|b| b.is_visible(selector).map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_back",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.back().map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_forward",
        move || -> Result<Dynamic, Box<EvalAltResult>> {
            let value = require(&browser).and_then(|b| b.forward().map_err(runtime_error))?;
            Ok(json_to_dynamic(&value))
        },
    );
}

fn register_browser_queries(engine: &mut Engine, ctx: &Arc<ScriptCtx>) {
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_query",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let Some(ctx) = browser.browser.as_ref() else {
                let mut map = Map::new();
                map.insert(ident("found"), Dynamic::from(false));
                map.insert(
                    ident("error"),
                    Dynamic::from("no live browser page is attached"),
                );
                return Ok(Dynamic::from(map));
            };
            let value = ctx.query_selector(selector).map_err(runtime_error)?;
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_query_all",
        move |selector: &str| -> Result<Dynamic, Box<EvalAltResult>> {
            let Some(ctx) = browser.browser.as_ref() else {
                return Ok(Dynamic::from(Vec::<Dynamic>::new()));
            };
            let value = ctx.query_selector_all(selector).map_err(runtime_error)?;
            if let Some(items) = value.get("items") {
                return Ok(json_to_dynamic(items));
            }
            Ok(json_to_dynamic(&value))
        },
    );
    let browser = Arc::clone(ctx);
    engine.register_fn("browser_exists", move |selector: &str| -> bool {
        browser
            .browser
            .as_ref()
            .and_then(|ctx| ctx.query_selector(selector).ok())
            .and_then(|value| value.get("found").and_then(Value::as_bool))
            .unwrap_or(false)
    });
    let browser = Arc::clone(ctx);
    engine.register_fn(
        "browser_get_html_or_empty",
        move |selector: &str| -> String {
            browser
                .browser
                .as_ref()
                .and_then(|ctx| ctx.query_selector(selector).ok())
                .and_then(|value| {
                    value
                        .get("html")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .unwrap_or_default()
        },
    );
}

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
            if external.dry_run {
                return Err(runtime_error(
                    "external sends are disabled during script verification - use an AI step for delivery".to_string(),
                ));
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
fn trigger_json_from_vars(vars: &BTreeMap<String, String>) -> Option<Value> {
    if let Some(raw) = vars.get("trigger_raw_json") {
        if let Ok(value) = serde_json::from_str::<Value>(raw) {
            if value.is_object() {
                return Some(value);
            }
        }
    }
    let mut root = serde_json::Map::new();
    for (key, value) in vars {
        let Some(path) = key.strip_prefix("trigger.") else {
            continue;
        };
        if path.is_empty() || path == "raw_json" {
            continue;
        }
        let parts: Vec<&str> = path.split('.').collect();
        let mut cursor = &mut root;
        for (index, part) in parts.iter().enumerate() {
            if index + 1 == parts.len() {
                cursor.insert((*part).to_string(), Value::String(value.clone()));
            } else {
                let entry = cursor
                    .entry((*part).to_string())
                    .or_insert_with(|| Value::Object(serde_json::Map::new()));
                if !entry.is_object() {
                    *entry = Value::Object(serde_json::Map::new());
                }
                cursor = entry.as_object_mut()?;
            }
        }
    }
    if root.is_empty() {
        None
    } else {
        Some(Value::Object(root))
    }
}

fn trigger_lookup<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cursor = value;
    for part in path.split('.') {
        cursor = match cursor {
            Value::Object(map) => map.get(part)?,
            Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cursor)
}

fn trigger_lookup_string(value: &Value, path: &str) -> Option<String> {
    trigger_lookup(value, path).map(|found| match found {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    })
}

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
    // Frictionless page access: a recipe that says `page_source` gets the
    // live document automatically. This is the same HTML the recording's
    // browser shows (challenge clearance, login state, client-rendered DOM),
    // not a fresh http_get that would meet Cloudflare again. `browser`
    // primitives remain available for explicit refreshes/inspection.
    let mut auto_page_source: Vec<(&str, String)> = Vec::new();
    if let Some(browser) = ctx.browser.as_ref() {
        for name in ["page_source", "page_html"] {
            if !vars.contains_key(name) && source_references_identifier(source, name) {
                let html = browser.page_source(None).map_err(|error| {
                    script_error(
                        "SCRIPT_PAGE_SOURCE",
                        format!("unable to read the connected page into {name}: {error}"),
                    )
                })?;
                auto_page_source.push((name, html));
            }
        }
    }
    let mut engine = build_engine(ctx);
    let mut scope = Scope::new();
    // Provenance for debugging: the determinism seed rides along visibly.
    scope.push("SCRIPT_SEED", seed);
    for (name, value) in vars {
        scope.push(name.as_str(), value.clone());
    }
    if let Some(trigger) = trigger_json_from_vars(vars) {
        let dynamic = json_to_dynamic(&trigger);
        scope.push("trigger", dynamic.clone());
        scope.push("payload", dynamic);
        let lookup = trigger.clone();
        engine.register_fn("trigger_get", move |path: &str, default: &str| -> String {
            trigger_lookup_string(&lookup, path).unwrap_or_else(|| default.to_string())
        });
        let lookup = trigger.clone();
        engine.register_fn("trigger_has", move |path: &str| -> bool {
            trigger_lookup(&lookup, path).is_some()
        });
    }
    for (name, value) in auto_page_source {
        scope.push(name, value);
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
pub const RESERVED_IDENTIFIERS: &[&str] = &[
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
    // numeric coercion and ranking (v5)
    "to_number",
    "toNumber",
    "parseFloat",
    "to_float",
    "to_int",
    "parseInt",
    "parse_number",
    "number_or",
    "is_number",
    "ceil",
    "round_to",
    "to_upper",
    "to_lower",
    "sort_rows_numeric",
    "first_rows",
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
    "read_json",
    "list_downloads",
    "wait_for_download",
    "verify_download",
    "extract_zip",
    "state_get",
    "state_set",
    "state_delete",
    "state_list",
    "write_json",
    "write_markdown",
    "write_spreadsheet",
    "write_pdf",
    // media primitives (v12)
    "tts_generate",
    "render_timeline",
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
    "extract_items",
    "extract_article",
    "random_string",
    "random_number",
    "random_uuid",
    "random_fresh_string",
    "random_fresh_uuid",
    "random_fresh_password",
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
    "http_request",
    "browser_visit",
    "browser_reload",
    "browser_current_url",
    "browser_title",
    "browser_page_source",
    "browser_inspect",
    "browser_network",
    "browser_network_body",
    "browser_network_json",
    "browser_cookies",
    "browser_fetch",
    "browser_click",
    "browser_query",
    "browser_query_all",
    "browser_exists",
    "browser_get_html_or_empty",
    "browser_click_text",
    "browser_fill",
    "browser_type",
    "browser_press",
    "browser_select",
    "browser_hover",
    "browser_scroll",
    "browser_wait_selector",
    "browser_wait_text",
    "browser_wait_url",
    "browser_get_text",
    "browser_get_attr",
    "browser_get_html",
    "browser_is_visible",
    "browser_back",
    "browser_forward",
    "browser_sniff",
    "browser_refresh_sniff",
    "http_get_sniffed",
    "is_challenge_page",
    "looks_like_html",
    "image_info",
    "image_crop",
    "image_resize",
    "image_blur",
    "image_redact",
    "image_strip_metadata",
    "image_text_boxes",
    "image_find_text",
    "image_blur_text",
    "image_redact_text",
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
/// True when `name` is used as a whole Rhai identifier (not merely a
/// substring of another identifier). Comments/strings may cause a harmless
/// extra page read; they never skip one.
/// True when a recipe needs the connected browser for anything beyond plain
/// HTTP. Pure and deliberately conservative: a false positive only opens a
/// browser that a later step may use, while a false negative would fail a
/// local replay after the run promised it needed no browser.
pub fn script_requires_browser(source: &str) -> bool {
    const BROWSER_IDENTIFIERS: &[&str] = &[
        "page_source",
        "page_html",
        "browser_visit",
        "browser_reload",
        "browser_current_url",
        "browser_title",
        "browser_page_source",
        "browser_inspect",
        "browser_network",
        "browser_network_body",
        "browser_network_json",
        "browser_cookies",
        "browser_fetch",
        "browser_click",
        "browser_click_text",
        "browser_fill",
        "browser_type",
        "browser_press",
        "browser_select",
        "browser_hover",
        "browser_scroll",
        "browser_wait_selector",
        "browser_wait_text",
        "browser_wait_url",
        "browser_get_text",
        "browser_get_attr",
        "browser_get_html",
        "browser_is_visible",
        "browser_back",
        "browser_forward",
        "browser_sniff",
        "browser_refresh_sniff",
        "http_get_sniffed",
    ];
    BROWSER_IDENTIFIERS
        .iter()
        .any(|name| source_references_identifier(source, name))
}

pub fn source_references_identifier(source: &str, name: &str) -> bool {
    let bytes = source.as_bytes();
    let needle = name.as_bytes();
    if needle.is_empty() {
        return false;
    }
    let is_ident = |b: u8| b == b'_' || b.is_ascii_alphanumeric();
    let mut start = 0usize;
    while let Some(offset) = source[start..].find(name) {
        let index = start + offset;
        let before = index.checked_sub(1).and_then(|i| bytes.get(i)).copied();
        let after = bytes.get(index + needle.len()).copied();
        let before_ok = before.is_none_or(|b| !is_ident(b));
        let after_ok = after.is_none_or(|b| !is_ident(b));
        if before_ok && after_ok {
            return true;
        }
        start = index + needle.len();
        if start >= source.len() {
            break;
        }
    }
    false
}

/// Unknown function calls in a draft. Distinct from unknown variable reads:
/// this names an invented primitive such as `read_json` before execution.
pub fn unknown_primitive_references(source: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in source.lines() {
        let code = strip_literals_and_comments(line);
        let chars: Vec<char> = code.chars().collect();
        let mut index = 0usize;
        while index < chars.len() {
            let ch = chars[index];
            if !(ch.is_alphabetic() || ch == '_') {
                index += 1;
                continue;
            }
            let start = index;
            index += 1;
            while index < chars.len() && (chars[index].is_alphanumeric() || chars[index] == '_') {
                index += 1;
            }
            let word: String = chars[start..index].iter().collect();
            let before = &chars[..start];
            if before.last() == Some(&'.') {
                continue;
            }
            let mut next = index;
            while next < chars.len() && chars[next].is_whitespace() {
                next += 1;
            }
            if chars.get(next) != Some(&'(')
                || RESERVED_IDENTIFIERS.contains(&word.as_str())
                || source.contains(&format!("fn {word}"))
                || found.iter().any(|value| value == &word)
            {
                continue;
            }
            found.push(word);
        }
    }
    found
}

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
            // Rhai object-map keys are identifiers followed by ':'
            // (`#{name: value}`). They are output names, not reads.
            let after = code[end..].trim_start();
            let is_map_key = after.starts_with(':') && !after.starts_with("::");
            if is_field
                || is_map_key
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
        let classes = top_classes(&document, 8);
        let (hrefs, texts) = anchor_samples(&document);
        let mut parts = vec![format!("HTML page source ({len} chars)")];
        if !tags.is_empty() {
            parts.push(format!("tag counts: {}", tags.join(", ")));
        }
        if !classes.is_empty() {
            parts.push(format!("class counts: {}", classes.join(", ")));
        }
        // Link shape: the evidence that separates content items from the
        // menu rail (the live "all topics" failure).
        parts.push(link_inventory(value));
        if let Some(sections) = page_section_catalog(value) {
            parts.push(sections);
        }
        if let Some(coverage) = item_field_coverage(value) {
            parts.push(coverage);
        }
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

/// True when a class token is human-meaningful and stable enough to show a
/// model as selector evidence. Generated CSS-in-JS tokens (`_15macpw0`,
/// `b487801`) are excluded: they are not stable across deploys and they
/// caused a live Fiverr draft to select a generic wrapper instead of a card.
fn stable_class_name(token: &str) -> bool {
    token.len() >= 3
        && token.chars().any(|ch| ch.is_ascii_alphabetic())
        && !token.starts_with('_')
        && !token.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Most frequent stable class tokens with counts (e.g. `.name=57, .rev=191`),
/// the real selector evidence a model needs instead of guessing a class
/// name.
fn top_classes(document: &scraper::Html, limit: usize) -> Vec<String> {
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for node in document.tree.nodes() {
        if let Some(element) = node.value().as_element() {
            for token in element.attr("class").unwrap_or_default().split_whitespace() {
                if stable_class_name(token) {
                    *counts.entry(token.to_string()).or_default() += 1;
                }
            }
        }
    }
    let mut out: Vec<(String, usize)> = counts.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.into_iter()
        .take(limit)
        .map(|(class, count)| format!(".{class}={count}"))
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

fn image_extension(name: &str) -> bool {
    matches!(
        extension_of(name).as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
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
        "image",
        "screenshot",
        "png",
        "jpg",
        "jpeg",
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
        "image",
        "screenshot",
        "png",
        "jpg",
        "jpeg",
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
        let basename = name_lower.rsplit('/').next().unwrap_or(name_lower.as_str());
        let stem = basename
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(basename);
        let matched = lower.contains(&name_lower)
            || lower.contains(basename)
            || (stem.len() >= 4 && lower.contains(stem));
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
        r"(?i)\b[\w.-]+\.(csv|tsv|json|md|markdown|txt|log|xls|xlsx|ods|pdf|docx|odt|pptx|epub|html?|xml|ya?ml|toml|png|jpg|jpeg|webp|gif|bmp)\b",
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

/// Workspace inventory: bounded recursion so an attached screenshot in a
/// subfolder is visible to generation without turning a huge tree into a
/// prompt or a filesystem walk. Hidden entries are skipped.
fn collect_saved_files(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(String, std::time::SystemTime)>,
) {
    if depth > 4 || out.len() >= 500 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= 500 {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            collect_saved_files(root, &path, depth + 1, out);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        out.push((relative, modified));
    }
}

fn find_workspace_file(root: &Path, requested: &str) -> Option<String> {
    let requested = requested.trim().replace('\\', "/");
    if requested.is_empty() {
        return None;
    }
    let mut files = Vec::new();
    collect_saved_files(root, root, 0, &mut files);
    files.into_iter().map(|(name, _)| name).find(|name| {
        name.eq_ignore_ascii_case(&requested)
            || name
                .rsplit('/')
                .next()
                .is_some_and(|base| base.eq_ignore_ascii_case(&requested))
    })
}

/// Deterministic image fallback for "blur/redact the word X" when no AI
/// provider is available. Uses local OCR and the stored image path, never a
/// guessed rectangle.
pub fn local_image_edit_recipe(prompt: &str, files_root: &Path) -> Option<(String, String)> {
    let lower = prompt.to_ascii_lowercase();
    let action = if lower.contains("redact") || lower.contains("hide") {
        "redact"
    } else if lower.contains("blur") {
        "blur"
    } else {
        return None;
    };
    let file_re = regex::Regex::new(r"(?i)[\w./-]+\.(?:png|jpe?g|webp|gif|bmp)\b").ok()?;
    let token = file_re.find(prompt)?.as_str();
    let source = find_workspace_file(files_root, token)?;
    let word_re =
        regex::Regex::new(r#"(?i)(?:word|worrd|text|label)\s+["']?([a-zA-Z][a-zA-Z0-9_-]{1,})\b"#)
            .ok()?;
    let word = word_re.captures(prompt)?.get(1)?.as_str().to_string();
    let stem = source
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(source.as_str());
    let dest = format!("{stem}_{action}ed.png");
    let call = if action == "redact" {
        format!(r#"image_redact_text("{source}", "{dest}", "{word}");"#)
    } else {
        format!(r#"image_blur_text("{source}", "{dest}", "{word}", 8.0);"#)
    };
    let source = format!(
        r#"// Local image edit: OCR locates the word, then only that region changes.
{call}
#{{"source": "{source}", "output": "{dest}", "word": "{word}"}}
"#
    );
    Some((source, dest))
}

pub fn build_saved_file_catalog(
    root: &Path,
    prompt: &str,
    sample_unreferenced: bool,
) -> SavedFileCatalog {
    let mut available: Vec<(String, std::time::SystemTime)> = Vec::new();
    collect_saved_files(root, root, 0, &mut available);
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
        if image_extension(&name) {
            match crate::images::info(&path) {
                Ok(info) => {
                    analyzed.push(format!(
                        "{name} (image): {}x{} {}",
                        info.width, info.height, info.format
                    ));
                    measured_files += 1;
                }
                Err(error) => analyzed.push(format!("{name}: unreadable image ({error})")),
            }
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

/// Browser-facing DOM sanitizer: strips executable/metadata payloads that
/// scraping never needs while preserving the document structure, article
/// text, links, forms and metadata. Unlike `clean_html`, it keeps `<head>`
/// so canonical/base/meta links survive. Pure.
pub fn sanitize_dom_html(html: &str) -> String {
    const JUNK: &[&str] = &["script", "style", "noscript", "svg", "template"];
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

/// Stable URL identity for dedupe/grounding: resolve against the page base,
/// drop fragments, lowercase the authority, and collapse a trailing slash.
/// Query parameters are preserved because they can carry the item id.
pub fn canonical_url(value: &str, base: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    let joined = if value.starts_with("http://") || value.starts_with("https://") {
        value.to_string()
    } else if !base.trim().is_empty() {
        join_url(base, value)
    } else {
        value.to_string()
    };
    let without_fragment = joined.split('#').next().unwrap_or("").trim();
    let Some((scheme, rest)) = without_fragment.split_once("://") else {
        return without_fragment.to_string();
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    format!(
        "{}://{}{}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase(),
        path
    )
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
    engine.register_fn("extract_article", |html: &str| -> Map {
        extract_article(html, "")
    });
    engine.register_fn("extract_article", |html: &str, page_url: &str| -> Map {
        extract_article(html, page_url)
    });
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

/// Strong chrome tokens, matched as whole class/id tokens - never as
/// substrings. Substring matching was the Fiverr bug: a page wrapper named
/// `category-page` made every card look like a "category rail", so the
/// repeated card detector saw no items and the model was told the page was
/// all furniture. Broad words (`category`, `search`, `banner`, `header`)
/// are deliberately absent: they are content on real sites. Pure.
const CHROME_TOKENS: &[&str] = &[
    "nav",
    "navbar",
    "navigation",
    "menu",
    "submenu",
    "masthead",
    "sidebar",
    "breadcrumb",
    "breadcrumbs",
    "crumbs",
    "cookie",
    "cookies",
    "consent",
    "advert",
    "adverts",
    "ads",
    "pagination",
    "pager",
    "toolbar",
    "skip",
];

/// Class/id tokens that only mean chrome when paired with a site-level
/// qualifier (`site-header`, `page-footer`) or a rail/nav qualifier
/// (`category-rail`). This keeps `gig-header` (a card title) and
/// `category-page` (a content wrapper) from swallowing the listing. Pure.
fn is_chrome_compound(tokens: &[String]) -> bool {
    let has = |word: &str| tokens.iter().any(|token| token == word);
    let qualified = || {
        tokens.iter().any(|token| {
            matches!(
                token.as_str(),
                "site" | "page" | "global" | "app" | "main" | "top" | "bottom"
            )
        })
    };
    if (has("header") || has("footer")) && qualified() {
        return true;
    }
    if has("category") && (has("rail") || has("nav") || has("menu") || has("sidebar")) {
        return true;
    }
    if has("search") && (has("form") || has("bar") || has("box") || has("input")) {
        return true;
    }
    if (has("nav") || has("navigation") || has("menu")) && qualified() {
        return true;
    }
    false
}

/// True when a tag + class/id pair reads as site chrome. Takes plain
/// strings rather than scraper types: scraper re-exports `Element` as the
/// selector TRAIT, not the concrete struct. Whole class tokens are exact, so
/// a layout state like `flex-nav-expanded` is NOT navigation; only a class
/// that is exactly `nav`/`menu`/`sidebar` or a qualified compound
/// (`site-header`, `main-nav`, `category-rail`) is chrome. Pure.
fn is_chrome_markup(tag: &str, classes: &str, id: &str) -> bool {
    let name = tag.trim().to_ascii_lowercase();
    if ["nav", "header", "footer", "aside", "menu"].contains(&name.as_str()) {
        return true;
    }
    let class_tokens: Vec<String> = classes
        .split_whitespace()
        .map(|token| token.to_ascii_lowercase())
        .collect();
    if class_tokens
        .iter()
        .any(|token| CHROME_TOKENS.contains(&token.as_str()))
    {
        return true;
    }
    let id = id.trim().to_ascii_lowercase();
    if CHROME_TOKENS.contains(&id.as_str()) {
        return true;
    }
    // Only inspect plain, human-readable class/id names for compound chrome.
    // Tailwind arbitrary values (`min-h-[calc(100vh-var(--shreddit-header-
    // height))]`, `xs:[&.flex-sidebar]:...`) contain layout-state words like
    // "header"/"page"/"nav" but are not navigation. Skipping utility tokens
    // prevents one layout class from hiding the whole content tree.
    let mut tokens: Vec<String> = Vec::new();
    let utility_like =
        |token: &str| token.contains(['[', ']', '(', ')', ':', '/', '%', '#', '*', '&']);
    for token in classes.split_whitespace() {
        let token = token.to_ascii_lowercase();
        if utility_like(&token) {
            continue;
        }
        tokens.extend(
            token
                .split(|ch: char| !ch.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_string),
        );
    }
    if !utility_like(&id) {
        tokens.extend(
            id.split(|ch: char| !ch.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_string),
        );
    }
    is_chrome_compound(&tokens)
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
    let base = document_base_url(&document);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut detail: Vec<(Map, String)> = Vec::new();
    let mut section: Vec<Map> = Vec::new();
    let mut all: Vec<Map> = Vec::new();
    for (index, link) in document.select(&selector).take(1000).enumerate() {
        let href = link.value().attr("href").unwrap_or("").to_string();
        if !is_navigable_href(&href) {
            continue;
        }
        let key = canonical_url(&href, &base)
            .trim_end_matches('/')
            .to_string();
        if !seen.insert(key) {
            continue;
        }
        let map = element_map(&link);
        all.push(map.clone());
        if flags.get(index).copied().unwrap_or(false) {
            continue;
        }
        if href_path_segments(&href) >= 2 {
            let text = normalize_text(&el_text(&link));
            // Empty anchors (tracking pixels, icon-only pagers) and numbered
            // page controls are furniture, not item rows. The item answer is
            // never a blank or just "2".
            if text.is_empty() || text.chars().all(|ch| ch.is_ascii_digit()) {
                let last_segment = href
                    .split(['?', '#'])
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("");
                if last_segment.chars().all(|ch| ch.is_ascii_digit()) {
                    continue;
                }
            }
            detail.push((map, url_host(&canonical_url(&href, &base))));
        } else {
            section.push(map);
        }
    }
    // A page's own items normally share one host. When one host dominates the
    // detail links, drop an unrelated social/footer outlink that also happens
    // to have two path segments. Mixed-host listings (aggregators) are kept
    // because no host reaches the dominance threshold.
    if detail.len() >= 5 {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (_, host) in &detail {
            if !host.is_empty() {
                *counts.entry(host.clone()).or_default() += 1;
            }
        }
        if let Some((dominant, count)) = counts.into_iter().max_by_key(|(_, count)| *count) {
            if count * 4 >= detail.len() * 3 {
                detail.retain(|(_, host)| host.is_empty() || host == &dominant);
            }
        }
    }
    let detail: Vec<Map> = detail.into_iter().map(|(map, _)| map).collect();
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

/// A listing request is one where zero rows is suspicious rather than a valid
/// "no results" answer. Playback has no request text, so the structural page
/// signals (repeated cards, field coverage, challenge state) still decide.
fn request_wants_listing(request: &str) -> bool {
    let lowered = request.to_ascii_lowercase();
    [
        "extract",
        "scrape",
        "list ",
        "every card",
        "every post",
        "every product",
        "every result",
        "all cards",
        "all posts",
        "all products",
        "all results",
        "item",
        "topic",
        "thread",
        "headline",
        "rows",
        "table",
        "csv",
    ]
    .iter()
    .any(|phrase| lowered.contains(phrase))
}

/// An explicit "first/top/latest N" limit wins over the word "all": "all the
/// 10 topics" means those 10, not every link on a 68-item page. Pure.
fn explicit_item_limit(request: &str) -> Option<usize> {
    regex::Regex::new(r"(?i)\b(?:first|top|latest|last)\s+(\d{1,3})\b")
        .ok()?
        .captures(request)
        .and_then(|captures| captures.get(1))
        .and_then(|hit| hit.as_str().parse::<usize>().ok())
        .filter(|limit| *limit > 0)
}

/// The request explicitly asks for the whole collection, not a first/top slice.
/// This is what makes a one-row result from a page with many detail links a
/// contract violation rather than a valid subset.
fn request_wants_all_items(request: &str) -> bool {
    if explicit_item_limit(request).is_some() {
        return false;
    }
    let lowered = request.to_ascii_lowercase();
    [
        "all ",
        "all of",
        "each ",
        "every ",
        "entire ",
        "full list",
        "whole list",
        "complete list",
    ]
    .iter()
    .any(|phrase| lowered.contains(phrase))
}

fn request_wants_link_list(request: &str) -> bool {
    let lowered = request.to_ascii_lowercase();
    ["topic", "thread", "headline", "link"]
        .iter()
        .any(|word| lowered.contains(word))
        && ![
            "price", "rating", "review", "votes", "comments", "author", "poster", "seller",
        ]
        .iter()
        .any(|word| lowered.contains(word))
}

/// A genuine title+URL listing (topics, threads, headlines, links) is allowed
/// to be a flat map: every row is one item, not a card with price/author. The
/// guard still requires detail-shaped URLs so a page-wide navigation dump
/// cannot pass as a topic list.
fn link_list_urls_look_like_items(value: &serde_json::Value) -> bool {
    let Some((count, urls)) = output_row_urls(value) else {
        return false;
    };
    if count < 3 || urls.is_empty() {
        return false;
    }
    let detail = urls
        .iter()
        .filter(|url| href_path_segments(url) >= 2)
        .count();
    detail * 5 >= urls.len() * 4
}

fn output_row_urls(value: &serde_json::Value) -> Option<(usize, Vec<String>)> {
    let rows = value.as_array()?;
    if rows.iter().all(serde_json::Value::is_object) {
        let urls = rows
            .iter()
            .filter_map(|row| {
                ["url", "link", "href"].iter().find_map(|key| {
                    row.get(*key)
                        .and_then(serde_json::Value::as_str)
                        .map(str::trim)
                        .filter(|url| !url.is_empty())
                        .map(str::to_string)
                })
            })
            .collect();
        return Some((rows.len(), urls));
    }
    let (header, data) = table_from_output(value)?;
    let url_index = header.iter().position(|name| {
        let lower = name.to_ascii_lowercase();
        ["url", "link", "href"]
            .iter()
            .any(|word| lower.contains(word))
    })?;
    let urls = data
        .iter()
        .filter_map(|row| row.get(url_index))
        .map(|url| url.trim().to_string())
        .filter(|url| !url.is_empty())
        .collect();
    Some((data.len(), urls))
}

/// A listing request for "all/each/every" items must not silently collapse to
/// one row (the live Nairaland CSV failure), and must not answer a detail-rich
/// page with pagination/social/section links. Structural only; pages with no
/// detail links are untouched.
fn request_wants_detail_content(request: &str) -> bool {
    let lower = request.to_ascii_lowercase();
    ["content", "body", "post text", "article text", "full text"]
        .iter()
        .any(|word| lower.contains(word))
        && [
            "visit", "each", "detail", "topic", "article", "thread", "url",
        ]
        .iter()
        .any(|word| lower.contains(word))
}

fn text_result_problem(request: &str, output: &str) -> Option<String> {
    let request = request.to_ascii_lowercase();
    let search_task = [
        "search result",
        "scrape the results",
        "ai mode",
        "result page",
    ]
    .iter()
    .any(|word| request.contains(word));
    if !search_task {
        return None;
    }
    let lower = output.to_ascii_lowercase();
    if lower.contains("total results: 0")
        || lower.contains("total results:0")
        || lower.contains("no results found")
        || output.trim().chars().count() < 40
    {
        return Some(
            "the rendered search result is empty or only a header (e.g. Total results: 0). A 200 HTTP shell is not the answer: call browser_visit(url), read the rendered DOM, extract_article/readable text plus content_links, and fail honestly if the page still has no result."
                .to_string(),
        );
    }
    None
}

fn detail_content_problem(
    rows: &[&serde_json::Map<String, serde_json::Value>],
    request: &str,
) -> Option<String> {
    if !request_wants_detail_content(request) || rows.is_empty() {
        return None;
    }
    let content_key = ["content", "body", "post", "topic_content"]
        .iter()
        .find(|key| rows.iter().any(|row| row.get(**key).is_some()));
    let Some(content_key) = content_key else {
        return Some(
            "the request asks for each visited page's content, but no row has a content/body field. Visit each detail URL, call extract_article(html, url), and emit its content separately from the title."
                .to_string(),
        );
    };
    let mut bad = 0usize;
    let mut present = 0usize;
    for row in rows {
        let Some(content) = row.get(*content_key).and_then(|value| value.as_str()) else {
            bad += 1;
            continue;
        };
        let content = normalize_text(content);
        if content.is_empty() {
            bad += 1;
            continue;
        }
        present += 1;
        let title = ["title", "name", "topic", "headline"]
            .iter()
            .find_map(|key| row.get(*key).and_then(|value| value.as_str()))
            .map(normalize_text)
            .unwrap_or_default();
        if content.chars().count() < 20
            || (!title.is_empty() && content.eq_ignore_ascii_case(&title))
        {
            bad += 1;
        }
    }
    if present == 0 || bad * 2 >= rows.len() {
        return Some(
            "the output repeats the page title (or empty text) as the visited page's content. Content must be the article body read from the detail URL with extract_article(html, url), not the listing title. Re-visit each URL and emit the body, or fail honestly."
                .to_string(),
        );
    }
    None
}

fn listing_completeness_problem(
    value: &serde_json::Value,
    html: &str,
    request: &str,
) -> Option<String> {
    if !request_wants_listing(request) || !request_wants_all_items(request) {
        return None;
    }
    let expected = link_counts(html).content;
    if expected < 3 {
        return None;
    }
    let (count, urls) = output_row_urls(value)?;
    if let Some(limit) = explicit_item_limit(request) {
        if count >= limit {
            return None;
        }
    }
    if count < expected.div_ceil(2) {
        return Some(format!(
            "the request asks for ALL items, but the output has only {count} row(s) while the page has {expected} detail links. Do not stop after the first item: loop over the full repeated container / content_links and emit one row per item."
        ));
    }
    if !urls.is_empty() {
        let loose = urls
            .iter()
            .filter(|url| href_path_segments(url) < 2)
            .count();
        if loose * 3 >= urls.len() {
            return Some(format!(
                "the output contains {loose} of {} URLs that are section/menu/pager links, not detail items, while the page has {expected} detail links. Filter to the item URL shape and emit one row per actual item; do not return the page's navigation.",
                urls.len()
            ));
        }
    }
    None
}

/// Why a verified link result is furniture rather than an answer, or
/// `None` when it is acceptable.
///
/// The verdict is structural, never cosmetic: it fires only when the
/// draft swept every link on a page whose links are mostly navigation
/// chrome. A scoped script, a page with no chrome, or a request that
/// really is "every link" all pass — so a correct result is never
/// blocked, on any site. Pure, unit-tested.
#[allow(dead_code)]
pub fn link_result_problem(
    source: &str,
    request: &str,
    scope: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    link_result_problem_with_pages(source, request, scope, &[])
}

pub fn link_result_problem_with_pages(
    source: &str,
    request: &str,
    scope: &std::collections::BTreeMap<String, String>,
    captured_pages: &[String],
) -> Option<String> {
    if request_wants_every_link(request) || !is_unscoped_link_sweep(source) {
        return None;
    }
    // Judge the page the draft actually reads.
    let html = scope
        .values()
        .find(|value| value.contains('<'))
        .map(String::as_str)
        .or_else(|| {
            captured_pages
                .iter()
                .rev()
                .find(|value| value.contains('<'))
                .map(String::as_str)
        })?;
    if let Some(section) = rich_section(html) {
        return Some(format!(
            "your script returned EVERY link on the page, but this page is a listing with repeated item cards (`{}` x{}). The request asked for the page's items, so a link dump is not an answer.\nFix it structurally: loop over that card container (or the nearest repeated container the catalog names) and read each card's own title, seller/author, rating/count, price and URL. Do not return every anchor. Sample card: \"{}\"",
            section.signature, section.count, section.sample
        ));
    }
    let counts = link_counts(html);
    if !page_is_furniture_heavy(&counts) {
        return None;
    }
    Some(format!(
        "your script returned EVERY link on the page, but this page is mostly furniture: only {} of its {} links sit in the page's main content region (<main>/<article>), and {} more sit outside it in menus, sidebars, rails and footers. The request asked for the page's items, so this output is the site's furniture, not an answer.\nFix it structurally: either take the content links with `content_links(<variable>)`, or scope to the region that holds the items — e.g. `parse_html(<variable>, \"main a[href]\")`, `article a[href]`, `[itemprop] a[href]`, `tr td a[href]` — and read the fields from each match.",
        counts.in_main, counts.total, counts.outside_main
    ))
}

/// HTTP-first contract guard. `http_get` is the intended page-fetch primitive;
/// the browser exists only to capture transport context or as the final fetch
/// fallback. This guard rejects drafts that freeze credentials into source,
/// which is the one thing the design must never do. Pure; the authoring loop
/// turns a hit into one precise repair.
pub fn http_first_recipe_problem(prompt: &str, source: &str) -> Option<String> {
    let lower = source.to_ascii_lowercase();
    // A literal cookie/authorization header is always wrong: cookies belong to
    // the profile, are refreshed by browser_refresh_sniff, and are consumed by
    // http_get_sniffed/browser_fetch without ever entering the recipe.
    let secret_header = regex::Regex::new(
        r#"(?i)(?:"|')?(?:cookie|authorization)(?:"|')?\s*[:=]\s*(?:"|')[^"'\r\n]{8,}(?:"|')"#,
    )
    .ok()?;
    if secret_header.is_match(source)
        || lower.contains("cf_clearance=")
        || lower.contains("__cf_bm=")
        || lower.contains("authorization: bearer")
    {
        return Some(
            "the recipe hard-codes a cookie or authorization header. Never put secret values in source: call browser_refresh_sniff(url) to capture the browser's transport context in Rust, then http_get_sniffed(url). Use browser_fetch(url) only as the final fallback. The generated code must contain no cookie/header values."
                .to_string(),
        );
    }
    let prompt_lower = prompt.to_ascii_lowercase();
    let page_task = [
        "visit",
        "open ",
        "go to ",
        "navigate",
        "scrape",
        "page source",
        "website",
        "web page",
        "from page",
        "the page",
    ]
    .iter()
    .any(|needle| prompt_lower.contains(needle));
    if !page_task {
        return None;
    }
    let browser_explicit = [
        "browser",
        "rendered",
        "javascript",
        "spa",
        "interact",
        "click",
        "fill",
        "log in",
        "logged in",
    ]
    .iter()
    .any(|needle| prompt_lower.contains(needle));
    if !browser_explicit && source.contains("browser_visit(") && !source.contains("http_get(") {
        return Some(
            "ordinary page scraping must start with `http_get(url)` and parse `response.body`; use browser_visit only for an explicitly interactive/rendered task. Rewrite the fetch as the HTTP-first chain: http_get -> (on challenge) browser_refresh_sniff + http_get_sniffed -> browser_fetch final fallback."
                .to_string(),
        );
    }
    let rendered_search_source = source.contains("/search?")
        || source.contains("udm=50")
        || source.contains("sclient=gws-wiz");
    let rendered_search_request = rendered_search_source
        && ["result", "answer", "search", "scrape"]
            .iter()
            .any(|word| prompt_lower.contains(word));
    if rendered_search_request && source.contains("http_get(") && !source.contains("browser_visit(")
    {
        return Some(
            "this is a rendered search/AI result page. A raw HTTP 200 can be only the app shell. Keep the HTTP-first fetch for transport, then call browser_visit(url) and parse rendered.html when the article/content is empty or the page is a search/answer page. Do not trust a 200 shell or a guessed result selector."
                .to_string(),
        );
    }
    if source.contains("http_get(")
        && !source.contains("browser_refresh_sniff")
        && !source.contains("browser_fetch")
    {
        return Some(
            "the page recipe used http_get but has no fallback for a challenge/wrong page. Add: if (response.status >= 400 || is_challenge_page(html) || !expected) { browser_refresh_sniff(url); response = http_get_sniffed(url); html = response.body; } and a final browser_fetch(url) fallback. Never hard-code cookies or headers."
                .to_string(),
        );
    }
    None
}

pub(crate) fn unstable_selector_problem(source: &str) -> Option<String> {
    let Ok(pattern) = regex::Regex::new(
        r#"(?:parse_html|find_within|find_containing)\s*\(\s*[^,]+,\s*["']([^"']+)["']"#,
    ) else {
        return None;
    };
    for captures in pattern.captures_iter(source) {
        let selector = captures.get(1).map(|hit| hit.as_str()).unwrap_or("");
        let lower = selector.to_ascii_lowercase();
        if lower.contains("._") || lower.contains("#_") {
            return Some(format!(
                "your selector `{selector}` uses a generated/hashed class (names beginning with `_`), which is not stable and matched the wrong elements. Use the stable container shown under `repeated item sections` (for example `div.gig-card-layout`) or a structural selector such as `article`, `main ...`, `[data-testid=...]`, or `tr`."
            ));
        }
        for token in lower.split(['.', '#', ' ', '>', '+', '~', '[', ']', ':', ',']) {
            if token.len() >= 6
                && token.chars().all(|ch| ch.is_ascii_hexdigit())
                && token.chars().any(|ch| ch.is_ascii_alphabetic())
            {
                return Some(format!(
                    "your selector `{selector}` uses what looks like a build-hash class (`{token}`). Use the stable container from `repeated item sections` or a structural selector instead."
                ));
            }
        }
    }
    None
}

/// One repeated structural container on a listing page (for example
/// `div.gig-card-layout`). Counts and a short sample prove the shape without
/// dumping the page; the generation prompt uses this to choose a card
/// selector instead of falling back to every anchor.
#[derive(Debug, Clone)]
struct SectionInfo {
    signature: String,
    count: usize,
    links: usize,
    text: usize,
    sample: String,
}

/// A class token suitable for a selector hint. Skips generated/hashed tokens
/// (`_15macpw0`, `b487801`) because they are not stable across a deploy.
fn stable_class_token(element: &scraper::ElementRef<'_>) -> Option<String> {
    let classes: Vec<&str> = element.value().classes().collect();
    // A semantic token (`gig-card-layout`, `product-card`, `news-item`) is a
    // much stronger hint than the first utility class (`flex`, `grid`).
    classes
        .iter()
        .find(|token| semantic_token(token))
        .or_else(|| classes.iter().find(|token| stable_class_name(token)))
        .or_else(|| classes.iter().find(|token| !token.starts_with('_')))
        .map(|token| (*token).to_string())
}

/// Words that name an item container in real markup. Matched as whole
/// `-`/`_`-delimited components, never as substrings: `items-center` must not
/// look like an item, while `gig-card-layout` and `product_card` do.
fn semantic_token(token: &str) -> bool {
    const WORDS: &[&str] = &[
        "item",
        "card",
        "post",
        "product",
        "result",
        "article",
        "thread",
        "story",
        "entry",
        "listing",
        "job",
        "tweet",
        "video",
        "listing-card",
    ];
    token
        .to_ascii_lowercase()
        .split(['-', '_'])
        .any(|part| WORDS.contains(&part))
}

fn semantic_signature(element: &scraper::ElementRef<'_>) -> Option<String> {
    let tag = element.value().name().to_ascii_lowercase();
    // `data-testid` is usually a stable, intent-revealing hook
    // (`search-post-with-content-preview`, `product-card`). It survives CSS
    // refactors that rename utility classes.
    if let Some(testid) = element.value().attr("data-testid") {
        if semantic_token(testid) {
            return Some(format!(
                r#"{tag}[data-testid="{}"]"#,
                css_attr_value(testid)
            ));
        }
    }
    // Custom elements are semantic by construction (`shreddit-post`,
    // `product-card`); only accept a hyphenated tag that names an item.
    if tag.contains('-') && semantic_token(&tag) {
        return Some(tag);
    }
    if let Some(role) = element.value().attr("role") {
        if role.eq_ignore_ascii_case("article") || role.eq_ignore_ascii_case("listitem") {
            return Some(format!(r#"{tag}[role="{role}"]"#));
        }
    }
    None
}

fn css_attr_value(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Selector-shaped signature for a repeated section. Data attributes are
/// used when no stable class exists; bare tags are deliberately not enough
/// (otherwise every `<div>` on the page looks like a "card").
fn section_signature(element: &scraper::ElementRef<'_>) -> Option<String> {
    let tag = element.value().name().to_ascii_lowercase();
    if !matches!(
        tag.as_str(),
        "article" | "li" | "div" | "section" | "tr" | "ul" | "ol"
    ) && !tag.contains('-')
    {
        return None;
    }
    if let Some(signature) = semantic_signature(element) {
        return Some(signature);
    }
    if let Some(class) = stable_class_token(element) {
        return Some(format!("{tag}.{class}"));
    }
    if let Some((name, _)) = element
        .value()
        .attrs()
        .find(|(name, _)| name.starts_with("data-") && *name != "data-track-tag")
    {
        return Some(format!("{tag}[{name}]"));
    }
    // Semantic repeated elements are useful even without a class: an
    // article/list-item/table-row is already an item container. Bare `div`
    // is deliberately not enough (every layout wrapper would match).
    if matches!(tag.as_str(), "article" | "li" | "tr") {
        return Some(tag);
    }
    None
}

/// Repeated sections with a link and enough text to be an item, not a layout
/// wrapper. Pure; one tree pass, bounded output.
fn repeated_sections(html: &str) -> Vec<SectionInfo> {
    use std::collections::BTreeMap;
    let document = scraper::Html::parse_document(html);
    let mut stats: BTreeMap<String, SectionInfo> = BTreeMap::new();
    fn visit(
        node: &ego_tree::NodeRef<scraper::Node>,
        inside_chrome: bool,
        stats: &mut BTreeMap<String, SectionInfo>,
        ancestors: &mut Vec<String>,
    ) -> (usize, usize) {
        let value = node.value();
        if let Some(element) = value.as_element() {
            let classes = element.classes().collect::<Vec<_>>().join(" ");
            let chrome = inside_chrome
                || is_chrome_markup(element.name(), &classes, element.id().unwrap_or(""));
            if chrome {
                return (0, 0);
            }
            let element_ref = scraper::ElementRef::wrap(*node);
            let signature = element_ref
                .as_ref()
                .and_then(|element_ref| section_signature(element_ref));
            // A card often nests a same-class wrapper and card body
            // (`div.basic-gig-card > div.basic-gig-card`). Count the outer
            // container once; otherwise the catalog reports 16 items for 8
            // cards and a model can emit duplicate rows.
            let nested_duplicate = signature
                .as_ref()
                .is_some_and(|signature| ancestors.contains(signature));
            if let Some(signature) = &signature {
                ancestors.push(signature.clone());
            }
            let mut links = usize::from(
                element.name().eq_ignore_ascii_case("a") && element.attr("href").is_some(),
            );
            let mut text = 0;
            for child in node.children() {
                let (child_links, child_text) = visit(&child, false, stats, ancestors);
                links += child_links;
                text += child_text;
            }
            if let Some(signature) = signature {
                ancestors.pop();
                if !nested_duplicate && links > 0 && (10..=20_000).contains(&text) {
                    if let Some(element_ref) = element_ref {
                        let entry = stats
                            .entry(signature.clone())
                            .or_insert_with(|| SectionInfo {
                                signature,
                                count: 0,
                                links: 0,
                                text: 0,
                                sample: String::new(),
                            });
                        entry.count += 1;
                        entry.links += links;
                        entry.text += text;
                        if entry.sample.is_empty() {
                            entry.sample = el_text(&element_ref).chars().take(110).collect();
                        }
                    }
                }
            }
            return (links, text);
        }
        let mut links = 0;
        let mut text = 0;
        if let Some(text_node) = value.as_text() {
            text += text_node.text.chars().count();
        }
        for child in node.children() {
            let (child_links, child_text) = visit(&child, inside_chrome, stats, ancestors);
            links += child_links;
            text += child_text;
        }
        (links, text)
    }
    visit(&document.tree.root(), false, &mut stats, &mut Vec::new());
    let mut sections: Vec<SectionInfo> = stats
        .into_values()
        .filter(|section| section.count >= 3 && section.links >= section.count)
        .collect();
    sections.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.links.cmp(&a.links))
            .then_with(|| b.text.cmp(&a.text))
    });
    sections.truncate(6);
    sections
}

/// Model-facing evidence: which containers repeat and how rich each one is.
/// Pure; no page content beyond a short sample.
pub fn page_section_catalog(html: &str) -> Option<String> {
    let state = page_state_problem(html);
    let mut entries: Vec<String> = Vec::new();
    let mut best: Option<String> = None;
    if let Some((selector, count, sample)) = best_item_candidate(html) {
        entries.push(format!(
            "{selector} x{count} (best item container, sample: \"{sample}\")"
        ));
        best = Some(selector);
    }
    for section in repeated_sections(html) {
        if entries.len() >= 5 {
            break;
        }
        if section.count < 3 || section.text / section.count < 40 {
            continue;
        }
        if best.as_deref() == Some(section.signature.as_str()) {
            continue;
        }
        entries.push(format!(
            "{} x{} (avg {} links, sample: \"{}\")",
            section.signature,
            section.count,
            section.links / section.count.max(1),
            section.sample
        ));
    }
    let mut catalog = if entries.is_empty() {
        String::new()
    } else {
        format!("repeated item sections: {}", entries.join(" | "))
    };
    if let Some(state) = state {
        if !catalog.is_empty() {
            catalog.push('\n');
        }
        catalog.push_str(&format!("PAGE STATE: {state}"));
    }
    (!catalog.is_empty()).then_some(catalog)
}

const PAGE_EVIDENCE_MAX_CHARS: usize = 12_000;

fn visible_text_under(node: &ego_tree::NodeRef<scraper::Node>, out: &mut String) {
    let value = node.value();
    if let Some(element) = value.as_element() {
        if matches!(
            element.name(),
            "script" | "style" | "noscript" | "template" | "svg"
        ) {
            return;
        }
        if matches!(
            element.name(),
            "p" | "div" | "li" | "tr" | "br" | "section" | "article"
        ) && !out.ends_with('\n')
        {
            out.push('\n');
        }
    }
    if let Some(text) = value.as_text() {
        out.push_str(&text.text);
    }
    for child in node.children() {
        visible_text_under(&child, out);
    }
}

/// Model-facing evidence of the ACTUAL page, not just its shape. Bounded to
/// visible text plus a few real item samples so the authoring model can
/// distinguish category blurbs from the requested rows before it writes a
/// selector. No scripts, form values, cookies, headers, or full HTML.
pub fn page_evidence(html: &str, page_url: &str) -> String {
    let document = scraper::Html::parse_document(html);
    let mut out = String::new();
    out.push_str(&format!("URL: {page_url}\n"));
    if let Ok(selector) = scraper::Selector::parse("title") {
        if let Some(title) = document.select(&selector).next() {
            out.push_str(&format!(
                "Title: {}\n",
                truncate_for_prompt(&normalize_text(&el_text(&title)), 160)
            ));
        }
    }
    let main = scraper::Selector::parse("main, [role='main'], article").ok();
    out.push_str(&format!(
        "Main landmark: {}\n",
        if main
            .as_ref()
            .is_some_and(|selector| document.select(selector).next().is_some())
        {
            "yes"
        } else {
            "no"
        }
    ));
    let target = main
        .as_ref()
        .and_then(|selector| document.select(selector).next())
        .or_else(|| {
            document
                .select(&scraper::Selector::parse("body").ok()?)
                .next()
        });
    let mut visible = String::new();
    if let Some(body) = target.as_ref() {
        for child in body.children() {
            visible_text_under(&child, &mut visible);
        }
    }
    let visible = normalize_text(&visible);
    out.push_str("Visible text sample:\n");
    out.push_str(&truncate_for_prompt(&visible, 5_500));
    out.push('\n');
    if let Ok(selector) = scraper::Selector::parse("h1, h2, h3") {
        let headings: Vec<String> = document
            .select(&selector)
            .take(8)
            .map(|heading| {
                format!(
                    "{}: {}",
                    heading.value().name(),
                    truncate_for_prompt(&normalize_text(&el_text(&heading)), 120)
                )
            })
            .collect();
        if !headings.is_empty() {
            out.push_str(&format!("Headings: {}\n", headings.join(" | ")));
        }
    }
    let sections = repeated_sections(html);
    let best_section = best_item_candidate(html);
    if best_section.is_some() || !sections.is_empty() {
        out.push_str("Candidate repeated sections (check whether these samples are real items):\n");
    }
    if let Some((selector, count, _)) = best_section {
        if let Ok(parsed) = scraper::Selector::parse(&selector) {
            let samples: Vec<String> = document
                .select(&parsed)
                .take(2)
                .map(|element| {
                    let title = item_title(&element).unwrap_or_default();
                    let url = item_url(&element, &title, page_url);
                    let text = truncate_for_prompt(&normalize_text(&el_text(&element)), 180);
                    format!("title=\"{title}\" href=\"{url}\" text=\"{text}\"")
                })
                .collect();
            out.push_str(&format!(
                "- best {selector} x{count} | {}\n",
                samples.join(" || ")
            ));
        }
    }
    if !sections.is_empty() {
        for section in sections.into_iter().take(4) {
            let Ok(selector) = scraper::Selector::parse(&section.signature) else {
                continue;
            };
            let samples: Vec<String> = document
                .select(&selector)
                .take(2)
                .map(|element| {
                    let title = item_title(&element).unwrap_or_default();
                    let url = item_url(&element, &title, page_url);
                    let text = truncate_for_prompt(&normalize_text(&el_text(&element)), 180);
                    format!("title=\"{title}\" href=\"{url}\" text=\"{text}\"")
                })
                .collect();
            out.push_str(&format!(
                "- {} x{} | {}\n",
                section.signature,
                section.count,
                samples.join(" || ")
            ));
        }
    }
    if let Ok(selector) = scraper::Selector::parse("a[href]") {
        let mut shapes: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for anchor in document.select(&selector).take(600) {
            let href = anchor.value().attr("href").unwrap_or("").trim();
            if is_navigable_href(href) {
                *shapes.entry(url_shape(href)).or_default() += 1;
            }
        }
        let mut shapes: Vec<(String, usize)> = shapes.into_iter().collect();
        shapes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        if !shapes.is_empty() {
            out.push_str(&format!(
                "Link shapes: {}\n",
                shapes
                    .into_iter()
                    .take(8)
                    .map(|(shape, count)| format!("{shape} x{count}"))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
        }
    }
    if let Ok(selector) = scraper::Selector::parse("table") {
        for table in document.select(&selector).take(2) {
            let headers: Vec<String> = table
                .select(&scraper::Selector::parse("th").expect("static selector"))
                .take(8)
                .map(|cell| truncate_for_prompt(&normalize_text(&el_text(&cell)), 60))
                .collect();
            let rows: Vec<String> = table
                .select(&scraper::Selector::parse("tr").expect("static selector"))
                .skip(1)
                .take(2)
                .map(|row| {
                    row.select(&scraper::Selector::parse("td").expect("static selector"))
                        .take(6)
                        .map(|cell| truncate_for_prompt(&normalize_text(&el_text(&cell)), 80))
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .collect();
            if !headers.is_empty() || !rows.is_empty() {
                out.push_str(&format!(
                    "Table: headers=[{}] rows=[{}]\n",
                    headers.join(" | "),
                    rows.join(" || ")
                ));
            }
        }
    }
    if let Some(state) = page_state_problem(html) {
        out.push_str(&format!("PAGE STATE: {state}\n"));
    }
    truncate_for_prompt(&out, PAGE_EVIDENCE_MAX_CHARS)
}

/// True when the page has card-like repeats with at least two links each -
/// the structural signal that a flat link list is not the item answer.
fn rich_section(html: &str) -> Option<SectionInfo> {
    if let Some((signature, count, sample)) = best_item_candidate(html) {
        return Some(SectionInfo {
            signature,
            count,
            links: count,
            text: count * 120,
            sample,
        });
    }
    repeated_sections(html).into_iter().find(|section| {
        // A whole card can be one link (image/title wrapped together), so
        // requiring two links per item wrongly classified those listings as
        // furniture. Rich repeated text is the stronger signal.
        section.count >= 3 && section.links >= section.count && section.text >= section.count * 80
    })
}

/// HTML for each card in the strongest repeated section. Grounding a row
/// against a card (not the whole page) proves that its title, price, author
/// and URL belong together. Bounded to the visible set.
fn section_regions(html: &str) -> Vec<String> {
    let Some(section) = rich_section(html) else {
        return Vec::new();
    };
    let Ok(selector) = scraper::Selector::parse(&section.signature) else {
        return Vec::new();
    };
    let document = scraper::Html::parse_document(html);
    document
        .select(&selector)
        .take(200)
        .map(|element| element.html())
        .collect()
}

// --- generic item extraction -------------------------------------------------
// A deterministic local reader for listing pages. The model does not have to
// guess a card class or hand-write a five-selector recipe: `extract_items`
// finds the strongest repeated container and reads its common fields. This is
// intentionally conservative (only values actually present on the card), so
// it works across shops, marketplaces, forums and directories without a
// site-specific rule.

fn first_text_under(element: &scraper::ElementRef<'_>, selector: &str) -> Option<String> {
    let selector = scraper::Selector::parse(selector).ok()?;
    element.select(&selector).find_map(|candidate| {
        let text = normalize_text(&el_text(&candidate));
        (!text.is_empty()).then_some(text)
    })
}

fn first_attr_under(
    element: &scraper::ElementRef<'_>,
    selector: &str,
    attr: &str,
) -> Option<String> {
    let selector = scraper::Selector::parse(selector).ok()?;
    element
        .select(&selector)
        .find_map(|candidate| candidate.value().attr(attr))
        .map(normalize_text)
        .filter(|text| !text.is_empty())
}

fn price_in_text(text: &str) -> Option<String> {
    let pattern = regex::Regex::new(
        r"(?i)(?:US\s*\$|NGN|USD|EUR|GBP|[$€£₦])\s*\d[\d,.]*|\b\d[\d,.]*\s*(?:USD|NGN|EUR|GBP)\b",
    )
    .ok()?;
    pattern.find(text).map(|hit| normalize_text(hit.as_str()))
}

fn rating_in_text(text: &str) -> Option<String> {
    let pattern = regex::Regex::new(
        r"(?i)(?:stars?|rating)\s*[: ]*([0-5](?:[.,]\d)?)|([0-5](?:[.,]\d)?)\s*(?:stars?|rating)",
    )
    .ok()?;
    if let Some(captures) = pattern.captures(text) {
        let value = captures
            .get(1)
            .or_else(|| captures.get(2))
            .map(|hit| hit.as_str())?;
        return Some(value.replace(',', "."));
    }
    let loose = regex::Regex::new(r"\b[0-5][.,]\d\b").ok()?;
    loose
        .find(text)
        .map(|hit| normalize_text(hit.as_str()).replace(',', "."))
}

fn review_count_in_text(text: &str) -> Option<String> {
    let parenthesized = regex::Regex::new(r"\(\s*([\d,.]+)\s*\)").ok()?;
    if let Some(captures) = parenthesized.captures(text) {
        return captures.get(1).map(|hit| normalize_text(hit.as_str()));
    }
    let labelled = regex::Regex::new(r"(?i)([\d,.]+)\s*(?:reviews?|ratings?)").ok()?;
    if let Some(captures) = labelled.captures(text) {
        return captures.get(1).map(|hit| normalize_text(hit.as_str()));
    }
    // A dedicated count element often contains only the number, e.g.
    // Fiverr's <span class="rating-count-number">72</span>.
    let bare = regex::Regex::new(r"^[\d,.]+$").ok()?;
    bare.is_match(text.trim()).then(|| text.trim().to_string())
}

const VOTE_LABELS: &[&str] = &["votes", "vote", "points", "upvotes", "upvote", "score"];
const COMMENT_LABELS: &[&str] = &[
    "comments",
    "comment",
    "replies",
    "reply",
    "responses",
    "response",
];

/// A count as the page displays it ("10", "1.2k", "3,456"). Suffixes are kept
/// because the exact text is what the grounding gate can prove came from the
/// page; `to_number` handles comma forms when a script needs arithmetic.
fn clean_count(value: &str) -> Option<String> {
    let pattern = regex::Regex::new(r"(?i)\d[\d,.]*\s*[kmb]?").ok()?;
    pattern
        .find(value)
        .map(|hit| normalize_text(hit.as_str()))
        .filter(|text| !text.is_empty())
}

/// "10 votes", "1.2k points", "Comments: 21" -> the count. Labels are the
/// generic vocabulary of feeds and forums, never a site name.
fn labelled_count(text: &str, labels: &[&str]) -> Option<String> {
    let alternation = labels.join("|");
    let after =
        regex::Regex::new(&format!(r"(?i)(\d[\d,.]*\s*[kmb]?)\s*(?:{alternation})\b")).ok()?;
    if let Some(captures) = after.captures(text) {
        return captures.get(1).map(|hit| normalize_text(hit.as_str()));
    }
    let before = regex::Regex::new(&format!(
        r"(?i)(?:{alternation})\s*[:=]?\s*(\d[\d,.]*\s*[kmb]?)"
    ))
    .ok()?;
    before
        .captures(text)
        .and_then(|captures| captures.get(1))
        .map(|hit| normalize_text(hit.as_str()))
}

fn first_attr_any(
    element: &scraper::ElementRef<'_>,
    selector: &str,
    attrs: &[&str],
) -> Option<String> {
    for attr in attrs {
        if let Some(value) = element.value().attr(attr) {
            let text = normalize_text(value);
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    let selector = scraper::Selector::parse(selector).ok()?;
    element
        .select(&selector)
        .find_map(|candidate| attrs.iter().find_map(|attr| candidate.value().attr(attr)))
        .map(normalize_text)
        .filter(|text| !text.is_empty())
}

fn title_anchor_text(element: &scraper::ElementRef<'_>) -> Option<String> {
    let selector = scraper::Selector::parse("a[href]").ok()?;
    let mut best: Option<(isize, String)> = None;
    for anchor in element.select(&selector) {
        let href = anchor.value().attr("href").unwrap_or("").trim();
        if !is_navigable_href(href) {
            continue;
        }
        let text = normalize_text(&el_text(&anchor));
        let len = text.chars().count();
        if !(4..=300).contains(&len)
            || text.contains("class=")
            || text.eq_ignore_ascii_case("read more")
            || text.eq_ignore_ascii_case("view more")
        {
            continue;
        }
        let in_heading = anchor
            .parent()
            .and_then(|parent| parent.value().as_element())
            .is_some_and(|parent| {
                let name = parent.name().to_ascii_lowercase();
                name.len() == 2 && name.starts_with('h')
            });
        let mut score = 0isize;
        if href_path_segments(href) >= 2 {
            score += 30;
        }
        if in_heading {
            score += 50;
        }
        if anchor.value().attr("title").is_some() {
            score += 15;
        }
        if len <= 160 {
            score += 10;
        }
        if len > 200 {
            score -= 40;
        }
        if len > 80 && text.ends_with('.') {
            score -= 20;
        }
        if best.as_ref().is_none_or(|(current, _)| score > *current) {
            best = Some((score, text));
        }
    }
    best.map(|(_, text)| text)
}

fn item_title(element: &scraper::ElementRef<'_>) -> Option<String> {
    let mut title = first_text_under(
        element,
        "h1, h2, h3, h4, h5, h6, [itemprop='name'], [data-testid*='title'], [class*='title'], [class~='name'], [class*='product-name'], [class*='item-name'], [class*='headline'], [class*='subject']",
    )
    .or_else(|| first_attr_under(element, "[itemprop='name']", "content"))
    .or_else(|| first_attr_under(element, "[data-testid*='title']", "aria-label"))
    .or_else(|| first_attr_under(element, "a[title]", "title"));
    if title
        .as_deref()
        .is_none_or(|text| text.len() < 3 || text.len() > 300)
    {
        title = title_anchor_text(element);
    }
    title
}

fn item_url(element: &scraper::ElementRef<'_>, title: &str, base: &str) -> String {
    let mut best = String::new();
    let mut best_score = 0usize;
    if let Ok(anchor_selector) = scraper::Selector::parse("a[href]") {
        for anchor in element.select(&anchor_selector) {
            let href = anchor.value().attr("href").unwrap_or("").trim();
            if !is_navigable_href(href) {
                continue;
            }
            let text = normalize_text(&el_text(&anchor));
            let mut score = href_path_segments(href) * 10;
            if !title.is_empty() && text == title {
                score += 100;
            }
            if anchor
                .value()
                .attr("data-testid")
                .is_some_and(|testid| testid.to_ascii_lowercase().contains("title"))
            {
                score += 200;
            }
            let in_heading = anchor
                .parent()
                .and_then(|parent| parent.value().as_element())
                .is_some_and(|parent| {
                    let name = parent.name().to_ascii_lowercase();
                    name.len() == 2 && name.starts_with('h')
                });
            if in_heading {
                score += 50;
            }
            if score > best_score {
                best_score = score;
                best = href.to_string();
            }
        }
    }
    if best.is_empty() {
        for attr in [
            "permalink",
            "data-permalink",
            "data-url",
            "data-href",
            "contenturl",
            "data-content-url",
        ] {
            if let Some(value) = element.value().attr(attr) {
                let value = value.trim();
                if is_navigable_href(value) {
                    best = value.to_string();
                    break;
                }
            }
        }
    }
    if best.is_empty() {
        best
    } else {
        canonical_url(&best, base)
    }
}

fn looks_like_date(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if ["ago", "today", "yesterday", "just now", "last "]
        .iter()
        .any(|word| lower.contains(word))
    {
        return true;
    }
    let digits = lower.chars().filter(char::is_ascii_digit).count();
    if lower.chars().all(|ch| ch.is_ascii_digit()) && (digits == 10 || digits == 13) {
        return true;
    }
    let has_year = regex::Regex::new(r"\b(19|20)\d{2}\b")
        .ok()
        .is_some_and(|pattern| pattern.is_match(&lower));
    has_year && (lower.contains('-') || lower.contains('/') || lower.contains('t'))
}

fn item_date(element: &scraper::ElementRef<'_>) -> Option<String> {
    if let Ok(selector) = scraper::Selector::parse("time[datetime]") {
        if let Some(candidate) = element.select(&selector).next() {
            if let Some(value) = candidate.value().attr("datetime") {
                let value = normalize_text(value);
                if !value.is_empty() {
                    return Some(value);
                }
            }
        }
    }
    if let Some(value) = first_attr_any(
        element,
        "[datetime], [data-date], [data-published], [data-created], [data-timestamp], [data-created-timestamp], [created-timestamp], [ts], [published]",
        &[
            "datetime",
            "data-date",
            "data-published",
            "data-created",
            "data-timestamp",
            "data-created-timestamp",
            "created-timestamp",
            "ts",
            "published",
        ],
    ) {
        if looks_like_date(&value) {
            return Some(value);
        }
    }
    first_text_under(
        element,
        "time, [class*='date'], [class*='timeago'], [class*='timestamp'], [class*='created']",
    )
    .filter(|text| looks_like_date(text))
}

fn votes_in_item(element: &scraper::ElementRef<'_>, card_text: &str) -> Option<String> {
    first_attr_any(
        element,
        "[score], [data-score], [data-votes], [data-upvotes], [data-points], [itemprop='upvoteCount']",
        &[
            "score",
            "data-score",
            "data-votes",
            "data-upvotes",
            "data-points",
            "content",
            "value",
        ],
    )
    .and_then(|text| clean_count(&text))
    .or_else(|| {
        first_text_under(
            element,
            "[data-testid*='vote'], [class*='vote'], [data-testid*='score'], [class*='score'], [class*='points']",
        )
        .and_then(|text| clean_count(&text).or_else(|| labelled_count(&text, VOTE_LABELS)))
    })
    .or_else(|| labelled_count(card_text, VOTE_LABELS))
}

fn comments_in_item(element: &scraper::ElementRef<'_>, card_text: &str) -> Option<String> {
    first_attr_any(
        element,
        "[comment-count], [data-comment-count], [data-comments], [data-comments-count], [itemprop='commentCount']",
        &[
            "comment-count",
            "data-comment-count",
            "data-comments",
            "data-comments-count",
            "content",
            "value",
        ],
    )
    .and_then(|text| clean_count(&text))
    .or_else(|| {
        first_text_under(
            element,
            "[data-testid*='comment'], [class*='comment'], [data-testid*='repl'], [class*='repl']",
        )
        .and_then(|text| clean_count(&text).or_else(|| labelled_count(&text, COMMENT_LABELS)))
    })
    .or_else(|| labelled_count(card_text, COMMENT_LABELS))
}

fn author_in_item(element: &scraper::ElementRef<'_>, title: &str) -> Option<String> {
    first_text_under(
        element,
        "[rel='author'], [itemprop='author'], [data-testid*='author'], [class*='author'], [class*='username'], [class*='user-name'], a[href*='/user/'], a[href*='/u/'], a[href*='/profile/']",
    )
    .filter(|text| text != title && text.len() <= 80)
}

/// A profile/author link is structural evidence of a person or seller, not a
/// site rule: marketplaces, directories and forums all link the owner of an
/// item. This keeps `name`/`seller` working when the card has no class named
/// "seller" (profile/company links are the structural evidence).
fn profile_name_in_item(element: &scraper::ElementRef<'_>, title: &str) -> Option<String> {
    let selector = scraper::Selector::parse("a[href]").ok()?;
    let mut best: Option<(usize, String)> = None;
    for anchor in element.select(&selector) {
        let href = anchor
            .value()
            .attr("href")
            .unwrap_or("")
            .to_ascii_lowercase();
        let weight = if href.contains("/profile") || href.contains("/company/") {
            4
        } else if href.contains("/seller/")
            || href.contains("/shop/")
            || href.contains("/store/")
            || href.contains("/user/")
            || href.contains("/u/")
        {
            3
        } else if href.contains("/@") || href.contains("/member/") || href.contains("/author/") {
            2
        } else {
            continue;
        };
        let text = normalize_text(&el_text(&anchor));
        let len = text.chars().count();
        if !(2..=80).contains(&len)
            || text == title
            || text.eq_ignore_ascii_case("view profile")
            || text.chars().all(|ch| ch.is_ascii_digit())
        {
            continue;
        }
        if best.as_ref().is_none_or(|(current, _)| weight > *current) {
            best = Some((weight, text));
        }
    }
    best.map(|(_, text)| text)
}

fn longest_anchor_text(element: &scraper::ElementRef<'_>, title: &str) -> Option<String> {
    let selector = scraper::Selector::parse("a[href]").ok()?;
    element
        .select(&selector)
        .map(|anchor| normalize_text(&el_text(&anchor)))
        .filter(|text| {
            text != title && text.len() >= 20 && text.len() <= 500 && price_in_text(text).is_none()
        })
        .max_by_key(String::len)
}

/// Commerce cards without a recognisable profile URL still expose an owner
/// as a short, non-title anchor. Structural fallback only; non-commerce cards
/// never use it for `name`.
fn owner_anchor_in_item(element: &scraper::ElementRef<'_>, title: &str) -> Option<String> {
    let selector = scraper::Selector::parse("a[href]").ok()?;
    for anchor in element.select(&selector) {
        let text = normalize_text(&el_text(&anchor));
        let len = text.chars().count();
        if !(2..=80).contains(&len)
            || text == title
            || text.chars().all(|ch| ch.is_ascii_digit())
            || price_in_text(&text).is_some()
            || text.eq_ignore_ascii_case("view profile")
            || text.eq_ignore_ascii_case("message")
        {
            continue;
        }
        return Some(text);
    }
    None
}

fn item_fields(element: &scraper::ElementRef<'_>, base: &str) -> Map {
    let mut item = Map::new();
    let title = item_title(element).unwrap_or_default();
    let url = item_url(element, &title, base);
    let card_text = normalize_text(&el_text(element));

    let price = first_attr_under(
        element,
        "[itemprop='price'], [data-price], [class*='price']",
        "content",
    )
    .and_then(|text| price_in_text(&text))
    .or_else(|| {
        first_text_under(
            element,
            "[itemprop='price'], [data-price], [class*='price']",
        )
    })
    .and_then(|text| price_in_text(&text))
    .or_else(|| price_in_text(&card_text));

    let rating = first_attr_under(
        element,
        "[itemprop='ratingValue'], [data-rating], [class*='rating'], [class*='star']",
        "content",
    )
    .and_then(|text| rating_in_text(&text))
    .or_else(|| {
        first_text_under(
            element,
            "[itemprop='ratingValue'], [data-rating], [class*='rating'], [class*='star']",
        )
        .and_then(|text| rating_in_text(&text))
    })
    .or_else(|| rating_in_text(&card_text));

    let review_count = first_attr_under(
        element,
        "[itemprop='reviewCount'], [data-review-count], [class*='review-count'], [class*='ratings-count'], [class*='rating-count'], [class*='review'], [class*='count']",
        "content",
    )
    .and_then(|text| review_count_in_text(&text))
    .or_else(|| {
        first_text_under(
            element,
            "[itemprop='reviewCount'], [data-review-count], [class*='review-count'], [class*='ratings-count'], [class*='rating-count'], [class*='review'], [class*='count']",
        )
        .and_then(|text| review_count_in_text(&text))
    })
    .or_else(|| review_count_in_text(&card_text));

    let description = first_text_under(
        element,
        "[itemprop='description'], [data-testid*='description'], [class*='description'], [class*='desc'], [class*='snippet'], [class*='excerpt'], [class*='summary'], p",
    )
    .filter(|text| {
        text != &title
            && text.len() >= 20
            && price_in_text(text).is_none()
            && !text.eq_ignore_ascii_case("top rated")
            && !text.eq_ignore_ascii_case("level 2")
    })
    .or_else(|| longest_anchor_text(element, &title));

    let commerce_card = price.is_some() || rating.is_some() || review_count.is_some();
    let seller = first_text_under(
        element,
        "[class*='seller'], [class*='author'], [class*='username'], [class*='vendor'], [data-testid*='seller']",
    )
    .or_else(|| profile_name_in_item(element, &title))
    .or_else(|| {
        commerce_card
            .then(|| owner_anchor_in_item(element, &title))
            .flatten()
    })
    .filter(|text| text != &title);
    let author = author_in_item(element, &title).or_else(|| seller.clone());
    // `name` is a display alias, not "whatever link exists". Only commerce
    // cards (price/rating/review evidence) use the seller/author; forum and
    // news listings use their own title, so a poster never becomes the topic.
    let name = if commerce_card {
        seller
            .clone()
            .or_else(|| author.clone())
            .unwrap_or_else(|| title.clone())
    } else {
        title.clone()
    };
    let image = first_attr_under(element, "img[src]", "src");
    let votes = votes_in_item(element, &card_text);
    let comments = comments_in_item(element, &card_text);
    let date = item_date(element);

    for (key, value) in [
        ("title", title),
        ("name", name),
        ("url", url),
        ("description", description.unwrap_or_default()),
        ("price", price.unwrap_or_default()),
        ("rating", rating.unwrap_or_default()),
        ("review_count", review_count.unwrap_or_default()),
        ("seller", seller.unwrap_or_default()),
        ("image", image.unwrap_or_default()),
        ("votes", votes.clone().unwrap_or_default()),
        ("comments", comments.clone().unwrap_or_default()),
        ("date", date.clone().unwrap_or_default()),
        ("author", author.unwrap_or_default()),
        // Stable aliases so a script never has to guess a field name.
        ("score", votes.clone().unwrap_or_default()),
        ("upvotes", votes.unwrap_or_default()),
        ("comment_count", comments.unwrap_or_default()),
        ("date_posted", date.clone().unwrap_or_default()),
        ("posted", date.unwrap_or_default()),
    ] {
        item.insert(ident(key), Dynamic::from(value));
    }
    item
}

struct CandidateScore {
    selector: String,
    count: usize,
    quality: usize,
    score: isize,
    sample: String,
}

fn element_is_chrome(element: &scraper::ElementRef<'_>) -> bool {
    let classes = element.value().classes().collect::<Vec<_>>().join(" ");
    if is_chrome_markup(
        element.value().name(),
        &classes,
        element.value().id().unwrap_or(""),
    ) {
        return true;
    }
    element.ancestors().any(|node| {
        node.value().as_element().is_some_and(|ancestor| {
            let classes = ancestor.classes().collect::<Vec<_>>().join(" ");
            is_chrome_markup(ancestor.name(), &classes, ancestor.id().unwrap_or(""))
        })
    })
}

fn dynamic_candidate_selectors(document: &scraper::Html) -> Vec<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for node in document.tree.nodes() {
        let Some(element) = node.value().as_element() else {
            continue;
        };
        let tag = element.name().to_ascii_lowercase();
        if tag.contains('-') && semantic_token(&tag) {
            *counts.entry(tag.clone()).or_default() += 1;
        }
        if let Some(testid) = element.attr("data-testid") {
            if semantic_token(testid) {
                *counts
                    .entry(format!(
                        r#"{tag}[data-testid="{}"]"#,
                        css_attr_value(testid)
                    ))
                    .or_default() += 1;
            }
        }
        if let Some(role) = element.attr("role") {
            if role.eq_ignore_ascii_case("article") || role.eq_ignore_ascii_case("listitem") {
                *counts
                    .entry(format!(r#"{tag}[role="{role}"]"#))
                    .or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .filter(|(_, count)| (3..=200).contains(count))
        .map(|(selector, _)| selector)
        .collect()
}

fn candidate_selectors(html: &str, document: &scraper::Html) -> Vec<String> {
    let mut selectors: Vec<String> = repeated_sections(html)
        .into_iter()
        .map(|section| section.signature)
        .collect();
    selectors.extend(dynamic_candidate_selectors(document));
    for selector in [
        "article",
        "main article",
        "[role='article']",
        "[role='listitem']",
        "main li",
        "li",
        "table tbody tr",
        "tr",
    ] {
        selectors.push(selector.to_string());
    }
    selectors.sort();
    selectors.dedup();
    selectors.truncate(80);
    selectors
}

fn evaluate_candidate(document: &scraper::Html, selector: &str) -> Option<CandidateScore> {
    let parsed = scraper::Selector::parse(selector).ok()?;
    let mut matches = 0usize;
    let mut quality = 0usize;
    let mut detail = 0usize;
    let mut dated = 0usize;
    let mut counted = 0usize;
    let mut text_total = 0usize;
    let mut sample = String::new();

    for element in document.select(&parsed) {
        if matches >= 220 {
            return None;
        }
        if element_is_chrome(&element) {
            continue;
        }
        matches += 1;
        let text = normalize_text(&el_text(&element));
        text_total += text.chars().count().min(2_000);

        let title = item_title(&element).unwrap_or_default();
        let title_len = title.chars().count();
        let url = item_url(&element, &title, "");
        let has_detail = href_path_segments(&url) >= 2 || url.contains('?');
        let has_date = item_date(&element).is_some();
        let has_count = votes_in_item(&element, &text).is_some()
            || comments_in_item(&element, &text).is_some()
            || price_in_text(&text).is_some()
            || rating_in_text(&text).is_some()
            || review_count_in_text(&text).is_some();
        let rich = has_detail || has_date || has_count || text.chars().count() >= 120;
        let has_title = (4..=300).contains(&title_len) && rich && has_detail;
        if has_title {
            quality += 1;
        }
        if has_detail {
            detail += 1;
        }
        if has_date {
            dated += 1;
        }
        if has_count {
            counted += 1;
        }
        if sample.is_empty() && has_title {
            sample = text.chars().take(110).collect();
        }
    }

    if !(3..=200).contains(&matches) || quality < 3 {
        return None;
    }
    // Precision gate: a broad utility class like `div.flex` also wraps many
    // nested non-item nodes. Prefer the narrow container where most matches
    // are actual items; otherwise 40 nested wrappers can outrank 7 posts.
    if quality * 2 < matches {
        return None;
    }
    let average_text = text_total / matches;
    let non_items = matches.saturating_sub(quality) as isize;
    let score = quality as isize * 200
        + detail as isize * 25
        + dated as isize * 15
        + counted as isize * 15
        + average_text.min(200) as isize
        - non_items * 40;
    Some(CandidateScore {
        selector: selector.to_string(),
        count: matches,
        quality,
        score,
        sample,
    })
}

/// The best repeated item container for a page, chosen from the actual item
/// signals (title-like link, detail URL, date, counts) rather than a class
/// name. A sort/filter rail has short labels and same-path query links, so it
/// never outranks real cards/posts even when it repeats more often.
fn best_item_candidate(html: &str) -> Option<(String, usize, String)> {
    let document = scraper::Html::parse_document(html);
    let mut best: Option<CandidateScore> = None;
    for selector in candidate_selectors(html, &document) {
        let Some(candidate) = evaluate_candidate(&document, &selector) else {
            continue;
        };
        if candidate.score <= 0 {
            continue;
        }
        if best.as_ref().is_none_or(|current| {
            candidate.score > current.score
                || (candidate.score == current.score && candidate.quality > current.quality)
        }) {
            best = Some(candidate);
        }
    }
    best.map(|candidate| (candidate.selector, candidate.count, candidate.sample))
}

/// The best repeated item container for a page. Prefers the item-signal
/// detector; falls back to semantic repeated elements (`article`, rows) so a
/// class-less page still works.
fn best_item_selector(html: &str) -> Option<String> {
    if let Some((selector, _, _)) = best_item_candidate(html) {
        return Some(selector);
    }
    if let Some(section) = repeated_sections(html)
        .into_iter()
        .find(|section| section.count >= 3 && section.text / section.count.max(1) >= 40)
    {
        return Some(section.signature);
    }
    let document = scraper::Html::parse_document(html);
    for selector in [
        "main article",
        "article",
        "main li",
        "li",
        "table tbody tr",
        "tr",
    ] {
        let Ok(parsed) = scraper::Selector::parse(selector) else {
            continue;
        };
        if document.select(&parsed).take(3).count() >= 3 {
            return Some(selector.to_string());
        }
    }
    None
}

fn field_is_useful(item: &Map) -> bool {
    [
        "title",
        "name",
        "url",
        "description",
        "price",
        "rating",
        "review_count",
        "votes",
        "comments",
        "date",
        "author",
        "seller",
    ]
    .iter()
    .any(|key| {
        map_get(item, key)
            .and_then(dyn_str)
            .is_some_and(|text| !text.trim().is_empty())
    })
}

fn document_base_url(document: &scraper::Html) -> String {
    for (selector, attr) in [
        ("base[href]", "href"),
        ("link[rel='canonical']", "href"),
        ("meta[property='og:url']", "content"),
    ] {
        let Ok(parsed) = scraper::Selector::parse(selector) else {
            continue;
        };
        if let Some(element) = document.select(&parsed).next() {
            if let Some(value) = element.value().attr(attr) {
                let value = value.trim();
                if value.starts_with("http://") || value.starts_with("https://") {
                    return value.to_string();
                }
            }
        }
    }
    String::new()
}

fn json_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.trim().to_string()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        serde_json::Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn json_nested_text(value: &serde_json::Value, path: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path {
        current = current.as_object()?.get(*key)?;
    }
    json_text(current)
}

fn json_image(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Array(items) => items.iter().find_map(json_image),
        serde_json::Value::Object(_) => json_nested_text(value, &["url"]),
        _ => None,
    }
}

fn json_offer_price(value: &serde_json::Value) -> Option<String> {
    let offer = value.as_object()?.get("offers").map(|offers| {
        offers
            .as_array()
            .and_then(|items| items.first())
            .unwrap_or(offers)
    })?;
    ["price", "lowPrice", "highPrice"]
        .iter()
        .find_map(|key| json_nested_text(offer, &[key]))
        .or_else(|| json_text(offer))
}

/// Renders one schema.org object as an item. This is a structured fallback,
/// not a site rule: any page that publishes an ItemList/Product/Article can be
/// read without guessing CSS classes.
fn json_ld_item(value: &serde_json::Value, base: &str) -> Option<Map> {
    let object = value.as_object()?;
    let title = ["name", "headline"]
        .iter()
        .find_map(|key| object.get(*key).and_then(json_text))
        .map(|text| normalize_text(&text))
        .unwrap_or_default();
    if title.chars().count() < 2 {
        return None;
    }
    let raw_url = object
        .get("url")
        .or_else(|| object.get("@id"))
        .and_then(json_text)
        .unwrap_or_default();
    let url = if raw_url.starts_with("http://")
        || raw_url.starts_with("https://")
        || raw_url.is_empty()
    {
        raw_url
    } else {
        join_url(base, &raw_url)
    };
    let description = ["description", "abstract"]
        .iter()
        .find_map(|key| object.get(*key).and_then(json_text))
        .unwrap_or_default()
        .chars()
        .take(1_000)
        .collect::<String>();
    let price = object
        .get("price")
        .and_then(json_text)
        .or_else(|| json_offer_price(value))
        .unwrap_or_default();
    let rating = object
        .get("aggregateRating")
        .and_then(|rating| json_nested_text(rating, &["ratingValue"]))
        .unwrap_or_default();
    let review_count = object
        .get("aggregateRating")
        .and_then(|rating| {
            json_nested_text(rating, &["reviewCount"])
                .or_else(|| json_nested_text(rating, &["ratingCount"]))
        })
        .unwrap_or_default();
    let seller = [
        "seller",
        "brand",
        "hiringOrganization",
        "provider",
        "publisher",
    ]
    .iter()
    .find_map(|key| {
        object
            .get(*key)
            .and_then(|value| json_nested_text(value, &["name"]).or_else(|| json_text(value)))
    })
    .unwrap_or_default();
    let author = object
        .get("author")
        .and_then(|value| json_nested_text(value, &["name"]).or_else(|| json_text(value)))
        .unwrap_or_default();
    let date = ["datePublished", "dateCreated", "uploadDate"]
        .iter()
        .find_map(|key| object.get(*key).and_then(json_text))
        .unwrap_or_default();
    let image = object.get("image").and_then(json_image).unwrap_or_default();
    let comments = ["commentCount"]
        .iter()
        .find_map(|key| object.get(*key).and_then(json_text))
        .unwrap_or_default();
    let votes = ["upvoteCount", "likeCount"]
        .iter()
        .find_map(|key| object.get(*key).and_then(json_text))
        .unwrap_or_default();
    if url.is_empty() && price.is_empty() && rating.is_empty() && description.is_empty() {
        return None;
    }
    let name = if !seller.is_empty() {
        seller.clone()
    } else if !author.is_empty() {
        author.clone()
    } else {
        title.clone()
    };
    let mut item = Map::new();
    for (key, value) in [
        ("title", title),
        ("name", name),
        ("url", url),
        ("description", description),
        ("price", price),
        ("rating", rating),
        ("review_count", review_count),
        ("seller", seller),
        ("author", author),
        ("image", image),
        ("votes", votes.clone()),
        ("comments", comments.clone()),
        ("date", date.clone()),
        ("score", votes),
        ("upvotes", String::new()),
        ("comment_count", comments),
        ("date_posted", date.clone()),
        ("posted", date),
    ] {
        item.insert(ident(key), Dynamic::from(value));
    }
    Some(item)
}

fn collect_json_ld_entries(value: &serde_json::Value, out: &mut Vec<serde_json::Value>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                collect_json_ld_entries(item, out);
            }
        }
        serde_json::Value::Object(object) => {
            if let Some(elements) = object.get("itemListElement").and_then(|v| v.as_array()) {
                for element in elements {
                    if let Some(item) = element.as_object().and_then(|e| e.get("item")) {
                        out.push(item.clone());
                    } else {
                        out.push(element.clone());
                    }
                }
            }
            if let Some(graph) = object.get("@graph") {
                collect_json_ld_entries(graph, out);
            }
            if object.contains_key("itemListElement") || object.contains_key("@graph") {
                return;
            }
            let types: Vec<String> = match object.get("@type") {
                Some(serde_json::Value::Array(items)) => {
                    items.iter().filter_map(json_text).collect()
                }
                Some(value) => json_text(value).into_iter().collect(),
                None => Vec::new(),
            };
            if types.iter().any(|name| {
                [
                    "Product",
                    "Article",
                    "NewsArticle",
                    "BlogPosting",
                    "JobPosting",
                    "Course",
                    "Event",
                ]
                .iter()
                .any(|known| name.eq_ignore_ascii_case(known))
            }) {
                out.push(value.clone());
            }
        }
        _ => {}
    }
}

fn json_ld_scripts(document: &scraper::Html) -> Vec<String> {
    let Ok(selector) = scraper::Selector::parse("script") else {
        return Vec::new();
    };
    document
        .select(&selector)
        .filter(|script| {
            script
                .value()
                .attr("type")
                .is_some_and(|kind| kind.eq_ignore_ascii_case("application/ld+json"))
        })
        .map(|script| script.text().collect::<String>())
        .collect()
}

fn json_ld_source_text(html: &str) -> String {
    let document = scraper::Html::parse_document(html);
    json_ld_scripts(&document)
        .into_iter()
        .map(|text| matching_source_text(&text))
        .collect::<Vec<_>>()
        .join(" ")
}

fn json_ld_items_from_document(document: &scraper::Html, base: &str) -> Vec<Map> {
    let mut entries = Vec::new();
    for payload in json_ld_scripts(document) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&payload) {
            collect_json_ld_entries(&value, &mut entries);
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for entry in entries {
        let Some(item) = json_ld_item(&entry, base) else {
            continue;
        };
        if !field_is_useful(&item) {
            continue;
        }
        let key = map_get(&item, "url")
            .and_then(dyn_str)
            .filter(|url| !url.is_empty())
            .or_else(|| map_get(&item, "title").and_then(dyn_str))
            .unwrap_or_default();
        if key.is_empty() || seen.insert(key) {
            items.push(item);
        }
    }
    items
}

fn item_list_quality(items: &[Map]) -> usize {
    items
        .iter()
        .map(|item| {
            let mut score = 0;
            if map_get(item, "title")
                .and_then(dyn_str)
                .is_some_and(|text| !text.trim().is_empty())
            {
                score += 5;
            }
            if map_get(item, "url")
                .and_then(dyn_str)
                .is_some_and(|text| !text.trim().is_empty())
            {
                score += 5;
            }
            for key in [
                "name",
                "description",
                "price",
                "rating",
                "review_count",
                "votes",
                "comments",
                "date",
                "author",
                "seller",
                "image",
            ] {
                if map_get(item, key)
                    .and_then(dyn_str)
                    .is_some_and(|text| !text.trim().is_empty())
                {
                    score += 1;
                }
            }
            score
        })
        .sum()
}

fn extract_items_with_selector(
    document: &scraper::Html,
    base: &str,
    selector: &str,
) -> Result<Vec<Map>, Box<EvalAltResult>> {
    let parsed = scraper::Selector::parse(selector).map_err(|error| {
        runtime_error(format!(
            "item selector '{selector}' does not parse: {error}"
        ))
    })?;
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::new();
    for element in document.select(&parsed).take(200) {
        if element_is_chrome(&element) {
            continue;
        }
        let item = item_fields(&element, base);
        if !field_is_useful(&item) {
            continue;
        }
        let url = map_get(&item, "url").and_then(dyn_str).unwrap_or_default();
        let key = if url.is_empty() {
            map_get(&item, "title")
                .and_then(dyn_str)
                .map(|title| {
                    format!(
                        "{}::{}",
                        normalize_text(&title).to_ascii_lowercase(),
                        selector
                    )
                })
                .unwrap_or_default()
        } else {
            canonical_url(&url, base).trim_end_matches('/').to_string()
        };
        if key.is_empty() || seen.insert(key) {
            items.push(item);
        }
    }
    Ok(items)
}

/// Public primitive: read a page's repeated items into maps. The optional
/// selector overrides container detection. When CSS structure is ambiguous,
/// a schema.org ItemList/Product/Article fallback is used instead. Each map
/// contains only fields the page actually provided (`title`, `name`, `url`,
/// `description`, `price`, `rating`, `review_count`, `seller`, `image`,
/// `votes`, `comments`, `date`, `author`, plus stable aliases). Relative URLs
/// are resolved against the page's `<base>`, canonical URL or `og:url`. Pure
/// apart from parsing.
pub fn extract_items(html: &str, selector: Option<&str>) -> Result<Vec<Map>, Box<EvalAltResult>> {
    if html.len() > SCRIPT_MAX_HTML_BYTES {
        return Err(runtime_error(format!(
            "HTML input exceeds the {} byte script limit",
            SCRIPT_MAX_HTML_BYTES
        )));
    }
    let document = scraper::Html::parse_document(html);
    let base = document_base_url(&document);
    if let Some(selector) = selector
        .map(str::trim)
        .filter(|selector| !selector.is_empty())
    {
        return extract_items_with_selector(&document, &base, selector);
    }
    let (_, items) = extract_items_with_label(&document, &base, html)?;
    Ok(items)
}

fn extract_items_with_label(
    document: &scraper::Html,
    base: &str,
    html: &str,
) -> Result<(String, Vec<Map>), Box<EvalAltResult>> {
    let css_selector = best_item_selector(html);
    let css_items = css_selector
        .as_deref()
        .map(|selector| extract_items_with_selector(document, base, selector))
        .transpose()?
        .unwrap_or_default();
    let json_items = json_ld_items_from_document(document, base);
    let use_json =
        !json_items.is_empty() && item_list_quality(&json_items) > item_list_quality(&css_items);
    if use_json {
        return Ok(("schema.org ItemList".to_string(), json_items));
    }
    Ok((
        css_selector.unwrap_or_else(|| "items".to_string()),
        css_items,
    ))
}

/// Model-facing proof that the local extractor can actually fill the fields a
/// request is about. It names the detected container and the real field
/// coverage, so a draft cannot map votes to `rating` just because a previous
/// site used that word. Pure; bounded sample.
fn item_field_coverage(html: &str) -> Option<String> {
    let document = scraper::Html::parse_document(html);
    let base = document_base_url(&document);
    let (selector, items) = extract_items_with_label(&document, &base, html).ok()?;
    if items.is_empty() {
        return None;
    }
    let fields = [
        "title",
        "name",
        "url",
        "description",
        "price",
        "rating",
        "review_count",
        "votes",
        "comments",
        "date",
        "author",
        "seller",
        "image",
    ];
    let present: Vec<String> = fields
        .iter()
        .filter_map(|field| {
            let count = items
                .iter()
                .filter(|item| {
                    map_get(item, field)
                        .and_then(dyn_str)
                        .is_some_and(|text| !text.trim().is_empty())
                })
                .count();
            (count > 0).then(|| format!("{field} x{count}"))
        })
        .collect();
    if present.is_empty() {
        return None;
    }
    let sample = items.first().map(|item| {
        let value = |key: &str| {
            map_get(item, key)
                .and_then(dyn_str)
                .unwrap_or_default()
                .chars()
                .take(70)
                .collect::<String>()
        };
        format!(
            "title=\"{}\" | url=\"{}\" | votes=\"{}\" | comments=\"{}\" | date=\"{}\"",
            value("title"),
            value("url"),
            value("votes"),
            value("comments"),
            value("date")
        )
    });
    Some(format!(
        "extracted items: {selector} x{} — fields present: {} — sample: {}",
        items.len(),
        present.join(", "),
        sample.unwrap_or_default()
    ))
}

/// The HTML variable the local extractor should read. Prefer a name that says
/// page/source/html; otherwise use the largest HTML value. Bare variable names
/// are Rhai identifiers, never user text interpolated into code unchecked.
fn page_variable(scope: &BTreeMap<String, String>) -> Option<String> {
    let mut candidates: Vec<(&String, &String)> = scope
        .iter()
        .filter(|(_, value)| value.contains('<') && value.len() >= 100)
        .collect();
    candidates.sort_by(|a, b| {
        let score = |name: &str| {
            let lower = name.to_ascii_lowercase();
            usize::from(lower.contains("page"))
                + usize::from(lower.contains("source"))
                + usize::from(lower.contains("html"))
        };
        score(b.0)
            .cmp(&score(a.0))
            .then_with(|| b.1.len().cmp(&a.1.len()))
    });
    candidates.first().map(|(name, _)| (*name).clone())
}

/// Output column -> `extract_items` field. The prompt's wording chooses the
/// columns; absent wording defaults to the useful listing fields.
fn local_requested_fields(prompt: &str) -> Vec<(&'static str, &'static str)> {
    let lower = prompt.to_ascii_lowercase();
    let mut fields: Vec<(&'static str, &'static str)> = Vec::new();
    let mut add = |output: &'static str, key: &'static str, present: bool| {
        if present && !fields.iter().any(|(name, _)| *name == output) {
            fields.push((output, key));
        }
    };
    let wants_title = lower.contains("title")
        || lower.contains("headline")
        || lower.contains("subject")
        || lower.contains("topic")
        || lower.contains("thread");
    let wants_name = lower.contains("name");
    add("name", "name", wants_name);
    add("title", "title", wants_title);
    add(
        "votes",
        "votes",
        lower.contains("vote")
            || lower.contains("score")
            || lower.contains("upvote")
            || lower.contains("point"),
    );
    add(
        "comments",
        "comments",
        lower.contains("comment") || lower.contains("repl"),
    );
    add(
        "date_posted",
        "date",
        lower.contains("date")
            || lower.contains("posted")
            || lower.contains("created")
            || lower.contains("published")
            || lower.contains("timestamp"),
    );
    add(
        "url",
        "url",
        lower.contains("url") || lower.contains("link") || lower.contains("href"),
    );
    add(
        "description",
        "description",
        lower.contains("description") || lower.contains("desc"),
    );
    add(
        "price",
        "price",
        lower.contains("price") || lower.contains("cost") || lower.contains("amount"),
    );
    add(
        "review_star",
        "rating",
        lower.contains("rating") || lower.contains("review star") || lower.contains("stars"),
    );
    add(
        "review_count",
        "review_count",
        lower.contains("review count")
            || lower.contains("reviews")
            || lower.contains("review number"),
    );
    add(
        "seller",
        "seller",
        lower.contains("seller") || lower.contains("vendor") || lower.contains("company"),
    );
    add(
        "author",
        "author",
        lower.contains("author")
            || lower.contains("poster")
            || lower.contains("username")
            || lower.contains("user name"),
    );
    add(
        "image",
        "image",
        lower.contains("image") || lower.contains("photo") || lower.contains("picture"),
    );
    if fields.is_empty() {
        // Conservative default: every listed field must be non-empty, so do
        // not guess commerce-only columns on an unknown page.
        fields.extend([
            ("title", "title"),
            ("url", "url"),
            ("description", "description"),
        ]);
    }
    fields
}

/// Deterministic recipe for JS-rendered search/answer pages. A raw HTTP 200
/// can be only the application shell (Google AI Mode, SPA search), so the
/// browser DOM is the authoritative source once HTTP/sniffing has warmed the
/// transport. It emits the readable answer plus content links, never a page
/// title alone.
pub fn local_rendered_search_recipe(prompt: &str) -> Option<(String, String)> {
    let lower = prompt.to_ascii_lowercase();
    let url = local_target_url(prompt)?;
    let lower_url = url.to_ascii_lowercase();
    let search_page =
        lower_url.contains("/search") || lower_url.contains("?q=") || lower_url.contains("&q=");
    let asks_results = lower.contains("search result")
        || lower.contains("scrape the results")
        || lower.contains("ai mode")
        || lower.contains("answer");
    if !search_page || !asks_results {
        return None;
    }
    if !lower.contains("txt") && !lower.contains("text file") && !lower.contains("save") {
        return None;
    }
    let file_name = regex::Regex::new(r"(?i)([a-z0-9 _-]+\.txt)\b")
        .ok()
        .and_then(|pattern| {
            pattern
                .captures(prompt)
                .and_then(|captures| captures.get(1))
                .map(|hit| hit.as_str().trim().replace(' ', "_").to_ascii_lowercase())
        })
        .unwrap_or_else(|| {
            let host = url_host(&url)
                .trim_start_matches("www.")
                .split('.')
                .next()
                .unwrap_or("search")
                .to_string();
            format!("{host}_search_results.txt")
        });
    let fetch = r#"fn fetch_page(url) {
    let first = http_get(url);
    let html = first.body;
    if (first.status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {
        let sniff = browser_refresh_sniff(url);
        let use_url = url;
        if sniff.url.len() > 0 { use_url = sniff.url; }
        let sniffed = http_get_sniffed(use_url);
        html = sniffed.body;
    }
    if (is_challenge_page(html) || !looks_like_html(html)) {
        let fallback = browser_fetch(url);
        html = fallback.body;
    }
    html
}
"#;
    let source = format!(
        "{fetch}\
         let url = \"{url}\";\n\
         let html = fetch_page(url);\n\
         // Search/AI answers are rendered client-side: use the browser DOM,\n\
         // not a raw HTTP shell that happened to return 200.\n\
         let rendered = browser_visit(url);\n\
         if rendered.html.len() > 0 {{ html = rendered.html; }}\n\
         let article = extract_article(html, url);\n\
         let lines = [];\n\
         let title = text_trim(article.title);\n\
         if title.len() > 0 {{ lines.push(`Title: ${{title}}`); }}\n\
         let answer = text_trim(article.content);\n\
         if answer.len() > 0 && text_lower(answer) != text_lower(title) {{ lines.push(answer); }}\n\
         let links = content_links(html);\n\
         let seen = [];\n\
         lines.push(\"Links:\");\n\
         for link in links {{\n\
             let href = extract_attribute(link, \"href\");\n\
             let absolute = join_url(url, href);\n\
             let label = text_trim(link.text);\n\
             if is_url(absolute) && label.len() > 0 && !seen.contains(absolute) {{\n\
                 seen.push(absolute);\n\
                 lines.push(`- ${{label}}`);\n\
                 lines.push(`  ${{absolute}}`);\n\
             }}\n\
         }}\n\
         if seen.len() == 0 && answer.len() == 0 {{ fail(\"the rendered page exposed no result text or links\"); }}\n\
         let text = text_join(lines, \"\\n\");\n\
         write_file(\"{file_name}\", text);\n\
         text\n"
    );
    Some((source, file_name))
}

fn local_target_url(prompt: &str) -> Option<String> {
    regex::Regex::new(r#"https?://[^\s"'`)]+"#)
        .ok()
        .and_then(|pattern| pattern.find(prompt).map(|hit| hit.as_str().to_string()))
        .or_else(|| {
            regex::Regex::new(r#"\b([a-z0-9-]+(?:\.[a-z0-9-]+)+)(/[^\s"'`)]*)?"#)
                .ok()
                .and_then(|pattern| {
                    pattern.captures(prompt).and_then(|captures| {
                        let host = captures.get(1)?.as_str();
                        let path = captures.get(2).map(|hit| hit.as_str()).unwrap_or("/");
                        if host.contains('.') {
                            let lower = host.to_ascii_lowercase();
                            if [".csv", ".json", ".xlsx", ".xls", ".pdf"]
                                .iter()
                                .any(|ext| lower.ends_with(ext))
                            {
                                None
                            } else {
                                Some(format!("https://{host}{path}"))
                            }
                        } else {
                            None
                        }
                    })
                })
        })
}

fn clean_prompt_filename(raw: &str) -> String {
    let mut name = raw.trim();
    for prefix in [
        "read the ",
        "read ",
        "from the ",
        "from ",
        "in the ",
        "in ",
        "save the ",
        "save as ",
        "save to ",
        "save ",
        "write the ",
        "write to ",
        "write ",
        "output ",
        "as ",
        "to ",
    ] {
        if let Some(rest) = name.to_ascii_lowercase().strip_prefix(prefix) {
            name = &name[name.len() - rest.len()..];
            break;
        }
    }
    name.trim().replace(' ', "_").to_ascii_lowercase()
}

fn local_prompt_file(prompt: &str) -> Option<String> {
    let pattern = regex::Regex::new(r"(?i)\b([a-z0-9 _-]+\.(?:csv|json|xlsx?|txt))\b").ok()?;
    let captures = pattern.captures(prompt)?;
    let raw = captures.get(1)?.as_str().trim();
    // "as JSON file" is not a source file; only an explicit read/input file
    // or a catalog token with a real extension can be a source.
    if !prompt.to_ascii_lowercase().contains("read ")
        && !prompt.to_ascii_lowercase().contains("from ")
        && !prompt.to_ascii_lowercase().contains("in ")
    {
        return None;
    }
    Some(clean_prompt_filename(raw))
}

fn local_source_file(source: &str) -> Option<String> {
    let pattern = regex::Regex::new(
        r#"(?i)(?:parse_csv|read_document|read_spreadsheet|read_json_file)\s*\(\s*["']([^"']+\.(?:csv|json|xlsx?))["']"#,
    )
    .ok()?;
    pattern
        .captures(source)
        .and_then(|captures| captures.get(1))
        .map(|hit| hit.as_str().trim().replace(' ', "_").to_ascii_lowercase())
}

fn local_follow_limit(prompt: &str) -> usize {
    regex::Regex::new(r"(?i)\b(?:first|top|latest|last)\s+(\d{1,3})\b")
        .ok()
        .and_then(|pattern| {
            pattern
                .captures(prompt)
                .and_then(|captures| captures.get(1))
                .and_then(|hit| hit.as_str().parse::<usize>().ok())
        })
        .unwrap_or(0)
}

fn local_follow_output(prompt: &str, file: Option<&str>, url: Option<&str>) -> (String, bool) {
    let lower = prompt.to_ascii_lowercase();
    let json = lower.contains("json") || !lower.contains("csv");
    let extension = if json { "json" } else { "csv" };
    if let Ok(pattern) = regex::Regex::new(r"(?i)([a-z0-9 _-]+\.(?:json|csv))\b") {
        if let Some(captures) = pattern.captures(prompt) {
            if let Some(hit) = captures.get(1) {
                let name = clean_prompt_filename(hit.as_str());
                if file.is_some_and(|source| source.eq_ignore_ascii_case(&name)) {
                    // This is the input file, not the output file.
                } else {
                    let looks_like_output = lower.contains("save")
                        || lower.contains("write")
                        || lower.contains("output")
                        || lower.contains("as ");
                    if looks_like_output || !name.starts_with("read") {
                        return (name, json);
                    }
                }
            }
        }
    }
    let stem = file
        .map(|name| {
            name.rsplit_once('.')
                .map(|(stem, _)| stem.to_string())
                .unwrap_or_else(|| name.to_string())
        })
        .or_else(|| {
            url.map(|value| {
                url_host(value)
                    .trim_start_matches("www.")
                    .split('.')
                    .next()
                    .unwrap_or("page")
                    .to_string()
            })
        })
        .unwrap_or_else(|| "page".to_string());
    (format!("{stem}_details.{extension}"), json)
}

/// Deterministic multi-page recipe: read URLs from a saved file or a listing
/// page, visit each detail page, extract title/content/author/date, and write
/// JSON/CSV. It is intentionally generic: no site name, class or field schema
/// is hard-coded. Returns `None` when the request does not follow detail URLs.
#[cfg(test)]
pub fn local_follow_recipe(prompt: &str) -> Option<(String, String)> {
    local_follow_recipe_impl(prompt, "")
}

/// Refinement/bulk variant: the current draft may already name the rows file,
/// so "now do every row" needs no repeated file name in the new prompt.
pub fn local_follow_recipe_with_source(
    prompt: &str,
    current_source: &str,
) -> Option<(String, String)> {
    local_follow_recipe_impl(prompt, current_source)
}

fn local_follow_recipe_impl(prompt: &str, current_source: &str) -> Option<(String, String)> {
    let lower = prompt.to_ascii_lowercase();
    let all_rows = !current_source.trim().is_empty()
        && [
            "all rows",
            "every row",
            "remaining url",
            "remaining row",
            "first row",
            "all url",
            "every url",
        ]
        .iter()
        .any(|needle| lower.contains(needle));
    let follows = all_rows
        || [
            "visit each url",
            "visit each urls",
            "visit every url",
            "visit every urls",
            "follow each url",
            "follow every url",
            "open each url",
            "each url",
            "each urls",
            "each of the urls",
            "for each url",
        ]
        .iter()
        .any(|needle| lower.contains(needle));
    if !follows {
        return None;
    }
    let source_file = local_prompt_file(prompt).or_else(|| local_source_file(current_source));
    let source_url = if source_file.is_none() {
        local_target_url(prompt)
    } else {
        None
    };
    if source_file.is_none() && source_url.is_none() {
        return None;
    }
    let limit = local_follow_limit(prompt);
    let (file_name, json) =
        local_follow_output(prompt, source_file.as_deref(), source_url.as_deref());
    let source_lower = current_source.to_ascii_lowercase();
    let wants_content = lower.contains("content")
        || lower.contains("body")
        || lower.contains("text")
        || lower.contains("post")
        || source_lower.contains("content")
        || source_lower.contains("extract_article");
    let wants_date = lower.contains("date")
        || lower.contains("time")
        || lower.contains("posted")
        || lower.contains("published")
        || source_lower.contains("article.date")
        || source_lower.contains("extract_article");
    let wants_author = lower.contains("author")
        || lower.contains("poster")
        || lower.contains("who posted")
        || lower.contains("username")
        || lower.contains("user name")
        || source_lower.contains("article.author")
        || source_lower.contains("extract_article");
    let mut fields: Vec<(&str, &str)> = vec![("title", "title"), ("url", "url")];
    if wants_content {
        fields.push(("content", "content"));
    }
    if wants_date {
        fields.push(("date", "date"));
    }
    if wants_author {
        fields.push(("author", "author"));
    }
    let mut csv_header = String::new();
    let mut map_entries = String::new();
    let mut csv_values = String::new();
    for (name, key) in &fields {
        if !csv_header.is_empty() {
            csv_header.push_str(", ");
            map_entries.push_str(", ");
            csv_values.push_str(", ");
        }
        csv_header.push_str(&format!("\"{name}\""));
        map_entries.push_str(&format!("\"{name}\": {key}"));
        csv_values.push_str(&format!("\"{name}\""));
    }
    let fetch = r#"fn fetch_page(url) {
    let first = http_get(url);
    let html = first.body;
    if (first.status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {
        // Reuse the origin transport first. It carries the cookies captured
        // by one browser bootstrap; only a new origin/broken context navigates.
        let sniffed = http_get_sniffed(url);
        html = sniffed.body;
    }
    if (is_challenge_page(html) || !looks_like_html(html) || html.len() < 80) {
        let sniff = browser_refresh_sniff(url);
        let use_url = url;
        if sniff.url.len() > 0 { use_url = sniff.url; }
        let sniffed = http_get_sniffed(use_url);
        html = sniffed.body;
    }
    if (is_challenge_page(html) || !looks_like_html(html) || html.len() < 80) {
        let fallback = browser_fetch(url);
        html = fallback.body;
    }
    html
}
"#;
    let source_collect = if let Some(file) = source_file.as_ref() {
        format!(
            "let doc = read_document(\"{file}\");\n\
             let source_rows = doc.rows;\n\
             let urls = [];\n\
             let seen = [];\n\
             for row in source_rows {{\n\
                 for cell in row {{\n\
                     let candidate = text_trim(cell);\n\
                     if is_url(candidate) && !seen.contains(candidate) {{\n\
                         seen.push(candidate);\n\
                         urls.push(candidate);\n\
                         if limit > 0 && urls.len() >= limit {{ break; }}\n\
                     }}\n\
                 }}\n\
                 if limit > 0 && urls.len() >= limit {{ break; }}\n\
             }}\n"
        )
    } else {
        let url = source_url.as_deref().unwrap_or_default();
        format!(
            "let source_url = \"{url}\";\n\
             let source_html = fetch_page(source_url);\n\
             let links = content_links(source_html);\n\
             let urls = [];\n\
             let seen = [];\n\
             for link in links {{\n\
                 let href = extract_attribute(link, \"href\");\n\
                 let absolute = join_url(source_url, href);\n\
                 if is_url(absolute) && !seen.contains(absolute) {{\n\
                     seen.push(absolute);\n\
                     urls.push(absolute);\n\
                     if limit > 0 && urls.len() >= limit {{ break; }}\n\
                 }}\n\
             }}\n"
        )
    };
    let output = if json {
        format!("if rows.len() == 0 {{ fail(\"no detail pages produced article content\"); }}\nwrite_json(\"{file_name}\", rows);\nrows")
    } else {
        format!("if rows.len() == 0 {{ fail(\"no detail pages produced article content\"); }}\nwrite_csv(\"{file_name}\", csv);\nrows")
    };
    let source = format!(
        "{fetch}\
         let limit = {limit};\n\
         {source_collect}\
         if urls.len() == 0 {{ fail(\"no URLs found to visit\"); }}\n\
         let rows = [];\n\
         let csv = [[{csv_header}]];\n\
         for u in urls {{\n\
             let url = u;\n\
             let page_html = fetch_page(u);\n\
             let article = extract_article(page_html, u);\n\
             let title = text_trim(article.title);\n\
             let content = text_trim(article.content);\n\
             if content.len() == 0 {{ content = text_trim(strip_html_tags(page_html)); }}\n\
             let date = text_trim(article.date);\n\
             let author = text_trim(article.author);\n\
             if title.len() > 0 && content.len() > 0 && text_lower(content) != text_lower(title) {{\n\
                 rows.push(#{{{map_entries}}});\n\
                 csv.push([{csv_values}]);\n\
             }}\n\
         }}\n\
         {output}\n"
    );
    Some((source, file_name))
}

fn article_meta_content(document: &scraper::Html, selector: &str) -> Option<String> {
    let selector = scraper::Selector::parse(selector).ok()?;
    document
        .select(&selector)
        .filter_map(|element| element.value().attr("content"))
        .map(normalize_text)
        .find(|text| !text.is_empty())
}

fn article_first_text(document: &scraper::Html, selector: &str) -> Option<String> {
    let selector = scraper::Selector::parse(selector).ok()?;
    document
        .select(&selector)
        .map(|element| normalize_text(&el_text(&element)))
        .find(|text| !text.is_empty())
}

fn article_first_attr(document: &scraper::Html, selector: &str, name: &str) -> Option<String> {
    let selector = scraper::Selector::parse(selector).ok()?;
    document
        .select(&selector)
        .filter_map(|element| element.value().attr(name))
        .map(normalize_text)
        .find(|text| !text.is_empty())
}

fn article_chrome_element(element: &scraper::ElementRef<'_>) -> bool {
    let name = element.value().name();
    if matches!(
        name,
        "script"
            | "style"
            | "noscript"
            | "template"
            | "svg"
            | "nav"
            | "header"
            | "footer"
            | "aside"
            | "form"
            | "button"
            | "input"
            | "select"
            | "option"
            | "textarea"
    ) {
        return true;
    }
    if let Some(role) = element.value().attr("role") {
        if matches!(
            role.to_ascii_lowercase().as_str(),
            "navigation" | "banner" | "complementary" | "contentinfo" | "search" | "menu"
        ) {
            return true;
        }
    }
    let classes = element.value().classes().collect::<Vec<_>>().join(" ");
    let id = element.value().id().unwrap_or("");
    if is_chrome_markup(name, &classes, id) {
        return true;
    }
    let mut tokens: Vec<String> = classes
        .split_whitespace()
        .map(|token| token.to_ascii_lowercase())
        .collect();
    if !id.trim().is_empty() {
        tokens.push(id.trim().to_ascii_lowercase());
    }
    tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "comment"
                | "comments"
                | "reply"
                | "replies"
                | "share"
                | "shares"
                | "social"
                | "related"
                | "promo"
                | "cookie"
                | "consent"
        )
    })
}

fn article_text_under(
    node: &ego_tree::NodeRef<scraper::Node>,
    out: &mut String,
    skip_chrome: bool,
) {
    let value = node.value();
    if let Some(element) = value.as_element() {
        if skip_chrome {
            if let Some(element_ref) = scraper::ElementRef::wrap(*node) {
                if article_chrome_element(&element_ref) {
                    return;
                }
            }
            let _ = element;
        }
        if matches!(
            element.name(),
            "p" | "div"
                | "li"
                | "tr"
                | "br"
                | "section"
                | "article"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "blockquote"
                | "pre"
        ) && !out.ends_with('\n')
        {
            out.push('\n');
        }
    }
    if let Some(text) = value.as_text() {
        out.push_str(text.text.as_ref());
    }
    for child in node.children() {
        article_text_under(&child, out, true);
    }
}

fn article_readable_text(element: &scraper::ElementRef<'_>) -> String {
    let mut out = String::new();
    for child in element.children() {
        article_text_under(&child, &mut out, true);
    }
    let lines: Vec<String> = out
        .lines()
        .map(normalize_text)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

fn article_title(document: &scraper::Html) -> String {
    for selector in [
        "meta[property='og:title']",
        "meta[name='twitter:title']",
        "meta[itemprop='headline']",
    ] {
        if let Some(title) = article_meta_content(document, selector) {
            return title;
        }
    }
    for selector in ["h1", "[itemprop='headline']", "title"] {
        if let Some(title) = article_first_text(document, selector) {
            return title;
        }
    }
    String::new()
}

fn article_content(document: &scraper::Html, title: &str) -> String {
    // Semantic containers first, then stable generic class names. This is not
    // a site rule: every selector describes a common article/forum-post shape.
    let candidates = [
        "[itemprop='articleBody']",
        "article",
        "main",
        "[role='main']",
        ".postbody",
        ".post_body",
        ".post-body",
        ".post",
        ".message",
        ".entry-content",
        ".article-content",
        ".article-body",
        ".story",
        ".topic",
        ".content",
        "#content",
        ".narrow",
        ".body",
    ];
    let title_key = normalize_text(title).to_ascii_lowercase();
    let mut best: Option<(isize, String)> = None;
    for (order, selector) in candidates.iter().enumerate() {
        let Ok(parsed) = scraper::Selector::parse(selector) else {
            continue;
        };
        for element in document.select(&parsed).take(6) {
            let text = article_readable_text(&element);
            if text.trim().len() < 40 {
                continue;
            }
            if !title_key.is_empty() && normalize_text(&text).to_ascii_lowercase() == title_key {
                continue;
            }
            let paragraphs = scraper::Selector::parse("p")
                .ok()
                .map(|p| element.select(&p).count())
                .unwrap_or(0);
            // Semantic article/body selectors win over generic wrappers; the
            // paragraph count rewards real prose over a link rail.
            let specificity = match order {
                0 => 20_000,
                1 => 12_000,
                2 => 8_000,
                3 => 6_000,
                _ => 2_000,
            };
            let score = specificity + text.chars().count() as isize + paragraphs as isize * 80;
            if best
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best = Some((score, text));
            }
        }
    }
    if let Some((_, text)) = best {
        return text;
    }
    // Last resort: the visible document body, still with chrome removed.
    let Ok(selector) = scraper::Selector::parse("body") else {
        return String::new();
    };
    document
        .select(&selector)
        .next()
        .map(|body| article_readable_text(&body))
        .map(|text| {
            if normalize_text(&text).to_ascii_lowercase() == title_key {
                String::new()
            } else {
                text
            }
        })
        .unwrap_or_default()
}

fn article_author(document: &scraper::Html) -> String {
    for selector in ["meta[name='author']", "meta[property='article:author']"] {
        if let Some(author) = article_meta_content(document, selector) {
            return author;
        }
    }
    for selector in [
        "[itemprop='author'] [itemprop='name']",
        "[itemprop='author']",
        "a[rel='author']",
        ".author",
        ".byline",
        ".username",
        ".poster",
        "[data-author]",
        "a[href*='/profile/']",
        "a[href*='/user/']",
        "a[href*='/member/']",
    ] {
        if let Some(author) = article_first_text(document, selector) {
            return author
                .trim_start_matches("by ")
                .trim_start_matches("By ")
                .trim()
                .to_string();
        }
    }
    String::new()
}

fn article_date(document: &scraper::Html) -> String {
    for selector in [
        "meta[property='article:published_time']",
        "meta[itemprop='datePublished']",
        "meta[name='date']",
    ] {
        if let Some(date) = article_meta_content(document, selector) {
            return date;
        }
    }
    for selector in [
        "time[datetime]",
        "time",
        "[itemprop='datePublished']",
        "[data-date]",
        ".date",
        ".post-date",
        ".timestamp",
    ] {
        if let Some(date) = article_first_attr(document, selector, "datetime")
            .or_else(|| article_first_attr(document, selector, "content"))
            .or_else(|| article_first_attr(document, selector, "data-date"))
            .or_else(|| article_first_text(document, selector))
        {
            return date;
        }
    }
    String::new()
}

fn regex_first_group(text: &str, pattern: &str) -> Option<String> {
    let pattern = regex::Regex::new(pattern).ok()?;
    pattern
        .captures(text)
        .and_then(|captures| {
            captures
                .get(1)
                .or_else(|| captures.get(0))
                .map(|hit| normalize_text(hit.as_str()))
        })
        .filter(|hit| !hit.is_empty())
}

/// Read a detail/article page into stable fields. This is deliberately
/// semantic (article/main/author/time/itemprop) and uses generic class
/// fallbacks only after those fail. It keeps content separate from the title
/// and skips navigation/comments/share chrome, so a topic page yields the
/// post body rather than its heading or a menu. Pure apart from parsing.
pub fn extract_article(html: &str, page_url: &str) -> Map {
    let document = scraper::Html::parse_document(html);
    let title = article_title(&document);
    let content = article_content(&document, &title);
    let mut author = article_author(&document);
    let mut date = article_date(&document);
    let probe = content.chars().take(1_500).collect::<String>();
    if author.is_empty() {
        author = regex_first_group(
            &probe,
            r"(?i)\b(?:posted\s+by|author|by)\s*[:\-]?\s*([A-Z][A-Za-z0-9_.\- ]{2,48})",
        )
        .unwrap_or_default();
    }
    if date.is_empty() {
        date = regex_first_group(
            &probe,
            r"(?i)(\d{1,2}(?:st|nd|rd|th)?\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{2,4}(?:\s+[\d:]{3,5}\s*(?:am|pm)?)?)",
        )
        .unwrap_or_default();
    }
    let url = if page_url.trim().is_empty() {
        article_meta_content(&document, "meta[property='og:url']")
            .or_else(|| article_first_attr(&document, "link[rel='canonical']", "href"))
            .unwrap_or_default()
    } else {
        page_url.trim().to_string()
    };
    let mut map = Map::new();
    for (name, value) in [
        ("title", title),
        ("content", content),
        ("author", author),
        ("date", date),
        ("url", url),
    ] {
        map.insert(ident(name), Dynamic::from(value));
    }
    map
}

/// What a picked-element recipe reads or does. Kept explicit so the authoring
/// gate can compare text results against the element snapshot instead of
/// trusting a model that never saw the element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRecipeKind {
    Text,
    Html,
    Attribute,
    Click,
    Fill,
    Wait,
    Visible,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTargetRecipe {
    pub source: String,
    pub kind: TargetRecipeKind,
    pub label: &'static str,
}

/// Rhai string literal escaping for selector/attribute values. Control
/// characters are replaced with spaces because selectors cannot contain them
/// and Rhai escape syntax must stay portable.
fn rhai_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn is_rhai_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return false;
    }
    !matches!(
        value,
        "let"
            | "const"
            | "if"
            | "else"
            | "for"
            | "while"
            | "loop"
            | "fn"
            | "return"
            | "true"
            | "false"
            | "null"
            | "this"
            | "import"
            | "export"
            | "switch"
            | "do"
            | "break"
            | "continue"
            | "throw"
            | "try"
            | "catch"
    )
}

fn explicit_variable(prompt: &str) -> Option<String> {
    let start = prompt.find("{{")?;
    let rest = &prompt[start + 2..];
    let end = rest.find("}}")?;
    let name = rest[..end].trim();
    (!name.is_empty() && !name.contains(',') && is_rhai_identifier(name)).then(|| name.to_string())
}

fn prompt_value_role(lower: &str) -> Option<&'static str> {
    if lower.contains("email") || lower.contains("e-mail") {
        Some("email")
    } else if lower.contains("verification link")
        || lower.contains("confirm")
        || lower.contains("link")
        || lower.contains("url")
    {
        Some("link")
    } else if lower.contains("password") {
        Some("password")
    } else if lower.contains("username") || lower.contains("user name") {
        Some("username")
    } else if lower.contains("otp") || lower.contains("code") || lower.contains("pin") {
        Some("code")
    } else {
        None
    }
}

fn value_matches_role(role: &str, value: &str) -> bool {
    let value = value.trim();
    match role {
        "email" => value.contains('@') && value.contains('.'),
        "link" => value.starts_with("http://") || value.starts_with("https://"),
        "code" => {
            (4..=10).contains(&value.len()) && value.chars().all(|c| c.is_ascii_alphanumeric())
        }
        "password" => value.len() >= 6,
        "username" => value.len() >= 3,
        _ => false,
    }
}

fn resolve_value_variable(
    prompt: &str,
    vars: &BTreeMap<String, String>,
) -> Option<(String, String)> {
    if let Some(name) = explicit_variable(prompt) {
        if let Some(value) = vars.get(&name).filter(|value| !value.trim().is_empty()) {
            return Some((name, value.clone()));
        }
    }
    let lower = prompt.to_ascii_lowercase();
    let role = prompt_value_role(&lower);
    let non_empty = vars
        .iter()
        .filter(|(name, value)| is_rhai_identifier(name) && !value.trim().is_empty())
        .count();
    let mut best: Option<(usize, String, String)> = None;
    let mut tied = false;
    for (name, value) in vars {
        if !is_rhai_identifier(name) || value.trim().is_empty() {
            continue;
        }
        let name_lower = name.to_ascii_lowercase();
        let mut score = 0usize;
        if lower.contains(&name_lower) {
            score += 100;
        }
        if let Some(role) = role {
            if name_lower.contains(role) {
                score += 50;
            }
            if value_matches_role(role, value) {
                score += 40;
            }
        }
        if non_empty == 1 {
            score += 30;
        }
        match &best {
            Some((best_score, _, _)) if score < *best_score => {}
            Some((best_score, _, _)) if score == *best_score => {
                tied = true;
            }
            _ => {
                best = Some((score, name.clone(), value.clone()));
                tied = false;
            }
        }
    }
    let (score, name, value) = best?;
    if score < 40 || tied {
        return None;
    }
    Some((name, value))
}

/// Deterministic fill/type recipe when a previously captured value clearly
/// matches the request. This is what carries an email from one tab/page into
/// an input on another page without asking the user to choose a variable.
pub fn local_value_recipe(
    prompt: &str,
    selector: &str,
    vars: &BTreeMap<String, String>,
) -> Option<LocalTargetRecipe> {
    let selector = selector.trim();
    if selector.is_empty() {
        return None;
    }
    let lower = prompt.to_ascii_lowercase();
    let wants_fill = ["fill", "enter", "put", "paste", "input", "type"]
        .iter()
        .any(|word| lower.contains(word));
    if !wants_fill {
        return None;
    }
    let (variable, _) = resolve_value_variable(prompt, vars)?;
    let selector_lit = rhai_string(selector);
    let call = if lower.contains("type") && !lower.contains("fill") {
        "browser_type"
    } else {
        "browser_fill"
    };
    let done = rhai_string(&format!("filled {selector}"));
    Some(LocalTargetRecipe {
        source: format!(
            "// Picked element: use the captured value `{variable}`.\n\
             browser_wait_selector({selector_lit}, 10000);\n\
             {call}({selector_lit}, {variable});\n\
             {done}\n"
        ),
        kind: TargetRecipeKind::Fill,
        label: "Selected element with captured value",
    })
}

/// Deterministic, provider-free recipe for a picked element. This is the
/// authoritative path when the user says "this element": it reads or acts on
/// exactly that selector through the browser primitives, then replays free.
///
/// It intentionally handles only intents that map cleanly to one primitive.
/// Multi-page flows are handled by [`local_value_recipe`] when a captured
/// value (email/link/code) can feed a picked input.
pub fn local_target_recipe(prompt: &str, selector: &str) -> Option<LocalTargetRecipe> {
    let selector = selector.trim();
    if selector.is_empty() {
        return None;
    }
    let lower = prompt.to_ascii_lowercase();
    let selector = rhai_string(selector);
    let wants_click = ["click", "tap", "press button", "submit"]
        .iter()
        .any(|word| lower.contains(word));
    let wants_wait = lower.contains("wait") || lower.contains("appear") || lower.contains("load");
    if wants_click {
        let source = if wants_wait {
            format!(
                "// Picked element: wait until it is present, then click it.\n\
                 browser_wait_selector({selector}, 10000);\n\
                 browser_click({selector});\n\
                 \"clicked\"\n"
            )
        } else {
            format!("// Picked element: click it.\nbrowser_click({selector});\n\"clicked\"\n")
        };
        return Some(LocalTargetRecipe {
            source,
            kind: TargetRecipeKind::Click,
            label: "Selected element action",
        });
    }
    if wants_wait {
        return Some(LocalTargetRecipe {
            source: format!(
                "// Picked element: wait until it is present.\nbrowser_wait_selector({selector}, 10000);\n\"visible\"\n"
            ),
            kind: TargetRecipeKind::Wait,
            label: "Selected element wait",
        });
    }
    // A picked container plus "all links/items/rows" is a listing request, not
    // a single-element read. Let the model choose the extraction strategy.
    let wants_collection = [
        "links", "items", "cards", "rows", "list", "products", "topics", "results", "each",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if wants_collection {
        return None;
    }
    if lower.contains("visible") || lower.contains("exists") || lower.contains("present") {
        return Some(LocalTargetRecipe {
            source: format!("// Picked element: is it visible?\nbrowser_is_visible({selector})\n"),
            kind: TargetRecipeKind::Visible,
            label: "Selected element visibility",
        });
    }
    let wants_markup = ["html", "markup", "outerhtml", "source"]
        .iter()
        .any(|word| lower.contains(word));
    if wants_markup {
        return Some(LocalTargetRecipe {
            source: format!("// Picked element: exact HTML.\nbrowser_get_html({selector})\n"),
            kind: TargetRecipeKind::Html,
            label: "Selected element HTML",
        });
    }
    let attribute = target_attribute(prompt).or_else(|| {
        if lower.contains("href") || lower.contains("link") || lower.contains("url") {
            Some("href".to_string())
        } else {
            None
        }
    });
    if let Some(attribute) = attribute {
        return Some(LocalTargetRecipe {
            source: format!(
                "// Picked element: read its {} attribute.\nbrowser_get_attr({selector}, {})\n",
                attribute,
                rhai_string(&attribute)
            ),
            kind: TargetRecipeKind::Attribute,
            label: "Selected element attribute",
        });
    }
    // Only default to text when the request actually asks to read the
    // element. A picked element can also be context for a judgment request
    // ("choose the best invoice"), which belongs to the model path.
    let wants_text = [
        "text",
        "content",
        "read",
        "give me",
        "get ",
        "return",
        "copy",
        "print",
        "what is",
        "value",
        "label",
        "title",
        "heading",
        "name",
        "picked",
        "selected",
        "this element",
        "that element",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if !wants_text {
        return None;
    }
    Some(LocalTargetRecipe {
        source: format!("// Picked element: exact visible text.\nbrowser_get_text({selector})\n"),
        kind: TargetRecipeKind::Text,
        label: "Selected element text",
    })
}

fn target_attribute(prompt: &str) -> Option<String> {
    let pattern =
        regex::Regex::new(r#"(?i)\b(?:attribute|attr)\s*[:\-]?\s*["']?([a-z0-9_:-]{1,64})["']?"#)
            .ok()?;
    pattern
        .captures(prompt)
        .and_then(|captures| captures.get(1))
        .map(|hit| hit.as_str().to_ascii_lowercase())
}

/// A deterministic fallback recipe for a listing page when no provider can
/// produce a draft. The local extractor reads the page, so this recipe contains
/// no guessed selectors and stays valid even offline. Returns `None` when the
/// request is not a page-item extraction.
pub fn local_page_recipe(
    prompt: &str,
    scope: &BTreeMap<String, String>,
) -> Option<(String, String)> {
    if request_wants_every_link(prompt) {
        return None;
    }
    let variable = page_variable(scope)?;
    let lower = prompt.to_ascii_lowercase();
    let page_request = [
        "extract",
        "scrape",
        "card",
        "item",
        "product",
        "service",
        "result",
        "listing",
        "price",
        "rating",
        "review",
        "description",
        "topic",
        "thread",
        "post",
        "link",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if !page_request {
        return None;
    }
    let file_name = regex::Regex::new(r"(?i)\b([a-z0-9 _-]+\.csv)\b")
        .ok()
        .and_then(|pattern| {
            pattern
                .captures(prompt)
                .and_then(|captures| captures.get(1))
                .map(|hit| hit.as_str().trim().replace(' ', "_").to_ascii_lowercase())
        })
        .unwrap_or_else(|| "items.csv".to_string());
    let link_list = ["topic", "thread", "headline", "link"]
        .iter()
        .any(|word| lower.contains(word))
        && ![
            "price", "rating", "review", "votes", "comments", "author", "poster",
        ]
        .iter()
        .any(|word| lower.contains(word));
    if link_list {
        let source = format!(
            "// Local link-list extraction: source-grounded title + href pairs.\n\
             let links = content_links({variable});\n\
             let rows = [];\n\
             let csv = [[\"title\", \"url\"]];\n\
             for link in links {{\n\
                 let title = text_trim(link.text);\n\
                 let url = extract_attribute(link, \"href\");\n\
                 if title.len() > 0 && url.len() > 0 && url_shape(url) != \"/\" {{\n\
                     rows.push(#{{\"title\": title, \"url\": url}});\n\
                     csv.push([title, url]);\n\
                 }}\n\
             }}\n\
             write_csv(\"{file_name}\", csv);\n\
             rows\n"
        );
        return Some((source, file_name));
    }
    let fields = local_requested_fields(prompt);
    let headers = fields
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let map_entries = fields
        .iter()
        .map(|(name, key)| format!("\"{name}\": item[\"{key}\"]"))
        .collect::<Vec<_>>()
        .join(", ");
    let csv_values = fields
        .iter()
        .map(|(name, _)| format!("row[\"{name}\"]"))
        .collect::<Vec<_>>()
        .join(", ");
    let source = format!(
        "// Local page extraction: no AI, no guessed classes.\n\
         let items = extract_items({variable});\n\
         let rows = [];\n\
         let csv = [[{headers}]];\n\
         for item in items {{\n\
             let row = #{{{map_entries}}};\n\
             rows.push(row);\n\
             csv.push([{csv_values}]);\n\
         }}\n\
         write_csv(\"{file_name}\", csv);\n\
         rows\n"
    );
    Some((source, file_name))
}

/// Deterministic HTTP-first fallback for a plain URL request when no provider
/// is available. It never embeds credentials; the browser is used only through
/// the sniff/fallback primitives.
pub fn local_http_page_recipe(
    prompt: &str,
    scope: &BTreeMap<String, String>,
) -> Option<(String, String)> {
    if !scope.is_empty() {
        return None;
    }
    let lower = prompt.to_ascii_lowercase();
    let page_request = [
        "visit",
        "open ",
        "go to ",
        "navigate",
        "scrape",
        "extract",
        "page source",
        "website",
        "web page",
        "topic",
        "thread",
        "link",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if !page_request {
        return None;
    }
    let url = regex::Regex::new(r#"https?://[^\s"'`)]+"#)
        .ok()
        .and_then(|pattern| pattern.find(prompt).map(|hit| hit.as_str().to_string()))
        .or_else(|| {
            regex::Regex::new(r#"\b([a-z0-9-]+(?:\.[a-z0-9-]+)+)(/[^\s"'`)]*)?"#)
                .ok()
                .and_then(|pattern| {
                    pattern.captures(prompt).and_then(|captures| {
                        let host = captures.get(1)?.as_str();
                        if host.contains('.') {
                            Some(format!(
                                "https://{host}{}",
                                captures.get(2).map(|hit| hit.as_str()).unwrap_or("/")
                            ))
                        } else {
                            None
                        }
                    })
                })
        })?;
    let wants_source = ["page source", "save the source", "save source", "html"]
        .iter()
        .any(|word| lower.contains(word));
    let link_list = ["topic", "thread", "headline", "link"]
        .iter()
        .any(|word| lower.contains(word))
        && !["price", "rating", "review", "votes", "comments", "author"]
            .iter()
            .any(|word| lower.contains(word));
    let detail_items = ["topic", "thread", "headline"]
        .iter()
        .any(|word| lower.contains(word));
    let host_stem = url_host(&url)
        .trim_start_matches("www.")
        .split('.')
        .next()
        .unwrap_or("")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect::<String>()
        .to_ascii_lowercase();
    let default_file = if detail_items {
        format!(
            "{}_topics.csv",
            if host_stem.is_empty() {
                "page"
            } else {
                &host_stem
            }
        )
    } else {
        format!(
            "{}_items.csv",
            if host_stem.is_empty() {
                "page"
            } else {
                &host_stem
            }
        )
    };
    let file_name = regex::Regex::new(r"(?i)\b([a-z0-9 _-]+\.csv)\b")
        .ok()
        .and_then(|pattern| {
            pattern.captures(prompt).and_then(|captures| {
                captures
                    .get(1)
                    .map(|hit| hit.as_str().trim().replace(' ', "_").to_ascii_lowercase())
            })
        })
        .unwrap_or(default_file);
    let wants_file = ["csv", "save", "spreadsheet", "file"]
        .iter()
        .any(|word| lower.contains(word));
    let source = if wants_source {
        format!(
            "let url = \"{url}\";\n\
             let response = http_get(url);\n\
             let html = response.body;\n\
             if (response.status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {{\n\
                 let sniff = browser_refresh_sniff(url);\n\
                 if sniff.url.len() > 0 {{ url = sniff.url; }}\n\
                 let sniffed = http_get_sniffed(url);\n\
                 html = sniffed.body;\n\
             }}\n\
             if (is_challenge_page(html) || !looks_like_html(html)) {{\n\
                 let fallback = browser_fetch(url);\n\
                 html = fallback.body;\n\
             }}\n\
             html\n"
        )
    } else {
        format!(
            "let url = \"{url}\";\n\
             let response = http_get(url);\n\
             let html = response.body;\n\
             if (response.status >= 400 || is_challenge_page(html) || !looks_like_html(html)) {{\n\
                 let sniff = browser_refresh_sniff(url);\n\
                 if sniff.url.len() > 0 {{ url = sniff.url; }}\n\
                 let sniffed = http_get_sniffed(url);\n\
                 html = sniffed.body;\n\
             }}\n\
             if (is_challenge_page(html) || !looks_like_html(html)) {{\n\
                 let fallback = browser_fetch(url);\n\
                 html = fallback.body;\n\
             }}\n\
             {result}\n",
            result = if link_list {
                if detail_items {
                    let write = if wants_file {
                        format!("write_csv(\"{file_name}\", csv);")
                    } else {
                        String::new()
                    };
                    format!(
                        "// Item links, not menu/pager/social furniture.\n\
                         let links = content_links(html);\n\
                         let rows = [];\n\
                         let csv = [[\"title\", \"url\"]];\n\
                         for link in links {{\n\
                             let title = text_trim(link.text);\n\
                             let href = extract_attribute(link, \"href\");\n\
                             let absolute = join_url(url, href);\n\
                             let shape = url_shape(absolute);\n\
                             let is_item = text_starts_with(shape, \"/:id/\");\n\
                             if title.len() > 0 && absolute.len() > 0 && is_item {{\n\
                                 rows.push(#{{\"title\": title, \"url\": absolute}});\n\
                                 csv.push([title, absolute]);\n\
                             }}\n\
                         }}\n\
                         {write}\n\
                         rows\n"
                    )
                } else {
                    "content_links(html)".to_string()
                }
            } else {
                let write = if wants_file {
                    format!("write_csv(\"{file_name}\", csv);")
                } else {
                    String::new()
                };
                format!(
                    "let items = extract_items(html);\n\
                     let rows = [];\n\
                     let csv = [[\"title\", \"url\", \"description\"]];\n\
                     for item in items {{\n\
                         if item.title.len() > 0 || item.url.len() > 0 {{\n\
                             rows.push(#{{\"title\": item.title, \"url\": item.url, \"description\": item.description}});\n\
                             csv.push([item.title, item.url, item.description]);\n\
                         }}\n\
                     }}\n\
                     {write}\n\
                     rows\n"
                )
            }
        )
    };
    Some((source, file_name))
}

/// Source text normalized for grounding checks: entities decoded, case and
/// whitespace collapsed. Pure.
fn matching_source_text(html: &str) -> String {
    html.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn link_shaped_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("url") || lower.contains("href") || lower.contains("link")
}

fn computed_field(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["score", "rank", "index", "position"]
        .iter()
        .any(|word| lower.contains(word))
}

fn field_is_grounded(name: &str, text: &str, source: &str) -> bool {
    let normalized = text
        .replace("&amp;", "&")
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if source.contains(&normalized) {
        return true;
    }
    if link_shaped_field(name) {
        // A recipe may legitimately emit an absolute URL while the page only
        // carries a relative href. The path is the stable, comparable part.
        let without_fragment = normalized
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim_end_matches('/');
        if !without_fragment.is_empty() && source.contains(without_fragment) {
            return true;
        }
        let path = url_path(&normalized);
        let path = path.trim_end_matches('/');
        if !path.is_empty() && source.contains(path) {
            return true;
        }
    }
    false
}

fn row_is_grounded(row: &serde_json::Map<String, serde_json::Value>, source: &str) -> bool {
    for (name, value) in row {
        let Some(text) = value.as_str() else {
            continue;
        };
        // URLs are structural: listing pages carry them as hrefs, while a
        // detail page often exposes its own URL only in canonical/og metadata
        // (or not at all). Pair/listing checks validate URL shape separately.
        if matches!(name.to_ascii_lowercase().as_str(), "url" | "link" | "href") {
            continue;
        }
        if text.trim().len() < 2 || computed_field(name) {
            continue;
        }
        if !field_is_grounded(name, text, source) {
            return false;
        }
    }
    // A row with no comparable text field is not a fabricated extraction.
    true
}

fn row_title_url_grounded(html: &str, title: &str, url: &str) -> bool {
    let document = scraper::Html::parse_document(html);
    let base = document_base_url(&document);
    let target = canonical_url(url, &base);
    if target.is_empty() {
        return false;
    }
    let title_norm = normalize_text(title).to_ascii_lowercase();
    if title_norm.is_empty() {
        return false;
    }
    // A detail page often has no anchor back to itself. Its canonical/og:url
    // plus the page's h1 is the same title+URL pair, scoped to that document.
    let canonical = article_meta_content(&document, "meta[property='og:url']")
        .or_else(|| article_first_attr(&document, "link[rel='canonical']", "href"))
        .map(|value| canonical_url(&value, &base))
        .unwrap_or_default();
    let canonical_path = url_path(&canonical).trim_end_matches('/').to_string();
    let target_path = url_path(&target).trim_end_matches('/').to_string();
    let detail_title = article_first_text(&document, "h1")
        .map(|value| normalize_text(&value).to_ascii_lowercase())
        .unwrap_or_default();
    if !canonical_path.is_empty() && canonical_path == target_path && detail_title == title_norm {
        return true;
    }
    let heading_selector = scraper::Selector::parse("h1, h2, h3, h4, h5, h6").ok();
    if let Ok(selector) = scraper::Selector::parse("a[href]") {
        for anchor in document.select(&selector) {
            let href = anchor.value().attr("href").unwrap_or("");
            let anchor_url = canonical_url(href, &base);
            let anchor_path = url_path(&anchor_url);
            let target_path = url_path(&target);
            if anchor_url != target
                && (target_path.is_empty()
                    || anchor_path.trim_end_matches('/') != target_path.trim_end_matches('/'))
            {
                continue;
            }
            if normalize_text(&el_text(&anchor)).to_ascii_lowercase() == title_norm {
                return true;
            }
            for ancestor in anchor.ancestors().take(4) {
                let Some(ancestor_ref) = scraper::ElementRef::wrap(ancestor) else {
                    continue;
                };
                if heading_selector.as_ref().is_some_and(|headings| {
                    ancestor_ref.select(headings).take(4).any(|heading| {
                        normalize_text(&el_text(&heading)).to_ascii_lowercase() == title_norm
                    })
                }) {
                    return true;
                }
            }
        }
    }
    // Structured data may be the only source for a product/event row.
    let json = json_ld_source_text(html);
    json.contains(&title_norm) && json.contains(&target.to_ascii_lowercase())
}

fn output_pair_problem(
    rows: &[&serde_json::Map<String, serde_json::Value>],
    html: &str,
) -> Option<String> {
    let mut seen_urls: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut unpaired = 0usize;
    let mut duplicates = 0usize;
    let base = document_base_url(&scraper::Html::parse_document(html));
    for row in rows {
        let title = ["title", "headline", "topic"]
            .iter()
            .find_map(|key| row.get(*key).and_then(|value| value.as_str()))
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let url = ["url", "link", "href"]
            .iter()
            .find_map(|key| row.get(*key).and_then(|value| value.as_str()))
            .map(str::trim)
            .filter(|text| !text.is_empty());
        let (Some(title), Some(url)) = (title, url) else {
            continue;
        };
        if !row_title_url_grounded(html, title, url) {
            unpaired += 1;
        }
        let key = canonical_url(url, &base);
        if !key.is_empty() && !seen_urls.insert(key) {
            duplicates += 1;
        }
    }
    if unpaired > 0 {
        return Some(format!(
            "{unpaired} of {} rows pair a title with a URL that does not contain that title. Each row's title and URL must come from the SAME page item (the title anchor, or a heading and that item's URL). Category descriptions, board names and snippets are not item titles. Re-read the real item container and emit one row per item.",
            rows.len()
        ));
    }
    if duplicates > 0 {
        return Some(format!(
            "{duplicates} output row(s) repeat the same page item URL. A listing is one distinct item per row; deduplicate by canonical URL after reading the item container."
        ));
    }
    None
}

/// A multi-field row must actually carry at least two distinct values.
/// Live failure: five requested fields were emitted, but only the same
/// "Top Rated" badge filled two of them; three were empty. That is a card
/// label, not a service row.
fn row_is_complete(row: &serde_json::Map<String, serde_json::Value>) -> bool {
    let values: Vec<(&str, &str)> = row
        .iter()
        .filter_map(|(name, value)| value.as_str().map(|text| (name.as_str(), text)))
        .filter(|(_, text)| !text.trim().is_empty())
        .collect();
    if row.len() > 1 && values.len() < 2 {
        return false;
    }
    let distinct: std::collections::BTreeSet<String> = values
        .iter()
        .map(|(_, text)| {
            text.to_ascii_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    values.len() <= 1 || distinct.len() >= 2
}

fn json_cell(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(value) => value.to_string(),
        _ => String::new(),
    }
}

/// An array-of-arrays result with an optional first-row header (the shape a
/// `write_csv` recipe returns). Object rows are handled separately so both
/// authoring styles pass through the same quality gate.
fn row_is_header_like(row: &[serde_json::Value]) -> bool {
    row.iter().all(|cell| {
        cell.as_str().is_some_and(|text| {
            let text = text.trim();
            let numeric = text.chars().all(|ch| {
                ch.is_ascii_digit() || matches!(ch, '.' | ',' | '-' | '+' | ':' | '/' | ' ')
            });
            !text.is_empty()
                && text.chars().count() <= 40
                && !text.starts_with("http")
                && !text.starts_with('/')
                && !numeric
                && !looks_like_date(text)
        })
    })
}

fn table_from_output(value: &serde_json::Value) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let rows = value.as_array()?;
    if rows.len() < 2 {
        return None;
    }
    let mut arrays = Vec::with_capacity(rows.len());
    for row in rows {
        arrays.push(row.as_array()?);
    }
    let first = arrays.first()?;
    let header_like = row_is_header_like(first);
    let header: Vec<String> = if header_like {
        first
            .iter()
            .map(|cell| cell.as_str().unwrap_or("").trim().to_string())
            .collect()
    } else {
        Vec::new()
    };
    let start = usize::from(header_like);
    let data: Vec<Vec<String>> = arrays[start..]
        .iter()
        .map(|cells| cells.iter().map(json_cell).collect())
        .collect();
    if data.is_empty() {
        return None;
    }
    Some((header, data))
}

fn value_is_blank(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Null => true,
        serde_json::Value::String(text) => text.trim().is_empty(),
        serde_json::Value::Array(values) => values.is_empty() || values.iter().all(value_is_blank),
        serde_json::Value::Object(map) => map.is_empty() || map.values().all(value_is_blank),
        serde_json::Value::Bool(_) | serde_json::Value::Number(_) => false,
    }
}

/// True when an extraction result carries no data rows: an empty array, a
/// header-only table, a table whose data cells are all blank, or an empty
/// single object. A header-only CSV is not a successful scrape.
fn output_has_no_data(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Array(rows) => {
            if rows.is_empty() {
                return true;
            }
            if rows.iter().all(value_is_blank) {
                return true;
            }
            if let Some(first) = rows.first().and_then(serde_json::Value::as_array) {
                if row_is_header_like(first)
                    && rows.iter().skip(1).all(|row| {
                        row.as_array()
                            .is_some_and(|cells| cells.iter().all(value_is_blank))
                    })
                {
                    return true;
                }
            }
            false
        }
        serde_json::Value::Object(map) => map.is_empty() || map.values().all(value_is_blank),
        serde_json::Value::String(text) => text.trim().is_empty(),
        serde_json::Value::Null => true,
        serde_json::Value::Bool(_) | serde_json::Value::Number(_) => false,
    }
}

fn page_title_text(html: &str) -> String {
    let document = scraper::Html::parse_document(html);
    let Ok(selector) = scraper::Selector::parse("title") else {
        return String::new();
    };
    document
        .select(&selector)
        .next()
        .map(|element| normalize_text(&el_text(&element)))
        .unwrap_or_default()
        .chars()
        .take(160)
        .collect()
}

/// A deterministic readiness check for pages that cannot yield the requested
/// data because an intervention is standing in front of the content. The
/// message is actionable; Keres never attempts to solve a challenge itself.
pub fn page_state_problem(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let title = page_title_text(html).to_ascii_lowercase();
    let body = normalize_text(&strip_html_tags(&clean_html(html))).to_ascii_lowercase();
    let short_body = body.chars().count() < 5_000;
    // Strong title/visible-text evidence, or a challenge-only shell. A normal
    // page that merely embeds a Turnstile widget on a contact form must not be
    // rejected; the short-body guard separates that from a challenge page.
    let challenge = title.contains("just a moment")
        || title.contains("attention required")
        || title.contains("access denied")
        || (short_body
            && (body.contains("checking your browser")
                || body.contains("verify you are human")
                || body.contains("enable javascript and cookies to continue")
                || body.contains("complete the security check")))
        || (lower.contains("cf-chl-") && body.chars().count() < 2_000)
        || (lower.contains("cf-turnstile") && body.chars().count() < 1_500)
        || (lower.contains("challenge-platform") && body.chars().count() < 1_500);
    if challenge {
        let shown = page_title_text(html);
        let shown = if shown.is_empty() {
            "a verification challenge".to_string()
        } else {
            format!("\"{shown}\"")
        };
        return Some(format!(
            "the page is a Cloudflare/browser verification challenge ({shown}), not the requested content. Solve the challenge in the profile browser, then replay; Keres does not solve challenges itself. If the challenge keeps returning in a fresh session, use the same profile where it was solved (cookies and clearance are profile-scoped)."
        ));
    }
    None
}

fn empty_output_problem(html: &str) -> String {
    if let Some(state) = page_state_problem(html) {
        return state;
    }
    let lower = html.to_ascii_lowercase();
    if (lower.contains("type=\"password\"") || lower.contains("type='password'"))
        && (lower.contains("sign in") || lower.contains("log in"))
    {
        return "the script returned 0 data rows because the page is a sign-in/log-in wall. Sign in in the profile browser, then replay; if the request is for a public listing, open that listing URL directly.".to_string();
    }
    let title = page_title_text(html);
    let title = if title.is_empty() {
        "the current page".to_string()
    } else {
        format!("\"{title}\"")
    };
    let section = rich_section(html);
    let coverage = item_field_coverage(html).unwrap_or_default();
    if let Some(section) = section {
        return format!(
            "the script wrote 0 data rows, but this page has repeated item containers (`{}` x{}). {} Loop over that container and emit one row per item. If the page is still loading or showing an intervention, wait for the real content first. The page title is {}.",
            section.signature,
            section.count,
            coverage,
            title
        );
    }
    format!(
        "the script wrote 0 data rows and no repeated item container was detected on {}. The page may still be loading, may require an interaction (login/consent), or may not be a listing. {} Specify a real container selector, or scrape a table/article/list primitive; do not write a header-only CSV."
        ,
        title, coverage
    )
}

fn values_complete(values: &[String]) -> bool {
    let nonempty: Vec<&str> = values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    if values.len() <= 1 {
        return true;
    }
    if nonempty.len() < 2 {
        return false;
    }
    let distinct: std::collections::BTreeSet<String> = nonempty
        .iter()
        .map(|value| value.to_ascii_lowercase())
        .collect();
    distinct.len() >= 2
}

fn table_map(header: &[String], values: &[String]) -> serde_json::Map<String, serde_json::Value> {
    let mut map = serde_json::Map::new();
    let width = header.len().max(values.len());
    for index in 0..width {
        let name = header
            .get(index)
            .cloned()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("column_{}", index + 1));
        let value = values.get(index).cloned().unwrap_or_default();
        if !value.trim().is_empty() {
            map.insert(name, serde_json::Value::String(value));
        }
    }
    map
}

fn empty_table_columns(header: &[String], data: &[Vec<String>]) -> Vec<String> {
    let width = header
        .len()
        .max(data.iter().map(Vec::len).max().unwrap_or(0));
    let mut empty = Vec::new();
    for index in 0..width {
        let is_empty = data
            .iter()
            .all(|row| row.get(index).is_none_or(|value| value.trim().is_empty()));
        if is_empty {
            empty.push(
                header
                    .get(index)
                    .cloned()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| format!("column {}", index + 1)),
            );
        }
    }
    empty
}

fn empty_object_columns(rows: &[&serde_json::Map<String, serde_json::Value>]) -> Vec<String> {
    let mut keys: Vec<String> = rows.iter().flat_map(|row| row.keys().cloned()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|key| {
            rows.iter().all(|row| {
                row.get(key)
                    .map(json_cell)
                    .is_none_or(|value| value.trim().is_empty())
            })
        })
        .collect()
}

fn empty_columns_problem(columns: &[String], html: &str) -> Option<String> {
    if columns.is_empty() {
        return None;
    }
    let coverage = item_field_coverage(html).unwrap_or_default();
    Some(format!(
        "the output has column(s) {} empty in EVERY row. {} Map each requested word to a field the page actually exposes: votes/points/upvotes -> votes, comments/replies -> comments, posted/created/published -> date, author/poster/username -> author, name/seller/freelancer -> name or seller, title/headline -> title, link/href -> url. Do NOT reuse product-review fields (rating/review_count) for a forum or post page, and do not collapse a requested name and title into one field. If a field is genuinely absent, do not emit an empty column: derive it from a selector the catalog shows, or fail with a clear reason.",
        columns.join(", "),
        coverage
    ))
}

fn query_has_detail_id(url: &str) -> bool {
    let Some((_, query)) = url.split_once('?') else {
        return false;
    };
    for pair in query.split('#').next().unwrap_or("").split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if value.trim().is_empty() {
            continue;
        }
        let key = key.trim().to_ascii_lowercase();
        if [
            "id", "item", "post", "thread", "story", "product", "pid", "job", "listing", "topic",
            "article", "sku",
        ]
        .contains(&key.as_str())
        {
            return true;
        }
    }
    false
}

/// Reject a table that is the page's sort/filter rail: same path for every
/// row, short labels, query-only links, and no detail-id parameter. This is
/// structural evidence, not a site rule.
fn navigation_table_problem(header: &[String], data: &[Vec<String>], html: &str) -> Option<String> {
    let width = header
        .len()
        .max(data.iter().map(Vec::len).max().unwrap_or(0));
    if data.len() < 3 || width == 0 {
        return None;
    }
    let title_index = header
        .iter()
        .position(|name| {
            let lower = name.to_ascii_lowercase();
            ["title", "name", "headline", "subject", "text"]
                .iter()
                .any(|word| lower.contains(word))
        })
        .or_else(|| {
            (0..width).max_by_key(|index| {
                data.iter()
                    .filter_map(|row| row.get(*index))
                    .map(|value| value.trim().chars().count())
                    .sum::<usize>()
            })
        })?;
    let url_index = header
        .iter()
        .position(|name| {
            let lower = name.to_ascii_lowercase();
            ["url", "link", "href"]
                .iter()
                .any(|word| lower.contains(word))
        })
        .or_else(|| {
            (0..width).find(|index| {
                data.iter().any(|row| {
                    row.get(*index).is_some_and(|value| {
                        let value = value.trim();
                        value.starts_with("http") || value.starts_with('/')
                    })
                })
            })
        })?;
    let urls: Vec<String> = data
        .iter()
        .filter_map(|row| row.get(url_index))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && (value.starts_with("http") || value.starts_with('/')))
        .collect();
    if urls.len() < 3 || urls.len() * 2 < data.len() {
        return None;
    }
    let paths: std::collections::BTreeSet<String> =
        urls.iter().map(|url| url_strip_query(url)).collect();
    if paths.len() != 1 || urls.iter().any(|url| query_has_detail_id(url)) {
        return None;
    }
    let query_only = urls.iter().filter(|url| url.contains('?')).count();
    if query_only * 2 < urls.len() {
        return None;
    }
    let titles: Vec<String> = data
        .iter()
        .filter_map(|row| row.get(title_index))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();
    if titles.len() < 3 || titles.iter().any(|title| title.chars().count() > 30) {
        return None;
    }
    let section = rich_section(html)?;
    Some(format!(
        "the output is the page's navigation/sort/filter rail, not its items: {} rows share the path `{}` and have short labels (e.g. \"{}\"). The page has real repeated items (`{}` x{}). Loop over that container and emit one row per item; never collect the page's controls.",
        data.len(),
        paths.iter().next().cloned().unwrap_or_default(),
        titles.first().cloned().unwrap_or_default(),
        section.signature,
        section.count
    ))
}

/// Rejects an extraction whose rows are not grounded in the page, that
/// collapses a listing to a flat link dump, that leaves a requested column
/// empty in every row, or that answers with the page's navigation. This is
/// the deterministic half of the authoring gate; the model still chooses the
/// fields. Pure.
#[allow(dead_code)]
pub fn output_grounding_problem(
    output: &str,
    request: &str,
    scope: &std::collections::BTreeMap<String, String>,
) -> Option<String> {
    output_grounding_problem_with_pages(output, request, scope, &[])
}

pub fn output_grounding_problem_with_pages(
    output: &str,
    request: &str,
    scope: &std::collections::BTreeMap<String, String>,
    captured_pages: &[String],
) -> Option<String> {
    if let Some(problem) = text_result_problem(request, output) {
        return Some(problem);
    }
    let scope_html = if request_wants_detail_content(request) {
        // Detail-follow recipes ignore the previous page; every row comes
        // from a URL fetched during this execution.
        None
    } else {
        scope
            .values()
            .find(|value| value.contains('<'))
            .map(String::as_str)
    };
    let html = scope_html.or_else(|| {
        captured_pages
            .iter()
            .rev()
            .find(|value| value.contains('<'))
            .map(String::as_str)
    })?;
    // A multi-page recipe (visit each topic) legitimately fetches several
    // documents; grounding must consider the union, not only the last page.
    // Structural checks still use the final page so a pagination rail is not
    // mistaken for the listing.
    let grounding_owned = if captured_pages.len() > 1 && scope_html.is_none() {
        captured_pages.join("\n")
    } else {
        html.to_string()
    };
    let grounding = grounding_owned.as_str();
    let value: serde_json::Value = serde_json::from_str(output.trim()).ok()?;
    if let Some(state) = page_state_problem(html) {
        return Some(state);
    }
    if output_has_no_data(&value) {
        let suspicious = page_state_problem(html).is_some()
            || request_wants_listing(request)
            || request_wants_every_link(request)
            || rich_section(html).is_some()
            || item_field_coverage(html).is_some();
        if suspicious {
            return Some(empty_output_problem(html));
        }
        return None;
    }
    let rows = value.as_array()?;
    // An explicit every-link request is the one case where a flat list is
    // the requested answer; do not apply card-shape rules to it.
    if request_wants_every_link(request) {
        return None;
    }
    let link_list_answer = (request_wants_link_list(request) || request.trim().is_empty())
        && link_list_urls_look_like_items(&value);
    if captured_pages.len() <= 1 {
        if let Some(problem) = listing_completeness_problem(&value, html, request) {
            return Some(problem);
        }
    }
    let object_rows: Vec<&serde_json::Map<String, serde_json::Value>> =
        rows.iter().filter_map(|row| row.as_object()).collect();
    // Ground against BOTH the markup (attribute values: datetime, href) and
    // the readable text (titles with inline highlight spans). A title split
    // by `<span data-testid="query">` is still one value to the reader.
    let source = format!(
        "{} {} {}",
        matching_source_text(grounding),
        matching_source_text(&strip_html_tags(&clean_html(grounding))),
        json_ld_source_text(grounding)
    );
    let region_pages: Vec<&str> = if captured_pages.len() > 1 && scope_html.is_none() {
        captured_pages
            .iter()
            .filter(|page| page.contains('<'))
            .map(String::as_str)
            .collect()
    } else {
        vec![html]
    };
    let regions: Vec<String> = region_pages
        .into_iter()
        .flat_map(section_regions)
        .map(|region| {
            format!(
                "{} {}",
                matching_source_text(&region),
                matching_source_text(&strip_html_tags(&region))
            )
        })
        .collect();

    if object_rows.len() == rows.len() && !object_rows.is_empty() {
        if let Some(problem) = detail_content_problem(&object_rows, request) {
            return Some(problem);
        }
        let flat = object_rows.iter().all(|object| {
            object.len() <= 2
                && object.keys().all(|name| {
                    let lower = name.to_ascii_lowercase();
                    matches!(
                        lower.as_str(),
                        "name" | "text" | "url" | "href" | "link" | "title"
                    )
                })
        });
        if flat && !link_list_answer {
            if let Some(section) = rich_section(html) {
                return Some(format!(
                    "the output is a flat link list, but this page has repeated item cards (`{}` x{}). Each card owns its own title, author, counts, date and URL. Loop over that card container and emit one row per card with the fields the request needs - do not answer a listing with every anchor. Sample card: \"{}\"",
                    section.signature, section.count, section.sample
                ));
            }
        }
        if !request_wants_detail_content(request) {
            if let Some(problem) = output_pair_problem(&object_rows, grounding) {
                return Some(problem);
            }
        }
        if link_list_answer {
            return None;
        }
        let incomplete = object_rows
            .iter()
            .copied()
            .filter(|row| !row_is_complete(row))
            .count();
        if incomplete * 2 >= object_rows.len() {
            let sample = object_rows
                .iter()
                .copied()
                .find(|row| !row_is_complete(row))
                .map(|row| {
                    row.iter()
                        .map(|(name, value)| format!("{name}={value}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            return Some(format!(
                "the output is incomplete: {} of {} rows carry fewer than two distinct non-empty fields (e.g. {sample}). Each row must come from one card/container and carry the fields the request names. Re-read the repeated container and its own title/counts/date/URL.",
                incomplete,
                object_rows.len()
            ));
        }
        let empty = empty_object_columns(&object_rows);
        if let Some(problem) = empty_columns_problem(&empty, html) {
            return Some(problem);
        }
        let mut bad = 0usize;
        let mut repeated_region = 0usize;
        let mut used_regions: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        for row in object_rows.iter().copied() {
            if regions.is_empty() {
                if !row_is_grounded(row, &source) {
                    bad += 1;
                }
                continue;
            }
            match regions
                .iter()
                .position(|region| row_is_grounded(row, region))
            {
                Some(index) => {
                    if !used_regions.insert(index) {
                        repeated_region += 1;
                    }
                }
                None => bad += 1,
            }
        }
        if bad * 2 >= object_rows.len() {
            return Some(format!(
                "the output is not grounded in the page: {bad} of {} rows contain values that do not appear together in a page item. Each row must come from one card/container. Re-read the repeated container and its own title/counts/date/URL.",
                object_rows.len()
            ));
        }
        if repeated_region * 2 >= object_rows.len() {
            return Some(
                "many output rows point at the SAME page item. A listing row is one distinct card, not one repeated badge/label. Loop over the card container and emit one row per card."
                    .to_string(),
            );
        }
        return None;
    }

    let (header, data) = table_from_output(&value)?;
    let link_columns = header.iter().all(|name| {
        let lower = name.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "name" | "text" | "url" | "href" | "link" | "title"
        )
    });
    if !header.is_empty() && header.len() <= 2 && link_columns && !link_list_answer {
        if let Some(section) = rich_section(html) {
            return Some(format!(
                "the output is a flat link list, but this page has repeated item cards (`{}` x{}). Each card owns its own title, author, counts, date and URL. Loop over that card container and emit one row per card with the fields the request needs - do not answer a listing with every anchor. Sample card: \"{}\"",
                section.signature, section.count, section.sample
            ));
        }
    }
    let incomplete = data.iter().filter(|row| !values_complete(row)).count();
    if incomplete * 2 >= data.len() {
        return Some(format!(
            "the output is incomplete: {incomplete} of {} rows carry fewer than two distinct non-empty fields. Each row must come from one item container and carry the fields the request names. Re-read the repeated container and its own title/counts/date/URL.",
            data.len()
        ));
    }
    if let Some(problem) = navigation_table_problem(&header, &data, html) {
        return Some(problem);
    }
    let empty = empty_table_columns(&header, &data);
    if let Some(problem) = empty_columns_problem(&empty, html) {
        return Some(problem);
    }

    let maps: Vec<serde_json::Map<String, serde_json::Value>> = data
        .iter()
        .map(|values| table_map(&header, values))
        .collect();
    let map_refs: Vec<&serde_json::Map<String, serde_json::Value>> = maps.iter().collect();
    if !request_wants_detail_content(request) {
        if let Some(problem) = output_pair_problem(&map_refs, grounding) {
            return Some(problem);
        }
    }
    if link_list_answer {
        return None;
    }
    let mut bad = 0usize;
    let mut repeated_region = 0usize;
    let mut used_regions: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
    for row in &maps {
        if regions.is_empty() {
            if !row_is_grounded(row, &source) {
                bad += 1;
            }
            continue;
        }
        match regions
            .iter()
            .position(|region| row_is_grounded(row, region))
        {
            Some(index) => {
                if !used_regions.insert(index) {
                    repeated_region += 1;
                }
            }
            None => bad += 1,
        }
    }
    if bad * 2 >= maps.len() {
        return Some(format!(
            "the output is not grounded in the page or is incomplete: {bad} of {} rows contain values that do not appear together in a page item. Each row must come from one container and carry distinct non-empty fields. Re-read the repeated container and its own title/counts/date/URL.",
            maps.len()
        ));
    }
    if repeated_region * 2 >= maps.len() {
        return Some(
            "many output rows point at the SAME page item. A listing row is one distinct card, not one repeated badge/label. Loop over the card container and emit one row per card."
                .to_string(),
        );
    }
    None
}

/// System prompt for AI script authoring (plain English → recipe). This
/// text is the robustness contract: it names every primitive with exact
/// signatures, the mutate-in-place idiom most models get wrong on the
/// first try, and the output discipline (script only, no prose). The
/// authoring loop is generate → verify → iterate: the model never needs
/// to be perfect, because `human_script_verify` executes every draft
/// against live inputs before it can become a step.
/// Picks an output ceiling that leaves room for the prompt on the model's
/// context window. Provider-declared windows are conservative here: 3 chars
/// per token plus a safety reserve, because tokenizers differ and a draft
/// truncated by the ceiling would only become a parse error.
pub fn generation_output_budget(context_window: Option<u64>, input_chars: usize) -> u32 {
    let Some(window) = context_window.filter(|window| *window > 0) else {
        return SCRIPT_GENERATION_MAX_OUTPUT_TOKENS;
    };
    let estimated_input = (input_chars as u64).div_ceil(3);
    let available = window.saturating_sub(estimated_input.saturating_add(512));
    available.clamp(
        u64::from(SCRIPT_GENERATION_MIN_OUTPUT_TOKENS),
        u64::from(SCRIPT_GENERATION_MAX_OUTPUT_TOKENS),
    ) as u32
}

/// True when the provider refused a request because of its token ceiling.
/// Some aggregators say "fewer max_tokens" on a 402; OpenAI-compatible
/// servers say "maximum context length"; both mean retry smaller.
pub fn is_token_limit_error(error: &KeresError) -> bool {
    let text = format!(
        "{} {}",
        error.message,
        error.context.as_deref().unwrap_or_default()
    )
    .to_ascii_lowercase();
    [
        "max_tokens",
        "max tokens",
        "maximum context",
        "context length",
        "context window",
        "token limit",
        "too many tokens",
        "fewer tokens",
        "reduce the length",
        "token budget",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

pub const SCRIPT_GENERATION_GUIDE: &str = r#"You write Rhai recipes for the Keres browser automation recorder. A recipe runs inside recordings at replay with ZERO model calls, so it must be fully self-contained: all data comes from its inputs (run variables, visible by name), the connected recording page, and the fixed primitives below. There is no shell, no other libraries.

HTTP-FIRST PAGE FETCH (default) — write Python-requests + BeautifulSoup-style recipes:
    let response = http_get(url);
    let html = response.body;
    // Parse with parse_html / extract_items / extract_text / content_links.
  Always check response.status and verify the expected selector exists. Never assume HTTP succeeded.
  If the HTML is a challenge, a login wall, or lacks the expected content, retry with browser transport sniffing:
    let sniff = browser_refresh_sniff(url);   // reload/navigate ONLY to capture context
    response = http_get_sniffed(url);         // raw HTTP with the captured cookies+headers
    html = response.body;
  If the sniffed HTTP response is still a challenge or still lacks the expected content, use the approved final fallback:
    response = browser_fetch(url);            // authenticated browser fetch, no clicking/typing
    html = response.body;
  browser_refresh_sniff(url) may navigate/reload that tab to capture fresh context. It does NOT click, type, snapshot, or extract content.
  The browser is a transport sniffer, not the primary page source. Never hard-code cookies, Authorization, User-Agent or request headers in the recipe: those values must stay in Rust and be supplied by browser_refresh_sniff + http_get_sniffed/browser_fetch.
  is_challenge_page(html) -> bool (Cloudflare/browser-verification shell)
  looks_like_html(text) -> bool (the body is markup, not JSON/plain text)
  Sniff primitives return only safe names/counts: browser_refresh_sniff -> {url,method,headerNames,cookieNames,headerCount,cookieCount,valuesIncluded:false,refreshed}.
  http_get_sniffed(url) uses the captured context for that exact URL; it accepts no cookie/header arguments and returns {status, body}.
  Other connected-page primitives remain available for advanced/interactive cases only:
    browser_visit(url[, selector]) -> map {url, title, html} (navigates, waits, reads source or one selected region)
    browser_reload() -> map {url, title}
    browser_page_source([selector]) -> string | browser_inspect() -> map
    browser_network([url_contains]) / browser_network_body / browser_network_json
    browser_cookies() -> cookie METADATA only (VALUES OMITTED)
    browser_fetch(url[, method[, headers_map[, body]]]) -> map {status,url,body,truncated}; uses credentials:"include"; non-GET disabled during proof.
  Live page interaction (use ONLY when the user asks to act, wait, or click):
    browser_wait_selector(selector, timeout_ms[, visible]) -> map {found, selector}
    browser_wait_text(text, timeout_ms) -> map {found, text}
    browser_wait_url(pattern, timeout_ms) -> map {url}
    browser_click(selector) | browser_click_text(text) -> map
    browser_fill(selector, value) | browser_type(selector, text)
    browser_press(selector, key) | browser_select(selector, value)
    browser_hover(selector) | browser_scroll(x, y)
    browser_get_text(selector) | browser_get_attr(selector, name) | browser_get_html(selector) | browser_is_visible(selector)
    browser_back() | browser_forward()
  Prefer browser_wait_* before a click when the target may appear later. These primitives act on the connected page; authoring proves them live when enabled. Do not click/submit/send/delete unless the request explicitly asks for that action.
  Use browser_visit/page_source only when the request explicitly needs the rendered DOM or an interaction. For ordinary scraping, http_get + parser is the recipe.
  When HTTP, sniffed HTTP, and browser_fetch all fail, fail honestly; do not invent data.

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
  read_json_file(path) (alias: read_json(path)) -> value (the parsed JSON, not text)
  write_markdown(path, content) -> string
  write_spreadsheet(path, columns_array, rows_array_of_arrays) -> string (writes .xlsx when the path ends in .xlsx, else .csv)
  write_json(path, value) -> string
  write_pdf(path, title, lines_array) -> string | write_pdf(path, text)
    Simple text PDF (Courier, A4). `lines_array` is one string per line; a
    string is split on newlines. Unsupported currency glyphs become their ISO code because the
    built-in font is ASCII/WinAnsi.
Images (workspace paths; use the EXACT relative path shown in the saved-file catalog):
  image_info(path) -> map {width, height, format}
    Image pixels are processed locally. OCR is local on Windows; other platforms
    report an explicit unsupported error.
  image_crop(source, dest, x, y, width, height) -> string
  image_resize(source, dest, width, height) -> string
  image_blur(source, dest, x, y, width, height, sigma) -> string
  image_redact(source, dest, x, y, width, height) -> string   // opaque black, safer than blur
  image_strip_metadata(source, dest) -> string
  image_text_boxes(path) -> array of {text, x, y, width, height}
  image_find_text(path, word) -> map {found, text, x, y, width, height}
  image_blur_text(source, dest, word, sigma) -> string
  image_redact_text(source, dest, word) -> string
    Use image_blur_text/image_redact_text for "blur/hide the word X": OCR finds
    every matching word locally and edits those regions. Do not guess coordinates.
    Example: let info = image_info("screenshots/recordings/screenshot3.png");
             image_blur_text("screenshots/recordings/screenshot3.png",
                             "screenshot3_blurred.png", "politics", 8.0);
If the user asks to hide private text, prefer image_redact_text (opaque);
blur alone may be reversible.
Media (workspace paths; videos are rendered privately by FFmpeg, no shell):
tts_generate(text, voice, out_mp3, out_ass) -> int (duration_ms)
  Online text-to-speech: sends `text` to Microsoft's Edge Read Aloud service during a real run and writes an MP3 plus karaoke ASS captions. `voice` looks like "en-US-AndrewNeural"; text is max 3500 characters — split longer scripts into separate calls. Dry-run verification does NOT call the network or write files.
render_timeline(scenes, music_path, out_mp4) -> string
  `scenes` is an array of maps (or stringify_json of one). Each scene map has:
    clip_path (required), audio_path (optional), ass_path (optional), duration_ms (required int > 0), transition (optional)
  Allowed transitions: fade, wipeleft, wiperight, wipeup, wipedown, slideleft, slideright, smoothleft, smoothright, circleopen, dissolve. Unknown fields fail.
  Normalizes every scene to 1080x1920 30fps, crossfades scenes (0.25s), burns in ASS captions, and optionally loops+auto-ducks background music ("music_path" = "" for none). Output path must end in .mp4. Up to 32 scenes and 15 minutes total.
  Example:
    let beats = [#{text: "Stop paying monthly.", clip_path: "broll/a.mp4", transition: "fade"}];
    let timeline = [];
    for i in 0..beats.len() {
      let b = beats[i];
      let mp3 = `temp/voice_${i}.mp3`;
      let ass = `temp/subs_${i}.ass`;
      let ms = tts_generate(b.text, "en-US-AndrewNeural", mp3, ass);
      timeline.push(#{clip_path: b.clip_path, audio_path: mp3, ass_path: ass, duration_ms: ms, transition: b.transition});
    }
    render_timeline(timeline, "", "exports/short.mp4");
  Do not call render_timeline for ordinary scraping tasks. Media writing/network is suppressed during verification (dry-run).

Editing a table (read → change → write; an edited .xlsx is rewritten, so cell formatting is not kept — a .csv keeps everything):
  update_cell(path, row_index, column, value) -> string (row_index counts DATA rows, 0-based; column is an index OR the column name)
  set_cell(path, column, value, match_column, match_value) -> string (the first row where match_column equals match_value gets the new value)
  append_row(path, cells_array) -> string
Data:
  parse_json(text) -> value | stringify_json(value) -> string
  parse_html(html, selector) -> array of element maps {tag, html, text, attrs{...}} ("" selector = one whole-document handle; :contains("word") filters by text, BeautifulSoup style)
  extract_items(html[, container_selector]) -> array of maps {title, name, url, description, price, rating, review_count, seller, image, votes, comments, date, author, score, upvotes, comment_count, date_posted}
    Detects the strongest repeated card/post/row container from real item signals (title link, detail URL, date, counts) and reads each item's own fields. This is the default for a listing: it works without knowing a site's classes and it never invents values. The map always contains every key (empty string when the page does not provide it), so read item.title, item.votes, item.comments, item.date, item.author directly.
  extract_text(html_or_element, selector) -> string (newline-joined; "" selector = the element/document itself)
  extract_article(html[, page_url]) -> map {title, content, url, author, date}
    Reads a detail/article page semantically (articleBody/main/article), keeps the
    post body separate from the title, skips nav/header/footer/comments/share
    chrome, and reads author/date from meta/time/itemprop plus a conservative
    text fallback. Use this for "visit each topic/product/article and scrape its
    content", never a page title as the content.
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
  text_upper(s) | text_lower(s) | text_title_case(s) -> string (aliases: to_upper, to_lower)
  text_replace(s, from, to) -> string (every occurrence) | text_replace_first(s, from, to) -> string
  text_split(s, separator) -> array | text_split_lines(s) -> array | text_split_whitespace(s) -> array
  text_join(array, separator) -> string
  text_contains(s, needle) -> bool | text_starts_with(s, prefix) -> bool | text_ends_with(s, suffix) -> bool
  text_is_blank(s) -> bool | text_truncate(s, max_chars) -> string
  slugify(s) -> string ("Hello, World!" -> "hello-world")
  slug_to_title(s) -> string ("shirt-for-sale.html" -> "Shirt For Sale")
  strip_html_tags(html) -> string (readable text, markup removed)
NUMBERS — CSV cells and page text are STRINGS; convert before arithmetic:
  to_number(text) -> float (forgiving: "₦ 174,499" -> 174499, "(797)" -> -797,
    "4.1" -> 4.1, blank/nonsense -> 0; comma/dot locale forms accepted)
  number_or(text, fallback) -> float | is_number(text) -> bool
  parse_number(text) -> float (strict; errors when not numeric)
  to_float(text) -> float (alias for to_number) | to_int(text) -> int
  parse_float(text) (Rhai native, strict) | parse_int(text) (Rhai native, strict)
  ceil(value) -> float (alias for ceiling) | round_to(value, digits) -> float
  NEVER write  row["price"] * row["stars"]  or  to_float(row["price"]) on
  an unconverted string. Convert first:
    let price = to_number(row["price"]);
    let stars = to_number(row["review_stars"]);
    let score = stars * 100 + to_number(row["review_count"]) / 100;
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
  sort_rows(rows, column, descending_bool) -> rows sorted by that cell (text order)
  sort_rows_numeric(rows, column, descending_bool) -> rows sorted as numbers
  first_rows(rows, count) -> the first N rows
  pluck_column(rows, column) -> array of that column's values
  count_by(rows, column) -> map {value: count}
  flatten(array_of_arrays) -> array
Random (seeded per execution — same seed replays identically):
  random_string(len) | random_number(min, max) | random_uuid() | random_date("YYYY-MM-DD"|epoch_ms, same)
FRESH for account registration (new value every call):
  random_fresh_string(len) | random_fresh_uuid() | random_fresh_password(len>=4)
CSV (escaping handled in Rust — pass rows, never hand-roll delimiters):
  write_csv(path, array_of_arrays) | append_csv(path, array_of_arrays)
  parse_csv(path) -> array of maps (FIRST ROW IS THE HEADER; read row["col"])
HTTP (http/https only, timed out, max 64 calls): http_get(url) | http_post(url, json_body)
  both return {status, url, body} — branch on status, never assume 2xx.
  This is the PRIMARY website/page fetch. Parse the HTML with parse_html,
  extract_items, extract_text, content_links and the other BS4-style helpers.
  When the page is protected or the profile's login is required:
    browser_refresh_sniff(url); http_get_sniffed(url)   // fresh cookies+headers, still raw HTTP
    browser_fetch(url)                                  // approved final fallback
  Never hard-code Cookie/Authorization/User-Agent/request-header values.
System: current_time() -> epoch ms | format_date(ms, "chrono format")
Keres: log(msg) | fail(reason) (honest stop) | send_to_composio(tool, args_json)
Rhai natives you may use: for/in, while, if/else, arrays disparity push()/len(), maps #{}, string len()/contains()/starts_with()/ends_with()/split(), numbers, string interpolation `Hello ${name}`.

RULES:
1. Reply with ONLY the Rhai script — no markdown fences, no prose, no explanation.
2. Inputs arrive as variables (names given in the request). Reference them directly — use ONLY those exact names, never invent a variable name. When an example below shows a placeholder name that differs from the request's list, THE REQUEST WINS: substitute the request's exact name. If NO variables are in scope, do not invent one: work from saved files by exact name (e.g. `parse_csv("data.csv")`), or for a website fetch with `http_get(url)` and parse the body. Only reply `fail("need ...")` when the request truly needs data that neither a saved file nor HTTP/browser sniffing can provide.
2b. "visit/open/go to/scrape <site>" starts with HTTP: `let url = "https://<site>/"; let first = http_get(url); let html = first.body;`. Verify the expected selector exists. If it is a challenge/wrong page, use `browser_refresh_sniff(url)` then `http_get_sniffed(url)`; final fallback is `browser_fetch(url)`. Never put cookie/header values in source, and do not make `browser_visit` the primary page fetch for ordinary scraping.
2c. Read the request's quantity. "all / each / every / entire / full list" means loop the COMPLETE item collection and emit one row per item - never `first_rows`, `break`, or one sample. "first N / top N / latest N" means apply that explicit limit. For topics/threads/headlines, use `content_links(html)` and keep detail-id-shaped URLs (`url_shape(url)` like `/:id/:slug`) so board, pager, social and menu links do not become rows. A single row from a multi-item page is not a successful listing.
3. The script's LAST expression is its result (stored into the step variable): a string stays raw, anything else serializes to JSON.
4. Prefer selectors over URLs: never freeze a dynamic link into the script when a click/locator step drives the navigation.
5. Keep it short and linear; one job per script. If the request is impossible with these primitives, reply `fail("reason")` as the whole script.
6. CSV outputs always start with a header row. File paths are bare names.
7. Never invent data. An empty listing extraction is not success: do not write a header-only CSV. If `extract_items` finds 0 rows, check `is_challenge_page(html)` and the catalog's field coverage. If it is a challenge/login/loading screen, run the `browser_refresh_sniff(url)` → `http_get_sniffed(url)` → `browser_fetch(url)` fallback chain; if that still lacks the expected content, fail with the exact state. Otherwise fix the container or report that the page has no items.
8. This is Rhai, NOT JavaScript: there is NO C-style for(;;) loop, NO let inside loop headers, NO arrow functions. Iterate with `for item in list` (or `for i in 0..n` over ranges) or `while` only.
9. Documents: use read_document(path) for ANY file (pdf, xlsx, docx, md, csv, json, html...) — it detects the format. It returns a MAP: read doc.text, doc.rows, doc.columns, doc.headings, doc.links. Loop over doc.rows with `for row in doc.rows { row[0] }` (each row is an array of cells).
10. Editing an existing file: use update_cell / set_cell / append_row for tables (they keep the header row), write_json for JSON, write_markdown for Markdown, write_spreadsheet for a fresh sheet. Never rebuild a CSV by hand — append_csv and the table editors handle the quoting.
11. ANALYSE BEFORE CODING. The request carries a measured DATA ANALYSIS of the live values/files: real columns, sample rows, distinct/empty counts and URL path shapes. Read it first. Choose column names, filters and regexes from that evidence. Never guess a column name, a class name or a URL pattern the catalog does not show.
12. CLEANING MEANS FILTERING, NORMALISING THEN EMITTING. For "only topics / only products / only the real items" requests: read the rows, keep the rows whose URL shape/value is a detail item, drop furniture (homepage "/", "/login", one-segment section links, duplicates), normalise the label (text_trim / normalize_text / slug_to_title), then emit the requested fields. Returning every row is not cleaning. When the ranked shapes show a dominant numeric-id detail shape (`/:id/:slug`), require that shape and treat pagination rails and one-segment sections as furniture.
13. A FILE request needs no run variable. `parse_csv("name.csv")` returns array-of-maps keyed by the header (row["col"]); `read_document("name.xlsx")` returns {columns, rows} where each row is an array (row[0]). Use the exact file name from the catalog.
14. When output is a table, prefer writing it with write_csv/write_spreadsheet (header row first) and return a short summary or the rows; do not hand-roll CSV quoting.
15. NUMBERS: parse every text cell before comparing, adding, multiplying or sorting. CSV rows are maps of STRINGS (`row["price"]`). Use `to_number` for messy money/counts, `parse_float`/`parse_int` for strict values. Use `sort_rows_numeric`, never `sort_rows`, for prices/counts/ratings.
16. PDF: use `write_pdf(path, title, lines_array)` for a report. It writes a real PDF; unsupported currency glyphs are rendered as their ISO code by the built-in font.
17. REPEATED ITEMS: when the catalog shows `repeated item sections` or `extracted items`, loop over that container and read the item's own fields; never answer a listing with a flat link dump. The catalog's field coverage tells you which fields this page actually has. If the request names fields, emit exactly those columns; otherwise emit the useful fields that are present.
18. SOURCE GROUNDING: every text/url value you emit must come from the page. Do not invent titles, counts, dates, authors or links; if the page does not contain it, leave it out. A script that returns every anchor or every sort control is not an extraction.
19. STABLE SELECTORS ONLY: never use a class that starts with `_` or looks like a build hash (`_15macpw0`, `b487801`) - those are generated and unstable. Use the stable class named in `repeated item sections`, or a structural selector (`article`, `main ...`, `[data-testid=...]`, `tr`). If a field is empty in every row, the selector is wrong; fix the selector, do not emit blank columns.
20. DEFAULT LISTING EXTRACTION: for "extract/scrape every card/post/product/result/thread" use `let items = extract_items(page_variable);` FIRST. It uses the strongest repeated container, then falls back to schema.org ItemList/Product/Article data when the CSS structure is ambiguous. It returns each item's own `title`, `name`, `url`, `description`, `price`, `rating`, `review_count`, `seller`, `author`, `image`, `votes`, `comments`, `date` (empty string when absent). Pass a container selector only when the catalog names a better one. Do not hand-write a selector for every field until the local extractor fails.
21. FIELD MAPPING (this is where cross-site mistakes happen): use the catalog's `fields present` line, never a field name from another site or an earlier script. The generic vocabulary is:
      title / headline / subject / topic / thread -> title
      seller / vendor / author / username -> seller/author; for forum/news/search topics use item.title for the topic name
      votes / points / upvotes / score -> votes
      comments / replies / responses -> comments
      date posted / posted / created / published / timestamp -> date
      link / url / href -> url
    Product-review fields (`rating`, `review_count`, `price`) are for shops. Do NOT put votes into `rating` or comments into `review_count`; on a forum/post page those fields are empty and the verification gate will reject the script. On a marketplace, `name` is the seller and `title` is the service/headline. For forum/news/search listings, the topic name is `title`; never substitute a poster or category description.
22. NO ALL-EMPTY COLUMNS OR ROWS: if a requested field is absent from the catalog's `fields present`, either derive it with `parse_html` using a selector the catalog shows, or use `fail("the page does not expose <field>")`. Do not emit a column that is blank in every row. Do not write a header-only CSV when `extract_items` returned 0 rows; that means the page or container is wrong.
23. NEVER CARRY OVER A PREVIOUS JOB: a recipe must be written from THIS request and THIS page's catalog. Do not copy a selector, file name, or column mapping from a different site's example (a shop's `price/rating/review_count`, a forum's `votes/comments`, a news site's `headline`).
24. API/NETWORK TASKS: discover endpoints with `browser_network(pattern)` and read a JSON response with `browser_network_json(pattern, method, max_bytes)` (or `browser_network_body` when the exact response is already known). It picks the newest observed JSON response, not a JS/CSS async module. When a stale endpoint stops matching, refresh the page (`browser_reload()` or `browser_visit(current_url)`) and discover again; never hard-code a brittle API URL from another session. Parse JSON with `parse_json`. Response bodies are the page's authenticated data; do not log or persist cookies. For a page/API that requires browser transport, prefer `browser_refresh_sniff(url)` + `http_get_sniffed(url)`; the recipe must not contain cookie/header values.
24b. To replay a DevTools cURL for an XHR/async endpoint (for example Google AI Mode `/async/folwr`): `let requests = browser_network("folwr"); let u = ""; for (r in requests) { u = r.url; } let s = browser_sniff(u); let response = http_get_sniffed(u);`. `browser_sniff(u)` captures that exact request (not just the document), and `http_get_sniffed(u)` replays its cookies+headers through raw HTTP. Do NOT navigate/reload the endpoint with `browser_refresh_sniff(u)`; use `browser_sniff(u)` for an endpoint already observed. The body is often XSSI/HTML for XHRs, so do not require JSON unless the endpoint is JSON.
25. IMAGE TASKS: use the EXACT image path from the saved-file catalog, never a guessed bare name when the catalog shows a subfolder. Get dimensions with image_info. For a named word use image_blur_text/image_redact_text; for a rectangle use image_blur/image_redact with real coordinates. Image effects are dry-run during proof; never claim pixels changed until verified. Prefer image_redact_text for privacy because blur is reversible.
25b. PAGE EVIDENCE IS THE SOURCE OF TRUTH. The request carries real visible text, headings, table samples and repeated-item samples from the page. Decide from those samples which container holds the requested data. Reject a candidate whose samples are category descriptions, board blurbs, navigation, ads, or boilerplate. For every emitted row, the title must come from the SAME item as the URL (the title anchor, or a heading paired with that item's link). Never emit a category/description as a topic. If the evidence shows no real item rows, fail honestly instead of returning category names.

26. MULTI-PAGE / "VISIT EACH" TASKS (for example "scrape 10 topic URLs, then visit each and save title,url,content as JSON"; or "read topics.csv, visit each URL for the first 10, save title,content,date,author,url"):
  - First collect the URLs: from a saved file with `read_document(file).rows` and `is_url(cell)`, or from a listing page with `content_links(html)` + `join_url`.
  - Apply an explicit "first/top/latest N" limit; do not silently stop at one item.
  - Visit each detail page with the fetch chain: `http_get` -> challenge -> `browser_refresh_sniff` + `http_get_sniffed` -> `browser_fetch`.
  - Extract the detail page with `extract_article(page_html, url)`; emit its title, url, content, date, author. `content` must be the article body, not the title and not the listing snippet. If content is empty or equal to the title, use the rendered browser DOM or fail honestly.
  - Write JSON with `write_json(path, rows)` when the request says JSON; write CSV with `write_csv` otherwise. The last expression must be the rows (an array), not just the file name.
  - A file request has no prior page variable requirement: use the exact file name (`read_document("name.csv")`), not a guessed column. Details come from each visited URL, not from the CSV's title column.

27. RENDERED / JS SEARCH PAGES: ordinary pages stay HTTP-first, but a search/AI/answer page that is rendered client-side may return a 200 shell with no requested results. If the parsed article/content is empty, or the URL is a search/answer page (`/search`, `q=`), call `browser_visit(url)` and parse `rendered.html`. A 200 shell is not success. Use `browser_visit` only for this explicit rendered case; otherwise keep the HTTP-first chain.

28c. BATCH SCRIPT MODE: when generation says BATCH MODE, write ONLY the single-row body. The rows file is already loaded by the runtime and its mapped values (for example `url`) are in scope. Do not call `parse_csv`/`read_document` for that rows file, do not write a loop, and do not write the aggregate output; return one object/value per invocation. The runtime collects the array and writes the batch output.
28b. BULK MULTI-PAGE JOBS ARE NOT PER-URL AUTHORING. Learn the page shape from ONE representative URL (optionally a second if the first extraction is empty), then apply the same extractor to every URL. For HTTP pages, bootstrap the browser transport once and reuse its origin cookies/headers:
    let first = http_get(url);
    if (first.status >= 400 || is_challenge_page(first.body)) {
        let sniffed = http_get_sniffed(url);  // one browser bootstrap, then raw HTTP
        html = sniffed.body;
    }
  Call http_get_sniffed(url) BEFORE browser_refresh_sniff(url) inside the loop: an exact or same-origin transport context is reused without navigating. Only call browser_refresh_sniff(url) if the origin context is missing/broken, and browser_fetch/visit only if that row needs a rendered DOM. Never run AI, page-evidence analysis, or a full browser navigation once per URL just to discover the same template.

28. DO NOT RETURN A DETAIL PAGE'S TITLE AS ITS CONTENT. For every visited detail URL, check that `content` is longer than the title and comes from the body (articleBody/main/article/post). If all rows have `content == title`, the recipe is wrong: rerun `extract_article` on the rendered page or fail. A row with title/url but no body is not a completed "scrape the content" request.

EXAMPLE (COMMERCE ONLY — rank an existing product CSV and write a PDF report; replace column names with the catalog's exact names):
  let rows = parse_csv("products.csv");
  let ranked = [];
  for row in rows {
      let name = text_trim(row["name"]);
      let price = to_number(row["price"]);
      let stars = to_number(row["review_stars"]);
      let reviews = to_number(row["review_count"]);
      if name.len() > 0 && price > 0 && stars > 0 && reviews > 0 {
          let score = stars * 100.0 + reviews / 100.0 - price / 100000.0;
          ranked.push(#{
              "name": name,
              "price": price,
              "review_stars": stars,
              "review_count": reviews,
              "score": score
          });
      }
  }
  let top = first_rows(sort_rows_numeric(ranked, "score", true), 3);
  let lines = [];
  let rank = 1;
  for item in top {
      lines.push(`${rank}. ${item.name}`);
      lines.push(`   USD ${round_to(item.price, 0)} | ${item.review_stars} stars | ${item.review_count} reviews`);
      lines.push(`   Why: strong rating, review volume and price.`);
      lines.push("");
      rank += 1;
  }
  write_pdf("best_three.pdf", "Best 3 items", lines);
  top

EXAMPLE (HTTP-first page fetch with browser transport fallback — the canonical requests+BS4 shape; selectors come from the catalog):
  let url = "https://example.com/";
  let response = http_get(url);
  let html = response.body;
  let expected = parse_html(html, "main article").len() > 0;
  if (response.status >= 400 || is_challenge_page(html) || !expected) {
      browser_refresh_sniff(url);          // reload/navigate only for context
      response = http_get_sniffed(url);    // fresh cookies+headers, raw HTTP
      html = response.body;
  }
  if (is_challenge_page(html) || !looks_like_html(html)) {
      response = browser_fetch(url);       // approved final fallback
      html = response.body;
  }
  let items = extract_items(html);
  items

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
      // Pagination rails and one-segment sections are NOT topics.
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

EXAMPLE (forum / search results — posts with votes, comments, date; replace the variable name):
  let items = extract_items(source_html);
  let rows = [["title", "votes", "comments", "date_posted", "url"]];
  for item in items {
      rows.push([item.title, item.votes, item.comments, item.date, item.url]);
  }
  write_csv("posts.csv", rows);
  rows

EXAMPLE (commerce cards — only when the request asks for price/rating/reviews; replace the variable name):
  let items = extract_items(source_html);
  let rows = [["name", "price", "rating", "review_count", "url"]];
  for item in items {
      if item.title.len() > 0 && item.price.len() > 0 {
          rows.push([item.title, item.price, item.rating, item.review_count, item.url]);
      }
  }
  write_csv("products.csv", rows);
  rows

Both examples are SHAPES, not schemas: use the request's exact variable and the catalog's `fields present`; never copy a field name that this page does not expose.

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
    fn numeric_cells_are_parsed_before_arithmetic() {
        let out = run(r#"
            let price = to_number("₦ 174,499");
            let stars = to_float("4.1");
            let count = to_int("(797)");
            #{
                "price": price,
                "stars": stars,
                "count": count,
                "score": round_to(price * stars, 2),
                "upper": to_upper("ok"),
                "lower": to_lower("OK"),
                "ceil": ceil(4.1)
            }
            "#)
        .expect("numeric script");
        assert!(out.contains("174499"), "{out}");
        assert!(out.contains("4.1"), "{out}");
        assert!(out.contains("-797"), "{out}");
        assert!(out.contains("715445.9"), "{out}");
        assert!(out.contains("\"upper\":\"OK\""), "{out}");
        assert!(out.contains("\"lower\":\"ok\""), "{out}");
        assert!(out.contains("\"ceil\":5.0"), "{out}");
    }

    #[test]
    fn numeric_sort_orders_counts_not_text() {
        let out = run(r#"
            let rows = [
                #{"name": "nine", "reviews": "9"},
                #{"name": "ten", "reviews": "10"},
                #{"name": "thousand", "reviews": "1,000"}
            ];
            let sorted = sort_rows_numeric(rows, "reviews", true);
            first_rows(sorted, 3)
            "#)
        .expect("numeric sort");
        assert!(
            out.find("thousand").unwrap() < out.find("ten").unwrap(),
            "{out}"
        );
        assert!(
            out.find("ten").unwrap() < out.find("nine").unwrap(),
            "{out}"
        );
    }

    #[test]
    fn write_pdf_primitive_writes_a_real_pdf() {
        let dir = tempfile::tempdir().expect("temp");
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 1));
        run_script(
            r#"write_pdf("report.pdf", "Best 3", ["1. Redmi", "NGN 174,499"]);"#,
            &BTreeMap::new(),
            ctx,
        )
        .expect("write pdf");
        let bytes = std::fs::read(dir.path().join("report.pdf")).expect("pdf bytes");
        assert!(bytes.starts_with(b"%PDF"));
        let text = pdf_extract::extract_text_from_mem(&bytes).expect("pdf text");
        assert!(text.contains("Best 3"), "{text}");
        assert!(text.contains("Redmi"), "{text}");
    }

    #[test]
    fn human_number_parser_handles_real_cells() {
        assert_eq!(parse_human_number("₦ 174,499"), Some(174499.0));
        assert_eq!(parse_human_number("(797)"), Some(-797.0));
        assert_eq!(parse_human_number("4.1"), Some(4.1));
        assert_eq!(parse_human_number("1,234.56"), Some(1234.56));
        assert_eq!(parse_human_number("1.234,56"), Some(1234.56));
        assert_eq!(parse_human_number("N/A"), None);
        assert_eq!(parse_human_number(""), None);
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
    fn fresh_credentials_differ_between_calls() {
        let first = run_script("random_fresh_uuid()", &BTreeMap::new(), ctx()).unwrap();
        let second = run_script("random_fresh_uuid()", &BTreeMap::new(), ctx()).unwrap();
        assert_ne!(first, second);
        let password = run_script("random_fresh_password(20)", &BTreeMap::new(), ctx()).unwrap();
        assert!(password.len() >= 20);
        assert!(password.chars().any(|ch| ch.is_ascii_uppercase()));
        assert!(password.chars().any(|ch| ch.is_ascii_lowercase()));
        assert!(password.chars().any(|ch| ch.is_ascii_digit()));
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
    fn parse_json_accepts_google_xssi_prefix() {
        let out =
            run(r#"let raw = ")]}'" + "\n" + "{\"a\":1}"; let data = parse_json(raw); data.a"#)
                .expect("parse_json");
        assert_eq!(out.trim(), "1", "{out}");
    }

    #[test]
    fn json_files_round_trip_through_the_primitives() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 7));
        let rendered = run_script(
            r#"
            write_json("data.json", #{"name": "widget", "count": 2});
            read_json_file("data.json").count + read_json("data.json").count
            "#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap();
        assert_eq!(rendered, "4");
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
            "sort_rows_numeric",
            "first_rows",
            "pluck_column",
            "count_by",
            "flatten",
            "to_number",
            "to_float",
            "to_int",
            "parse_number",
            "number_or",
            "is_number",
            "ceil",
            "round_to",
            "to_upper",
            "to_lower",
            "write_pdf",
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
            "image_info",
            "image_crop",
            "image_resize",
            "image_blur",
            "image_redact",
            "image_strip_metadata",
            "image_text_boxes",
            "image_find_text",
            "image_blur_text",
            "image_redact_text",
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
    fn map_output_keys_are_not_variable_reads() {
        let source = r#"
        let user = random_fresh_string(8);
        let pass = random_fresh_password(16);
        let path = "accounts/" + random_fresh_uuid() + ".json";
        #{
            nairaland_username: user,
            nairaland_password: pass,
            credentials_file_path: path,
            attempt_limit: "3"
        }
        "#;
        assert!(
            unknown_var_references(source, &[]).is_empty(),
            "flagged: {:?}",
            unknown_var_references(source, &[])
        );
        // A real missing value on the right-hand side is still reported.
        let broken = r#"#{ username: missing_value }"#;
        assert_eq!(unknown_var_references(broken, &[]), vec!["missing_value"]);
    }

    #[test]
    fn unknown_primitives_are_named_separately_from_values() {
        assert!(unknown_primitive_references(r#"read_json("x.json")"#).is_empty());
        assert_eq!(
            unknown_primitive_references(r#"invented_reader("x.json")"#),
            vec!["invented_reader"]
        );
        // Locally defined functions are not invented primitives.
        assert!(unknown_primitive_references(
            "fn helper(x) { x }
helper(1)"
        )
        .is_empty());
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
    fn listing_cards_are_detected_and_a_flat_link_dump_is_rejected() {
        let html = r#"<html><body><main>
          <div class="gig-card-layout"><a href="/seller/a">Seller A</a>
            <a href="/a/develop-app"><h3>Build an app</h3></a><p>5.0 (12)</p><p>From $100</p><p>Fast delivery and clean production ready code for your startup</p></div>
          <div class="gig-card-layout"><a href="/seller/b">Seller B</a>
            <a href="/b/fix-app"><h3>Fix an app</h3></a><p>4.9 (23)</p><p>From $155</p><p>Fast delivery and clean production ready code for your startup</p></div>
          <div class="gig-card-layout"><a href="/seller/c">Seller C</a>
            <a href="/c/launch-app"><h3>Launch an app</h3></a><p>5.0 (43)</p><p>From $150</p><p>Fast delivery and clean production ready code for your startup</p></div>
        </main></body></html>"#;
        let catalog = page_section_catalog(html).expect("cards detected");
        assert!(catalog.contains("div.gig-card-layout"), "{catalog}");
        let scope = BTreeMap::from([("page".to_string(), html.to_string())]);
        let flat = r#"[{"name":"Build an app","url":"/a/develop-app"}]"#;
        let problem = output_grounding_problem(flat, "extract the services", &scope)
            .expect("a flat link list on a card page is rejected");
        assert!(problem.contains("flat link list"), "{problem}");
        assert!(
            output_grounding_problem(flat, "list every link", &scope).is_none(),
            "an explicit every-link request is allowed"
        );
        // A fabricated value cannot pass the source-grounding gate.
        let fabricated = r#"[{"title":"Not on this page","price":"$999"}]"#;
        let problem = output_grounding_problem(fabricated, "extract the services", &scope)
            .expect("fabricated values are rejected");
        assert!(problem.contains("not grounded"), "{problem}");
        // Real card fields pass.
        let real = r#"[{"title":"Build an app","seller":"Seller A","rating":"5.0","price":"$100","url":"/a/develop-app"}]"#;
        assert!(
            output_grounding_problem(real, "extract the services", &scope).is_none(),
            "values present on the page must pass"
        );
        // The live test7 failure: five columns, but only the same badge text
        // in two of them and three blanks. It must not count as card rows.
        let badge_rows = r#"[{"name":"Top Rated","description":"Top Rated","review_star":"","review_count":"","price":""}]"#;
        let problem = output_grounding_problem(badge_rows, "extract the services", &scope)
            .expect("a repeated badge with empty fields is rejected");
        assert!(problem.contains("incomplete"), "{problem}");
        // Generated classes are never accepted as selector evidence.
        assert!(
            unstable_selector_problem("let cards = parse_html(fiver, \"div._15macpw0\");")
                .is_some()
        );
        assert!(unstable_selector_problem(
            "let cards = parse_html(fiver, \"div.gig-card-layout\");"
        )
        .is_none());
    }

    #[test]
    fn category_page_and_card_headers_are_content_not_chrome() {
        let html = r#"<html><body><div class="category-page"><main class="category-main">
          <div class="gig-card-layout"><a href="/seller/a">Seller A</a>
            <a href="/a/build-app"><h3 class="gig-header">Build an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">4.9</span><span class="review-count">(23)</span><span class="price">From $100</span></div>
          <div class="gig-card-layout"><a href="/seller/b">Seller B</a>
            <a href="/b/fix-app"><h3 class="gig-header">Fix an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">4.8</span><span class="review-count">(12)</span><span class="price">From $155</span></div>
          <div class="gig-card-layout"><a href="/seller/c">Seller C</a>
            <a href="/c/launch-app"><h3 class="gig-header">Launch an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">5.0</span><span class="review-count">(43)</span><span class="price">From $150</span></div>
        </main></div></body></html>"#;
        let catalog = page_section_catalog(html).expect("category pages still expose cards");
        assert!(catalog.contains("div.gig-card-layout"), "{catalog}");
        let counts = link_counts(html);
        assert!(counts.in_main >= 3, "{counts:?}");
        assert!(!page_is_furniture_heavy(&counts), "{counts:?}");
    }

    #[test]
    fn layout_utilities_are_not_mistaken_for_navigation_chrome() {
        // Reddit's content wrapper has `flex-nav-expanded`; splitting that
        // class into a `nav` token used to hide the whole main tree.
        assert!(!is_chrome_markup(
            "div",
            "flex-nav-expanded grid-container",
            ""
        ));
        // Tailwind arbitrary values can contain the words header/page.
        assert!(!is_chrome_markup(
            "div",
            "min-h-[calc(100vh-var(--shreddit-header-height)-var(--page-y-padding))]",
            ""
        ));
        // Real chrome still wins.
        assert!(is_chrome_markup("nav", "", ""));
        assert!(is_chrome_markup("div", "site-header", ""));
        assert!(is_chrome_markup("div", "main-nav", ""));
        assert!(is_chrome_markup("div", "category-rail", ""));
    }

    #[test]
    fn local_item_extractor_reads_cards_without_a_model() {
        assert_eq!(review_count_in_text("( 72 )").as_deref(), Some("72"));
        let html = r#"<html><body><div class="category-page"><main>
          <div class="gig-card-layout"><a href="/seller/a">Seller A</a>
            <a href="/a/build-app"><h3 class="gig-header">Build an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">4.9</span><span class="review-count">(23)</span><span class="price">From $100</span></div>
          <div class="gig-card-layout"><a href="/seller/b">Seller B</a>
            <a href="/b/fix-app"><h3 class="gig-header">Fix an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">4.8</span><span class="review-count">(12)</span><span class="price">From $155</span></div>
          <div class="gig-card-layout"><a href="/seller/c">Seller C</a>
            <a href="/c/launch-app"><h3 class="gig-header">Launch an app</h3></a>
            <p class="description">Fast delivery and clean production ready code for your startup</p>
            <span class="rating">5.0</span><span class="review-count">(43)</span><span class="price">From $150</span></div>
        </main></div></body></html>"#;
        let scope = BTreeMap::from([("fiver".to_string(), html.to_string())]);
        let (source, file) = local_page_recipe(
            "extract name, description, review star, review count, price and url of each card and save as a csv file",
            &scope,
        )
        .expect("a listing request gets a local recipe");
        assert_eq!(file, "items.csv");
        assert!(source.contains("extract_items(fiver)"), "{source}");
        let output = run_script(
            &source,
            &scope,
            Arc::new(
                ScriptCtx::new(
                    std::env::temp_dir()
                        .join(format!("keres-local-extract-{}", std::process::id())),
                    42,
                )
                .with_dry_run(),
            ),
        )
        .expect("local recipe runs");
        assert!(output.contains("Seller A"), "{output}");
        assert!(output.contains("$100"), "{output}");
        let problem = output_grounding_problem(&output, "extract the cards", &scope);
        assert!(problem.is_none(), "{problem:?}\n{output}");
    }

    #[test]
    fn nested_card_wrappers_count_once_and_read_spaced_review_counts() {
        let html = r#"<div class="category-page">
          <div class="basic-gig-card"><div class="basic-gig-card">
            <a href="/seller/a">Seller A</a><a href="/a/build-app"><h3>Build an app</h3></a>
            <strong class="rating-score">5.0</strong>
            <span class="ratings-count">(<span class="rating-count-number">72</span>)</span>
            <span class="price">$100</span>
            <p>Fast delivery and clean production ready code for your startup</p>
          </div></div>
          <div class="basic-gig-card"><div class="basic-gig-card">
            <a href="/seller/b">Seller B</a><a href="/b/fix-app"><h3>Fix an app</h3></a>
            <strong class="rating-score">4.8</strong>
            <span class="ratings-count">(<span class="rating-count-number">16</span>)</span>
            <span class="price">$150</span>
            <p>Fast delivery and clean production ready code for your startup</p>
          </div></div>
          <div class="basic-gig-card"><div class="basic-gig-card">
            <a href="/seller/c">Seller C</a><a href="/c/launch-app"><h3>Launch an app</h3></a>
            <strong class="rating-score">4.9</strong>
            <span class="ratings-count">(<span class="rating-count-number">43</span>)</span>
            <span class="price">$155</span>
            <p>Fast delivery and clean production ready code for your startup</p>
          </div></div>
        </div>"#;
        let items = extract_items(html, None).expect("nested cards extract");
        assert_eq!(items.len(), 3, "outer/inner wrappers are one item each");
        let first = &items[0];
        assert_eq!(
            map_get(first, "review_count").and_then(dyn_str).as_deref(),
            Some("72")
        );
        assert_eq!(
            map_get(first, "title").and_then(dyn_str).as_deref(),
            Some("Build an app")
        );
        assert_eq!(
            map_get(first, "price").and_then(dyn_str).as_deref(),
            Some("$100")
        );
    }

    fn search_results_fixture() -> &'static str {
        r#"<html><head><base href="https://www.reddit.com/"></head><body>
          <header><nav><a href="/">Home</a><a href="/login">Log in</a></nav></header>
          <main>
            <div class="sort-rail">
              <a href="/search/?q=automation&amp;sort=relevance">Relevance</a>
              <a href="/search/?q=automation&amp;sort=hot">Hot</a>
              <a href="/search/?q=automation&amp;sort=top">Top</a>
              <a href="/search/?q=automation&amp;sort=new">New</a>
              <a href="/search/?q=automation&amp;sort=comments">Comment count</a>
            </div>
            <div data-testid="search-post-card">
              <h2><a data-testid="post-title" href="/r/automation/comments/1x/automation_tips/" aria-label="How to automate your workflow">How to automate your workflow</a></h2>
              <a href="/r/automation/comments/1x/automation_tips/">A practical guide to automating repetitive work with scripts.</a>
              <time datetime="2026-10-30T16:05:02.692Z">4d ago</time>
              <div><span><faceplate-number number="10">10</faceplate-number> votes</span><span>21 comments</span></div>
            </div>
            <div data-testid="search-post-card">
              <h2><a data-testid="post-title" href="/r/automation/comments/2x/ai_agents/" aria-label="AI agents changed my workflow">AI agents changed my workflow</a></h2>
              <a href="/r/automation/comments/2x/ai_agents/">What I learned after a month of agent-assisted work.</a>
              <time datetime="2026-10-29T12:00:00.000Z">5d ago</time>
              <div><span><faceplate-number number="42">42</faceplate-number> votes</span><span>7 comments</span></div>
            </div>
            <div data-testid="search-post-card">
              <h2><a data-testid="post-title" href="/r/automation/comments/3x/no_code/" aria-label="No-code automation is not magic">No-code automation is not magic</a></h2>
              <a href="/r/automation/comments/3x/no_code/">A grounded look at what no-code tools can and cannot do.</a>
              <time datetime="2026-10-28T09:30:00.000Z">6d ago</time>
              <div><span><faceplate-number number="7">7</faceplate-number> votes</span><span>0 comments</span></div>
            </div>
          </main>
        </body></html>"#
    }

    #[test]
    fn search_result_units_are_items_not_the_sort_rail() {
        let html = search_results_fixture();
        let items = extract_items(html, None).expect("search results extract");
        assert_eq!(items.len(), 3, "{items:?}");
        let first = &items[0];
        assert_eq!(
            map_get(first, "title").and_then(dyn_str).as_deref(),
            Some("How to automate your workflow")
        );
        assert_eq!(
            map_get(first, "url").and_then(dyn_str).as_deref(),
            Some("https://www.reddit.com/r/automation/comments/1x/automation_tips/")
        );
        assert_eq!(
            map_get(first, "votes").and_then(dyn_str).as_deref(),
            Some("10")
        );
        assert_eq!(
            map_get(first, "comments").and_then(dyn_str).as_deref(),
            Some("21")
        );
        assert_eq!(
            map_get(first, "date").and_then(dyn_str).as_deref(),
            Some("2026-10-30T16:05:02.692Z")
        );
        assert_eq!(
            map_get(first, "review_count").and_then(dyn_str).as_deref(),
            Some("")
        );
        let titles: Vec<String> = items
            .iter()
            .filter_map(|item| map_get(item, "title").and_then(dyn_str))
            .collect();
        assert!(
            !titles
                .iter()
                .any(|title| title == "Relevance" || title == "Comment count"),
            "{titles:?}"
        );
        let catalog = page_section_catalog(html).expect("catalog");
        assert!(catalog.contains("search-post-card"), "{catalog}");
    }

    #[test]
    fn table_grounding_rejects_navigation_and_empty_columns() {
        let scope = BTreeMap::from([(
            "reddit_page".to_string(),
            search_results_fixture().to_string(),
        )]);
        let request =
            "extract post title, number of votes, number of comments, date posted and url";
        let navigation = serde_json::json!([
            ["title", "votes", "comments", "date_posted", "url"],
            [
                "Relevance",
                "",
                "",
                "",
                "https://www.reddit.com/search/?sort=relevance"
            ],
            ["Hot", "", "", "", "https://www.reddit.com/search/?sort=hot"],
            ["Top", "", "", "", "https://www.reddit.com/search/?sort=top"],
            ["New", "", "", "", "https://www.reddit.com/search/?sort=new"]
        ])
        .to_string();
        let problem = output_grounding_problem(&navigation, request, &scope)
            .expect("the sort rail is not the answer");
        assert!(problem.contains("navigation"), "{problem}");

        let empty_columns = serde_json::json!([
            ["title", "votes", "comments", "date_posted", "url"],
            [
                "How to automate your workflow",
                "",
                "",
                "",
                "https://www.reddit.com/r/automation/comments/1x/automation_tips/"
            ],
            [
                "AI agents changed my workflow",
                "",
                "",
                "",
                "https://www.reddit.com/r/automation/comments/2x/ai_agents/"
            ],
            [
                "No-code automation is not magic",
                "",
                "",
                "",
                "https://www.reddit.com/r/automation/comments/3x/no_code/"
            ]
        ])
        .to_string();
        let problem = output_grounding_problem(&empty_columns, request, &scope)
            .expect("empty requested columns are rejected");
        assert!(problem.contains("empty in EVERY row"), "{problem}");
        assert!(problem.contains("votes"), "{problem}");

        let good = serde_json::json!([
            ["title", "votes", "comments", "date_posted", "url"],
            [
                "How to automate your workflow",
                "10",
                "21",
                "2026-10-30T16:05:02.692Z",
                "https://www.reddit.com/r/automation/comments/1x/automation_tips/"
            ],
            [
                "AI agents changed my workflow",
                "42",
                "7",
                "2026-10-29T12:00:00.000Z",
                "https://www.reddit.com/r/automation/comments/2x/ai_agents/"
            ],
            [
                "No-code automation is not magic",
                "7",
                "0",
                "2026-10-28T09:30:00.000Z",
                "https://www.reddit.com/r/automation/comments/3x/no_code/"
            ]
        ])
        .to_string();
        assert!(
            output_grounding_problem(&good, request, &scope).is_none(),
            "real item rows must pass"
        );
    }

    #[test]
    fn empty_listing_and_challenge_outputs_are_rejected_with_an_actionable_reason() {
        let header_only = r#"[["name","title","rating","price","url"]]"#;
        let challenge = r#"<html><head><title>Just a moment...</title></head>
          <body><div id="cf-chl-widget"></div><p>Checking your browser before accessing upwork.com</p></body></html>"#;
        let scope = BTreeMap::from([("upwork".to_string(), challenge.to_string())]);
        let problem = output_grounding_problem(header_only, "extract freelancers", &scope)
            .expect("a challenge page plus a header-only table is not a successful scrape");
        assert!(
            problem.to_ascii_lowercase().contains("challenge"),
            "{problem}"
        );
        assert!(problem.contains("Solve"), "{problem}");

        let empty_page = r#"<html><head><title>No results</title></head><body><p>No results found.</p></body></html>"#;
        let scope = BTreeMap::from([("upwork".to_string(), empty_page.to_string())]);
        let problem = output_grounding_problem(header_only, "extract all results", &scope)
            .expect("a listing request with zero rows is rejected");
        assert!(problem.contains("0 data rows"), "{problem}");

        // A non-listing script may legitimately return an empty value.
        assert!(
            output_grounding_problem("[]", "count the words in the title", &scope).is_none(),
            "empty is only rejected when a listing/page state makes it suspicious"
        );
    }

    #[test]
    fn marketplace_cards_expose_seller_name_and_title_separately() {
        let html = r#"<html><body>
          <div class="air3-card air3-card-outline"><div class="air3-card-section">
            <a href="/freelancers/~01aaa">Jane Doe</a>
            <h4 class="air3-card-title">Marketing Strategist</h4>
            <span class="air3-rating">4.9</span><span class="air3-review-count">(120)</span>
            <div class="air3-price">$25.00/hr</div>
          </div></div>
          <div class="air3-card air3-card-outline"><div class="air3-card-section">
            <a href="/freelancers/~01bbb">John Smith</a>
            <h4 class="air3-card-title">SEO Consultant</h4>
            <span class="air3-rating">4.8</span><span class="air3-review-count">(84)</span>
            <div class="air3-price">$18.00/hr</div>
          </div></div>
          <div class="air3-card air3-card-outline"><div class="air3-card-section">
            <a href="/freelancers/~01ccc">Ada Lovelace</a>
            <h4 class="air3-card-title">Analytics Engineer</h4>
            <span class="air3-rating">5.0</span><span class="air3-review-count">(41)</span>
            <div class="air3-price">$40.00/hr</div>
          </div></div>
        </body></html>"#;
        let items = extract_items(html, None).expect("generic listing extraction");
        assert_eq!(items.len(), 3);
        assert_eq!(
            map_get(&items[0], "name").and_then(dyn_str).as_deref(),
            Some("Jane Doe")
        );
        assert_eq!(
            map_get(&items[0], "title").and_then(dyn_str).as_deref(),
            Some("Marketing Strategist")
        );
        assert_eq!(
            map_get(&items[0], "rating").and_then(dyn_str).as_deref(),
            Some("4.9")
        );
        assert_eq!(
            map_get(&items[0], "price").and_then(dyn_str).as_deref(),
            Some("$25.00")
        );
        assert!(map_get(&items[0], "url")
            .and_then(dyn_str)
            .is_some_and(|url| url.contains("/freelancers/")));

        let prompt = "extract name, title, rating, price and url for each freelancer";
        let scope = BTreeMap::from([("upwork".to_string(), html.to_string())]);
        let (source, file) = local_page_recipe(prompt, &scope).expect("local recipe");
        assert_eq!(file, "items.csv");
        let output = run_script(
            &source,
            &scope,
            Arc::new(
                ScriptCtx::new(
                    std::env::temp_dir()
                        .join(format!("keres-upwork-extract-{}", std::process::id())),
                    42,
                )
                .with_dry_run(),
            ),
        )
        .expect("local recipe runs");
        assert!(output.contains("Jane Doe"), "{output}");
        assert!(output.contains("Marketing Strategist"), "{output}");
        assert!(
            output_grounding_problem(output.as_str(), prompt, &scope).is_none(),
            "{output}"
        );
    }

    #[test]
    fn schema_org_item_list_is_a_structured_fallback() {
        let html = r#"<html><body>
          <script type="application/ld+json">
          {"@context":"https://schema.org","@type":"ItemList","itemListElement":[
            {"@type":"ListItem","position":1,"item":{"@type":"Product","name":"Alpha Widget",
             "url":"/p/alpha","offers":{"price":"10"},"aggregateRating":{"ratingValue":"4.5","reviewCount":"20"}}},
            {"@type":"ListItem","position":2,"item":{"@type":"Product","name":"Beta Widget",
             "url":"/p/beta","offers":{"price":"12"},"aggregateRating":{"ratingValue":"4.0","reviewCount":"8"}}}
          ]}
          </script>
          <p>Alpha Widget Beta Widget</p>
        </body></html>"#;
        let items = extract_items(html, None).expect("schema.org fallback");
        assert_eq!(items.len(), 2);
        assert_eq!(
            map_get(&items[0], "title").and_then(dyn_str).as_deref(),
            Some("Alpha Widget")
        );
        assert_eq!(
            map_get(&items[0], "price").and_then(dyn_str).as_deref(),
            Some("10")
        );
        assert_eq!(
            map_get(&items[0], "rating").and_then(dyn_str).as_deref(),
            Some("4.5")
        );
        assert_eq!(
            map_get(&items[0], "review_count")
                .and_then(dyn_str)
                .as_deref(),
            Some("20")
        );
    }

    #[test]
    fn local_recipe_maps_votes_comments_and_date_without_previous_site_fields() {
        let html = search_results_fixture();
        let scope = BTreeMap::from([("reddit_page".to_string(), html.to_string())]);
        let request = "scrape reddit and extract post title, number of votes, number of comments, date posted and url and save as a csv file";
        let (source, file) = local_page_recipe(request, &scope).expect("a search-result recipe");
        assert_eq!(file, "items.csv");
        assert!(source.contains("\"title\""), "{source}");
        assert!(source.contains("\"votes\""), "{source}");
        assert!(source.contains("\"comments\""), "{source}");
        assert!(source.contains("\"date_posted\""), "{source}");
        assert!(!source.contains("review_count"), "{source}");
        assert!(!source.contains("\"rating\""), "{source}");
        let output = run_script(&source, &scope, ctx()).expect("recipe runs");
        assert!(output.contains("How to automate your workflow"), "{output}");
        assert!(output.contains("\"votes\":\"10\""), "{output}");
        assert!(output.contains("\"comments\":\"21\""), "{output}");
        assert!(output.contains("2026-10-30T16:05:02.692Z"), "{output}");
        assert!(
            output_grounding_problem(&output, request, &scope).is_none(),
            "{output}"
        );
    }

    #[test]
    #[ignore]
    fn real_reddit_fixture_extracts_posts() {
        let Ok(path) = std::env::var("KERES_TEST_REDDIT_HTML") else {
            return;
        };
        let html = std::fs::read_to_string(path).expect("reddit fixture");
        let document = scraper::Html::parse_document(&html);
        eprintln!(
            "html len={} has_card={}",
            html.len(),
            html.contains("search-post-with-content-preview")
        );
        let probe =
            scraper::Selector::parse(r#"div[data-testid="search-post-with-content-preview"]"#)
                .expect("probe selector");
        let cards: Vec<_> = document.select(&probe).collect();
        eprintln!(
            "cards matched={} repeated={} dynamic={} all_candidates={}",
            cards.len(),
            repeated_sections(&html).len(),
            dynamic_candidate_selectors(&document).len(),
            candidate_selectors(&html, &document).len()
        );
        if let Some(card) = cards.first() {
            let title = item_title(card).unwrap_or_default();
            let text = normalize_text(&el_text(card));
            eprintln!(
                "card chrome={} title={:?} url={:?} date={:?} votes={:?} comments={:?}",
                element_is_chrome(card),
                title,
                item_url(card, &title, ""),
                item_date(card),
                votes_in_item(card, &text),
                comments_in_item(card, &text)
            );
            for ancestor in card.ancestors() {
                if let Some(element) = ancestor.value().as_element() {
                    let classes = element.classes().collect::<Vec<_>>().join(" ");
                    eprintln!(
                        "ancestor <{}> id={:?} class={:?} chrome={}",
                        element.name(),
                        element.id().unwrap_or(""),
                        classes,
                        is_chrome_markup(element.name(), &classes, element.id().unwrap_or(""))
                    );
                }
            }
        }
        eprintln!("best candidate: {:?}", best_item_candidate(&html));
        for selector in candidate_selectors(&html, &document) {
            if let Some(candidate) = evaluate_candidate(&document, &selector) {
                eprintln!(
                    "candidate {} count={} quality={} score={}",
                    candidate.selector, candidate.count, candidate.quality, candidate.score
                );
            }
        }
        for section in repeated_sections(&html).iter().take(12) {
            eprintln!(
                "section {} x{} links={} text={} sample={}",
                section.signature,
                section.count,
                section.links,
                section.text,
                section.sample.chars().take(60).collect::<String>()
            );
        }
        let explicit = extract_items(
            &html,
            Some(r#"div[data-testid="search-post-with-content-preview"]"#),
        )
        .expect("explicit reddit extraction");
        eprintln!("explicit items: {}", explicit.len());
        if let Some(first) = explicit.first() {
            eprintln!("explicit first: {first:?}");
        }
        let items = extract_items(&html, None).expect("extract reddit");
        eprintln!("reddit items: {}", items.len());
        for item in items.iter().take(3) {
            eprintln!(
                "{} | {} | {} | {}",
                map_get(item, "title").and_then(dyn_str).unwrap_or_default(),
                map_get(item, "votes").and_then(dyn_str).unwrap_or_default(),
                map_get(item, "comments")
                    .and_then(dyn_str)
                    .unwrap_or_default(),
                map_get(item, "date").and_then(dyn_str).unwrap_or_default()
            );
        }
        let complete = items
            .iter()
            .filter(|item| {
                ["title", "votes", "comments", "date", "url"]
                    .iter()
                    .all(|key| {
                        map_get(item, key)
                            .and_then(dyn_str)
                            .is_some_and(|value| !value.trim().is_empty())
                    })
            })
            .count();
        eprintln!(
            "coverage: {}",
            item_field_coverage(&html).unwrap_or_default()
        );
        assert!(items.len() >= 3, "items={}", items.len());
        assert!(complete >= 3, "complete posts={complete}");
        assert!(
            items.iter().all(|item| {
                let title = map_get(item, "title").and_then(dyn_str).unwrap_or_default();
                !matches!(
                    title.as_str(),
                    "Repost" | "Repost suggestions" | "Submit a report" | "Relevance"
                )
            }),
            "the extractor must not return dialog/nav furniture"
        );

        let scope = BTreeMap::from([("reddit_page".to_string(), html)]);
        let request = "scrape reddit and extract post title, number of votes, number of comments, date posted and url and save as a csv file";
        let (source, _) = local_page_recipe(request, &scope).expect("a reddit recipe");
        let output = run_script(&source, &scope, ctx()).expect("recipe runs");
        assert!(!output.contains("Relevance"), "{output}");
        assert!(output.contains("\"votes\""), "{output}");
        assert!(output.contains("\"comments\""), "{output}");
        if let Some(problem) = output_grounding_problem(&output, request, &scope) {
            panic!("{problem}\n{output}");
        }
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
        // Regression lock for the reddit_test1 failure: votes became `rating`
        // and comments became `review_count` because the guide listed shop
        // fields as the default.
        assert!(SCRIPT_GENERATION_GUIDE.contains("votes / points / upvotes / score -> votes"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("Do NOT put votes into `rating`"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("NEVER CARRY OVER A PREVIOUS JOB"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("NO ALL-EMPTY COLUMNS"));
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
    fn natural_language_page_targets_are_normalized_without_treating_files_as_sites() {
        assert_eq!(
            extract_authoring_url("visit google.com ai mode and search"),
            Some("https://google.com/".to_string())
        );
        assert_eq!(
            extract_authoring_url("go to nairaland.com/news and scrape"),
            Some("https://nairaland.com/news".to_string())
        );
        assert_eq!(
            extract_authoring_url("read screenshot3.png and blur politics"),
            None
        );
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

#[cfg(test)]
mod generation_budget_tests {
    use super::*;

    #[test]
    fn budget_leaves_room_for_the_prompt() {
        assert_eq!(
            generation_output_budget(None, 1),
            SCRIPT_GENERATION_MAX_OUTPUT_TOKENS
        );
        assert_eq!(generation_output_budget(Some(200_000), 18_000), 4_000);
        let small = generation_output_budget(Some(8_192), 18_000);
        assert!(
            (SCRIPT_GENERATION_MIN_OUTPUT_TOKENS..2_000).contains(&small),
            "{small}"
        );
        assert_eq!(
            generation_output_budget(Some(4_096), 18_000),
            SCRIPT_GENERATION_MIN_OUTPUT_TOKENS
        );
    }

    #[test]
    fn token_limit_errors_are_recognised_but_auth_is_not() {
        let context = KeresError::new(
            "PROVIDER_REQUEST_REJECTED",
            ErrorCategory::Agent,
            "rejected",
        )
        .with_context("This model's maximum context length is 8192 tokens");
        assert!(is_token_limit_error(&context));
        let credits = KeresError::new("PROVIDER_OUT_OF_CREDITS", ErrorCategory::Agent, "no credit")
            .with_context("This request requires more credits, or fewer max_tokens.");
        assert!(is_token_limit_error(&credits));
        let auth = KeresError::new("PROVIDER_AUTH_FAILED", ErrorCategory::Agent, "bad key");
        assert!(!is_token_limit_error(&auth));
    }

    #[test]
    fn html_catalog_names_real_classes_for_selector_choice() {
        let html = r#"<article class="prd _fb"><h3 class="name">Phone</h3><div class="rev"><span class="rv-avg">4.1</span><span class="rv-cnt">(12)</span></div><div class="prc">N 100</div></article>"#;
        let catalog = summarize_var("page", html);
        assert!(catalog.contains("class counts:"), "{catalog}");
        assert!(catalog.contains(".name=1"), "{catalog}");
        assert!(catalog.contains(".rv-avg=1"), "{catalog}");
        assert!(catalog.contains(".prc=1"), "{catalog}");
    }

    /// A marketplace listing (hundreds of product cards) must produce a
    /// bounded catalog, never a dump of the page.
    #[test]
    fn huge_listing_page_catalog_stays_small() {
        let mut html = String::from("<html><body><main>");
        for index in 0..5_000 {
            html.push_str(&format!(
                "<a href=\"/product/{index}/item-{index}\"><img src=\"p{index}.jpg\"><h3>Product {index}</h3></a>"
            ));
        }
        html.push_str("</main></body></html>");
        let catalog = summarize_var("page_source", &html);
        assert!(catalog.contains("links: 5000 total"), "{catalog}");
        assert!(
            catalog.chars().count() < 4_000,
            "catalog grew with the page: {} chars",
            catalog.chars().count()
        );
    }

    #[test]
    fn source_identifier_check_ignores_substrings() {
        assert!(source_references_identifier(
            "let rows = extract_items(page_source);",
            "page_source"
        ));
        assert!(source_references_identifier(
            "browser_page_source() == page_source",
            "page_source"
        ));
        assert!(!source_references_identifier(
            "let page_source_old = 1;",
            "page_source"
        ));
        assert!(!source_references_identifier(
            "my_page_source = 1;",
            "page_source"
        ));
        assert!(!source_references_identifier("let x = 1;", "page_source"));
    }

    #[test]
    fn http_first_guard_allows_http_and_rejects_hardcoded_secrets() {
        let http = http_first_recipe_problem(
            "visit nairaland.com and scrape the topics",
            r#"
            let response = http_get("https://www.nairaland.com/");
            if (is_challenge_page(response.body)) {
                browser_refresh_sniff("https://www.nairaland.com/");
                response = http_get_sniffed("https://www.nairaland.com/");
            }
            response.body
            "#,
        );
        assert!(http.is_none(), "{http:?}");

        let no_fallback = http_first_recipe_problem(
            "visit nairaland.com and scrape the topics",
            r#"let response = http_get("https://www.nairaland.com/"); response.body"#,
        );
        assert!(no_fallback.is_some(), "missing fallback must be repaired");

        let browser_only = http_first_recipe_problem(
            "scrape nairaland topics",
            r#"let page = browser_visit("https://www.nairaland.com/"); page.html"#,
        );
        assert!(
            browser_only.is_some(),
            "browser-only scraping must be repaired"
        );

        let sniffed = http_first_recipe_problem(
            "visit nairaland.com and scrape the topics",
            r#"
            let response = http_get("https://www.nairaland.com/");
            if (is_challenge_page(response.body)) {
                browser_refresh_sniff("https://www.nairaland.com/");
                response = http_get_sniffed("https://www.nairaland.com/");
            }
            response.body
            "#,
        );
        assert!(sniffed.is_none(), "{sniffed:?}");

        let hardcoded = http_first_recipe_problem(
            "visit nairaland.com",
            r#"let h = #{"cookie": "cf_clearance=secretvalue123"}; http_request("GET", "https://www.nairaland.com/", h, "")"#,
        );
        assert!(hardcoded.is_some());
        assert!(
            hardcoded.unwrap().contains("Never put"),
            "actionable guidance"
        );

        let api = http_first_recipe_problem(
            "clean the saved prices.csv file",
            r#"let response = http_get("https://api.example.com/prices"); response.body"#,
        );
        assert!(api.is_none(), "{api:?}");
    }

    #[test]
    fn sniffed_headers_use_context_cookies_without_exposing_values() {
        let context = crate::automation::model::PageRequestContext {
            url: "https://example.com/topics".to_string(),
            method: "GET".to_string(),
            request_headers: BTreeMap::from([
                ("user-agent".to_string(), "Browser/1.0".to_string()),
                ("accept".to_string(), "text/html".to_string()),
                ("cookie".to_string(), "stale=should_not_survive".to_string()),
                ("host".to_string(), "example.com".to_string()),
            ]),
            cookies: vec![
                crate::automation::model::CookieModel {
                    name: "cf_clearance".to_string(),
                    value: "fresh-cookie".to_string(),
                    domain: ".example.com".to_string(),
                    path: "/".to_string(),
                    secure: true,
                    http_only: true,
                    same_site: Some("Lax".to_string()),
                    expires_ms: None,
                },
                crate::automation::model::CookieModel {
                    name: "other".to_string(),
                    value: "other-value".to_string(),
                    domain: "other.test".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    http_only: false,
                    same_site: None,
                    expires_ms: None,
                },
            ],
            captured_at_ms: 1,
        };
        let headers = sniffed_request_headers(&context);
        let map: BTreeMap<_, _> = headers.into_iter().collect();
        assert_eq!(
            map.get("user-agent").map(String::as_str),
            Some("Browser/1.0")
        );
        assert_eq!(
            map.get("cookie").map(String::as_str),
            Some("cf_clearance=fresh-cookie")
        );
        assert!(!map.contains_key("host"));
        assert!(!map["cookie"].contains("stale"));
        assert!(!map["cookie"].contains("other-value"));

        let summary = sniff_summary(&context, true);
        let rendered = summary.to_string();
        assert!(rendered.contains("cf_clearance"));
        assert!(!rendered.contains("fresh-cookie"));
        assert!(!rendered.contains("Browser/1.0"));
        assert_eq!(summary["valuesIncluded"], false);
    }

    #[test]
    fn sniff_keys_survive_www_and_trailing_slash_redirects() {
        let keys = sniff_url_keys("https://nairaland.com/");
        assert!(
            keys.contains(&"https://nairaland.com".to_string()),
            "{keys:?}"
        );
        assert!(
            keys.contains(&"https://www.nairaland.com".to_string()),
            "{keys:?}"
        );
        let keys = sniff_url_keys("https://www.nairaland.com/");
        assert!(
            keys.contains(&"https://nairaland.com".to_string()),
            "{keys:?}"
        );
        assert_eq!(
            sniff_url_key("https://www.nairaland.com/"),
            "https://www.nairaland.com"
        );
    }

    #[test]
    fn origin_transport_keys_reuse_www_and_bare_hosts() {
        let keys = sniff_origin_keys("https://www.nairaland.com/topic/1");
        assert!(keys.contains(&"origin:https://www.nairaland.com".to_string()));
        assert!(keys.contains(&"origin:https://nairaland.com".to_string()));
    }

    #[test]
    fn batch_spec_serializes_without_touching_old_scripts() {
        let spec = ScriptSpec {
            source: "url".to_string(),
            version: 1,
            verified_output_hash: None,
            batch: Some(ScriptBatchSpec {
                file_path: "topics.csv".to_string(),
                format: "csv".to_string(),
                row_var: "row".to_string(),
                column_map: BTreeMap::from([("url".to_string(), "url".to_string())]),
                limit: Some(10),
                output_path: Some("out.json".to_string()),
            }),
        };
        let json = serde_json::to_string(&spec).expect("batch json");
        assert!(json.contains("\"filePath\":\"topics.csv\""), "{json}");
        let old: ScriptSpec = serde_json::from_str(r#"{"source":"1","version":1}"#).expect("old");
        assert!(old.batch.is_none());
    }

    #[test]
    fn challenge_and_html_detection_are_conservative() {
        assert!(looks_like_html_text(
            "<!doctype html><html><body>x</body></html>"
        ));
        assert!(looks_like_html_text("<div>hello</div>"));
        assert!(!looks_like_html_text(r#"{"ok":true}"#));
        assert!(is_challenge_page_fixture());
        assert!(!page_state_problem(
            "<!doctype html><html><body><main>real page</main></body></html>"
        )
        .is_some());
    }

    fn is_challenge_page_fixture() -> bool {
        let html = r#"<html><head><title>Just a moment...</title></head><body><p>Checking your browser</p></body></html>"#;
        page_state_problem(html).is_some()
    }

    #[test]
    fn category_descriptions_do_not_beat_real_topic_rows() {
        let html = r#"<html><body><main>
          <div class="board"><a href="/general">General</a><p>General entertainment discussion. No ads. Only use when no more specific board applies.</p></div>
          <div class="board"><a href="/science">Science</a><p>General science and technology discussion. No ads. Use when no more specific board applies.</p></div>
          <div class="board"><a href="/ads">Ads</a><p>How to advertise on this forum. No ads. Use when no more specific board applies.</p></div>
          <table><tbody>
            <tr><td><a href="/8778196/crowd-during-rise">I Last Witnessed This Kind Of Crowd</a></td><td>2</td></tr>
            <tr><td><a href="/8778197/need-a-laptop">Need A Laptop</a></td><td>7</td></tr>
            <tr><td><a href="/8778198/anyone-around">Anyone Around</a></td><td>1</td></tr>
          </tbody></table>
        </main></body></html>"#;
        let items = extract_items(html, None).expect("extract");
        let titles: Vec<String> = items
            .iter()
            .filter_map(|item| map_get(item, "title").and_then(dyn_str))
            .collect();
        assert_eq!(titles.len(), 3, "{titles:?}");
        assert!(titles.iter().any(|title| title.contains("Last Witnessed")));
        assert!(!titles
            .iter()
            .any(|title| title.contains("General entertainment")));
        assert!(!titles.iter().any(|title| title == "General"));
    }

    #[test]
    fn topic_name_uses_title_not_poster_for_non_commerce_cards() {
        let html = r#"<html><body><main>
          <article><h3><a href="/8778196/crowd">Crowd During Rise</a></h3><a href="/profile/ada">Ada</a></article>
          <article><h3><a href="/8778197/laptop">Need A Laptop</a></h3><a href="/profile/john">John</a></article>
          <article><h3><a href="/8778198/around">Anyone Around</a></h3><a href="/profile/ada">Ada</a></article>
        </main></body></html>"#;
        let items = extract_items(html, None).expect("extract");
        assert_eq!(
            map_get(&items[0], "name").and_then(dyn_str).as_deref(),
            Some("Crowd During Rise")
        );
        assert_eq!(
            map_get(&items[0], "author").and_then(dyn_str).as_deref(),
            Some("Ada")
        );
    }

    #[test]
    fn title_url_pair_grounding_rejects_category_description_rows() {
        let html = r#"<html><body><main>
          <div><a href="/entertainment">Entertainment</a><p>General entertainment discussion. No ads.</p></div>
          <div><a href="/8778196/crowd">Crowd During Rise</a></div>
          <div><a href="/8778197/laptop">Need A Laptop</a></div>
        </main></body></html>"#;
        let scope = BTreeMap::from([("page_source".to_string(), html.to_string())]);
        let bad =
            r#"[{"title":"General entertainment discussion. No ads.","url":"/entertainment"}]"#;
        let problem = output_grounding_problem(bad, "extract topics", &scope)
            .expect("description is not the title of that URL");
        assert!(problem.contains("SAME page item"), "{problem}");
        let good = r#"[{"title":"Crowd During Rise","url":"/8778196/crowd"}]"#;
        assert_eq!(
            output_grounding_problem(good, "extract topics", &scope),
            None
        );
    }

    #[test]
    fn oversized_dom_is_sanitized_without_losing_content() {
        let mut html = String::from("<html><head><meta name=\"x\" content=\"y\"></head><body><main><article><h1>Real title</h1><p>Real body text.</p>");
        for _ in 0..20_000 {
            html.push_str("<script>const noise = 1;</script>");
        }
        html.push_str("</article></main></body></html>");
        let clean = sanitize_dom_html(&html);
        assert!(
            clean.len() < html.len() / 10,
            "sanitizer did not shrink the DOM"
        );
        assert!(clean.contains("Real title"));
        assert!(clean.contains("Real body text."));
        assert!(!clean.contains("<script"));
        assert!(clean.contains("<main>"));
    }

    #[test]
    fn extract_article_reads_the_body_author_and_date_not_chrome() {
        let html = r#"<html><head>
            <meta name="author" content="Ada Poster">
            <meta property="article:published_time" content="2026-11-08T10:00:00Z">
          </head><body><header>Site menu</header>
          <main><article><h1>Crowd During Rise</h1>
            <p>The full topic body explains the event in detail.</p>
            <p>Another paragraph with real content.</p>
            <div class="comment">This comment must not be content.</div>
          </article></main><footer>Site footer</footer></body></html>"#;
        let article = extract_article(html, "https://example.test/1/crowd");
        let title = map_get(&article, "title")
            .and_then(dyn_str)
            .unwrap_or_default();
        let content = map_get(&article, "content")
            .and_then(dyn_str)
            .unwrap_or_default();
        let author = map_get(&article, "author")
            .and_then(dyn_str)
            .unwrap_or_default();
        let date = map_get(&article, "date")
            .and_then(dyn_str)
            .unwrap_or_default();
        assert_eq!(title, "Crowd During Rise");
        assert!(content.contains("full topic body"), "{content}");
        assert!(!content.contains("Site menu"), "{content}");
        assert!(!content.contains("must not be content"), "{content}");
        assert_ne!(content.trim(), title);
        assert_eq!(author, "Ada Poster");
        assert_eq!(date, "2026-11-08T10:00:00Z");
    }

    #[test]
    fn local_follow_recipe_reads_a_file_and_writes_json_details() {
        let (source, file) = local_follow_recipe(
            "read nairaland_topics.csv and visit each url for first 10 topics \
             and scrape each topic content, date/time posted, who posted it and url \
             and save all 10 as json file",
        )
        .expect("file-driven follow recipe");
        assert_eq!(file, "nairaland_topics_details.json");
        check_syntax(&source).expect("follow recipe parses");
        assert!(
            source.contains("read_document(\"nairaland_topics.csv\")"),
            "{source}"
        );
        assert!(source.contains("let limit = 10"), "{source}");
        assert!(source.contains("extract_article(page_html, u)"), "{source}");
        assert!(
            source.contains("write_json(\"nairaland_topics_details.json\""),
            "{source}"
        );
        assert!(source.contains("\"content\""), "{source}");
    }

    #[test]
    fn all_rows_refinement_infers_the_file_from_the_current_draft() {
        let source = r#"let rows = parse_csv("nairaland_topics.csv");
let first_row = rows[0];
let topic_url = first_row["url"];
let article = extract_article(http_get(topic_url).body, topic_url);
write_json("first_topic_post.json", article);
article
"#;
        let (recipe, file) = local_follow_recipe_with_source(
            "above code is for the first row, now do it for all remaining rows",
            source,
        )
        .expect("all-rows refinement");
        assert_eq!(file, "nairaland_topics_details.json");
        assert!(
            recipe.contains("read_document(\"nairaland_topics.csv\")"),
            "{recipe}"
        );
        assert!(recipe.contains("\"content\""), "{recipe}");
        assert!(recipe.contains("\"date\""), "{recipe}");
        assert!(recipe.contains("\"author\""), "{recipe}");
        check_syntax(&recipe).expect("all-rows recipe parses");
    }

    #[test]
    fn local_follow_recipe_collects_links_then_visits_each_detail_page() {
        let (source, file) = local_follow_recipe(
            "visit nairaland.com and scrape first 10 topics url and visit each urls \
             of the topics and scrape the topic content and save the topic title, \
             url and content for all the 10 topics as json file",
        )
        .expect("listing follow recipe");
        assert_eq!(file, "nairaland_details.json");
        check_syntax(&source).expect("listing follow recipe parses");
        assert!(source.contains("content_links(source_html)"), "{source}");
        assert!(source.contains("join_url(source_url, href)"), "{source}");
        assert!(source.contains("extract_article(page_html, u)"), "{source}");
        assert!(
            source.contains("write_json(\"nairaland_details.json\""),
            "{source}"
        );
    }

    #[test]
    fn local_follow_recipe_actually_visits_each_url_and_extracts_body() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test server");
        listener.set_nonblocking(true).expect("nonblocking");
        let address = listener.local_addr().expect("addr");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_server = Arc::clone(&stop);
        let server = std::thread::spawn(move || {
            while !stop_server.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buffer = [0u8; 4096];
                        let read = stream.read(&mut buffer).unwrap_or(0);
                        let request = String::from_utf8_lossy(&buffer[..read]);
                        let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                        let (_title, body) = if path == "/" {
                            (
                                "Listing".to_string(),
                                "<html><body><main><article><a href=\"/topic/1\">First Topic</a></article><article><a href=\"/topic/2\">Second Topic</a></article></main></body></html>".to_string(),
                            )
                        } else {
                            let title = if path.ends_with("/1") {
                                "First Topic"
                            } else {
                                "Second Topic"
                            };
                            (
                                title.to_string(),
                                format!(
                                    "<html><head><meta name=\"author\" content=\"Poster\"></head><body><main><article><h1>{title}</h1><p>This is the full body of {title} with enough detail to be a real post.</p></article></main></body></html>"
                                ),
                            )
                        };
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(response.as_bytes());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        let dir = tempfile::tempdir().expect("temp");
        std::fs::write(
            dir.path().join("topics.csv"),
            format!("title,url\nOne,http://{address}/1\nTwo,http://{address}/2\n"),
        )
        .expect("csv");
        let prompt = "read topics.csv and visit each url for first 2 topics and scrape each topic content and save title,url,content as json file";
        let (source, file) = local_follow_recipe(prompt).expect("recipe");
        assert_eq!(file, "topics_details.json");
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 42));
        let capture = Arc::clone(&ctx);
        let output = verify_script(&source, &BTreeMap::new(), ctx, None).expect("recipe runs");
        let pages = capture.captured_html();
        assert!(
            output_grounding_problem_with_pages(&output, prompt, &BTreeMap::new(), &pages)
                .is_none(),
            "the detail output must pass grounding"
        );
        let rows: serde_json::Value = serde_json::from_str(&output).expect("json output");
        let rows = rows.as_array().expect("array");
        assert_eq!(rows.len(), 2, "{output}");
        assert!(rows.iter().all(|row| {
            row.get("content")
                .and_then(|value| value.as_str())
                .is_some_and(|content| content.contains("full body"))
        }));

        let (listing_source, _) = local_follow_recipe(&format!(
            "visit http://{address}/ and scrape first 2 topics url and visit each urls and save title,url,content as json file"
        ))
        .expect("listing recipe");
        let output = verify_script(
            &listing_source,
            &BTreeMap::new(),
            Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 42)),
            None,
        )
        .expect("listing recipe runs");
        stop.store(true, Ordering::Relaxed);
        let _ = server.join();
        let listing_rows: serde_json::Value = serde_json::from_str(&output).expect("listing json");
        assert_eq!(listing_rows.as_array().map(Vec::len), Some(2), "{output}");
    }

    #[test]
    fn rendered_search_recipe_uses_the_browser_dom_and_never_title_only() {
        let (source, file) = local_rendered_search_recipe(
            "visit https://www.google.com/search?q=what+is+automation and scrape the \
             results and save to txt file",
        )
        .expect("rendered search recipe");
        assert!(file.ends_with("_search_results.txt"), "{file}");
        check_syntax(&source).expect("search recipe parses");
        assert!(source.contains("browser_visit(url)"), "{source}");
        assert!(source.contains("extract_article(html, url)"), "{source}");
        assert!(
            source.contains("text_lower(answer) != text_lower(title)"),
            "{source}"
        );
        assert!(source.contains("write_file("), "{source}");
    }

    #[test]
    fn detail_output_rejects_a_title_instead_of_body_content() {
        let html = "<html><body><main><article><h1>Crowd</h1><p>real body text that is long enough to count</p></article></main></body></html>";
        let bad = r#"[{"title":"Crowd","url":"https://example.test/1/crowd","content":"Crowd"}]"#;
        let problem = output_grounding_problem_with_pages(
            bad,
            "visit each topic URL and scrape its content",
            &BTreeMap::new(),
            &[html.to_string()],
        )
        .expect("the title is not the body");
        assert!(problem.contains("content"), "{problem}");
    }

    #[test]
    fn rendered_search_rejects_a_zero_result_text_shell() {
        let output =
            "Google AI Mode Search Results\n==============================\n\nTotal results: 0";
        let problem = output_grounding_problem(
            output,
            "scrape the search results and save to txt",
            &BTreeMap::new(),
        )
        .expect("zero results is not success");
        assert!(problem.contains("browser_visit"), "{problem}");
    }

    #[test]
    fn explicit_first_ten_wins_over_the_word_all() {
        let request = "scrape first 10 topics and save all the 10 topics as json";
        assert_eq!(explicit_item_limit(request), Some(10));
        assert!(!request_wants_all_items(request));
    }

    #[test]
    fn http_budget_allows_a_real_ten_page_follow_job() {
        assert_eq!(SCRIPT_MAX_HTTP_CALLS, 64);
    }

    #[test]
    fn nested_screenshot_is_catalogued_and_local_image_recipe_uses_it() {
        let dir = tempfile::tempdir().expect("temp");
        let nested = dir.path().join("screenshots").join("recordings");
        std::fs::create_dir_all(&nested).expect("nested");
        let path = nested.join("screenshot3.png");
        image::RgbaImage::from_pixel(20, 10, image::Rgba([1, 2, 3, 255]))
            .save(&path)
            .expect("png");
        let prompt = "read screenshot3.png and blur the worrd politics and save";
        let catalog = build_saved_file_catalog(dir.path(), prompt, true);
        assert!(
            catalog
                .text
                .contains("screenshots/recordings/screenshot3.png"),
            "{}",
            catalog.text
        );
        assert!(catalog.text.contains("20x10"), "{}", catalog.text);
        let (source, dest) = local_image_edit_recipe(prompt, dir.path()).expect("image recipe");
        assert!(
            source.contains("screenshots/recordings/screenshot3.png"),
            "{source}"
        );
        assert!(source.contains("image_blur_text"), "{source}");
        assert!(source.contains("politics"), "{source}");
        assert!(dest.contains("screenshot3"), "{dest}");
    }

    #[test]
    fn live_image_blur_fixture_runs_locally_when_env_is_set() {
        let Some(source_path) = std::env::var_os("KERES_IMAGE_BLUR_TEST") else {
            return;
        };
        let source_path = std::path::PathBuf::from(source_path);
        if !source_path.is_file() {
            return;
        }
        let dir = tempfile::tempdir().expect("temp");
        let nested = dir.path().join("screenshots").join("recordings");
        std::fs::create_dir_all(&nested).expect("nested");
        let stored = nested.join("screenshot3.png");
        std::fs::copy(&source_path, &stored).expect("copy fixture");
        let (source, output) = local_image_edit_recipe(
            "read screenshot3.png and blur the worrd politics and save",
            dir.path(),
        )
        .expect("image recipe");
        let ctx = Arc::new(ScriptCtx::new(dir.path().to_path_buf(), 1));
        let result = run_script(&source, &BTreeMap::new(), ctx).expect("image recipe runs");
        assert!(result.contains("screenshot3"), "{result}");
        let written = dir.path().join(&output);
        assert!(written.is_file(), "missing {written:?}");
        let info = crate::images::info(&written).expect("written image");
        assert!(info.width > 0 && info.height > 0);
    }

    #[test]
    fn local_topic_recipe_uses_all_items_and_a_site_derived_csv_name() {
        let (source, file) = local_http_page_recipe(
            "visit nairaland.com and scrape each topic title and url and save as csv",
            &BTreeMap::new(),
        )
        .expect("local topic recipe");
        assert_eq!(file, "nairaland_topics.csv");
        assert!(source.contains("content_links"), "{source}");
        assert!(
            source.contains("text_starts_with(shape, \"/:id/\")"),
            "{source}"
        );
        assert!(
            source.contains("write_csv(\"nairaland_topics.csv\""),
            "{source}"
        );
        assert!(!source.contains("first_rows"), "{source}");
    }

    #[test]
    fn all_items_request_rejects_a_single_row_when_the_page_has_many() {
        let html = r#"<html><body><main>
          <a href="/1/alpha">Alpha</a><a href="/2/beta">Beta</a>
          <a href="/3/gamma">Gamma</a><a href="/4/delta">Delta</a>
        </main></body></html>"#;
        let one = serde_json::json!([{"title":"Alpha","url":"/1/alpha"}]);
        let problem = listing_completeness_problem(
            &one,
            html,
            "scrape each topics and save the title and url",
        )
        .expect("one row is incomplete for an all-items request");
        assert!(problem.contains("only 1"), "{problem}");
        let all = serde_json::json!([
            {"title":"Alpha","url":"/1/alpha"},
            {"title":"Beta","url":"/2/beta"},
            {"title":"Gamma","url":"/3/gamma"},
            {"title":"Delta","url":"/4/delta"}
        ]);
        assert!(
            listing_completeness_problem(
                &all,
                html,
                "scrape each topics and save the title and url"
            )
            .is_none(),
            "all four detail rows are a complete answer"
        );
        assert!(request_wants_all_items("extract each topic title and url"));
        assert!(!request_wants_all_items("extract the first 5 topics"));
    }

    #[test]
    fn content_links_dedupe_and_page_evidence_names_real_samples() {
        let html = r#"<html><head><title>Forum</title></head><body><main>
          <div class="row"><a href="/8778196/crowd">Crowd During Rise</a></div>
          <div class="row"><a href="/8778196/crowd">Crowd During Rise</a></div>
          <div class="row"><a href="/8778197/laptop">Need A Laptop</a></div>
          <div class="row"><a href="/8778198/around">Anyone Around</a></div>
        </main></body></html>"#;
        let links = content_links(html).expect("links");
        assert_eq!(links.len(), 3);
        let evidence = page_evidence(html, "https://example.test/");
        assert!(evidence.contains("Crowd During Rise"), "{evidence}");
        assert!(evidence.contains("Need A Laptop"), "{evidence}");
        assert!(
            evidence.contains("Candidate repeated sections"),
            "{evidence}"
        );
        assert!(!evidence.to_ascii_lowercase().contains("cf_clearance"));
    }

    #[test]
    fn browser_need_is_decided_by_actual_primitives_not_http() {
        assert!(!script_requires_browser(
            "let r = http_get(\"https://example.test\"); r.body"
        ));
        assert!(script_requires_browser("page_source.len()"));
        assert!(script_requires_browser(
            "browser_refresh_sniff(url); http_get_sniffed(url)"
        ));
        assert!(script_requires_browser("browser_fetch(url)"));
    }

    #[test]
    fn local_value_recipe_fills_a_picked_input_from_a_captured_email() {
        let mut vars = BTreeMap::new();
        vars.insert("email".to_string(), "person@example.com".to_string());
        let recipe = local_value_recipe(
            "put the email address in this field",
            "input[name=email]",
            &vars,
        )
        .expect("captured email must feed the fill");
        assert_eq!(recipe.kind, TargetRecipeKind::Fill);
        assert!(recipe.source.contains("browser_fill"), "{}", recipe.source);
        assert!(recipe.source.contains(", email)"), "{}", recipe.source);
        check_syntax(&recipe.source).expect("fill recipe parses");
    }

    #[test]
    fn local_value_recipe_uses_an_explicit_placeholder_and_ignores_ambiguous_values() {
        let mut vars = BTreeMap::new();
        vars.insert("email".to_string(), "person@example.com".to_string());
        vars.insert("backup".to_string(), "other@example.com".to_string());
        let explicit = local_value_recipe("fill this with {{email}}", "input[name=email]", &vars)
            .expect("explicit placeholder");
        assert!(explicit.source.contains(", email)"), "{}", explicit.source);
        // Two plausible email-shaped values with no name match is ambiguous:
        // stay with the model instead of guessing.
        assert!(local_value_recipe("put the value here", "input[name=x]", &vars).is_none());
    }

    #[test]
    fn picked_element_text_is_an_exact_browser_recipe() {
        let recipe = local_target_recipe(
            "give me the text of this picked element",
            r#"body > main > table.boards:nth-of-type(1) > tbody > tr:nth-of-type(1) > th > h3"#,
        )
        .expect("text intent");
        assert_eq!(recipe.kind, TargetRecipeKind::Text);
        assert!(recipe.source.contains("browser_get_text"));
        assert!(recipe.source.contains("table.boards"));
        assert!(!recipe.source.contains("page_source"));
        check_syntax(&recipe.source).expect("recipe parses");
    }

    #[test]
    fn picked_element_recipes_escape_selectors_and_cover_actions() {
        let weird = r#"a[data-title="say \"hi\""]"#;
        let text = local_target_recipe("read this", weird).expect("text");
        check_syntax(&text.source).expect("escaped selector parses");

        let click = local_target_recipe("wait for it then click", "#save").expect("click");
        assert_eq!(click.kind, TargetRecipeKind::Click);
        assert!(click.source.contains("browser_wait_selector"));
        assert!(click.source.contains("browser_click"));
        check_syntax(&click.source).expect("click parses");

        let html = local_target_recipe("give me the html", "#post").expect("html");
        assert_eq!(html.kind, TargetRecipeKind::Html);
        assert!(html.source.contains("browser_get_html"));

        let href = local_target_recipe("give me the link url", "a.next").expect("href");
        assert_eq!(href.kind, TargetRecipeKind::Attribute);
        assert!(href.source.contains("\"href\""));

        let attr = local_target_recipe("read attribute data-id", "#row").expect("attr");
        assert!(attr.source.contains("\"data-id\""));
    }

    #[test]
    fn picked_element_is_not_forced_into_a_text_recipe_for_judgment() {
        assert!(
            local_target_recipe("choose the best invoice on this page", "#row").is_none(),
            "a judgment request must stay with the model"
        );
        assert!(local_target_recipe("give me text of this", "").is_none());
        assert!(
            local_target_recipe("extract all links from this picked element", "#list").is_none(),
            "a picked container with a collection request must stay with the model"
        );
    }

    #[test]
    fn http_result_carries_url_without_changing_body() {
        let value = http_result(200, "hello".to_string(), "https://example.test/x");
        let json = dynamic_to_json(value).unwrap();
        assert_eq!(json["status"], 200);
        assert_eq!(json["url"], "https://example.test/x");
        assert_eq!(json["body"], "hello");
    }

    struct ScriptTestTts {
        calls: Arc<AtomicU32>,
    }

    impl crate::media::tts::TtsProvider for ScriptTestTts {
        fn synthesize(
            &self,
            _text: &str,
            _voice: &str,
        ) -> Result<crate::media::tts::TtsAudio, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(crate::media::tts::TtsAudio {
                mp3: vec![1, 2, 3],
                words: vec![crate::media::tts::TtsWord {
                    start_ms: 0,
                    duration_ms: 300,
                    text: "Hello".to_string(),
                }],
                duration_ms: 950,
            })
        }
    }

    struct ScriptTestRunner {
        calls: Arc<AtomicU32>,
    }

    impl crate::media::render::ProcessRunner for ScriptTestRunner {
        fn run(
            &self,
            _program: &Path,
            args: &[String],
            cwd: &Path,
            _timeout: Duration,
        ) -> Result<(), String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(last) = args.last() {
                let path = if Path::new(last).is_absolute() {
                    PathBuf::from(last)
                } else {
                    cwd.join(last)
                };
                std::fs::write(path, b"fake-render").map_err(|error| error.to_string())?;
            }
            Ok(())
        }
    }

    fn media_runtime(
        root: &Path,
        tts_calls: Arc<AtomicU32>,
        render_calls: Arc<AtomicU32>,
    ) -> Arc<crate::media::MediaRuntime> {
        Arc::new(
            crate::media::MediaRuntime::new(root.join("tools"), root.join("temp"))
                .with_tts(Arc::new(ScriptTestTts { calls: tts_calls }))
                .with_ffmpeg(PathBuf::from("ffmpeg-test"))
                .with_runner(Arc::new(ScriptTestRunner {
                    calls: render_calls,
                })),
        )
    }

    fn media_recipe() -> &'static str {
        r#"
        let ms = tts_generate("Hello world", "en-US-AndrewNeural", "temp/voice.mp3", "temp/voice.ass");
        render_timeline(
            [#{clip_path: "clip.mp4", audio_path: "temp/voice.mp3", ass_path: "temp/voice.ass", duration_ms: ms, transition: "fade"}],
            "",
            "exports/short.mp4"
        )
        "#
    }

    #[test]
    fn media_primitives_require_a_wired_runtime() {
        let ctx = Arc::new(ScriptCtx::new(
            std::env::temp_dir().join("keres-script-media-unwired-test"),
            1,
        ));
        let err = run_script(
            r#"tts_generate("hi", "en-US-AndrewNeural", "a.mp3", "a.ass");"#,
            &BTreeMap::new(),
            ctx,
        )
        .unwrap_err();
        assert_eq!(err.code, "SCRIPT_RUNTIME");
        assert!(err.message.contains("not configured"), "{}", err.message);
    }

    #[test]
    fn media_dry_run_validates_without_network_or_files() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::write(workspace.join("clip.mp4"), b"clip").unwrap();
        let tts_calls = Arc::new(AtomicU32::new(0));
        let render_calls = Arc::new(AtomicU32::new(0));
        let ctx = Arc::new(
            ScriptCtx::new(workspace.clone(), 7)
                .with_media(media_runtime(
                    dir.path(),
                    Arc::clone(&tts_calls),
                    Arc::clone(&render_calls),
                ))
                .with_dry_run(),
        );
        let out = run_script(media_recipe(), &BTreeMap::new(), ctx).unwrap();
        assert!(out.contains("dry-run: would render 1 scene(s)"), "{out}");
        assert!(out.contains("950 ms"), "{out}");
        assert_eq!(tts_calls.load(Ordering::SeqCst), 0);
        assert_eq!(render_calls.load(Ordering::SeqCst), 0);
        assert!(!workspace.join("temp").exists());
        assert!(!workspace.join("exports").exists());
    }

    #[test]
    fn media_tts_and_render_execute_against_injected_fakes() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        std::fs::write(workspace.join("clip.mp4"), b"clip").unwrap();
        let tts_calls = Arc::new(AtomicU32::new(0));
        let render_calls = Arc::new(AtomicU32::new(0));
        let ctx = Arc::new(
            ScriptCtx::new(workspace.clone(), 7).with_media(media_runtime(
                dir.path(),
                Arc::clone(&tts_calls),
                Arc::clone(&render_calls),
            )),
        );
        let out = run_script(media_recipe(), &BTreeMap::new(), ctx).unwrap();
        assert!(
            out.contains("wrote 1 scene(s) (950 ms) to exports/short.mp4"),
            "{out}"
        );
        assert_eq!(tts_calls.load(Ordering::SeqCst), 1);
        assert_eq!(render_calls.load(Ordering::SeqCst), 1);
        assert!(workspace.join("temp/voice.mp3").is_file());
        let subs = std::fs::read_to_string(workspace.join("temp/voice.ass")).unwrap();
        assert!(subs.contains("{\\kf30}HELLO"), "{subs}");
        assert_eq!(
            std::fs::read(workspace.join("exports/short.mp4")).unwrap(),
            b"fake-render"
        );
    }

    #[test]
    fn media_primitives_reject_bad_schema_traversal_and_extensions() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let build = || {
            Arc::new(
                ScriptCtx::new(workspace.clone(), 1)
                    .with_media(media_runtime(
                        dir.path(),
                        Arc::new(AtomicU32::new(0)),
                        Arc::new(AtomicU32::new(0)),
                    ))
                    .with_dry_run(),
            )
        };
        let err = run_script(
            r#"render_timeline([#{clip: "clip.mp4", duration_ms: 1000}], "", "out.mp4");"#,
            &BTreeMap::new(),
            build(),
        )
        .unwrap_err();
        assert!(err.message.contains("unknown field"), "{}", err.message);

        let err = run_script(
            r#"render_timeline([#{clip_path: "../escape.mp4", duration_ms: 1000}], "", "out.mp4");"#,
            &BTreeMap::new(),
            build(),
        )
        .unwrap_err();
        assert!(err.message.contains("workspace"), "{}", err.message);

        let err = run_script(
            r#"render_timeline([#{clip_path: "clip.mp4", duration_ms: 1000}], "", "out.mov");"#,
            &BTreeMap::new(),
            build(),
        )
        .unwrap_err();
        assert!(err.message.contains(".mp4"), "{}", err.message);

        let err = run_script(
            r#"tts_generate("hi", "en-US-AndrewNeural", "voice.mp3", "voice.txt");"#,
            &BTreeMap::new(),
            build(),
        )
        .unwrap_err();
        assert!(err.message.contains(".ass"), "{}", err.message);
    }

    #[test]
    fn media_primitives_are_reserved_and_documented() {
        assert!(RESERVED_IDENTIFIERS.contains(&"tts_generate"));
        assert!(RESERVED_IDENTIFIERS.contains(&"render_timeline"));
        assert!(unknown_primitive_references(
            r#"tts_generate("hi", "en-US-AndrewNeural", "a.mp3", "a.ass"); render_timeline([], "", "a.mp4");"#
        )
        .is_empty());
        assert!(SCRIPT_GENERATION_GUIDE.contains("tts_generate(text, voice, out_mp3, out_ass)"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("render_timeline(scenes, music_path, out_mp4)"));
        assert!(SCRIPT_GENERATION_GUIDE.contains("Edge Read Aloud"));
    }
}
