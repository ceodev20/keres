//! Hidden Keres-managed desktop AI route.
//!
//! The desktop talks only to the authenticated Keres LLM proxy. Server keys,
//! provider choice, and model choice never reach this process. The public
//! route stays a black box: "Managed AI".

use std::sync::Arc;

use crate::agent::model::ProviderKind;
use crate::agent::provider::openai_compat::OpenAiCompatAdapter;
use crate::agent::provider::{
    ChatResponse, ChatRole, ModelInfo, ProviderAdapter, ProviderConnection, ToolSpec,
};
use crate::auth::AuthManager;
use crate::errors::KeresError;

pub struct ManagedAiAdapter {
    auth: Arc<AuthManager>,
    workspace_id: String,
}

impl ManagedAiAdapter {
    pub fn new(auth: Arc<AuthManager>, workspace_id: String) -> Self {
        Self { auth, workspace_id }
    }

    fn message_json(message: &crate::agent::provider::ChatMessage) -> serde_json::Value {
        let role = match message.role {
            ChatRole::System => "system",
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
            ChatRole::ToolResult => "tool",
        };
        let mut value = serde_json::json!({
            "role": role,
            "content": message.text,
        });
        if let Some(id) = &message.tool_call_id {
            value["tool_call_id"] = serde_json::json!(id);
        }
        if !message.tool_calls.is_empty() {
            value["tool_calls"] = serde_json::Value::Array(
                message
                    .tool_calls
                    .iter()
                    .map(|call| {
                        serde_json::json!({
                            "id": call.id,
                            "type": "function",
                            "function": {
                                "name": call.name,
                                "arguments": call.arguments.to_string(),
                            },
                        })
                    })
                    .collect(),
            );
        }
        value
    }

    fn tool_json(tool: &ToolSpec) -> serde_json::Value {
        serde_json::json!({
            "type": "function",
            "function": {
                "name": tool.name,
                "description": tool.description,
                "parameters": tool.parameters,
            },
        })
    }
}

impl ProviderAdapter for ManagedAiAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Managed
    }

    fn known_models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo {
            id: "auto".to_string(),
            supports_tools: true,
            context_window: None,
            vision: false,
        }]
    }

    fn list_models(&self, _connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError> {
        Ok(self.known_models())
    }

    fn complete(
        &self,
        _connection: &ProviderConnection,
        request: crate::agent::provider::ChatRequest,
    ) -> Result<ChatResponse, KeresError> {
        let mut messages = Vec::new();
        if !request.system.trim().is_empty() {
            messages.push(serde_json::json!({
                "role": "system",
                "content": request.system,
            }));
        }
        messages.extend(
            request
                .messages
                .iter()
                .map(Self::message_json)
                .collect::<Vec<_>>(),
        );
        let mut body = serde_json::json!({
            "mode": "managed",
            "workspaceId": self.workspace_id,
            "installId": self.auth.install_id(),
            "messages": messages,
            "maxTokens": request.max_tokens,
        });
        if !request.tools.is_empty() {
            body["tools"] =
                serde_json::Value::Array(request.tools.iter().map(Self::tool_json).collect());
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = serde_json::json!(temperature);
        }
        let timeout = request.timeout_secs.unwrap_or(180);
        let response = self.auth.managed_chat(&self.workspace_id, body, timeout)?;
        let result = response
            .get("result")
            .ok_or_else(|| KeresError::internal("Managed AI returned no result"))?;
        let raw = if let Some(text) = result.as_str() {
            text.to_string()
        } else {
            serde_json::to_string(result).unwrap_or_default()
        };
        match OpenAiCompatAdapter::parse_response(&raw) {
            Ok(response) => Ok(response),
            Err(error) => {
                let lower = error.message.to_ascii_lowercase();
                let (code, message) = if lower.contains("finish reason: length") {
                    (
                        "MANAGED_AI_INCOMPLETE",
                        "Managed AI stopped before producing the final answer.",
                    )
                } else if lower.contains("no final text") {
                    (
                        "MANAGED_AI_INCOMPLETE",
                        "Managed AI returned reasoning but no final answer.",
                    )
                } else if lower.contains("provider returned an error") {
                    ("MANAGED_AI_REJECTED", "Managed AI rejected the request.")
                } else {
                    (
                        "MANAGED_AI_RESPONSE",
                        "Managed AI returned a response Keres could not read.",
                    )
                };
                Err(KeresError::new(
                    code,
                    crate::errors::ErrorCategory::Agent,
                    message.to_string(),
                ))
            }
        }
    }
}
