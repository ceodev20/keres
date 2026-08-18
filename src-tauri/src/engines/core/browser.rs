//! Common browser abstractions (Stage 6 §4).
//!
//! These are the Keres-owned object types that will back the automation and
//! session layers (Stages 9-10). Stage 6 establishes the type foundation and
//! the protocol mapping contract; live objects arrive with automation.
//!
//! Objects carry identifiers, never content: cookies here are metadata
//! descriptors, not credential material, and nothing in this module reads or
//! stores browsing data.
//!
//! Several types are deliberately not yet constructed in production code;
//! `dead_code` is suppressed until the session and automation stages populate
//! them against live browsers.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

use crate::runtime::model::Engine;

/// A browser runtime instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Browser {
    pub engine: Engine,
    pub version: String,
    pub user_agent: String,
    pub protocol: String,
}

/// A browser context: the isolation unit between groups of tabs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserContext {
    pub id: String,
    pub user_context: Option<String>,
}

/// A browsing context Keres exposes as a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    pub url: String,
    pub title: String,
    /// Owning context id, when known (BiDi `userContext`).
    pub context: Option<String>,
}

/// A frame within a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub id: String,
    pub parent: Option<String>,
    pub url: String,
}

/// A target as reported by an engine's protocol (CDP target / BiDi context).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: String,
    pub kind: String,
    pub url: String,
}

/// A browser window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub id: String,
}

/// Cookie metadata. Never contains the cookie value. `expires` is a unix epoch
/// in seconds when the cookie is not a session cookie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cookie {
    pub name: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub session: bool,
    pub expires: Option<u64>,
}

/// Per-origin storage summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Storage {
    pub origin: String,
    pub size_bytes: u64,
}

/// A download tracked by the automation layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub state: String,
}

/// A network request observed by the automation layer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkRequest {
    pub id: String,
    pub url: String,
    pub method: String,
    pub state: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_serializes_camel_case() {
        let page = Page {
            id: "ctx-1".to_string(),
            url: "about:blank".to_string(),
            title: String::new(),
            context: Some("default".to_string()),
        };
        let json = serde_json::to_value(page).unwrap();
        assert_eq!(json["id"], "ctx-1");
        assert_eq!(json["context"], "default");
    }

    #[test]
    fn browser_carries_engine_and_protocol() {
        let browser = Browser {
            engine: Engine::Gecko,
            version: "153.0.4".to_string(),
            user_agent: "Mozilla/5.0".to_string(),
            protocol: "bidi".to_string(),
        };
        assert_eq!(browser.engine, Engine::Gecko);
        assert_eq!(browser.protocol, "bidi");
    }

    #[test]
    fn cookie_round_trips_without_value() {
        let cookie = Cookie {
            name: "sessionid".to_string(),
            domain: ".example.com".to_string(),
            path: "/".to_string(),
            secure: true,
            http_only: true,
            session: false,
            expires: Some(1_700_000_000),
        };
        let json = serde_json::to_value(&cookie).unwrap();
        assert_eq!(json["name"], "sessionid");
        assert_eq!(json.get("value"), None);
    }
}
