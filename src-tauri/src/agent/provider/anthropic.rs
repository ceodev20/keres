//! Anthropic Messages adapter (Stage 19).
//!
//! Maps the normalized chat shape onto `/v1/messages`: system as a top-level
//! field, tool results as `tool_result` blocks inside user messages, and
//! `tool_use` content blocks back into normalized calls.

use super::{
    http_post_json, invalid_response, normalize_http_error, ChatRequest, ChatResponse, ChatRole,
    ModelInfo, NormalizedToolCall, ProviderAdapter, ProviderConnection, COMPLETION_TIMEOUT_SECS,
    LISTING_TIMEOUT_SECS,
};
use crate::agent::model::ProviderKind;
use crate::errors::KeresError;

pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";
const ANTHROPIC_VERSION: &str = "2023-06-01";
/// Anthropic requires an explicit max_tokens ceiling on every request.
const MAX_TOKENS_FLOOR: u32 = 256;

pub struct AnthropicAdapter {
    default_base_url: String,
}

impl AnthropicAdapter {
    pub fn new() -> Self {
        Self {
            default_base_url: DEFAULT_BASE_URL.to_string(),
        }
    }

    fn endpoint(&self, connection: &ProviderConnection) -> String {
        let base = connection
            .base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(&self.default_base_url);
        format!("{}/v1/messages", base.trim_end_matches('/'))
    }

    fn build_payload(&self, request: &ChatRequest) -> serde_json::Value {
        let mut messages: Vec<(String, Vec<serde_json::Value>)> = Vec::new();
        let mut push = |role: &str, block: serde_json::Value| match messages.last_mut() {
            Some((existing_role, blocks)) if existing_role == role => blocks.push(block),
            _ => messages.push((role.to_string(), vec![block])),
        };

        for message in &request.messages {
            match message.role {
                ChatRole::System => push(
                    "assistant",
                    serde_json::json!({"type": "text", "text": message.text}),
                ),
                // Assistant history replays as text blocks PLUS a `tool_use`
                // block per requested call: Claude rejects a `tool_result`
                // whose `tool_use_id` has no preceding `tool_use`.
                ChatRole::Assistant => {
                    if !message.text.is_empty() {
                        push(
                            "assistant",
                            serde_json::json!({"type": "text", "text": message.text}),
                        );
                    }
                    for call in &message.tool_calls {
                        push(
                            "assistant",
                            serde_json::json!({
                                "type": "tool_use",
                                "id": call.id,
                                "name": call.name,
                                "input": call.arguments,
                            }),
                        );
                    }
                }
                ChatRole::User => push(
                    "user",
                    serde_json::json!({"type": "text", "text": message.text}),
                ),
                ChatRole::ToolResult => push(
                    "user",
                    serde_json::json!({
                        "type": "tool_result",
                        "tool_use_id": message.tool_call_id.clone().unwrap_or_default(),
                        "content": message.text,
                    }),
                ),
            }
        }

        let contents: Vec<serde_json::Value> = messages
            .into_iter()
            .map(|(role, blocks)| serde_json::json!({"role": role, "content": blocks}))
            .collect();

        let mut payload = serde_json::json!({
            "model": request.model,
            "max_tokens": request.max_tokens.max(MAX_TOKENS_FLOOR),
            "messages": contents,
        });
        if let Some(temperature) = request.temperature {
            payload["temperature"] = serde_json::json!(temperature);
        }
        if !request.system.is_empty() {
            payload["system"] = serde_json::json!(request.system);
        }
        if !request.tools.is_empty() {
            payload["tools"] = serde_json::Value::Array(
                request
                    .tools
                    .iter()
                    .map(|tool| {
                        serde_json::json!({
                            "name": tool.name,
                            "description": tool.description,
                            "input_schema": tool.parameters,
                        })
                    })
                    .collect(),
            );
        }
        payload
    }

    fn parse_response(body: &str) -> Result<ChatResponse, KeresError> {
        let value: serde_json::Value = serde_json::from_str(body)
            .map_err(|error| invalid_response(format!("malformed JSON: {error}")))?;
        let blocks = value
            .get("content")
            .and_then(|content| content.as_array())
            .ok_or_else(|| invalid_response("response carries no content blocks"))?;
        let mut response = ChatResponse::default();
        for block in blocks {
            match block.get("type").and_then(|kind| kind.as_str()) {
                Some("text") => {
                    if let Some(text) = block.get("text").and_then(|text| text.as_str()) {
                        let text = text.trim();
                        if !text.is_empty() {
                            response.text.get_or_insert_with(String::new).push_str(text);
                        }
                    }
                }
                Some("tool_use") => {
                    let name = block
                        .get("name")
                        .and_then(|name| name.as_str())
                        .ok_or_else(|| invalid_response("tool_use block has no name"))?;
                    response.tool_calls.push(NormalizedToolCall {
                        id: block
                            .get("id")
                            .and_then(|id| id.as_str())
                            .unwrap_or("toolu_0")
                            .to_string(),
                        name: name.to_string(),
                        arguments: block
                            .get("input")
                            .cloned()
                            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
                        thought_signature: None,
                    });
                }
                _ => {}
            }
        }
        if let Some(usage) = value.get("usage") {
            response.input_tokens = usage.get("input_tokens").and_then(|v| v.as_u64());
            response.output_tokens = usage.get("output_tokens").and_then(|v| v.as_u64());
        }
        Ok(response)
    }
}

impl Default for AnthropicAdapter {
    fn default() -> Self {
        Self::new()
    }
}

fn model(id: &str, context_window: u64) -> ModelInfo {
    ModelInfo {
        id: id.to_string(),
        supports_tools: true,
        context_window: Some(context_window),
        vision: true,
    }
}

impl ProviderAdapter for AnthropicAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn known_models(&self) -> Vec<ModelInfo> {
        vec![
            model("claude-sonnet-4-5", 200_000),
            model("claude-opus-4-1", 200_000),
            model("claude-haiku-4-5", 200_000),
        ]
    }

    fn list_models(&self, connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError> {
        // Listing exists upstream but is not essential; keep Stage 19 surface
        // minimal and honest by serving the static table.
        let _ = (connection, LISTING_TIMEOUT_SECS);
        Ok(self.known_models())
    }

    fn complete(
        &self,
        connection: &ProviderConnection,
        request: ChatRequest,
    ) -> Result<ChatResponse, KeresError> {
        let url = self.endpoint(connection);
        let payload = self.build_payload(&request);
        let outcome = http_post_json(
            &url,
            &[
                ("x-api-key", connection.api_key.as_str()),
                ("anthropic-version", ANTHROPIC_VERSION),
            ],
            &payload,
            request.timeout_secs.unwrap_or(COMPLETION_TIMEOUT_SECS),
        )?;
        if outcome.status != 200 {
            return Err(normalize_http_error(
                "anthropic",
                outcome.status,
                &outcome.body,
            ));
        }
        Self::parse_response(&outcome.body)
    }
}

#[cfg(test)]
mod tests {
    use super::super::ChatMessage;
    use super::*;

    #[test]
    fn system_is_top_level_and_tool_results_are_user_blocks() {
        let adapter = AnthropicAdapter::new();
        let request = ChatRequest {
            model: "claude-sonnet-4-5".to_string(),
            system: "You are a browser agent.".to_string(),
            messages: vec![
                ChatMessage::user("Look at the page."),
                ChatMessage::assistant_with_tool_calls(
                    "Using snapshot.",
                    vec![super::super::NormalizedToolCall {
                        id: "toolu_1".to_string(),
                        name: "snapshot".to_string(),
                        arguments: serde_json::json!({"level": "standard"}),
                        thought_signature: None,
                    }],
                ),
                ChatMessage::tool_result("toolu_1", "snapshot", "{\"url\":\"https://x\"}"),
            ],
            tools: vec![super::super::ToolSpec {
                name: "snapshot".to_string(),
                description: "Read the page".to_string(),
                parameters: serde_json::json!({"type":"object"}),
            }],
            max_tokens: 1024,
            temperature: None,
            timeout_secs: None,
        };
        let payload = adapter.build_payload(&request);
        assert_eq!(payload["system"], "You are a browser agent.");
        assert_eq!(payload["max_tokens"], 1024);
        let messages = payload["messages"].as_array().unwrap();
        assert_eq!(messages[0]["role"], "user");
        // Assistant replays its tool_use block so the tool_result is paired.
        assert_eq!(messages[1]["role"], "assistant");
        assert_eq!(messages[1]["content"][0]["type"], "text");
        assert_eq!(messages[1]["content"][1]["type"], "tool_use");
        assert_eq!(messages[1]["content"][1]["id"], "toolu_1");
        assert_eq!(messages[1]["content"][1]["name"], "snapshot");
        assert_eq!(messages[2]["role"], "user");
        assert_eq!(messages[2]["content"][0]["type"], "tool_result");
        assert_eq!(messages[2]["content"][0]["tool_use_id"], "toolu_1");
        assert_eq!(payload["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn parses_text_and_tool_use_blocks() {
        let body = serde_json::json!({
            "content": [
                {"type": "text", "text": "Taking a look."},
                {"type": "tool_use", "id": "toolu_7", "name": "navigate",
                 "input": {"url": "https://example.com"}}
            ],
            "usage": {"input_tokens": 90, "output_tokens": 24}
        })
        .to_string();
        let response = AnthropicAdapter::parse_response(&body).unwrap();
        assert_eq!(response.text.as_deref(), Some("Taking a look."));
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "navigate");
        assert_eq!(
            response.tool_calls[0].arguments["url"],
            "https://example.com"
        );
        assert_eq!(response.input_tokens, Some(90));
        assert_eq!(response.output_tokens, Some(24));
    }

    #[test]
    fn max_tokens_floor_applies() {
        let adapter = AnthropicAdapter::new();
        let request = ChatRequest {
            model: "claude-haiku-4-5".to_string(),
            system: String::new(),
            messages: vec![ChatMessage::user("hi")],
            tools: vec![],
            max_tokens: 10,
            temperature: None,
            timeout_secs: None,
        };
        let payload = adapter.build_payload(&request);
        assert_eq!(payload["max_tokens"], MAX_TOKENS_FLOOR);
    }
}
