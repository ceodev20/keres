//! Persistent WebSocket protocol client shared by the CDP and BiDi session
//! adapters (Stage 9).
//!
//! A [`ProtocolClient`] owns one long-lived browser-protocol connection. A
//! background task reads the socket continuously so command responses and
//! events are never lost to a full TCP buffer, routes responses back to the
//! waiting caller by command id, and forwards events to a broadcast channel the
//! session layer subscribes to.
//!
//! Commands are sent one at a time and their response awaited before the next
//! is issued. This matches BiDi's requirement (Firefox closes the connection if
//! commands are flooded; see `docs/protocols/BIDI.md`) and is harmless for CDP.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, WebSocketStream};

use crate::errors::KeresError;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(60);
const COMMAND_QUEUE_CAPACITY: usize = 64;
const EVENT_CHANNEL_CAPACITY: usize = 256;

static COMMAND_ID: AtomicU64 = AtomicU64::new(1);

enum ClientMessage {
    Command(Command),
    Shutdown,
}

struct Command {
    id: u64,
    payload: serde_json::Value,
    reply: oneshot::Sender<Result<serde_json::Value, KeresError>>,
}

/// A live protocol connection. Cheap to clone; the underlying connection is
/// shared and torn down when the last reference and the command sender drop.
pub struct ProtocolClient {
    tx: mpsc::Sender<ClientMessage>,
    events: broadcast::Sender<serde_json::Value>,
    #[allow(dead_code)]
    closed: watch::Receiver<bool>,
    protocol: &'static str,
}

impl ProtocolClient {
    /// Opens a WebSocket to `ws_url` and starts the background reader/writer
    /// task. `protocol` ("cdp" | "bidi") selects the error vocabulary.
    pub async fn connect(
        ws_url: &str,
        protocol: &'static str,
    ) -> Result<Arc<ProtocolClient>, KeresError> {
        let socket = connect_async(ws_url)
            .await
            .map(|(socket, _)| socket)
            .map_err(|error| match protocol {
                "cdp" => KeresError::engine_cdp_connect_failed(format!("{error}")),
                _ => KeresError::engine_bidi_connect_failed(format!("{error}")),
            })?;
        let (tx, rx) = mpsc::channel::<ClientMessage>(COMMAND_QUEUE_CAPACITY);
        let (events_tx, _) = broadcast::channel::<serde_json::Value>(EVENT_CHANNEL_CAPACITY);
        let (closed_tx, closed_rx) = watch::channel(false);
        tauri::async_runtime::spawn(client_task(
            socket,
            rx,
            events_tx.clone(),
            closed_tx,
            protocol,
        ));
        Ok(Arc::new(ProtocolClient {
            tx,
            events: events_tx,
            closed: closed_rx,
            protocol,
        }))
    }

    /// Sends one command and blocks (on the calling thread) for its response.
    /// Returns the `result` object when the browser answers a command; on a
    /// protocol error response it returns a structured error. Meant to be
    /// called from blocking work (e.g. `spawn_blocking`), never from within an
    /// async runtime task.
    pub fn command(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, KeresError> {
        let id = COMMAND_ID.fetch_add(1, Ordering::Relaxed);
        let payload = serde_json::json!({ "id": id, "method": method, "params": params });
        self.send_command(id, payload)
    }

    /// Sends a command scoped to a CDP flattened session (`sessionId` in the
    /// top-level envelope). Required for page-level automation over the
    /// browser-level connection (Stage 10): commands for a specific target are
    /// dispatched through `Target.attachToTarget`'s session id.
    pub fn command_with_session(
        &self,
        method: &str,
        params: serde_json::Value,
        session_id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        let id = COMMAND_ID.fetch_add(1, Ordering::Relaxed);
        let payload = serde_json::json!({
            "id": id,
            "method": method,
            "params": params,
            "sessionId": session_id
        });
        self.send_command(id, payload)
    }

    fn send_command(
        &self,
        id: u64,
        payload: serde_json::Value,
    ) -> Result<serde_json::Value, KeresError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        let message = ClientMessage::Command(Command {
            id,
            payload,
            reply: reply_tx,
        });
        // Never block forever here: a wedged socket task (browser stopped
        // reading but never closed the connection) fills the bounded queue,
        // and a blocking send would hang every automation caller forever —
        // the "whole app hooks" failure. A full queue means the task is
        // wedged, so fail fast and loud instead.
        self.tx
            .try_send(message)
            .map_err(|_| self.connection_closed())?;

        match tauri::async_runtime::block_on(async {
            tokio::time::timeout(COMMAND_TIMEOUT, reply_rx).await
        }) {
            Ok(Ok(Ok(value))) => self.check_response(value),
            Ok(Ok(Err(error))) => Err(error),
            Ok(Err(_)) => Err(self.response_timeout()),
            Err(_) => Err(self.response_timeout()),
        }
    }

    /// Subscribes to protocol events (messages without a command id).
    pub fn subscribe_events(&self) -> broadcast::Receiver<serde_json::Value> {
        self.events.subscribe()
    }

    /// Closes the connection gracefully. Idempotent. Never blocks: on a
    /// wedged task the queue may be full, and teardown (profile stop,
    /// session close) must not hook behind it.
    pub fn close(&self) {
        let _ = self.tx.try_send(ClientMessage::Shutdown);
    }

    fn check_response(&self, value: serde_json::Value) -> Result<serde_json::Value, KeresError> {
        // BiDi error responses are typed `{"type":"error",...}`; CDP error
        // responses carry `{"error":{...}}`.
        if value.get("type").and_then(|v| v.as_str()) == Some("error") {
            let message = value
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("protocol command failed");
            return Err(self.protocol_error(message));
        }
        if let Some(error) = value.get("error") {
            if !error.is_null() {
                let message = error
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("protocol command failed");
                return Err(self.protocol_error(message));
            }
        }
        Ok(value
            .get("result")
            .cloned()
            .unwrap_or(serde_json::Value::Object(serde_json::Map::new())))
    }

    fn protocol_error(&self, message: &str) -> KeresError {
        match self.protocol {
            "cdp" => KeresError::engine_cdp_connect_failed(message),
            _ => KeresError::engine_bidi_session_failed(message),
        }
    }

    fn connection_closed(&self) -> KeresError {
        match self.protocol {
            "cdp" => KeresError::engine_cdp_connect_failed("the session connection is closed"),
            _ => KeresError::engine_bidi_connect_failed("the session connection is closed"),
        }
    }

    fn response_timeout(&self) -> KeresError {
        match self.protocol {
            "cdp" => KeresError::engine_cdp_response_timeout(),
            _ => KeresError::engine_bidi_response_timeout(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn client_task<S>(
    mut socket: WebSocketStream<S>,
    mut rx: mpsc::Receiver<ClientMessage>,
    events: broadcast::Sender<serde_json::Value>,
    closed: watch::Sender<bool>,
    protocol: &'static str,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut pending: HashMap<u64, oneshot::Sender<Result<serde_json::Value, KeresError>>> =
        HashMap::new();
    loop {
        tokio::select! {
            maybe = rx.recv() => {
                match maybe {
                    Some(ClientMessage::Command(command)) => {
                        pending.insert(command.id, command.reply);
                        let text = command.payload.to_string();
                        // A socket that accepts nothing (wedged browser, full
                        // kernel buffers) must not park the task forever: every
                        // queued command would hang to its timeout and every
                        // new caller would pile behind them. Bound the write;
                        // on expiry shut down so pending callers resolve now.
                        let send = tokio::time::timeout(
                            Duration::from_secs(10),
                            socket.send(Message::Text(text)),
                        )
                        .await;
                        let failed = !matches!(send, Ok(Ok(())));
                        if failed {
                            shutdown(&closed, protocol, pending);
                            return;
                        }
                    }
                    Some(ClientMessage::Shutdown) | None => {
                        // Send a graceful WebSocket Close frame so the browser
                        // ends the session deterministically. For BiDi the
                        // session is bound to its connection; dropping the
                        // socket without a close frame can leave Firefox
                        // reporting the session still active, so a later
                        // `session.new` fails with "Maximum number of active
                        // sessions".
                        let _ = tokio::time::timeout(
                            Duration::from_millis(500),
                            socket.close(None),
                        )
                        .await;
                        shutdown(&closed, protocol, pending);
                        return;
                    }
                }
            }
            maybe = socket.next() => {
                match maybe {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            route_message(value, &mut pending, &events);
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                        shutdown(&closed, protocol, pending);
                        return;
                    }
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

fn route_message(
    value: serde_json::Value,
    pending: &mut HashMap<u64, oneshot::Sender<Result<serde_json::Value, KeresError>>>,
    events: &broadcast::Sender<serde_json::Value>,
) {
    if let Some(id) = value.get("id").and_then(|v| v.as_u64()) {
        if let Some(reply) = pending.remove(&id) {
            let _ = reply.send(Ok(value));
        }
        return;
    }
    if value.get("method").is_some() || value.get("type").is_some() {
        let _ = events.send(value);
    }
}

fn shutdown(
    closed: &watch::Sender<bool>,
    protocol: &'static str,
    pending: HashMap<u64, oneshot::Sender<Result<serde_json::Value, KeresError>>>,
) {
    let _ = closed.send(true);
    for (_, reply) in pending {
        let error = match protocol {
            "cdp" => KeresError::engine_cdp_connect_failed("the session connection was closed"),
            _ => KeresError::engine_bidi_connect_failed("the session connection was closed"),
        };
        let _ = reply.send(Err(error));
    }
}
