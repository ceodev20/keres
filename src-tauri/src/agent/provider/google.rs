//! Google Gemini adapter (Stage 19).
//!
//! Maps the normalized chat shape onto the Generative Language REST API
//! (`v1beta/models/<model>:generateContent`): system instructions, function
//! declarations, and `functionCall`/`functionResponse` parts. Authentication
//! uses the `x-goog-api-key` header so keys never appear in URLs (which would
//! risk leaking through logs and diagnostics).

use super::{
    http_post_json, invalid_response, normalize_http_error, ChatRequest, ChatResponse, ChatRole,
    ModelInfo, NormalizedToolCall, ProviderAdapter, ProviderConnection, COMPLETION_TIMEOUT_SECS,
};
use crate::agent::model::ProviderKind;
use crate::errors::KeresError;

pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com";

pub struct GoogleAdapter {
    default_base_url: String,
}

/// Gemini's Schema enum uses uppercase type names and rejects OpenAI/JSON
/// Schema keywords it does not model (notably `additionalProperties`). The
/// tool registry is shared with OpenAI-compatible providers, so translate the
/// schema instead of weakening the shared definitions.
fn gemini_schema(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, value) in map {
                match key.as_str() {
                    "type" => {
                        if let Some(kind) = value.as_str() {
                            out.insert(
                                "type".to_string(),
                                serde_json::Value::String(kind.to_ascii_uppercase()),
                            );
                        } else if let Some(kinds) = value.as_array() {
                            let nullable = kinds.iter().any(|kind| kind.as_str() == Some("null"));
                            if let Some(kind) = kinds
                                .iter()
                                .find_map(|kind| kind.as_str())
                                .filter(|k| *k != "null")
                            {
                                out.insert(
                                    "type".to_string(),
                                    serde_json::Value::String(kind.to_ascii_uppercase()),
                                );
                            }
                            if nullable {
                                out.insert("nullable".to_string(), serde_json::Value::Bool(true));
                            }
                        }
                    }
                    "properties" => {
                        if let Some(properties) = value.as_object() {
                            let mut mapped = serde_json::Map::new();
                            for (name, schema) in properties {
                                mapped.insert(name.clone(), gemini_schema(schema));
                            }
                            out.insert("properties".to_string(), serde_json::Value::Object(mapped));
                        }
                    }
                    "items" => {
                        out.insert("items".to_string(), gemini_schema(value));
                    }
                    "additionalProperties"
                    | "$schema"
                    | "$id"
                    | "definitions"
                    | "patternProperties"
                    | "unevaluatedProperties"
                    | "not"
                    | "const"
                    | "examples"
                    | "default" => {}
                    _ => {
                        out.insert(key.clone(), value.clone());
                    }
                }
            }
            if out.get("type").and_then(|value| value.as_str()) == Some("ARRAY")
                && out.get("items").is_none()
            {
                // Gemini requires every ARRAY schema to declare its item
                // shape. The shared registry allows a bare `{"type":"array"}`
                // for heterogeneous rows; strings are the honest default.
                out.insert("items".to_string(), serde_json::json!({"type": "STRING"}));
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(values) => {
            serde_json::Value::Array(values.iter().map(gemini_schema).collect())
        }
        other => other.clone(),
    }
}

impl GoogleAdapter {
    pub fn new() -> Self {
        Self {
            default_base_url: DEFAULT_BASE_URL.to_string(),
        }
    }

    fn endpoint(&self, connection: &ProviderConnection, model: &str) -> String {
        let base = connection
            .base_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(&self.default_base_url);
        format!(
            "{}/v1beta/models/{}:generateContent",
            base.trim_end_matches('/'),
            model
        )
    }

    fn build_payload(&self, request: &ChatRequest) -> serde_json::Value {
        let mut contents: Vec<serde_json::Value> = Vec::new();
        let mut push = |role: &str, part: serde_json::Value| match contents.last_mut() {
            Some(entry) if entry["role"] == role => {
                entry["parts"]
                    .as_array_mut()
                    .expect("parts array")
                    .push(part);
            }
            _ => contents.push(serde_json::json!({"role": role, "parts": [part]})),
        };

        for message in &request.messages {
            match message.role {
                // System content rides in systemInstruction; Gemini has no
                // system role inside `contents`.
                ChatRole::System => {}
                ChatRole::User => {
                    for image in &message.images {
                        push(
                            "user",
                            serde_json::json!({
                                "inlineData": {
                                    "mimeType": image.mime.clone(),
                                    "data": image.base64.clone(),
                                },
                            }),
                        );
                    }
                    if !message.text.is_empty() {
                        push("user", serde_json::json!({"text": message.text}));
                    }
                }
                // Assistant history replays as model text PLUS a `functionCall`
                // part per requested call so each `functionResponse` has a
                // matching request (Gemini rejects orphaned responses).
                ChatRole::Assistant => {
                    if !message.text.is_empty() {
                        push("model", serde_json::json!({"text": message.text}));
                    }
                    for call in &message.tool_calls {
                        let mut part = serde_json::json!({
                            "functionCall": {
                                "name": call.name,
                                "args": call.arguments,
                            },
                        });
                        if let Some(signature) = call
                            .thought_signature
                            .as_deref()
                            .filter(|value| !value.is_empty())
                        {
                            part["thoughtSignature"] =
                                serde_json::Value::String(signature.to_string());
                        }
                        push("model", part);
                    }
                }
                ChatRole::ToolResult => push(
                    "user",
                    serde_json::json!({
                        "functionResponse": {
                            "name": message.tool_name.clone().unwrap_or_default(),
                            "response": {"result": message.text},
                        },
                    }),
                ),
            }
        }

        let mut payload = serde_json::json!({ "contents": contents });
        if !request.system.is_empty() {
            payload["systemInstruction"] = serde_json::json!({"parts": [{"text": request.system}]});
        }
        if !request.tools.is_empty() {
            payload["tools"] = serde_json::json!([{
                "functionDeclarations": request
                    .tools
                    .iter()
                    .map(|tool| {
                        serde_json::json!({
                            "name": tool.name,
                            "description": tool.description,
                            "parameters": gemini_schema(&tool.parameters),
                        })
                    })
                    .collect::<Vec<_>>(),
            }]);
        }
        payload["generationConfig"] = serde_json::json!({
            "maxOutputTokens": request.max_tokens,
            "temperature": request.temperature.unwrap_or(1.0),
        });
        payload
    }

    fn parse_response(body: &str) -> Result<ChatResponse, KeresError> {
        let value: serde_json::Value = serde_json::from_str(body)
            .map_err(|error| invalid_response(format!("malformed JSON: {error}")))?;
        let candidate = value
            .get("candidates")
            .and_then(|candidates| candidates.get(0))
            .ok_or_else(|| invalid_response("response carries no candidates"))?;
        let parts = candidate
            .get("content")
            .and_then(|content| content.get("parts"))
            .and_then(|parts| parts.as_array())
            .cloned()
            .unwrap_or_default();
        let mut response = ChatResponse::default();
        for part in &parts {
            if let Some(text) = part.get("text").and_then(|text| text.as_str()) {
                let text = text.trim();
                if !text.is_empty() {
                    response.text.get_or_insert_with(String::new).push_str(text);
                }
            }
            if let Some(call) = part.get("functionCall") {
                let name = call
                    .get("name")
                    .and_then(|name| name.as_str())
                    .ok_or_else(|| invalid_response("functionCall has no name"))?;
                let signature = part
                    .get("thoughtSignature")
                    .or_else(|| part.get("thought_signature"))
                    .or_else(|| call.get("thoughtSignature"))
                    .or_else(|| call.get("thought_signature"))
                    .and_then(|value| value.as_str())
                    .filter(|value| !value.is_empty())
                    .map(|value| value.to_string());
                response.tool_calls.push(NormalizedToolCall {
                    id: format!("{name}_{}", response.tool_calls.len()),
                    name: name.to_string(),
                    arguments: call
                        .get("args")
                        .cloned()
                        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())),
                    thought_signature: signature,
                });
            }
        }
        if let Some(usage) = value.get("usageMetadata") {
            response.input_tokens = usage.get("promptTokenCount").and_then(|v| v.as_u64());
            response.output_tokens = usage.get("candidatesTokenCount").and_then(|v| v.as_u64());
        }
        Ok(response)
    }
}

impl Default for GoogleAdapter {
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

impl ProviderAdapter for GoogleAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Google
    }

    fn known_models(&self) -> Vec<ModelInfo> {
        vec![
            model("gemini-2.5-flash", 1_000_000),
            model("gemini-2.5-pro", 1_000_000),
        ]
    }

    fn list_models(&self, connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError> {
        // Static table this stage; listing requires a key in the URL which we
        // deliberately avoid (keys must never appear in URLs or diagnostics).
        let _ = connection;
        Ok(self.known_models())
    }

    fn complete(
        &self,
        connection: &ProviderConnection,
        request: ChatRequest,
    ) -> Result<ChatResponse, KeresError> {
        let url = self.endpoint(connection, &request.model);
        let payload = self.build_payload(&request);
        let outcome = http_post_json(
            &url,
            &[("x-goog-api-key", connection.api_key.as_str())],
            &payload,
            request.timeout_secs.unwrap_or(COMPLETION_TIMEOUT_SECS),
        )?;
        if outcome.status != 200 {
            return Err(normalize_http_error(
                "google",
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
    fn system_instruction_and_function_response_shapes() {
        let adapter = GoogleAdapter::new();
        let request = ChatRequest {
            model: "gemini-2.5-flash".to_string(),
            system: "You are a browser agent.".to_string(),
            messages: vec![
                ChatMessage::user("Check the inbox."),
                ChatMessage::assistant_with_tool_calls(
                    "Using snapshot.",
                    vec![super::super::NormalizedToolCall {
                        id: "snapshot_0".to_string(),
                        name: "snapshot".to_string(),
                        arguments: serde_json::json!({"level": "standard"}),
                        thought_signature: None,
                    }],
                ),
                ChatMessage::tool_result("snapshot_0", "snapshot", "{\"title\":\"Inbox\"}"),
            ],
            tools: vec![super::super::ToolSpec {
                name: "snapshot".to_string(),
                description: "Read page".to_string(),
                parameters: serde_json::json!({"type":"object"}),
            }],
            max_tokens: 512,
            temperature: None,
            timeout_secs: None,
        };
        let payload = adapter.build_payload(&request);
        assert_eq!(
            payload["systemInstruction"]["parts"][0]["text"],
            "You are a browser agent."
        );
        assert_eq!(payload["generationConfig"]["maxOutputTokens"], 512);
        let contents = payload["contents"].as_array().unwrap();
        assert_eq!(contents[0]["role"], "user");
        // Assistant replays its functionCall so the functionResponse is paired.
        assert_eq!(contents[1]["role"], "model");
        assert_eq!(contents[1]["parts"][0]["text"], "Using snapshot.");
        assert_eq!(contents[1]["parts"][1]["functionCall"]["name"], "snapshot");
        assert_eq!(
            contents[1]["parts"][1]["functionCall"]["args"]["level"],
            "standard"
        );
        assert_eq!(contents[2]["role"], "user");
        assert_eq!(
            contents[2]["parts"][0]["functionResponse"]["name"],
            "snapshot"
        );
        let declarations = payload["tools"][0]["functionDeclarations"]
            .as_array()
            .unwrap();
        assert_eq!(declarations[0]["name"], "snapshot");
    }

    #[test]
    fn tool_schemas_are_translated_to_gemini_types() {
        let schema = serde_json::json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "url": {"type": "string", "description": "Target"},
                "timeout": {"type": ["integer", "null"]},
                "tags": {"type": "array", "items": {"type": "string"}},
                "rows": {"type": "array", "items": {"type": "array"}}
            },
            "required": ["url"]
        });
        let mapped = gemini_schema(&schema);
        assert_eq!(mapped["type"], "OBJECT");
        assert_eq!(mapped["properties"]["url"]["type"], "STRING");
        assert_eq!(mapped["properties"]["timeout"]["type"], "INTEGER");
        assert_eq!(mapped["properties"]["timeout"]["nullable"], true);
        assert_eq!(mapped["properties"]["tags"]["items"]["type"], "STRING");
        assert_eq!(
            mapped["properties"]["rows"]["items"]["items"]["type"],
            "STRING"
        );
        assert!(mapped.get("additionalProperties").is_none());
    }

    #[test]
    fn parses_text_and_function_call_parts() {
        let body = serde_json::json!({
            "candidates": [{
                "content": {"parts": [
                    {"text": "Checking now."},
                    {"functionCall": {"name": "click", "args": {"ref": "el_3"}}}
                ]}
            }],
            "usageMetadata": {"promptTokenCount": 40, "candidatesTokenCount": 12}
        })
        .to_string();
        let response = GoogleAdapter::parse_response(&body).unwrap();
        assert_eq!(response.text.as_deref(), Some("Checking now."));
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "click");
        assert_eq!(response.tool_calls[0].arguments["ref"], "el_3");
        assert_eq!(response.input_tokens, Some(40));
    }

    #[test]
    fn preserves_thought_signature_when_replaying_function_calls() {
        let body = serde_json::json!({
            "candidates": [{
                "content": {"parts": [
                    {
                        "functionCall": {"name": "click", "args": {"ref": "el_3"}},
                        "thoughtSignature": "sig-abc"
                    }
                ]}
            }]
        })
        .to_string();
        let response = GoogleAdapter::parse_response(&body).unwrap();
        assert_eq!(
            response.tool_calls[0].thought_signature.as_deref(),
            Some("sig-abc")
        );
        let request = ChatRequest {
            model: "gemini-2.5-flash".to_string(),
            system: String::new(),
            messages: vec![
                ChatMessage::user("click it"),
                ChatMessage::assistant_with_tool_calls("", response.tool_calls.clone()),
                ChatMessage::tool_result("click_0", "click", "ok"),
            ],
            tools: Vec::new(),
            max_tokens: 128,
            temperature: None,
            timeout_secs: None,
        };
        let payload = GoogleAdapter::new().build_payload(&request);
        assert_eq!(
            payload["contents"][1]["parts"][0]["thoughtSignature"],
            "sig-abc"
        );
    }
}
