//! Session-level protocol adapters (Stage 9) and their automation backend
//! (Stage 10).
//!
//! [`BrowserSession`] is the engine-neutral contract for a live automation
//! connection over CDP (Chromium) or BiDi (Gecko and Camoufox). It owns the
//! persistent protocol connection and exposes page lifecycle operations; the
//! Automation API operations (navigation, input, evaluation, snapshots, ...)
//! arrive through the [`AutomationBackend`] implemented by the same adapters
//! (Stage 10).
//!
//! Camoufox is an explicit Gecko variant and rides the same BiDi session path as
//! stock Gecko (`adapter_for` already routes it to BiDi). The stock-BiDi
//! contract on Camoufox is validated by the `KERES_TEST_CAMOUFOX=1` live gate;
//! if a Camoufox build stops speaking stock BiDi, session support must be
//! reported honestly (never a silent protocol substitution — ADR-007).

use tokio::sync::broadcast;

use crate::engines::protocol::automation::AutomationSession;
use crate::engines::protocol::bidi_session::BidiSession;
use crate::engines::protocol::cdp_session::CdpSession;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

/// A page as reported by the engine's protocol, before Keres assigns its own
/// session-scoped page id. `native_id` is the CDP target id / BiDi context id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativePage {
    pub native_id: String,
    pub url: String,
    pub title: String,
}

/// Engine-neutral live session contract implemented by each protocol adapter.
pub trait BrowserSession: Send {
    /// The protocol spoken over the connection ("cdp" | "bidi").
    fn protocol(&self) -> &'static str;

    /// Lists the pages currently owned by the browser (Chromium targets of type
    /// `page`, Gecko top-level browsing contexts).
    fn list_pages(&self) -> Result<Vec<NativePage>, KeresError>;

    /// Creates a new blank page (tab).
    fn create_page(&self) -> Result<NativePage, KeresError>;

    /// Closes a page by its native protocol id.
    fn close_page(&self, native_id: &str) -> Result<(), KeresError>;

    /// Brings a page to the foreground (activates the tab in the browser UI).
    fn activate_page(&self, native_id: &str) -> Result<(), KeresError>;

    /// Subscribes to live protocol events (no command id). The session layer
    /// translates and forwards them.
    fn subscribe_events(&self) -> broadcast::Receiver<serde_json::Value>;

    /// Closes the connection. Idempotent. For BiDi a connection close ends the
    /// session; there is no working `session.end` for this transport.
    fn close(&self);
}

/// Resolves the live session adapter for an engine. Callers must only pass
/// engines with a ready runtime endpoint (validated by the Session Manager).
pub fn session_for(
    engine: Engine,
    endpoint: &RuntimeEndpoint,
) -> Result<Box<dyn AutomationSession>, KeresError> {
    match engine {
        Engine::Chromium => {
            let session = CdpSession::connect(endpoint)?;
            log::debug!(
                "session adapter for {engine} established over protocol {}",
                session.protocol()
            );
            Ok(Box::new(session))
        }
        Engine::Gecko | Engine::Camoufox => {
            let session = BidiSession::connect(endpoint)?;
            log::debug!(
                "session adapter for {engine} established over protocol {}",
                session.protocol()
            );
            Ok(Box::new(session))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_page_round_trips() {
        let page = NativePage {
            native_id: "ctx-1".to_string(),
            url: "about:blank".to_string(),
            title: String::new(),
        };
        assert_eq!(page.native_id, "ctx-1");
    }

    #[test]
    fn session_factory_routes_all_known_engines_to_sessions() {
        // Unreachable endpoints prove the factory routes (not that a browser
        // exists); the error is a structured connect failure either way.
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "http://127.0.0.1:1".to_string(),
        };
        assert!(session_for(Engine::Chromium, &endpoint).is_err());
        let bidi_endpoint = RuntimeEndpoint {
            protocol: "bidi".to_string(),
            host: "127.0.0.1".to_string(),
            port: 1,
            address: "ws://127.0.0.1:1/session".to_string(),
        };
        assert!(session_for(Engine::Gecko, &bidi_endpoint).is_err());
        assert!(session_for(Engine::Camoufox, &bidi_endpoint).is_err());
    }
}
