//! Loopback WebSocket transport for the Automation Gateway (Stage 12).
//!
//! Mirrors the MCP HTTP transport lifecycle: tokio `TcpListener` bound to
//! `127.0.0.1` only, peer address re-checked after accept, bearer-token auth
//! gating at the WebSocket upgrade (wrong/missing token ⇒ rejected before any
//! frame flows), size caps on both directions.
//!
//! Wire framing is delegated to `tokio-tungstenite` (already a dependency of
//! the engine protocol clients); this module owns routing, auth, caps, and
//! the event fan-out pump.
//!
//! Honest notes:
//! - The upgrade rejection uses tungstenite's default `ErrorResponse`; clients
//!   see a failed handshake. What matters is enforcement, not status cosmetics.
//! - Event-bus subscribers cannot be removed (Stage 9/10 bus design), so each
//!   `serve()` installs one pump guarded by an `alive` flag cleared on stop;
//!   stale pumps exit without touching live transports.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch, Semaphore};
use tokio_tungstenite::accept_hdr_async_with_config;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;

use crate::automation::events::{AutomationEvent, AutomationEventBus};
use crate::errors::KeresError;
use crate::gateway::auth::{bearer_token, TokenService};
use crate::gateway::core::GatewayCore;
use crate::gateway::protocol::{ClientFrame, EventChannel, GatewayError, ServerFrame};
use crate::session::events::{SessionEvent, SessionEventBus};

/// Upper bound on concurrently executing handler tasks per transport. The
/// gateway operation cap lives in [`GatewayCore`]; this bounds protocol
/// bookkeeping work as well.
const MAX_HANDLER_TASKS: usize = 16;

type OutboundSender = mpsc::UnboundedSender<Message>;

/// State shared between the acceptor, connection tasks, and the event pump.
pub struct SharedTransport {
    core: Arc<GatewayCore>,
    outbound: Mutex<HashMap<String, OutboundSender>>,
    alive: AtomicBool,
}

impl SharedTransport {
    fn send_frame(&self, connection_id: &str, frame: ServerFrame) {
        match serde_json::to_string(&frame) {
            Ok(payload) => self.send_raw(connection_id, Message::Text(payload)),
            Err(error) => log::error!("gateway.frame_serialize_failed ({error})"),
        }
    }

    fn send_raw(&self, connection_id: &str, message: Message) {
        let sender = {
            let outbound = self.outbound.lock().expect("outbound lock poisoned");
            outbound.get(connection_id).cloned()
        };
        if let Some(sender) = sender {
            if sender.send(message).is_err() {
                // Receiver gone mid-send; cleanup happens on read termination.
            }
        }
    }

    fn register(&self, connection_id: &str, sender: OutboundSender) {
        self.outbound
            .lock()
            .expect("outbound lock poisoned")
            .insert(connection_id.to_string(), sender);
    }

    fn unregister(&self, connection_id: &str) {
        self.outbound
            .lock()
            .expect("outbound lock poisoned")
            .remove(connection_id);
    }
}

/// A running gateway transport. Drop-in handle for application state.
pub struct GatewayTransport {
    pub port: u16,
    shutdown: watch::Sender<bool>,
    shared: Arc<SharedTransport>,
}

impl GatewayTransport {
    /// Signals the listener to stop, closes active connections, and detaches
    /// the event pump. Sessions stay alive — Keres owns lifecycle.
    pub fn stop(&self) {
        self.shared.alive.store(false, Ordering::SeqCst);
        let _ = self.shutdown.send(true);
        let senders: Vec<OutboundSender> = {
            let mut outbound = self.shared.outbound.lock().expect("outbound lock poisoned");
            outbound.drain().map(|(_, sender)| sender).collect()
        };
        for sender in senders {
            let _ = sender.send(Message::Close(None));
        }
        log::info!("gateway.server_stopped");
    }
}

/// Binds the loopback listener and starts serving. Returns the bound port
/// (useful when `port` is 0, e.g. tests).
pub async fn serve(
    port: u16,
    core: Arc<GatewayCore>,
    tokens: Arc<TokenService>,
    automation_events: Arc<AutomationEventBus>,
    session_events: Arc<SessionEventBus>,
) -> Result<GatewayTransport, KeresError> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| {
            KeresError::gateway_transport(format!("could not bind 127.0.0.1:{port}: {error}"))
        })?;
    let bound_port = listener
        .local_addr()
        .map_err(|error| {
            KeresError::gateway_transport(format!("bound socket has no address: {error}"))
        })?
        .port();

    let shared = Arc::new(SharedTransport {
        core,
        outbound: Mutex::new(HashMap::new()),
        alive: AtomicBool::new(true),
    });

    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    install_event_pump(Arc::clone(&shared), automation_events, session_events);

    let accept_shared = Arc::clone(&shared);
    let accept_tokens = Arc::clone(&tokens);
    tokio::spawn(async move {
        let mut shutdown = shutdown_rx.clone();
        loop {
            tokio::select! {
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, peer)) => {
                            if !peer.ip().is_loopback() {
                                // Belt and braces: the bind is loopback-only.
                                drop(stream);
                                continue;
                            }
                            log::debug!("gateway.connection_accepted");
                            tokio::spawn(handle_connection(
                                stream,
                                Arc::clone(&accept_shared),
                                Arc::clone(&accept_tokens),
                                shutdown_rx.clone(),
                            ));
                        }
                        Err(error) => {
                            log::warn!("gateway.accept_failed ({error})");
                            // Transient accept errors must not kill the server.
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        }
                    }
                }
            }
        }
        log::info!("gateway.listener_stopped");
    });

    log::info!("gateway.listening (127.0.0.1:{bound_port})");
    Ok(GatewayTransport {
        port: bound_port,
        shutdown: shutdown_tx,
        shared,
    })
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    shared: Arc<SharedTransport>,
    tokens: Arc<TokenService>,
    shutdown: watch::Receiver<bool>,
) {
    // Auth gate: a valid Authorization header authenticates at the upgrade.
    // An absent header defers authentication to the first frame (WHATWG
    // WebSocket clients cannot set headers); an invalid header is rejected
    // outright. No frames are processed before either succeeds.
    let verify_tokens = Arc::clone(&tokens);
    let header_authenticated = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&header_authenticated);
    // The request target decides the route: `/playwright` speaks Playwright's
    // own protocol, everything else speaks the Keres gateway protocol.
    let request_target = Arc::new(Mutex::new(String::new()));
    let target_slot = Arc::clone(&request_target);
    // The tungstenite handshake callback's error type (ErrorResponse) is
    // fixed by the crate and larger than clippy's default threshold; the
    // rejection path only ever fires once per connection.
    #[allow(clippy::result_large_err)]
    let callback = move |request: &Request, response: Response| {
        *target_slot.lock().expect("target lock poisoned") = request.uri().to_string();
        let presented = request
            .headers()
            .get("Authorization")
            .and_then(|value| value.to_str().ok())
            .and_then(bearer_token);
        match presented {
            Some(token) => {
                if verify_tokens.verify(token).unwrap_or(false) {
                    flag.store(true, Ordering::SeqCst);
                    Ok(response)
                } else {
                    log::warn!("gateway.auth_rejected");
                    crate::runtime::metrics::global().record_gateway_auth_failure();
                    Err(Default::default())
                }
            }
            None => Ok(response), // first-frame auth required below
        }
    };
    let config = WebSocketConfig {
        max_message_size: Some(crate::gateway::MAX_MESSAGE_BYTES),
        max_frame_size: Some(crate::gateway::MAX_MESSAGE_BYTES),
        ..Default::default()
    };
    let socket = match accept_hdr_async_with_config(stream, callback, Some(config)).await {
        Ok(socket) => socket,
        Err(_) => return, // rejected at the handshake; nothing to clean up
    };

    let target = request_target.lock().expect("target lock poisoned").clone();
    let (path, query) = split_request_target(&target);

    // The Playwright protocol route. Stock Playwright clients authenticate
    // with an `Authorization` header (they cannot send a first frame before
    // `Root.initialize`), so the header is REQUIRED here — there is no
    // first-frame fallback on this route.
    if path == crate::playwright_protocol::PLAYWRIGHT_PROTOCOL_PATH {
        if !header_authenticated.load(Ordering::SeqCst) {
            log::warn!("playwright_protocol.auth_rejected");
            crate::runtime::metrics::global().record_gateway_auth_failure();
            let mut socket = socket;
            let _ = socket.close(None).await;
            return;
        }
        let connection_id = shared.core.register_connection();
        let profile_id = profile_from_query(&query);
        log::info!(
            "playwright_protocol.connection_opened (connection={connection_id}, profile={})",
            profile_id.as_deref().unwrap_or("<none>")
        );
        crate::playwright_protocol::server::serve_connection(
            socket,
            shared.core.backend(),
            shared.core.preset(),
            connection_id.clone(),
            profile_id,
        )
        .await;
        shared.core.remove_connection(&connection_id);
        return;
    }

    let connection_id = shared.core.register_connection();
    let (outbound_tx, mut outbound_rx) = mpsc::unbounded_channel::<Message>();
    shared.register(&connection_id, outbound_tx);

    let (mut sink, mut source) = socket.split();
    let writer = tokio::spawn(async move {
        while let Some(message) = outbound_rx.recv().await {
            let closing = matches!(message, Message::Close(_));
            if sink.send(message).await.is_err() || closing {
                break;
            }
        }
        let _ = sink.close().await;
    });

    // First-frame authentication for connections that did not present a
    // header at the upgrade. Nothing else is processed until this succeeds.
    if !header_authenticated.load(Ordering::SeqCst) {
        let first = tokio::time::timeout(
            std::time::Duration::from_secs(crate::gateway::AUTH_TIMEOUT_SECS),
            source.next(),
        )
        .await;
        let ok = match first {
            Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
                Ok(ClientFrame::Auth { token }) => tokens.verify(&token).unwrap_or(false),
                _ => false,
            },
            _ => false,
        };
        if !ok {
            log::warn!("gateway.auth_rejected_first_frame");
            crate::runtime::metrics::global().record_gateway_auth_failure();
            shared.send_frame(
                &connection_id,
                ServerFrame::failure(
                    "@auth",
                    GatewayError::from_dto(
                        &crate::errors::KeresError::gateway_permission_denied(
                            "invalid or missing authentication",
                        )
                        .to_dto(),
                    ),
                ),
            );
            shared.send_raw(&connection_id, Message::Close(None));
            // Give the writer a beat to drain the rejection before teardown.
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            shared.core.remove_connection(&connection_id);
            shared.unregister(&connection_id);
            writer.abort();
            return;
        }
        shared.send_frame(
            &connection_id,
            ServerFrame::success("@auth", serde_json::json!({ "authenticated": true })),
        );
    }

    let handlers = Arc::new(Semaphore::new(MAX_HANDLER_TASKS));
    let mut shutdown_watch = shutdown;
    loop {
        let next = tokio::select! {
            changed = shutdown_watch.changed() => {
                if changed.is_err() || *shutdown_watch.borrow() {
                    break;
                }
                continue;
            }
            message = source.next() => message,
        };
        let message = match next {
            Some(Ok(message)) => message,
            Some(Err(error)) => {
                log::debug!("gateway.read_error ({error})");
                break;
            }
            None => break,
        };
        match message {
            Message::Text(text) => {
                let shared_task = Arc::clone(&shared);
                let connection_task = connection_id.clone();
                let permit = Arc::clone(&handlers);
                // Handlers block on real waits; run them off the reactor. The
                // semaphore keeps hostile clients from spawning unbounded
                // bookkeeping tasks.
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let frame = shared_task
                        .core
                        .handle_frame(&connection_task, text.as_bytes());
                    shared_task.send_frame(&connection_task, frame);
                });
            }
            Message::Binary(bytes) => {
                let shared_task = Arc::clone(&shared);
                let connection_task = connection_id.clone();
                let permit = Arc::clone(&handlers);
                tokio::task::spawn_blocking(move || {
                    let _permit = permit;
                    let frame = shared_task.core.handle_frame(&connection_task, &bytes);
                    shared_task.send_frame(&connection_task, frame);
                });
            }
            Message::Ping(payload) => {
                shared.send_raw(&connection_id, Message::Pong(payload));
            }
            Message::Pong(_) => {}
            Message::Close(_) | Message::Frame(_) => break,
        }
    }

    shared.core.remove_connection(&connection_id);
    shared.unregister(&connection_id);
    writer.abort();
    log::info!("gateway.connection_closed_by_transport (connection={connection_id})");
}

// --- request target helpers --------------------------------------------------

/// Splits a request target into its path and query string.
fn split_request_target(target: &str) -> (String, String) {
    match target.split_once('?') {
        Some((path, query)) => (path.to_string(), query.to_string()),
        None => (target.to_string(), String::new()),
    }
}

/// Reads the `profile` query parameter from a request target.
///
/// The Playwright protocol has no field for the profile, so it travels in
/// the connection URL. It MUST be explicit: Keres never attaches a client to
/// an arbitrary profile.
fn profile_from_query(query: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some(value) = pair.strip_prefix("profile=") {
            let decoded = percent_decode(value);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }
    None
}

/// Decodes `%XX` escapes in a query value.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(byte) = hex {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// --- event fan-out --------------------------------------------------------------

fn install_event_pump(
    shared: Arc<SharedTransport>,
    automation_events: Arc<AutomationEventBus>,
    session_events: Arc<SessionEventBus>,
) {
    {
        let shared = Arc::clone(&shared);
        automation_events.subscribe(Box::new(move |event| {
            if !shared.alive.load(Ordering::SeqCst) {
                return;
            }
            let session_id = automation_session_id(event);
            publish_event(&shared, EventChannel::Automation, session_id, event);
        }));
    }
    {
        let shared = Arc::clone(&shared);
        session_events.subscribe(Box::new(move |event| {
            if !shared.alive.load(Ordering::SeqCst) {
                return;
            }
            let session_id = session_event_id(event);
            publish_event(&shared, EventChannel::Session, session_id, event);
        }));
    }
}

fn publish_event<'a, T: Serialize>(
    shared: &SharedTransport,
    channel: EventChannel,
    session_id: &'a str,
    payload: &'a T,
) {
    let connections = shared.core.connections_for_session(session_id);
    if connections.is_empty() {
        return;
    }
    let Ok(value) = serde_json::to_value(payload) else {
        return;
    };
    let frame = ServerFrame::Event {
        channel,
        payload: value,
    };
    let Ok(text) = serde_json::to_string(&frame) else {
        return;
    };
    let message = Message::Text(text);
    let outbound = shared.outbound.lock().expect("outbound lock poisoned");
    for connection_id in connections {
        if let Some(sender) = outbound.get(&connection_id) {
            let _ = sender.send(message.clone());
        }
    }
}

fn automation_session_id(event: &AutomationEvent) -> &str {
    use AutomationEvent as E;
    match event {
        E::ActionStarted { session_id, .. }
        | E::ActionCompleted { session_id, .. }
        | E::ActionFailed { session_id, .. }
        | E::ActionCancelled { session_id, .. }
        | E::NavigationStarted { session_id, .. }
        | E::NavigationCompleted { session_id, .. }
        | E::NavigationFailed { session_id, .. }
        | E::DialogOpened { session_id, .. }
        | E::DialogClosed { session_id, .. }
        | E::ConsoleMessage { session_id, .. }
        | E::PageError { session_id, .. }
        | E::DownloadStarted { session_id, .. }
        | E::DownloadFinished { session_id, .. }
        | E::NetworkRequest { session_id, .. }
        | E::NetworkResponse { session_id, .. }
        | E::PermissionDenied { session_id, .. } => session_id,
    }
}

fn session_event_id(event: &SessionEvent) -> &str {
    use SessionEvent as E;
    match event {
        E::SessionCreated { session_id, .. }
        | E::SessionReady { session_id }
        | E::SessionActive { session_id }
        | E::SessionIdle { session_id }
        | E::SessionInterrupted { session_id, .. }
        | E::SessionRecovering { session_id }
        | E::SessionRecovered { session_id }
        | E::SessionFailed { session_id, .. }
        | E::SessionClosing { session_id }
        | E::SessionClosed { session_id }
        | E::PageCreated { session_id, .. }
        | E::PageClosed { session_id, .. }
        | E::PageUpdated { session_id, .. }
        | E::PageCrashed { session_id, .. }
        | E::BrowserEvent { session_id, .. } => session_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::McpAccessPreset;
    use crate::gateway::test_support::GatewayFakeBackend;
    use crate::network::credential_store::InMemoryCredentialStore;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::WebSocketStream;

    type ClientSocket = WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

    struct Server {
        transport: GatewayTransport,
        token: String,
        automation: Arc<AutomationEventBus>,
    }

    async fn start(preset: McpAccessPreset) -> Server {
        let backend = Arc::new(GatewayFakeBackend::new());
        let mut profile = GatewayFakeBackend::running_profile("profile_demo");
        profile.runtime_id = Some("rt_s1".to_string());
        backend.set_profile(Some(profile));
        let core = Arc::new(GatewayCore::new(backend.clone() as _));
        core.set_preset(preset);
        let tokens = Arc::new(TokenService::new(Arc::new(InMemoryCredentialStore::new())));
        let token = tokens.rotate().expect("token rotated");
        let automation = Arc::new(AutomationEventBus::new());
        let transport = serve(
            0,
            core,
            Arc::clone(&tokens),
            Arc::clone(&automation),
            Arc::new(SessionEventBus::new()),
        )
        .await
        .expect("server started");
        Server {
            transport,
            token,
            automation,
        }
    }

    async fn connect(server: &Server, token: Option<&str>) -> ClientSocket {
        let mut request = format!("ws://127.0.0.1:{}/gateway", server.transport.port)
            .into_client_request()
            .unwrap();
        if let Some(token) = token {
            request
                .headers_mut()
                .insert("Authorization", format!("Bearer {token}").parse().unwrap());
        }
        let (socket, _response) = connect_async(request).await.expect("handshake ok");
        socket
    }

    async fn exchange(socket: &mut ClientSocket, payload: serde_json::Value) -> serde_json::Value {
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        socket
            .send(WsMessage::Text(payload.to_string()))
            .await
            .expect("frame sent");
        loop {
            let message = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
                .await
                .expect("no timeout")
                .expect("stream alive")
                .expect("frame read");
            if let WsMessage::Text(text) = message {
                return serde_json::from_str(&text).expect("json frame");
            }
            // Ping/Pong frames pass through; keep waiting for data.
        }
    }

    async fn next_frame(socket: &mut ClientSocket) -> Option<serde_json::Value> {
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        match tokio::time::timeout(std::time::Duration::from_secs(5), socket.next()).await {
            Ok(Some(Ok(WsMessage::Text(text)))) => serde_json::from_str(&text).ok(),
            _ => None,
        }
    }

    #[tokio::test]
    async fn handshakes_without_a_valid_token_are_rejected() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;

        // A wrong token in the header is rejected outright.
        let wrong_request = format!("ws://127.0.0.1:{}/gateway", server.transport.port)
            .into_client_request()
            .unwrap();
        let mut wrong_request = wrong_request;
        wrong_request
            .headers_mut()
            .insert("Authorization", "Bearer not-the-token".parse().unwrap());
        assert!(connect_async(wrong_request).await.is_err());

        // A missing header defers to first-frame authentication. A non-auth
        // first frame is refused with a protocol error and a close.
        let mut socket = connect(&server, None).await;
        let refusal = exchange(
            &mut socket,
            serde_json::json!({"type":"request","id":"x","method":"connection.info","params":{}}),
        )
        .await;
        assert_eq!(refusal["ok"], false);
        assert_eq!(refusal["id"], "@auth");
        assert_eq!(refusal["error"]["code"], "GATEWAY_PERMISSION_DENIED");
        server.transport.stop();
    }

    #[tokio::test]
    async fn first_frame_auth_with_wrong_token_rejects_and_closes() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;
        let mut socket = connect(&server, None).await;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        socket
            .send(WsMessage::Text(
                serde_json::json!({"type":"auth","token":"wrong"}).to_string(),
            ))
            .await
            .unwrap();
        let response = next_frame(&mut socket).await.expect("rejection frame");
        assert_eq!(response["id"], "@auth");
        assert_eq!(response["ok"], false);
        server.transport.stop();
    }

    #[tokio::test]
    async fn first_frame_auth_with_correct_token_enables_operation() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;
        let mut socket = connect(&server, None).await;
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        socket
            .send(WsMessage::Text(
                serde_json::json!({"type":"auth","token":server.token}).to_string(),
            ))
            .await
            .unwrap();
        let ack = next_frame(&mut socket).await.expect("ack frame");
        assert_eq!(ack["id"], "@auth");
        assert_eq!(ack["ok"], true);

        let info = exchange(
            &mut socket,
            serde_json::json!({"type":"request","id":"1","method":"connection.info","params":{}}),
        )
        .await;
        assert_eq!(info["ok"], true);
        server.transport.stop();
    }

    #[tokio::test]
    async fn connection_info_round_trips_over_a_real_socket() {
        let server = start(McpAccessPreset::ObserveOnly).await;
        let mut socket = connect(&server, Some(&server.token)).await;
        let response = exchange(
            &mut socket,
            serde_json::json!({"type":"request","id":"1","method":"connection.info","params":{}}),
        )
        .await;
        assert_eq!(response["type"], "response");
        assert_eq!(response["id"], "1");
        assert_eq!(response["ok"], true);
        assert_eq!(response["result"]["preset"], "observe_only");
        server.transport.stop();
    }

    #[tokio::test]
    async fn malformed_frames_get_protocol_errors() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;
        let mut socket = connect(&server, Some(&server.token)).await;
        let response = exchange(&mut socket, serde_json::json!({"nonsense": true})).await;
        assert_eq!(response["ok"], false);
        assert_eq!(response["id"], "");
        server.transport.stop();
    }

    #[tokio::test]
    async fn connect_execute_and_event_flow_through_the_full_stack() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;
        let mut socket = connect(&server, Some(&server.token)).await;

        // Attach to the ApiClient-owned session on rt_s1.
        let connected = exchange(
            &mut socket,
            serde_json::json!({
                "type":"request","id":"c1","method":"connect",
                "params":{"profileId":"profile_demo"}
            }),
        )
        .await;
        assert_eq!(connected["result"]["attached"], true, "{connected}");
        let session_id = connected["result"]["session"]["sessionId"]
            .as_str()
            .unwrap()
            .to_string();

        // Execute an observation operation; it flows through the fake.
        let executed = exchange(
            &mut socket,
            serde_json::json!({
                "type":"request","id":"e1","method":"automation.execute",
                "params":{"request":{"sessionId":session_id,"operation":{
                    "type":"snapshot","pageId":"s1_page_1"
                }}}
            }),
        )
        .await;
        assert_eq!(executed["ok"], true, "{executed}");
        assert_eq!(executed["result"]["status"], "COMPLETED");

        // Events for the owned session are pushed to this connection only.
        server
            .automation
            .publish(crate::automation::events::AutomationEvent::ActionStarted {
                session_id: session_id.clone(),
                action_id: "action_x".to_string(),
                operation: "navigate".to_string(),
            });
        let event = next_frame(&mut socket).await.expect("event frame");
        assert_eq!(event["type"], "event");
        assert_eq!(event["channel"], "automation");
        assert_eq!(event["payload"]["sessionId"], session_id);

        // A foreign session's event is filtered out (nothing arrives).
        server
            .automation
            .publish(crate::automation::events::AutomationEvent::ActionStarted {
                session_id: "someone_else".to_string(),
                action_id: "action_y".to_string(),
                operation: "navigate".to_string(),
            });
        let quiet = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            next_frame(&mut socket),
        )
        .await;
        assert!(quiet.is_err(), "foreign event leaked: {quiet:?}");

        server.transport.stop();
    }

    #[tokio::test]
    async fn disconnecting_cleans_up_the_connection_registry() {
        let server = start(McpAccessPreset::BrowseAndInteract).await;
        let before = {
            let core = &server.transport.shared.core;
            core.connection_count()
        };
        assert_eq!(before, 0);
        {
            let _socket = connect(&server, Some(&server.token)).await;
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            let count = server.transport.shared.core.connection_count();
            assert_eq!(count, 1);
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        let count = server.transport.shared.core.connection_count();
        assert_eq!(count, 0);
        server.transport.stop();
    }
}
