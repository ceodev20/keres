//! Protocol abstraction (Stage 6 §9).
//!
//! The status-level adapter contract over automation protocols. Application
//! code talks to a [`BrowserProtocol`]; CDP (Chromium) and BiDi (Gecko) are
//! implementations. Full automation sessions arrive in a later stage; this
//! stage establishes status probing, event translation, and the subscription
//! boundary (currently `ENGINE_FEATURE_UNSUPPORTED`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::engines::core::browser::Browser;
use crate::engines::core::events::EventTranslator;
use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeEndpoint};

pub mod automation;
pub mod bidi;
pub mod bidi_session;
pub mod cdp;
pub mod cdp_session;
pub mod client;
pub mod js;
pub mod session;

pub use automation::{AutomationBackend, AutomationSession};
pub use session::{session_for, BrowserSession};

/// Normalized, protocol-neutral status snapshot. `pages` are serialized Keres
/// page objects (Stage 6 §10); engines may leave the list empty at status level.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolStatus {
    pub engine: Engine,
    pub protocol: String,
    pub version: String,
    pub user_agent: String,
    pub pages: Vec<serde_json::Value>,
}

impl ProtocolStatus {
    pub fn from_browser(browser: Browser, pages: Vec<serde_json::Value>) -> Self {
        Self {
            engine: browser.engine,
            protocol: browser.protocol,
            version: browser.version,
            user_agent: browser.user_agent,
            pages,
        }
    }

    /// Convenience accessor used by consumers that need the browser object.
    #[allow(dead_code)] // used by consumers once automation consumes status
    pub fn browser(&self) -> Browser {
        Browser {
            engine: self.engine,
            version: self.version.clone(),
            user_agent: self.user_agent.clone(),
            protocol: self.protocol.clone(),
        }
    }
}

/// Status-level contract each engine's protocol adapter implements.
pub trait BrowserProtocol: Send + Sync {
    /// The engine this adapter serves. Contract metadata for the session stage.
    #[allow(dead_code)]
    fn engine(&self) -> Engine;

    fn protocol(&self) -> &'static str;

    /// Probes a live endpoint and returns a normalized status snapshot.
    fn probe_status(&self, endpoint: &RuntimeEndpoint) -> Result<ProtocolStatus, KeresError>;

    /// Returns the adapter's native event translator. Consumed by the session
    /// layer (Stage 9) to normalize live protocol events.
    fn event_translator(&self) -> Arc<dyn EventTranslator>;

    /// Subscribes to the browser event stream. Not available until sessions
    /// (Stage 9); the default is a structured `ENGINE_FEATURE_UNSUPPORTED`.
    #[allow(dead_code)]
    fn subscribe(&self, _endpoint: &RuntimeEndpoint) -> Result<(), KeresError> {
        Err(KeresError::engine_feature_unsupported(
            self.protocol(),
            "event subscription",
        ))
    }
}

/// Returns the adapter for an engine. Registry-backed selection guarantees
/// only known engines reach this function.
pub fn adapter_for(engine: Engine) -> Arc<dyn BrowserProtocol> {
    match engine {
        Engine::Chromium => Arc::new(crate::engines::protocol::cdp::CdpAdapter),
        Engine::Gecko | Engine::Camoufox => Arc::new(crate::engines::protocol::bidi::BidiAdapter),
    }
}

/// The wire protocol an engine is served over (the family invariant the
/// session layer asserts: Camoufox rides BiDi just like stock Gecko).
pub fn protocol_for(engine: Engine) -> &'static str {
    match engine {
        Engine::Chromium => "cdp",
        Engine::Gecko | Engine::Camoufox => "bidi",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_status_round_trips_json() {
        let status = ProtocolStatus::from_browser(
            Browser {
                engine: Engine::Chromium,
                version: "Chrome/151.0.7922.138".to_string(),
                user_agent: "Mozilla/5.0".to_string(),
                protocol: "cdp".to_string(),
            },
            vec![],
        );
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["engine"], "chromium");
        let parsed: ProtocolStatus = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.browser().version, "Chrome/151.0.7922.138");
        assert_eq!(parsed.browser().protocol, "cdp");
    }

    #[test]
    fn adapters_are_resolvable_for_known_engines() {
        assert_eq!(adapter_for(Engine::Chromium).protocol(), "cdp");
        assert_eq!(adapter_for(Engine::Gecko).protocol(), "bidi");
        assert_eq!(adapter_for(Engine::Camoufox).protocol(), "bidi");
    }

    #[test]
    fn protocol_for_matches_the_adapter_family_for_every_engine() {
        // The session layer asserts this invariant when it spawns an event
        // forwarder; it must hold for every engine the registry can serve
        // (Camoufox rides BiDi like stock Gecko — a session whose engine is
        // Camoufox must NOT be treated as a Gecko mismatch).
        for engine in [Engine::Chromium, Engine::Gecko, Engine::Camoufox] {
            assert_eq!(
                adapter_for(engine).protocol(),
                protocol_for(engine),
                "adapter family for {engine:?}"
            );
        }
    }
}
