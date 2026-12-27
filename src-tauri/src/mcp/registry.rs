//! Tool registry types (Stage 11).
//!
//! Every tool is a statically-defined [`ToolDef`] with a strict schema and an
//! exposure tier. Handlers are thin adapters over the [`ToolBackend`]; they
//! never contain browser logic of their own.

use serde_json::Value;

use crate::config::McpAccessPreset;
use crate::errors::{KeresError, KeresErrorDto};
use crate::mcp::backend::ToolBackend;
use crate::mcp::preset::ToolTier;
use crate::mcp::protocol::{error_codes, ToolCallResult};

/// Everything a handler may touch. Carries the resolved access preset so the
/// authorization decision is always visible at the call site.
pub struct ToolContext<'a> {
    pub backend: &'a dyn ToolBackend,
    /// Stable identifier of the MCP connection (`Mcp-Session-Id`); used as the
    /// Keres session owner id.
    pub connection_id: &'a str,
    /// MCP client name from `initialize` (e.g. "Claude Code"), when provided.
    pub client_label: &'a str,
    pub preset: McpAccessPreset,
    /// Pre-allocated action id for this tool call's primary operation. The
    /// first executed operation consumes it; the server registers it against
    /// the JSON-RPC request id so `notifications/cancelled` can target it.
    pub action_slot: &'a std::sync::Mutex<Option<String>>,
}

/// A tool invocation failure that maps onto a JSON-RPC error. Pre-execution
/// problems (validation, permissions, capabilities) use this path; execution
/// failures inside the browser surface through it too, carrying the original
/// structured Keres error as `data`.
#[derive(Debug, Clone)]
pub struct ToolError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl ToolError {
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: error_codes::INVALID_PARAMS,
            message: message.into(),
            data: None,
        }
    }

    /// Maps a Keres error raised before/during dispatch onto the stable MCP
    /// extension codes (docs/protocols/MCP.md §13).
    pub fn from_keres(error: &KeresError) -> Self {
        let code = classify(error);
        Self {
            code,
            message: error.message.clone(),
            data: Some(serde_json::to_value(error.to_dto()).unwrap_or_default()),
        }
    }

    /// Wraps an operation-level failure reported by the Automation API while
    /// preserving its structured Keres error for the agent.
    pub fn from_dto(dto: &KeresErrorDto) -> Self {
        Self {
            code: error_codes::INTERNAL_ERROR,
            message: dto.message.clone(),
            data: Some(serde_json::to_value(dto).unwrap_or_default()),
        }
    }
}

fn classify(error: &KeresError) -> i64 {
    match error.code {
        "APPROVAL_REQUIRED" => error_codes::APPROVAL_REQUIRED,
        "CAPABILITY_UNSUPPORTED"
        | "ENGINE_FEATURE_UNSUPPORTED"
        | "ENGINE_PROTOCOL_UNSUPPORTED"
        | "ENGINE_VARIANT_UNAVAILABLE" => error_codes::CAPABILITY_UNSUPPORTED,
        "PERMISSION_DENIED"
        | "MCP_PERMISSION_DENIED"
        | "AUTOMATION_PERMISSION_DENIED"
        | "SESSION_PERMISSION_DENIED" => error_codes::PERMISSION_DENIED,
        _ => error_codes::INTERNAL_ERROR,
    }
}

impl From<KeresError> for ToolError {
    fn from(error: KeresError) -> Self {
        ToolError::from_keres(&error)
    }
}

pub type ToolHandler = fn(&ToolContext<'_>, Value) -> Result<ToolCallResult, ToolError>;

/// A registered MCP tool. Names are stable public API (`browser_navigate`);
/// never rename casually after clients depend on them (stage11.md §53).
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub tier: ToolTier,
    pub input_schema: Value,
    pub handler: ToolHandler,
}

/// Builds the full static tool surface. Filtered per connection by tier at
/// `tools/list` time and re-checked at `tools/call` time.
pub fn tool_definitions() -> Vec<ToolDef> {
    crate::mcp::tools::build_tools()
}

/// Reusable JSON-Schema fragment describing an element target: either a
/// snapshot ref or a typed locator. Mirrors the Rust `ElementTarget` serde
/// shape exactly so arguments deserialize without translation.
pub fn target_schema() -> Value {
    serde_json::json!({
        "oneOf": [
            {
                "type": "object",
                "properties": {
                    "type": { "const": "ref" },
                    "refId": { "type": "string", "description": "Element reference from a previous browser_snapshot." }
                },
                "required": ["type", "refId"],
                "additionalProperties": false
            },
            {
                "type": "object",
                "properties": {
                    "type": { "const": "locator" },
                    "locator": { "$ref": "#/$defs/locator" }
                },
                "required": ["type", "locator"],
                "additionalProperties": false
            }
        ],
        "$defs": {
            "locator": {
                "oneOf": [
                    { "type": "object", "properties": { "type": { "const": "css" }, "selector": { "type": "string" } }, "required": ["type", "selector"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "xpath" }, "expression": { "type": "string" } }, "required": ["type", "expression"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "text" }, "text": { "type": "string" }, "exact": { "type": "boolean", "default": false } }, "required": ["type", "text"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "role" }, "role": { "type": "string" }, "name": { "type": "string" } }, "required": ["type", "role"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "label" }, "text": { "type": "string" } }, "required": ["type", "text"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "placeholder" }, "text": { "type": "string" } }, "required": ["type", "text"], "additionalProperties": false },
                    { "type": "object", "properties": { "type": { "const": "testId" }, "id": { "type": "string" } }, "required": ["type", "id"], "additionalProperties": false }
                ]
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permission_and_capability_errors_map_to_stable_codes() {
        let denied = ToolError::from_keres(&KeresError::mcp_permission_denied("browser_navigate"));
        assert_eq!(denied.code, error_codes::PERMISSION_DENIED);

        let unsupported = ToolError::from_keres(&KeresError::automation_capability_unsupported(
            crate::runtime::model::Engine::Gecko,
            "network_observe",
            None,
        ));
        assert_eq!(unsupported.code, error_codes::CAPABILITY_UNSUPPORTED);

        let approval = ToolError::from_keres(&KeresError::mcp_approval_required("delete"));
        assert_eq!(approval.code, error_codes::APPROVAL_REQUIRED);
    }

    #[test]
    fn operation_failures_preserve_the_structured_keres_error() {
        let dto = KeresErrorDto::from(KeresError::navigation_timeout("example.com"));
        let error = ToolError::from_dto(&dto);
        assert!(error.data.is_some());
        assert_eq!(error.data.unwrap()["code"], "NAVIGATION_TIMEOUT");
    }

    #[test]
    fn target_schema_describes_ref_and_locator_shapes() {
        let schema = target_schema();
        let variants = schema["oneOf"].as_array().unwrap();
        assert_eq!(variants.len(), 2);
        assert_eq!(variants[0]["properties"]["type"]["const"], "ref");
    }
}
