//! Live AI-provider gate (test-only).
//!
//! Exercises the REAL OpenAI-compatible adapter against a reachable
//! endpoint (xAI, OpenAI, Ollama, â€¦) using credentials supplied through the
//! environment â€” never committed, never printed. Matches
//! AI_PROVIDER_ARCHITECTURE Â§15 (env-based secrets) and the house rule that
//! live checks are skipped unless explicitly enabled.
//!
//! ```text
//! KERES_TEST_PROVIDER_LIVE=1
//! KERES_PROVIDER_LIVE_KEY=â€¦        (required)
//! KERES_PROVIDER_LIVE_BASE_URL=â€¦   (optional override, e.g. https://api.x.ai/v1)
//! KERES_PROVIDER_LIVE_MODEL=â€¦      (optional; defaults to first listed model)
//! ```

#![cfg(test)]

use crate::agent::provider::openai_compat::OpenAiCompatAdapter;
use crate::agent::provider::{ChatMessage, ChatRequest, ProviderAdapter, ProviderConnection};

#[test]
fn live_openai_compatible_list_and_complete() {
    if std::env::var_os("KERES_TEST_PROVIDER_LIVE").is_none() {
        eprintln!(
            "skipping: set KERES_TEST_PROVIDER_LIVE=1 (+ KERES_PROVIDER_LIVE_KEY \
             [/ _BASE_URL / _MODEL]) to run the live provider gate"
        );
        return;
    }
    let api_key = std::env::var("KERES_PROVIDER_LIVE_KEY")
        .expect("KERES_PROVIDER_LIVE_KEY must contain the API key");
    let connection = ProviderConnection {
        api_key,
        base_url: std::env::var("KERES_PROVIDER_LIVE_BASE_URL").ok(),
    };
    let adapter = OpenAiCompatAdapter::new();

    // 1. Authentication + discovery: listing models proves the key works
    //    without spending tokens (Â§27 lightweight health checks).
    let models = adapter
        .list_models(&connection)
        .expect("model listing should succeed with a valid key");
    assert!(!models.is_empty(), "provider listed zero models");
    eprintln!("live gate: {} models discoverable", models.len());

    // 2. One minimal completion round-trip (tiny token budget).
    let model = std::env::var("KERES_PROVIDER_LIVE_MODEL").unwrap_or_else(|_| models[0].id.clone());
    let response = adapter
        .complete(
            &connection,
            ChatRequest {
                model,
                system: "You are a connectivity probe. Reply with the single word: ok".to_string(),
                messages: vec![ChatMessage::user("ping")],
                tools: vec![],
                max_tokens: 16,
                temperature: None,
                timeout_secs: None,
            },
        )
        .expect("completion should succeed");
    eprintln!(
        "live gate: completion ok (text={} chars, tool_calls={}, tokens in/out={:?}/{:?})",
        response.text.as_ref().map(|t| t.len()).unwrap_or(0),
        response.tool_calls.len(),
        response.input_tokens,
        response.output_tokens,
    );
    // Honest assertion: SOMETHING came back â€” content or a tool call.
    assert!(
        response
            .text
            .as_deref()
            .map(|t| !t.is_empty())
            .unwrap_or(false)
            || response.has_tool_calls(),
        "provider returned an empty response"
    );
}
