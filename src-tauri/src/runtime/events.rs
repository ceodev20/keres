use std::sync::RwLock;

use serde::Serialize;

use crate::runtime::model::{Engine, RuntimeEndpoint};

/// Engine-independent runtime events. Never contain sensitive data.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeEvent {
    RuntimeCreated {
        runtime_id: String,
        engine: Engine,
    },
    RuntimeStarting {
        runtime_id: String,
    },
    RuntimeStarted {
        runtime_id: String,
        process_id: u32,
        endpoint: Option<RuntimeEndpoint>,
    },
    RuntimeStopping {
        runtime_id: String,
    },
    RuntimeStopped {
        runtime_id: String,
    },
    RuntimeCrashed {
        runtime_id: String,
    },
    RuntimeFailed {
        runtime_id: String,
    },
    RuntimeRestarted {
        runtime_id: String,
    },
}

pub type EventSubscriber = Box<dyn Fn(&RuntimeEvent) + Send + Sync>;

/// In-process runtime event bus. Subscribers (e.g. the Tauri layer) receive
/// every published event. Consumers must not subscribe to engine protocols.
pub struct EventBus {
    subscribers: RwLock<Vec<EventSubscriber>>,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: EventSubscriber) {
        self.subscribers
            .write()
            .expect("event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: RuntimeEvent) {
        let subscribers = self.subscribers.read().expect("event bus lock poisoned");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_delivered_to_subscribers() {
        let bus = EventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        bus.publish(RuntimeEvent::RuntimeCreated {
            runtime_id: "rt_1".to_string(),
            engine: Engine::Chromium,
        });
        let events = received.lock().unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            RuntimeEvent::RuntimeCreated { runtime_id, engine } => {
                assert_eq!(runtime_id, "rt_1");
                assert_eq!(*engine, Engine::Chromium);
            }
            _ => panic!("unexpected event"),
        }
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let event = RuntimeEvent::RuntimeStopped {
            runtime_id: "rt_1".to_string(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "RUNTIME_STOPPED");
        assert_eq!(json["runtimeId"], "rt_1");
    }
}
