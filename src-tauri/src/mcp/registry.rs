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
        let message = message.into();
        Self {
            code: error_codes::INVALID_PARAMS,
            message: message.clone(),
            data: Some(serde_json::json!({
                "code": "INVALID_ARGUMENT",
                "category": "Mcp",
                "message": message,
                "recoverable": true,
                "suggestedAction": "Check the tool input schema and required field types, then retry."
            })),
        }
    }

    /// Maps a Keres error raised before/during dispatch onto the stable MCP
    /// extension codes (docs/protocols/MCP.md §13).
    pub fn from_keres(error: &KeresError) -> Self {
        let code = classify(error.code.as_str());
        let mut data = serde_json::to_value(error.to_dto()).unwrap_or_default();
        if let Some(object) = data.as_object_mut() {
            object.insert(
                "suggestedAction".to_string(),
                Value::String(suggested_action(&error.code).to_string()),
            );
        }
        Self {
            code,
            message: error.message.clone(),
            data: Some(data),
        }
    }

    /// Wraps an operation-level failure reported by the Automation API while
    /// preserving its structured Keres error for the agent.
    pub fn from_dto(dto: &KeresErrorDto) -> Self {
        let code = classify(dto.code.as_str());
        let mut data = serde_json::to_value(dto).unwrap_or_default();
        if let Some(object) = data.as_object_mut() {
            object.insert(
                "suggestedAction".to_string(),
                Value::String(suggested_action(&dto.code).to_string()),
            );
        }
        Self {
            code,
            message: dto.message.clone(),
            data: Some(data),
        }
    }
}

fn classify(code: &str) -> i64 {
    if code == "APPROVAL_REQUIRED" {
        return error_codes::APPROVAL_REQUIRED;
    }
    if matches!(
        code,
        "CAPABILITY_UNSUPPORTED"
            | "ENGINE_FEATURE_UNSUPPORTED"
            | "ENGINE_PROTOCOL_UNSUPPORTED"
            | "ENGINE_VARIANT_UNAVAILABLE"
            | "AUTOMATION_CAPABILITY_UNSUPPORTED"
    ) {
        return error_codes::CAPABILITY_UNSUPPORTED;
    }
    if code.contains("PERMISSION_DENIED") {
        return error_codes::PERMISSION_DENIED;
    }
    if code.contains("CANCELLED") || code.contains("CANCELED") {
        return error_codes::CANCELLED;
    }
    if code.ends_with("_NOT_FOUND") || code == "NOT_FOUND" {
        return error_codes::RESOURCE_NOT_FOUND;
    }
    if code.contains("CONFLICT") || code.contains("ALREADY_") {
        return error_codes::CONFLICT;
    }
    if code.contains("STATE_INVALID") || code.ends_with("_NOT_READY") {
        return error_codes::INVALID_STATE;
    }
    if matches!(
        code,
        "IPC_INVALID_ARGUMENT" | "INVALID_ARGUMENT" | "INVALID_PARAMS" | "INVALID_WORKFLOW"
    ) || code.starts_with("INVALID_")
        || code.ends_with("_INVALID")
        || code.ends_with("_VALIDATION_FAILED")
    {
        return error_codes::INVALID_PARAMS;
    }
    error_codes::INTERNAL_ERROR
}

fn suggested_action(code: &str) -> &'static str {
    if code.ends_with("_NOT_FOUND") {
        "Verify the id with the matching list/get tool; the resource may have been deleted or belongs to another workspace."
    } else if code.contains("PERMISSION_DENIED") {
        "Check the MCP access preset, workflow-authoring grant, and allowed profiles."
    } else if code.contains("CAPABILITY_UNSUPPORTED") {
        "This engine does not support the capability; check browser_capabilities or use a supported engine."
    } else if code.contains("CONFLICT") {
        "Re-read the latest resource/revision and retry with the current expectedRevision or idempotencyKey."
    } else if code.contains("STATE_INVALID") || code.contains("NOT_READY") {
        "Refresh the resource status and move it to the required state before retrying."
    } else if code.contains("CANCELLED") || code.contains("CANCELED") {
        "The operation was cancelled; start a new run or resume when ready."
    } else if code.contains("INVALID") || code.contains("VALIDATION") {
        "Read the tool/step schema, correct the failing field or step, and retry."
    } else {
        "Inspect the structured error data and system_logs for details, then retry if recoverable."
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
