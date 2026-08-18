//! BiDi protocol adapter (Stage 6 §9).
//!
//! Maps Firefox's WebDriver BiDi endpoint onto the Keres protocol contract at
//! status level. As with CDP, nothing here is aware of profiles or Keres
//! business objects.

use std::sync::Arc;

use crate::engines::core::events::{string_field, BrowserEvent, BrowserEventKind, EventTranslator};
use crate::engines::core::mapping::{browser_from_bidi_status, page_from_bidi_context};
use crate::engines::protocol::{BrowserProtocol, ProtocolStatus};
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

/// The BiDi adapter. Stateless; safe to share.
pub struct BidiAdapter;

impl BrowserProtocol for BidiAdapter {
    #[allow(dead_code)] // contract metadata; invoked by the session stage
    fn engine(&self) -> Engine {
        Engine::Gecko
    }

    #[allow(dead_code)]
    fn protocol(&self) -> &'static str {
        "bidi"
    }

    fn probe_status(&self, endpoint: &RuntimeEndpoint) -> Result<ProtocolStatus, KeresError> {
        let status =
            tauri::async_runtime::block_on(crate::engines::gecko::bidi::status::probe(endpoint))?;
        let browser = browser_from_bidi_status(&status);
        let pages = status
            .contexts
            .iter()
            .map(page_from_bidi_context)
            .map(|page| serde_json::to_value(page).expect("page serializes"))
            .collect();
        Ok(ProtocolStatus::from_browser(browser, pages))
    }

    #[allow(dead_code)] // contract for the session stage (9)
    fn event_translator(&self) -> Arc<dyn EventTranslator> {
        Arc::new(BidiEventTranslator)
    }
}

/// Translates BiDi events onto the normalized vocabulary.
pub struct BidiEventTranslator;

impl EventTranslator for BidiEventTranslator {
    fn translate(&self, runtime_id: &str, event: &serde_json::Value) -> Option<BrowserEvent> {
        let method = string_field(event, "method")?;
        let params = event
            .get("params")
            .cloned()
            .unwrap_or(serde_json::Value::Null);

        let kind = match method.as_str() {
            "browsingContext.contextCreated" => BrowserEventKind::PageCreated,
            "browsingContext.contextDestroyed" => BrowserEventKind::PageClosed,
            "browsingContext.navigationStarted" => BrowserEventKind::NavigationStarted,
            "browsingContext.navigationCommitted"
            | "browsingContext.domContentLoaded"
            | "browsingContext.load" => BrowserEventKind::NavigationFinished,
            "log.entryAdded" => BrowserEventKind::ConsoleMessage,
            "network.beforeRequestSent" => BrowserEventKind::NetworkRequest,
            "network.responseCompleted" => BrowserEventKind::NetworkResponse,
            "download.started" => BrowserEventKind::DownloadStarted,
            "download.completed" => BrowserEventKind::DownloadFinished,
            _ => return None,
        };

        let mut data = serde_json::Map::new();
        if let Some(id) = params
            .get("context")
            .and_then(|value| value.as_str())
            .or_else(|| params.get("navigation").and_then(|value| value.as_str()))
            .or_else(|| params.get("downloadGuid").and_then(|value| value.as_str()))
        {
            data.insert("id".to_string(), serde_json::Value::String(id.to_string()));
        }
        if let Some(url) = params.get("url").and_then(|value| value.as_str()) {
            data.insert(
                "url".to_string(),
                serde_json::Value::String(url.to_string()),
            );
        }

        Some(BrowserEvent::new(
            kind,
            runtime_id,
            serde_json::Value::Object(data),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::core::browser::Browser;
    use crate::engines::gecko::bidi::status::{BidiContext, BidiStatus};

    #[test]
    fn probe_of_unreachable_endpoint_is_a_structured_error() {
        let endpoint = RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "ws://127.0.0.1:1/session".to_string(),
        };
        let error = BidiAdapter.probe_status(&endpoint).unwrap_err();
        assert_eq!(error.code, "ENGINE_BIDI_CONNECT_FAILED");
    }

    #[test]
    fn subscription_is_unsupported_at_status_level() {
        let endpoint = RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "ws://127.0.0.1:1/session".to_string(),
        };
        let error = BidiAdapter.subscribe(&endpoint).unwrap_err();
        assert_eq!(error.code, "ENGINE_FEATURE_UNSUPPORTED");
    }

    #[test]
    fn probe_status_maps_contexts_to_pages() {
        let status = BidiStatus {
            session_id: "s-1".to_string(),
            browser_name: "firefox".to_string(),
            browser_version: "153.0.4".to_string(),
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0)".to_string(),
            contexts: vec![BidiContext {
                id: "ctx-1".to_string(),
                url: "about:blank".to_string(),
                title: String::new(),
                user_context: Some("default".to_string()),
            }],
        };
        let browser: Browser = browser_from_bidi_status(&status);
        let status = ProtocolStatus::from_browser(
            browser,
            status
                .contexts
                .iter()
                .map(|context| serde_json::to_value(page_from_bidi_context(context)).unwrap())
                .collect(),
        );
        assert_eq!(status.protocol, "bidi");
        assert_eq!(status.pages.len(), 1);
        assert_eq!(status.pages[0]["id"], "ctx-1");
        assert_eq!(status.browser().version, "153.0.4");
    }

    #[test]
    fn translates_navigation_events() {
        let translator = BidiEventTranslator;
        let event = serde_json::json!({
            "method": "browsingContext.navigationStarted",
            "params": { "context": "ctx-1", "navigation": "nav-1", "url": "https://example.com" }
        });
        let translated = translator.translate("rt_1", &event).unwrap();
        assert_eq!(translated.kind, BrowserEventKind::NavigationStarted);
        assert_eq!(translated.data["id"], "ctx-1");
        assert_eq!(translated.data["url"], "https://example.com");
    }

    #[test]
    fn ignores_unknown_events() {
        let translator = BidiEventTranslator;
        let event = serde_json::json!({ "method": "input.domContentLoaded", "params": {} });
        assert!(translator.translate("rt_1", &event).is_none());
    }
}
