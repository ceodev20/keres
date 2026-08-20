//! Engine-neutral network events (Stage 8).
//!
//! Never contain credentials or full proxy URLs — only profile IDs, states,
//! and latency. Mirrors the profile/runtime event buses so the Tauri layer can
//! re-emit them to the frontend over a single channel.

use std::sync::RwLock;

use serde::Serialize;

use crate::network::model::NetworkState;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum NetworkEvent {
    #[serde(rename = "NETWORK_CONFIGURED")]
    Configured { profile_id: String },
    #[serde(rename = "NETWORK_TEST_STARTED")]
    TestStarted { profile_id: String },
    #[serde(rename = "NETWORK_TEST_COMPLETED")]
    TestCompleted {
        profile_id: String,
        state: NetworkState,
        latency_ms: Option<u64>,
    },
    #[serde(rename = "NETWORK_STATE_CHANGED")]
    StateChanged {
        profile_id: String,
        state: NetworkState,
    },
}

pub type NetworkEventSubscriber = Box<dyn Fn(&NetworkEvent) + Send + Sync>;

/// In-process network event bus. Subscribers (e.g. the Tauri layer) receive
/// every published event.
pub struct NetworkEventBus {
    subscribers: RwLock<Vec<NetworkEventSubscriber>>,
}

impl NetworkEventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: NetworkEventSubscriber) {
        self.subscribers
            .write()
            .expect("network event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: NetworkEvent) {
        let subscribers = self
            .subscribers
            .read()
            .expect("network event bus lock poisoned");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}

impl Default for NetworkEventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_delivered_to_subscribers() {
        let bus = NetworkEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        bus.publish(NetworkEvent::Configured {
            profile_id: "profile_1".to_string(),
        });
        let events = received.lock().unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            NetworkEvent::Configured { profile_id } => {
                assert_eq!(profile_id, "profile_1");
            }
            _ => panic!("unexpected event"),
        }
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let event = NetworkEvent::TestCompleted {
            profile_id: "profile_1".to_string(),
            state: NetworkState::Connected,
            latency_ms: Some(82),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "NETWORK_TEST_COMPLETED");
        assert_eq!(json["profileId"], "profile_1");
        assert_eq!(json["state"], "CONNECTED");
        assert_eq!(json["latencyMs"], 82);
    }
}
