//! The channel object model of the Playwright protocol (Stage 12B).
//!
//! Playwright's protocol is object-oriented on the wire: every browser
//! concept is a *channel* with a guid, and channels reference each other by
//! guid inside their initializers. The client rebuilds the object tree from
//! the `__create__` messages it receives.
//!
//! Keres' model is different on purpose: a **profile** is the persistent
//! identity, a **session** is a governed context, and a **page** is a tab.
//! The mapping Playwright expects is:
//!
//! ```text
//! Playwright Browser          -> the session's runtime/engine
//! Playwright BrowserContext   -> one Keres session
//! Playwright Page             -> one Keres page
//! Playwright Frame            -> the page's main frame
//! ```
//!
//! The `BrowserContext` ↔ session mapping is 1:1 on purpose (ADR-012 §6):
//! a Playwright context must never accidentally merge persistent Keres
//! profile state with another profile.

use std::collections::HashMap;

/// The Keres-side meaning of a protocol channel.
#[derive(Debug, Clone)]
pub enum Channel {
    /// The `Playwright` object: the entry point for browser types.
    Playwright,
    /// One of the three browser types (`chromium`, `firefox`, `webkit`).
    BrowserType { name: String },
    /// The browser itself. Keres exposes exactly one: the session's engine.
    Browser {
        session_id: String,
        engine: String,
        version: String,
    },
    /// A browser context. Maps 1:1 onto a Keres session.
    BrowserContext { session_id: String },
    /// A page (tab).
    Page { session_id: String, page_id: String },
    /// A frame inside a page.
    Frame { session_id: String, page_id: String },
    /// A channel Keres exposes for shape-compatibility only (the debugger,
    /// the tracing channel, the API request context, the Android and Electron
    /// placeholders). Keres implements none of their behaviour, and every
    /// command on them fails with an explicit "not supported" error rather
    /// than a silent success.
    Opaque,
}

/// The registry of live channels for one connection.
#[derive(Debug, Default)]
pub struct ChannelRegistry {
    channels: HashMap<String, Channel>,
}

impl ChannelRegistry {
    pub fn new() -> Self {
        Self {
            channels: HashMap::new(),
        }
    }

    /// Registers a channel under `guid`.
    pub fn insert(&mut self, guid: &str, channel: Channel) {
        self.channels.insert(guid.to_string(), channel);
    }

    /// Looks a channel up.
    pub fn get(&self, guid: &str) -> Option<&Channel> {
        self.channels.get(guid)
    }

    /// Iterates over the live channels.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Channel)> {
        self.channels.iter()
    }

    /// The guid of the channel that addresses a given page, if any.
    pub fn page_guid(&self, page_id: &str) -> Option<String> {
        self.channels
            .iter()
            .find_map(|(guid, channel)| match channel {
                Channel::Page { page_id: owner, .. } if owner == page_id => Some(guid.clone()),
                _ => None,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_addressed_by_guid() {
        let mut registry = ChannelRegistry::new();
        registry.insert(
            "ctx-1",
            Channel::BrowserContext {
                session_id: "s1".to_string(),
            },
        );
        assert!(matches!(
            registry.get("ctx-1"),
            Some(Channel::BrowserContext { session_id }) if session_id == "s1"
        ));
        assert!(registry.get("missing").is_none());
    }

    #[test]
    fn a_page_is_found_by_its_page_id() {
        let mut registry = ChannelRegistry::new();
        registry.insert(
            "page-1",
            Channel::Page {
                session_id: "s1".to_string(),
                page_id: "p1".to_string(),
            },
        );
        assert_eq!(registry.page_guid("p1"), Some("page-1".to_string()));
        assert_eq!(registry.page_guid("other"), None);
    }
}
