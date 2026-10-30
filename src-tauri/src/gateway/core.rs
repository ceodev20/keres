//! Gateway core (Stage 12).
//!
//! Transport-independent request handling over the same [`ToolBackend`] seam
//! the MCP layer uses. Responsibilities: connection registry, method dispatch,
//! tier enforcement (defense in depth — the Automation Manager's own
//! permission pipeline remains authoritative underneath), cooperative
//! cancellation, and the disconnect policy («cancel in-flight work, keep
//! sessions», stage11.md §48).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::automation::model::{allocate_action_id, AutomationOperation};
use crate::config::McpAccessPreset;
use crate::errors::KeresError;
use crate::gateway::protocol::{
    CancelParams, ClientFrame, ClosePageParams, ConnectParams, ExecuteParams, GatewayError,
    PageCreateParams, ProfileDeleteParams, ProfileParams, ProfileUpdateParams, ServerFrame,
    SessionParams,
};
use crate::gateway::{GATEWAY_PROTOCOL_VERSION, GATEWAY_SERVER_NAME, MAX_CONCURRENT_OPERATIONS};
use crate::human::mcp_replay::WorkflowReplayRequest;
use crate::mcp::backend::ToolBackend;
use crate::mcp::preset::{self, ToolTier};
use crate::profile::model::CreateProfileRequest;
use crate::session::model::{PageModel, SessionDescriptor, SessionOwner};

/// One connected client. `sessions` lists the session ids the connection may
/// operate — established through `connect` only, never implicitly.
#[derive(Default)]
struct Connection {
    sessions: HashSet<String>,
}

pub struct GatewayCore {
    backend: Arc<dyn ToolBackend>,
    preset: RwLock<McpAccessPreset>,
    connections: Mutex<HashMap<String, Connection>>,
    /// In-flight `(connection_id, request_id) -> action_id` so disconnects and
    /// cancel frames reach the cooperative cancellation flag.
    request_actions: Mutex<HashMap<(String, String), String>>,
    inflight: AtomicUsize,
}

impl GatewayCore {
    pub fn new(backend: Arc<dyn ToolBackend>) -> Self {
        Self {
            backend,
            preset: RwLock::new(McpAccessPreset::BrowseAndInteract),
            connections: Mutex::new(HashMap::new()),
            request_actions: Mutex::new(HashMap::new()),
            inflight: AtomicUsize::new(0),
        }
    }

    /// The user-chosen automation access preset applied to every connection.
    pub fn preset(&self) -> McpAccessPreset {
        *self.preset.read().expect("preset lock poisoned")
    }

    /// The runtime seam every client surface drives.
    ///
    /// The Playwright protocol server uses the SAME seam as the gateway and
    /// MCP, so permissions, capability honesty, and audit apply unchanged.
    pub fn backend(&self) -> Arc<dyn ToolBackend> {
        Arc::clone(&self.backend)
    }

    pub fn set_preset(&self, preset: McpAccessPreset) {
        *self.preset.write().expect("preset lock poisoned") = preset;
    }

    pub fn connection_count(&self) -> usize {
        self.connections
            .lock()
            .expect("connections lock poisoned")
            .len()
    }

    /// Registers an authenticated connection and returns its id.
    pub fn register_connection(&self) -> String {
        let id = next_connection_id();
        self.connections
            .lock()
            .expect("connections lock poisoned")
            .insert(id.clone(), Connection::default());
        log::info!("gateway.connection.opened (connection={id})");
        id
    }

    /// Connections allowed to receive events for `session_id`; the transport's
    /// event fan-out pump filters with this before writing outbound frames.
    pub fn connections_for_session(&self, session_id: &str) -> Vec<String> {
        let connections = self.connections.lock().expect("connections lock poisoned");
        connections
            .iter()
            .filter(|(_, connection)| connection.sessions.contains(session_id))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Drops a connection. Outstanding in-flight operations are cooperatively
    /// cancelled; owned sessions stay alive (Keres owns lifecycle).
    pub fn remove_connection(&self, connection_id: &str) {
        let cancelled: Vec<String> = {
            let mut actions = self.request_actions.lock().expect("actions lock poisoned");
            let keys: Vec<(String, String)> = actions
                .keys()
                .filter(|(connection, _)| connection == connection_id)
                .cloned()
                .collect();
            keys.iter().filter_map(|key| actions.remove(key)).collect()
        };
        for action_id in &cancelled {
            log::info!("gateway.action.cancel_on_disconnect (action={action_id})");
            let _ = self.backend.cancel_action(action_id);
        }
        self.connections
            .lock()
            .expect("connections lock poisoned")
            .remove(connection_id);
        log::info!("gateway.connection.closed (connection={connection_id})");
    }

    /// Entry point for one client frame. Always answers with a correlated
    /// response frame (parse failures use the empty correlation id).
    /// Blocking: transports invoke it off their reactor thread.
    pub fn handle_frame(&self, connection_id: &str, bytes: &[u8]) -> ServerFrame {
        if bytes.len() > crate::gateway::MAX_MESSAGE_BYTES {
            return ServerFrame::failure(
                "",
                GatewayError::from_dto(
                    &KeresError::gateway_invalid_request(format!(
                        "frame exceeds {} byte limit",
                        crate::gateway::MAX_MESSAGE_BYTES
                    ))
                    .to_dto(),
                ),
            );
        }
        let frame: ClientFrame = match serde_json::from_slice(bytes) {
            Ok(frame) => frame,
            Err(error) => {
                return ServerFrame::failure(
                    "",
                    GatewayError::from_dto(
                        &KeresError::gateway_invalid_request(format!("invalid frame: {error}"))
                            .to_dto(),
                    ),
                );
            }
        };
        match frame {
            // Post-authentication Auth frames are a protocol error: the
            // connection already proved its identity.
            ClientFrame::Auth { .. } => ServerFrame::failure(
                "",
                GatewayError::from_dto(
                    &KeresError::gateway_invalid_request("already authenticated").to_dto(),
                ),
            ),
            ClientFrame::Request { id, method, params } => {
                self.handle_request(connection_id, &id, &method, params)
            }
            ClientFrame::Cancel { action_id } => self.handle_cancel_request(&action_id),
        }
    }

    fn handle_request(
        &self,
        connection_id: &str,
        request_id: &str,
        method: &str,
        params: Value,
    ) -> ServerFrame {
        let outcome: Result<Value, KeresError> = match method {
            "connection.info" => self.handle_info(),
            "connect" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                self.handle_connect(connection_id, parse_params::<ConnectParams>(params)?)
            }),
            "sessions.list" => self
                .ensure_tier(ToolTier::Safe)
                .map(|_| self.sessions_value()),
            "pages.list" => self.ensure_tier(ToolTier::Safe).and_then(|_| {
                let args: SessionParams = parse_params(params)?;
                let descriptor = self.ensure_owned_session(connection_id, &args.session_id)?;
                let pages = self.backend.pages(&descriptor.session_id)?;
                Ok(json!({ "pages": pages.iter().map(page_summary).collect::<Vec<_>>() }))
            }),
            "page.create" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                let args: PageCreateParams = parse_params(params)?;
                self.ensure_owned_session(connection_id, &args.session_id)?;
                Ok(page_summary(&self.backend.create_page(&args.session_id)?))
            }),
            "page.close" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                let args: ClosePageParams = parse_params(params)?;
                self.ensure_owned_session(connection_id, &args.session_id)?;
                self.backend.close_page(&args.session_id, &args.page_id)?;
                Ok(json!({ "closed": args.page_id }))
            }),
            "session.close" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                let args: SessionParams = parse_params(params)?;
                self.ensure_owned_session(connection_id, &args.session_id)?;
                self.backend.close_session(&args.session_id)?;
                self.forget_session(connection_id, &args.session_id);
                Ok(json!({ "closed": args.session_id }))
            }),
            "profiles.list" => self
                .ensure_tier(ToolTier::Safe)
                .map(|_| self.profiles_value()),
            "profile.launch" => self.ensure_tier(ToolTier::Privileged).and_then(|_| {
                let args: ProfileParams = parse_params(params)?;
                Ok(profile_summary(
                    &self.backend.launch_profile(&args.profile_id)?,
                ))
            }),
            "profile.get" => self.ensure_tier(ToolTier::Safe).and_then(|_| {
                let args: ProfileParams = parse_params(params)?;
                Ok(profile_summary(&self.backend.profile(&args.profile_id)?))
            }),
            "profile.create" => self.ensure_tier(ToolTier::Privileged).and_then(|_| {
                let args: CreateProfileRequest = parse_params(params)?;
                Ok(profile_summary(&self.backend.create_profile(args)?))
            }),
            "profile.update" => self.ensure_tier(ToolTier::Privileged).and_then(|_| {
                let args: ProfileUpdateParams = parse_params(params)?;
                Ok(profile_summary(
                    &self
                        .backend
                        .update_profile(&args.profile_id, args.request)?,
                ))
            }),
            "profile.delete" => self.ensure_tier(ToolTier::Privileged).and_then(|_| {
                let args: ProfileDeleteParams = parse_params(params)?;
                self.backend.delete_profile(&args.profile_id, args.force)?;
                Ok(json!({ "deleted": args.profile_id }))
            }),
            "profile.stop" => self.ensure_tier(ToolTier::Privileged).and_then(|_| {
                let args: ProfileParams = parse_params(params)?;
                Ok(profile_summary(
                    &self.backend.stop_profile(&args.profile_id)?,
                ))
            }),
            "workflows.list" => self.ensure_tier(ToolTier::Safe).and_then(|_| {
                let workflows = self.backend.workflow_summaries()?;
                Ok(json!({ "workflows": workflows }))
            }),
            "workflow.get" => self.ensure_tier(ToolTier::Safe).and_then(|_| {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Args {
                    recording_id: String,
                }
                let args: Args = parse_params(params)?;
                let recording = self.backend.workflow_recording(&args.recording_id)?;
                Ok(serde_json::to_value(recording)
                    .map_err(|e| KeresError::internal(e.to_string()))?)
            }),
            "workflow.replay" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                let args: WorkflowReplayRequest = parse_params(params)?;
                let outcome = self.backend.workflow_replay(args)?;
                Ok(serde_json::to_value(outcome)
                    .map_err(|e| KeresError::internal(e.to_string()))?)
            }),
            "automation.execute" => parse_params::<ExecuteParams>(params)
                .and_then(|args| self.handle_execute(connection_id, request_id, args)),
            "automation.capabilities" => self.ensure_tier(ToolTier::Safe).and_then(|_| {
                let args: SessionParams = parse_params(params)?;
                self.ensure_owned_session(connection_id, &args.session_id)?;
                let capabilities = self.backend.automation_capabilities(&args.session_id)?;
                serde_json::to_value(capabilities)
                    .map_err(|error| KeresError::internal(error.to_string()))
            }),
            "automation.cancel" => self.ensure_tier(ToolTier::Standard).and_then(|_| {
                let args: CancelParams = parse_params(params)?;
                self.backend.cancel_action(&args.action_id)?;
                Ok(json!({ "cancelled": args.action_id }))
            }),
            unknown => Err(KeresError::gateway_invalid_request(format!(
                "unknown method '{unknown}'"
            ))),
        };
        match outcome {
            Ok(result) => ServerFrame::success(request_id, result),
            Err(error) => ServerFrame::failure(request_id, GatewayError::from_dto(&error.to_dto())),
        }
    }

    fn handle_cancel_request(&self, action_id: &str) -> ServerFrame {
        match self.backend.cancel_action(action_id) {
            Ok(()) => ServerFrame::success(action_id, json!({ "cancelled": action_id })),
            Err(error) => ServerFrame::failure(action_id, GatewayError::from_dto(&error.to_dto())),
        }
    }

    fn handle_info(&self) -> Result<Value, KeresError> {
        Ok(json!({
            "serverName": GATEWAY_SERVER_NAME,
            "protocolVersion": GATEWAY_PROTOCOL_VERSION,
            "preset": self.preset().as_str(),
        }))
    }

    /// `connect { profileId }` — mirrors the MCP `browser_open` semantics:
    /// never adopt desktop-user sessions; attach idempotently to API-client
    /// sessions on that runtime; launch when needed; bind exactly the
    /// user-granted preset permissions; auto-create the first page. Profile
    /// selection is explicit and required (stage12.md §10).
    fn handle_connect(
        &self,
        connection_id: &str,
        params: ConnectParams,
    ) -> Result<Value, KeresError> {
        if !self
            .connections
            .lock()
            .expect("connections lock poisoned")
            .contains_key(connection_id)
        {
            return Err(KeresError::gateway_permission_denied(
                "unknown gateway connection",
            ));
        }
        let connected = crate::gateway::connect::connect_to_profile(
            self.backend.as_ref(),
            connection_id,
            &params.profile_id,
            self.preset(),
        )?;
        self.track_session(connection_id, &connected.session_id);
        let session = self.backend.session(&connected.session_id)?;
        Ok(json!({
            "attached": connected.attached,
            "session": session_summary(&session),
            "pages": connected.pages.iter().map(page_summary).collect::<Vec<_>>(),
        }))
    }

    fn handle_execute(
        &self,
        connection_id: &str,
        request_id: &str,
        mut args: ExecuteParams,
    ) -> Result<Value, KeresError> {
        self.ensure_owned_session(connection_id, &args.request.session_id)?;
        let tier = operation_tier(&args.request.operation);
        self.ensure_tier(tier)?;

        // Reserve a concurrency slot atomically; roll back when full.
        if self.inflight.fetch_add(1, Ordering::SeqCst) >= MAX_CONCURRENT_OPERATIONS {
            self.inflight.fetch_sub(1, Ordering::SeqCst);
            return Err(KeresError::gateway_server_busy(MAX_CONCURRENT_OPERATIONS));
        }

        // Pre-allocate the action id so disconnects can cancel this operation
        // even before it reaches the manager.
        let action_id = allocate_action_id(args.request.action_id.take());
        args.request.action_id = Some(action_id.clone());
        self.request_actions
            .lock()
            .expect("actions lock poisoned")
            .insert(
                (connection_id.to_string(), request_id.to_string()),
                action_id.clone(),
            );

        let result = self.backend.execute_automation(args.request);

        self.request_actions
            .lock()
            .expect("actions lock poisoned")
            .remove(&(connection_id.to_string(), request_id.to_string()));
        self.inflight.fetch_sub(1, Ordering::SeqCst);

        let result = result?;
        serde_json::to_value(result)
            .map_err(|error| KeresError::internal(format!("result serialization failed: {error}")))
    }

    fn ensure_tier(&self, tier: ToolTier) -> Result<(), KeresError> {
        if preset::allows_tier(self.preset(), tier) {
            Ok(())
        } else {
            // Stage 16: authorization denials on authenticated connections
            // are counted (no identifiers, no operation arguments).
            crate::runtime::metrics::global().record_permission_denied();
            Err(KeresError::gateway_permission_denied(format!(
                "operation requires {:?}-tier access which the current automation access preset does not grant",
                tier
            )))
        }
    }

    /// A connection may only operate sessions it opened through `connect`,
    /// and never desktop-user sessions regardless of how it learned the id.
    fn ensure_owned_session(
        &self,
        connection_id: &str,
        session_id: &str,
    ) -> Result<SessionDescriptor, KeresError> {
        let descriptor = self.backend.session(session_id)?;
        if !matches!(&descriptor.owner, SessionOwner::ApiClient { .. }) {
            return Err(KeresError::gateway_permission_denied(
                "sessions owned by the desktop user cannot be driven through the gateway",
            ));
        }
        let owned = self
            .connections
            .lock()
            .expect("connections lock poisoned")
            .get(connection_id)
            .map(|connection| connection.sessions.contains(session_id))
            .unwrap_or(false);
        if !owned {
            return Err(KeresError::gateway_permission_denied(
                "session was not opened by this connection; connect to its profile first",
            ));
        }
        Ok(descriptor)
    }

    fn track_session(&self, connection_id: &str, session_id: &str) {
        if let Some(connection) = self
            .connections
            .lock()
            .expect("connections lock poisoned")
            .get_mut(connection_id)
        {
            connection.sessions.insert(session_id.to_string());
        }
    }

    fn forget_session(&self, connection_id: &str, session_id: &str) {
        if let Some(connection) = self
            .connections
            .lock()
            .expect("connections lock poisoned")
            .get_mut(connection_id)
        {
            connection.sessions.remove(session_id);
        }
    }

    fn sessions_value(&self) -> Value {
        let sessions = self
            .backend
            .list_sessions()
            .into_iter()
            .filter(|session| matches!(session.owner, SessionOwner::ApiClient { .. }))
            .map(|descriptor| session_summary(&descriptor))
            .collect::<Vec<_>>();
        json!({ "sessions": sessions })
    }

    fn profiles_value(&self) -> Value {
        let profiles = self
            .backend
            .profiles()
            .iter()
            .map(profile_summary)
            .collect::<Vec<_>>();
        json!({ "profiles": profiles })
    }

    #[cfg(test)]
    pub(crate) fn pending_action_ids(&self, connection_id: &str) -> Vec<String> {
        self.request_actions
            .lock()
            .expect("actions lock poisoned")
            .iter()
            .filter(|((connection, _), _)| connection == connection_id)
            .map(|(_, action)| action.clone())
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn track_session_for_test(&self, connection_id: &str, session_id: &str) {
        self.track_session(connection_id, session_id);
    }
}

/// Parses method parameters into their typed shape.
fn parse_params<T: DeserializeOwned>(params: Value) -> Result<T, KeresError> {
    serde_json::from_value::<T>(params).map_err(|error| {
        KeresError::gateway_invalid_request(format!("invalid parameters: {error}"))
    })
}

fn next_connection_id() -> String {
    use crate::fingerprint::seed::fnv1a64;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let mut bytes = Vec::with_capacity(16);
    bytes.extend_from_slice(&nanos.to_le_bytes());
    bytes.extend_from_slice(&counter.to_le_bytes());
    format!("gw_{:016x}", fnv1a64(&bytes))
}

// --- wire summaries -----------------------------------------------------------

/// Slim session summary shared by every listing surface. Mirrors the MCP
/// shape so both interface layers read the same way.
pub fn session_summary(descriptor: &SessionDescriptor) -> Value {
    json!({
        "sessionId": descriptor.session_id,
        "runtimeId": descriptor.runtime_id,
        "profileId": descriptor.profile_id,
        "engine": descriptor.engine.to_string(),
        "state": descriptor.state,
        "ownerType": owner_label(&descriptor.owner),
        "webdriverValue": descriptor.capabilities.webdriver_value,
        "pageCount": descriptor.page_count,
    })
}

fn owner_label(owner: &SessionOwner) -> &'static str {
    match owner {
        SessionOwner::User { .. } => "user",
        SessionOwner::Agent { .. } => "agent",
        SessionOwner::Task { .. } => "task",
        SessionOwner::System => "system",
        SessionOwner::ApiClient { .. } => "api_client",
    }
}

pub fn page_summary(page: &PageModel) -> Value {
    json!({
        "pageId": page.page_id,
        "sessionId": page.session_id,
        "url": page.url,
        "title": page.title,
        "state": page.state,
    })
}

/// Slim profile summary: identifiers and status only — never filesystem
/// paths, network configuration, or environment data (AGENTS.md §22).
pub fn profile_summary(descriptor: &crate::profile::model::ProfileDescriptor) -> Value {
    json!({
        "id": descriptor.id,
        "name": descriptor.name,
        "engine": descriptor.engine.to_string(),
        "status": descriptor.status,
        "runtimeId": descriptor.runtime_id,
        "headless": descriptor.headless,
    })
}

// --- tier classification ------------------------------------------------------

/// The sensitivity tier of one automation operation, enforced against the
/// live access preset at call time. Classification is defense in depth: the
/// session-permission pipeline inside the Automation Manager stays
/// authoritative underneath.
///
/// - Safe: observation (snapshots, screenshots, reads, listings).
/// - Standard: navigation, input, waits, dialogs, batches.
/// - Advanced: privileged page data — evaluation, cookies, storage.
pub fn operation_tier(operation: &AutomationOperation) -> ToolTier {
    use AutomationOperation as Op;
    match operation {
        Op::Snapshot { .. }
        | Op::Screenshot { .. }
        | Op::ScreenshotElement { .. }
        | Op::GetText { .. }
        | Op::GetAttribute { .. }
        | Op::GetProperty { .. }
        | Op::GetHtml { .. }
        | Op::IsVisible { .. }
        | Op::IsEnabled { .. }
        | Op::IsChecked { .. }
        | Op::IsEditable { .. }
        | Op::CountMatches { .. }
        | Op::ListFrames { .. }
        | Op::ListDownloads
        | Op::ListNetworkRequests { .. } => ToolTier::Safe,

        Op::Evaluate { .. }
        | Op::GetCookies { .. }
        | Op::SetCookie { .. }
        | Op::DeleteCookie { .. }
        | Op::ClearCookies { .. }
        | Op::GetStorage { .. }
        | Op::SetStorage { .. }
        | Op::RemoveStorage { .. }
        | Op::ClearStorage { .. }
        // Stage 12B privileged surface: file upload moves local data into a
        // page, routes alter page behavior, storage state reads/writes
        // cookies and web storage.
        | Op::SetInputFiles { .. }
        | Op::AddRoute { .. }
        | Op::ClearRoutes { .. }
        | Op::ExportStorageState { .. }
        | Op::ImportStorageState { .. } => ToolTier::Advanced,

        // Batches inherit the highest tier among their children.
        Op::Batch { actions } => actions
            .iter()
            .map(|action| operation_tier(&action.operation))
            .max()
            .unwrap_or(ToolTier::Standard),

        // Everything else navigates or manipulates input: Navigate, Reload,
        // Back, Forward, Click, DoubleClick, Fill, TypeText, Press,
        // SelectOption, Check, Uncheck, Hover, Focus, Blur, Scroll,
        // ScrollIntoView, KeyDown, KeyUp, InsertText, MouseMove, MouseClick,
        // MouseDown, MouseUp, Wheel, WaitFor*, Dialog*.
        _ => ToolTier::Standard,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automation::model::{
        AutomationOperation, ElementTarget, Locator, WaitForSelectorState,
    };
    use crate::gateway::test_support;

    #[test]
    fn observation_operations_are_safe_tier() {
        for operation in [
            snapshot_op(),
            screenshot_op(),
            get_text_op(),
            is_visible_op(),
            list_frames_op(),
            list_network_op(),
        ] {
            assert_eq!(operation_tier(&operation), ToolTier::Safe, "{operation:?}");
        }
    }

    #[test]
    fn interaction_operations_are_standard_tier() {
        for operation in [
            navigate_op(),
            click_op(),
            fill_op(),
            wait_selector_op(),
            dialog_accept_op(),
        ] {
            assert_eq!(
                operation_tier(&operation),
                ToolTier::Standard,
                "{operation:?}"
            );
        }
    }

    #[test]
    fn privileged_data_operations_are_advanced_tier() {
        for operation in [evaluate_op(), cookies_op(), set_storage_op()] {
            assert_eq!(
                operation_tier(&operation),
                ToolTier::Advanced,
                "{operation:?}"
            );
        }
    }

    #[test]
    fn stage12b_privileged_operations_are_advanced_tier() {
        use crate::automation::model::{
            ElementTarget, RouteAction, StorageEntry, StorageOriginState, StorageStateModel,
        };
        let target = ElementTarget::Locator {
            locator: Locator::Css {
                selector: "input[type=file]".to_string(),
            },
        };
        let upload = AutomationOperation::SetInputFiles {
            page_id: "p".to_string(),
            target,
            files: vec!["C:\\tmp\\a.png".to_string()],
        };
        let add_route = AutomationOperation::AddRoute {
            page_id: "p".to_string(),
            pattern: crate::automation::model::UrlPattern::Glob {
                value: "**/*.png".to_string(),
            },
            action: RouteAction::Abort,
        };
        let clear_routes = AutomationOperation::ClearRoutes {
            page_id: "p".to_string(),
            pattern: None,
        };
        let export = AutomationOperation::ExportStorageState {
            page_id: "p".to_string(),
        };
        let import = AutomationOperation::ImportStorageState {
            page_id: "p".to_string(),
            state: StorageStateModel {
                cookies: Vec::new(),
                origins: vec![StorageOriginState {
                    origin: "https://example.com".to_string(),
                    local_storage: vec![StorageEntry {
                        key: "k".to_string(),
                        value: "v".to_string(),
                    }],
                    session_storage: Vec::new(),
                }],
            },
        };
        for operation in [upload, add_route, clear_routes, export, import] {
            assert_eq!(
                operation_tier(&operation),
                ToolTier::Advanced,
                "{operation:?}"
            );
        }
    }

    #[test]
    fn batch_tier_is_the_maximum_of_its_children() {
        let batch_clicks = AutomationOperation::Batch {
            actions: vec![batch_action(navigate_op()), batch_action(click_op())],
        };
        assert_eq!(operation_tier(&batch_clicks), ToolTier::Standard);

        let batch_with_evaluate = AutomationOperation::Batch {
            actions: vec![batch_action(click_op()), batch_action(evaluate_op())],
        };
        assert_eq!(operation_tier(&batch_with_evaluate), ToolTier::Advanced);
    }

    #[test]
    fn observe_only_preset_blocks_interaction_through_the_gate() {
        let core = GatewayCore::new(test_backend());
        core.set_preset(McpAccessPreset::ObserveOnly);
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");
        let response = call(
            &core,
            &connection,
            "automation.execute",
            execute_params("s1", navigate_op()),
        );
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "GATEWAY_PERMISSION_DENIED");
    }

    #[test]
    fn advanced_operations_require_a_granting_preset() {
        let core = GatewayCore::new(test_backend());
        core.set_preset(McpAccessPreset::BrowseAndInteract);
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");
        let response = call(
            &core,
            &connection,
            "automation.execute",
            execute_params("s1", evaluate_op()),
        );
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "GATEWAY_PERMISSION_DENIED");
    }

    #[test]
    fn execute_requires_a_connected_api_client_session() {
        let backend = test_backend();
        let core = GatewayCore::new(backend.clone() as Arc<dyn ToolBackend>);
        // s1 exists in the fake but was never opened by this connection.
        let connection = core.register_connection();
        let response = call(
            &core,
            &connection,
            "automation.execute",
            execute_params("s1", navigate_op()),
        );
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "GATEWAY_PERMISSION_DENIED");

        core.track_session_for_test(&connection, "s1");
        let ok = call(
            &core,
            &connection,
            "automation.execute",
            execute_params("s1", navigate_op()),
        );
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["result"]["status"], "COMPLETED");

        // The manager received the operation verbatim, with an allocated id.
        assert_eq!(backend.executed().len(), 1);
        assert!(backend.executed()[0].action_id.is_some());
    }

    #[test]
    fn execute_honors_caller_supplied_action_ids() {
        let backend = test_backend();
        let core = GatewayCore::new(backend);
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");
        let params = serde_json::json!({ "request": {
            "sessionId": "s1",
            "actionId": "custom_action",
            "operation": serde_json::to_value(navigate_op()).unwrap()
        }});
        let ok = call(&core, &connection, "automation.execute", params);
        assert_eq!(ok["result"]["actionId"], "custom_action");
    }

    #[test]
    fn execute_rejects_desktop_user_sessions_even_when_tracked() {
        let backend = test_backend();
        backend.set_session_owner(
            "s1",
            crate::session::model::SessionOwner::User {
                id: Some("desktop".to_string()),
            },
        );
        let core = GatewayCore::new(backend);
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");
        let response = call(
            &core,
            &connection,
            "automation.execute",
            execute_params("s1", navigate_op()),
        );
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "GATEWAY_PERMISSION_DENIED");
    }

    #[test]
    fn connect_attaches_to_api_client_sessions_and_refuses_desktop_ones() {
        let backend = test_backend();
        let mut profile = test_support::GatewayFakeBackend::running_profile("profile_demo");
        profile.runtime_id = Some("rt_s1".to_string());
        backend.set_profile(Some(profile));
        let core = GatewayCore::new(backend.clone() as Arc<dyn ToolBackend>);
        let connection = core.register_connection();

        // Default fake: one ApiClient-owned session lives on runtime rt_s1.
        let response = call(
            &core,
            &connection,
            "connect",
            json!({"profileId": "profile_demo"}),
        );
        assert_eq!(response["ok"], true, "{}", response);
        assert_eq!(response["result"]["attached"], true);
        assert_eq!(response["result"]["session"]["ownerType"], "api_client");

        // Now make the listed session desktop-user-owned: attach refuses.
        backend.set_session_owner(
            "s1",
            crate::session::model::SessionOwner::User {
                id: Some("desktop".to_string()),
            },
        );
        let refused = call(
            &core,
            &connection,
            "connect",
            json!({"profileId": "profile_demo"}),
        );
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["error"]["code"], "GATEWAY_PERMISSION_DENIED");
    }

    #[test]
    fn connect_launches_when_no_session_exists_and_tracks_ownership() {
        let backend = test_backend();
        backend.set_listed_sessions(vec![]);
        backend.set_profile(Some(test_support::GatewayFakeBackend::running_profile(
            "profile_demo",
        )));
        let core = GatewayCore::new(backend.clone() as Arc<dyn ToolBackend>);
        let connection = core.register_connection();

        let response = call(
            &core,
            &connection,
            "connect",
            json!({"profileId": "profile_demo"}),
        );
        assert_eq!(response["ok"], true);
        assert_eq!(response["result"]["attached"], false);
        assert_eq!(response["result"]["session"]["ownerType"], "api_client");
        assert_eq!(backend.launched(), vec!["profile_demo".to_string()]);

        // The created session is tracked for this connection: driving it works.
        let created = response["result"]["session"]["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        let ok = call(
            &core,
            &connection,
            "automation.execute",
            execute_params(&created, navigate_op()),
        );
        assert_eq!(ok["ok"], true);
    }

    #[test]
    fn disconnect_cancels_registered_in_flight_actions() {
        let backend = test_backend();
        backend.hold_next_execution();
        let core = Arc::new(GatewayCore::new(backend.clone() as Arc<dyn ToolBackend>));
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");

        let worker_core = Arc::clone(&core);
        let worker_connection = connection.clone();
        let payload = serde_json::to_vec(&serde_json::json!({
            "type": "request",
            "id": "r1",
            "method": "automation.execute",
            "params": { "request": {
                "sessionId": "s1",
                "actionId": "action_hold",
                "operation": navigate_json()
            }}
        }))
        .unwrap();
        let worker =
            std::thread::spawn(move || worker_core.handle_frame(&worker_connection, &payload));

        for _ in 0..200 {
            if !core.pending_action_ids(&connection).is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(core.pending_action_ids(&connection), vec!["action_hold"]);

        core.remove_connection(&connection);
        assert_eq!(backend.cancelled(), vec!["action_hold".to_string()]);
        assert_eq!(core.connection_count(), 0);

        backend.release_execution();
        let frame = worker.join().unwrap();
        // The late response still arrives (the socket may already be gone;
        // the handler does not know), and no panic escaped.
        assert!(matches!(
            frame,
            ServerFrame::Response { ref id, .. } if id == "r1"
        ));
    }

    #[test]
    fn concurrency_cap_returns_server_busy() {
        let backend = test_backend();
        for _ in 0..MAX_CONCURRENT_OPERATIONS {
            backend.hold_next_execution();
        }
        let core = Arc::new(GatewayCore::new(backend.clone() as Arc<dyn ToolBackend>));
        let connection = core.register_connection();
        core.track_session_for_test(&connection, "s1");

        let mut workers = Vec::new();
        for index in 0..MAX_CONCURRENT_OPERATIONS {
            let worker_core = Arc::clone(&core);
            let worker_connection = connection.clone();
            let payload = serde_json::to_vec(&serde_json::json!({
                "type": "request",
                "id": index.to_string(),
                "method": "automation.execute",
                "params": { "request": {
                    "sessionId": "s1",
                    "operation": navigate_json()
                }}
            }))
            .unwrap();
            workers.push(std::thread::spawn(move || {
                worker_core.handle_frame(&worker_connection, &payload)
            }));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));

        let overflow_payload = serde_json::to_vec(&serde_json::json!({
            "type": "request",
            "id": "overflow",
            "method": "automation.execute",
            "params": { "request": {
                "sessionId": "s1",
                "operation": navigate_json()
            }}
        }))
        .unwrap();
        let overflow = core.handle_frame(&connection, &overflow_payload);
        let overflow_json = serde_json::to_value(overflow).unwrap();
        assert_eq!(overflow_json["error"]["code"], "GATEWAY_SERVER_BUSY");

        for _ in 0..workers.len() {
            backend.release_execution();
        }
        for worker in workers {
            let _ = worker.join().unwrap();
        }
    }

    #[test]
    fn malformed_frames_get_protocol_errors_not_panics() {
        let core = GatewayCore::new(test_backend());
        let response = serde_json::to_value(core.handle_frame("gw_x", b"{not json")).unwrap();
        assert_eq!(response["ok"], false);
        assert_eq!(response["id"], "");

        let oversized = vec![b'a'; crate::gateway::MAX_MESSAGE_BYTES + 1];
        let response = serde_json::to_value(core.handle_frame("gw_x", &oversized)).unwrap();
        assert_eq!(response["ok"], false);
    }

    #[test]
    fn unknown_methods_fail_cleanly() {
        let core = GatewayCore::new(test_backend());
        let connection = core.register_connection();
        let response = call(&core, &connection, "teleport", json!({}));
        assert_eq!(response["ok"], false);
        assert_eq!(response["error"]["code"], "GATEWAY_INVALID_REQUEST");
    }

    #[test]
    fn cancel_frame_reaches_the_backend() {
        let backend = test_backend();
        let core = GatewayCore::new(backend);
        let response = serde_json::to_value(
            core.handle_frame(
                "gw_c",
                serde_json::to_vec(&serde_json::json!({
                    "type": "cancel",
                    "actionId": "action_42"
                }))
                .unwrap()
                .as_slice(),
            ),
        )
        .unwrap();
        assert_eq!(response["result"]["cancelled"], "action_42");
    }

    #[test]
    fn connection_info_reports_protocol_and_preset() {
        let core = GatewayCore::new(test_backend());
        let connection = core.register_connection();
        let response = call(&core, &connection, "connection.info", json!({}));
        assert_eq!(response["result"]["serverName"], GATEWAY_SERVER_NAME);
        assert_eq!(
            response["result"]["protocolVersion"],
            GATEWAY_PROTOCOL_VERSION
        );
        assert_eq!(response["result"]["preset"], "browse_and_interact");
    }

    #[test]
    fn profiles_list_never_exposes_paths_or_network_config() {
        let backend = test_backend();
        backend.set_profiles(vec![test_support::GatewayFakeBackend::running_profile(
            "profile_demo",
        )]);
        let core = GatewayCore::new(backend);
        let connection = core.register_connection();
        let response = call(&core, &connection, "profiles.list", json!({}));
        let profile = &response["result"]["profiles"][0];
        assert_eq!(profile["id"], "profile_demo");
        let raw = profile.to_string();
        assert!(!raw.contains("data_dir"));
        assert!(!raw.contains("network"));
        assert!(!raw.contains("environment"));
    }

    // --- helpers ------------------------------------------------------------

    type TestBackend = Arc<test_support::GatewayFakeBackend>;

    fn test_backend() -> TestBackend {
        Arc::new(test_support::GatewayFakeBackend::new())
    }

    fn call(core: &GatewayCore, connection: &str, method: &str, params: Value) -> Value {
        let frame = core.handle_frame(
            connection,
            serde_json::to_vec(&serde_json::json!({
                "type": "request",
                "id": "t",
                "method": method,
                "params": params
            }))
            .unwrap()
            .as_slice(),
        );
        serde_json::to_value(frame).unwrap()
    }

    fn execute_params(session_id: &str, operation: AutomationOperation) -> Value {
        json!({ "request": {
            "sessionId": session_id,
            "operation": serde_json::to_value(operation).unwrap()
        }})
    }

    fn css_target() -> ElementTarget {
        ElementTarget::Locator {
            locator: Locator::Css {
                selector: "#a".to_string(),
            },
        }
    }

    fn navigate_json() -> Value {
        serde_json::json!({
            "type": "navigate",
            "pageId": "p",
            "url": "https://example.com"
        })
    }

    fn navigate_op() -> AutomationOperation {
        AutomationOperation::Navigate {
            page_id: "p".to_string(),
            url: "https://example.com".to_string(),
            wait_until: None,
        }
    }

    fn click_op() -> AutomationOperation {
        AutomationOperation::Click {
            page_id: "p".to_string(),
            target: css_target(),
            click_count: None,
        }
    }

    fn fill_op() -> AutomationOperation {
        AutomationOperation::Fill {
            page_id: "p".to_string(),
            target: css_target(),
            value: "x".to_string(),
        }
    }

    fn snapshot_op() -> AutomationOperation {
        AutomationOperation::Snapshot {
            page_id: "p".to_string(),
            limits: None,
        }
    }

    fn screenshot_op() -> AutomationOperation {
        AutomationOperation::Screenshot {
            page_id: "p".to_string(),
            options: Default::default(),
        }
    }

    fn evaluate_op() -> AutomationOperation {
        AutomationOperation::Evaluate {
            page_id: "p".to_string(),
            script: "1 + 1".to_string(),
        }
    }

    fn get_text_op() -> AutomationOperation {
        AutomationOperation::GetText {
            page_id: "p".to_string(),
            target: css_target(),
        }
    }

    fn is_visible_op() -> AutomationOperation {
        AutomationOperation::IsVisible {
            page_id: "p".to_string(),
            target: css_target(),
        }
    }

    fn list_frames_op() -> AutomationOperation {
        AutomationOperation::ListFrames {
            page_id: "p".to_string(),
        }
    }

    fn list_network_op() -> AutomationOperation {
        AutomationOperation::ListNetworkRequests {
            page_id: "p".to_string(),
        }
    }

    fn cookies_op() -> AutomationOperation {
        AutomationOperation::GetCookies {
            page_id: "p".to_string(),
        }
    }

    fn set_storage_op() -> AutomationOperation {
        AutomationOperation::SetStorage {
            page_id: "p".to_string(),
            storage_type: crate::automation::model::StorageType::Local,
            key: "k".to_string(),
            value: "v".to_string(),
        }
    }

    fn wait_selector_op() -> AutomationOperation {
        AutomationOperation::WaitForSelector {
            page_id: "p".to_string(),
            locator: Locator::Css {
                selector: "#a".to_string(),
            },
            state: WaitForSelectorState::Visible,
            timeout_ms: None,
        }
    }

    fn dialog_accept_op() -> AutomationOperation {
        AutomationOperation::DialogAccept {
            page_id: "p".to_string(),
        }
    }

    fn batch_action(operation: AutomationOperation) -> crate::automation::model::BatchAction {
        crate::automation::model::BatchAction {
            action_id: None,
            operation: Box::new(operation),
        }
    }
}
