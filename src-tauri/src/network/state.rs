//! Per-profile network state (Stage 8).
//!
//! Network state answers "what is happening right now" and is kept separate
//! from the persistent configuration stored in the profile. It is transient
//! and in-memory, cleared when a profile is deleted.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::network::model::{NetworkState, NetworkStatus};
use crate::runtime::model::now_millis;

/// The default state shown when a profile has never been tested or launched.
pub const DEFAULT_STATE: NetworkState = NetworkState::Unknown;

/// A per-profile network status record plus the optional connection summary.
#[derive(Debug, Clone, PartialEq)]
struct StatusEntry {
    state: NetworkState,
    connection: Option<String>,
    latency_ms: Option<u64>,
    last_checked_at_ms: Option<u64>,
    error: Option<String>,
}

/// Thread-safe per-profile network status map.
pub struct NetworkStateMap {
    entries: Mutex<HashMap<String, StatusEntry>>,
}

impl NetworkStateMap {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub fn get(&self, profile_id: &str) -> NetworkStatus {
        let entries = self.entries.lock().expect("network state lock poisoned");
        let entry = entries.get(profile_id);
        NetworkStatus {
            profile_id: profile_id.to_string(),
            state: entry.map(|e| e.state).unwrap_or(DEFAULT_STATE),
            connection: entry.and_then(|e| e.connection.clone()),
            latency_ms: entry.and_then(|e| e.latency_ms),
            last_checked_at_ms: entry.and_then(|e| e.last_checked_at_ms),
            error: entry.and_then(|e| e.error.clone()),
        }
    }

    /// Marks a test as in progress.
    pub fn begin_test(&self, profile_id: &str) {
        self.update_entry(profile_id, |entry| {
            entry.state = NetworkState::Checking;
        });
    }

    /// Records a successful probe result.
    pub fn record_connected(
        &self,
        profile_id: &str,
        connection: impl Into<String>,
        latency_ms: u64,
    ) {
        self.update_entry(profile_id, |entry| {
            entry.state = NetworkState::Connected;
            entry.connection = Some(connection.into());
            entry.latency_ms = Some(latency_ms);
            entry.error = None;
        });
    }

    /// Records a probe failure with a stable error code.
    pub fn record_failure(&self, profile_id: &str, error_code: &str) {
        self.update_entry(profile_id, |entry| {
            entry.state = if error_code == "NETWORK_PROXY_TIMEOUT" {
                NetworkState::Degraded
            } else {
                NetworkState::Disconnected
            };
            entry.error = Some(error_code.to_string());
        });
    }

    /// Records an explicit error state (e.g. configuration invalid).
    pub fn record_error(&self, profile_id: &str, error_code: &str) {
        self.update_entry(profile_id, |entry| {
            entry.state = NetworkState::Error;
            entry.error = Some(error_code.to_string());
        });
    }

    /// Resets a profile's status to unknown (e.g. after the profile is
    /// deleted).
    pub fn clear(&self, profile_id: &str) {
        let mut entries = self.entries.lock().expect("network state lock poisoned");
        entries.remove(profile_id);
    }

    /// Drops all state. Used for shutdown sanity.
    #[allow(dead_code)]
    pub fn clear_all(&self) {
        let mut entries = self.entries.lock().expect("network state lock poisoned");
        entries.clear();
    }

    fn update_entry(&self, profile_id: &str, update: impl FnOnce(&mut StatusEntry)) {
        let mut entries = self.entries.lock().expect("network state lock poisoned");
        let entry = entries
            .entry(profile_id.to_string())
            .or_insert_with(|| StatusEntry {
                state: DEFAULT_STATE,
                connection: None,
                latency_ms: None,
                last_checked_at_ms: None,
                error: None,
            });
        update(entry);
        entry.last_checked_at_ms = Some(now_millis());
    }
}

impl Default for NetworkStateMap {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_state_by_default() {
        let map = NetworkStateMap::new();
        let status = map.get("profile_1");
        assert_eq!(status.state, NetworkState::Unknown);
        assert_eq!(status.state, DEFAULT_STATE);
    }

    #[test]
    fn begin_test_marks_checking() {
        let map = NetworkStateMap::new();
        map.begin_test("profile_1");
        assert_eq!(map.get("profile_1").state, NetworkState::Checking);
    }

    #[test]
    fn connected_records_connection_and_latency() {
        let map = NetworkStateMap::new();
        map.record_connected("profile_1", "SOCKS5 proxy.example.com:1080", 82);
        let status = map.get("profile_1");
        assert_eq!(status.state, NetworkState::Connected);
        assert_eq!(
            status.connection.as_deref(),
            Some("SOCKS5 proxy.example.com:1080")
        );
        assert_eq!(status.latency_ms, Some(82));
        assert!(status.last_checked_at_ms.is_some());
    }

    #[test]
    fn failure_records_disconnected_with_code() {
        let map = NetworkStateMap::new();
        map.record_failure("profile_1", "NETWORK_PROXY_UNAVAILABLE");
        let status = map.get("profile_1");
        assert_eq!(status.state, NetworkState::Disconnected);
        assert_eq!(status.error.as_deref(), Some("NETWORK_PROXY_UNAVAILABLE"));
    }

    #[test]
    fn timeout_maps_to_degraded() {
        let map = NetworkStateMap::new();
        map.record_failure("profile_1", "NETWORK_PROXY_TIMEOUT");
        assert_eq!(map.get("profile_1").state, NetworkState::Degraded);
    }

    #[test]
    fn clear_resets_to_unknown() {
        let map = NetworkStateMap::new();
        map.record_connected("profile_1", "http://h:1", 5);
        map.clear("profile_1");
        assert_eq!(map.get("profile_1").state, NetworkState::Unknown);
    }

    #[test]
    fn profiles_do_not_share_state() {
        let map = NetworkStateMap::new();
        map.record_connected("profile_a", "http://a:1", 5);
        assert_eq!(map.get("profile_b").state, NetworkState::Unknown);
    }
}
