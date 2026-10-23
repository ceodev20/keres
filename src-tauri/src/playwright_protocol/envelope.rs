//! The Playwright wire-protocol envelope (Stage 12B).
//!
//! Keres speaks Playwright's own client/server protocol so that stock
//! `playwright`, `playwright-core`, `playwright-python`, `playwright-java` and
//! `playwright-dotnet` clients can drive a Keres browser without a Keres
//! specific SDK. The protocol is defined by Playwright's Apache-2.0
//! `packages/protocol/spec/*.yml`; this module implements the envelope only.
//!
//! ```text
//! client → server   { id, guid, method, params, metadata? }
//! server → client   { id, result } | { id, error, errorDetails?, log? }
//! server → client   { guid, method, params }            (event)
//! server → client   { guid, method: "__create__", params: { type, guid, initializer } }
//! server → client   { guid, method: "__dispose__", params: { reason } }
//! client → server   { guid, method: "__abort__", params: { id, reason } }
//! ```
//!
//! `guid` addresses the target channel; the empty string addresses the Root
//! channel, which is how `Root.initialize` is expressed.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Metadata Playwright attaches to every command. Purely advisory: Keres uses
/// `timeout` as the client-side deadline hint and ignores the rest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<f64>,
}

/// A command received from a Playwright client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientMessage {
    /// Correlation id of the call. Absent for fire-and-forget messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Target channel guid. The empty string addresses the Root channel.
    #[serde(default)]
    pub guid: String,
    /// Command name, e.g. `initialize`, `click`, `__abort__`.
    pub method: String,
    /// Command parameters. Always an object on the wire.
    #[serde(default)]
    pub params: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<CommandMetadata>,
}

impl ClientMessage {
    /// Reads a parameter as an object. Playwright always sends objects, but a
    /// malformed client must not be able to panic the server.
    pub fn params_object(&self) -> Value {
        match &self.params {
            Value::Object(_) => self.params.clone(),
            Value::Null => json!({}),
            other => json!({ "value": other }),
        }
    }
}

/// The error payload Playwright's client expects. `error.error.message` is
/// what surfaces to the user's script; `errorDetails` carries the structured
/// Keres code so a client can branch on it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerializedError {
    pub error: ErrorBody,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

/// The inner `{ message, name, stack }` body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub message: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl SerializedError {
    pub fn new(message: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            error: ErrorBody {
                message: message.into(),
                name: name.into(),
                stack: None,
                code: None,
            },
            value: None,
        }
    }

    /// Attaches the structured Keres error code so a client can branch on it
    /// without parsing the human message.
    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.error.code = Some(code.into());
        self
    }
}

/// A message the server sends to a client.
#[derive(Debug, Clone)]
pub enum ServerMessage {
    /// A successful reply to a command.
    Response { id: String, result: Value },
    /// A failed reply to a command.
    Error {
        id: String,
        error: SerializedError,
        error_details: Option<Value>,
    },
    /// An event emitted by a channel.
    Event {
        guid: String,
        method: String,
        params: Value,
    },
    /// The creation of a child channel.
    Create {
        parent_guid: String,
        channel_type: String,
        guid: String,
        initializer: Value,
    },
    /// The disposal of a channel.
    Dispose {
        guid: String,
        reason: Option<String>,
    },
    /// The re-parenting of a channel.
    ///
    /// Playwright's client validates a parent's initializer against the
    /// channels it already knows, so a child must exist before its parent is
    /// created. The server therefore creates children under a temporary
    /// parent and then adopts them into their real one.
    Adopt { parent_guid: String, guid: String },
}

impl ServerMessage {
    /// Renders the message in the exact shape Playwright's client parses.
    pub fn to_json(&self) -> Value {
        match self {
            ServerMessage::Response { id, result } => json!({ "id": id, "result": result }),
            ServerMessage::Error {
                id,
                error,
                error_details,
            } => {
                let mut payload = json!({ "id": id, "error": error });
                if let Some(details) = error_details {
                    payload["errorDetails"] = details.clone();
                }
                payload
            }
            ServerMessage::Event {
                guid,
                method,
                params,
            } => json!({ "guid": guid, "method": method, "params": params }),
            ServerMessage::Create {
                parent_guid,
                channel_type,
                guid,
                initializer,
            } => json!({
                "guid": parent_guid,
                "method": "__create__",
                "params": { "type": channel_type, "guid": guid, "initializer": initializer },
            }),
            ServerMessage::Dispose { guid, reason } => json!({
                "guid": guid,
                "method": "__dispose__",
                "params": { "reason": reason.clone().unwrap_or_else(|| "gc".to_string()) },
            }),
            ServerMessage::Adopt { parent_guid, guid } => json!({
                "guid": parent_guid,
                "method": "__adopt__",
                "params": { "guid": guid },
            }),
        }
    }
}

/// Generates a Playwright-shaped call id (`<letters>@<counter>`).
///
/// The client correlates replies by this id, so it only has to be unique
/// within a connection; the shape is kept identical to Playwright's so that
/// server-side logs and traces read the same.
pub fn next_call_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let letters = ['a', 'b', 'c', 'd'];
    let mut suffix = String::new();
    let mut value = n;
    for _ in 0..4 {
        suffix.push(letters[(value % 4) as usize]);
        value /= 4;
    }
    format!("{suffix}@{n}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_message_accepts_the_root_addressing_form() {
        let raw = r#"{"id":"ab3f@1","guid":"","method":"initialize","params":{"sdkLanguage":"javascript"}}"#;
        let message: ClientMessage = serde_json::from_str(raw).expect("parses");
        assert_eq!(message.guid, "");
        assert_eq!(message.method, "initialize");
        assert_eq!(message.params["sdkLanguage"], "javascript");
        assert!(message.metadata.is_none());
    }

    #[test]
    fn client_message_tolerates_missing_params_and_metadata() {
        let message: ClientMessage =
            serde_json::from_str(r#"{"id":"x@1","guid":"g","method":"click"}"#).expect("parses");
        assert_eq!(message.params, Value::Null);
        assert_eq!(message.params_object(), json!({}));
    }

    #[test]
    fn response_carries_the_result_verbatim() {
        let message = ServerMessage::Response {
            id: "ab3f@1".to_string(),
            result: json!({ "playwright": { "guid": "pw" } }),
        };
        assert_eq!(
            message.to_json(),
            json!({ "id": "ab3f@1", "result": { "playwright": { "guid": "pw" } } })
        );
    }

    #[test]
    fn error_reply_matches_the_shape_the_client_parses() {
        let message = ServerMessage::Error {
            id: "ab3f@1".to_string(),
            error: SerializedError::new("boom", "Error").with_code("ACTION_FAILED"),
            error_details: Some(json!({ "code": "ACTION_FAILED" })),
        };
        let json = message.to_json();
        assert_eq!(json["id"], "ab3f@1");
        assert_eq!(json["error"]["error"]["message"], "boom");
        assert_eq!(json["error"]["error"]["name"], "Error");
        assert_eq!(json["error"]["error"]["code"], "ACTION_FAILED");
        assert_eq!(json["errorDetails"]["code"], "ACTION_FAILED");
    }

    #[test]
    fn create_message_addresses_the_parent_channel() {
        let message = ServerMessage::Create {
            parent_guid: String::new(),
            channel_type: "Playwright".to_string(),
            guid: "pw".to_string(),
            initializer: json!({ "chromium": { "guid": "bt" } }),
        };
        let json = message.to_json();
        assert_eq!(json["guid"], "");
        assert_eq!(json["method"], "__create__");
        assert_eq!(json["params"]["type"], "Playwright");
        assert_eq!(json["params"]["guid"], "pw");
        assert_eq!(json["params"]["initializer"]["chromium"]["guid"], "bt");
    }

    #[test]
    fn event_message_addresses_the_emitting_channel() {
        let message = ServerMessage::Event {
            guid: "page-1".to_string(),
            method: "close".to_string(),
            params: json!({}),
        };
        assert_eq!(
            message.to_json(),
            json!({ "guid": "page-1", "method": "close", "params": {} })
        );
    }

    #[test]
    fn call_ids_are_unique_and_shaped_like_playwrights() {
        let first = next_call_id();
        let second = next_call_id();
        assert_ne!(first, second);
        assert!(first.contains('@'));
        assert!(first
            .split('@')
            .next()
            .unwrap()
            .chars()
            .all(|c| c.is_ascii_lowercase()));
    }
}
