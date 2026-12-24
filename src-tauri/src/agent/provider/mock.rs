//! Deterministic scripted provider (Stage 19 test support).
//!
//! Never selectable in production: the IPC layer refuses to bind an agent to
//! [`ProviderKind::Mock`] and the UI never offers it. It exists so agent-loop
//! tests are deterministic and free (AI_PROVIDER_ARCHITECTURE §80–81) and so
//! the gated live check can drive a real browser without network AI.

use super::{
    ChatRequest, ChatResponse, ModelInfo, NormalizedToolCall, ProviderAdapter, ProviderConnection,
};
use crate::errors::KeresError;

/// A closure-driven responder: `scripted` is the static special case; dynamic
/// tests read the request (e.g. an earlier tool result) the way a real model
/// would.
pub type MockResponder = dyn Fn(&ChatRequest) -> Result<ChatResponse, KeresError> + Send + Sync;

pub struct MockAdapter {
    respond: Box<MockResponder>,
}

impl MockAdapter {
    pub fn scripted(responses: Vec<ChatResponse>) -> Self {
        let script = std::sync::Mutex::new(responses);
        Self::with_response(move |_request| {
            let mut script = script.lock().expect("mock script lock");
            if script.is_empty() {
                return Err(super::invalid_response(
                    "mock provider script exhausted; tests must enqueue enough turns",
                ));
            }
            Ok(script.remove(0))
        })
    }

    /// A closure-driven mock: the response can depend on the request (e.g.
    /// reading an earlier tool result exactly the way a real model would).
    pub fn with_response(
        respond: impl Fn(&ChatRequest) -> Result<ChatResponse, KeresError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            respond: Box::new(respond),
        }
    }

    /// Convenience builder for one tool-call turn.
    #[allow(dead_code)]
    pub fn tool_call(name: &str, arguments: serde_json::Value) -> Self {
        Self::scripted(vec![ChatResponse {
            text: None,
            tool_calls: vec![NormalizedToolCall {
                id: format!("mock_{name}"),
                name: name.to_string(),
                arguments,
                thought_signature: None,
            }],
            input_tokens: Some(1),
            output_tokens: Some(1),

            finish_reason: None,
        }])
    }
}

impl ProviderAdapter for MockAdapter {
    fn kind(&self) -> crate::agent::model::ProviderKind {
        crate::agent::model::ProviderKind::Mock
    }

    fn known_models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo {
            id: "mock-model".to_string(),
            supports_tools: true,
            context_window: Some(8_192),
            vision: false,
        }]
    }

    fn list_models(&self, _connection: &ProviderConnection) -> Result<Vec<ModelInfo>, KeresError> {
        Ok(self.known_models())
    }

    fn complete(
        &self,
        _connection: &ProviderConnection,
        request: ChatRequest,
    ) -> Result<ChatResponse, KeresError> {
        (self.respond)(&request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_script_in_order_then_errors_honestly() {
        let adapter = MockAdapter::scripted(vec![
            ChatResponse {
                text: Some("one".into()),
                ..Default::default()
            },
            ChatResponse {
                text: Some("two".into()),
                ..Default::default()
            },
        ]);
        let connection = ProviderConnection {
            api_key: String::new(),
            base_url: None,
        };
        let request = ChatRequest {
            model: String::new(),
            system: String::new(),
            messages: vec![],
            tools: vec![],
            max_tokens: 16,
            temperature: None,
            timeout_secs: None,
        };
        assert_eq!(
            adapter
                .complete(&connection, request.clone())
                .unwrap()
                .text
                .as_deref(),
            Some("one")
        );
        assert_eq!(
            adapter
                .complete(&connection, request.clone())
                .unwrap()
                .text
                .as_deref(),
            Some("two")
        );
        // An exhausted script is an error, never a silent success.
        assert!(adapter.complete(&connection, request).is_err());
    }
}
