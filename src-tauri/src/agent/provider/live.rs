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

use crate::agent::model::ProviderKind;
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

/// Strips anything credential-shaped from a URL before printing: userinfo and
/// query/fragment. Base URLs carry no key by design, but diagnostics must
/// never be the place one leaks.
fn redact(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url);
    match base.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('@') {
            Some((_userinfo, host)) => format!("{scheme}://{host}"),
            None => base.to_string(),
        },
        None => base.to_string(),
    }
}

/// A known-good model per catalog kind, used ONLY to tell "this provider's
/// catalog picked an unusable model" apart from "this provider's endpoint or
/// adapter is broken". Not a product default â€” the diagnostic only.
const KNOWN_GOOD: &[(ProviderKind, &str)] = &[
    (ProviderKind::Openai, "gpt-4o-mini"),
    (ProviderKind::Anthropic, "claude-3-5-haiku-latest"),
    (ProviderKind::Google, "gemini-2.0-flash"),
    (ProviderKind::Openrouter, "openai/gpt-4o-mini"),
    (ProviderKind::Xai, "grok-2-latest"),
    (ProviderKind::Groq, "llama-3.3-70b-versatile"),
    (ProviderKind::Deepseek, "deepseek-chat"),
    (ProviderKind::Mistral, "mistral-small-latest"),
    (ProviderKind::Together, "meta-llama/Llama-3-8b-chat-hf"),
    (
        ProviderKind::Fireworks,
        "accounts/fireworks/models/llama-v3p1-8b-instruct",
    ),
    (ProviderKind::OllamaCloud, "llama3.2"),
    (ProviderKind::OllamaLocal, "llama3.2"),
    (ProviderKind::LmStudio, "local-model"),
];

/// Diagnoses the USER'S REAL stored provider configuration: for every
/// connected provider, does the key authenticate, does `/models` answer,
/// which model id the runtime would actually pick, and does a one-token
/// completion with THAT id work â€” plus a known-good id for comparison when
/// the picked one fails. Never prints keys; only host, counts, model ids and
/// error text.
///
/// ```text
/// KERES_TEST_PROVIDER_DIAG=1 cargo test --lib live_provider_config_diagnostic -- --ignored --nocapture
/// ```
#[test]
#[ignore = "live provider diagnostic; run explicitly"]
fn live_provider_config_diagnostic() {
    if std::env::var_os("KERES_TEST_PROVIDER_DIAG").is_none() {
        eprintln!("skipping: set KERES_TEST_PROVIDER_DIAG=1 to run the provider diagnostic");
        return;
    }
    use crate::agent::manager::{production_adapters, AiProviderManager};
    use crate::agent::store::AgentStore;
    use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};
    use std::sync::Arc;

    let data_dir = std::env::var("APPDATA")
        .map(|base| std::path::PathBuf::from(base).join("com.keres.browser"))
        .expect("APPDATA must resolve the Keres data dir");
    let manager = AiProviderManager::new(
        production_adapters(),
        Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
        AgentStore::new(data_dir.join("agents")),
    );

    for kind in ProviderKind::USER_SELECTABLE {
        let name = kind.display_name();
        if !manager.has_credentials(kind) {
            eprintln!("[{name}] no key stored, skipped");
            continue;
        }
        let Ok(adapter) = manager.adapter(kind) else {
            eprintln!("[{name}] FAIL: no adapter registered");
            continue;
        };
        let connection = match manager.connection_for_run(kind, "") {
            Ok(connection) => connection,
            Err(error) => {
                eprintln!("[{name}] FAIL: credentials unusable: {error}");
                continue;
            }
        };
        eprintln!(
            "[{name}] key: stored | base_url: {}",
            connection
                .base_url
                .as_deref()
                .map(redact)
                .unwrap_or_else(|| "(adapter default)".to_string())
        );
        // 1. Does /models answer, and what would the runtime pick from it?
        let listed = adapter.list_models(&connection);
        let picked = match &listed {
            Ok(models) => {
                let ids: Vec<&str> = models.iter().take(6).map(|m| m.id.as_str()).collect();
                eprintln!(
                    "[{name}] /models: ok, {} model(s); first: {}",
                    models.len(),
                    ids.join(", ")
                );
                models.first().map(|m| m.id.clone())
            }
            Err(error) => {
                eprintln!("[{name}] /models FAILED: {error}");
                None
            }
        };
        // 2. One tiny completion with the id the runtime would use.
        let probe = |model: &str| -> String {
            match adapter.complete(
                &connection,
                ChatRequest {
                    model: model.to_string(),
                    system: "Reply with the single word: ok".to_string(),
                    messages: vec![ChatMessage::user("ping")],
                    tools: vec![],
                    max_tokens: 16,
                    temperature: None,
                    timeout_secs: Some(45),
                },
            ) {
                Ok(response) => format!(
                    "ok (text={:?} chars, tool_calls={}, tokens in/out={:?}/{:?})",
                    response.text.as_deref().map(str::len).unwrap_or(0),
                    response.tool_calls.len(),
                    response.input_tokens,
                    response.output_tokens
                ),
                Err(error) => format!("FAILED: {error}"),
            }
        };
        if let Some(model) = picked.clone() {
            eprintln!(
                "[{name}] completion with runtime-picked '{model}': {}",
                probe(&model)
            );
        }
        // 3. Compare with a documented id for this kind: separates a bad
        //    catalog pick from a broken endpoint/adapter.
        if let Some((_, known)) = KNOWN_GOOD.iter().find(|(candidate, _)| *candidate == kind) {
            if picked.as_deref() != Some(*known) {
                eprintln!(
                    "[{name}] completion with known-good '{known}': {}",
                    probe(known)
                );
            }
        }
        eprintln!("---");
    }
    eprintln!("diagnostic complete (no keys printed)");
}
