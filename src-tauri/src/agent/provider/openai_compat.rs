//! OpenAI-compatible chat adapter (Stage 19).
//!
//! Speaks the `/chat/completions` dialect. Because the dialect is the de-facto
//! standard for self-hosted inference (Ollama, vLLM, LM Studio, llama.cpp
//! server), one adapter covers cloud and local endpoints alike — only the
//! base URL changes (AI_PROVIDER_ARCHITECTURE §9/§66).

use super::{
    http_post_json, invalid_response, normalize_http_error, ChatRequest, ChatResponse, ChatRole,
    ModelInfo, NormalizedToolCall, ProviderAdapter, ProviderConnection, ToolSpec,
    COMPLETION_TIMEOUT_SECS, LISTING_TIMEOUT_SECS,
};
use crate::agent::model::ProviderKind;
use crate::errors::KeresError;

pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// One adapter instance per OpenAI-compatible provider kind; the instance
/// carries the kind plus its BUILT-IN default base URL so users paste only an
/// API key. A non-secret per-kind override (providers.json) still wins.
pub struct OpenAiCompatAdapter {
    kind: ProviderKind,
    default_base_url: String,
}

impl OpenAiCompatAdapter {
    pub fn new() -> Self {
        Self::for_kind(ProviderKind::OpenAiCompatible)
    }

    /// Builds the instance for one catalog kind, baking in that kind's
    /// documented default endpoint.
    pub fn for_kind(kind: ProviderKind) -> Self {
        Self {
            kind,
            default_base_url: kind
                .default_base_url()
                .unwrap_or(DEFAULT_BASE_URL)
                .to_string(),
        }
    }

    #[cfg(test)]
    pub fn with_base_url(base_url: String) -> Self {
        Self {
            kind: ProviderKind::OpenAiCompatible,
            default_base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    /// Resolves the absolute endpoint: per-connection override first, then
    /// the instance's built-in default. Crate-visible so manager tests can
    /// pin the default-endpoint wiring without live calls.
    pub(crate) fn endpoint(&self, connection: &ProviderConnection, path: &str) -> String {
        let base = connection
            .base_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map_or_else(
                || self.default_base_url.clone(),
                |url| url.trim_end_matches('/').to_string(),
            );
        format!("{base}{path}")
    }

    fn build_payload(&self, request: &ChatRequest) -> serde_json::Value {
        let mut messages = Vec::with_capacity(request.messages.len() + 1);
        if !request.system.is_empty() {
            messages.push(serde_json::json!({
                "role": "system",
                "content": request.system,
            }));
        }
        for message in &request.messages {
            match message.role {
                ChatRole::System => messages.push(serde_json::json!({
                    "role": "system",
                    "content": message.text,
                })),
                ChatRole::User => {
                    if message.images.is_empty() {
                        messages.push(serde_json::json!({
                            "role": "user",
                            "content": message.text,
                        }));
                    } else {
                        let mut parts = Vec::new();
                        for image in &message.images {
                            parts.push(serde_json::json!({
                                "type": "image_url",
                                "image_url": {
                                    "url": format!("data:{};base64,{}", image.mime, image.base64),
                                },
                            }));
                        }
                        if !message.text.is_empty() {
                            parts.push(serde_json::json!({"type": "text", "text": message.text}));
                        }
                        messages.push(serde_json::json!({
                            "role": "user",
                            "content": parts,
                        }));
                    }
                }
                // Assistant history replays as plain text, PLUS its tool calls
                // when it requested any: strict OpenAI-compatible endpoints
                // (DeepSeek observed) reject a `tool`-role result that has no
                // preceding assistant `tool_calls` entry.
                ChatRole::Assistant => {
                    if message.tool_calls.is_empty() {
                        messages.push(serde_json::json!({
                            "role": "assistant",
                            "content": message.text,
                        }));
                    } else {
                        messages.push(serde_json::json!({
                            "role": "assistant",
                            "content": message.text,
                            "tool_calls": message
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
                                .collect::<Vec<_>>(),
                        }));
                    }
                }
                ChatRole::ToolResult => messages.push(serde_json::json!({
                    "role": "tool",
                    "tool_call_id": message.tool_call_id.clone().unwrap_or_default(),
                    "content": message.text,
                })),
            }
        }
        let mut payload = serde_json::json!({
            "model": request.model,
            "messages": messages,
        });
        if let Some(temperature) = request.temperature {
            payload["temperature"] = serde_json::json!(temperature);
        }
        if !request.tools.is_empty() {
            payload["tools"] = serde_json::Value::Array(
                request
                    .tools
                    .iter()
                    .map(|tool| {
                        serde_json::json!({
                            "type": "function",
                            "function": {
                                "name": tool.name,
                                "description": tool.description,
                                "parameters": tool.parameters,
                            },
                        })
                    })
                    .collect(),
            );
            // Gemma via Ollama Cloud reliably emits tool calls only when
            // tool_choice is explicit; "auto" preserves provider default for
            // OpenAI/Groq/etc while fixing Ollama+Gemma silent-prose failures.
            payload["tool_choice"] = serde_json::json!("auto");
        }
        payload["max_tokens"] = serde_json::json!(request.max_tokens);
        payload
    }

    pub(crate) fn parse_response(body: &str) -> Result<ChatResponse, KeresError> {
        let value: serde_json::Value = serde_json::from_str(body)
            .map_err(|error| invalid_response(format!("malformed JSON: {error}")))?;
        if let Some(error) = value.get("error") {
            let message = error
                .get("message")
                .and_then(|message| message.as_str())
                .or_else(|| error.as_str())
                .unwrap_or("the provider returned an error");
            return Err(invalid_response(format!(
                "the provider returned an error: {}",
                message.chars().take(300).collect::<String>()
            )));
        }
        let choice = value
            .get("choices")
            .and_then(|choices| choices.get(0))
            .ok_or_else(|| invalid_response("response carries no choices"))?;
        let finish_reason = choice
            .get("finish_reason")
            .and_then(|reason| reason.as_str())
            .unwrap_or("unknown");
        let message = choice.get("message");
        let mut response = ChatResponse::default();
        if finish_reason != "unknown" {
            response.finish_reason = Some(finish_reason.to_string());
        }
        if let Some(message) = message {
            response.text = message.get("content").and_then(text_from_content);
        }
        if response.text.is_none() {
            response.text = choice
                .get("text")
                .and_then(|value| value.as_str())
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty());
        }
        if let Some(tool_calls) = message
            .and_then(|message| message.get("tool_calls"))
            .and_then(|calls| calls.as_array())
        {
            for call in tool_calls {
                let function = call
                    .get("function")
                    .ok_or_else(|| invalid_response("tool call has no function"))?;
                let name = function
                    .get("name")
                    .and_then(|name| name.as_str())
                    .ok_or_else(|| invalid_response("tool call has no name"))?;
                let raw_arguments = function.get("arguments");
                let arguments = match raw_arguments {
                    Some(serde_json::Value::String(text)) => {
                        serde_json::from_str(text).map_err(|error| {
                            invalid_response(format!(
                                "tool call arguments are not valid JSON: {error}"
                            ))
                        })?
                    }
                    Some(value @ serde_json::Value::Object(_)) => value.clone(),
                    _ => serde_json::Value::Object(serde_json::Map::new()),
                };
                response.tool_calls.push(NormalizedToolCall {
                    id: call
                        .get("id")
                        .and_then(|id| id.as_str())
                        .unwrap_or("call_0")
                        .to_string(),
                    name: name.to_string(),
                    arguments,
                    thought_signature: None,
                });
            }
        }
        response.input_tokens = usage(&value, "prompt_tokens");
        response.output_tokens = usage(&value, "completion_tokens");
        if response.text.is_none() && response.tool_calls.is_empty() {
            return Err(invalid_response(format!(
                "response carried no final text (finish reason: {finish_reason})"
            )));
        }
        Ok(response)
    }
}

impl Default for OpenAiCompatAdapter {
    fn default() -> Self {
        Self::new()
    }
}

fn text_from_content(value: &serde_json::Value) -> Option<String> {
    let mut parts = Vec::new();
    let mut push = |text: &str| {
        let text = text.trim();
        if !text.is_empty() && !parts.iter().any(|part: &String| part == text) {
            parts.push(text.to_string());
        }
    };
    match value {
        serde_json::Value::String(text) => push(text),
        serde_json::Value::Array(items) => {
            for item in items {
                match item {
                    serde_json::Value::String(text) => push(text),
                    serde_json::Value::Object(object) => {
                        if let Some(text) = object.get("text").and_then(|text| text.as_str()) {
                            push(text);
                        }
                    }
                    _ => {}
                }
            }
        }
        serde_json::Value::Object(object) => {
            if let Some(text) = object.get("text").and_then(|text| text.as_str()) {
                push(text);
            }
        }
        _ => {}
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

fn usage(value: &serde_json::Value, key: &str) -> Option<u64> {
    value
        .get("usage")
        .and_then(|usage| usage.get(key))
        .and_then(|v| v.as_u64())
}

impl ProviderAdapter for OpenAiCompatAdapter {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    fn known_models(&self) -> Vec<ModelInfo> {
        // The built-in sidecar declares its two installable models honestly
        // (ADR-023 D3): tool-capable, 16k window (small-model round), no
        // vision.
        if self.kind == ProviderKind::KeresLocal {
            return crate::sidecar::KNOWN_MODELS
                .iter()
                .map(|spec| model(spec.id, true, Some(16_384)))
                .collect();
        }
        // Honest catalog: nothing is declared until the provider answers
        // `/models` (opencode-style). The wildcard row keeps capability
        // lookups conservative-but-usable for unconfigured setups.
        vec![model("*", true, None)]
    }

    fn list_models(&self, connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError> {
        let url = self.endpoint(connection, "/models");
        let outcome = super::http_get_json(
            &url,
            &[("Authorization", &format!("Bearer {}", connection.api_key))],
            LISTING_TIMEOUT_SECS,
        )?;
        if outcome.0 != 200 {
            let mut error = normalize_http_error(self.kind.display_name(), outcome.0, "");
            if matches!(outcome.0, 401 | 403) {
                error.message = format!("the API key was rejected by {}", host_of(&url));
            } else {
                error.message = format!("{} (endpoint {})", error.message, host_of(&url));
            }
            return Err(error);
        }
        let mut models = Vec::new();
        if let Some(entries) = outcome.1.get("data").and_then(|data| data.as_array()) {
            for entry in entries {
                if let Some(id) = entry.get("id").and_then(|id| id.as_str()) {
                    models.push(model(id, true, context_window(entry)));
                }
            }
        }
        if models.is_empty() {
            return Err(invalid_response("/models returned no entries"));
        }
        Ok(models)
    }

    fn complete(
        &self,
        connection: &ProviderConnection,
        request: ChatRequest,
    ) -> Result<ChatResponse, KeresError> {
        let url = self.endpoint(connection, "/chat/completions");
        let mut payload = self.build_payload(&request);
        // Constrained decoding for the built-in sidecar is EXPERIMENTAL and
        // OFF by default: the strict json_schema grammar confused Qwen2.5-0.5B
        // in live testing (prose with no tool call). Enable with
        // KERES_LOCAL_GRAMMAR=1 to try it; we rely on --jinja + temperature
        // 0.1 + a reduced tool set instead.
        let constrained = self.kind == ProviderKind::KeresLocal
            && std::env::var_os("KERES_LOCAL_GRAMMAR").is_some()
            && !request.tools.is_empty();
        if constrained {
            payload["response_format"] = turn_schema(&request.tools);
        }
        let mut headers: Vec<(&str, String)> =
            vec![("Authorization", format!("Bearer {}", connection.api_key))];
        // OpenCode Go requires a stable per-conversation session header. Its
        // relay also expects a client identity header; Keres uses one
        // process-stable opaque session for now so every turn routes and
        // caches consistently.
        if host_of(&url).ends_with("opencode.ai") {
            headers.push(("x-opencode-session", opencode_session_id().to_string()));
            headers.push(("x-opencode-client", "keres".to_string()));
        }
        let header_refs = headers
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect::<Vec<_>>();
        let timeout = request.timeout_secs.unwrap_or(COMPLETION_TIMEOUT_SECS);
        let mut outcome = http_post_json(&url, &header_refs, &payload, timeout)?;
        if constrained && outcome.status == 400 {
            payload
                .as_object_mut()
                .expect("payload object")
                .remove("response_format");
            outcome = http_post_json(&url, &header_refs, &payload, timeout)?;
        }
        if outcome.status != 200 {
            // Diagnostic aid (live-smoke only): the provider's error body is
            // not secret material (it names models/endpoints, never keys), and
            // surfacing it is what lets a 400-class rejection be diagnosed.
            if std::env::var_os("KERES_TEST_REAL_AGENTS").is_some() {
                let detail = outcome.body.trim();
                println!(
                    "[provider-dbg] completion failed: status={} model={} body={}",
                    outcome.status,
                    request.model,
                    &detail[..detail.len().min(600)]
                );
            }
            return Err(completion_error(
                self.kind.display_name(),
                outcome.status,
                &outcome.body,
                &request.model,
                &url,
            ));
        }
        Self::parse_response(&outcome.body)
    }
}

/// JSON-schema grammar for one constrained agent turn (keres_local only):
/// either prose or well-formed tool calls — never garbage.
fn turn_schema(tools: &[ToolSpec]) -> serde_json::Value {
    let names: Vec<serde_json::Value> = tools
        .iter()
        .map(|tool| serde_json::json!(tool.name))
        .collect();
    serde_json::json!({
        "type": "json_schema",
        "json_schema": {
            "name": "keres_turn",
            "strict": true,
            "schema": {
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "tool_calls": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": {"type": "string", "enum": names},
                                "arguments": {"type": "object"},
                            },
                            "required": ["name"],
                        },
                    },
                },
                "additionalProperties": false,
            },
        },
    })
}

/// Completion-specific error normalization. Auth-shaped failures are the
/// most confusing agent failure there is, so the message says exactly which
/// endpoint and model were involved — and 403 is called out as a model-access
/// problem, because several providers (Ollama Cloud observed) LIST models an
/// account may not run, rejecting those with empty-body 403s that look
/// exactly like bad-key errors otherwise.
fn completion_error(provider: &str, status: u16, body: &str, model: &str, url: &str) -> KeresError {
    let host = host_of(url);
    let mut error = normalize_http_error(provider, status, body);
    match (status, error.code) {
        // Key rejected by the endpoint itself.
        (401, _) => {
            error.message = format!("the API key was rejected by {host}");
        }
        // Listed-but-not-entitled models arrive here on Ollama Cloud.
        (403, "PROVIDER_AUTH_FAILED") => {
            error.code = "PROVIDER_REQUEST_REJECTED";
            error.message = format!(
                "{host} refused access to model '{model}' (HTTP 403). The provider lists this \
                 model but your account/plan cannot run it — pick another model."
            );
        }
        _ => {
            error.message = format!("{} (model '{model}', endpoint {host})", error.message);
        }
    }
    error
}

/// OpenCode Go pins requests by `x-opencode-session`; a process-stable opaque
/// id satisfies the routing/cache contract without putting user data in the
/// header. (Per-agent ids are a future refinement.)
fn opencode_session_id() -> &'static str {
    static SESSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SESSION.get_or_init(|| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or_default();
        format!("keres-{}-{nanos}", std::process::id())
    })
}

/// Bare hostname of an absolute URL for error messages (never full URLs with
/// credentials; the connection builder already strips userinfo anyway).
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or(rest);
    authority.to_string()
}

/// Aggregators expose the model's window under a few names. Read it when
/// present so script generation can size its output instead of guessing.
fn context_window(entry: &serde_json::Value) -> Option<u64> {
    const KEYS: [&str; 4] = [
        "context_length",
        "context_window",
        "max_context_length",
        "max_input_tokens",
    ];
    KEYS.iter()
        .find_map(|key| entry.get(*key).and_then(serde_json::Value::as_u64))
        .or_else(|| {
            entry
                .get("top_provider")
                .and_then(|provider| provider.get("context_length"))
                .and_then(serde_json::Value::as_u64)
        })
}

fn model(id: &str, supports_tools: bool, context_window: Option<u64>) -> ModelInfo {
    ModelInfo {
        id: id.to_string(),
        supports_tools,
        context_window,
        vision: false,
    }
}

#[cfg(test)]
mod tests {
    use super::super::ChatMessage;
    use super::*;

    #[test]
    fn payload_includes_system_tools_and_tool_results() {
        let adapter = OpenAiCompatAdapter::new();
        let request = ChatRequest {
            model: "gpt-4o-mini".to_string(),
            system: "You are a browser agent.".to_string(),
            messages: vec![
                ChatMessage::user("Check the page."),
                ChatMessage::assistant_with_tool_calls(
                    "Calling navigate.",
                    vec![NormalizedToolCall {
                        id: "call_1".to_string(),
                        name: "navigate".to_string(),
                        arguments: serde_json::json!({"url": "https://example.com"}),
                        thought_signature: None,
                    }],
                ),
                ChatMessage::tool_result("call_1", "navigate", "{\"ok\":true}"),
            ],
            tools: vec![super::super::ToolSpec {
                name: "navigate".to_string(),
                description: "Go to a URL".to_string(),
                parameters: serde_json::json!({"type":"object","properties":{"url":{"type":"string"}}}),
            }],
            max_tokens: 1024,
            temperature: None,
            timeout_secs: None,
        };
        let payload = adapter.build_payload(&request);
        assert_eq!(payload["model"], "gpt-4o-mini");
        assert_eq!(payload["max_tokens"], 1024);
        let messages = payload["messages"].as_array().unwrap();
        assert_eq!(messages[0]["role"], "system");
        // The assistant turn carries its tool call, so the tool result below
        // is never orphaned (DeepSeek rejects orphaned tool messages).
        assert_eq!(messages[2]["role"], "assistant");
        assert_eq!(messages[2]["tool_calls"][0]["function"]["name"], "navigate");
        assert_eq!(
            messages[2]["tool_calls"][0]["function"]["arguments"],
            "{\"url\":\"https://example.com\"}"
        );
        assert_eq!(messages[3]["role"], "tool");
        assert_eq!(messages[3]["tool_call_id"], "call_1");
        let tools = payload["tools"].as_array().unwrap();
        assert_eq!(tools[0]["type"], "function");
        assert_eq!(tools[0]["function"]["name"], "navigate");
    }

    #[test]
    fn parses_text_and_tool_calls_with_string_arguments() {
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": null,
                    "tool_calls": [{
                        "id": "call_9",
                        "type": "function",
                        "function": {"name": "click", "arguments": "{\"ref\":\"el_2\"}"}
                    }]
                }
            }],
            "usage": {"prompt_tokens": 120, "completion_tokens": 18}
        })
        .to_string();
        let response = OpenAiCompatAdapter::parse_response(&body).unwrap();
        assert_eq!(response.tool_calls.len(), 1);
        assert_eq!(response.tool_calls[0].name, "click");
        assert_eq!(response.tool_calls[0].arguments["ref"], "el_2");
        assert_eq!(response.input_tokens, Some(120));
        assert_eq!(response.output_tokens, Some(18));
    }

    #[test]
    fn parses_plain_text_answer() {
        let body = r#"{"choices":[{"message":{"content":"All done."}}],"usage":{"prompt_tokens":5,"completion_tokens":2}}"#;
        let response = OpenAiCompatAdapter::parse_response(body).unwrap();
        assert_eq!(response.text.as_deref(), Some("All done."));
        assert!(!response.has_tool_calls());
    }

    #[test]
    fn parses_content_part_arrays() {
        let body = serde_json::json!({
            "choices": [{
                "message": {
                    "content": [
                        {"type": "text", "text": "First line."},
                        {"type": "text", "text": "Second line."}
                    ]
                }
            }]
        })
        .to_string();
        let response = OpenAiCompatAdapter::parse_response(&body).unwrap();
        assert_eq!(response.text.as_deref(), Some("First line.\nSecond line."));
    }

    #[test]
    fn reasoning_only_is_not_accepted_as_final_content() {
        let body = serde_json::json!({
            "choices": [{
                "message": {"content": null, "reasoning_content": "Useful answer."},
                "finish_reason": "length"
            }]
        })
        .to_string();
        let error = OpenAiCompatAdapter::parse_response(&body).unwrap_err();
        assert!(error.message.contains("finish reason: length"));
    }

    #[test]
    fn parses_legacy_choice_text() {
        let body = r#"{"choices":[{"text":"Legacy answer."}]}"#;
        let response = OpenAiCompatAdapter::parse_response(body).unwrap();
        assert_eq!(response.text.as_deref(), Some("Legacy answer."));
    }

    #[test]
    fn reports_provider_error_bodies() {
        let body = r#"{"error":{"message":"upstream rejected the request"}}"#;
        let error = OpenAiCompatAdapter::parse_response(body).unwrap_err();
        assert!(error.message.contains("upstream rejected the request"));
    }

    #[test]
    fn custom_base_urls_replace_the_default_and_trim_slashes() {
        let adapter =
            OpenAiCompatAdapter::with_base_url("http://127.0.0.1:11434/v1///".to_string());
        let connection = ProviderConnection {
            api_key: "k".into(),
            base_url: None,
        };
        assert_eq!(
            adapter.endpoint(&connection, "/chat/completions"),
            "http://127.0.0.1:11434/v1/chat/completions"
        );
        let connection = ProviderConnection {
            api_key: "k".into(),
            base_url: Some("http://127.0.0.1:8080/v1".into()),
        };
        assert_eq!(
            adapter.endpoint(&connection, "/models"),
            "http://127.0.0.1:8080/v1/models"
        );
    }

    #[test]
    fn object_arguments_pass_through_unchanged() {
        let body = r#"{"choices":[{"message":{"tool_calls":[{"id":"c1","function":{"name":"finish","arguments":{"summary":"done"}}}]}}]}"#;
        let response = OpenAiCompatAdapter::parse_response(body).unwrap();
        assert_eq!(response.tool_calls[0].arguments["summary"], "done");
    }

    #[test]
    fn listed_but_unentitled_models_report_access_not_auth() {
        // Ollama Cloud observed: empty-body 403 for models the plan cannot
        // run — must NOT read as "bad API key".
        let error = completion_error(
            "Ollama Cloud",
            403,
            "",
            "deepseek-v4-flash:0731",
            "https://ollama.com/v1/chat/completions",
        );
        assert_eq!(error.code, "PROVIDER_REQUEST_REJECTED");
        assert!(error.message.contains("ollama.com"), "{}", error.message);
        assert!(error.message.contains("deepseek-v4-flash:0731"));
        assert!(error.message.to_lowercase().contains("plan"));
    }

    #[test]
    fn key_rejections_name_the_endpoint() {
        let error = completion_error(
            "OpenAI-compatible",
            401,
            "{}",
            "m",
            "https://api.openai.com/v1/chat/completions",
        );
        assert_eq!(error.code, "PROVIDER_AUTH_FAILED");
        assert!(error.message.contains("api.openai.com"));
        assert!(!error.message.to_lowercase().contains("openai_compatible"));
    }

    #[test]
    fn other_completion_errors_carry_model_and_host_context() {
        let error = completion_error(
            "Ollama",
            500,
            "",
            "m",
            "http://localhost:11434/v1/chat/completions",
        );
        assert_eq!(error.code, "PROVIDER_UNAVAILABLE");
        assert!(error.message.contains("localhost:11434") && error.message.contains("model 'm'"));
    }

    #[test]
    fn rate_limited_errors_name_the_provider() {
        let error = completion_error(
            "Ollama Cloud",
            429,
            r#"{"error":{"message":"weekly usage limit"}}"#,
            "gemma4:31b",
            "https://ollama.com/v1/chat/completions",
        );
        assert_eq!(error.code, "PROVIDER_RATE_LIMITED");
        // The provider name must appear, never the placeholder "provider".
        assert!(error.message.contains("Ollama Cloud"), "{}", error.message);
        assert!(
            !error.message.contains("provider provider"),
            "{}",
            error.message
        );
    }
}
