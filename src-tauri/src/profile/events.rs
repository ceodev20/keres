use std::sync::RwLock;

use serde::Serialize;

/// Engine-neutral profile events. Never contain sensitive data — only profile
/// IDs and, where relevant, the bound runtime ID.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all_fields = "camelCase")]
pub enum ProfileEvent {
    #[serde(rename = "PROFILE_CREATED")]
    Created { profile_id: String },
    #[serde(rename = "PROFILE_UPDATED")]
    Updated { profile_id: String },
    #[serde(rename = "PROFILE_DELETED")]
    Deleted { profile_id: String },
    #[serde(rename = "PROFILE_LAUNCHED")]
    Launched {
        profile_id: String,
        runtime_id: String,
    },
    #[serde(rename = "PROFILE_STOPPED")]
    Stopped { profile_id: String },
    #[serde(rename = "PROFILE_LOCKED")]
    Locked {
        profile_id: String,
        runtime_id: String,
    },
    #[serde(rename = "PROFILE_UNLOCKED")]
    Unlocked { profile_id: String },
    /// A profile opted into auto-restart exhausted its crash-recovery budget
    /// (Stage 15). The user must act explicitly now.
    #[serde(rename = "PROFILE_AUTO_RESTART_EXHAUSTED")]
    AutoRestartExhausted {
        profile_id: String,
        runtime_id: String,
    },
}

pub type ProfileEventSubscriber = Box<dyn Fn(&ProfileEvent) + Send + Sync>;

/// In-process profile event bus. Subscribers (e.g. the Tauri layer) receive
/// every published event. Mirrors the runtime `EventBus`.
pub struct ProfileEventBus {
    subscribers: RwLock<Vec<ProfileEventSubscriber>>,
}

impl ProfileEventBus {
    pub fn new() -> Self {
        Self {
            subscribers: RwLock::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber: ProfileEventSubscriber) {
        self.subscribers
            .write()
            .expect("profile event bus lock poisoned")
            .push(subscriber);
    }

    pub fn publish(&self, event: ProfileEvent) {
        let subscribers = self
            .subscribers
            .read()
            .expect("profile event bus lock poisoned");
        for subscriber in subscribers.iter() {
            subscriber(&event);
        }
    }
}

impl Default for ProfileEventBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_delivered_to_subscribers() {
        let bus = ProfileEventBus::new();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        bus.subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        bus.publish(ProfileEvent::Created {
            profile_id: "profile_1".to_string(),
        });
        let events = received.lock().unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            ProfileEvent::Created { profile_id } => {
                assert_eq!(profile_id, "profile_1");
            }
            _ => panic!("unexpected event"),
        }
    }

    #[test]
    fn events_serialize_with_type_tag() {
        let event = ProfileEvent::Launched {
            profile_id: "profile_1".to_string(),
            runtime_id: "runtime_1".to_string(),
        };
        let json = serde_json::to_value(event).unwrap();
        assert_eq!(json["type"], "PROFILE_LAUNCHED");
        assert_eq!(json["profileId"], "profile_1");
        assert_eq!(json["runtimeId"], "runtime_1");
    }
}
