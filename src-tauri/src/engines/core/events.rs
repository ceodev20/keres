//! Normalized browser events (Stage 6 §11).
//!
//! Engine adapters translate native protocol events into these Keres events so
//! the session and automation layers (Stages 9-10) never depend on CDP or BiDi
//! event names. Stage 6 establishes the event vocabulary and the translation
//! contract; live event streaming from running browsers arrives with sessions.
//!
//! Event payloads are identifiers and low-cardinality state — never cookies,
//! tokens, or browsing content.
//!
//! Stage 6 establishes the event vocabulary and translation contract. The
//! session stage (9) subscribes to live event streams and invokes translators,
//! so the types here are not yet produced by production code paths.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

/// The normalized browser event vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum BrowserEventKind {
    PageCreated,
    PageClosed,
    NavigationStarted,
    NavigationFinished,
    NavigationFailed,
    ConsoleMessage,
    DownloadStarted,
    DownloadFinished,
    NetworkRequest,
    NetworkResponse,
    ConnectionOpened,
    ConnectionClosed,
}

/// A translated browser event. `runtime_id` scopes the event to its runtime;
/// `data` is protocol-neutral context (ids, urls, states).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserEvent {
    pub kind: BrowserEventKind,
    pub runtime_id: String,
    pub data: serde_json::Value,
    pub at_ms: u64,
}

impl BrowserEvent {
    pub fn new(
        kind: BrowserEventKind,
        runtime_id: impl Into<String>,
        data: serde_json::Value,
    ) -> Self {
        Self {
            kind,
            runtime_id: runtime_id.into(),
            data,
            at_ms: crate::runtime::model::now_millis(),
        }
    }
}

/// Contract implemented by each engine's protocol adapter: it knows the native
/// event shape and maps it onto the normalized vocabulary. `translate` returns
/// `None` for events Keres does not (yet) surface. `runtime_id` scopes the
/// translated event to its runtime.
pub trait EventTranslator: Send + Sync {
    fn translate(
        &self,
        runtime_id: &str,
        protocol_event: &serde_json::Value,
    ) -> Option<BrowserEvent>;
}

/// A shared helper for translators: reads a string field defensively. Protocol
/// payloads vary across engines, so translators must never assume field shape.
pub fn string_field(value: &serde_json::Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(|field| field.as_str())
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixtureTranslator;

    impl EventTranslator for FixtureTranslator {
        fn translate(&self, runtime_id: &str, event: &serde_json::Value) -> Option<BrowserEvent> {
            let kind = match string_field(event, "method")?.as_str() {
                "contextCreated" => BrowserEventKind::PageCreated,
                "contextDestroyed" => BrowserEventKind::PageClosed,
                "navigationStarted" => BrowserEventKind::NavigationStarted,
                _ => return None,
            };
            Some(BrowserEvent::new(kind, runtime_id, event.clone()))
        }
    }

    #[test]
    fn translator_maps_known_events() {
        let translator = FixtureTranslator;
        let event = serde_json::json!({ "method": "contextCreated" });
        let translated = translator.translate("rt_1", &event).unwrap();
        assert_eq!(translated.kind, BrowserEventKind::PageCreated);
        assert_eq!(translated.runtime_id, "rt_1");
    }

    #[test]
    fn translator_ignores_unknown_events() {
        let translator = FixtureTranslator;
        let event = serde_json::json!({ "method": "somethingElse" });
        assert!(translator.translate("rt_1", &event).is_none());
    }

    #[test]
    fn event_serializes_without_secrets() {
        let event = BrowserEvent::new(
            BrowserEventKind::NavigationFinished,
            "rt_1",
            serde_json::json!({ "url": "https://example.com" }),
        );
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["kind"], "NAVIGATION_FINISHED");
        assert_eq!(json["runtimeId"], "rt_1");
        assert_eq!(json["data"]["url"], "https://example.com");
    }

    #[test]
    fn string_field_returns_none_for_missing_or_non_string() {
        let value = serde_json::json!({ "id": 5, "name": "abc" });
        assert_eq!(string_field(&value, "missing"), None);
        assert_eq!(string_field(&value, "id"), None);
        assert_eq!(string_field(&value, "name").as_deref(), Some("abc"));
    }
}
