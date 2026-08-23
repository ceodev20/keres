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
    /// A crashed or failed runtime was explicitly recovered (Stage 15). Emitted
    /// after a successful recovery start, never for silent auto-restores of
    /// sessions.
    RuntimeRecovered {
        runtime_id: String,
    },
}

pub type EventSubscriber = Box<dyn Fn(&RuntimeEvent) + Send + Sync>;

/// Token identifying one subscription, returned by [`EventBus::subscribe`] and
/// accepted by [`EventBus::unsubscribe`] so long-lived consumers can detach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionId(pub(crate) u64);

/// In-process runtime event bus. Subscribers (e.g. the Tauri layer) receive
/// every published event. Consumers must not subscribe to engine protocols.
///
/// Stage 15 adds token-based unsubscribe: previously detachment was impossible,
/// which forced every long-lived consumer to keep a permanent `alive` flag.
pub struct EventBus {
    subscribers: RwLock<Vec<Option<(u64, EventSubscriber)>>>,
    next_id: std::sync::atomic::AtomicU64,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
            next_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    pub fn subscribe(&self, subscriber: EventSubscriber) -> SubscriptionId {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.subscribers
            .write()
            .expect("event bus lock poisoned")
            .push(Some((id, subscriber)));
        SubscriptionId(id)
    }

    /// Detaches the subscription identified by `id`. Unknown tokens are
    /// ignored. Currently exercised by unit tests; kept public so long-lived
    /// consumers (gateway pumps, future windows) can detach mid-session.
    #[allow(dead_code)]
    pub fn unsubscribe(&self, id: SubscriptionId) {
        let mut subscribers = self.subscribers.write().expect("event bus lock poisoned");
        subscribers.retain(|slot| slot.as_ref().map(|(slot_id, _)| *slot_id) != Some(id.0));
    }

    pub fn publish(&self, event: RuntimeEvent) {
        let subscribers = self.subscribers.read().expect("event bus lock poisoned");
        for slot in subscribers.iter().flatten() {
            (slot.1)(&event);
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

    #[test]
    fn unsubscribe_stops_delivery() {
        let bus = EventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(0usize));
        let captured = std::sync::Arc::clone(&received);
        let subscription = bus.subscribe(Box::new(move |_event| {
            *captured.lock().unwrap() += 1;
        }));
        bus.publish(RuntimeEvent::RuntimeStopped {
            runtime_id: "rt_1".to_string(),
        });
        bus.unsubscribe(subscription);
        bus.publish(RuntimeEvent::RuntimeStopped {
            runtime_id: "rt_2".to_string(),
        });
        assert_eq!(*received.lock().unwrap(), 1);
    }

    #[test]
    fn unsubscribing_an_unknown_token_is_a_no_op() {
        let bus = EventBus::new();
        bus.unsubscribe(SubscriptionId(999));
    }

    #[test]
    fn recovered_event_serializes_with_type_tag() {
        let event = RuntimeEvent::RuntimeRecovered {
            runtime_id: "rt_9".to_string(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "RUNTIME_RECOVERED");
        assert_eq!(json["runtimeId"], "rt_9");
    }
}
