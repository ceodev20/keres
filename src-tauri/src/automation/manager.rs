//! Automation Manager (Stage 10).
//!
//! The engine-neutral service that turns a live session into a controllable
//! browser. Every operation passes through the same pipeline:
//!
//! ```text
//! Request → Session validation → Permission → Capability → Input validation
//!   → Execution → Result normalization → Event/Audit → Response
//! ```
//!
//! The manager talks only to the session's [`AutomationBackend`]; CDP and BiDi
//! stay below. It also owns per-session element refs and cooperative
//! cancellation. This is the single browser-control system every consumer
//! (desktop UX, CLI, MCP, agents, Playwright compatibility) goes through.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use crate::auth::AuthManager;

use crate::automation::capabilities::{AutomationCapabilities, AUT_CAP_BATCH};
use crate::automation::events::{action_event, AutomationEvent, AutomationEventBus};
use crate::automation::model::{
    timeouts, ActionResult, ActionStatus, AutomationOperation, AutomationRequest, BatchResult,
    DialogInfo, ElementTarget, LoadState, Locator, NavigationResult, PageSnapshot, ScreenshotData,
    SnapshotElement, StorageEntry, StorageOriginState, StorageStateModel, StorageType, UrlPattern,
    WaitForSelectorState,
};
use crate::automation::refs::ElementRefRegistry;
use crate::automation::waits::{
    normalize_navigation_url, poll_until, sleep_cancellable, url_matches, validate_navigation_url,
};
use crate::errors::KeresError;
use crate::session::manager::SessionManager;
use crate::session::model::SessionPermission;

pub struct AutomationManager {
    sessions: Arc<SessionManager>,
    events: Arc<AutomationEventBus>,
    refs: Mutex<HashMap<String, Arc<ElementRefRegistry>>>,
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// MCP workflow capture (attached once at startup). Records successful
    /// ops on MCP/API sessions as replayable human recordings. `None` in
    /// tests and harnesses that don't wire it — the pipeline never depends
    /// on it.
    mcp_capture: Mutex<Option<Arc<crate::human::mcp_capture::McpCapture>>>,
    /// ADR-100 shared workflow authoring capture. Records successful operations
    /// on an active capture draft owned by the authoring service.
    authoring_capture: Mutex<Option<Arc<crate::workflows::authoring_service::WorkflowAuthoring>>>,
    /// Suspension enforcement (ADR-041 D2g): the driving floor. Playback,
    /// replay, MCP tools, tasks, and agents all funnel browser control
    /// through `execute_with_cancel` — one check here stops every driver
    /// even if a live browser somehow exists. Same precedent as Composio;
    /// `None` only in tests, production always wires it.
    auth_gate: RwLock<Option<Arc<AuthManager>>>,
}

/// Records the end-to-end wall time of one automation operation when the
/// pipeline returns, however it returns (Stage 15 latency metric).
struct OperationLatencyGuard {
    name: &'static str,
    started: std::time::Instant,
}

impl Drop for OperationLatencyGuard {
    fn drop(&mut self) {
        crate::runtime::metrics::global()
            .record_operation(self.name, self.started.elapsed().as_millis() as u64);
    }
}

impl AutomationManager {
    pub fn new(sessions: Arc<SessionManager>, events: Arc<AutomationEventBus>) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            events,
            refs: Mutex::new(HashMap::new()),
            running: Mutex::new(HashMap::new()),
            mcp_capture: Mutex::new(None),
            authoring_capture: Mutex::new(None),
            auth_gate: RwLock::new(None),
        })
    }

    /// Installs suspension enforcement. Called once during startup,
    /// desktop and CLI.
    pub fn set_auth_gate(&self, auth: Arc<AuthManager>) {
        if let Ok(mut gate) = self.auth_gate.write() {
            *gate = Some(auth);
        }
    }

    fn deny_if_suspended(&self) -> Result<(), KeresError> {
        if let Some(auth) = self.auth_gate.read().ok().and_then(|gate| gate.clone()) {
            auth.deny_if_suspended()?;
        }
        Ok(())
    }

    /// Attaches the MCP workflow capture. Called once at startup; the
    /// capture subscribes to session events separately.
    pub fn set_mcp_capture(&self, capture: Arc<crate::human::mcp_capture::McpCapture>) {
        *self.mcp_capture.lock().expect("mcp capture lock poisoned") = Some(capture);
    }

    /// Attaches the shared authoring capture (ADR-100). Called once at startup
    /// from the active workspace; each workspace capture is also indexed by
    /// session id, so the hook is a cheap no-op when no capture is active.
    pub fn set_authoring_capture(
        &self,
        authoring: Arc<crate::workflows::authoring_service::WorkflowAuthoring>,
    ) {
        *self
            .authoring_capture
            .lock()
            .expect("authoring capture lock poisoned") = Some(authoring);
    }

    /// Feeds a finished op to the MCP capture (no-op unless attached and the
    /// session is an MCP session). `Ref` targets resolve to their locator
    /// first — refs die with the live session and are useless at replay.
    fn capture_mcp_op(&self, session_id: &str, op: &AutomationOperation, succeeded: bool) {
        let ref_locator = match op_target(op) {
            Some((page_id, ElementTarget::Ref { ref_id })) => {
                self.refs_for(session_id).resolve(ref_id, page_id).ok()
            }
            _ => None,
        };
        let capture = self
            .mcp_capture
            .lock()
            .expect("mcp capture lock poisoned")
            .clone();
        if let Some(capture) = capture {
            capture.record_op(session_id, op, succeeded, ref_locator.as_ref());
        }
        let authoring = self
            .authoring_capture
            .lock()
            .expect("authoring capture lock poisoned")
            .clone();
        if let Some(authoring) = authoring {
            authoring.record_capture_op(session_id, op, succeeded, ref_locator.as_ref());
        }
    }

    /// The automation event bus, for interface layers that fan events out
    /// (Tauri emit, the Stage 12 gateway pump).
    pub fn events(&self) -> Arc<AutomationEventBus> {
        Arc::clone(&self.events)
    }

    // --- public API ---------------------------------------------------------

    pub fn capabilities(&self, session_id: &str) -> Result<AutomationCapabilities, KeresError> {
        let context = self.sessions.automation_context(session_id)?;
        Ok(AutomationCapabilities::for_engine(context.engine))
    }

    pub fn open_dialogs(&self, session_id: &str) -> Result<Vec<DialogInfo>, KeresError> {
        self.sessions.automation_context(session_id)?;
        self.sessions
            .with_backend(session_id, |backend| Ok(backend.open_dialogs()))
    }

    /// Executes a single automation operation through the full pipeline.
    pub fn execute(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        self.execute_with_cancel(request, &Arc::new(AtomicBool::new(false)))
    }

    /// Executes with a caller-owned cancel flag: waits poll against it, so a
    /// replay's Stop button (or any owner) interrupts in-flight waits instead
    /// of going dead until the timeout. Non-wait ops are unaffected.
    pub fn execute_with_cancel(
        &self,
        request: AutomationRequest,
        cancel: &Arc<AtomicBool>,
    ) -> Result<ActionResult, KeresError> {
        self.deny_if_suspended()?;
        let action_id = crate::automation::model::allocate_action_id(request.action_id);
        let started = crate::runtime::model::now_millis();
        let wall_started = std::time::Instant::now();
        let operation_name = operation_name(&request.operation);
        // Record end-to-end latency when the pipeline finishes (Stage 15).
        let _latency_guard = OperationLatencyGuard {
            name: operation_name,
            started: wall_started,
        };

        // The session context also validates the session is ready.
        let context = self.sessions.automation_context(&request.session_id)?;
        self.running
            .lock()
            .expect("running actions lock poisoned")
            .insert(action_id.clone(), Arc::clone(cancel));

        self.events.publish(AutomationEvent::ActionStarted {
            session_id: request.session_id.clone(),
            action_id: action_id.clone(),
            operation: operation_name.to_string(),
        });

        // Batch is handled recursively; each sub-action is validated itself.
        if let AutomationOperation::Batch { actions } = &request.operation {
            let batch_result = self.run_batch(&request.session_id, actions, cancel);
            let status = if batch_result.failed {
                ActionStatus::Failed
            } else {
                ActionStatus::Completed
            };
            self.finish_action(
                &request.session_id,
                &action_id,
                operation_name,
                status,
                started,
                cancel,
            );
            return Ok(ActionResult::completed(
                action_id,
                started,
                Some(serde_json::to_value(batch_result).unwrap_or_default()),
            ));
        }

        let result = self.run_operation(&request.session_id, &request.operation, cancel);

        // Navigation invalidates element refs for the navigated page: the old
        // DOM is gone, so refs must not silently resolve to new elements.
        if let AutomationOperation::Navigate { page_id, .. } = &request.operation {
            if result.is_ok() {
                self.refs_for(&request.session_id).invalidate_page(page_id);
            }
        }

        let (status, data, error) = match result {
            Ok(data) => (ActionStatus::Completed, Some(data), None),
            Err(error) if error.code == "ACTION_CANCELLED" => {
                (ActionStatus::Cancelled, None, Some(error.to_dto()))
            }
            Err(error) if error.code == "ACTION_TIMEOUT" => {
                (ActionStatus::Timeout, None, Some(error.to_dto()))
            }
            Err(error) => (ActionStatus::Failed, None, Some(error.to_dto())),
        };
        // MCP workflow capture: successful ops on MCP sessions become replay
        // steps. Best-effort — never affects the returned result.
        self.capture_mcp_op(
            &request.session_id,
            &request.operation,
            status == ActionStatus::Completed,
        );

        if let AutomationOperation::Navigate { page_id, url, .. } = &request.operation {
            match status {
                ActionStatus::Completed => {
                    self.events.publish(AutomationEvent::NavigationCompleted {
                        session_id: request.session_id.clone(),
                        page_id: page_id.clone(),
                        url: url.clone(),
                        http_status: None,
                    })
                }
                ActionStatus::Failed | ActionStatus::Timeout => {
                    self.events.publish(AutomationEvent::NavigationFailed {
                        session_id: request.session_id.clone(),
                        page_id: page_id.clone(),
                        url: url.clone(),
                        code: error
                            .as_ref()
                            .map(|e| e.code.clone())
                            .unwrap_or_else(|| "NAVIGATION_FAILED".to_string()),
                    })
                }
                _ => {}
            }
        }

        self.finish_action(
            &request.session_id,
            &action_id,
            operation_name,
            status,
            started,
            cancel,
        );
        let _ = context;

        Ok(ActionResult {
            action_id,
            status,
            duration_ms: crate::runtime::model::now_millis().saturating_sub(started),
            data,
            error,
        })
    }

    /// Cancels a running action at its next safe point.
    pub fn cancel(&self, action_id: &str) -> Result<(), KeresError> {
        let running = self.running.lock().expect("running actions lock poisoned");
        let cancel = running
            .get(action_id)
            .cloned()
            .ok_or_else(|| KeresError::action_not_found(action_id))?;
        cancel.store(true, Ordering::SeqCst);
        Ok(())
    }

    // --- pipeline -----------------------------------------------------------

    fn run_operation(
        &self,
        session_id: &str,
        operation: &AutomationOperation,
        cancel: &Arc<AtomicBool>,
    ) -> Result<serde_json::Value, KeresError> {
        let context = self.sessions.automation_context(session_id)?;
        // Permission + capability gates.
        let permission = operation.permission();
        if !context.permissions.allows(permission) {
            self.events.publish(AutomationEvent::PermissionDenied {
                session_id: session_id.to_string(),
                operation: operation_name(operation).to_string(),
                owner: "session owner".to_string(),
            });
            return Err(KeresError::automation_permission_denied(
                "session",
                permission_label(permission),
            ));
        }
        let capabilities = AutomationCapabilities::for_engine(context.engine);
        if !capabilities.supports(operation.capability()) {
            return Err(KeresError::automation_capability_unsupported(
                context.engine,
                operation.capability(),
                None,
            ));
        }

        // Wait operations poll with cancellation; they never hold the backend
        // connection for their full duration.
        if let Some(wait) = self.try_wait_operation(session_id, operation, cancel) {
            return wait;
        }

        // Page-scoped operations resolve the native page first.
        let native_page = match operation.page_id() {
            Some(page_id) => Some(self.sessions.resolve_native_page(session_id, page_id)?),
            None => None,
        };

        let data = self.sessions.with_backend(session_id, |backend| {
            self.dispatch(backend, native_page.as_deref(), operation, session_id)
        })?;

        Ok(data.unwrap_or(serde_json::Value::Null))
    }

    fn dispatch(
        &self,
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        native_page: Option<&str>,
        operation: &AutomationOperation,
        session_id: &str,
    ) -> Result<Option<serde_json::Value>, KeresError> {
        let page = native_page.ok_or_else(|| KeresError::page_not_found("no page target"))?;
        match operation {
            AutomationOperation::Navigate {
                url, wait_until, ..
            } => {
                let url = normalize_navigation_url(url);
                validate_navigation_url(&url)?;
                let wait = wait_until.unwrap_or_default();
                let result: NavigationResult = backend.navigate(page, &url, wait)?;
                Ok(Some(serde_json::to_value(result).unwrap_or_default()))
            }
            AutomationOperation::Reload { .. } => {
                backend.reload(page)?;
                Ok(None)
            }
            AutomationOperation::Back { .. } => {
                backend.go_back(page)?;
                // The URL rides back so a client knows where the history
                // navigation landed — `page.url()` must never be stale.
                Ok(Some(Self::current_page_url(backend, page)?))
            }
            AutomationOperation::Forward { .. } => {
                backend.go_forward(page)?;
                Ok(Some(Self::current_page_url(backend, page)?))
            }
            AutomationOperation::Click {
                target,
                click_count,
                ..
            } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.click(page, &handle, click_count.unwrap_or(1))?;
                Ok(None)
            }
            AutomationOperation::DoubleClick { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.double_click(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Fill { target, value, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.fill(page, &handle, value)?;
                Ok(None)
            }
            AutomationOperation::TypeText { target, text, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.type_text(page, &handle, text)?;
                Ok(None)
            }
            AutomationOperation::Press { target, key, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                // An explicit element target is focused first so the key lands
                // in the intended form: bare Enter otherwise submits whatever
                // happens to have focus (observed live: a site search box won
                // over the registration form). The body default keeps classic
                // Enter/Escape/Tab semantics untouched.
                let is_body_default = matches!(
                    target,
                    crate::automation::model::ElementTarget::Locator {
                        locator: crate::automation::model::Locator::Css { selector },
                    } if selector == "body"
                );
                if !is_body_default {
                    backend.focus(page, &handle)?;
                }
                backend.press(page, &handle, key)?;
                Ok(None)
            }
            AutomationOperation::SelectOption { target, values, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.select_option(page, &handle, values)?;
                Ok(None)
            }
            AutomationOperation::Check { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.check(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Uncheck { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.uncheck(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Hover { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.hover(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Focus { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.focus(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Blur { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.blur(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::ScrollIntoView { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.scroll_into_view(page, &handle)?;
                Ok(None)
            }
            AutomationOperation::Scroll { x, y, .. } => {
                backend.scroll(page, *x, *y)?;
                Ok(None)
            }
            AutomationOperation::KeyDown { key, .. } => {
                backend.key_down(page, key)?;
                Ok(None)
            }
            AutomationOperation::KeyUp { key, .. } => {
                backend.key_up(page, key)?;
                Ok(None)
            }
            AutomationOperation::InsertText { text, .. } => {
                backend.insert_text(page, text)?;
                Ok(None)
            }
            AutomationOperation::MouseMove { x, y, .. } => {
                backend.mouse_move(page, *x, *y)?;
                Ok(None)
            }
            AutomationOperation::MouseClick {
                x, y, click_count, ..
            } => {
                backend.mouse_click_at(page, *x, *y, *click_count)?;
                Ok(None)
            }
            AutomationOperation::MouseDown { .. } => {
                backend.mouse_down(page)?;
                Ok(None)
            }
            AutomationOperation::MouseUp { .. } => {
                backend.mouse_up(page)?;
                Ok(None)
            }
            AutomationOperation::Wheel {
                delta_x, delta_y, ..
            } => {
                backend.wheel(page, *delta_x, *delta_y)?;
                Ok(None)
            }
            AutomationOperation::Evaluate { script, .. } => {
                let value = backend.evaluate(page, script)?;
                Ok(Some(value))
            }
            AutomationOperation::EvaluateInFrame { frame, script, .. } => {
                let value = backend.evaluate_in_frame(page, frame, script)?;
                Ok(Some(value))
            }
            AutomationOperation::Snapshot { limits, .. } => {
                let limits = limits.unwrap_or_default();
                let mut snapshot: PageSnapshot = backend.snapshot(page, &limits)?;
                self.register_snapshot_refs(
                    session_id,
                    operation.page_id().unwrap(),
                    &mut snapshot,
                );
                Ok(Some(serde_json::to_value(snapshot).unwrap_or_default()))
            }
            AutomationOperation::Screenshot { options, .. } => {
                let data: ScreenshotData = backend.screenshot(page, options)?;
                Ok(Some(serde_json::to_value(data).unwrap_or_default()))
            }
            AutomationOperation::ScreenshotElement {
                target,
                format,
                quality,
                ..
            } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                let data: ScreenshotData =
                    backend.screenshot_element(page, &handle, format, *quality)?;
                Ok(Some(serde_json::to_value(data).unwrap_or_default()))
            }
            AutomationOperation::GetText { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.get_text(page, &handle)?)))
            }
            AutomationOperation::GetAttribute { target, name, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(
                    backend.get_attribute(page, &handle, name)?
                )))
            }
            AutomationOperation::GetProperty { target, name, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(backend.get_property(page, &handle, name)?))
            }
            AutomationOperation::GetHtml { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.get_html(page, &handle)?)))
            }
            AutomationOperation::CountMatches { target, .. } => {
                // Counting resolves the LOCATOR (not a single element), which
                // is what makes strict mode possible: the caller needs to
                // know whether a selector is ambiguous before acting on it.
                let count = match target {
                    ElementTarget::Locator { locator } => backend.count_matches(page, locator)?,
                    // A ref addresses exactly one element by construction.
                    ElementTarget::Ref { .. } => 1,
                    ElementTarget::Frame { .. } => {
                        return Err(KeresError::invalid_locator(
                            "counting matches inside a frame is not supported yet",
                        ))
                    }
                };
                Ok(Some(serde_json::json!(count)))
            }
            AutomationOperation::IsVisible { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.is_visible(page, &handle)?)))
            }
            AutomationOperation::IsEnabled { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.is_enabled(page, &handle)?)))
            }
            AutomationOperation::IsChecked { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.is_checked(page, &handle)?)))
            }
            AutomationOperation::IsEditable { target, .. } => {
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                Ok(Some(serde_json::json!(backend.is_editable(page, &handle)?)))
            }
            AutomationOperation::GetCookies { .. } => {
                let cookies = backend.get_cookies(page)?;
                Ok(Some(serde_json::to_value(cookies).unwrap_or_default()))
            }
            AutomationOperation::SetCookie { cookie, .. } => {
                backend.set_cookie(page, cookie)?;
                Ok(None)
            }
            AutomationOperation::DeleteCookie { name, url, .. } => {
                backend.delete_cookie(page, name, url)?;
                Ok(None)
            }
            AutomationOperation::ClearCookies { .. } => {
                backend.clear_cookies(page)?;
                Ok(None)
            }
            AutomationOperation::GetStorage { storage_type, .. } => {
                let storage: Vec<StorageEntry> = backend.get_storage(page, *storage_type)?;
                Ok(Some(serde_json::to_value(storage).unwrap_or_default()))
            }
            AutomationOperation::SetStorage {
                storage_type,
                key,
                value,
                ..
            } => {
                backend.set_storage(page, *storage_type, key, value)?;
                Ok(None)
            }
            AutomationOperation::RemoveStorage {
                storage_type, key, ..
            } => {
                backend.remove_storage(page, *storage_type, key)?;
                Ok(None)
            }
            AutomationOperation::ClearStorage { storage_type, .. } => {
                backend.clear_storage(page, *storage_type)?;
                Ok(None)
            }
            AutomationOperation::ListFrames { .. } => {
                let frames = backend.list_frames(page)?;
                Ok(Some(serde_json::to_value(frames).unwrap_or_default()))
            }
            AutomationOperation::DialogAccept { .. } => {
                backend.dialog_accept(page)?;
                Ok(None)
            }
            AutomationOperation::DialogDismiss { .. } => {
                backend.dialog_dismiss(page)?;
                Ok(None)
            }
            AutomationOperation::DialogInput { text, .. } => {
                backend.dialog_input(page, text)?;
                Ok(None)
            }
            AutomationOperation::ListDownloads => {
                let downloads = backend.list_downloads()?;
                Ok(Some(serde_json::to_value(downloads).unwrap_or_default()))
            }
            AutomationOperation::ListNetworkRequests { .. } => {
                let requests = backend.list_network_requests(page)?;
                Ok(Some(serde_json::to_value(requests).unwrap_or_default()))
            }
            AutomationOperation::InspectRequestContext { url, .. } => {
                let context = backend.inspect_request_context(page, url.as_deref())?;
                Ok(Some(
                    serde_json::to_value(context).unwrap_or(serde_json::Value::Null),
                ))
            }
            AutomationOperation::SetInputFiles { target, files, .. } => {
                validate_upload_files(files)?;
                let handle = self.resolve_target(
                    backend,
                    session_id,
                    operation.page_id().unwrap(),
                    target,
                    page,
                )?;
                backend.set_input_files(page, &handle, files)?;
                Ok(None)
            }
            AutomationOperation::AddRoute {
                pattern, action, ..
            } => {
                backend.add_route(page, pattern, action)?;
                Ok(None)
            }
            AutomationOperation::ClearRoutes { pattern, .. } => {
                backend.clear_routes(page, pattern.as_ref())?;
                Ok(None)
            }
            AutomationOperation::ExportStorageState { .. } => {
                let cookies = backend.get_all_cookies(page)?;
                let origin = page_origin(backend, page);
                let local: Vec<StorageEntry> = backend.get_storage(page, StorageType::Local)?;
                let session: Vec<StorageEntry> = backend.get_storage(page, StorageType::Session)?;
                let origins = if origin.is_empty() {
                    Vec::new()
                } else {
                    vec![StorageOriginState {
                        origin,
                        local_storage: local,
                        session_storage: session,
                    }]
                };
                let state = StorageStateModel { cookies, origins };
                Ok(Some(serde_json::to_value(state).unwrap_or_default()))
            }
            AutomationOperation::ImportStorageState { state, .. } => {
                for cookie in &state.cookies {
                    backend.set_cookie(page, cookie)?;
                }
                let page_origin = page_origin(backend, page);
                let mut origins_applied = 0usize;
                let mut origins_skipped = Vec::new();
                for entry in &state.origins {
                    // Storage applies only when the targeted page already sits
                    // on the entry's origin; Keres never navigates as an
                    // import side effect.
                    if !page_origin.is_empty() && entry.origin == page_origin {
                        for item in &entry.local_storage {
                            backend.set_storage(
                                page,
                                StorageType::Local,
                                &item.key,
                                &item.value,
                            )?;
                        }
                        for item in &entry.session_storage {
                            backend.set_storage(
                                page,
                                StorageType::Session,
                                &item.key,
                                &item.value,
                            )?;
                        }
                        origins_applied += 1;
                    } else {
                        origins_skipped.push(entry.origin.clone());
                    }
                }
                Ok(Some(serde_json::json!({
                    "cookiesSet": state.cookies.len(),
                    "originsApplied": origins_applied,
                    "originsSkipped": origins_skipped,
                })))
            }
            AutomationOperation::Batch { .. } => Err(KeresError::batch_failed(
                0,
                "a batch cannot contain a nested batch",
            )),
            // Wait operations run through `try_wait_operation` before dispatch;
            // reaching here is a programming error.
            AutomationOperation::WaitForSelector { .. }
            | AutomationOperation::WaitForUrl { .. }
            | AutomationOperation::WaitForLoadState { .. }
            | AutomationOperation::WaitForFunction { .. }
            | AutomationOperation::WaitForResponse { .. }
            | AutomationOperation::WaitForTimeout { .. } => {
                Err(KeresError::internal("wait operations run in the manager"))
            }
        }
    }

    /// Wait operations are handled at the manager level with cooperative
    /// cancellation and explicit timeouts.
    fn try_wait_operation(
        &self,
        session_id: &str,
        operation: &AutomationOperation,
        cancel: &Arc<AtomicBool>,
    ) -> Option<Result<serde_json::Value, KeresError>> {
        let interrupt = interrupt_closure(cancel);
        let timeout = match operation {
            AutomationOperation::WaitForSelector { timeout_ms, .. }
            | AutomationOperation::WaitForUrl { timeout_ms, .. }
            | AutomationOperation::WaitForLoadState { timeout_ms, .. }
            | AutomationOperation::WaitForFunction { timeout_ms, .. } => {
                timeout_ms.unwrap_or(timeouts::WAIT_MS)
            }
            AutomationOperation::WaitForResponse { timeout_ms, .. } => {
                timeout_ms.unwrap_or(timeouts::WAIT_MS)
            }
            AutomationOperation::WaitForTimeout { ms, .. } => *ms,
            _ => return None,
        };

        let run = self.sessions.with_backend(session_id, |backend| {
            match operation {
                AutomationOperation::WaitForSelector {
                    page_id,
                    locator,
                    state,
                    ..
                } => {
                    let native = self
                        .sessions
                        .resolve_native_page(session_id, page_id)
                        .map_err(|e| KeresError::element_not_found(e.message))?;
                    self.wait_for_selector(backend, &native, locator, *state, timeout, &interrupt)?;
                    Ok(serde_json::Value::Null)
                }
                AutomationOperation::WaitForUrl {
                    page_id, pattern, ..
                } => {
                    let native = self
                        .sessions
                        .resolve_native_page(session_id, page_id)
                        .map_err(|e| KeresError::navigation_failed(e.message))?;
                    // The matched URL rides back so a client that waited for a
                    // navigation knows where the page ended up (a click that
                    // submits a form navigates without the client seeing it).
                    let url = self.wait_for_url(backend, &native, pattern, timeout, &interrupt)?;
                    Ok(serde_json::json!({ "url": url }))
                }
                AutomationOperation::WaitForLoadState { page_id, state, .. } => {
                    let native = self
                        .sessions
                        .resolve_native_page(session_id, page_id)
                        .map_err(|e| KeresError::navigation_failed(e.message))?;
                    let desired = *state;
                    poll_until(
                        || self.load_state_reached(backend, &native, desired),
                        &interrupt,
                        timeout,
                        timeouts::WAIT_INTERVAL_MS,
                    )?;
                    Ok(serde_json::Value::Null)
                }
                AutomationOperation::WaitForFunction {
                    page_id, script, ..
                } => {
                    let native = self
                        .sessions
                        .resolve_native_page(session_id, page_id)
                        .map_err(|e| KeresError::script_error(e.message))?;
                    poll_until(
                        || {
                            let value = backend.evaluate(&native, script)?;
                            Ok(!value.is_null() && value != serde_json::json!(false))
                        },
                        &interrupt,
                        timeout,
                        timeouts::WAIT_INTERVAL_MS,
                    )?;
                    Ok(serde_json::Value::Null)
                }
                AutomationOperation::WaitForResponse {
                    page_id,
                    url_pattern,
                    method,
                    max_bytes,
                    include_existing,
                    ..
                } => {
                    let native = self
                        .sessions
                        .resolve_native_page(session_id, page_id)
                        .map_err(|e| KeresError::navigation_failed(e.message))?;
                    let started_after = if *include_existing {
                        0
                    } else {
                        crate::runtime::model::now_millis()
                    };
                    let pattern = crate::automation::model::UrlPattern::Contains {
                        value: url_pattern.clone(),
                    };
                    let cap = max_bytes.unwrap_or(2 * 1024 * 1024).min(10 * 1024 * 1024);
                    let mut captured: Option<serde_json::Value> = None;
                    poll_until(
                        || {
                            let requests = backend.list_network_requests(&native)?;
                            for request in requests.into_iter().rev() {
                                if request.started_at_ms < started_after
                                    || request.completed_at_ms.is_none()
                                    || request.failed
                                {
                                    continue;
                                }
                                if method.as_ref().is_some_and(|wanted| {
                                    !wanted.eq_ignore_ascii_case(&request.method)
                                }) {
                                    continue;
                                }
                                if !crate::automation::waits::url_matches(
                                    &pattern,
                                    &request.url,
                                ) {
                                    continue;
                                }
                                let Some((raw, encoded)) = backend
                                    .network_response_body(&native, &request.request_id)
                                    .ok()
                                else {
                                    continue;
                                };
                                let bytes = if encoded {
                                    use base64::Engine;
                                    base64::engine::general_purpose::STANDARD
                                        .decode(raw.as_bytes())
                                        .unwrap_or_default()
                                } else {
                                    raw.into_bytes()
                                };
                                let truncated = bytes.len() > cap;
                                let body = String::from_utf8_lossy(&bytes[..bytes.len().min(cap)])
                                    .to_string();
                                captured = Some(serde_json::to_value(
                                    crate::automation::model::NetworkCaptureData {
                                        request_id: request.request_id,
                                        url: request.url,
                                        method: request.method,
                                        status: request.status,
                                        mime: request.mime,
                                        body,
                                        truncated,
                                    },
                                )
                                .unwrap_or(serde_json::Value::Null));
                                return Ok(true);
                            }
                            Ok(false)
                        },
                        &interrupt,
                        timeout,
                        timeouts::WAIT_INTERVAL_MS,
                    )?;
                    captured.ok_or_else(|| {
                        KeresError::internal(format!(
                            "no matching network response arrived within {timeout} ms - refresh the page or replay the action that triggers it"
                        ))
                    })
                }
                AutomationOperation::WaitForTimeout { ms, .. } => {
                    sleep_cancellable(*ms, &interrupt)?;
                    Ok(serde_json::Value::Null)
                }
                _ => unreachable!("try_wait_operation only handles waits"),
            }
        });

        match run {
            Ok(value) => Some(Ok(value)),
            Err(error) => Some(Err(error)),
        }
    }

    fn wait_for_selector(
        &self,
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        native: &str,
        locator: &Locator,
        state: WaitForSelectorState,
        timeout_ms: u64,
        interrupt: &dyn Fn() -> Result<(), KeresError>,
    ) -> Result<(), KeresError> {
        poll_until(
            || match state {
                WaitForSelectorState::Attached => match backend.resolve_element(native, locator) {
                    Ok(_) => Ok(true),
                    Err(error) if error.code == "ELEMENT_NOT_FOUND" => Ok(false),
                    Err(error) => Err(error),
                },
                WaitForSelectorState::Detached => match backend.resolve_element(native, locator) {
                    Ok(_) => Ok(false),
                    Err(error) if error.code == "ELEMENT_NOT_FOUND" => Ok(true),
                    Err(error) => Err(error),
                },
                WaitForSelectorState::Visible => match backend.resolve_element(native, locator) {
                    Ok(handle) => backend.is_visible(native, &handle),
                    Err(error) if error.code == "ELEMENT_NOT_FOUND" => Ok(false),
                    Err(error) => Err(error),
                },
                WaitForSelectorState::Hidden => match backend.resolve_element(native, locator) {
                    Ok(handle) => Ok(!backend.is_visible(native, &handle)?),
                    Err(error) if error.code == "ELEMENT_NOT_FOUND" => Ok(true),
                    Err(error) => Err(error),
                },
            },
            interrupt,
            timeout_ms,
            timeouts::WAIT_INTERVAL_MS,
        )
    }

    /// The page's current URL. Reported back to clients after a navigation
    /// so their cached URL never goes stale.
    fn current_page_url(
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        page: &str,
    ) -> Result<serde_json::Value, KeresError> {
        let value = backend.evaluate(page, "location.href")?;
        Ok(serde_json::Value::String(
            value.as_str().unwrap_or_default().to_string(),
        ))
    }

    fn wait_for_url(
        &self,
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        native: &str,
        pattern: &UrlPattern,
        timeout_ms: u64,
        interrupt: &dyn Fn() -> Result<(), KeresError>,
    ) -> Result<String, KeresError> {
        let mut matched = String::new();
        poll_until(
            || {
                let state = backend.evaluate(native, "location.href")?;
                let url = state.as_str().unwrap_or_default();
                if url_matches(pattern, url) {
                    matched = url.to_string();
                    return Ok(true);
                }
                Ok(false)
            },
            interrupt,
            timeout_ms,
            timeouts::WAIT_INTERVAL_MS,
        )?;
        Ok(matched)
    }

    fn load_state_reached(
        &self,
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        native: &str,
        state: LoadState,
    ) -> Result<bool, KeresError> {
        let value = backend.evaluate(native, "document.readyState")?;
        let ready = value.as_str().unwrap_or_default();
        Ok(match state {
            LoadState::DomContentLoaded => ready != "loading",
            LoadState::Load | LoadState::NetworkIdle => ready == "complete",
        })
    }

    fn run_batch(
        &self,
        session_id: &str,
        actions: &[crate::automation::model::BatchAction],
        cancel: &Arc<AtomicBool>,
    ) -> BatchResult {
        let started = crate::runtime::model::now_millis();
        let mut results = Vec::new();
        for (index, batch_action) in actions.iter().enumerate() {
            if cancel.load(Ordering::SeqCst) {
                return BatchResult {
                    completed: index,
                    failed: true,
                    remaining: actions.len().saturating_sub(index),
                    results,
                };
            }
            let action_id =
                crate::automation::model::allocate_action_id(batch_action.action_id.clone());
            let result = self.run_operation(session_id, &batch_action.operation, cancel);
            match result {
                Ok(data) => {
                    self.capture_mcp_op(session_id, &batch_action.operation, true);
                    results.push(ActionResult::completed(action_id, started, Some(data)));
                }
                Err(error) => {
                    results.push(ActionResult {
                        action_id,
                        status: if error.code == "ACTION_CANCELLED" {
                            ActionStatus::Cancelled
                        } else {
                            ActionStatus::Failed
                        },
                        duration_ms: crate::runtime::model::now_millis().saturating_sub(started),
                        data: None,
                        error: Some(error.to_dto()),
                    });
                    return BatchResult {
                        completed: index,
                        failed: true,
                        remaining: actions.len().saturating_sub(index + 1),
                        results,
                    };
                }
            }
        }
        BatchResult {
            completed: actions.len(),
            failed: false,
            remaining: 0,
            results,
        }
    }

    // --- element targeting --------------------------------------------------

    fn resolve_target(
        &self,
        backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
        session_id: &str,
        page_id: &str,
        target: &ElementTarget,
        native_page: &str,
    ) -> Result<String, KeresError> {
        match target {
            ElementTarget::Locator { locator } => backend.resolve_element(native_page, locator),
            ElementTarget::Frame { frame, locator } => {
                backend.resolve_frame_element(native_page, frame, locator)
            }
            ElementTarget::Ref { ref_id } => {
                let refs = self.refs_for(session_id);
                let locator = refs.resolve(ref_id, page_id)?;
                backend
                    .resolve_element(native_page, &locator)
                    .map_err(|error| {
                        if error.code == "ELEMENT_NOT_FOUND" {
                            KeresError::element_stale(format!(
                                "ref {ref_id} no longer resolves on the page"
                            ))
                        } else {
                            error
                        }
                    })
            }
        }
    }

    fn register_snapshot_refs(&self, session_id: &str, page_id: &str, snapshot: &mut PageSnapshot) {
        let refs = self.refs_for(session_id);
        fn walk(refs: &ElementRefRegistry, page_id: &str, elements: &mut Vec<SnapshotElement>) {
            for element in elements {
                if let Some(selector) = element.selector.clone() {
                    element.ref_id = refs.insert(Locator::Css { selector }, page_id);
                }
                walk(refs, page_id, &mut element.children);
            }
        }
        walk(&refs, page_id, &mut snapshot.elements);
    }

    fn refs_for(&self, session_id: &str) -> Arc<ElementRefRegistry> {
        let mut refs = self.refs.lock().expect("element refs lock poisoned");
        refs.entry(session_id.to_string())
            .or_insert_with(|| Arc::new(ElementRefRegistry::new()))
            .clone()
    }

    /// Resolves a snapshot ref to its stable locator for AI-action capture:
    /// refs die with navigation, so only a live ref converts into a replay
    /// step — `None` means "skip this action, it has no stable form".
    pub(crate) fn resolve_ref_locator(
        &self,
        session_id: &str,
        page_id: &str,
        ref_id: &str,
    ) -> Option<Locator> {
        self.refs_for(session_id).resolve(ref_id, page_id).ok()
    }

    fn finish_action(
        &self,
        session_id: &str,
        action_id: &str,
        operation: &str,
        status: ActionStatus,
        started: u64,
        cancel: &Arc<AtomicBool>,
    ) {
        action_event(
            &self.events,
            session_id,
            action_id,
            operation,
            status,
            crate::runtime::model::now_millis().saturating_sub(started),
        );
        let _ = cancel;
        self.running
            .lock()
            .expect("running actions lock poisoned")
            .remove(action_id);
    }
}

// --- helpers ----------------------------------------------------------------

fn interrupt_closure(cancel: &Arc<AtomicBool>) -> impl Fn() -> Result<(), KeresError> {
    let cancel = Arc::clone(cancel);
    move || {
        if cancel.load(Ordering::SeqCst) {
            Err(KeresError::action_cancelled("the operation"))
        } else {
            Ok(())
        }
    }
}

/// Upload validation: absolute paths only (the browser reads them), bounded
/// count, no interior control characters. Keres never opens the files.
fn validate_upload_files(files: &[String]) -> Result<(), KeresError> {
    if files.is_empty() {
        return Err(KeresError::invalid_argument(
            "file upload requires at least one path",
        ));
    }
    if files.len() > 20 {
        return Err(KeresError::invalid_argument(
            "file upload accepts at most 20 files per action",
        ));
    }
    for file in files {
        if file.is_empty() || !std::path::Path::new(file).is_absolute() {
            return Err(KeresError::invalid_argument(
                "file upload paths must be absolute",
            ));
        }
        if file.chars().any(|c| c.is_control()) {
            return Err(KeresError::invalid_argument(
                "file upload paths must not contain control characters",
            ));
        }
    }
    Ok(())
}

/// Reads `location.origin` for the page (empty when evaluation is unavailable,
/// e.g. about:blank in some engines).
fn page_origin(
    backend: &mut Box<dyn crate::engines::protocol::AutomationSession>,
    page: &str,
) -> String {
    backend
        .evaluate(page, "location.origin")
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The (page, target) of a target-bearing op, for MCP capture ref
/// resolution. Returns `None` for ops without an element target.
fn op_target(op: &AutomationOperation) -> Option<(&str, &ElementTarget)> {
    match op {
        AutomationOperation::Click {
            page_id, target, ..
        }
        | AutomationOperation::DoubleClick { page_id, target }
        | AutomationOperation::Fill {
            page_id, target, ..
        }
        | AutomationOperation::TypeText {
            page_id, target, ..
        }
        | AutomationOperation::Press {
            page_id, target, ..
        }
        | AutomationOperation::SelectOption {
            page_id, target, ..
        }
        | AutomationOperation::Check { page_id, target }
        | AutomationOperation::Uncheck { page_id, target }
        | AutomationOperation::Hover { page_id, target }
        | AutomationOperation::ScrollIntoView { page_id, target }
        | AutomationOperation::SetInputFiles {
            page_id, target, ..
        } => Some((page_id.as_str(), target)),
        _ => None,
    }
}

fn operation_name(operation: &AutomationOperation) -> &'static str {
    match operation {
        AutomationOperation::Navigate { .. } => "navigate",
        AutomationOperation::Reload { .. } => "reload",
        AutomationOperation::Back { .. } => "back",
        AutomationOperation::Forward { .. } => "forward",
        AutomationOperation::Click { .. } => "click",
        AutomationOperation::DoubleClick { .. } => "double_click",
        AutomationOperation::Fill { .. } => "fill",
        AutomationOperation::TypeText { .. } => "type",
        AutomationOperation::Press { .. } => "press",
        AutomationOperation::SelectOption { .. } => "select_option",
        AutomationOperation::Check { .. } => "check",
        AutomationOperation::Uncheck { .. } => "uncheck",
        AutomationOperation::Hover { .. } => "hover",
        AutomationOperation::Focus { .. } => "focus",
        AutomationOperation::Blur { .. } => "blur",
        AutomationOperation::Scroll { .. } => "scroll",
        AutomationOperation::ScrollIntoView { .. } => "scroll_into_view",
        AutomationOperation::KeyDown { .. } => "key_down",
        AutomationOperation::KeyUp { .. } => "key_up",
        AutomationOperation::InsertText { .. } => "insert_text",
        AutomationOperation::MouseMove { .. } => "mouse_move",
        AutomationOperation::MouseClick { .. } => "mouse_click",
        AutomationOperation::MouseDown { .. } => "mouse_down",
        AutomationOperation::MouseUp { .. } => "mouse_up",
        AutomationOperation::Wheel { .. } => "wheel",
        AutomationOperation::WaitForSelector { .. } => "wait_for_selector",
        AutomationOperation::WaitForUrl { .. } => "wait_for_url",
        AutomationOperation::WaitForLoadState { .. } => "wait_for_load_state",
        AutomationOperation::WaitForFunction { .. } => "wait_for_function",
        AutomationOperation::WaitForTimeout { .. } => "wait_for_timeout",
        AutomationOperation::Evaluate { .. } => "evaluate",
        AutomationOperation::EvaluateInFrame { .. } => "evaluate_in_frame",
        AutomationOperation::Snapshot { .. } => "snapshot",
        AutomationOperation::Screenshot { .. } => "screenshot",
        AutomationOperation::ScreenshotElement { .. } => "screenshot_element",
        AutomationOperation::GetText { .. } => "get_text",
        AutomationOperation::GetAttribute { .. } => "get_attribute",
        AutomationOperation::GetProperty { .. } => "get_property",
        AutomationOperation::GetHtml { .. } => "get_html",
        AutomationOperation::IsVisible { .. } => "is_visible",
        AutomationOperation::IsEnabled { .. } => "is_enabled",
        AutomationOperation::IsChecked { .. } => "is_checked",
        AutomationOperation::IsEditable { .. } => "is_editable",
        AutomationOperation::CountMatches { .. } => "count_matches",
        AutomationOperation::GetCookies { .. } => "get_cookies",
        AutomationOperation::SetCookie { .. } => "set_cookie",
        AutomationOperation::DeleteCookie { .. } => "delete_cookie",
        AutomationOperation::ClearCookies { .. } => "clear_cookies",
        AutomationOperation::GetStorage { .. } => "get_storage",
        AutomationOperation::SetStorage { .. } => "set_storage",
        AutomationOperation::RemoveStorage { .. } => "remove_storage",
        AutomationOperation::ClearStorage { .. } => "clear_storage",
        AutomationOperation::ListFrames { .. } => "list_frames",
        AutomationOperation::DialogAccept { .. } => "dialog_accept",
        AutomationOperation::DialogDismiss { .. } => "dialog_dismiss",
        AutomationOperation::DialogInput { .. } => "dialog_input",
        AutomationOperation::ListDownloads => "list_downloads",
        AutomationOperation::ListNetworkRequests { .. } => "list_network_requests",
        AutomationOperation::InspectRequestContext { .. } => "inspect_request_context",
        AutomationOperation::WaitForResponse { .. } => "wait_for_response",
        AutomationOperation::SetInputFiles { .. } => "set_input_files",
        AutomationOperation::ExportStorageState { .. } => "export_storage_state",
        AutomationOperation::ImportStorageState { .. } => "import_storage_state",
        AutomationOperation::AddRoute { .. } => "add_route",
        AutomationOperation::ClearRoutes { .. } => "clear_routes",
        AutomationOperation::Batch { .. } => "batch",
    }
}

impl AutomationOperation {
    fn page_id(&self) -> Option<&str> {
        match self {
            AutomationOperation::Navigate { page_id, .. }
            | AutomationOperation::Reload { page_id }
            | AutomationOperation::Back { page_id }
            | AutomationOperation::Forward { page_id }
            | AutomationOperation::Click { page_id, .. }
            | AutomationOperation::DoubleClick { page_id, .. }
            | AutomationOperation::Fill { page_id, .. }
            | AutomationOperation::TypeText { page_id, .. }
            | AutomationOperation::Press { page_id, .. }
            | AutomationOperation::SelectOption { page_id, .. }
            | AutomationOperation::Check { page_id, .. }
            | AutomationOperation::Uncheck { page_id, .. }
            | AutomationOperation::Hover { page_id, .. }
            | AutomationOperation::Focus { page_id, .. }
            | AutomationOperation::Blur { page_id, .. }
            | AutomationOperation::Scroll { page_id, .. }
            | AutomationOperation::ScrollIntoView { page_id, .. }
            | AutomationOperation::KeyDown { page_id, .. }
            | AutomationOperation::KeyUp { page_id, .. }
            | AutomationOperation::InsertText { page_id, .. }
            | AutomationOperation::MouseMove { page_id, .. }
            | AutomationOperation::MouseClick { page_id, .. }
            | AutomationOperation::MouseDown { page_id }
            | AutomationOperation::MouseUp { page_id }
            | AutomationOperation::Wheel { page_id, .. }
            | AutomationOperation::WaitForSelector { page_id, .. }
            | AutomationOperation::WaitForUrl { page_id, .. }
            | AutomationOperation::WaitForLoadState { page_id, .. }
            | AutomationOperation::WaitForFunction { page_id, .. }
            | AutomationOperation::WaitForTimeout { page_id, .. }
            | AutomationOperation::Evaluate { page_id, .. }
            | AutomationOperation::EvaluateInFrame { page_id, .. }
            | AutomationOperation::Snapshot { page_id, .. }
            | AutomationOperation::Screenshot { page_id, .. }
            | AutomationOperation::ScreenshotElement { page_id, .. }
            | AutomationOperation::GetText { page_id, .. }
            | AutomationOperation::GetAttribute { page_id, .. }
            | AutomationOperation::GetProperty { page_id, .. }
            | AutomationOperation::GetHtml { page_id, .. }
            | AutomationOperation::IsVisible { page_id, .. }
            | AutomationOperation::IsEnabled { page_id, .. }
            | AutomationOperation::IsChecked { page_id, .. }
            | AutomationOperation::IsEditable { page_id, .. }
            | AutomationOperation::GetCookies { page_id }
            | AutomationOperation::SetCookie { page_id, .. }
            | AutomationOperation::DeleteCookie { page_id, .. }
            | AutomationOperation::ClearCookies { page_id }
            | AutomationOperation::GetStorage { page_id, .. }
            | AutomationOperation::SetStorage { page_id, .. }
            | AutomationOperation::RemoveStorage { page_id, .. }
            | AutomationOperation::ClearStorage { page_id, .. }
            | AutomationOperation::ListFrames { page_id }
            | AutomationOperation::DialogAccept { page_id }
            | AutomationOperation::DialogDismiss { page_id }
            | AutomationOperation::DialogInput { page_id, .. }
            | AutomationOperation::ListNetworkRequests { page_id }
            | AutomationOperation::InspectRequestContext { page_id, .. }
            | AutomationOperation::WaitForResponse { page_id, .. }
            | AutomationOperation::SetInputFiles { page_id, .. }
            | AutomationOperation::ExportStorageState { page_id }
            | AutomationOperation::ImportStorageState { page_id, .. }
            | AutomationOperation::AddRoute { page_id, .. }
            | AutomationOperation::ClearRoutes { page_id, .. } => Some(page_id),
            AutomationOperation::CountMatches { page_id, .. } => Some(page_id),
            AutomationOperation::ListDownloads | AutomationOperation::Batch { .. } => None,
        }
    }

    fn permission(&self) -> SessionPermission {
        match self {
            AutomationOperation::Navigate { .. }
            | AutomationOperation::Reload { .. }
            | AutomationOperation::Back { .. }
            | AutomationOperation::Forward { .. }
            | AutomationOperation::WaitForUrl { .. }
            | AutomationOperation::WaitForLoadState { .. }
            | AutomationOperation::WaitForTimeout { .. } => SessionPermission::AutomationNavigate,
            AutomationOperation::Click { .. }
            | AutomationOperation::DoubleClick { .. }
            | AutomationOperation::Fill { .. }
            | AutomationOperation::TypeText { .. }
            | AutomationOperation::Press { .. }
            | AutomationOperation::SelectOption { .. }
            | AutomationOperation::Check { .. }
            | AutomationOperation::Uncheck { .. }
            | AutomationOperation::Hover { .. }
            | AutomationOperation::Focus { .. }
            | AutomationOperation::Blur { .. }
            | AutomationOperation::Scroll { .. }
            | AutomationOperation::ScrollIntoView { .. }
            | AutomationOperation::KeyDown { .. }
            | AutomationOperation::KeyUp { .. }
            | AutomationOperation::InsertText { .. }
            | AutomationOperation::MouseMove { .. }
            | AutomationOperation::MouseClick { .. }
            | AutomationOperation::MouseDown { .. }
            | AutomationOperation::MouseUp { .. }
            | AutomationOperation::Wheel { .. }
            | AutomationOperation::DialogAccept { .. }
            | AutomationOperation::DialogDismiss { .. }
            | AutomationOperation::DialogInput { .. } => SessionPermission::AutomationInput,
            AutomationOperation::Screenshot { .. }
            | AutomationOperation::ScreenshotElement { .. } => {
                SessionPermission::AutomationScreenshot
            }
            AutomationOperation::Snapshot { .. }
            | AutomationOperation::GetText { .. }
            | AutomationOperation::GetAttribute { .. }
            | AutomationOperation::GetProperty { .. }
            | AutomationOperation::GetHtml { .. }
            | AutomationOperation::IsVisible { .. }
            | AutomationOperation::IsEnabled { .. }
            | AutomationOperation::IsChecked { .. }
            | AutomationOperation::IsEditable { .. }
            | AutomationOperation::CountMatches { .. }
            | AutomationOperation::WaitForSelector { .. }
            | AutomationOperation::WaitForFunction { .. }
            | AutomationOperation::ListFrames { .. } => SessionPermission::AutomationSnapshot,
            AutomationOperation::Evaluate { .. } | AutomationOperation::EvaluateInFrame { .. } => {
                SessionPermission::AutomationEvaluate
            }
            AutomationOperation::GetCookies { .. }
            | AutomationOperation::SetCookie { .. }
            | AutomationOperation::DeleteCookie { .. }
            | AutomationOperation::ClearCookies { .. } => SessionPermission::AutomationCookies,
            AutomationOperation::GetStorage { .. }
            | AutomationOperation::SetStorage { .. }
            | AutomationOperation::RemoveStorage { .. }
            | AutomationOperation::ClearStorage { .. } => SessionPermission::AutomationStorage,
            AutomationOperation::ListDownloads => SessionPermission::AutomationDownloads,
            AutomationOperation::ListNetworkRequests { .. } => {
                SessionPermission::AutomationNetworkObserve
            }
            AutomationOperation::InspectRequestContext { .. } => {
                SessionPermission::AutomationCookies
            }
            AutomationOperation::WaitForResponse { .. } => SessionPermission::AutomationNetworkBody,
            AutomationOperation::SetInputFiles { .. } => SessionPermission::AutomationFileUpload,
            AutomationOperation::AddRoute { .. } | AutomationOperation::ClearRoutes { .. } => {
                SessionPermission::AutomationNetworkIntercept
            }
            // Storage state reads/writes cookies and web storage; the cookie
            // permission is the dominant sensitivity and gates both.
            AutomationOperation::ExportStorageState { .. }
            | AutomationOperation::ImportStorageState { .. } => {
                SessionPermission::AutomationCookies
            }
            AutomationOperation::Batch { .. } => SessionPermission::AutomationNavigate,
        }
    }

    fn capability(&self) -> &'static str {
        use crate::automation::capabilities as caps;
        match self {
            AutomationOperation::Navigate { .. }
            | AutomationOperation::Reload { .. }
            | AutomationOperation::Back { .. }
            | AutomationOperation::Forward { .. } => caps::AUT_CAP_NAVIGATION,
            AutomationOperation::Click { .. }
            | AutomationOperation::DoubleClick { .. }
            | AutomationOperation::Fill { .. }
            | AutomationOperation::TypeText { .. }
            | AutomationOperation::Press { .. }
            | AutomationOperation::SelectOption { .. }
            | AutomationOperation::Check { .. }
            | AutomationOperation::Uncheck { .. }
            | AutomationOperation::Hover { .. }
            | AutomationOperation::Focus { .. }
            | AutomationOperation::Blur { .. }
            | AutomationOperation::Scroll { .. }
            | AutomationOperation::ScrollIntoView { .. } => caps::AUT_CAP_INPUT,
            AutomationOperation::KeyDown { .. }
            | AutomationOperation::KeyUp { .. }
            | AutomationOperation::InsertText { .. } => caps::AUT_CAP_KEYBOARD,
            AutomationOperation::MouseMove { .. }
            | AutomationOperation::MouseClick { .. }
            | AutomationOperation::MouseDown { .. }
            | AutomationOperation::MouseUp { .. }
            | AutomationOperation::Wheel { .. } => caps::AUT_CAP_MOUSE,
            AutomationOperation::WaitForSelector { .. }
            | AutomationOperation::WaitForUrl { .. }
            | AutomationOperation::WaitForLoadState { .. }
            | AutomationOperation::WaitForFunction { .. }
            | AutomationOperation::WaitForTimeout { .. } => caps::AUT_CAP_WAITS,
            AutomationOperation::Evaluate { .. } | AutomationOperation::EvaluateInFrame { .. } => {
                caps::AUT_CAP_EVALUATION
            }
            AutomationOperation::Snapshot { .. } => caps::AUT_CAP_SNAPSHOTS,
            AutomationOperation::Screenshot { .. }
            | AutomationOperation::ScreenshotElement { .. } => caps::AUT_CAP_SCREENSHOTS,
            AutomationOperation::GetText { .. }
            | AutomationOperation::GetAttribute { .. }
            | AutomationOperation::GetProperty { .. }
            | AutomationOperation::GetHtml { .. }
            | AutomationOperation::IsVisible { .. }
            | AutomationOperation::IsEnabled { .. }
            | AutomationOperation::IsChecked { .. }
            | AutomationOperation::IsEditable { .. }
            | AutomationOperation::CountMatches { .. }
            | AutomationOperation::ListFrames { .. } => caps::AUT_CAP_SNAPSHOTS,
            AutomationOperation::GetCookies { .. }
            | AutomationOperation::SetCookie { .. }
            | AutomationOperation::DeleteCookie { .. }
            | AutomationOperation::ClearCookies { .. } => caps::AUT_CAP_COOKIES,
            AutomationOperation::GetStorage { .. }
            | AutomationOperation::SetStorage { .. }
            | AutomationOperation::RemoveStorage { .. }
            | AutomationOperation::ClearStorage { .. } => caps::AUT_CAP_STORAGE,
            AutomationOperation::DialogAccept { .. }
            | AutomationOperation::DialogDismiss { .. }
            | AutomationOperation::DialogInput { .. } => caps::AUT_CAP_DIALOGS,
            AutomationOperation::ListDownloads => caps::AUT_CAP_DOWNLOADS,
            AutomationOperation::ListNetworkRequests { .. } => caps::AUT_CAP_NETWORK_OBSERVE,
            AutomationOperation::InspectRequestContext { .. } => caps::AUT_CAP_NETWORK_OBSERVE,
            AutomationOperation::WaitForResponse { .. } => caps::AUT_CAP_NETWORK_BODY,
            AutomationOperation::SetInputFiles { .. } => caps::AUT_CAP_FILE_UPLOAD,
            AutomationOperation::AddRoute { .. } | AutomationOperation::ClearRoutes { .. } => {
                caps::AUT_CAP_NETWORK_INTERCEPT
            }
            AutomationOperation::ExportStorageState { .. } => caps::AUT_CAP_COOKIES,
            AutomationOperation::ImportStorageState { .. } => caps::AUT_CAP_STORAGE,
            AutomationOperation::Batch { .. } => AUT_CAP_BATCH,
        }
    }
}

fn permission_label(permission: SessionPermission) -> &'static str {
    match permission {
        SessionPermission::AutomationNavigate => "navigate the browser",
        SessionPermission::AutomationInput => "send browser input",
        SessionPermission::AutomationScreenshot => "take screenshots",
        SessionPermission::AutomationSnapshot => "capture page snapshots",
        SessionPermission::AutomationEvaluate => "evaluate scripts",
        SessionPermission::AutomationCookies => "access cookies",
        SessionPermission::AutomationStorage => "access storage",
        SessionPermission::AutomationDownloads => "access downloads",
        SessionPermission::AutomationNetworkObserve => "observe network activity",
        SessionPermission::AutomationNetworkBody => "read network response bodies",
        SessionPermission::AutomationFileUpload => "upload files into pages",
        SessionPermission::AutomationNetworkIntercept => "intercept network requests",
        _ => "perform this operation",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::{
        AutomationOperation, AutomationRequest, BatchAction, Locator, NavigationWaitUntil,
        SnapshotLimits,
    };
    use crate::engines::protocol::session::NativePage;
    use crate::engines::protocol::BrowserSession;
    use crate::runtime::events::EventBus;
    use crate::runtime::health::HealthMonitor;
    use crate::runtime::manager::RuntimeManager;
    use crate::runtime::model::{RuntimeConfig, RuntimeEndpoint};
    use crate::runtime::process::ManagedProcess;
    use crate::runtime::provider::{ProviderRegistry, RuntimeProvider, SpawnedRuntime};
    use crate::runtime::registry::RuntimeRegistry;
    use crate::runtime::state::RuntimeState;
    use crate::session::manager::SessionManager;
    use crate::session::model::SessionOwner;
    use serde_json::Value;
    use std::time::Duration;

    struct TestProvider;

    impl RuntimeProvider for TestProvider {
        fn id(&self) -> &str {
            "test"
        }
        fn family(&self) -> crate::runtime::model::Engine {
            crate::runtime::model::Engine::Chromium
        }
        fn version(&self) -> String {
            "0.0.0-test".to_string()
        }
        fn capabilities(&self) -> crate::runtime::model::RuntimeCapabilities {
            crate::runtime::model::RuntimeCapabilities {
                protocol: "cdp".to_string(),
                ..Default::default()
            }
        }
        fn spawn(&self, _config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
            #[cfg(windows)]
            let mut command = {
                let mut c = std::process::Command::new("cmd");
                c.args(["/C", "ping -n 2147483647 127.0.0.1 > nul"]);
                c
            };
            #[cfg(unix)]
            let mut command = {
                let mut c = std::process::Command::new("sh");
                c.args(["-c", "sleep 2147483647"]);
                c
            };
            let process = ManagedProcess::spawn("test-runtime", &mut command)?;
            Ok(SpawnedRuntime {
                process,
                endpoint: Some(RuntimeEndpoint {
                    protocol: "cdp".to_string(),
                    host: "127.0.0.1".to_string(),
                    port: 1,
                    address: "http://127.0.0.1:1".to_string(),
                }),
            })
        }
    }

    /// A controllable in-memory backend exercising the manager pipeline.
    struct FakeBackend {
        element_present: std::sync::atomic::AtomicBool,
        page_url: std::sync::atomic::AtomicU64,
        network: std::sync::Mutex<Vec<crate::automation::model::NetworkRequestSummary>>,
        network_body: std::sync::Mutex<String>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                element_present: std::sync::atomic::AtomicBool::new(true),
                page_url: std::sync::atomic::AtomicU64::new(0),
                network: std::sync::Mutex::new(vec![
                    crate::automation::model::NetworkRequestSummary {
                        request_id: "req_1".to_string(),
                        url: "https://example.com/api/test".to_string(),
                        method: "GET".to_string(),
                        resource_type: Some("XHR".to_string()),
                        mime: Some("application/json".to_string()),
                        status: Some(200),
                        started_at_ms: u64::MAX,
                        completed_at_ms: Some(u64::MAX),
                        failed: false,
                        request_headers: Default::default(),
                    },
                ]),
                network_body: std::sync::Mutex::new("{\"ok\":true}".to_string()),
            }
        }
        fn url(&self) -> &'static str {
            match self.page_url.load(std::sync::atomic::Ordering::Relaxed) {
                0 => "https://example.com",
                _ => "https://example.com/pricing",
            }
        }
    }

    impl BrowserSession for FakeBackend {
        fn protocol(&self) -> &'static str {
            "test"
        }
        fn list_pages(&self) -> Result<Vec<NativePage>, KeresError> {
            Ok(vec![NativePage {
                native_id: "native_1".to_string(),
                url: self.url().to_string(),
                title: "Example".to_string(),
            }])
        }
        fn create_page(&self) -> Result<NativePage, KeresError> {
            Ok(NativePage {
                native_id: "native_2".to_string(),
                url: "about:blank".to_string(),
                title: String::new(),
            })
        }
        fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
            let _ = native_id;
            Ok(())
        }
        fn activate_page(&self, _native_id: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<serde_json::Value> {
            let (_, rx) = tokio::sync::broadcast::channel(16);
            rx
        }
        fn close(&self) {}
    }

    impl crate::engines::protocol::AutomationBackend for FakeBackend {
        fn engine(&self) -> crate::runtime::model::Engine {
            crate::runtime::model::Engine::Chromium
        }
        fn navigate(
            &self,
            _native_page_id: &str,
            url: &str,
            _wait: NavigationWaitUntil,
        ) -> Result<NavigationResult, KeresError> {
            if url.contains("pricing") {
                self.page_url.store(1, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(NavigationResult {
                page_id: "native_1".to_string(),
                url: url.to_string(),
                status: crate::automation::model::NavigationStatus::Completed,
                title: None,
                http_status: Some(200),
                duration_ms: 1,
            })
        }
        fn resolve_element(
            &self,
            _native_page_id: &str,
            _locator: &Locator,
        ) -> Result<crate::engines::protocol::automation::NativeElementHandle, KeresError> {
            if self
                .element_present
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                Ok("handle_1".to_string())
            } else {
                Err(KeresError::element_not_found("test element absent"))
            }
        }
        fn click(
            &self,
            _native_page_id: &str,
            _handle: &str,
            _count: u32,
        ) -> Result<(), KeresError> {
            Ok(())
        }
        fn fill(
            &self,
            _native_page_id: &str,
            _handle: &str,
            _value: &str,
        ) -> Result<(), KeresError> {
            Ok(())
        }
        fn evaluate_in_frame(
            &self,
            _native_page_id: &str,
            frame: &crate::automation::model::Locator,
            script: &str,
        ) -> Result<Value, KeresError> {
            Ok(Value::String(format!("frame:{frame:?}:{script}")))
        }
        fn evaluate(&self, _native_page_id: &str, script: &str) -> Result<Value, KeresError> {
            if script.contains("location.href") {
                return Ok(Value::String(self.url().to_string()));
            }
            if script.contains("readyState") {
                return Ok(Value::String("complete".to_string()));
            }
            Ok(Value::Bool(true))
        }
        fn snapshot(
            &self,
            native_page_id: &str,
            _limits: &SnapshotLimits,
        ) -> Result<PageSnapshot, KeresError> {
            Ok(PageSnapshot {
                page_id: native_page_id.to_string(),
                url: self.url().to_string(),
                title: "Example".to_string(),
                elements: vec![SnapshotElement {
                    ref_id: String::new(),
                    tag: "button".to_string(),
                    role: Some("button".to_string()),
                    name: Some("Submit".to_string()),
                    text: Some("Submit".to_string()),
                    value: None,
                    states: Default::default(),
                    attributes: Default::default(),
                    selector: Some("body > button:nth-of-type(1)".to_string()),
                    children: vec![],
                }],
                truncated: false,
            })
        }
        fn is_visible(&self, _native_page_id: &str, _handle: &str) -> Result<bool, KeresError> {
            Ok(true)
        }
        fn screenshot(
            &self,
            _native_page_id: &str,
            _options: &crate::automation::model::ScreenshotOptions,
        ) -> Result<crate::automation::model::ScreenshotData, KeresError> {
            Ok(crate::automation::model::ScreenshotData {
                format: crate::automation::model::ScreenshotFormat::Png,
                mime: "image/png".to_string(),
                base64: "aGVsbG8=".to_string(),
                width: 100,
                height: 100,
            })
        }
        fn list_network_requests(
            &self,
            _native_page_id: &str,
        ) -> Result<Vec<crate::automation::model::NetworkRequestSummary>, KeresError> {
            Ok(self.network.lock().unwrap().clone())
        }
        fn network_response_body(
            &self,
            _native_page_id: &str,
            request_id: &str,
        ) -> Result<(String, bool), KeresError> {
            if request_id != "req_1" {
                return Err(KeresError::internal("no such request"));
            }
            Ok((self.network_body.lock().unwrap().clone(), false))
        }
        fn get_cookies(
            &self,
            _native_page_id: &str,
        ) -> Result<Vec<crate::automation::model::CookieModel>, KeresError> {
            Ok(vec![])
        }
    }

    fn test_runtime_manager() -> Arc<RuntimeManager> {
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(TestProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            crate::runtime::model::ResourceLimits::default(),
        )
    }

    struct Harness {
        manager: Arc<AutomationManager>,
        sessions: Arc<SessionManager>,
        runtime: Arc<RuntimeManager>,
        session_id: String,
        page_id: String,
    }

    fn harness_with(owner: SessionOwner) -> Harness {
        let runtime = test_runtime_manager();
        let sessions = SessionManager::with_factory(
            Arc::clone(&runtime),
            Arc::new(crate::session::events::SessionEventBus::new()),
            std::sync::Arc::new(|_engine, _endpoint| {
                Ok(Box::new(FakeBackend::new())
                    as Box<dyn crate::engines::protocol::AutomationSession>)
            }),
        );
        let manager =
            AutomationManager::new(Arc::clone(&sessions), Arc::new(AutomationEventBus::new()));
        let created = runtime
            .create_runtime(
                crate::runtime::model::Engine::Chromium,
                None,
                None,
                None,
                false,
                None,
                None,
            )
            .unwrap();
        let started = runtime.start_runtime(&created.runtime_id).unwrap();
        assert_eq!(started.state, RuntimeState::Running);
        let session = sessions.create_session(&created.runtime_id, owner).unwrap();
        // Sync the page the browser already owns into the session model
        // (list_pages requires only PageList, allowed for every owner).
        let pages = sessions.list_pages(&session.session_id).unwrap();
        let page = pages.first().expect("fake backend exposes a page");
        let page_id = page.page_id.clone();
        Harness {
            manager,
            sessions,
            runtime,
            session_id: session.session_id,
            page_id,
        }
    }

    fn harness() -> Harness {
        harness_with(SessionOwner::User { id: None })
    }

    /// Suspension floor (ADR-041 D2g): every driver — desktop commands,
    /// CLI, MCP tools, playback, replay, tasks — funnels browser control
    /// through `execute_with_cancel`. One check here stops all of them
    /// even if a live browser somehow exists.
    #[test]
    fn wait_for_response_captures_a_matching_body() {
        let harness = harness();
        let result = harness
            .execute(AutomationOperation::WaitForResponse {
                page_id: harness.page_id.clone(),
                url_pattern: "/api/".to_string(),
                method: Some("GET".to_string()),
                timeout_ms: Some(2_000),
                max_bytes: Some(1_024),
                include_existing: false,
            })
            .expect("capture");
        assert_eq!(result.status, ActionStatus::Completed);
        let data = result.data.unwrap();
        assert_eq!(data["body"], "{\"ok\":true}");
        assert_eq!(data["url"], "https://example.com/api/test");
        harness.shutdown();
    }

    #[test]
    fn suspended_machine_drives_nothing() {
        use crate::auth::manager::AuthManager;
        let harness = harness();
        let (_dir, auth) = AuthManager::suspended_harness_for_tests();
        harness.manager.set_auth_gate(Arc::new(auth));
        let error = harness
            .manager
            .execute(AutomationRequest {
                session_id: "sess_nope".into(),
                action_id: None,
                operation: AutomationOperation::Navigate {
                    page_id: "p_nope".into(),
                    url: "https://example.com".into(),
                    wait_until: None,
                },
            })
            .unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
        harness.shutdown();
    }

    impl Harness {
        fn execute(&self, operation: AutomationOperation) -> Result<ActionResult, KeresError> {
            self.manager.execute(AutomationRequest {
                session_id: self.session_id.clone(),
                action_id: None,
                operation,
            })
        }
        fn shutdown(&self) {
            self.sessions.shutdown_all();
            self.runtime.shutdown_all();
        }
    }

    #[test]
    fn navigate_completes_with_structured_result() {
        let h = harness();
        let result = h
            .execute(AutomationOperation::Navigate {
                page_id: h.page_id.clone(),
                url: "https://example.com/pricing".to_string(),
                wait_until: None,
            })
            .unwrap();
        assert_eq!(result.status, ActionStatus::Completed);
        assert!(result.action_id.starts_with("action_"));
        let data = result.data.unwrap();
        assert_eq!(data["status"], "COMPLETED");
        h.shutdown();
    }

    #[test]
    fn invalid_urls_are_rejected() {
        let h = harness();
        let action = h
            .execute(AutomationOperation::Navigate {
                page_id: h.page_id.clone(),
                url: "javascript:alert(1)".to_string(),
                wait_until: None,
            })
            .unwrap();
        assert_eq!(action.status, ActionStatus::Failed);
        assert_eq!(action.error.as_ref().unwrap().code, "INVALID_URL");
        h.shutdown();
    }

    #[test]
    fn evaluate_in_frame_is_routed_to_the_frame_context() {
        let h = harness();
        let result = h
            .execute(AutomationOperation::EvaluateInFrame {
                page_id: h.page_id.clone(),
                frame: crate::automation::model::Locator::Css {
                    selector: "#frame".to_string(),
                },
                script: "document.title".to_string(),
            })
            .unwrap();
        assert_eq!(result.status, ActionStatus::Completed);
        let data = result.data.unwrap();
        assert!(data.as_str().unwrap().contains("frame:Css"));
        assert!(data.as_str().unwrap().contains("document.title"));
        h.shutdown();
    }

    #[test]
    fn evaluate_returns_serialized_data() {
        let h = harness();
        let result = h
            .execute(AutomationOperation::Evaluate {
                page_id: h.page_id.clone(),
                script: "location.href".to_string(),
            })
            .unwrap();
        assert_eq!(result.status, ActionStatus::Completed);
        assert_eq!(result.data.unwrap(), "https://example.com");
        h.shutdown();
    }

    #[test]
    fn agents_are_denied_navigation() {
        let h = harness_with(SessionOwner::Agent {
            id: "agent_1".to_string(),
        });
        let action = h
            .execute(AutomationOperation::Navigate {
                page_id: h.page_id.clone(),
                url: "https://example.com".to_string(),
                wait_until: None,
            })
            .unwrap();
        assert_eq!(action.status, ActionStatus::Failed);
        assert_eq!(
            action.error.as_ref().unwrap().code,
            "AUTOMATION_PERMISSION_DENIED"
        );
        h.shutdown();
    }

    #[test]
    fn agents_may_snapshot() {
        let h = harness_with(SessionOwner::Agent {
            id: "agent_1".to_string(),
        });
        let result = h
            .execute(AutomationOperation::Snapshot {
                page_id: h.page_id.clone(),
                limits: None,
            })
            .unwrap();
        assert_eq!(result.status, ActionStatus::Completed);
        h.shutdown();
    }

    #[test]
    fn unsupported_capabilities_fail_explicitly() {
        let h = harness();
        let action = h.execute(AutomationOperation::ListDownloads).unwrap();
        assert_eq!(action.status, ActionStatus::Failed);
        assert_eq!(
            action.error.as_ref().unwrap().code,
            "CAPABILITY_UNSUPPORTED"
        );
        h.shutdown();
    }

    #[test]
    fn snapshot_refs_enable_click_then_stale_after_navigation() {
        let h = harness();
        let snapshot_result = h
            .execute(AutomationOperation::Snapshot {
                page_id: h.page_id.clone(),
                limits: None,
            })
            .unwrap();
        let elements = snapshot_result.data.unwrap();
        let ref_id = elements["elements"][0]["refId"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(ref_id.starts_with("el_"));

        let click_result = h
            .execute(AutomationOperation::Click {
                page_id: h.page_id.clone(),
                target: ElementTarget::Ref {
                    ref_id: ref_id.clone(),
                },
                click_count: None,
            })
            .unwrap();
        assert_eq!(click_result.status, ActionStatus::Completed);

        // Navigation invalidates refs.
        h.execute(AutomationOperation::Navigate {
            page_id: h.page_id.clone(),
            url: "https://example.com/pricing".to_string(),
            wait_until: None,
        })
        .unwrap();
        let stale = h
            .execute(AutomationOperation::Click {
                page_id: h.page_id.clone(),
                target: ElementTarget::Ref { ref_id },
                click_count: None,
            })
            .unwrap();
        assert_eq!(stale.status, ActionStatus::Failed);
        assert_eq!(stale.error.as_ref().unwrap().code, "ELEMENT_STALE");
        h.shutdown();
    }

    #[test]
    fn locator_click_works() {
        let h = harness();
        let result = h
            .execute(AutomationOperation::Click {
                page_id: h.page_id.clone(),
                target: ElementTarget::Locator {
                    locator: Locator::Css {
                        selector: "#submit".to_string(),
                    },
                },
                click_count: Some(1),
            })
            .unwrap();
        assert_eq!(result.status, ActionStatus::Completed);
        h.shutdown();
    }

    #[test]
    fn wait_for_url_times_out_honestly() {
        let h = harness();
        // The fake stays on example.com; waiting for a never-matching pattern
        // must time out rather than hang forever.
        let action = h
            .execute(AutomationOperation::WaitForUrl {
                page_id: h.page_id.clone(),
                pattern: UrlPattern::Contains {
                    value: "never-appears".to_string(),
                },
                timeout_ms: Some(50),
            })
            .unwrap();
        assert_eq!(action.status, ActionStatus::Timeout);
        assert_eq!(action.error.as_ref().unwrap().code, "ACTION_TIMEOUT");
        h.shutdown();
    }

    #[test]
    fn wait_for_load_state_succeeds() {
        let h = harness();
        let result = h.execute(AutomationOperation::WaitForLoadState {
            page_id: h.page_id.clone(),
            state: LoadState::Load,
            timeout_ms: Some(500),
        });
        assert_eq!(result.unwrap().status, ActionStatus::Completed);
        h.shutdown();
    }

    #[test]
    fn batch_stops_at_first_failure() {
        let h = harness();
        let result = h.execute(AutomationOperation::Batch {
            actions: vec![
                BatchAction {
                    action_id: Some("b_1".to_string()),
                    operation: Box::new(AutomationOperation::Navigate {
                        page_id: h.page_id.clone(),
                        url: "https://example.com".to_string(),
                        wait_until: None,
                    }),
                },
                BatchAction {
                    action_id: Some("b_2".to_string()),
                    operation: Box::new(AutomationOperation::Navigate {
                        page_id: h.page_id.clone(),
                        url: "javascript:bad()".to_string(),
                        wait_until: None,
                    }),
                },
                BatchAction {
                    action_id: Some("b_3".to_string()),
                    operation: Box::new(AutomationOperation::Reload {
                        page_id: h.page_id.clone(),
                    }),
                },
            ],
        });
        let action = result.unwrap();
        let batch: BatchResult = serde_json::from_value(action.data.unwrap()).unwrap();
        assert!(batch.failed);
        assert_eq!(batch.completed, 1);
        assert_eq!(batch.remaining, 1);
        assert_eq!(batch.results.len(), 2);
        assert_eq!(batch.results[0].action_id, "b_1");
        assert_eq!(batch.results[1].error.as_ref().unwrap().code, "INVALID_URL");
        h.shutdown();
    }

    #[test]
    fn cancel_interrupts_a_running_wait() {
        let h = harness();
        let manager = Arc::clone(&h.manager);
        let session_id = h.session_id.clone();
        let page_id = h.page_id.clone();
        let handle = std::thread::spawn(move || {
            manager.execute(AutomationRequest {
                session_id,
                action_id: Some("action_cancel_test".to_string()),
                operation: AutomationOperation::WaitForTimeout {
                    page_id,
                    ms: 30_000,
                },
            })
        });
        std::thread::sleep(Duration::from_millis(150));
        h.manager.cancel("action_cancel_test").unwrap();
        let result = handle.join().unwrap().unwrap();
        assert_eq!(result.status, ActionStatus::Cancelled);
        h.shutdown();
    }

    #[test]
    fn unknown_action_cancel_is_structured() {
        let h = harness();
        let error = h.manager.cancel("action_missing").unwrap_err();
        assert_eq!(error.code, "ACTION_NOT_FOUND");
        h.shutdown();
    }

    #[test]
    fn operation_permissions_are_mapped() {
        assert_eq!(
            AutomationOperation::Navigate {
                page_id: "p".into(),
                url: "https://x".into(),
                wait_until: None,
            }
            .permission(),
            SessionPermission::AutomationNavigate
        );
        assert_eq!(
            AutomationOperation::Evaluate {
                page_id: "p".into(),
                script: "1".into(),
            }
            .permission(),
            SessionPermission::AutomationEvaluate
        );
        assert_eq!(
            AutomationOperation::GetCookies {
                page_id: "p".into()
            }
            .permission(),
            SessionPermission::AutomationCookies
        );
    }

    #[test]
    fn operation_capabilities_are_mapped() {
        assert_eq!(
            AutomationOperation::Snapshot {
                page_id: "p".into(),
                limits: None,
            }
            .capability(),
            crate::automation::capabilities::AUT_CAP_SNAPSHOTS
        );
        assert_eq!(
            AutomationOperation::ListNetworkRequests {
                page_id: "p".into()
            }
            .capability(),
            crate::automation::capabilities::AUT_CAP_NETWORK_OBSERVE
        );
    }

    #[test]
    fn operation_names_are_stable() {
        assert_eq!(
            operation_name(&AutomationOperation::Navigate {
                page_id: "p".into(),
                url: "https://x".into(),
                wait_until: None,
            }),
            "navigate"
        );
        assert_eq!(
            operation_name(&AutomationOperation::Fill {
                page_id: "p".into(),
                target: ElementTarget::Locator {
                    locator: Locator::Css {
                        selector: "#x".into()
                    }
                },
                value: "v".into(),
            }),
            "fill"
        );
    }

    #[test]
    fn request_round_trips() {
        let request = AutomationRequest {
            session_id: "s_1".into(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: "p_1".into(),
                url: "https://example.com".into(),
                wait_until: None,
            },
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["sessionId"], "s_1");
        assert_eq!(json["operation"]["type"], "navigate");
        let batch_action: BatchAction = BatchAction {
            action_id: Some("b".into()),
            operation: Box::new(AutomationOperation::Reload {
                page_id: "p_1".into(),
            }),
        };
        assert_eq!(batch_action.action_id.as_deref(), Some("b"));
    }
}
