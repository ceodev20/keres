//! Watch lifecycle events on `watch://event`.

use std::sync::RwLock;

use serde::Serialize;

use crate::watch::model::WatchEventKind;

pub const WATCH_EVENT_CHANNEL: &str = "watch://event";

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub enum WatchEventPayload {
    Armed {
        task_id: String,
        watcher_id: String,
        phase: String,
    },
    Disarmed {
        task_id: String,
        watcher_id: String,
    },
    Paused {
        task_id: String,
        watcher_id: String,
    },
    Resumed {
        task_id: String,
        watcher_id: String,
    },
    Triggered {
        task_id: String,
        watcher_id: String,
        event_type: WatchEventKind,
        key: String,
        summary: String,
    },
    Queued {
        task_id: String,
        watcher_id: String,
        pending: usize,
    },
    NeedsAttention {
        task_id: String,
        watcher_id: String,
        code: String,
        message: String,
    },
}

pub type WatchEventSubscriber = Box<dyn Fn(&WatchEventPayload) + Send + Sync>;

pub struct WatchEventBus {
    subscribers: RwLock<Vec<WatchEventSubscriber>>,
}

impl WatchEventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: WatchEventSubscriber) {
        self.subscribers
            .write()
            .expect("watch event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: WatchEventPayload) {
        let subscribers = self
            .subscribers
            .read()
            .expect("watch event bus lock poisoned");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}

impl Default for WatchEventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn events_are_tagged_and_carry_camel_case_fields() {
        let event = WatchEventPayload::Triggered {
            task_id: "task_1".into(),
            watcher_id: "watch_1".into(),
            event_type: WatchEventKind::ChildAdded,
            key: "k".into(),
            summary: "new item".into(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "TRIGGERED");
        assert_eq!(json["taskId"], "task_1");
        assert_eq!(json["eventType"], "child_added");
    }

    #[test]
    fn subscribers_receive_events() {
        let bus = WatchEventBus::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&seen);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(format!("{event:?}"));
        }));
        bus.publish(WatchEventPayload::Armed {
            task_id: "t".into(),
            watcher_id: "w".into(),
            phase: "armed".into(),
        });
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
