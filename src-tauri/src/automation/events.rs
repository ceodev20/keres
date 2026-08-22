//! Automation events (Stage 10).
//!
//! Emitted on `automation://event`. Payloads carry identifiers, states, and
//! low-cardinality data — never cookies, tokens, page contents, or screenshots
//! (AGENTS.md §22/§28). The Audit Architecture (later stage) consumes these
//! structured events; the automation layer itself never becomes the audit
//! system.

use std::sync::RwLock;

use serde::Serialize;

use crate::automation::model::ActionStatus;

pub const AUTOMATION_EVENT_CHANNEL: &str = "automation://event";

/// Engine-neutral automation events.
///
/// The event vocabulary is the normalized contract for the Audit Architecture
/// (later stage). Several variants are produced once their feature stages land
/// (dialogs, downloads, network, console); they are established now so the
/// vocabulary stays stable.
#[allow(clippy::enum_variant_names)]
#[allow(dead_code)]
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum AutomationEvent {
    ActionStarted {
        session_id: String,
        action_id: String,
        operation: String,
    },
    ActionCompleted {
        session_id: String,
        action_id: String,
        operation: String,
        duration_ms: u64,
    },
    ActionFailed {
        session_id: String,
        action_id: String,
        operation: String,
        code: String,
    },
    ActionCancelled {
        session_id: String,
        action_id: String,
        operation: String,
    },
    NavigationStarted {
        session_id: String,
        page_id: String,
        url: String,
    },
    NavigationCompleted {
        session_id: String,
        page_id: String,
        url: String,
        http_status: Option<u16>,
    },
    NavigationFailed {
        session_id: String,
        page_id: String,
        url: String,
        code: String,
    },
    DialogOpened {
        session_id: String,
        page_id: String,
        kind: String,
    },
    DialogClosed {
        session_id: String,
        page_id: String,
    },
    ConsoleMessage {
        session_id: String,
        page_id: String,
        level: String,
        text: String,
    },
    PageError {
        session_id: String,
        page_id: String,
        text: String,
    },
    DownloadStarted {
        session_id: String,
        download_id: String,
        url: String,
        filename: String,
    },
    DownloadFinished {
        session_id: String,
        download_id: String,
        url: String,
    },
    NetworkRequest {
        session_id: String,
        page_id: String,
        request_id: String,
        url: String,
        method: String,
    },
    NetworkResponse {
        session_id: String,
        page_id: String,
        request_id: String,
        url: String,
        status: Option<u16>,
    },
    PermissionDenied {
        session_id: String,
        operation: String,
        owner: String,
    },
}

pub type AutomationEventSubscriber = Box<dyn Fn(&AutomationEvent) + Send + Sync>;

/// In-process automation event bus. Mirrors the session/runtime bus pattern.
pub struct AutomationEventBus {
    subscribers: RwLock<Vec<AutomationEventSubscriber>>,
}

impl AutomationEventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: AutomationEventSubscriber) {
        self.subscribers
            .write()
            .expect("automation event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: AutomationEvent) {
        let subscribers = self
            .subscribers
            .read()
            .expect("automation event bus lock poisoned");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}

impl Default for AutomationEventBus {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper to build an `ActionCompleted` event from common fields.
pub fn action_event(
    bus: &AutomationEventBus,
    session_id: &str,
    action_id: &str,
    operation: &str,
    status: ActionStatus,
    duration_ms: u64,
) {
    let event = match status {
        ActionStatus::Completed => AutomationEvent::ActionCompleted {
            session_id: session_id.to_string(),
            action_id: action_id.to_string(),
            operation: operation.to_string(),
            duration_ms,
        },
        ActionStatus::Cancelled => AutomationEvent::ActionCancelled {
            session_id: session_id.to_string(),
            action_id: action_id.to_string(),
            operation: operation.to_string(),
        },
        ActionStatus::Failed | ActionStatus::Timeout => AutomationEvent::ActionFailed {
            session_id: session_id.to_string(),
            action_id: action_id.to_string(),
            operation: operation.to_string(),
            code: "ACTION_FAILED".to_string(),
        },
    };
    bus.publish(event);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_delivered_to_subscribers() {
        let bus = AutomationEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        bus.publish(AutomationEvent::ActionStarted {
            session_id: "s_1".to_string(),
            action_id: "action_1".to_string(),
            operation: "navigate".to_string(),
        });
        assert_eq!(received.lock().unwrap().len(), 1);
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let event = AutomationEvent::ActionCancelled {
            session_id: "s_1".to_string(),
            action_id: "action_1".to_string(),
            operation: "click".to_string(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "ACTION_CANCELLED");
        assert_eq!(json["actionId"], "action_1");
    }

    #[test]
    fn channel_constant_is_stable() {
        assert_eq!(AUTOMATION_EVENT_CHANNEL, "automation://event");
    }

    #[test]
    fn action_event_helper_publishes_completed() {
        let bus = AutomationEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        action_event(
            &bus,
            "s_1",
            "action_1",
            "navigate",
            ActionStatus::Completed,
            12,
        );
        let events = received.lock().unwrap();
        assert!(matches!(
            events[0],
            AutomationEvent::ActionCompleted {
                duration_ms: 12,
                ..
            }
        ));
    }
}
