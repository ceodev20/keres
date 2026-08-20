//! Network state and probe vocabulary (Stage 8).
//!
//! The *configuration* model (`ProfileNetwork`, `ProxyConfig`, ...) lives in
//! `profile/model.rs` because it is persisted with the profile. This module
//! holds the *live* network vocabulary: per-profile state, IPC-safe status
//! snapshots, test results, and the transient resolved proxy used to build
//! engine launch material.

use serde::{Deserialize, Serialize};

use crate::profile::model::ProxyProtocol;

/// Live per-profile network state. Mirrors how `ProfileState` separates
/// persistent configuration from runtime status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NetworkState {
    #[default]
    Unknown,
    Checking,
    Connected,
    Degraded,
    Disconnected,
    Error,
}

/// IPC-safe snapshot of a profile's network status. Never contains proxy
/// URLs or credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub profile_id: String,
    pub state: NetworkState,
    /// Human-readable connection description, e.g. "SOCKS5 proxy.example.com:1080".
    pub connection: Option<String>,
    pub latency_ms: Option<u64>,
    pub last_checked_at_ms: Option<u64>,
    /// Stable error code when `state` is `Error`/`Disconnected`, else `None`.
    pub error: Option<String>,
}

/// Result of a user-initiated network test. `detail` is plain-language and safe
/// to show; `error_code` is the stable machine-readable failure (if any).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTestResult {
    pub profile_id: String,
    pub ok: bool,
    pub state: NetworkState,
    pub latency_ms: u64,
    pub checked_at_ms: u64,
    pub detail: String,
    pub error_code: Option<String>,
}

/// A parsed proxy target produced by [`crate::network::proxy::parse_proxy_url`].
/// `userinfo` is retained only to be rejected at the Gecko boundary, where
/// credentials are not representable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyTarget {
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    pub userinfo: Option<(String, String)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_state_serializes_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&NetworkState::Checking).unwrap(),
            "\"CHECKING\""
        );
        assert_eq!(
            serde_json::to_string(&NetworkState::Connected).unwrap(),
            "\"CONNECTED\""
        );
    }

    #[test]
    fn status_serializes_camel_case_without_url() {
        let status = NetworkStatus {
            profile_id: "profile_1".to_string(),
            state: NetworkState::Connected,
            connection: Some("SOCKS5 proxy.example.com:1080".to_string()),
            latency_ms: Some(82),
            last_checked_at_ms: Some(1000),
            error: None,
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["profileId"], "profile_1");
        assert_eq!(json["state"], "CONNECTED");
        assert_eq!(json["connection"], "SOCKS5 proxy.example.com:1080");
        assert!(json.get("url").is_none());
    }
}
