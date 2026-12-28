//! JSON-RPC 2.0 and MCP protocol types.
//!
//! Hand-rolled per the confirmed Stage 11 decision (zero new dependencies).
//! Only the surface Keres actually serves is modeled: `initialize`,
//! `tools/list`, `tools/call`, `ping`, and graceful handling of notifications.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A JSON-RPC 2.0 request. `id` is absent for notifications; `params` may be
/// omitted for parameterless methods (`ping`).
#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    #[serde(default = "default_jsonrpc")]
    #[allow(dead_code)] // parsed for spec conformance; version is transport-agnostic here
    pub jsonrpc: String,
    #[serde(default)]
    pub id: Option<RequestId>,
    pub method: String,
    #[serde(default)]
    pub params: Option<Value>,
}

fn default_jsonrpc() -> String {
    "2.0".to_string()
}

impl JsonRpcRequest {
    /// Notifications carry no id and expect no response.
    pub fn is_notification(&self) -> bool {
        self.id.is_none()
    }

    pub fn params(&self) -> Value {
        self.params.clone().unwrap_or(Value::Null)
    }
}

/// JSON-RPC id: number or string (never both, never fractional).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RequestId {
    Number(i64),
    String(String),
}

impl RequestId {
    pub fn to_value(&self) -> Value {
        match self {
            RequestId::Number(n) => Value::from(*n),
            RequestId::String(s) => Value::from(s.as_str()),
        }
    }
}

/// Standard JSON-RPC error codes plus the MCP extension range used by Keres.
pub mod error_codes {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL_ERROR: i64 = -32603;
    /// Keres extension codes (-32000 .. -32099 are reserved for
    /// implementations). Values are stable API surface; do not renumber.
    pub const PERMISSION_DENIED: i64 = -32001;
    pub const CAPABILITY_UNSUPPORTED: i64 = -32002;
    /// Reserved for the Human-in-the-Loop architecture (Stage 23).
    #[allow(dead_code)]
    pub const APPROVAL_REQUIRED: i64 = -32003;
    pub const SERVER_BUSY: i64 = -32004;
    pub const RESOURCE_NOT_FOUND: i64 = -32005;
    pub const CONFLICT: i64 = -32006;
    pub const INVALID_STATE: i64 = -32007;
    pub const CANCELLED: i64 = -32008;
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    pub fn success(id: &Value, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id: id.clone(),
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(id: &Value, error: JsonRpcError) -> Self {
        Self {
            jsonrpc: "2.0",
            id: id.clone(),
            result: None,
            error: Some(error),
        }
    }
}

// --- MCP lifecycle types -----------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeParams {
    pub protocol_version: String,
    #[serde(default)]
    #[allow(dead_code)] // accepted per spec; Keres does not consume client capabilities yet
    pub capabilities: Value,
    #[serde(default)]
    pub client_info: Option<ClientInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub name: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub name: &'static str,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsCapability {
    #[serde(rename = "listChanged")]
    pub list_changed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCapabilities {
    pub tools: ToolsCapability,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitializeResult {
    pub protocol_version: String,
    pub capabilities: ServerCapabilities,
    pub server_info: ServerInfo,
    /// Instructions shown to connecting agents. Describes capability, never
    /// makes detection-avoidance claims (AGENTS.md §4).
    pub instructions: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsCallParams {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentType {
    Text,
    Image,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentBlock {
    #[serde(rename = "type")]
    pub kind: ContentType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}

impl ContentBlock {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: ContentType::Text,
            text: Some(text.into()),
            data: None,
            mime_type: None,
        }
    }

    pub fn image(base64: impl Into<String>, mime: impl Into<String>) -> Self {
        Self {
            kind: ContentType::Image,
            text: None,
            data: Some(base64.into()),
            mime_type: Some(mime.into()),
        }
    }
}

/// Result of a successful tool invocation. Execution failures use
/// `is_error: true` with an explanatory text block (MCP convention); only
/// protocol-level failures produce JSON-RPC errors.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallResult {
    pub content: Vec<ContentBlock>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_error: bool,
}

impl ToolCallResult {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            content: vec![ContentBlock::text(text)],
            is_error: false,
        }
    }

    pub fn structured(value: &Value) -> Self {
        // Compact single-line JSON keeps agent context usage low while
        // remaining fully machine-readable.
        let serialized = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
        Self::text(serialized)
    }

    /// Execution-failure result. Reserved for consumers that prefer
    /// `isError`-style reporting over JSON-RPC errors (Playwright adapter).
    #[allow(dead_code)]
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            content: vec![ContentBlock::text(message)],
            is_error: true,
        }
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({ "isError": true }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_request_with_numeric_id() {
        let request: JsonRpcRequest =
            serde_json::from_str(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).unwrap();
        assert_eq!(request.id, Some(RequestId::Number(1)));
        assert!(!request.is_notification());
        assert_eq!(request.params(), Value::Null);
    }

    #[test]
    fn parses_notification_without_id() {
        let request: JsonRpcRequest =
            serde_json::from_str(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .unwrap();
        assert!(request.is_notification());
    }

    #[test]
    fn rejects_batch_requests_by_failing_object_parse() {
        // A JSON array is not a valid single request; the server must reject
        // it rather than silently picking one semantics.
        assert!(serde_json::from_str::<JsonRpcRequest>("[]").is_err());
    }

    #[test]
    fn response_omits_absent_sides() {
        let success = JsonRpcResponse::success(&Value::from(1), serde_json::json!({"ok": true}));
        let rendered = serde_json::to_string(&success).unwrap();
        assert!(!rendered.contains("error"));
        let failure = JsonRpcResponse::failure(
            &Value::from(2),
            JsonRpcError::new(error_codes::METHOD_NOT_FOUND, "nope"),
        );
        let rendered = serde_json::to_string(&failure).unwrap();
        assert!(!rendered.contains("result"));
        assert!(rendered.contains("-32601"));
    }

    #[test]
    fn initialize_params_deserialize_camel_case() {
        let params: InitializeParams = serde_json::from_value(serde_json::json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "claude", "version": "1" }
        }))
        .unwrap();
        assert_eq!(params.protocol_version, "2025-06-18");
        assert_eq!(params.client_info.unwrap().name, "claude");
    }

    #[test]
    fn tools_call_params_default_empty_arguments() {
        let params: ToolsCallParams =
            serde_json::from_value(serde_json::json!({ "name": "browser_sessions" })).unwrap();
        assert_eq!(params.name, "browser_sessions");
        assert_eq!(params.arguments, Value::Null);
    }

    #[test]
    fn image_content_block_serializes_for_multimodal_clients() {
        let block = ContentBlock::image("abc", "image/png");
        let value = serde_json::to_value(&block).unwrap();
        assert_eq!(value["type"], "image");
        assert_eq!(value["mimeType"], "image/png");
    }

    #[test]
    fn tool_call_result_is_error_flag_serializes_only_when_true() {
        let ok = ToolCallResult::text("fine");
        assert!(!serde_json::to_value(&ok).unwrap()["isError"]
            .as_bool()
            .unwrap_or(false));
        let bad = ToolCallResult::error("boom");
        assert_eq!(serde_json::to_value(&bad).unwrap()["isError"], true);
    }
}
