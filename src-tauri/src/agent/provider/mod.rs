//! AI provider abstraction (Stage 19).
//!
//! A thin, transport-neutral seam between agent reasoning and model APIs
//! (AI_PROVIDER_ARCHITECTURE §5): every adapter converts Keres' normalized
//! chat shape into its own wire format and normalizes errors back. Adapters
//! are isolated — they receive resolved credentials, never touch the keyring,
//! the filesystem, profiles, or the browser.
//!
//! Stage 19 scope honesty: single-shot completions only (no streaming), text
//! observations only (no vision). Both limits are declared in the capability
//! table instead of being silently unsupported.

pub mod anthropic;
pub mod google;
#[cfg(test)]
mod live;
pub mod managed;
#[cfg(test)]
pub mod mock;
pub mod openai_compat;

use serde::Serialize;

use crate::agent::model::ProviderKind;
use crate::errors::KeresError;

/// Resolved connection inputs for one call. Built by the provider manager
/// from the OS keyring + non-secret settings; adapters treat these as opaque.
#[derive(Debug, Clone)]
pub struct ProviderConnection {
    pub api_key: String,
    pub base_url: Option<String>,
}

/// A browser tool exposed to the model (AGENT_ARCHITECTURE §31).
#[derive(Debug, Clone, Serialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    /// JSON Schema object describing arguments.
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    /// Reserved: system text currently rides in `ChatRequest::system`, which
    /// every wire format treats specially. The variant exists so adapters
    /// stay lossless if per-message system content is ever needed.
    #[allow(dead_code)]
    System,
    User,
    Assistant,
    /// Result of an earlier tool call (`id` references it).
    ToolResult,
}

/// One conversation entry in Keres' normalized form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatImage {
    /// MIME type, e.g. image/png.
    pub mime: String,
    /// Base64 payload only (no data: URL prefix).
    pub base64: String,
}

#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub text: String,
    /// Optional image attachments for vision-capable models.
    pub images: Vec<ChatImage>,
    /// Tool-call id for [`ChatRole::ToolResult`] entries.
    pub tool_call_id: Option<String>,
    /// Tool name for [`ChatRole::ToolResult`] entries (required by Gemini).
    pub tool_name: Option<String>,
    /// Tool calls the ASSISTANT requested (replayed so a strict provider can
    /// pair every `tool`/`tool_result` with its preceding call — OpenAI-style
    /// 400 "tool message without preceding tool_calls" otherwise).
    pub tool_calls: Vec<NormalizedToolCall>,
}

impl ChatMessage {
    #[allow(dead_code)]
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::System,
            text: text.into(),
            images: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }

    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::User,
            text: text.into(),
            images: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Self {
        Self {
            role: ChatRole::Assistant,
            text: text.into(),
            images: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }

    /// An assistant turn that requested tool calls. `text` may be empty
    /// (reasoning models often return only tool calls); the calls are what
    /// the subsequent `tool_result` messages respond to.
    pub fn assistant_with_tool_calls(
        text: impl Into<String>,
        calls: Vec<NormalizedToolCall>,
    ) -> Self {
        Self {
            role: ChatRole::Assistant,
            text: text.into(),
            images: Vec::new(),
            tool_call_id: None,
            tool_name: None,
            tool_calls: calls,
        }
    }

    pub fn tool_result(
        id: impl Into<String>,
        name: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            role: ChatRole::ToolResult,
            text: text.into(),
            images: Vec::new(),
            tool_call_id: Some(id.into()),
            tool_name: Some(name.into()),
            tool_calls: Vec::new(),
        }
    }
}

impl ChatMessage {
    /// User turn with optional images. Images are only sent by callers that
    /// already verified the selected model advertises vision.
    pub fn user_with_images(text: impl Into<String>, images: Vec<ChatImage>) -> Self {
        Self {
            role: ChatRole::User,
            text: text.into(),
            images,
            tool_call_id: None,
            tool_name: None,
            tool_calls: Vec::new(),
        }
    }
}

/// One model-requested tool invocation, normalized across providers
/// (AI_PROVIDER_ARCHITECTURE §37). Arguments must still pass schema +
/// permission validation before execution — a parsed call is not an
/// authorized one.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedToolCall {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    /// Provider-specific opaque signature attached to a tool-call part.
    pub thought_signature: Option<String>,
}

/// Model output, normalized. `text` carries prose; tool calls carry actions.
#[derive(Debug, Clone, Default)]
pub struct ChatResponse {
    pub text: Option<String>,
    pub tool_calls: Vec<NormalizedToolCall>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    /// Provider stop reason ("stop", "length", "tool_calls", ...). Used by
    /// authoring to distinguish truncation from malformed output.
    pub finish_reason: Option<String>,
}

impl ChatResponse {
    pub fn has_tool_calls(&self) -> bool {
        !self.tool_calls.is_empty()
    }
}

/// Declared capabilities for one adapter/model pair. Conservative defaults
/// for unknown models; never over-claimed (Stage 7A lesson).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub supports_tools: bool,
    pub context_window: Option<u64>,
    pub vision: bool,
}

/// Static adapter facts surfaced to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterStatus {
    pub provider_id: ProviderKind,
    pub display_name: &'static str,
    pub streaming: bool,
    pub configured: bool,
    pub models: Vec<ModelInfo>,
    /// Model id the user chose for this provider (persisted, authoritative).
    /// `None` means "no choice yet", in which case callers fall back to the
    /// catalog's first entry.
    pub selected_model: Option<String>,
    /// True for the user's default provider (fallback target when an agent's
    /// own provider has no credentials).
    #[serde(default)]
    pub is_default: bool,
    /// Present when listing failed (e.g. bad key) so the UI shows why.
    pub error: Option<String>,
}

/// The normalized provider interface (AI_PROVIDER_ARCHITECTURE §5).
pub trait ProviderAdapter: Send + Sync {
    fn kind(&self) -> ProviderKind;

    /// Known-model table plus conservative fallbacks. Static declaration;
    /// no tokens consumed (§27).
    fn known_models(&self) -> Vec<ModelInfo>;

    /// Live model discovery where the API offers it. Adapters without a
    /// listing endpoint return their static table.
    fn list_models(&self, connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError>;

    /// One completion turn. Blocking; callers own threading.
    fn complete(
        &self,
        connection: &ProviderConnection,
        request: ChatRequest,
    ) -> Result<ChatResponse, KeresError>;
}

/// Normalized request payload handed to adapters.
#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolSpec>,
    pub max_tokens: u32,
    /// Sampling temperature. The runtime fixes a low constant on agent
    /// turns (deterministic tool-calling); `None` = provider default.
    pub temperature: Option<f32>,
    /// Wall-clock cap for this call (ADR-020 D3). `None` uses the adapter's
    /// default (120 s); the runtime always derives it from the remaining
    /// execution deadline so a child call can delay but never extend the run.
    pub timeout_secs: Option<u64>,
}

// --- shared HTTP + error normalization --------------------------------------

pub(crate) const COMPLETION_TIMEOUT_SECS: u64 = 120;
pub(crate) const LISTING_TIMEOUT_SECS: u64 = 20;
const USER_AGENT: &str = concat!("Keres/", env!("CARGO_PKG_VERSION"), " (ai-provider)");

pub(crate) struct HttpResult {
    pub status: u16,
    pub body: String,
}

pub(crate) fn http_post_json(
    url: &str,
    headers: &[(&str, &str)],
    payload: &serde_json::Value,
    timeout_secs: u64,
) -> Result<HttpResult, KeresError> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(USER_AGENT)
        .build();
    let mut request = agent.post(url);
    for (name, value) in headers {
        request = request.set(name, value);
    }
    match request.send_json(payload) {
        Ok(response) => {
            let status = response.status();
            let body = response
                .into_string()
                .map_err(|error| transport_error(url, &error.to_string()))?;
            Ok(HttpResult { status, body })
        }
        Err(ureq::Error::Status(_status, response)) => {
            let body = response.into_string().unwrap_or_default();
            Ok(HttpResult {
                status: _status,
                body,
            })
        }
        Err(error) => Err(transport_error(url, &error.to_string())),
    }
}

pub(crate) fn http_get_json(
    url: &str,
    headers: &[(&str, &str)],
    timeout_secs: u64,
) -> Result<(u16, serde_json::Value), KeresError> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .user_agent(USER_AGENT)
        .build();
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.set(name, value);
    }
    let outcome = match request.call() {
        Ok(response) => {
            let status = response.status();
            let value = parse_json_body(&response.into_string().unwrap_or_default())?;
            (status, value)
        }
        Err(ureq::Error::Status(status, response)) => {
            let body = response.into_string().unwrap_or_default();
            (status, serde_json::Value::String(body))
        }
        Err(error) => return Err(transport_error(url, &error.to_string())),
    };
    Ok(outcome)
}

fn parse_json_body(body: &str) -> Result<serde_json::Value, KeresError> {
    serde_json::from_str(body)
        .map_err(|error| invalid_response(format!("provider sent malformed JSON: {error}")))
}

fn transport_error(url: &str, detail: &str) -> KeresError {
    KeresError::new(
        "PROVIDER_NETWORK_ERROR",
        crate::errors::ErrorCategory::Agent,
        "could not reach the AI provider",
    )
    .with_context(sanitize_detail(url, detail))
}

fn sanitize_detail(url: &str, detail: &str) -> String {
    // Never include query strings: Gemini's REST API authenticates via the
    // `key=` query parameter and it must not leak into diagnostics.
    let bare = url.split(['?', '#']).next().unwrap_or(url);
    format!("{bare}: {detail}")
}

pub(crate) fn invalid_response(detail: impl Into<String>) -> KeresError {
    let detail = detail.into();
    let message = if detail.trim().is_empty() {
        "the AI provider response could not be understood".to_string()
    } else {
        format!("the AI provider response could not be understood: {detail}")
    };
    KeresError::new(
        "PROVIDER_INVALID_RESPONSE",
        crate::errors::ErrorCategory::Agent,
        message,
    )
    .with_context(detail)
}

/// Maps HTTP status (+ optional provider error body) onto Keres codes
/// (AI_PROVIDER_ARCHITECTURE §70).
pub(crate) fn normalize_http_error(provider: &str, status: u16, body: &str) -> KeresError {
    let detail = extract_provider_message(body).unwrap_or_default();
    let detail = truncate(&detail, 300);
    match status {
        401 | 403 => KeresError::provider_auth_failed(provider),
        429 => KeresError::provider_rate_limited(provider),
        // Billing walls are their own thing and must not read as "unexpected
        // response": observed live, an aggregator (402, "this request requires
        // more credits") and DeepSeek (402, "insufficient balance") both landed
        // in the catch-all arm, so a run reported a provider fault where the
        // account simply had nothing left to spend.
        402 => KeresError::new(
            "PROVIDER_OUT_OF_CREDITS",
            crate::errors::ErrorCategory::Agent,
            format!("the AI provider {provider} has no usable credit left for this request"),
        )
        .with_context(status_and_detail(status, detail)),
        408 => KeresError::new(
            "PROVIDER_TIMEOUT",
            crate::errors::ErrorCategory::Agent,
            "the AI provider took too long to respond",
        ),
        status if (500..600).contains(&status) => KeresError::new(
            "PROVIDER_UNAVAILABLE",
            crate::errors::ErrorCategory::Agent,
            format!("the AI provider {provider} is temporarily unavailable"),
        )
        .with_context(status_and_detail(status, detail)),
        400 | 404 | 413 | 422 => KeresError::new(
            "PROVIDER_REQUEST_REJECTED",
            crate::errors::ErrorCategory::Agent,
            format!("the AI provider {provider} rejected the request"),
        )
        .with_context(if_detail_or_status(detail, status)),
        _ => KeresError::new(
            "PROVIDER_UNAVAILABLE",
            crate::errors::ErrorCategory::Agent,
            format!("the AI provider {provider} returned an unexpected response"),
        )
        .with_context(status_and_detail(status, detail)),
    }
}

/// Context line carrying both the status and the provider's own words, with a
/// separator so the two never run together ("status 402Insufficient Balance"
/// read as one token and hid the reason). Pure, unit-tested.
fn status_and_detail(status: u16, detail: String) -> String {
    if detail.is_empty() {
        format!("status {status}")
    } else {
        format!("status {status}: {detail}")
    }
}

fn if_detail_or_status(detail: String, status: u16) -> String {
    if detail.is_empty() {
        format!("status {status}")
    } else {
        detail
    }
}

fn extract_provider_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let candidate = ["error", "message"]
        .iter()
        .find_map(|key| value.get(*key))
        .cloned()
        .or_else(|| Some(value.clone()));
    match candidate {
        Some(serde_json::Value::String(text)) => Some(text),
        Some(serde_json::Value::Object(map)) => map
            .get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string),
        _ => None,
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max).collect();
        format!("{cut}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_errors_normalize_to_stable_codes() {
        assert_eq!(
            normalize_http_error(
                "openai_compatible",
                401,
                r#"{"error":{"message":"bad key"}}"#
            )
            .code,
            "PROVIDER_AUTH_FAILED"
        );
        assert_eq!(
            normalize_http_error("anthropic", 429, "{}").code,
            "PROVIDER_RATE_LIMITED"
        );
        assert_eq!(
            normalize_http_error("google", 503, "").code,
            "PROVIDER_UNAVAILABLE"
        );
        assert_eq!(
            normalize_http_error("google", 400, "model not found").code,
            "PROVIDER_REQUEST_REJECTED"
        );
    }

    /// A billing wall is not a provider fault. Observed live: an aggregator
    /// ("this request requires more credits") and DeepSeek ("insufficient
    /// balance") both answered 402 and landed in the catch-all arm, so runs
    /// reported "unexpected response" for what is simply an empty account.
    #[test]
    fn payment_required_reports_credits_not_a_provider_fault() {
        let aggregator = normalize_http_error(
            "OpenRouter",
            402,
            r#"{"error":{"message":"This request requires more credits, or fewer max_tokens."}}"#,
        );
        assert_eq!(aggregator.code, "PROVIDER_OUT_OF_CREDITS");
        assert!(
            aggregator.message.contains("credit"),
            "message must name the real cause: {}",
            aggregator.message
        );
        assert_eq!(
            normalize_http_error(
                "DeepSeek",
                402,
                r#"{"error":{"message":"Insufficient Balance"}}"#
            )
            .code,
            "PROVIDER_OUT_OF_CREDITS"
        );
    }

    /// Status and the provider's own words must not run together: "status
    /// 402Insufficient Balance" read as one token and hid the reason.
    #[test]
    fn status_and_provider_detail_are_separated() {
        assert_eq!(status_and_detail(402, String::new()), "status 402");
        assert_eq!(
            status_and_detail(402, "Insufficient Balance".to_string()),
            "status 402: Insufficient Balance"
        );
        let error = normalize_http_error(
            "DeepSeek",
            402,
            r#"{"error":{"message":"Insufficient Balance"}}"#,
        );
        let context = error.context.unwrap_or_default();
        assert!(
            context.contains("status 402: Insufficient Balance"),
            "context: {context}"
        );
    }

    #[test]
    fn sanitize_detail_strips_query_strings_with_keys() {
        let sanitized = sanitize_detail(
            "https://example.com/v1/models?key=supersecret",
            "connection refused",
        );
        assert!(!sanitized.contains("supersecret"));
        assert!(sanitized.starts_with("https://example.com/v1/models"));
    }

    #[test]
    fn transport_errors_carry_category_and_no_secrets() {
        let error = transport_error("https://host.test/v1/chat?key=abc", "timeout");
        assert_eq!(error.code, "PROVIDER_NETWORK_ERROR");
        let json = serde_json::to_value(error.to_dto()).unwrap();
        assert_eq!(json["category"], "AGENT");
        assert!(!json["context"].as_str().unwrap().contains("abc"));
    }
}
