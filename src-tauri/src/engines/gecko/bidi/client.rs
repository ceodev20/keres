//! Minimal WebSocket BiDi client.
//!
//! Stage 5 uses BiDi for status only: connect to the browser's `/session`
//! endpoint, exchange a few commands, and close. No persistent session is
//! kept. Full automation arrives in a later stage, so this client stays
//! deliberately small.
//!
//! Commands are sent one at a time and their response awaited before the next
//! command is sent. Flooding the socket can cause Firefox to drop in-flight
//! messages, and a BiDi session implicitly ends when the connection closes.

use std::collections::VecDeque;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

use crate::errors::KeresError;

const BIDI_RESPONSE_TIMEOUT: Duration = Duration::from_secs(10);

/// Sends BiDi commands over one short-lived connection and returns the
/// responses in command order. Commands must carry distinct numeric `id`
/// fields (1-based). A BiDi `error`-typed response for any command fails the
/// whole call with `ENGINE_BIDI_SESSION_FAILED`.
pub async fn run_commands(
    ws_url: &str,
    commands: Vec<serde_json::Value>,
) -> Result<Vec<serde_json::Value>, KeresError> {
    let (socket, _) = connect_async(ws_url)
        .await
        .map_err(|error| KeresError::engine_bidi_connect_failed(format!("{error}")))?;
    let (mut sink, mut stream) = socket.split();

    let mut responses = Vec::with_capacity(commands.len());
    for command in commands {
        let id = command
            .get("id")
            .and_then(|value| value.as_u64())
            .unwrap_or(0);
        sink.send(Message::Text(command.to_string()))
            .await
            .map_err(|error| KeresError::engine_bidi_connect_failed(format!("{error}")))?;

        let response = await_response(&mut stream, id).await?;
        if response.get("type").and_then(|t| t.as_str()) == Some("error") {
            return Err(KeresError::engine_bidi_session_failed(format!(
                "command {id} failed: {}",
                response.get("error").unwrap_or(&serde_json::Value::Null)
            )));
        }
        responses.push(response);
    }
    Ok(responses)
}

/// Reads frames until a response with the expected `id` arrives, ignoring
/// events. Interleaved event messages can arrive between responses, so they
/// are skipped rather than treated as failures.
async fn await_response(
    stream: &mut (impl futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>>
              + Unpin),
    expected_id: u64,
) -> Result<serde_json::Value, KeresError> {
    let deadline = std::time::Instant::now() + BIDI_RESPONSE_TIMEOUT;
    let mut queue: VecDeque<serde_json::Value> = VecDeque::new();
    loop {
        if let Some(candidate) = queue.pop_front() {
            if candidate.get("id").and_then(|id| id.as_u64()) == Some(expected_id) {
                return Ok(candidate);
            }
            continue;
        }
        if std::time::Instant::now() >= deadline {
            return Err(KeresError::engine_bidi_response_timeout());
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match tokio::time::timeout(remaining, stream.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
                    continue;
                };
                if value.get("id").and_then(|id| id.as_u64()) == Some(expected_id) {
                    return Ok(value);
                }
                queue.push_back(value);
            }
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(error))) => {
                return Err(KeresError::engine_bidi_connect_failed(format!("{error}")));
            }
            Ok(None) => {
                return Err(KeresError::engine_bidi_connect_failed(
                    "connection closed by the browser before the response arrived",
                ));
            }
            Err(_) => return Err(KeresError::engine_bidi_response_timeout()),
        }
    }
}
