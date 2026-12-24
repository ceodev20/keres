//! BiDi session adapter (Stages 9–10).
//!
//! Wraps a persistent WebDriver BiDi connection. **Shared by stock Gecko and the
//! Camoufox variant** — both expose a BiDi endpoint at `ws://<host>:<port>/session`
//! and are resolved through the same adapter (ADR-007: engine variants never
//! substitute protocols silently).
//!
//! BiDi facts that shape this adapter (verified live in Stage 5, `docs/protocols/BIDI.md`):
//! - a session is bound to its WebSocket: creating it via `session.new`, ending it
//!   by closing the connection (no working `session.end`);
//! - commands must be sent one at a time and awaited (flooding drops responses);
//! - subscriptions are established with `session.subscribe` after `session.new`;
//! - DOM node references are returned as `{type:"node", sharedId}` values and
//!   reused as `script.callFunction` arguments.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::sync::broadcast;

use crate::automation::model::{
    CookieModel, DialogInfo, DialogKind, FrameInfo, NavigationResult, NavigationStatus,
    NavigationWaitUntil, PageSnapshot, RouteAction, ScreenshotData, ScreenshotFormat,
    ScreenshotMode, ScreenshotOptions, SnapshotElement, SnapshotLimits, StorageEntry, StorageType,
    UrlPattern,
};
use crate::automation::waits::url_matches;
use crate::engines::protocol::automation::{
    encode_frame_handle, parse_element_handle, AutomationBackend,
};
use crate::engines::protocol::client::ProtocolClient;
use crate::engines::protocol::js;
use crate::engines::protocol::session::NativePage;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

const PAGE_LIFECYCLE_EVENTS: &[&str] = &[
    "browsingContext.contextCreated",
    "browsingContext.contextDestroyed",
    "browsingContext.navigationStarted",
    "browsingContext.navigationCommitted",
    "browsingContext.domContentLoaded",
    "browsingContext.load",
    "browsingContext.userPromptOpened",
    "browsingContext.userPromptClosed",
    "log.entryAdded",
];

/// One declarative network rule registered for a context.
#[derive(Clone)]
struct RouteRule {
    pattern: UrlPattern,
    action: RouteAction,
}

pub struct BidiSession {
    client: Arc<ProtocolClient>,
    #[allow(dead_code)]
    session_id: String,
    dialogs: Arc<Mutex<HashMap<String, DialogInfo>>>,
    /// Declarative network routes per top-level context (Stage 12B). The
    /// capability matrix gates execution until validated live.
    routes: Arc<Mutex<HashMap<String, Vec<RouteRule>>>>,
    intercepts: Arc<Mutex<HashMap<String, HashSet<String>>>>,
    watcher_started: AtomicBool,
}

type HashMap<K, V> = std::collections::HashMap<K, V>;

/// Firefox's RemoteAgent occasionally stalls answering the very first
/// `session.new` on a cold start (observed 10–30 s). A single 10 s response
/// timeout therefore turned first connects into flaky failures — and each
/// leaked attempt consumed one of Firefox's scarce active sessions ("Maximum
/// number of active sessions" on the next try). Retry the establishment
/// command a bounded number of times with backoff inside a total budget
/// (kept under the session layer's handshake ceiling). Timeouts, refused /
/// closed connections, and agent-not-ready error responses retry; the
/// session-cap error ("Maximum number of active sessions") fails
/// immediately, and a failed `session.new` holds no session so retries
/// cannot leak slots.
const SESSION_NEW_MAX_ATTEMPTS: u32 = 10;
const SESSION_NEW_BUDGET: std::time::Duration = std::time::Duration::from_secs(75);
const SESSION_NEW_FIRST_GAP: std::time::Duration = std::time::Duration::from_secs(1);
const SESSION_NEW_MAX_GAP: std::time::Duration = std::time::Duration::from_secs(8);

fn establish_session(client: &ProtocolClient) -> Result<Value, KeresError> {
    new_with_retry(|| client.command("session.new", serde_json::json!({ "capabilities": {} })))
}

/// True for establishment failures worth retrying: timeouts, refused/closed
/// connections, and agent-not-ready error responses. The session-cap error is
/// terminal — retrying it only burns the budget one slot at a time.
fn retryable_session_new_error(error: &KeresError) -> bool {
    if error.code == "ENGINE_BIDI_SESSION_FAILED"
        && error.message.contains("Maximum number of active sessions")
    {
        return false;
    }
    matches!(
        error.code,
        "ENGINE_BIDI_RESPONSE_TIMEOUT"
            | "ENGINE_BIDI_CONNECT_FAILED"
            | "ENGINE_BIDI_SESSION_FAILED"
    )
}

fn new_with_retry<F>(mut send: F) -> Result<Value, KeresError>
where
    F: FnMut() -> Result<Value, KeresError>,
{
    new_with_retry_budget(
        &mut send,
        SESSION_NEW_MAX_ATTEMPTS,
        SESSION_NEW_BUDGET,
        SESSION_NEW_FIRST_GAP,
    )
}

fn new_with_retry_budget<F>(
    send: &mut F,
    max_attempts: u32,
    budget: std::time::Duration,
    first_gap: std::time::Duration,
) -> Result<Value, KeresError>
where
    F: FnMut() -> Result<Value, KeresError>,
{
    let started = std::time::Instant::now();
    let mut gap = first_gap;
    let mut last: Option<KeresError> = None;
    for attempt in 1..=max_attempts {
        match send() {
            Ok(value) => return Ok(value),
            Err(error) if retryable_session_new_error(&error) => {
                if started.elapsed() + gap >= budget {
                    return Err(error);
                }
                log::warn!(
                    target: "keres::engines::protocol",
                    "bidi session.new attempt {attempt}/{max_attempts} failed ({}); retrying in {} ms",
                    error.code,
                    gap.as_millis(),
                );
                last = Some(error);
                std::thread::sleep(gap);
                gap = (gap * 2).min(SESSION_NEW_MAX_GAP);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last.unwrap_or_else(|| KeresError::engine_bidi_session_failed("session.new failed")))
}

impl BidiSession {
    pub fn connect(endpoint: &RuntimeEndpoint) -> Result<Self, KeresError> {
        let ws_url = format!("ws://{}:{}/session", endpoint.host, endpoint.port);
        let client = tauri::async_runtime::block_on(ProtocolClient::connect(&ws_url, "bidi"))?;
        let session_new = establish_session(&client)?;
        let session_id = session_new
            .get("sessionId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_bidi_session_failed("session.new returned no sessionId")
            })?
            .to_string();
        // Subscribe to page lifecycle events. Sent one at a time and awaited.
        client.command(
            "session.subscribe",
            serde_json::json!({ "events": PAGE_LIFECYCLE_EVENTS }),
        )?;
        let session = Self {
            client,
            session_id,
            dialogs: Arc::new(Mutex::new(HashMap::new())),
            routes: Arc::new(Mutex::new(HashMap::new())),
            intercepts: Arc::new(Mutex::new(HashMap::new())),
            watcher_started: AtomicBool::new(false),
        };
        session.start_watcher();
        Ok(session)
    }

    /// Evaluates an expression in the page, returning the serialized value.
    /// `maxObjectDepth` is raised so plain objects/arrays (snapshots, storage,
    /// state) serialize fully; `maxDomDepth` stays 0 so node references are
    /// compact.
    fn evaluate_value(&self, context: &str, expression: &str) -> Result<Value, KeresError> {
        let result = self.client.command(
            "script.evaluate",
            serde_json::json!({
                "expression": expression,
                "target": { "context": context },
                "awaitPromise": true,
                "resultOwnership": "root",
                "serializationOptions": { "maxDomDepth": 0, "maxObjectDepth": 100 }
            }),
        )?;
        bidi_result_value(&result)
    }

    /// Evaluates a selector-based JS function on the page, returning the
    /// by-value result. `args` is an array of `{ "value": ... }` call arguments
    /// appended after the selector (values are unwrapped).
    fn evaluate_on_selector(
        &self,
        context: &str,
        handle: &str,
        function_declaration: &str,
        args: Value,
    ) -> Result<Value, KeresError> {
        // Handles may be frame-scoped (encoded by `resolve_frame_element`);
        // such actions evaluate directly in the child browsing context.
        let (frame, selector) = parse_element_handle(handle);
        let selector_json = serde_json::to_string(selector).unwrap_or_default();
        // Shadow-piercing selectors (`host >>> inner`) are resolved by the
        // shared in-page helper; the function receives the element itself.
        let mut parts = vec![format!("__keresResolveEl({selector_json})")];
        if let Some(items) = args.as_array() {
            for item in items {
                let inner = item.get("value").cloned().unwrap_or_else(|| item.clone());
                parts.push(serde_json::to_string(&inner).unwrap_or_default());
            }
        }
        let expression = format!(
            "(function() {{ {helpers} return ({function_declaration})({args}); }})()",
            helpers = js::shadow_query_helpers(),
            args = parts.join(", ")
        );
        self.evaluate_value(frame.unwrap_or(context), &expression)
    }

    /// Resolves a locator to a stable CSS selector.
    ///
    /// When the page's own context has no match, direct child browsing
    /// contexts are tried in tree order and the first hit comes back as a
    /// frame-scoped handle (every action path already evaluates those in
    /// the child context). Without this, any content rendered inside an
    /// iframe — e.g. a mail body in an embedded viewer — is unaddressable
    /// even though the locator matches it there.
    fn resolve_element_selector(
        &self,
        context: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<String, KeresError> {
        let expression = js::resolve_selector_expression(locator);
        let value = self.evaluate_value(context, &expression)?;
        if let Some(selector) = value.as_str() {
            return Ok(selector.to_string());
        }
        if let Some(handle) = self.resolve_in_child_contexts(context, &expression) {
            return Ok(handle);
        }
        Err(KeresError::element_not_found(
            "the locator did not match an element",
        ))
    }

    /// Tries the (already built) resolve expression in each child browsing
    /// context of OUR page, first hit wins. Sibling tabs' subtrees are
    /// never candidates: getTree lists every window, and the old fallback
    /// swept all of them — resolving (and clicking) an element in the WRONG
    /// tab when two pages had similar content. Per-context failures are
    /// skipped, never fatal.
    fn resolve_in_child_contexts(&self, context: &str, expression: &str) -> Option<String> {
        // Rooted at our own page when the build supports it (smaller
        // payload, no cross-tab data at all); root-less plus an id search
        // otherwise — still scoped to our subtree either way.
        let tree = self
            .client
            .command(
                "browsingContext.getTree",
                serde_json::json!({ "root": context, "maxDepth": 2 }),
            )
            .or_else(|_| {
                self.client.command(
                    "browsingContext.getTree",
                    serde_json::json!({ "maxDepth": 2 }),
                )
            })
            .ok()?;
        let contexts = tree.get("contexts").and_then(|v| v.as_array())?;
        let own = find_context_node(contexts, context)?;
        let children = own.get("children").cloned().unwrap_or_default();
        let mut frames: Vec<FrameInfo> = Vec::new();
        collect_bidi_contexts(children, Some(context.to_string()), &mut frames);
        for frame in frames {
            let value = match self.evaluate_value(&frame.frame_id, expression) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if let Some(selector) = value.as_str() {
                return Some(encode_frame_handle(&frame.frame_id, selector));
            }
        }
        None
    }

    fn element_rect(
        &self,
        context: &str,
        selector: &str,
    ) -> Result<(f64, f64, f64, f64), KeresError> {
        let value = self.evaluate_on_selector(
            context,
            selector,
            js::element_rect_expression(),
            serde_json::json!([]),
        )?;
        Ok((
            value.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
            value.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
            value.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0),
            value.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0),
        ))
    }

    fn pointer_actions(
        &self,
        context: &str,
        x: f64,
        y: f64,
        button: i64,
    ) -> Result<(), KeresError> {
        // A background window swallows synthesised input, exactly like
        // Chromium's. `browsingContext.activate` brings the tab forward;
        // older Firefox builds do not have the command, and then the input
        // is delivered anyway (the window is already the active one).
        let _ = self.client.command(
            "browsingContext.activate",
            serde_json::json!({ "context": context }),
        );
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "pointer",
                    "id": "mouse",
                    "parameters": { "pointerType": "mouse" },
                    "actions": [
                        { "type": "pointerMove", "x": x as i64, "y": y as i64, "duration": 0, "origin": "viewport" },
                        { "type": "pointerDown", "button": button },
                        { "type": "pointerUp", "button": button }
                    ]
                }]
            }),
        )?;
        Ok(())
    }

    fn key_sequence(&self, context: &str, keys: &[String]) -> Result<(), KeresError> {
        let mut actions = Vec::new();
        for key in keys {
            actions.push(serde_json::json!({ "type": "keyDown", "value": key }));
            actions.push(serde_json::json!({ "type": "keyUp", "value": key }));
        }
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "key",
                    "id": "keyboard",
                    "actions": actions
                }]
            }),
        )?;
        Ok(())
    }

    fn wait_for_load(&self, context: &str, wait: NavigationWaitUntil) -> Result<(), KeresError> {
        let deadline = crate::runtime::model::now_millis()
            .saturating_add(crate::automation::model::timeouts::NAVIGATION_MS);
        loop {
            // A transient evaluate error during the navigation transition means
            // "still navigating": retry rather than fail, bounded by the deadline.
            let state = match self.evaluate_value(context, js::page_state_expression()) {
                Ok(state) => state,
                Err(error) => {
                    if crate::runtime::model::now_millis() >= deadline {
                        return Err(error);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                }
            };
            let ready = state
                .get("readyState")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let done = match wait {
                NavigationWaitUntil::Commit | NavigationWaitUntil::DomContentLoaded => {
                    ready != "loading"
                }
                NavigationWaitUntil::Load | NavigationWaitUntil::NetworkIdle => ready == "complete",
            };
            if done {
                return Ok(());
            }
            if crate::runtime::model::now_millis() >= deadline {
                return Err(KeresError::navigation_timeout(context));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    fn parse_snapshot(&self, value: Value, context: &str) -> Result<PageSnapshot, KeresError> {
        let elements = value.get("elements").cloned().unwrap_or_default();
        let truncated = value
            .get("truncated")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok(PageSnapshot {
            page_id: context.to_string(),
            url: value
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            title: value
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            elements: parse_snapshot_elements(&elements),
            truncated,
        })
    }

    fn start_watcher(&self) {
        if self.watcher_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let events = self.client.subscribe_events();
        let dialogs = Arc::clone(&self.dialogs);
        let client = Arc::clone(&self.client);
        let routes = Arc::clone(&self.routes);
        std::thread::Builder::new()
            .name("bidi-automation-watcher".to_string())
            .spawn(move || {
                let mut rx = events;
                loop {
                    match rx.blocking_recv() {
                        Ok(value) => {
                            let params = value.get("params").cloned().unwrap_or_default();
                            let method = value
                                .get("method")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default();
                            match method {
                                "browsingContext.userPromptOpened" => {
                                    let context = params
                                        .get("context")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string();
                                    let kind = match params
                                        .get("type")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                    {
                                        "alert" => DialogKind::Alert,
                                        "confirm" => DialogKind::Confirm,
                                        "prompt" => DialogKind::Prompt,
                                        "beforeunload" => DialogKind::BeforeUnload,
                                        _ => DialogKind::Other,
                                    };
                                    dialogs.lock().unwrap().insert(
                                        context.clone(),
                                        DialogInfo {
                                            page_id: context,
                                            kind,
                                            message: params
                                                .get("message")
                                                .and_then(|v| v.as_str())
                                                .unwrap_or_default()
                                                .to_string(),
                                            default_value: params
                                                .get("defaultValue")
                                                .and_then(|v| v.as_str())
                                                .map(str::to_string),
                                        },
                                    );
                                }
                                "browsingContext.userPromptClosed" => {
                                    let context = params
                                        .get("context")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default();
                                    dialogs.lock().unwrap().remove(context);
                                }
                                "network.beforeRequestSent"
                                    if params
                                        .get("isBlocked")
                                        .and_then(|v| v.as_bool())
                                        .unwrap_or(false) =>
                                {
                                    // Declarative routes for blocked requests.
                                    // Execution is capability-gated upstream;
                                    // this handler only sees traffic when the
                                    // matrix claims interception support. The
                                    // arm guard skips non-blocked requests,
                                    // which carry no route semantics.
                                    let request_id = params
                                        .pointer("/request/id")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string();
                                    let context = params
                                        .get("context")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string();
                                    let url = params
                                        .pointer("/request/url")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default()
                                        .to_string();
                                    let action = {
                                        let map = routes.lock().unwrap();
                                        map.get(&context).and_then(|rules| {
                                            rules
                                                .iter()
                                                .rev()
                                                .find(|rule| url_matches(&rule.pattern, &url))
                                                .map(|rule| rule.action.clone())
                                        })
                                    };
                                    let outcome = match action {
                                        Some(RouteAction::Abort) => client.command(
                                            "network.failRequest",
                                            serde_json::json!({
                                                "request": request_id,
                                                "errorText": "Failed"
                                            }),
                                        ),
                                        Some(RouteAction::Fulfill {
                                            status,
                                            headers,
                                            body_base64,
                                        }) => {
                                            let header_list: Vec<Value> = headers
                                                .iter()
                                                .map(|(name, value)| {
                                                    serde_json::json!(
                                                        { "name": name, "value": value }
                                                    )
                                                })
                                                .collect();
                                            let mut response = serde_json::json!({
                                                "request": request_id,
                                                "statusCode": status,
                                            });
                                            if !header_list.is_empty() {
                                                response["headers"] = Value::Array(header_list);
                                            }
                                            if let Some(body) = body_base64 {
                                                response["body"] = serde_json::json!(
                                                    { "type": "base64", "value": body }
                                                );
                                            }
                                            client.command("network.provideResponse", response)
                                        }
                                        None => client.command(
                                            "network.continueRequest",
                                            serde_json::json!({ "request": request_id }),
                                        ),
                                    };
                                    if let Err(error) = outcome {
                                        log::warn!(
                                            "bidi route handling failed for {url}: {}",
                                            error.message
                                        );
                                        let _ = client.command(
                                            "network.continueRequest",
                                            serde_json::json!({ "request": request_id }),
                                        );
                                    }
                                }
                                "network.beforeRequestSent" => {}
                                _ => {}
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            })
            .expect("failed to spawn BiDi automation watcher");
    }

    fn automation_error(&self, operation: &str, error: KeresError) -> KeresError {
        log::warn!("bidi automation {operation} failed: {}", error.message);
        error
    }
}

impl crate::engines::protocol::BrowserSession for BidiSession {
    fn protocol(&self) -> &'static str {
        "bidi"
    }

    fn list_pages(&self) -> Result<Vec<NativePage>, KeresError> {
        // getTree races tab churn (fresh-profile startup bursts open/close
        // tabs mid-list) and occasionally answers with an error instead of a
        // tree. Retry briefly: a census is read-only, so retrying is safe,
        // and it keeps a transient blip from ever reaching the caller.
        let mut last_error: Option<KeresError> = None;
        for attempt in 1..=3 {
            match self.client.command(
                "browsingContext.getTree",
                serde_json::json!({ "maxDepth": 1 }),
            ) {
                Ok(result) => {
                    let contexts = result
                        .get("contexts")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    return Ok(contexts
                        .into_iter()
                        .filter_map(|context| {
                            let native_id = context.get("context")?.as_str()?.to_string();
                            Some(NativePage {
                                native_id,
                                url: context
                                    .get("url")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string(),
                                title: context
                                    .get("title")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string(),
                            })
                        })
                        .collect());
                }
                Err(error) => {
                    log::debug!(
                        target: "keres::engines::protocol",
                        "bidi getTree attempt {attempt}/3 failed ({}); retrying",
                        error.code,
                    );
                    last_error = Some(error);
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
            }
        }
        Err(last_error.unwrap_or_else(|| {
            KeresError::engine_bidi_session_failed("browsingContext.getTree failed")
        }))
    }

    fn create_page(&self) -> Result<NativePage, KeresError> {
        // New tabs open in the BACKGROUND. A foreground create hangs some
        // Gecko-family builds headless (Camoufox 152 never answers
        // `{type: tab}` but answers `{type: tab, background: true}`
        // immediately — likely a focus deadlock with no visible window), and
        // background creation never steals focus anywhere else either.
        // Callers that need the tab frontmost activate it explicitly.
        let result = self.client.command(
            "browsingContext.create",
            serde_json::json!({ "type": "tab", "background": true }),
        )?;
        // The spec returns the new id FLAT (`{"context": "<id>", ...}`), not
        // nested under a second `context` key — the old code read a nested
        // object that never exists, so every BiDi tab creation failed.
        let native_id = result
            .get("context")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_bidi_session_failed("browsingContext.create returned no context")
            })?
            .to_string();
        // Re-read the tree so the new page carries its real url/title like
        // every other listing path; fall back to a blank entry if it is not
        // visible yet.
        if let Ok(pages) = self.list_pages() {
            if let Some(found) = pages.into_iter().find(|p| p.native_id == native_id) {
                return Ok(found);
            }
        }
        Ok(NativePage {
            native_id,
            url: String::new(),
            title: String::new(),
        })
    }

    fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
        self.client.command(
            "browsingContext.close",
            serde_json::json!({ "context": native_id }),
        )?;
        Ok(())
    }

    fn activate_page(&self, native_id: &str) -> Result<(), KeresError> {
        let _ = self.client.command(
            "browsingContext.activate",
            serde_json::json!({ "context": native_id }),
        )?;
        Ok(())
    }

    fn subscribe_events(&self) -> broadcast::Receiver<serde_json::Value> {
        self.client.subscribe_events()
    }

    fn close(&self) {
        // Explicitly end the BiDi session before closing the connection.
        // Firefox does not free a session when the WebSocket merely closes: a
        // later `session.new` on the same process fails with "Maximum number of
        // active sessions". `session.end` is best-effort; if the browser does
        // not support it, the graceful WebSocket close still follows.
        let _ = self.client.command("session.end", serde_json::json!({}));
        self.client.close();
    }
}

impl AutomationBackend for BidiSession {
    fn engine(&self) -> Engine {
        Engine::Gecko
    }

    fn navigate(
        &self,
        context: &str,
        url: &str,
        wait: NavigationWaitUntil,
    ) -> Result<NavigationResult, KeresError> {
        let started = crate::runtime::model::now_millis();
        let wait_param = match wait {
            NavigationWaitUntil::Commit => "none",
            NavigationWaitUntil::DomContentLoaded => "interactive",
            NavigationWaitUntil::Load | NavigationWaitUntil::NetworkIdle => "complete",
        };
        self.client
            .command(
                "browsingContext.navigate",
                serde_json::json!({
                    "context": context,
                    "url": url,
                    "wait": wait_param
                }),
            )
            .map_err(|error| self.automation_error("navigate", error))?;
        if wait == NavigationWaitUntil::NetworkIdle {
            self.wait_for_load(context, wait)?;
        }
        Ok(NavigationResult {
            page_id: context.to_string(),
            url: url.to_string(),
            status: NavigationStatus::Completed,
            title: None,
            http_status: None,
            duration_ms: crate::runtime::model::now_millis().saturating_sub(started),
        })
    }

    fn reload(&self, context: &str) -> Result<(), KeresError> {
        self.client
            .command(
                "browsingContext.reload",
                serde_json::json!({ "context": context }),
            )
            .map_err(|error| self.automation_error("reload", error))?;
        Ok(())
    }

    fn go_back(&self, context: &str) -> Result<(), KeresError> {
        self.client
            .command(
                "browsingContext.traverseHistory",
                serde_json::json!({ "context": context, "delta": -1 }),
            )
            .map_err(|error| self.automation_error("back", error))?;
        Ok(())
    }

    fn go_forward(&self, context: &str) -> Result<(), KeresError> {
        self.client
            .command(
                "browsingContext.traverseHistory",
                serde_json::json!({ "context": context, "delta": 1 }),
            )
            .map_err(|error| self.automation_error("forward", error))?;
        Ok(())
    }

    fn resolve_element(
        &self,
        context: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<crate::engines::protocol::automation::NativeElementHandle, KeresError> {
        self.resolve_element_selector(context, locator)
    }

    fn count_matches(
        &self,
        context: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<u32, KeresError> {
        let expression = crate::engines::protocol::js::locator_count_expression(locator);
        let value = self.evaluate_value(context, &expression)?;
        Ok(value.as_u64().unwrap_or(0) as u32)
    }

    fn click(&self, context: &str, shared_id: &str, _click_count: u32) -> Result<(), KeresError> {
        // Firefox's BiDi pointer synthesis does not reliably emit `click`
        // events; a DOM click is the reliable, honest element-click path here.
        self.evaluate_on_selector(
            context,
            shared_id,
            js::click_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn double_click(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::double_click_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn fill(&self, context: &str, shared_id: &str, value: &str) -> Result<(), KeresError> {
        let result = self.evaluate_on_selector(
            context,
            shared_id,
            js::fill_expression(),
            serde_json::json!([{ "value": value }]),
        )?;
        if result != Value::Bool(true) {
            return Err(KeresError::element_not_interactable(
                "fill target is not an editable input",
            ));
        }
        Ok(())
    }

    fn type_text(&self, context: &str, shared_id: &str, text: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        let chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        self.key_sequence(context, &chars)
    }

    fn press(&self, context: &str, shared_id: &str, key: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        let value = bidi_key_value(key)?;
        self.key_sequence(context, &[value])
    }

    fn select_option(
        &self,
        context: &str,
        shared_id: &str,
        values: &[String],
    ) -> Result<(), KeresError> {
        let values_json: Vec<Value> = values.iter().map(|v| serde_json::json!(v)).collect();
        let result = self.evaluate_on_selector(
            context,
            shared_id,
            js::select_option_expression(),
            serde_json::json!([{ "value": values_json }]),
        )?;
        if result != Value::Bool(true) {
            return Err(KeresError::element_not_interactable(
                "select target is not a <select>",
            ));
        }
        Ok(())
    }

    fn check(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::check_expression(true),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn uncheck(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::check_expression(false),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn hover(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        if parse_element_handle(shared_id).0.is_some() {
            // Frame-scoped hover: viewport coordinates cannot address
            // cross-frame elements; scroll it into view instead.
            return self
                .evaluate_on_selector(
                    context,
                    shared_id,
                    js::scroll_into_view_expression(),
                    serde_json::json!([]),
                )
                .map(|_| ());
        }
        let (x, y, _, _) = self.element_rect(context, shared_id)?;
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "pointer",
                    "id": "mouse",
                    "parameters": { "pointerType": "mouse" },
                    "actions": [
                        { "type": "pointerMove", "x": x as i64, "y": y as i64, "duration": 0 }
                    ]
                }]
            }),
        )?;
        Ok(())
    }

    fn focus(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn blur(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::blur_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn scroll_into_view(&self, context: &str, shared_id: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::scroll_into_view_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn scroll(&self, context: &str, x: i64, y: i64) -> Result<(), KeresError> {
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "wheel",
                    "id": "wheel",
                    "actions": [
                        { "type": "scroll", "x": x, "y": y, "deltaX": x, "deltaY": y, "duration": 0 }
                    ]
                }]
            }),
        )?;
        Ok(())
    }

    fn key_down(&self, context: &str, key: &str) -> Result<(), KeresError> {
        let value = bidi_key_value(key)?;
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "key",
                    "id": "keyboard",
                    "actions": [{ "type": "keyDown", "value": value }]
                }]
            }),
        )?;
        Ok(())
    }

    fn key_up(&self, context: &str, key: &str) -> Result<(), KeresError> {
        let value = bidi_key_value(key)?;
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "key",
                    "id": "keyboard",
                    "actions": [{ "type": "keyUp", "value": value }]
                }]
            }),
        )?;
        Ok(())
    }

    fn insert_text(&self, context: &str, text: &str) -> Result<(), KeresError> {
        let chars: Vec<String> = text.chars().map(|c| c.to_string()).collect();
        self.key_sequence(context, &chars)
    }

    fn mouse_move(&self, context: &str, x: f64, y: f64) -> Result<(), KeresError> {
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "pointer",
                    "id": "mouse",
                    "parameters": { "pointerType": "mouse" },
                    "actions": [
                        { "type": "pointerMove", "x": x as i64, "y": y as i64, "duration": 0 }
                    ]
                }]
            }),
        )?;
        Ok(())
    }

    fn mouse_click_at(
        &self,
        context: &str,
        x: f64,
        y: f64,
        _click_count: u32,
    ) -> Result<(), KeresError> {
        self.pointer_actions(context, x, y, 0)
    }

    fn mouse_down(&self, context: &str) -> Result<(), KeresError> {
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "pointer",
                    "id": "mouse",
                    "parameters": { "pointerType": "mouse" },
                    "actions": [{ "type": "pointerDown", "button": 0 }]
                }]
            }),
        )?;
        Ok(())
    }

    fn mouse_up(&self, context: &str) -> Result<(), KeresError> {
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "pointer",
                    "id": "mouse",
                    "parameters": { "pointerType": "mouse" },
                    "actions": [{ "type": "pointerUp", "button": 0 }]
                }]
            }),
        )?;
        Ok(())
    }

    fn wheel(&self, context: &str, delta_x: f64, delta_y: f64) -> Result<(), KeresError> {
        self.client.command(
            "input.performActions",
            serde_json::json!({
                "context": context,
                "actions": [{
                    "type": "wheel",
                    "id": "wheel",
                    "actions": [
                        { "type": "scroll", "x": 0, "y": 0, "deltaX": delta_x as i64, "deltaY": delta_y as i64, "duration": 0 }
                    ]
                }]
            }),
        )?;
        Ok(())
    }

    fn get_text(&self, context: &str, shared_id: &str) -> Result<String, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::get_text_expression(),
            serde_json::json!([]),
        )?;
        value
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| KeresError::element_not_found("text unavailable"))
    }

    fn get_attribute(
        &self,
        context: &str,
        shared_id: &str,
        name: &str,
    ) -> Result<Option<String>, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::get_attribute_expression(),
            serde_json::json!([{ "value": name }]),
        )?;
        if value.is_null() {
            Ok(None)
        } else {
            Ok(value.as_str().map(str::to_string))
        }
    }

    fn get_property(
        &self,
        context: &str,
        shared_id: &str,
        name: &str,
    ) -> Result<Value, KeresError> {
        self.evaluate_on_selector(
            context,
            shared_id,
            js::get_property_expression(),
            serde_json::json!([{ "value": name }]),
        )
    }

    fn get_html(&self, context: &str, shared_id: &str) -> Result<String, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::get_html_expression(),
            serde_json::json!([]),
        )?;
        value
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| KeresError::element_not_found("html unavailable"))
    }

    fn is_visible(&self, context: &str, shared_id: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::is_visible_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_enabled(&self, context: &str, shared_id: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::is_enabled_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_checked(&self, context: &str, shared_id: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::is_checked_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_editable(&self, context: &str, shared_id: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            context,
            shared_id,
            js::is_editable_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn evaluate(&self, context: &str, script: &str) -> Result<Value, KeresError> {
        self.evaluate_value(context, script)
    }

    fn evaluate_in_frame(
        &self,
        context: &str,
        frame_locator: &crate::automation::model::Locator,
        script: &str,
    ) -> Result<Value, KeresError> {
        let handle = self.resolve_frame_element(
            context,
            frame_locator,
            &crate::automation::model::Locator::Css {
                selector: "html".to_string(),
            },
        )?;
        let (frame_id, _) = parse_element_handle(&handle);
        let frame_id = frame_id.ok_or_else(|| {
            KeresError::frame_not_found("could not resolve the iframe browsing context")
        })?;
        self.evaluate_value(frame_id, script)
    }

    fn snapshot(&self, context: &str, limits: &SnapshotLimits) -> Result<PageSnapshot, KeresError> {
        let expression = js::snapshot_expression(limits);
        let value = self.evaluate_value(context, &expression)?;
        self.parse_snapshot(value, context)
    }

    fn screenshot(
        &self,
        context: &str,
        options: &ScreenshotOptions,
    ) -> Result<ScreenshotData, KeresError> {
        let origin = if options.full_page || options.mode == ScreenshotMode::FullPage {
            "document"
        } else {
            "viewport"
        };
        let format_type = match options.format {
            ScreenshotFormat::Png => "png",
            ScreenshotFormat::Jpeg => "jpeg",
        };
        let mut format = serde_json::json!({ "type": format_type });
        if options.quality.is_some() && options.format == ScreenshotFormat::Jpeg {
            format["quality"] = serde_json::json!(options.quality.unwrap_or(90));
        }
        let result = self.client.command(
            "browsingContext.captureScreenshot",
            serde_json::json!({
                "context": context,
                "origin": origin,
                "format": format
            }),
        )?;
        let data = result
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KeresError::script_error("screenshot returned no data"))?
            .to_string();
        let size = self.evaluate_value(
            context,
            if origin == "document" {
                "({w: Math.max(document.documentElement.scrollWidth, document.body.scrollWidth), h: Math.max(document.documentElement.scrollHeight, document.body.scrollHeight)})"
            } else {
                "({w: window.innerWidth, h: window.innerHeight})"
            },
        )?;
        Ok(ScreenshotData {
            format: options.format,
            mime: if options.format == ScreenshotFormat::Png {
                "image/png"
            } else {
                "image/jpeg"
            }
            .to_string(),
            base64: data,
            width: size.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32,
            height: size.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32,
        })
    }

    fn get_cookies(&self, context: &str) -> Result<Vec<CookieModel>, KeresError> {
        let result = self.client.command(
            "storage.getCookies",
            serde_json::json!({
                "filter": {},
                "partition": { "type": "context", "context": context }
            }),
        )?;
        let cookies = result
            .get("cookies")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(cookies
            .into_iter()
            .filter_map(|cookie| bidi_cookie_to_model(&cookie))
            .collect())
    }

    fn get_all_cookies(&self, context: &str) -> Result<Vec<CookieModel>, KeresError> {
        let result = self
            .client
            .command("storage.getCookies", serde_json::json!({ "filter": {} }))
            .or_else(|_| {
                self.client.command(
                    "storage.getCookies",
                    serde_json::json!({
                        "filter": {},
                        "partition": { "type": "context", "context": context }
                    }),
                )
            })?;
        let cookies = result
            .get("cookies")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(cookies
            .into_iter()
            .filter_map(|cookie| bidi_cookie_to_model(&cookie))
            .collect())
    }

    fn set_cookie(&self, context: &str, cookie: &CookieModel) -> Result<(), KeresError> {
        self.client.command(
            "storage.setCookie",
            serde_json::json!({
                "cookie": {
                    "name": cookie.name,
                    "value": cookie.value,
                    "domain": cookie.domain,
                    "path": cookie.path,
                    "httpOnly": cookie.http_only,
                    "secure": cookie.secure,
                    "sameSite": cookie.same_site.clone().unwrap_or_else(|| "none".to_string())
                },
                "partition": { "type": "context", "context": context }
            }),
        )?;
        Ok(())
    }

    fn delete_cookie(&self, context: &str, name: &str, _url: &str) -> Result<(), KeresError> {
        self.client.command(
            "storage.deleteCookies",
            serde_json::json!({
                "filter": { "name": name },
                "partition": { "type": "context", "context": context }
            }),
        )?;
        Ok(())
    }

    fn clear_cookies(&self, context: &str) -> Result<(), KeresError> {
        self.client.command(
            "storage.deleteCookies",
            serde_json::json!({
                "filter": {},
                "partition": { "type": "context", "context": context }
            }),
        )?;
        Ok(())
    }

    fn get_storage(
        &self,
        context: &str,
        storage_type: StorageType,
    ) -> Result<Vec<StorageEntry>, KeresError> {
        let expression = js::storage_get_expression(storage_type);
        let value = self.evaluate_value(context, &expression)?;
        Ok(value
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| {
                Some(StorageEntry {
                    key: entry.get("key")?.as_str()?.to_string(),
                    value: entry.get("value")?.as_str()?.to_string(),
                })
            })
            .collect())
    }

    fn set_storage(
        &self,
        context: &str,
        storage_type: StorageType,
        key: &str,
        value: &str,
    ) -> Result<(), KeresError> {
        let expression = js::storage_set_expression(storage_type);
        let key_json = serde_json::to_string(key).unwrap_or_default();
        let value_json = serde_json::to_string(value).unwrap_or_default();
        self.evaluate_value(
            context,
            &format!("({expression})({key_json}, {value_json})"),
        )?;
        Ok(())
    }

    fn remove_storage(
        &self,
        context: &str,
        storage_type: StorageType,
        key: &str,
    ) -> Result<(), KeresError> {
        let expression = js::storage_remove_expression(storage_type);
        let key_json = serde_json::to_string(key).unwrap_or_default();
        self.evaluate_value(context, &format!("({expression})({key_json})"))?;
        Ok(())
    }

    fn clear_storage(&self, context: &str, storage_type: StorageType) -> Result<(), KeresError> {
        let expression = js::storage_clear_expression(storage_type);
        self.evaluate_value(context, &expression)?;
        Ok(())
    }

    fn list_frames(&self, context: &str) -> Result<Vec<FrameInfo>, KeresError> {
        let result = self.client.command(
            "browsingContext.getTree",
            serde_json::json!({ "root": context, "maxDepth": -1 }),
        )?;
        let mut frames = Vec::new();
        collect_bidi_contexts(
            result.get("contexts").cloned().unwrap_or_default(),
            Some(context.to_string()),
            &mut frames,
        );
        Ok(frames)
    }

    fn resolve_frame_element(
        &self,
        context: &str,
        frame_locator: &crate::automation::model::Locator,
        inner_locator: &crate::automation::model::Locator,
    ) -> Result<String, KeresError> {
        // 1. Locate the iframe element and read its addressing clues in the
        //    top document. The `src` IDL property reflects the CURRENT url
        //    (the attribute may be stale or relative after redirects), and
        //    `contentDocument` gives the exact live URL same-origin
        //    (cross-origin reads throw — caught, empty then).
        let frame_css = self.resolve_element_selector(context, frame_locator)?;
        let css_json = serde_json::to_string(&frame_css).unwrap_or_default();
        let info = self.evaluate_value(
            context,
            &format!(
                "(function(css) {{ {helpers} const f = __keresResolveEl(css); \
                 if (!f) return null; let docUrl = ''; \
                 try {{ docUrl = (f.contentDocument && f.contentDocument.documentURI) || ''; }} catch (e) {{}} \
                 return {{ srcAttr: f.getAttribute('src') || '', \
                 srcProp: f.src || '', docUrl: docUrl, \
                 name: f.getAttribute('name') || f.id || '' }}; }})({css_json})",
                helpers = js::shadow_query_helpers()
            ),
        )?;
        let src_attr = info
            .get("srcAttr")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let src_prop = info
            .get("srcProp")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let doc_url = info
            .get("docUrl")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let name = info
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        // 2. Map the element to a child browsing context of OUR page — never
        //    `/contexts/0` (getTree lists every window, so index 0 is
        //    whatever tab sorts first). Iframes attach their context a beat
        //    after the element parses, so re-poll briefly when the page has
        //    no children yet; when children exist but nothing matches, the
        //    locator is wrong and waiting cannot help — fail fast.
        let mut tree = self.client.command(
            "browsingContext.getTree",
            serde_json::json!({ "root": context, "maxDepth": 1 }),
        )?;
        let mut candidates = own_direct_children(&tree, context);
        if candidates.is_empty() {
            let deadline = crate::runtime::model::now_millis().saturating_add(2_000);
            while candidates.is_empty() && crate::runtime::model::now_millis() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(400));
                tree = self.client.command(
                    "browsingContext.getTree",
                    serde_json::json!({ "root": context, "maxDepth": 1 }),
                )?;
                candidates = own_direct_children(&tree, context);
            }
        }
        if candidates.is_empty() {
            return Err(KeresError::frame_not_found(
                "the frame element has no child browsing context",
            ));
        }
        let frame =
            pick_child_context(candidates, src_attr, src_prop, doc_url, name).ok_or_else(|| {
                KeresError::frame_not_found(
                    "could not map the iframe element to a browsing context",
                )
            })?;
        // 3. Resolve the inner locator inside the child context.
        let expression = js::resolve_selector_expression(inner_locator);
        let value = self.evaluate_value(&frame.frame_id, &expression)?;
        let inner_css = value
            .as_str()
            .ok_or_else(|| KeresError::element_not_found("no element inside the frame matched"))?
            .to_string();
        Ok(encode_frame_handle(&frame.frame_id, &inner_css))
    }

    fn set_input_files(
        &self,
        context: &str,
        handle: &str,
        files: &[String],
    ) -> Result<(), KeresError> {
        let (frame, selector) = parse_element_handle(handle);
        let target_context = frame.unwrap_or(context);
        let selector_json = serde_json::to_string(selector).unwrap_or_default();
        let expression = format!(
            "(function(css) {{ {helpers} return __keresResolveEl(css); }})({selector_json})",
            helpers = js::shadow_query_helpers()
        );
        let result = self.client.command(
            "script.evaluate",
            serde_json::json!({
                "expression": expression,
                "target": { "context": target_context },
                "resultOwnership": "root",
                "serializationOptions": { "maxDomDepth": 0 }
            }),
        )?;
        let shared_id = result
            .pointer("/result/sharedId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::element_not_found("the file input did not resolve to an element")
            })?
            .to_string();
        self.client.command(
            "input.setFiles",
            serde_json::json!({
                "context": target_context,
                "element": { "sharedId": shared_id },
                "files": files
            }),
        )?;
        Ok(())
    }

    fn add_route(
        &self,
        context: &str,
        pattern: &UrlPattern,
        action: &RouteAction,
    ) -> Result<(), KeresError> {
        {
            let mut routes = self.routes.lock().expect("routes lock poisoned");
            routes
                .entry(context.to_string())
                .or_default()
                .push(RouteRule {
                    pattern: pattern.clone(),
                    action: action.clone(),
                });
        }
        // One catch-all intercept per context; rule matching happens locally
        // so semantics stay identical across engines. Execution stays gated
        // by the capability matrix until validated live.
        let already = self
            .intercepts
            .lock()
            .expect("intercepts lock poisoned")
            .contains_key(context);
        if !already {
            let result = self.client.command(
                "network.addIntercept",
                serde_json::json!({
                    "phases": ["beforeRequest"],
                    "urlPatterns": [{ "type": "pattern", "pathname": "/*" }]
                }),
            )?;
            let intercept = result
                .get("intercept")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            self.intercepts
                .lock()
                .expect("intercepts lock poisoned")
                .insert(context.to_string(), HashSet::from([intercept]));
        }
        Ok(())
    }

    fn clear_routes(&self, context: &str, pattern: Option<&UrlPattern>) -> Result<(), KeresError> {
        let empty_now = {
            let mut routes = self.routes.lock().expect("routes lock poisoned");
            match routes.get_mut(context) {
                Some(list) => {
                    match pattern {
                        Some(pattern) => list.retain(|rule| rule.pattern != *pattern),
                        None => list.clear(),
                    }
                    list.is_empty()
                }
                None => true,
            }
        };
        if empty_now {
            if let Some(intercepts) = self
                .intercepts
                .lock()
                .expect("intercepts lock poisoned")
                .remove(context)
            {
                let ids: Vec<String> = intercepts.into_iter().filter(|id| !id.is_empty()).collect();
                if !ids.is_empty() {
                    let _ = self.client.command(
                        "network.removeIntercept",
                        serde_json::json!({ "intercepts": ids }),
                    );
                }
            }
        }
        Ok(())
    }

    fn dialog_accept(&self, context: &str) -> Result<(), KeresError> {
        self.client.command(
            "browsingContext.handleUserPrompt",
            serde_json::json!({ "context": context, "accept": true }),
        )?;
        Ok(())
    }

    fn dialog_dismiss(&self, context: &str) -> Result<(), KeresError> {
        self.client.command(
            "browsingContext.handleUserPrompt",
            serde_json::json!({ "context": context, "accept": false }),
        )?;
        Ok(())
    }

    fn dialog_input(&self, context: &str, text: &str) -> Result<(), KeresError> {
        self.client.command(
            "browsingContext.handleUserPrompt",
            serde_json::json!({ "context": context, "accept": true, "userText": text }),
        )?;
        Ok(())
    }

    fn open_dialogs(&self) -> Vec<DialogInfo> {
        self.dialogs
            .lock()
            .expect("dialog cache poisoned")
            .values()
            .cloned()
            .collect()
    }
}

/// Extracts the serialized result value from a BiDi command response.
fn bidi_result_value(result: &Value) -> Result<Value, KeresError> {
    if let Some(exception) = result.get("exceptionDetails") {
        let text = exception
            .get("exception")
            .and_then(|e| e.get("value"))
            .and_then(|v| v.as_str())
            .or_else(|| exception.get("text").and_then(|v| v.as_str()))
            .unwrap_or("script evaluation failed")
            .to_string();
        return Err(KeresError::script_error(text));
    }
    if let Some(error) = result.get("error") {
        if error.is_string() {
            return Err(KeresError::script_error(
                error.as_str().unwrap_or("script failed"),
            ));
        }
    }
    let serialized = result.get("result").cloned().unwrap_or_default();
    Ok(bidi_remote_to_json(&serialized))
}

/// Converts a WebDriver BiDi serialized remote value into an ordinary JSON
/// value. BiDi objects serialize as `[["key", {type, value}], ...]` pairs and
/// every value is type-tagged; this normalization makes results plain JSON so
/// the automation model can consume them identically on every engine.
fn bidi_remote_to_json(value: &Value) -> Value {
    let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match kind {
        "null" | "undefined" => Value::Null,
        "string" | "number" | "boolean" | "bigint" | "date" | "regexp" => {
            value.get("value").cloned().unwrap_or(Value::Null)
        }
        "array" => {
            let items = value
                .get("value")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            Value::Array(items.iter().map(bidi_remote_to_json).collect())
        }
        "object" => {
            let pairs = value
                .get("value")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let mut map = serde_json::Map::new();
            for pair in pairs {
                if let Some(key) = pair.get(0).and_then(|k| k.as_str()) {
                    let entry = pair.get(1).cloned().unwrap_or_default();
                    map.insert(key.to_string(), bidi_remote_to_json(&entry));
                }
            }
            Value::Object(map)
        }
        _ => Value::Null,
    }
}

fn parse_snapshot_elements(value: &Value) -> Vec<SnapshotElement> {
    value
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|node| snapshot_element_from_json(&node))
        .collect()
}

fn snapshot_element_from_json(node: &Value) -> SnapshotElement {
    let children = node
        .get("children")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|child| snapshot_element_from_json(&child))
        .collect();
    let attributes = node
        .get("attributes")
        .and_then(|v| v.as_object())
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let states = node.get("states").cloned().unwrap_or_default();
    SnapshotElement {
        ref_id: node
            .get("refId")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        tag: node
            .get("tag")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        role: node
            .get("role")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        name: node
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        text: node
            .get("text")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        value: node
            .get("value")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        states: crate::automation::model::ElementStates {
            visible: states
                .get("visible")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            enabled: states
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            checked: states
                .get("checked")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            editable: states
                .get("editable")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        },
        attributes,
        selector: node
            .get("selector")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        children,
    }
}

fn collect_bidi_contexts(value: Value, parent: Option<String>, out: &mut Vec<FrameInfo>) {
    let contexts = value.as_array().cloned().unwrap_or_default();
    for context in contexts {
        let context_id = context
            .get("context")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let is_root = parent
            .as_ref()
            .map(|root| root == &context_id)
            .unwrap_or(false);
        if !context_id.is_empty() && !is_root {
            out.push(FrameInfo {
                frame_id: context_id.clone(),
                parent_id: parent.clone(),
                url: context
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                name: context
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
            });
        }
        let children = context.get("children").cloned().unwrap_or_default();
        collect_bidi_contexts(children, Some(context_id), out);
    }
}

/// The last path segment of a URL without query/fragment — the heuristic key
/// that maps an `<iframe src>` to a child browsing context's URL.
fn url_basename(url: &str) -> String {
    let without_fragment = url.split('#').next().unwrap_or("");
    let without_query = without_fragment.split('?').next().unwrap_or("");
    without_query
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Finds a context node by id anywhere in a getTree `contexts` array
/// (depth-first): the page's own node even when it is nested, and - more
/// importantly - never a sibling tab's node by accident. Pure.
fn find_context_node<'a>(contexts: &'a [Value], id: &str) -> Option<&'a Value> {
    for node in contexts {
        if node.get("context").and_then(|v| v.as_str()) == Some(id) {
            return Some(node);
        }
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            if let Some(found) = find_context_node(children, id) {
                return Some(found);
            }
        }
    }
    None
}

/// Direct child browsing contexts of OUR top context in a getTree payload.
/// Sibling tabs' subtrees are excluded by construction. Pure.
fn own_direct_children(tree: &Value, own_id: &str) -> Vec<FrameInfo> {
    let mut out = Vec::new();
    let Some(contexts) = tree.get("contexts").and_then(|v| v.as_array()) else {
        return out;
    };
    let Some(own) = find_context_node(contexts, own_id) else {
        return out;
    };
    let children = own
        .get("children")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for child in children {
        let Some(id) = child.get("context").and_then(|v| v.as_str()) else {
            continue;
        };
        out.push(FrameInfo {
            frame_id: id.to_string(),
            parent_id: Some(own_id.to_string()),
            url: child
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            name: child
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    }
    out
}

/// A URL without its fragment - exact frame matching is fragment-insensitive.
fn strip_url_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or("")
}

/// scheme://authority + path, query/fragment-insensitive, trailing-slash
/// neutral - the middle-strength key between exact and basename matching.
fn url_origin_path(url: &str) -> String {
    strip_url_fragment(url)
        .split('?')
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string()
}

/// Picks which direct child browsing context hosts an `<iframe>` element.
/// Evidence order: single child (unambiguous) -> exact URL (live IDL src /
/// document URI first) -> origin+path -> src basename -> frame name. Pure,
/// unit-tested below.
fn pick_child_context(
    mut candidates: Vec<FrameInfo>,
    src_attr: &str,
    src_prop: &str,
    doc_url: &str,
    name: &str,
) -> Option<FrameInfo> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return candidates.pop();
    }
    let clues: Vec<&str> = [src_prop, doc_url, src_attr]
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    for raw in &clues {
        let want = strip_url_fragment(raw);
        if let Some(hit) = candidates
            .iter()
            .position(|f| strip_url_fragment(&f.url) == want)
        {
            return Some(candidates.remove(hit));
        }
    }
    for raw in &clues {
        let want = url_origin_path(raw);
        if want.is_empty() {
            continue;
        }
        if let Some(hit) = candidates
            .iter()
            .position(|f| url_origin_path(&f.url) == want)
        {
            return Some(candidates.remove(hit));
        }
    }
    for raw in [src_prop, src_attr].into_iter().map(str::trim) {
        let usable = !raw.is_empty()
            && !raw.starts_with("about:")
            && !raw.starts_with("data:")
            && !raw.starts_with("javascript:");
        if !usable {
            continue;
        }
        let want = url_basename(raw);
        if want.is_empty() {
            continue;
        }
        if let Some(hit) = candidates.iter().position(|f| url_basename(&f.url) == want) {
            return Some(candidates.remove(hit));
        }
    }
    if !name.trim().is_empty() {
        if let Some(hit) = candidates
            .iter()
            .position(|f| f.name.as_deref() == Some(name.trim()))
        {
            return Some(candidates.remove(hit));
        }
    }
    None
}

fn bidi_cookie_to_model(value: &Value) -> Option<CookieModel> {
    let name = value.get("name")?.as_str()?.to_string();
    let value_str = value.get("value")?.as_str()?.to_string();
    Some(CookieModel {
        name,
        value: value_str,
        domain: value
            .get("domain")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        path: value
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        secure: value
            .get("secure")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        http_only: value
            .get("httpOnly")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        same_site: value
            .get("sameSite")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        expires_ms: value
            .get("expiry")
            .and_then(|v| v.as_u64())
            .map(|s| s * 1000),
    })
}

/// Maps a key name to the BiDi key-action unicode value.
fn bidi_key_value(key: &str) -> Result<String, KeresError> {
    let lower = key.to_lowercase();
    let named: &[(&str, &str)] = &[
        ("enter", "\u{E007}"),
        ("escape", "\u{E00C}"),
        ("tab", "\u{E004}"),
        ("backspace", "\u{E003}"),
        ("delete", "\u{E017}"),
        ("arrowup", "\u{E013}"),
        ("arrowdown", "\u{E015}"),
        ("arrowleft", "\u{E012}"),
        ("arrowright", "\u{E014}"),
        ("home", "\u{E011}"),
        ("end", "\u{E010}"),
        ("pageup", "\u{E00E}"),
        ("pagedown", "\u{E00F}"),
        ("space", " "),
    ];
    if let Some((_, value)) = named.iter().find(|(n, _)| *n == lower) {
        return Ok(value.to_string());
    }
    if lower.starts_with('f') && lower.len() > 1 {
        if let Ok(num) = lower[1..].parse::<i32>() {
            if (1..=12).contains(&num) {
                return Ok("\u{E031}".to_string());
            }
        }
    }
    let chars: Vec<char> = key.chars().collect();
    if chars.len() == 1 {
        return Ok(chars[0].to_string());
    }
    Err(KeresError::invalid_locator(format!("unknown key {key}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bidi_keys_map_to_unicode_values() {
        assert_eq!(bidi_key_value("Enter").unwrap(), "\u{E007}");
        assert_eq!(bidi_key_value("Escape").unwrap(), "\u{E00C}");
        assert_eq!(bidi_key_value("Tab").unwrap(), "\u{E004}");
        assert_eq!(bidi_key_value("a").unwrap(), "a");
        assert!(bidi_key_value("NonsenseKey").is_err());
    }

    fn timeout_error() -> KeresError {
        KeresError::engine_bidi_response_timeout()
    }

    #[test]
    fn session_new_retries_response_timeouts_then_succeeds() {
        let mut calls = 0;
        let mut send = || {
            calls += 1;
            if calls < 3 {
                Err(timeout_error())
            } else {
                Ok(serde_json::json!({ "sessionId": "s1" }))
            }
        };
        let result = new_with_retry_budget(
            &mut send,
            10,
            std::time::Duration::from_secs(60),
            std::time::Duration::from_millis(1),
        );
        assert_eq!(calls, 3);
        assert_eq!(result.unwrap()["sessionId"], "s1");
    }

    #[test]
    fn session_new_retries_cold_start_failures_then_succeeds() {
        // Cold RemoteAgent: refused connection, then "not created", then OK.
        let mut calls = 0;
        let mut send = || {
            calls += 1;
            match calls {
                1 => Err(KeresError::engine_bidi_connect_failed("refused")),
                2 => Err(KeresError::engine_bidi_session_failed(
                    "session not created",
                )),
                _ => Ok(serde_json::json!({ "sessionId": "s1" })),
            }
        };
        let result = new_with_retry_budget(
            &mut send,
            10,
            std::time::Duration::from_secs(60),
            std::time::Duration::from_millis(1),
        );
        assert_eq!(calls, 3);
        assert_eq!(result.unwrap()["sessionId"], "s1");
    }

    #[test]
    fn session_new_gives_up_when_the_budget_is_spent() {
        let mut calls = 0;
        let mut send = || {
            calls += 1;
            Err(timeout_error())
        };
        let result = new_with_retry_budget(
            &mut send,
            10,
            std::time::Duration::from_millis(1),
            std::time::Duration::from_millis(1),
        );
        assert!(calls >= 1);
        assert_eq!(result.unwrap_err().code, "ENGINE_BIDI_RESPONSE_TIMEOUT");
    }

    #[test]
    fn session_new_gives_up_after_the_bounded_attempts() {
        let mut calls = 0;
        let mut send = || {
            calls += 1;
            Err(timeout_error())
        };
        let result = new_with_retry_budget(
            &mut send,
            3,
            std::time::Duration::from_secs(60),
            std::time::Duration::from_millis(1),
        );
        assert_eq!(calls, 3);
        assert_eq!(result.unwrap_err().code, "ENGINE_BIDI_RESPONSE_TIMEOUT");
    }

    #[test]
    fn session_cap_fails_immediately_without_hammering() {
        // The Firefox session cap must NOT be hammered with retries.
        let mut calls = 0;
        let mut send = || {
            calls += 1;
            Err(KeresError::engine_bidi_session_failed(
                "Maximum number of active sessions",
            ))
        };
        let result = new_with_retry_budget(
            &mut send,
            10,
            std::time::Duration::from_secs(60),
            std::time::Duration::from_millis(1),
        );
        assert_eq!(calls, 1);
        assert_eq!(result.unwrap_err().code, "ENGINE_BIDI_SESSION_FAILED");
    }

    #[test]
    fn bidi_result_extracts_value() {
        let result = serde_json::json!({ "result": { "type": "boolean", "value": true } });
        assert_eq!(bidi_result_value(&result).unwrap(), Value::Bool(true));
    }

    #[test]
    fn bidi_result_surfaces_exceptions() {
        let result = serde_json::json!({ "exceptionDetails": { "text": "boom" } });
        let error = bidi_result_value(&result).unwrap_err();
        assert_eq!(error.code, "SCRIPT_ERROR");
    }

    #[test]
    fn bidi_cookie_mapping() {
        let json = serde_json::json!({
            "name": "session",
            "value": "abc",
            "domain": ".example.com",
            "path": "/",
            "secure": true,
            "httpOnly": true,
            "sameSite": "lax",
            "expiry": 1_700_000_000
        });
        let cookie = bidi_cookie_to_model(&json).unwrap();
        assert_eq!(cookie.name, "session");
        assert!(cookie.secure);
        assert!(cookie.http_only);
        assert_eq!(cookie.expires_ms, Some(1_700_000_000_000));
    }

    #[test]
    fn frames_collected_excluding_root() {
        let json = serde_json::json!([
            {
                "context": "ctx-main",
                "url": "https://a",
                "children": [
                    { "context": "ctx-child", "url": "https://b", "children": [] }
                ]
            }
        ]);
        let mut frames = Vec::new();
        collect_bidi_contexts(json, Some("ctx-main".to_string()), &mut frames);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].frame_id, "ctx-child");
        assert_eq!(frames[0].parent_id.as_deref(), Some("ctx-main"));
    }

    #[test]
    fn snapshot_parses_elements() {
        let json = serde_json::json!([
            {
                "refId": "el_1",
                "tag": "button",
                "role": "button",
                "name": "Submit",
                "text": "Submit",
                "value": null,
                "states": { "visible": true, "enabled": true, "checked": false, "editable": false },
                "attributes": { "type": "submit" },
                "children": []
            }
        ]);
        let elements = parse_snapshot_elements(&json);
        assert_eq!(elements.len(), 1);
        assert!(elements[0].states.visible);
    }

    fn two_tab_tree() -> serde_json::Value {
        // Sibling tab sorts FIRST: the old `/contexts/0` code read ITS
        // children for every frame lookup on the second tab.
        serde_json::json!({
            "contexts": [
                {
                    "context": "tab-other",
                    "url": "https://ads.example/",
                    "children": [
                        { "context": "other-ad", "url": "https://ads.example/banner", "children": [] }
                    ]
                },
                {
                    "context": "tab-ours",
                    "url": "https://mail.example/inbox",
                    "children": [
                        { "context": "frame-compose", "url": "https://mail.example/compose", "children": [] },
                        { "context": "frame-ads", "url": "https://ads.example/banner", "name": "adslot", "children": [] }
                    ]
                }
            ]
        })
    }

    #[test]
    fn frame_pick_ignores_sibling_tab_subtrees() {
        let tree = two_tab_tree();
        let children = own_direct_children(&tree, "tab-ours");
        assert_eq!(children.len(), 2);
        assert!(children
            .iter()
            .all(|f| f.parent_id.as_deref() == Some("tab-ours")));
        // Unknown tab id: no candidates, never the sibling's children.
        assert!(own_direct_children(&tree, "tab-gone").is_empty());
    }

    #[test]
    fn frame_pick_prefers_exact_live_url_over_basename() {
        let tree = two_tab_tree();
        let children = own_direct_children(&tree, "tab-ours");
        // Attribute src is stale (redirected since); the live IDL src names
        // the compose frame exactly while the basename collides with the ad.
        let picked = pick_child_context(
            children,
            "https://mail.example/banner",
            "https://mail.example/compose",
            "",
            "",
        )
        .unwrap();
        assert_eq!(picked.frame_id, "frame-compose");
    }

    #[test]
    fn frame_pick_matches_origin_path_then_basename_then_name() {
        let tree = two_tab_tree();
        // Query-insensitive origin+path match.
        let picked = pick_child_context(
            own_direct_children(&tree, "tab-ours"),
            "https://ads.example/banner?track=1",
            "",
            "",
            "",
        )
        .unwrap();
        assert_eq!(picked.frame_id, "frame-ads");
        // Basename-only clue: stale attribute from another origin, same
        // final segment — exact and origin+path both miss, basename hits.
        let picked = pick_child_context(
            own_direct_children(&tree, "tab-ours"),
            "https://cdn.example/compose",
            "",
            "",
            "",
        )
        .unwrap();
        assert_eq!(picked.frame_id, "frame-compose");
        // Name disambiguation as last resort.
        let picked =
            pick_child_context(own_direct_children(&tree, "tab-ours"), "", "", "", "adslot")
                .unwrap();
        assert_eq!(picked.frame_id, "frame-ads");
    }

    #[test]
    fn frame_pick_single_child_and_empty() {
        let single = serde_json::json!({
            "contexts": [
                { "context": "ours", "url": "https://a/", "children": [
                    { "context": "only", "url": "https://b/", "children": [] }
                ] }
            ]
        });
        let picked =
            pick_child_context(own_direct_children(&single, "ours"), "", "", "", "").unwrap();
        assert_eq!(picked.frame_id, "only");
        assert!(pick_child_context(Vec::new(), "x", "x", "x", "x").is_none());
        // Clues matching nothing: honest miss, never a wrong frame.
        let picked = pick_child_context(
            own_direct_children(&two_tab_tree(), "tab-ours"),
            "https://elsewhere.example/widget",
            "",
            "",
            "nosuchname",
        );
        assert!(picked.is_none());
    }
}
