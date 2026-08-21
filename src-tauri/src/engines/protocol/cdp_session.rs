//! CDP session adapter (Stage 9).
//!
//! Wraps a persistent Chromium DevTools Protocol connection at the **browser**
//! level (the `/devtools/browser/<id>` WebSocket). Page lifecycle operations
//! map onto `Target.getTargets` / `Target.createTarget` / `Target.closeTarget`;
//! events (`Target.targetCreated`, `targetDestroyed`, `targetInfoChanged`) are
//! forwarded for page bookkeeping. Per-target sessions (needed for page-level
//! DOM/navigation/input automation) arrive with the Automation API (Stage 10).

use std::sync::Arc;

use tokio::sync::broadcast;

use crate::engines::chromium::cdp::status::probe_http;
use crate::engines::protocol::client::ProtocolClient;
use crate::engines::protocol::session::NativePage;
use crate::errors::KeresError;
use crate::runtime::model::RuntimeEndpoint;

pub struct CdpSession {
    client: Arc<ProtocolClient>,
}

impl CdpSession {
    pub fn connect(endpoint: &RuntimeEndpoint) -> Result<Self, KeresError> {
        // The browser-level WebSocket URL is only exposed with its browser id
        // (`/devtools/browser/<id>`); `/json/version` publishes it.
        let info = probe_http(endpoint)?;
        let client = tauri::async_runtime::block_on(ProtocolClient::connect(
            &info.web_socket_debugger_url,
            "cdp",
        ))?;
        Ok(Self { client })
    }
}

impl crate::engines::protocol::session::BrowserSession for CdpSession {
    fn protocol(&self) -> &'static str {
        "cdp"
    }

    fn list_pages(&self) -> Result<Vec<NativePage>, KeresError> {
        let result = self
            .client
            .command("Target.getTargets", serde_json::json!({}))?;
        let targets = result
            .get("targetInfos")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(targets
            .into_iter()
            .filter(|target| target.get("type").and_then(|v| v.as_str()) == Some("page"))
            .filter_map(|target| {
                let native_id = target.get("targetId")?.as_str()?.to_string();
                Some(NativePage {
                    native_id,
                    url: target
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    title: target
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
            })
            .collect())
    }

    fn create_page(&self) -> Result<NativePage, KeresError> {
        let result = self.client.command(
            "Target.createTarget",
            serde_json::json!({ "url": "about:blank" }),
        )?;
        let native_id = result
            .get("targetId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_cdp_connect_failed("createTarget returned no targetId")
            })?
            .to_string();
        // Fetch url/title from the fresh target.
        let info = self.client.command(
            "Target.getTargetInfo",
            serde_json::json!({ "targetId": native_id }),
        )?;
        let target_info = info.get("targetInfo").cloned().unwrap_or_default();
        Ok(NativePage {
            native_id,
            url: target_info
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            title: target_info
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
        })
    }

    fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
        self.client.command(
            "Target.closeTarget",
            serde_json::json!({ "targetId": native_id }),
        )?;
        Ok(())
    }

    fn subscribe_events(&self) -> broadcast::Receiver<serde_json::Value> {
        self.client.subscribe_events()
    }

    fn close(&self) {
        self.client.close();
    }
}
