//! Session and page events (Stage 9 §21).
//!
//! Emitted on `session://event`. Payloads carry identifiers, states, and
//! low-cardinality data — never cookies, tokens, page contents, or proxy
//! credentials (AGENTS.md §22/§28).

use std::sync::{Arc, RwLock};

use serde::Serialize;

use crate::engines::core::events::BrowserEventKind;
use crate::runtime::model::Engine;
use crate::session::model::{PageModel, SessionOwner};

/// Engine-neutral session and page events.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum SessionEvent {
    SessionCreated {
        session_id: String,
        runtime_id: String,
        engine: Engine,
        owner: SessionOwner,
    },
    SessionReady {
        session_id: String,
    },
    SessionActive {
        session_id: String,
    },
    /// Emitted by the Stage 9 foundation vocabulary; idle policies arrive later.
    #[allow(dead_code)]
    SessionIdle {
        session_id: String,
    },
    SessionInterrupted {
        session_id: String,
        reason: String,
    },
    /// Forward contract for recovery; Stage 9 does not auto-restore sessions
    /// after a runtime crash (recovery boundaries in the stage plan).
    #[allow(dead_code)]
    SessionRecovering {
        session_id: String,
    },
    #[allow(dead_code)]
    SessionRecovered {
        session_id: String,
    },
    SessionFailed {
        session_id: String,
        code: Option<String>,
    },
    SessionClosing {
        session_id: String,
    },
    SessionClosed {
        session_id: String,
    },
    PageCreated {
        session_id: String,
        page: PageModel,
    },
    PageClosed {
        session_id: String,
        page_id: String,
    },
    PageUpdated {
        session_id: String,
        page: PageModel,
    },
    /// Forward contract; page crash reporting needs per-target sessions (Stage 10).
    #[allow(dead_code)]
    PageCrashed {
        session_id: String,
        page_id: String,
    },
    /// A normalized browser event (navigation started/finished, download
    /// started, ...) scoped to its owning session. `runtime_id` preserves the
    /// underlying runtime contract (see `engines/core/events.rs`).
    BrowserEvent {
        session_id: String,
        runtime_id: String,
        kind: BrowserEventKind,
        data: serde_json::Value,
    },
}

pub type SessionEventSubscriber = Arc<dyn Fn(&SessionEvent) + Send + Sync>;

/// In-process session event bus. Mirrors the runtime and profile event buses.
pub struct SessionEventBus {
    subscribers: RwLock<Vec<SessionEventSubscriber>>,
}

impl SessionEventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: SessionEventSubscriber) {
        self.subscribers
            .write()
            .expect("session event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: SessionEvent) {
        // Snapshot the Arc'd callbacks and release the bus lock before calling
        // anyone. Subscribers may re-enter the manager (for example capture
        // looks up the just-created session) or subscribe; holding the bus
        // read lock across callbacks turned that into a deadlock.
        let subscribers = self
            .subscribers
            .read()
            .expect("session event bus lock poisoned")
            .clone();
        for subscriber in subscribers {
            subscriber(&event);
        }
    }
}

impl Default for SessionEventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_delivered_to_subscribers() {
        let bus = SessionEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Arc::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        bus.publish(SessionEvent::SessionCreated {
            session_id: "s_1".to_string(),
            runtime_id: "rt_1".to_string(),
            engine: Engine::Chromium,
            owner: SessionOwner::User { id: None },
        });
        let events = received.lock().unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            SessionEvent::SessionCreated { session_id, .. } => {
                assert_eq!(session_id, "s_1");
            }
            _ => panic!("unexpected event"),
        }
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let event = SessionEvent::SessionClosed {
            session_id: "s_1".to_string(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "SESSION_CLOSED");
        assert_eq!(json["sessionId"], "s_1");
    }

    #[test]
    fn page_event_serializes_without_secrets() {
        let page = PageModel {
            page_id: "page_1".to_string(),
            session_id: "s_1".to_string(),
            native_id: "target-1".to_string(),
            url: "https://example.com".to_string(),
            title: "Example".to_string(),
            state: crate::session::model::PageState::Ready,
            created_at_ms: 1,
        };
        let json = serde_json::to_value(SessionEvent::PageCreated {
            session_id: "s_1".to_string(),
            page,
        })
        .unwrap();
        assert_eq!(json["type"], "PAGE_CREATED");
        assert_eq!(json["page"]["pageId"], "page_1");
        assert_eq!(json["page"]["nativeId"], "target-1");
    }
}
