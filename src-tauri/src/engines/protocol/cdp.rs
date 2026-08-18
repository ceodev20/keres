//! CDP protocol adapter (Stage 6 §9).
//!
//! Maps Chromium's DevTools Protocol onto the Keres protocol contract at status
//! level. Nothing here is aware of profiles or Keres business objects beyond the
//! normalized vocabulary.

use std::sync::Arc;

use crate::engines::chromium::cdp::status::probe_http;
use crate::engines::core::events::{string_field, BrowserEvent, BrowserEventKind, EventTranslator};
use crate::engines::protocol::BrowserProtocol;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

/// The CDP adapter. Stateless; safe to share.
pub struct CdpAdapter;

impl BrowserProtocol for CdpAdapter {
    #[allow(dead_code)] // contract metadata; invoked by the session stage
    fn engine(&self) -> Engine {
        Engine::Chromium
    }

    #[allow(dead_code)]
    fn protocol(&self) -> &'static str {
        "cdp"
    }

    fn probe_status(
        &self,
        endpoint: &RuntimeEndpoint,
    ) -> Result<crate::engines::protocol::ProtocolStatus, KeresError> {
        let info = probe_http(endpoint)?;
        // Prove the automation endpoint is live end-to-end: fetch the browser
        // version over the DevTools WebSocket, exactly as the runtime does.
        let version = tauri::async_runtime::block_on(
            crate::engines::chromium::cdp::client::get_version(&info.web_socket_debugger_url),
        )?;
        let browser = crate::engines::core::mapping::browser_from_cdp_version(&version);
        // The HTTP status probe does not enumerate pages; page discovery
        // arrives with the session layer.
        Ok(crate::engines::protocol::ProtocolStatus::from_browser(
            browser,
            vec![],
        ))
    }

    #[allow(dead_code)] // contract for the session stage (9)
    fn event_translator(&self) -> Arc<dyn EventTranslator> {
        Arc::new(CdpEventTranslator)
    }
}

/// Translates CDP events onto the normalized vocabulary.
pub struct CdpEventTranslator;

impl EventTranslator for CdpEventTranslator {
    fn translate(&self, runtime_id: &str, event: &serde_json::Value) -> Option<BrowserEvent> {
        let method = string_field(event, "method")?;
        let params = event
            .get("params")
            .cloned()
            .unwrap_or(serde_json::Value::Null);

        let kind = match method.as_str() {
            "Target.targetCreated" => BrowserEventKind::PageCreated,
            "Target.targetDestroyed" => BrowserEventKind::PageClosed,
            "Page.frameStartedNavigating" => BrowserEventKind::NavigationStarted,
            "Page.frameNavigated" | "Page.frameStoppedLoading" | "Page.loadEventFired" => {
                BrowserEventKind::NavigationFinished
            }
            "Runtime.consoleAPICalled" => BrowserEventKind::ConsoleMessage,
            "Network.requestWillBeSent" => BrowserEventKind::NetworkRequest,
            "Network.responseReceived" => BrowserEventKind::NetworkResponse,
            "Download.willBegin" => BrowserEventKind::DownloadStarted,
            "Download.downloadProgress"
                if params.get("state").and_then(|value| value.as_str()) == Some("completed") =>
            {
                BrowserEventKind::DownloadFinished
            }
            _ => return None,
        };

        let mut data = serde_json::Map::new();
        if let Some(id) = params
            .get("targetId")
            .and_then(|value| value.as_str())
            .or_else(|| params.get("frameId").and_then(|value| value.as_str()))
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

    #[test]
    fn unreachable_endpoint_is_a_structured_error() {
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "http://127.0.0.1:1".to_string(),
        };
        let error = CdpAdapter.probe_status(&endpoint).unwrap_err();
        assert_eq!(error.code, "ENGINE_CDP_CONNECT_FAILED");
    }

    #[test]
    fn subscription_is_unsupported_at_status_level() {
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "http://127.0.0.1:1".to_string(),
        };
        let error = CdpAdapter.subscribe(&endpoint).unwrap_err();
        assert_eq!(error.code, "ENGINE_FEATURE_UNSUPPORTED");
    }

    #[test]
    fn translates_navigation_events() {
        let translator = CdpEventTranslator;
        let event = serde_json::json!({
            "method": "Page.frameStartedNavigating",
            "params": { "frameId": "frame-1", "url": "https://example.com" }
        });
        let translated = translator.translate("rt_1", &event).unwrap();
        assert_eq!(translated.kind, BrowserEventKind::NavigationStarted);
        assert_eq!(translated.runtime_id, "rt_1");
        assert_eq!(translated.data["id"], "frame-1");
        assert_eq!(translated.data["url"], "https://example.com");
    }

    #[test]
    fn translates_download_completion_only_at_completed_state() {
        let translator = CdpEventTranslator;
        let started = serde_json::json!({
            "method": "Download.downloadProgress",
            "params": { "downloadGuid": "dl-1", "state": "inProgress" }
        });
        assert!(translator.translate("rt_1", &started).is_none());

        let completed = serde_json::json!({
            "method": "Download.downloadProgress",
            "params": { "downloadGuid": "dl-1", "state": "completed" }
        });
        let translated = translator.translate("rt_1", &completed).unwrap();
        assert_eq!(translated.kind, BrowserEventKind::DownloadFinished);
        assert_eq!(translated.data["id"], "dl-1");
    }

    #[test]
    fn ignores_unknown_events() {
        let translator = CdpEventTranslator;
        let event = serde_json::json!({ "method": "Debugger.scriptParsed", "params": {} });
        assert!(translator.translate("rt_1", &event).is_none());
    }
}
