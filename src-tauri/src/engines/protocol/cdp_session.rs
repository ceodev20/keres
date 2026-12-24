//! CDP session adapter (Stages 9–10).
//!
//! Wraps a persistent Chromium DevTools Protocol connection at the **browser**
//! level (the `/devtools/browser/<id>` WebSocket). Page lifecycle operations
//! map onto `Target.getTargets` / `Target.createTarget` / `Target.closeTarget`;
//! automation operations (Stage 10) attach to a page target
//! (`Target.attachToTarget` with `flatten: true`) and dispatch commands through
//! the per-target session id, so navigation, input, evaluation, snapshots, and
//! screenshots never leak CDP details into shared layers.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::sync::broadcast;

use crate::automation::model::{
    CookieModel, DialogInfo, DialogKind, FrameInfo, NavigationResult, NavigationStatus,
    NavigationWaitUntil, NetworkRequestSummary, PageRequestContext, PageSnapshot, RouteAction,
    ScreenshotData, ScreenshotFormat, ScreenshotMode, ScreenshotOptions, SnapshotElement,
    SnapshotLimits, StorageEntry, StorageType, UrlPattern,
};
use crate::automation::waits::url_matches;
use crate::engines::chromium::cdp::status::probe_http;
use crate::engines::protocol::automation::{
    encode_frame_handle, parse_element_handle, AutomationBackend,
};
use crate::engines::protocol::client::ProtocolClient;
use crate::engines::protocol::js;
use crate::engines::protocol::session::NativePage;
use crate::engines::protocol::BrowserSession;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

/// Per-target CDP flattened-session state.
struct TargetState {
    session_id: String,
    domains_enabled: bool,
    fetch_enabled: bool,
}

/// One declarative network rule registered for a target.
#[derive(Clone)]
struct RouteRule {
    pattern: UrlPattern,
    action: RouteAction,
}

pub struct CdpSession {
    client: Arc<ProtocolClient>,
    targets: Mutex<HashMap<String, TargetState>>,
    session_to_target: Arc<Mutex<HashMap<String, String>>>,
    dialogs: Arc<Mutex<HashMap<String, DialogInfo>>>,
    network: Arc<Mutex<HashMap<String, Vec<NetworkRequestSummary>>>>,
    routes: Arc<Mutex<HashMap<String, Vec<RouteRule>>>>,
    /// Cached isolated worlds per (target, frame id) for frame-scoped
    /// element actions; created lazily, dropped with the session.
    frame_worlds: Arc<Mutex<HashMap<(String, String), Value>>>,
    watcher_started: AtomicBool,
}

impl CdpSession {
    pub fn connect(endpoint: &RuntimeEndpoint) -> Result<Self, KeresError> {
        // The browser-level WebSocket URL is only exposed with its browser id
        // (`/devtools/browser/<id>`); `/json/version` publishes it.
        let info = probe_http(endpoint)?;
        let client = tauri::async_runtime::block_on(ProtocolClient::connect(
            &info.web_socket_debugger_url,
            "cdp",
        ))?;
        if let Some(downloads) = crate::engines::common::browser_downloads::ensure_downloads_dir()
            .ok()
            .flatten()
        {
            let path = downloads.display().to_string();
            if let Err(error) = client.command(
                "Browser.setDownloadBehavior",
                serde_json::json!({
                    "behavior": "allow",
                    "downloadPath": path,
                    "eventsEnabled": true
                }),
            ) {
                log::warn!("browser download folder was not applied: {}", error.message);
            }
        }
        let session = Self {
            client,
            targets: Mutex::new(HashMap::new()),
            session_to_target: Arc::new(Mutex::new(HashMap::new())),
            dialogs: Arc::new(Mutex::new(HashMap::new())),
            network: Arc::new(Mutex::new(HashMap::new())),
            routes: Arc::new(Mutex::new(HashMap::new())),
            frame_worlds: Arc::new(Mutex::new(HashMap::new())),
            watcher_started: AtomicBool::new(false),
        };
        session.start_watcher();
        Ok(session)
    }

    /// Ensures a target session is attached for `target_id`, enabling the
    /// domains automation needs. Returns the per-target session id.
    ///
    /// The target map is never held across protocol round-trips: every
    /// command below can block up to the command timeout on a wedged page,
    /// and holding the map would serialize the whole session behind one
    /// stuck tab (the "recorder hooks the app" hang). State is re-checked
    /// after I/O so concurrent attaches stay idempotent.
    fn ensure_target(&self, target_id: &str) -> Result<String, KeresError> {
        if let Some(session_id) = self.attached_session(target_id) {
            return Ok(session_id);
        }
        let result = self
            .client
            .command(
                "Target.attachToTarget",
                serde_json::json!({ "targetId": target_id, "flatten": true }),
            )
            .map_err(|error| self.automation_error("attach to target", error))?;
        let session_id = result
            .get("sessionId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_cdp_connect_failed("attachToTarget returned no sessionId")
            })?
            .to_string();

        // Enable the domains automation needs. Enabling a domain twice is
        // harmless, so idempotency is safe.
        for domain in ["Runtime.enable", "Page.enable", "Network.enable"] {
            self.client
                .command_with_session(domain, serde_json::json!({}), &session_id)?;
        }
        // Another thread may have attached concurrently while we were on the
        // wire — keep the first winner so the reverse index never points at
        // a session this call doesn't own.
        let mut targets = self.targets.lock().expect("cdp target map poisoned");
        if let Some(state) = targets.get(target_id) {
            if state.domains_enabled {
                return Ok(state.session_id.clone());
            }
        }
        self.session_to_target
            .lock()
            .expect("cdp session map poisoned")
            .insert(session_id.clone(), target_id.to_string());
        targets.insert(
            target_id.to_string(),
            TargetState {
                session_id: session_id.clone(),
                domains_enabled: true,
                fetch_enabled: false,
            },
        );
        Ok(session_id)
    }

    /// Cached attach for a target, if any. Lock is released before returning —
    /// callers must never do I/O while holding map guards.
    fn attached_session(&self, target_id: &str) -> Option<String> {
        self.targets
            .lock()
            .expect("cdp target map poisoned")
            .get(target_id)
            .filter(|state| state.domains_enabled)
            .map(|state| state.session_id.clone())
    }

    /// Drops the cached flattened session for a target (and its reverse
    /// index) so the next command re-attaches. Called when the browser
    /// reports the session unknown — after a restart, crash, or manual tab
    /// churn the cached id is dead but the target itself is fine.
    fn drop_target(&self, target_id: &str) {
        let mut targets = self.targets.lock().expect("cdp target map poisoned");
        if let Some(state) = targets.remove(target_id) {
            self.session_to_target
                .lock()
                .expect("cdp session map poisoned")
                .remove(&state.session_id);
        }
    }

    /// Runs a command on the target's flattened session. When the browser
    /// answers that the session is unknown, the cached attach is dropped,
    /// the target re-attaches once, and the command retries once — session
    /// drift heals inside the call instead of failing every later op.
    fn command_on(
        &self,
        target_id: &str,
        method: &str,
        params: Value,
    ) -> Result<Value, KeresError> {
        let session_id = match self.ensure_target(target_id) {
            Ok(id) => id,
            Err(error) => {
                // Attach failed: check whether the tab itself is gone (closed
                // by hand, crashed) so the caller hears "tab closed", not raw
                // CDP text. Browser-level listing needs no session.
                let live = self
                    .list_pages()
                    .ok()
                    .map(|pages| pages.into_iter().map(|page| page.native_id).collect());
                return Err(Self::attach_failure_for(target_id, live, error));
            }
        };
        match self
            .client
            .command_with_session(method, params.clone(), &session_id)
        {
            Ok(value) => Ok(value),
            Err(error) => {
                let error = self.automation_error(method, error);
                if !Self::is_stale_session_error(&error) {
                    return Err(error);
                }
                log::info!("cdp stale session on {target_id} ({method}) — re-attaching once");
                self.drop_target(target_id);
                let session_id = match self.ensure_target(target_id) {
                    Ok(id) => id,
                    Err(error) => {
                        let live = self
                            .list_pages()
                            .ok()
                            .map(|pages| pages.into_iter().map(|page| page.native_id).collect());
                        return Err(Self::attach_failure_for(target_id, live, error));
                    }
                };
                self.client
                    .command_with_session(method, params, &session_id)
                    .map_err(|error| {
                        // The self-heal ran and STILL failed: say so in the
                        // message (code unchanged) so users and the model stop
                        // retrying a dead path blindly.
                        let mut error = self.automation_error(method, error);
                        error
                            .message
                            .push_str(" (browser tab re-attached and retried)");
                        error
                    })
            }
        }
    }

    /// Maps an attach failure onto the honest error. `live_targets = None`
    /// means the browser couldn't even be listed — return the original error.
    /// Pure over the listing, unit-tested.
    fn attach_failure_for(
        target_id: &str,
        live_targets: Option<Vec<String>>,
        fallback: KeresError,
    ) -> KeresError {
        match live_targets {
            Some(live) if !live.iter().any(|id| id == target_id) => KeresError::page_not_found(
                format!("browser tab {target_id} is closed — reopen the page and retry"),
            ),
            _ => fallback,
        }
    }

    /// Detects the browser's "I don't know that session" answers. Chromium
    /// reports a dead flattened session as "Session with given id not found"
    /// (variants: no/unknown/invalid session). Pure, unit-tested — the
    /// re-attach path must fire exactly on these, never on real failures.
    fn is_stale_session_error(error: &KeresError) -> bool {
        let message = error.message.to_lowercase();
        message.contains("session")
            && (message.contains("not found")
                || message.contains("no session")
                || message.contains("unknown session")
                || message.contains("invalid session")
                || message.contains("does not exist"))
    }

    /// Evaluates an expression on the target with return-by-value, mapping
    /// script exceptions onto `SCRIPT_ERROR`.
    fn evaluate_value(&self, target_id: &str, expression: &str) -> Result<Value, KeresError> {
        let result = self.command_on(
            target_id,
            "Runtime.evaluate",
            serde_json::json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": true
            }),
        )?;
        self.remote_object_value(&result)
    }

    /// Evaluates an expression and returns a node object id (element handle).
    fn remote_object_value(&self, result: &Value) -> Result<Value, KeresError> {
        if let Some(exception) = result.get("exceptionDetails") {
            // `exceptionDetails.text` is just "Uncaught"; the real message
            // lives in `exception.description` (e.g. "TypeError: ...").
            let text = exception
                .get("exception")
                .and_then(|e| e.get("description"))
                .and_then(|v| v.as_str())
                .or_else(|| exception.get("text").and_then(|v| v.as_str()))
                .unwrap_or("script evaluation failed")
                .to_string();
            return Err(KeresError::script_error(text));
        }
        let remote = result.get("result").cloned().unwrap_or_default();
        Ok(remote.get("value").cloned().unwrap_or(Value::Null))
    }

    /// Resolves a locator to a stable CSS selector. Resolving to a selector
    /// (rather than a CDP object id) makes element actions robust across
    /// navigation and free of object-id lifetime issues.
    ///
    /// When the main frame has no match, direct child frames are tried in
    /// tree order and the first hit comes back as a frame-scoped handle
    /// (every action path already evaluates those in the frame's isolated
    /// world). Without this, any content rendered inside an iframe — e.g. a
    /// mail body in an embedded viewer — is unaddressable even though the
    /// locator matches it there.
    fn resolve_element_selector(
        &self,
        target_id: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<String, KeresError> {
        let expression = js::resolve_selector_expression(locator);
        let value = self.evaluate_value(target_id, &expression)?;
        if let Some(selector) = value.as_str() {
            return Ok(selector.to_string());
        }
        if let Some(handle) = self.resolve_in_child_frames(target_id, &expression) {
            return Ok(handle);
        }
        Err(KeresError::element_not_found(
            "the locator did not match an element",
        ))
    }

    /// Tries the (already built) resolve expression in each direct child
    /// frame, first hit wins. Failures per frame are skipped, never fatal:
    /// a missing or cross-origin frame simply doesn't match.
    fn resolve_in_child_frames(&self, target_id: &str, expression: &str) -> Option<String> {
        let frames = self.list_frames(target_id).ok()?;
        let main_id = frames
            .iter()
            .find(|f| f.parent_id.is_none())
            .map(|f| &f.frame_id);
        for frame in frames
            .iter()
            .filter(|f| Some(&f.frame_id) != main_id && f.parent_id.as_ref() == main_id)
        {
            let value = self
                .evaluate_value_in_world(target_id, &frame.frame_id, expression)
                .ok()?;
            if let Some(selector) = value.as_str() {
                return Some(encode_frame_handle(&frame.frame_id, selector));
            }
        }
        None
    }

    /// Returns (or lazily creates) the isolated-world execution context for a
    /// frame. Worlds isolate frame evaluation from the page's main world.
    fn world_context(&self, target_id: &str, frame_id: &str) -> Result<Value, KeresError> {
        if let Some(context_id) = self
            .frame_worlds
            .lock()
            .expect("frame worlds lock poisoned")
            .get(&(target_id.to_string(), frame_id.to_string()))
        {
            return Ok(context_id.clone());
        }
        let result = self.command_on(
            target_id,
            "Page.createIsolatedWorld",
            serde_json::json!({ "frameId": frame_id, "worldName": "keres-frame" }),
        )?;
        let context_id = result
            .get("executionContextId")
            .cloned()
            .ok_or_else(|| KeresError::frame_not_found(frame_id))?;
        self.frame_worlds
            .lock()
            .expect("frame worlds lock poisoned")
            .insert(
                (target_id.to_string(), frame_id.to_string()),
                context_id.clone(),
            );
        Ok(context_id)
    }

    /// Evaluates inside a frame's isolated world with by-value results.
    fn evaluate_value_in_world(
        &self,
        target_id: &str,
        frame_id: &str,
        expression: &str,
    ) -> Result<Value, KeresError> {
        let context_id = self.world_context(target_id, frame_id)?;
        let result = self.command_on(
            target_id,
            "Runtime.evaluate",
            serde_json::json!({
                "expression": expression,
                "returnByValue": true,
                "awaitPromise": true,
                "contextId": context_id
            }),
        )?;
        self.remote_object_value(&result)
    }

    /// Runs a selector-based JS function on the page, returning the by-value
    /// result. `args` is an array of CDP-style `{ "value": ... }` call
    /// arguments appended after the selector (values are unwrapped).
    fn evaluate_on_selector(
        &self,
        target_id: &str,
        handle: &str,
        function_declaration: &str,
        args: Value,
    ) -> Result<Value, KeresError> {
        // Handles may be frame-scoped (encoded by `resolve_frame_element`);
        // such actions evaluate inside the frame's isolated world.
        let (frame, selector) = parse_element_handle(handle);
        let selector_json = serde_json::to_string(selector).unwrap_or_default();
        // The selector may pierce open shadow roots (`host >>> inner`), so the
        // element is resolved by the shared in-page helper and the function
        // itself receives the element, never a raw selector.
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
        match frame {
            Some(frame_id) => self.evaluate_value_in_world(target_id, frame_id, &expression),
            None => self.evaluate_value(target_id, &expression),
        }
    }

    /// Returns the element's bounding-rect center.
    fn element_rect(
        &self,
        target_id: &str,
        selector: &str,
    ) -> Result<(f64, f64, f64, f64), KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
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

    /// DOM click inside a frame's world. Viewport-coordinate dispatch cannot
    /// address cross-frame elements directly, so frame-scoped clicks use the
    /// same JS path the Gecko adapter relies on.
    fn frame_click(&self, target_id: &str, handle: &str, double: bool) -> Result<(), KeresError> {
        let expression = if double {
            js::double_click_expression()
        } else {
            js::click_expression()
        };
        self.evaluate_on_selector(target_id, handle, expression, serde_json::json!([]))?;
        Ok(())
    }

    /// Brings the target's window to the front.
    ///
    /// Chromium DROPS synthesised input (`Input.dispatchMouseEvent`,
    /// `Input.insertText`, `Input.dispatchKeyEvent`) for a window that is not
    /// in the foreground: the event is dispatched, acknowledged, and the page
    /// never sees it. A Keres browser usually runs in the BACKGROUND (the
    /// user is looking at the app, or the CLI started it headless), so every
    /// click was a silent no-op. Found live: the same page, the same
    /// coordinates, the same payload — dropped with the window behind, and
    /// delivered after `Page.bringToFront`.
    ///
    /// Best-effort: a browser that refuses (or an engine without the
    /// command) must not fail the action.
    fn ensure_foreground(&self, target_id: &str) {
        if let Err(error) = self.command_on(target_id, "Page.bringToFront", serde_json::json!({})) {
            log::debug!(target: "keres::cdp", "could not bring the window forward: {error}");
        }
    }

    fn dispatch_mouse(
        &self,
        target_id: &str,
        event_type: &str,
        x: f64,
        y: f64,
        button: &str,
        click_count: u32,
    ) -> Result<(), KeresError> {
        let payload = mouse_event_params(event_type, x, y, button, click_count);
        log::debug!(
            target: "keres::cdp",
            "dispatch_mouse {event_type} at ({x:.1},{y:.1}) {button} count={click_count}"
        );
        self.ensure_foreground(target_id);
        self.command_on(target_id, "Input.dispatchMouseEvent", payload)?;
        Ok(())
    }

    /// Dispatches a viewport-coordinate mouse click, recovering from overlay
    /// interception. Ad banners, cookie bars and popovers routinely cover the
    /// element at its center point; a raw coordinate click would silently hit
    /// the overlay instead of the target. The recovery ladder: scroll into
    /// view, re-check the point, then fall back to a DOM click (which bypasses
    /// hit-testing entirely) when the target is still covered.
    fn coordinate_click(
        &self,
        target_id: &str,
        handle: &str,
        double: bool,
        count: u32,
    ) -> Result<(), KeresError> {
        let (x, y, width, height) = self.element_rect(target_id, handle)?;
        log::debug!(
            target: "keres::cdp",
            "coordinate_click handle={handle} at ({x:.1},{y:.1}) size={width:.1}x{height:.1}"
        );
        // A background window swallows synthesised input: bring it forward
        // before the mouse events, or the click lands nowhere.
        self.ensure_foreground(target_id);
        // A zero-sized target has no hit area to dispatch to: a DOM click is
        // the only reliable path for such elements.
        if width <= 0.0 || height <= 0.0 {
            log::warn!(
                "click target has no box ({width:.0}x{height:.0}); falling back to DOM click"
            );
            return self.frame_click(target_id, handle, double);
        }
        let (x, y) = if self.element_covered(target_id, handle, x, y)? {
            log::warn!("click target covered by overlay at ({x:.0},{y:.0}); scrolling into view");
            self.scroll_into_view(target_id, handle)?;
            let (nx, ny, nw, nh) = self.element_rect(target_id, handle)?;
            if nw <= 0.0 || nh <= 0.0 || self.element_covered(target_id, handle, nx, ny)? {
                log::warn!("click target still covered after scrolling; falling back to DOM click");
                return self.frame_click(target_id, handle, double);
            }
            (nx, ny)
        } else {
            (x, y)
        };
        if double {
            for click in [1u32, 2u32] {
                self.dispatch_mouse(target_id, "mousePressed", x, y, "left", click)?;
                self.dispatch_mouse(target_id, "mouseReleased", x, y, "left", click)?;
            }
            return Ok(());
        }
        // Arm the probe BEFORE the click, so the outcome can be CHECKED
        // instead of assumed: a synthesised mouse event can be swallowed
        // (a background window, a busy compositor) while the automation
        // still reports success. A click that does nothing is worse than
        // an error — the caller believes it happened.
        let probe = self.arm_click_probe(target_id, handle)?;
        self.dispatch_mouse(target_id, "mousePressed", x, y, "left", count)?;
        self.dispatch_mouse(target_id, "mouseReleased", x, y, "left", count)?;
        if probe && self.click_landed(target_id, handle)? == "missed" {
            log::warn!("the browser swallowed the mouse event; falling back to a DOM click");
            self.frame_click(target_id, handle, false)?;
        }
        Ok(())
    }

    /// Arms the click probe on the target element. False when the element
    /// cannot carry one (then the click cannot be verified).
    fn arm_click_probe(&self, target_id: &str, handle: &str) -> Result<bool, KeresError> {
        let armed = self.evaluate_on_selector(
            target_id,
            handle,
            js::arm_click_probe_expression(),
            serde_json::json!([]),
        )?;
        Ok(armed == Value::Bool(true))
    }

    /// Reads the armed probe: whether the element really received the click.
    fn click_landed(&self, target_id: &str, handle: &str) -> Result<&'static str, KeresError> {
        let outcome = self
            .evaluate_on_selector(
                target_id,
                handle,
                js::click_probe_landed_expression(),
                serde_json::json!([]),
            )
            .unwrap_or(Value::Null);
        Ok(match outcome.as_str() {
            Some("landed") => "landed",
            Some("gone") => "gone",
            _ => "missed",
        })
    }

    /// True when the topmost painted element at (x, y) is not the target or one
    /// of its descendants — i.e. an overlay would intercept a coordinate click.
    fn element_covered(
        &self,
        target_id: &str,
        handle: &str,
        x: f64,
        y: f64,
    ) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::is_covered_expression(),
            serde_json::json!([{ "value": x }, { "value": y }]),
        )?;
        Ok(value
            .get("covered")
            .and_then(|v| v.as_bool())
            .unwrap_or(true))
    }

    fn wait_for_load(&self, target_id: &str, wait: NavigationWaitUntil) -> Result<(), KeresError> {
        let deadline = crate::runtime::model::now_millis()
            .saturating_add(crate::automation::model::timeouts::NAVIGATION_MS);
        loop {
            // A transient evaluate error (execution context destroyed during the
            // navigation transition) means "still navigating": retry rather than
            // fail, bounded by the deadline.
            let state = match self.evaluate_value(target_id, js::page_state_expression()) {
                Ok(state) => state,
                Err(error) => {
                    // A dead tab (closed by hand mid-navigation) never comes
                    // back: fail at once instead of hammering attach for 30s.
                    // Transient navigation errors keep retrying to deadline.
                    if error.code == "PAGE_NOT_FOUND" {
                        return Err(error);
                    }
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
                return Err(KeresError::navigation_timeout(target_id));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// Navigates to a history entry.
    ///
    /// `Page.navigateToHistoryEntry` takes the entry's **id**, not its
    /// index: sending `entryIndex` made every back/forward fail with
    /// "Invalid parameters". The id comes from the same
    /// `Page.getNavigationHistory` payload the caller already has.
    ///
    /// The parameter was RENAMED in Chromium (older builds want
    /// `historyEntryId`, newer ones want `entryId`), so the first attempt
    /// uses the new name and a rejection retries with the old one.
    fn navigate_to_history_entry(
        &self,
        target_id: &str,
        index: i64,
        history: &serde_json::Value,
    ) -> Result<(), KeresError> {
        let entry_id = history
            .get("entries")
            .and_then(|entries| entries.get(index as usize))
            .and_then(|entry| entry.get("id"))
            .and_then(|id| id.as_i64());
        let Some(entry_id) = entry_id else {
            return Err(KeresError::navigation_failed(
                "that history entry is not available",
            ));
        };
        let modern = self.command_on(
            target_id,
            "Page.navigateToHistoryEntry",
            serde_json::json!({ "entryId": entry_id }),
        );
        match modern {
            Ok(_) => Ok(()),
            Err(error) => {
                // Older Chromium builds still call it `historyEntryId`.
                match self.command_on(
                    target_id,
                    "Page.navigateToHistoryEntry",
                    serde_json::json!({ "historyEntryId": entry_id }),
                ) {
                    Ok(_) => Ok(()),
                    Err(_) => Err(error),
                }
            }
        }
    }

    fn dispatch_key(
        &self,
        target_id: &str,
        event_type: &str,
        key: &str,
        code: &str,
        vk: i32,
        modifiers: i32,
    ) -> Result<(), KeresError> {
        self.ensure_foreground(target_id);
        self.command_on(
            target_id,
            "Input.dispatchKeyEvent",
            serde_json::json!({
                "type": event_type,
                "key": key,
                "code": code,
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk,
                "modifiers": modifiers
            }),
        )?;
        Ok(())
    }

    fn parse_snapshot(&self, value: Value, target_id: &str) -> Result<PageSnapshot, KeresError> {
        let elements = value.get("elements").cloned().unwrap_or_default();
        let truncated = value
            .get("truncated")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok(PageSnapshot {
            page_id: target_id.to_string(),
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

    /// Background task keeping dialogs and network observation in sync with the
    /// protocol event stream. Runs on a dedicated std thread so it never blocks
    /// automation commands.
    fn start_watcher(&self) {
        if self.watcher_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let events = self.client.subscribe_events();
        let session_to_target = Arc::clone(&self.session_to_target);
        let dialogs = Arc::clone(&self.dialogs);
        let network = Arc::clone(&self.network);
        let client = Arc::clone(&self.client);
        let routes = Arc::clone(&self.routes);
        std::thread::Builder::new()
            .name("cdp-automation-watcher".to_string())
            .spawn(move || {
                let mut rx = events;
                loop {
                    match rx.blocking_recv() {
                        Ok(value) => {
                            let session_id = value
                                .get("sessionId")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            if session_id.is_empty() {
                                continue;
                            }
                            let target =
                                session_to_target.lock().unwrap().get(&session_id).cloned();
                            let Some(target) = target else { continue };
                            let method = value
                                .get("method")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default();
                            let params = value.get("params").cloned().unwrap_or_default();
                            match method {
                                "Page.javascriptDialogOpening" => {
                                    let message = params
                                        .get("message")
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
                                    let default_value = params
                                        .get("defaultPrompt")
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string);
                                    let page_id = target.clone();
                                    dialogs.lock().unwrap().insert(
                                        target,
                                        DialogInfo {
                                            page_id,
                                            kind,
                                            message,
                                            default_value,
                                        },
                                    );
                                }
                                "Page.javascriptDialogClosed" => {
                                    dialogs.lock().unwrap().remove(&target);
                                }
                                "Network.requestWillBeSent" => {
                                    let request =
                                        params.get("request").cloned().unwrap_or_default();
                                    let summary = NetworkRequestSummary {
                                        request_id: params
                                            .get("requestId")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        url: request
                                            .get("url")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        method: request
                                            .get("method")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or_default()
                                            .to_string(),
                                        resource_type: params
                                            .get("type")
                                            .and_then(|v| v.as_str())
                                            .map(str::to_string),
                                        mime: None,
                                        status: None,
                                        started_at_ms: crate::runtime::model::now_millis(),
                                        completed_at_ms: None,
                                        failed: false,
                                        request_headers: headers_from_json(
                                            request.get("headers"),
                                        ),
                                    };
                                    network
                                        .lock()
                                        .unwrap()
                                        .entry(target)
                                        .or_default()
                                        .push(summary);
                                }
                                "Network.requestWillBeSentExtraInfo" => {
                                    // Chrome splits the final network headers
                                    // (including cookie-derived material) from
                                    // the initial request event. Merge them into
                                    // the existing summary for sniffing.
                                    let request_id = params
                                        .get("requestId")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default();
                                    let extra = headers_from_json(params.get("headers"));
                                    if !extra.is_empty() {
                                        let mut map = network.lock().unwrap();
                                        if let Some(summary) =
                                            map.get_mut(&target).and_then(|list| {
                                                list.iter_mut()
                                                    .find(|s| s.request_id == request_id)
                                            })
                                        {
                                            for (key, value) in extra {
                                                summary.request_headers.insert(key, value);
                                            }
                                        }
                                    }
                                }
                                "Network.responseReceived" => {
                                    let request_id = params
                                        .get("requestId")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default();
                                    let response = params.get("response");
                                    let status = response
                                        .and_then(|r| r.get("status"))
                                        .and_then(|v| v.as_u64())
                                        .map(|s| s as u16);
                                    let mime = response
                                        .and_then(|r| r.get("mimeType"))
                                        .and_then(|v| v.as_str())
                                        .map(str::to_string);
                                    let mut map = network.lock().unwrap();
                                    if let Some(summary) = map.get_mut(&target).and_then(|list| {
                                        list.iter_mut().find(|s| s.request_id == request_id)
                                    }) {
                                        summary.status = status;
                                        summary.mime = mime;
                                    }
                                }
                                "Network.loadingFinished" => {
                                    let request_id = params
                                        .get("requestId")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default();
                                    let mut map = network.lock().unwrap();
                                    if let Some(summary) = map.get_mut(&target).and_then(|list| {
                                        list.iter_mut().find(|s| s.request_id == request_id)
                                    }) {
                                        summary.completed_at_ms =
                                            Some(crate::runtime::model::now_millis());
                                    }
                                }
                                "Network.loadingFailed" => {
                                    let request_id = params
                                        .get("requestId")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or_default();
                                    let mut map = network.lock().unwrap();
                                    if let Some(summary) = map.get_mut(&target).and_then(|list| {
                                        list.iter_mut().find(|s| s.request_id == request_id)
                                    }) {
                                        summary.failed = true;
                                    }
                                }
                                "Fetch.requestPaused" => {
                                    // Declarative routes: newest matching rule
                                    // wins; unmatched requests continue.
                                    let request_id = params
                                        .get("requestId")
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
                                        map.get(&target).and_then(|rules| {
                                            rules
                                                .iter()
                                                .rev()
                                                .find(|rule| url_matches(&rule.pattern, &url))
                                                .map(|rule| rule.action.clone())
                                        })
                                    };
                                    let respond = |method: &str,
                                                   body: Value|
                                     -> Result<(), KeresError> {
                                        client
                                            .command_with_session(method, body, &session_id)
                                            .map(|_| ())
                                            .map_err(|error| {
                                                KeresError::automation_capability_unsupported(
                                                    Engine::Chromium,
                                                    "network interception",
                                                    Some(&format!("{method} failed: {error}")),
                                                )
                                            })
                                    };
                                    let outcome = match action {
                                        Some(RouteAction::Abort) => respond(
                                            "Fetch.failRequest",
                                            serde_json::json!({
                                                "requestId": request_id,
                                                "errorReason": "Failed"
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
                                                    serde_json::json!({ "name": name, "value": value })
                                                })
                                                .collect();
                                            let mut fulfill = serde_json::json!({
                                                "requestId": request_id,
                                                "responseCode": status,
                                            });
                                            if !header_list.is_empty() {
                                                fulfill["headers"] = Value::Array(header_list);
                                            }
                                            if let Some(body) = body_base64 {
                                                fulfill["body"] = Value::String(body);
                                            }
                                            respond("Fetch.fulfillRequest", fulfill)
                                        }
                                        None => respond(
                                            "Fetch.continueRequest",
                                            serde_json::json!({ "requestId": request_id }),
                                        ),
                                    };
                                    if let Err(error) = outcome {
                                        log::warn!(
                                            "cdp route handling failed for {url}: {}",
                                            error.message
                                        );
                                        let _ = respond(
                                            "Fetch.continueRequest",
                                            serde_json::json!({ "requestId": request_id }),
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            })
            .expect("failed to spawn CDP automation watcher");
    }

    fn automation_error(&self, operation: &str, error: KeresError) -> KeresError {
        log::warn!("cdp automation {operation} failed: {}", error.message);
        error
    }
}

impl crate::engines::protocol::BrowserSession for CdpSession {
    fn protocol(&self) -> &'static str {
        "cdp"
    }

    fn list_pages(&self) -> Result<Vec<NativePage>, KeresError> {
        let result = self
            .client
            .command("Target.getTargets", serde_json::json!({}))?;
        let targets = result
            .get("targetInfos")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(targets
            .into_iter()
            .filter(|target| target.get("type").and_then(|v| v.as_str()) == Some("page"))
            .filter_map(|target| {
                let native_id = target.get("targetId")?.as_str()?.to_string();
                Some(NativePage {
                    native_id,
                    url: target
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    title: target
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
            })
            .collect())
    }

    fn create_page(&self) -> Result<NativePage, KeresError> {
        let result = self.client.command(
            "Target.createTarget",
            serde_json::json!({ "url": "about:blank" }),
        )?;
        let native_id = result
            .get("targetId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_cdp_connect_failed("createTarget returned no targetId")
            })?
            .to_string();
        let info = self.client.command(
            "Target.getTargetInfo",
            serde_json::json!({ "targetId": native_id }),
        )?;
        let target_info = info.get("targetInfo").cloned().unwrap_or_default();
        Ok(NativePage {
            native_id,
            url: target_info
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            title: target_info
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
        })
    }

    fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
        self.client.command(
            "Target.closeTarget",
            serde_json::json!({ "targetId": native_id }),
        )?;
        Ok(())
    }

    fn activate_page(&self, native_id: &str) -> Result<(), KeresError> {
        self.client.command(
            "Target.activateTarget",
            serde_json::json!({ "targetId": native_id }),
        )?;
        Ok(())
    }

    fn subscribe_events(&self) -> broadcast::Receiver<serde_json::Value> {
        self.client.subscribe_events()
    }

    fn close(&self) {
        self.client.close();
    }
}

impl AutomationBackend for CdpSession {
    fn engine(&self) -> Engine {
        Engine::Chromium
    }

    fn navigate(
        &self,
        target_id: &str,
        url: &str,
        wait: NavigationWaitUntil,
    ) -> Result<NavigationResult, KeresError> {
        let started = crate::runtime::model::now_millis();
        // Via command_on: a stale flattened session re-attaches and retries
        // instead of failing every navigate after browser churn.
        let result = self.command_on(
            target_id,
            "Page.navigate",
            serde_json::json!({ "url": url }),
        )?;
        if let Some(text) = result.get("errorText").and_then(|v| v.as_str()) {
            if !text.is_empty() {
                return Err(KeresError::navigation_failed(text));
            }
        }
        if wait != NavigationWaitUntil::Commit {
            self.wait_for_load(target_id, wait)?;
        }
        Ok(NavigationResult {
            page_id: target_id.to_string(),
            url: url.to_string(),
            status: NavigationStatus::Completed,
            title: None,
            http_status: None,
            duration_ms: crate::runtime::model::now_millis().saturating_sub(started),
        })
    }

    fn reload(&self, target_id: &str) -> Result<(), KeresError> {
        self.command_on(target_id, "Page.reload", serde_json::json!({}))?;
        Ok(())
    }

    fn go_back(&self, target_id: &str) -> Result<(), KeresError> {
        let history = self.command_on(
            target_id,
            "Page.getNavigationHistory",
            serde_json::json!({}),
        )?;
        let current = history
            .get("currentIndex")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if current > 0 {
            self.navigate_to_history_entry(target_id, current - 1, &history)?;
        }
        Ok(())
    }

    fn go_forward(&self, target_id: &str) -> Result<(), KeresError> {
        let history = self.command_on(
            target_id,
            "Page.getNavigationHistory",
            serde_json::json!({}),
        )?;
        let current = history
            .get("currentIndex")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let entries = history
            .get("entries")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        if current < entries.saturating_sub(1) {
            self.navigate_to_history_entry(target_id, current + 1, &history)?;
        }
        Ok(())
    }

    fn resolve_element(
        &self,
        target_id: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<crate::engines::protocol::automation::NativeElementHandle, KeresError> {
        self.resolve_element_selector(target_id, locator)
    }

    fn count_matches(
        &self,
        target_id: &str,
        locator: &crate::automation::model::Locator,
    ) -> Result<u32, KeresError> {
        let expression = crate::engines::protocol::js::locator_count_expression(locator);
        let value = self.evaluate_value(target_id, &expression)?;
        Ok(value.as_u64().unwrap_or(0) as u32)
    }

    fn click(&self, target_id: &str, handle: &str, click_count: u32) -> Result<(), KeresError> {
        if parse_element_handle(handle).0.is_some() {
            return self.frame_click(target_id, handle, false);
        }
        self.coordinate_click(target_id, handle, false, click_count.max(1))
    }

    fn double_click(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        if parse_element_handle(handle).0.is_some() {
            return self.frame_click(target_id, handle, true);
        }
        self.coordinate_click(target_id, handle, true, 1)
    }

    fn fill(&self, target_id: &str, handle: &str, value: &str) -> Result<(), KeresError> {
        let result = self.evaluate_on_selector(
            target_id,
            handle,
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

    fn type_text(&self, target_id: &str, handle: &str, text: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        self.insert_text(target_id, text)
    }

    fn press(&self, target_id: &str, handle: &str, key: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        let (base, code, vk, modifiers) = keyboard_key(key)?;
        self.dispatch_key(target_id, "keyDown", &base, &code, vk, modifiers)?;
        self.dispatch_key(target_id, "keyUp", &base, &code, vk, modifiers)?;
        Ok(())
    }

    fn select_option(
        &self,
        target_id: &str,
        handle: &str,
        values: &[String],
    ) -> Result<(), KeresError> {
        let values_json: Vec<Value> = values.iter().map(|v| serde_json::json!(v)).collect();
        let result = self.evaluate_on_selector(
            target_id,
            handle,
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

    fn check(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::check_expression(true),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn uncheck(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::check_expression(false),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn hover(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        if parse_element_handle(handle).0.is_some() {
            // Synthetic hover inside frames: scroll into view, then dispatch
            // the mouse-over events the element would receive.
            self.evaluate_on_selector(
                target_id,
                handle,
                js::scroll_into_view_expression(),
                serde_json::json!([]),
            )?;
            return Ok(());
        }
        let (x, y, _, _) = self.element_rect(target_id, handle)?;
        self.dispatch_mouse(target_id, "mouseMoved", x, y, "none", 0)?;
        Ok(())
    }

    fn focus(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::focus_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn blur(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::blur_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn scroll_into_view(&self, target_id: &str, handle: &str) -> Result<(), KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::scroll_into_view_expression(),
            serde_json::json!([]),
        )?;
        Ok(())
    }

    fn scroll(&self, target_id: &str, x: i64, y: i64) -> Result<(), KeresError> {
        self.ensure_foreground(target_id);
        self.command_on(
            target_id,
            "Input.dispatchMouseEvent",
            serde_json::json!({
                "type": "mouseWheel",
                "x": 0,
                "y": 0,
                "deltaX": x,
                "deltaY": y
            }),
        )?;
        Ok(())
    }

    fn key_down(&self, target_id: &str, key: &str) -> Result<(), KeresError> {
        let (base, code, vk, modifiers) = keyboard_key(key)?;
        self.dispatch_key(target_id, "keyDown", &base, &code, vk, modifiers)
    }

    fn key_up(&self, target_id: &str, key: &str) -> Result<(), KeresError> {
        let (base, code, vk, modifiers) = keyboard_key(key)?;
        self.dispatch_key(target_id, "keyUp", &base, &code, vk, modifiers)
    }

    fn insert_text(&self, target_id: &str, text: &str) -> Result<(), KeresError> {
        self.ensure_foreground(target_id);
        self.command_on(
            target_id,
            "Input.insertText",
            serde_json::json!({ "text": text }),
        )?;
        Ok(())
    }

    fn mouse_move(&self, target_id: &str, x: f64, y: f64) -> Result<(), KeresError> {
        self.dispatch_mouse(target_id, "mouseMoved", x, y, "none", 0)
    }

    fn mouse_click_at(
        &self,
        target_id: &str,
        x: f64,
        y: f64,
        click_count: u32,
    ) -> Result<(), KeresError> {
        let count = click_count.max(1);
        self.dispatch_mouse(target_id, "mousePressed", x, y, "left", count)?;
        self.dispatch_mouse(target_id, "mouseReleased", x, y, "left", count)
    }

    fn mouse_down(&self, target_id: &str) -> Result<(), KeresError> {
        self.dispatch_mouse(target_id, "mousePressed", 0.0, 0.0, "left", 1)
    }

    fn mouse_up(&self, target_id: &str) -> Result<(), KeresError> {
        self.dispatch_mouse(target_id, "mouseReleased", 0.0, 0.0, "left", 1)
    }

    fn wheel(&self, target_id: &str, delta_x: f64, delta_y: f64) -> Result<(), KeresError> {
        self.ensure_foreground(target_id);
        self.command_on(
            target_id,
            "Input.dispatchMouseEvent",
            serde_json::json!({
                "type": "mouseWheel",
                "x": 0,
                "y": 0,
                "deltaX": delta_x,
                "deltaY": delta_y
            }),
        )?;
        Ok(())
    }

    fn get_text(&self, target_id: &str, handle: &str) -> Result<String, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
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
        target_id: &str,
        handle: &str,
        name: &str,
    ) -> Result<Option<String>, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::get_attribute_expression(),
            serde_json::json!([{ "value": name }]),
        )?;
        if value.is_null() {
            Ok(None)
        } else {
            Ok(value.as_str().map(str::to_string))
        }
    }

    fn get_property(&self, target_id: &str, handle: &str, name: &str) -> Result<Value, KeresError> {
        self.evaluate_on_selector(
            target_id,
            handle,
            js::get_property_expression(),
            serde_json::json!([{ "value": name }]),
        )
    }

    fn get_html(&self, target_id: &str, handle: &str) -> Result<String, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::get_html_expression(),
            serde_json::json!([]),
        )?;
        value
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| KeresError::element_not_found("html unavailable"))
    }

    fn is_visible(&self, target_id: &str, handle: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::is_visible_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_enabled(&self, target_id: &str, handle: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::is_enabled_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_checked(&self, target_id: &str, handle: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::is_checked_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn is_editable(&self, target_id: &str, handle: &str) -> Result<bool, KeresError> {
        let value = self.evaluate_on_selector(
            target_id,
            handle,
            js::is_editable_expression(),
            serde_json::json!([]),
        )?;
        Ok(value.as_bool().unwrap_or(false))
    }

    fn evaluate(&self, target_id: &str, script: &str) -> Result<Value, KeresError> {
        self.evaluate_value(target_id, script)
    }

    fn evaluate_in_frame(
        &self,
        target_id: &str,
        frame_locator: &crate::automation::model::Locator,
        script: &str,
    ) -> Result<Value, KeresError> {
        let handle = self.resolve_frame_element(
            target_id,
            frame_locator,
            &crate::automation::model::Locator::Css {
                selector: "html".to_string(),
            },
        )?;
        let (frame_id, _) = parse_element_handle(&handle);
        let frame_id = frame_id.ok_or_else(|| {
            KeresError::frame_not_found("could not resolve the iframe execution context")
        })?;
        self.evaluate_value_in_world(target_id, frame_id, script)
    }

    fn snapshot(
        &self,
        target_id: &str,
        limits: &SnapshotLimits,
    ) -> Result<PageSnapshot, KeresError> {
        let expression = js::snapshot_expression(limits);
        let value = self.evaluate_value(target_id, &expression)?;
        self.parse_snapshot(value, target_id)
    }

    fn screenshot(
        &self,
        target_id: &str,
        options: &ScreenshotOptions,
    ) -> Result<ScreenshotData, KeresError> {
        let (clip, full_page, width, height) = self.screenshot_geometry(target_id, options)?;
        let result = self.capture_screenshot(target_id, options, clip.as_ref(), full_page)?;
        let data = result
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KeresError::script_error("screenshot returned no data"))?
            .to_string();
        Ok(ScreenshotData {
            format: options.format,
            mime: if options.format == ScreenshotFormat::Png {
                "image/png"
            } else {
                "image/jpeg"
            }
            .to_string(),
            base64: data,
            width,
            height,
        })
    }

    fn screenshot_element(
        &self,
        target_id: &str,
        handle: &str,
        format: &ScreenshotFormat,
        quality: Option<u8>,
    ) -> Result<ScreenshotData, KeresError> {
        let (x, y, w, h) = self.element_rect(target_id, handle)?;
        let clip = serde_json::json!({
            "x": x - w / 2.0,
            "y": y - h / 2.0,
            "width": w,
            "height": h,
            "scale": 1
        });
        let options = ScreenshotOptions {
            mode: ScreenshotMode::Viewport,
            format: *format,
            quality,
            full_page: false,
        };
        let result = self.capture_screenshot(target_id, &options, Some(&clip), false)?;
        let data = result
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KeresError::script_error("screenshot returned no data"))?
            .to_string();
        Ok(ScreenshotData {
            format: *format,
            mime: if *format == ScreenshotFormat::Png {
                "image/png"
            } else {
                "image/jpeg"
            }
            .to_string(),
            base64: data,
            width: w as u32,
            height: h as u32,
        })
    }

    fn get_cookies(&self, target_id: &str) -> Result<Vec<CookieModel>, KeresError> {
        let url = self.evaluate_value(target_id, "location.href")?;
        let url = url.as_str().unwrap_or_default();
        self.cookies_for_url(target_id, url)
    }

    fn get_all_cookies(&self, target_id: &str) -> Result<Vec<CookieModel>, KeresError> {
        let result = self.command_on(target_id, "Storage.getCookies", serde_json::json!({}))?;
        let cookies = result
            .get("cookies")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(cookies
            .into_iter()
            .filter_map(|cookie| cdp_cookie_to_model(&cookie))
            .collect())
    }

    fn set_cookie(&self, target_id: &str, cookie: &CookieModel) -> Result<(), KeresError> {
        let host = cookie.domain.trim_start_matches('.');
        if host.is_empty() {
            return Err(KeresError::script_error("cookie has no domain"));
        }
        let scheme = if cookie.secure { "https" } else { "http" };
        let path = if cookie.path.is_empty() {
            "/"
        } else {
            cookie.path.as_str()
        };
        let mut params = serde_json::json!({
            "name": cookie.name,
            "value": cookie.value,
            "url": format!("{scheme}://{host}{path}"),
            "path": path,
            "secure": cookie.secure,
            "httpOnly": cookie.http_only
        });
        if cookie.domain.starts_with('.') {
            params["domain"] = serde_json::Value::String(cookie.domain.clone());
        }
        if let Some(same_site) = cookie.same_site.as_deref() {
            let normalized = match same_site.to_ascii_lowercase().as_str() {
                "strict" => "Strict",
                "lax" => "Lax",
                "none" => "None",
                _ => "",
            };
            if !normalized.is_empty() {
                params["sameSite"] = serde_json::Value::String(normalized.to_string());
            }
        }
        if let Some(expires_ms) = cookie.expires_ms {
            if expires_ms > 0 {
                params["expires"] = serde_json::json!(expires_ms as f64 / 1000.0);
            }
        }
        self.command_on(target_id, "Network.setCookie", params)?;
        Ok(())
    }

    fn delete_cookie(&self, target_id: &str, name: &str, url: &str) -> Result<(), KeresError> {
        self.command_on(
            target_id,
            "Network.deleteCookies",
            serde_json::json!({ "name": name, "url": url }),
        )?;
        Ok(())
    }

    fn clear_cookies(&self, target_id: &str) -> Result<(), KeresError> {
        self.command_on(
            target_id,
            "Network.clearBrowserCookies",
            serde_json::json!({}),
        )?;
        Ok(())
    }

    fn get_storage(
        &self,
        target_id: &str,
        storage_type: StorageType,
    ) -> Result<Vec<StorageEntry>, KeresError> {
        let expression = js::storage_get_expression(storage_type);
        let value = self.evaluate_value(target_id, &expression)?;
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
        target_id: &str,
        storage_type: StorageType,
        key: &str,
        value: &str,
    ) -> Result<(), KeresError> {
        let expression = js::storage_set_expression(storage_type);
        let key_json = serde_json::to_string(key).unwrap_or_default();
        let value_json = serde_json::to_string(value).unwrap_or_default();
        self.evaluate_value(
            target_id,
            &format!("({expression})({key_json}, {value_json})"),
        )?;
        Ok(())
    }

    fn remove_storage(
        &self,
        target_id: &str,
        storage_type: StorageType,
        key: &str,
    ) -> Result<(), KeresError> {
        let expression = js::storage_remove_expression(storage_type);
        let key_json = serde_json::to_string(key).unwrap_or_default();
        self.evaluate_value(target_id, &format!("({expression})({key_json})"))?;
        Ok(())
    }

    fn clear_storage(&self, target_id: &str, storage_type: StorageType) -> Result<(), KeresError> {
        let expression = js::storage_clear_expression(storage_type);
        self.evaluate_value(target_id, &expression)?;
        Ok(())
    }

    fn list_frames(&self, target_id: &str) -> Result<Vec<FrameInfo>, KeresError> {
        let result = self.command_on(target_id, "Page.getFrameTree", serde_json::json!({}))?;
        let mut frames = Vec::new();
        collect_cdp_frames(
            result.get("frameTree").cloned().unwrap_or_default(),
            None,
            &mut frames,
        );
        Ok(frames)
    }

    fn dialog_accept(&self, target_id: &str) -> Result<(), KeresError> {
        self.command_on(
            target_id,
            "Page.handleJavaScriptDialog",
            serde_json::json!({ "accept": true }),
        )?;
        Ok(())
    }

    fn dialog_dismiss(&self, target_id: &str) -> Result<(), KeresError> {
        self.command_on(
            target_id,
            "Page.handleJavaScriptDialog",
            serde_json::json!({ "accept": false }),
        )?;
        Ok(())
    }

    fn dialog_input(&self, target_id: &str, text: &str) -> Result<(), KeresError> {
        self.command_on(
            target_id,
            "Page.handleJavaScriptDialog",
            serde_json::json!({ "accept": true, "promptText": text }),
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

    fn list_network_requests(
        &self,
        target_id: &str,
    ) -> Result<Vec<NetworkRequestSummary>, KeresError> {
        let network = self.network.lock().expect("network cache poisoned");
        Ok(network.get(target_id).cloned().unwrap_or_default())
    }

    fn inspect_request_context(
        &self,
        target_id: &str,
        url: Option<&str>,
    ) -> Result<PageRequestContext, KeresError> {
        let requested = match url.map(str::trim).filter(|value| !value.is_empty()) {
            Some(url) => url.to_string(),
            None => {
                let value = self.evaluate_value(target_id, "location.href")?;
                value.as_str().unwrap_or_default().to_string()
            }
        };
        if requested.is_empty() {
            return Err(KeresError::internal(
                "cannot sniff a request context without a page URL",
            ));
        }
        let requests = self.list_network_requests(target_id)?;
        let requested_host = document_host(&requested);
        let summary = requests
            .iter()
            .rev()
            .find(|request| same_document_url(&request.url, &requested))
            .or_else(|| {
                requests
                    .iter()
                    .rev()
                    .find(|request| same_request_path(&request.url, &requested))
            })
            .or_else(|| {
                if url.is_none() {
                    requests
                        .iter()
                        .rev()
                        .find(|request| request.resource_type.as_deref() == Some("Document"))
                } else {
                    None
                }
            })
            .or_else(|| {
                requests.iter().rev().find(|request| {
                    request.resource_type.as_deref() == Some("Document")
                        && !requested_host.is_empty()
                        && document_host(&request.url) == requested_host
                })
            })
            .ok_or_else(|| {
                KeresError::internal(format!(
                    "no document request was observed for {requested}; refresh the page with browser_refresh_sniff(url) and retry"
                ))
            })?;
        let cookies = self.cookies_for_url(target_id, &summary.url)?;
        Ok(PageRequestContext {
            url: summary.url.clone(),
            method: summary.method.clone(),
            request_headers: summary.request_headers.clone(),
            cookies,
            captured_at_ms: crate::runtime::model::now_millis(),
        })
    }

    fn network_response_body(
        &self,
        target_id: &str,
        request_id: &str,
    ) -> Result<(String, bool), KeresError> {
        let session_id = self.ensure_target(target_id)?;
        let result = self
            .client
            .command_with_session(
                "Network.getResponseBody",
                serde_json::json!({ "requestId": request_id }),
                &session_id,
            )
            .map_err(|error| self.automation_error("Network.getResponseBody", error))?;
        let body = result
            .get("body")
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string();
        let base64_encoded = result
            .get("base64Encoded")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        Ok((body, base64_encoded))
    }

    fn resolve_frame_element(
        &self,
        target_id: &str,
        frame_locator: &crate::automation::model::Locator,
        inner_locator: &crate::automation::model::Locator,
    ) -> Result<String, KeresError> {
        // 1. Locate the iframe element in the main document.
        let frame_css = self.resolve_element_selector(target_id, frame_locator)?;
        // 2. Ask the DOM domain which frame owns it (iframe owner nodes carry
        //    the content frame id).
        let root = self.command_on(
            target_id,
            "DOM.getDocument",
            serde_json::json!({ "depth": 0 }),
        )?;
        let root_id = root
            .pointer("/root/nodeId")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let node = self.command_on(
            target_id,
            "DOM.querySelector",
            serde_json::json!({ "nodeId": root_id, "selector": frame_css }),
        )?;
        let node_id = node.get("nodeId").and_then(|v| v.as_u64()).unwrap_or(0);
        if node_id == 0 {
            return Err(KeresError::element_not_found(
                "the iframe element did not match",
            ));
        }
        let described = self.command_on(
            target_id,
            "DOM.describeNode",
            serde_json::json!({ "nodeId": node_id, "depth": 0 }),
        )?;
        let frame_id = described
            .pointer("/node/frameId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| KeresError::frame_not_found("the matched element is not a frame"))?
            .to_string();
        // 3. Resolve the inner locator inside that frame's isolated world.
        let expression = js::resolve_selector_expression(inner_locator);
        let value = self.evaluate_value_in_world(target_id, &frame_id, &expression)?;
        let inner_css = value
            .as_str()
            .ok_or_else(|| KeresError::element_not_found("no element inside the frame matched"))?
            .to_string();
        Ok(encode_frame_handle(&frame_id, &inner_css))
    }

    fn set_input_files(
        &self,
        target_id: &str,
        handle: &str,
        files: &[String],
    ) -> Result<(), KeresError> {
        let (frame, selector) = parse_element_handle(handle);
        if frame.is_some() {
            return Err(KeresError::invalid_argument(
                "file upload inside frames is not supported yet",
            ));
        }
        let root = self.command_on(
            target_id,
            "DOM.getDocument",
            serde_json::json!({ "depth": 0 }),
        )?;
        let root_id = root
            .pointer("/root/nodeId")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let node = self.command_on(
            target_id,
            "DOM.querySelector",
            serde_json::json!({ "nodeId": root_id, "selector": selector }),
        )?;
        let node_id = node.get("nodeId").and_then(|v| v.as_u64()).unwrap_or(0);
        if node_id == 0 {
            return Err(KeresError::element_not_found(
                "the file input did not match an element",
            ));
        }
        self.command_on(
            target_id,
            "DOM.setFileInputFiles",
            serde_json::json!({ "files": files, "nodeId": node_id }),
        )?;
        Ok(())
    }

    fn add_route(
        &self,
        target_id: &str,
        pattern: &UrlPattern,
        action: &RouteAction,
    ) -> Result<(), KeresError> {
        {
            let mut routes = self.routes.lock().expect("routes lock poisoned");
            routes
                .entry(target_id.to_string())
                .or_default()
                .push(RouteRule {
                    pattern: pattern.clone(),
                    action: action.clone(),
                });
        }
        // The map is not held across the Fetch.enable round-trip (see
        // ensure_target): a wedged tab must not serialize the session.
        let session_id = self
            .targets
            .lock()
            .expect("cdp target map poisoned")
            .get(target_id)
            .filter(|state| !state.fetch_enabled)
            .map(|state| state.session_id.clone());
        if let Some(session_id) = session_id {
            self.client
                .command_with_session(
                    "Fetch.enable",
                    serde_json::json!({
                        "patterns": [{ "urlPattern": "*", "requestStage": "Request" }]
                    }),
                    &session_id,
                )
                .map_err(|error| self.automation_error("Fetch.enable", error))?;
            if let Some(state) = self
                .targets
                .lock()
                .expect("cdp target map poisoned")
                .get_mut(target_id)
            {
                state.fetch_enabled = true;
            }
        }
        Ok(())
    }

    fn clear_routes(
        &self,
        target_id: &str,
        pattern: Option<&UrlPattern>,
    ) -> Result<(), KeresError> {
        let empty_now = {
            let mut routes = self.routes.lock().expect("routes lock poisoned");
            match routes.get_mut(target_id) {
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
            // Same lock hygiene as add_route: resolve under the lock, talk
            // without it, flip the flag after.
            let session_id = self
                .targets
                .lock()
                .expect("cdp target map poisoned")
                .get(target_id)
                .filter(|state| state.fetch_enabled)
                .map(|state| state.session_id.clone());
            if let Some(session_id) = session_id {
                let _ = self.client.command_with_session(
                    "Fetch.disable",
                    serde_json::json!({}),
                    &session_id,
                );
                if let Some(state) = self
                    .targets
                    .lock()
                    .expect("cdp target map poisoned")
                    .get_mut(target_id)
                {
                    state.fetch_enabled = false;
                }
            }
        }
        Ok(())
    }
}

impl CdpSession {
    fn cookies_for_url(&self, target_id: &str, url: &str) -> Result<Vec<CookieModel>, KeresError> {
        let result = self.command_on(
            target_id,
            "Network.getCookies",
            serde_json::json!({ "urls": [url] }),
        )?;
        let cookies = result
            .get("cookies")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(cookies
            .into_iter()
            .filter_map(|cookie| cdp_cookie_to_model(&cookie))
            .collect())
    }

    fn screenshot_geometry(
        &self,
        target_id: &str,
        options: &ScreenshotOptions,
    ) -> Result<(Option<Value>, bool, u32, u32), KeresError> {
        match options.mode {
            ScreenshotMode::Viewport => {
                let size = self
                    .evaluate_value(target_id, "({w: window.innerWidth, h: window.innerHeight})")?;
                let w = size.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
                let h = size.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
                Ok((None, false, w, h))
            }
            ScreenshotMode::FullPage => {
                let size = self.evaluate_value(
                    target_id,
                    "({w: Math.max(document.documentElement.scrollWidth, document.body.scrollWidth), h: Math.max(document.documentElement.scrollHeight, document.body.scrollHeight)})",
                )?;
                let w = size.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
                let h = size.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0) as u32;
                Ok((
                    Some(
                        serde_json::json!({ "x": 0, "y": 0, "width": w, "height": h, "scale": 1 }),
                    ),
                    true,
                    w,
                    h,
                ))
            }
            ScreenshotMode::Element => {
                // Element screenshots go through `screenshot_element`; the
                // generic path captures the viewport honestly.
                Ok((None, false, 0, 0))
            }
        }
    }

    fn capture_screenshot(
        &self,
        target_id: &str,
        options: &ScreenshotOptions,
        clip: Option<&Value>,
        full_page: bool,
    ) -> Result<Value, KeresError> {
        let format = match options.format {
            ScreenshotFormat::Png => "png",
            ScreenshotFormat::Jpeg => "jpeg",
        };
        let mut params = serde_json::json!({
            "format": format,
            "captureBeyondViewport": full_page
        });
        if options.quality.is_some() && options.format == ScreenshotFormat::Jpeg {
            params["quality"] = serde_json::json!(options.quality.unwrap_or(90));
        }
        if let Some(clip) = clip {
            params["clip"] = clip.clone();
        }
        self.command_on(target_id, "Page.captureScreenshot", params)
    }
}

/// Builds the `Input.dispatchMouseEvent` payload.
///
/// `buttons` is the bitmask of buttons held DOWN during the event. Without
/// it the renderer never registers a press, so the browser synthesises no
/// `click` event and the click is a SILENT NO-OP that still reports
/// success. Found live: a CDP-driven Chromium answered the press/release
/// pair and the page recorded zero clicks.
fn mouse_event_params(
    event_type: &str,
    x: f64,
    y: f64,
    button: &str,
    click_count: u32,
) -> serde_json::Value {
    let buttons = if event_type == "mousePressed" { 1 } else { 0 };
    serde_json::json!({
        "type": event_type,
        "x": x,
        "y": y,
        "button": button,
        "buttons": buttons,
        "clickCount": click_count
    })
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

fn collect_cdp_frames(value: Value, parent_id: Option<String>, out: &mut Vec<FrameInfo>) {
    let frame = value.get("frame").cloned().unwrap_or_default();
    let frame_id = frame
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    if !frame_id.is_empty() {
        out.push(FrameInfo {
            frame_id: frame_id.clone(),
            parent_id: parent_id.clone(),
            url: frame
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            name: frame
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        });
    }
    for child in value
        .get("childFrames")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
    {
        collect_cdp_frames(child, Some(frame_id.clone()), out);
    }
}

fn document_host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or_default()
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn same_document_url(left: &str, right: &str) -> bool {
    fn normalize(value: &str) -> String {
        value
            .split('#')
            .next()
            .unwrap_or(value)
            .trim_end_matches('/')
            .to_ascii_lowercase()
    }
    normalize(left) == normalize(right)
}

/// Match an endpoint request when its dynamic query differs (the same path,
/// different `srtst`/`vet`/`xsrf` tokens). Transport sniffing needs this for
/// XHR/async endpoints such as Google's `/async/folwr`, not just Document
/// navigations.
fn same_request_path(left: &str, right: &str) -> bool {
    fn normalize(value: &str) -> String {
        let without_fragment = value.split('#').next().unwrap_or(value);
        let without_query = without_fragment
            .split('?')
            .next()
            .unwrap_or(without_fragment);
        without_query.trim_end_matches('/').to_ascii_lowercase()
    }
    normalize(left) == normalize(right)
}

/// Normalizes a CDP header object into a map. Header names are lower-cased so
/// the extra-info event can merge case-insensitively with the initial request.
fn headers_from_json(value: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(object) = value.and_then(Value::as_object) else {
        return out;
    };
    for (name, value) in object {
        let name = name.trim();
        if name.is_empty() || name.starts_with(':') {
            continue;
        }
        let Some(value) = value.as_str() else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        out.insert(name.to_ascii_lowercase(), value.to_string());
    }
    out
}

fn cdp_cookie_to_model(value: &Value) -> Option<CookieModel> {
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
            .get("expires")
            .and_then(|v| v.as_f64())
            .map(|s| (s * 1000.0) as u64),
    })
}

/// Maps a key name (or character) to CDP `{key, code, windowsVirtualKeyCode, modifiers}`.
fn keyboard_key(key: &str) -> Result<(String, String, i32, i32), KeresError> {
    let (modifiers, base) = split_shortcut(key);
    let (key_name, code, vk) = named_key(base)?;
    Ok((key_name, code, vk, modifiers))
}

fn split_shortcut(key: &str) -> (i32, &str) {
    let parts: Vec<&str> = key.split('+').collect();
    let mut modifiers = 0;
    let mut base = key;
    let mut i = 0;
    while i < parts.len() {
        match parts[i].to_lowercase().as_str() {
            "control" | "ctrl" => modifiers |= 2,
            "shift" => modifiers |= 8,
            "alt" => modifiers |= 1,
            "meta" | "win" | "command" => modifiers |= 4,
            _ => {
                base = parts[i];
                break;
            }
        }
        i += 1;
    }
    (modifiers, base)
}

fn named_key(key: &str) -> Result<(String, String, i32), KeresError> {
    let lower = key.to_lowercase();
    let named: &[(&str, &str, &str, i32)] = &[
        ("enter", "Enter", "Enter", 13),
        ("escape", "Escape", "Escape", 27),
        ("tab", "Tab", "Tab", 9),
        ("backspace", "Backspace", "Backspace", 8),
        ("delete", "Delete", "Delete", 46),
        ("arrowup", "ArrowUp", "ArrowUp", 38),
        ("arrowdown", "ArrowDown", "ArrowDown", 40),
        ("arrowleft", "ArrowLeft", "ArrowLeft", 37),
        ("arrowright", "ArrowRight", "ArrowRight", 39),
        ("home", "Home", "Home", 36),
        ("end", "End", "End", 35),
        ("pageup", "PageUp", "PageUp", 33),
        ("pagedown", "PageDown", "PageDown", 34),
        ("space", " ", "Space", 32),
    ];
    if let Some((_, name, code, vk)) = named.iter().find(|(n, ..)| *n == lower) {
        return Ok((name.to_string(), code.to_string(), *vk));
    }
    if lower.starts_with('f') && lower.len() > 1 {
        if let Ok(num) = lower[1..].parse::<i32>() {
            if (1..=12).contains(&num) {
                let name = format!("F{num}");
                return Ok((name.clone(), name.clone(), 111 + num));
            }
        }
    }
    let chars: Vec<char> = key.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        let upper = c.to_ascii_uppercase();
        let code = if c.is_ascii_alphanumeric() {
            format!("Key{upper}")
        } else {
            "Unidentified".to_string()
        };
        return Ok((upper.to_string(), code, c as i32));
    }
    Err(KeresError::invalid_locator(format!("unknown key {key}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_headers_are_normalized_for_internal_sniffing() {
        let headers = headers_from_json(Some(&serde_json::json!({
            "User-Agent": "Browser/1.0",
            "Accept": "text/html",
            ":authority": "example.com",
            "Empty": "",
            "Number": 1
        })));
        assert_eq!(
            headers.get("user-agent").map(String::as_str),
            Some("Browser/1.0")
        );
        assert_eq!(headers.get("accept").map(String::as_str), Some("text/html"));
        assert!(!headers.contains_key(":authority"));
        assert!(!headers.contains_key("empty"));
        assert!(!headers.contains_key("number"));
        assert!(same_document_url(
            "https://example.com/path/#frag",
            "https://example.com/path"
        ));
        assert_eq!(
            document_host("https://www.example.com:443/a"),
            "www.example.com"
        );
    }

    #[test]
    fn a_mouse_press_carries_the_buttons_bitmask() {
        // Regression: without `buttons`, Chromium registers no press and
        // synthesises no `click` event — the click silently did nothing.
        let pressed = mouse_event_params("mousePressed", 10.0, 20.0, "left", 1);
        assert_eq!(pressed["buttons"], serde_json::json!(1));
        assert_eq!(pressed["button"], serde_json::json!("left"));
        assert_eq!(pressed["clickCount"], serde_json::json!(1));
        let released = mouse_event_params("mouseReleased", 10.0, 20.0, "left", 1);
        assert_eq!(released["buttons"], serde_json::json!(0));
    }

    #[test]
    fn named_keys_map_to_cdp_fields() {
        let (key, code, vk) = named_key("Enter").unwrap();
        assert_eq!(key, "Enter");
        assert_eq!(code, "Enter");
        assert_eq!(vk, 13);
        let (key, code, vk) = named_key("ArrowDown").unwrap();
        assert_eq!(key, "ArrowDown");
        assert_eq!(vk, 40);
        assert_eq!(code, "ArrowDown");
    }

    #[test]
    fn characters_map_to_upper_case_keys() {
        let (key, code, vk) = named_key("a").unwrap();
        assert_eq!(key, "A");
        assert_eq!(code, "KeyA");
        assert_eq!(vk, 'a' as i32);
    }

    #[test]
    fn function_keys_map() {
        let (key, code, vk) = named_key("F5").unwrap();
        assert_eq!(key, "F5");
        assert_eq!(vk, 116);
        let _ = code;
    }

    #[test]
    fn unknown_keys_error() {
        assert!(named_key("NonsenseKey").is_err());
    }

    #[test]
    fn attach_failure_names_a_closed_tab() {
        // Tab gone from the browser listing: honest page error, not CDP text.
        let fallback = KeresError::engine_cdp_connect_failed("No target with given id found");
        let mapped = CdpSession::attach_failure_for(
            "target-9",
            Some(vec!["target-1".to_string()]),
            fallback,
        );
        assert_eq!(mapped.code, "PAGE_NOT_FOUND");
        assert!(mapped.message.contains("closed"), "{}", mapped.message);
        // Tab still listed: the original error travels untouched.
        let fallback = KeresError::engine_cdp_connect_failed("boom");
        let kept = CdpSession::attach_failure_for(
            "target-1",
            Some(vec!["target-1".to_string()]),
            fallback,
        );
        assert_eq!(
            kept.message,
            "unable to connect to the browser automation endpoint: boom"
        );
        // Browser unlistable: original error travels untouched.
        let fallback = KeresError::engine_cdp_connect_failed("boom");
        let kept = CdpSession::attach_failure_for("target-1", None, fallback);
        assert!(kept.message.ends_with("boom"), "{}", kept.message);
    }

    #[test]
    fn stale_session_detection_matches_browser_wording() {
        // The exact failure from the field: dead flattened session after
        // browser churn.
        let stale = KeresError::engine_cdp_connect_failed("Session with given id not found.");
        assert!(
            CdpSession::is_stale_session_error(&stale),
            "{}",
            stale.message
        );
        for message in [
            "No session with given id",
            "unknown session id",
            "Invalid session",
            "session does not exist",
        ] {
            let error = KeresError::engine_cdp_connect_failed(message);
            assert!(CdpSession::is_stale_session_error(&error), "{message}");
        }
        // Real failures must NOT trigger a pointless re-attach.
        for message in [
            "the browser automation endpoint did not respond in time",
            "No node with given id found",
            "Could not find element",
            "navigation failed: net::ERR_CONNECTION_REFUSED",
        ] {
            let error = KeresError::engine_cdp_connect_failed(message);
            assert!(!CdpSession::is_stale_session_error(&error), "{message}");
        }
    }

    #[test]
    fn shortcuts_split_modifiers() {
        let (modifiers, base) = split_shortcut("Control+a");
        assert_eq!(modifiers, 2);
        assert_eq!(base, "a");
        let (modifiers, base) = split_shortcut("Control+Shift+Enter");
        assert_eq!(modifiers, 10);
        assert_eq!(base, "Enter");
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
        assert_eq!(elements[0].role.as_deref(), Some("button"));
        assert!(elements[0].states.visible);
    }

    #[test]
    fn cdp_cookie_mapping() {
        let json = serde_json::json!({
            "name": "session",
            "value": "abc",
            "domain": ".example.com",
            "path": "/",
            "secure": true,
            "httpOnly": true,
            "sameSite": "Lax",
            "expires": 1_700_000_000.0
        });
        let cookie = cdp_cookie_to_model(&json).unwrap();
        assert_eq!(cookie.name, "session");
        assert_eq!(cookie.value, "abc");
        assert!(cookie.secure);
        assert!(cookie.http_only);
        assert_eq!(cookie.same_site.as_deref(), Some("Lax"));
    }

    #[test]
    fn frames_collected_recursively() {
        let json = serde_json::json!({
            "frame": { "id": "main", "url": "https://a", "name": "top" },
            "childFrames": [
                { "frame": { "id": "child", "url": "https://b", "name": null }, "childFrames": [] }
            ]
        });
        let mut frames = Vec::new();
        collect_cdp_frames(json, None, &mut frames);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].parent_id.as_deref(), Some("main"));
    }
}
