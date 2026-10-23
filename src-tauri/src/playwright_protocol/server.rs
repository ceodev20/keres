//! The WebSocket transport for the Playwright protocol server (Stage 12B).
//!
//! The transport is deliberately thin: it frames JSON messages, hands them to
//! the dispatcher, and writes the answers back. Authorization, lifecycle, and
//! governance are inherited from the Automation Gateway (the same bearer
//! token, the same access preset, the same loopback-only bind), so the
//! Playwright surface can never be a weaker door than the Keres-native one.

use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use crate::config::McpAccessPreset;
use crate::mcp::backend::ToolBackend;
use crate::playwright_protocol::dispatch::Dispatcher;
use crate::playwright_protocol::envelope::ClientMessage;

/// Handles one accepted Playwright-protocol connection.
pub async fn serve_connection(
    socket: WebSocketStream<TcpStream>,
    backend: Arc<dyn ToolBackend>,
    preset: McpAccessPreset,
    connection_id: String,
    profile_id: Option<String>,
) {
    let dispatcher = Arc::new(Dispatcher::new(
        backend,
        preset,
        connection_id.clone(),
        profile_id,
    ));
    let (mut sink, mut source) = socket.split();

    while let Some(message) = source.next().await {
        let message = match message {
            Ok(message) => message,
            Err(error) => {
                log::debug!("playwright_protocol.read_error ({error})");
                break;
            }
        };
        match message {
            Message::Text(text) => {
                let dispatcher = Arc::clone(&dispatcher);
                // Dispatching runs browser automation, which blocks; keep it
                // off the reactor thread.
                let answers = match tokio::task::spawn_blocking(move || {
                    handle_text(&dispatcher, &text)
                })
                .await
                {
                    Ok(answers) => answers,
                    Err(error) => {
                        log::warn!("playwright_protocol.dispatch_panicked ({error})");
                        continue;
                    }
                };
                for answer in answers {
                    if sink.send(Message::Text(answer.to_string())).await.is_err() {
                        return;
                    }
                }
            }
            Message::Binary(bytes) => {
                let dispatcher = Arc::clone(&dispatcher);
                let answers =
                    match tokio::task::spawn_blocking(move || handle_bytes(&dispatcher, &bytes))
                        .await
                    {
                        Ok(answers) => answers,
                        Err(error) => {
                            log::warn!("playwright_protocol.dispatch_panicked ({error})");
                            continue;
                        }
                    };
                for answer in answers {
                    if sink.send(Message::Text(answer.to_string())).await.is_err() {
                        return;
                    }
                }
            }
            Message::Ping(payload) => {
                if sink.send(Message::Pong(payload)).await.is_err() {
                    return;
                }
            }
            Message::Pong(_) => {}
            Message::Close(_) | Message::Frame(_) => break,
        }
    }
    log::info!("playwright_protocol.connection_closed (connection={connection_id})");
}

/// Parses and dispatches one text frame.
fn handle_text(dispatcher: &Dispatcher, text: &str) -> Vec<Value> {
    let message: ClientMessage = match serde_json::from_str(text) {
        Ok(message) => message,
        Err(error) => {
            log::warn!("playwright_protocol.invalid_message ({error})");
            return Vec::new();
        }
    };
    dispatch(dispatcher, message)
}

/// Parses and dispatches one binary frame.
fn handle_bytes(dispatcher: &Dispatcher, bytes: &[u8]) -> Vec<Value> {
    let message: ClientMessage = match serde_json::from_slice(bytes) {
        Ok(message) => message,
        Err(error) => {
            log::warn!("playwright_protocol.invalid_message ({error})");
            return Vec::new();
        }
    };
    dispatch(dispatcher, message)
}

/// Dispatches one parsed message and renders the answers.
fn dispatch(dispatcher: &Dispatcher, message: ClientMessage) -> Vec<Value> {
    dispatcher
        .handle(message)
        .iter()
        .map(|answer| answer.to_json())
        .collect()
}
