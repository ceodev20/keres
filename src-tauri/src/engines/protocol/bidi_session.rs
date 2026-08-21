//! BiDi session adapter (Stage 9).
//!
//! Wraps a persistent WebDriver BiDi connection. **Shared by stock Gecko and the
//! Camoufox variant** — both expose a BiDi endpoint at `ws://<host>:<port>/session`
//! and are resolved through the same adapter (ADR-007: engine variants never
//! substitute protocols silently).
//!
//! BiDi facts that shape this adapter (verified live in Stage 5, `docs/protocols/BIDI.md`):
//! - a session is bound to its WebSocket: creating it via `session.new`, ending it
//!   by closing the connection (no working `session.end`);
//! - commands must be sent one at a time and awaited (flooding drops responses);
//! - subscriptions are established with `session.subscribe` after `session.new`.

use std::sync::Arc;

use tokio::sync::broadcast;

use crate::engines::protocol::client::ProtocolClient;
use crate::engines::protocol::session::NativePage;
use crate::errors::KeresError;
use crate::runtime::model::RuntimeEndpoint;

const PAGE_LIFECYCLE_EVENTS: &[&str] = &[
    "browsingContext.contextCreated",
    "browsingContext.contextDestroyed",
    "browsingContext.navigationStarted",
    "browsingContext.navigationCommitted",
    "browsingContext.domContentLoaded",
    "browsingContext.load",
    "log.entryAdded",
];

pub struct BidiSession {
    client: Arc<ProtocolClient>,
    #[allow(dead_code)]
    session_id: String,
}

impl BidiSession {
    pub fn connect(endpoint: &RuntimeEndpoint) -> Result<Self, KeresError> {
        let ws_url = format!("ws://{}:{}/session", endpoint.host, endpoint.port);
        let client = tauri::async_runtime::block_on(ProtocolClient::connect(&ws_url, "bidi"))?;
        let session_new =
            client.command("session.new", serde_json::json!({ "capabilities": {} }))?;
        let session_id = session_new
            .get("sessionId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_bidi_session_failed("session.new returned no sessionId")
            })?
            .to_string();
        // Subscribe to page lifecycle events. Sent one at a time and awaited.
        client.command(
            "session.subscribe",
            serde_json::json!({ "events": PAGE_LIFECYCLE_EVENTS }),
        )?;
        Ok(Self { client, session_id })
    }
}

impl crate::engines::protocol::session::BrowserSession for BidiSession {
    fn protocol(&self) -> &'static str {
        "bidi"
    }

    fn list_pages(&self) -> Result<Vec<NativePage>, KeresError> {
        let result = self.client.command(
            "browsingContext.getTree",
            serde_json::json!({ "maxDepth": 1 }),
        )?;
        let contexts = result
            .get("contexts")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(contexts
            .into_iter()
            .filter_map(|context| {
                let native_id = context.get("context")?.as_str()?.to_string();
                Some(NativePage {
                    native_id,
                    url: context
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    title: context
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
            "browsingContext.create",
            serde_json::json!({ "type": "tab" }),
        )?;
        let context = result.get("context").cloned().unwrap_or_default();
        let native_id = context
            .get("context")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                KeresError::engine_bidi_session_failed("browsingContext.create returned no context")
            })?
            .to_string();
        Ok(NativePage {
            native_id,
            url: context
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            title: context
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
        })
    }

    fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
        self.client.command(
            "browsingContext.close",
            serde_json::json!({ "context": native_id }),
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
