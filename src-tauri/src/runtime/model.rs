use serde::{Deserialize, Serialize};

use crate::fingerprint::manifest::EnvironmentManifest;
use crate::runtime::state::RuntimeState;

/// Identifies a browser engine family. Stage 2 treats this purely as data:
/// the runtime never depends on engine-specific behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Chromium,
    Gecko,
    /// The patched Gecko variant (Camoufox). Additive and explicit: it is only
    /// reached through an explicit engine choice, never automatic selection.
    Camoufox,
}

impl std::fmt::Display for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Engine::Chromium => write!(f, "chromium"),
            Engine::Gecko => write!(f, "gecko"),
            Engine::Camoufox => write!(f, "camoufox"),
        }
    }
}

/// A generic runtime endpoint. Stage 2 must not assume every engine exposes
/// the same protocol (Chromium -> CDP, Gecko -> BiDi in later stages).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEndpoint {
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub address: String,
}

/// Capability flags reported by the runtime provider. Capabilities are
/// discovered from the provider, never hard-coded in the shared runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCapabilities {
    pub automation: bool,
    pub screenshots: bool,
    pub snapshots: bool,
    pub javascript: bool,
    pub downloads: bool,
    pub network_control: bool,
    pub protocol: String,
}

impl Default for RuntimeCapabilities {
    fn default() -> Self {
        Self {
            automation: false,
            screenshots: false,
            snapshots: false,
            javascript: false,
            downloads: false,
            network_control: false,
            protocol: "unknown".to_string(),
        }
    }
}

/// Resource limits governing runtime behavior. Stage 2 established the typed
/// defaults; Stage 15 enforces the session quota (previously a bare constant)
/// and validates all fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceLimits {
    pub max_concurrent_runtimes: usize,
    pub max_concurrent_sessions: usize,
    pub startup_timeout_ms: u64,
    pub shutdown_timeout_ms: u64,
    pub health_check_interval_ms: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_concurrent_runtimes: 8,
            max_concurrent_sessions: 64,
            startup_timeout_ms: 30_000,
            shutdown_timeout_ms: 5_000,
            health_check_interval_ms: 2_000,
        }
    }
}

/// Configuration required to create a runtime. Engine-specific flags do not
/// belong here; they belong to engine providers in later stages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub runtime_id: String,
    pub engine: Engine,
    pub profile_id: Option<String>,
    /// Browser user-data directory. `None` for profile-less runtimes, which use
    /// a provider-owned scratch directory instead.
    pub profile_data_dir: Option<std::path::PathBuf>,
    /// Proxy server URL for the runtime (Stage 8). `None` means direct.
    pub proxy_url: Option<String>,
    pub headless: bool,
    pub startup_url: Option<String>,
    pub chromium_browser: Option<String>,
    /// The profile's browser environment (Stage 7). `None` for profile-less
    /// runtimes. The engine provider translates this into launch arguments or
    /// profile preferences; the runtime itself never mutates it.
    pub environment: Option<EnvironmentManifest>,
    /// Workspace-scoped folder every browser download is written into.
    pub downloads_dir: Option<std::path::PathBuf>,
    pub resource_limits: ResourceLimits,
}

/// Health snapshot for a runtime. Sensitive data is never included.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeHealth {
    pub process_alive: bool,
    pub endpoint_available: bool,
    pub state: RuntimeState,
    pub last_check_at_ms: Option<u64>,
    pub last_error: Option<String>,
    pub uptime_ms: u64,
}

/// A stable snapshot of a runtime, safe to expose over IPC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDescriptor {
    pub runtime_id: String,
    pub engine: Engine,
    pub provider_id: String,
    pub version: String,
    pub state: RuntimeState,
    pub process_id: Option<u32>,
    pub endpoint: Option<RuntimeEndpoint>,
    pub started_at_ms: Option<u64>,
    /// Wall-clock duration of the most recent successful start (Stage 15).
    /// Distinct from `started_at_ms`, which is elapsed-since-start (uptime) —
    /// the historical misnomer is documented rather than silently repurposed.
    pub startup_duration_ms: Option<u64>,
    pub created_at_ms: u64,
    pub capabilities: RuntimeCapabilities,
    pub health: RuntimeHealth,
    pub profile_id: Option<String>,
}

/// Current unix timestamp in milliseconds.
pub fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&Engine::Chromium).unwrap(),
            "\"chromium\""
        );
        assert_eq!(serde_json::to_string(&Engine::Gecko).unwrap(), "\"gecko\"");
        assert_eq!(
            serde_json::to_string(&Engine::Camoufox).unwrap(),
            "\"camoufox\""
        );
    }

    #[test]
    fn endpoint_serializes_camel_case() {
        let endpoint = RuntimeEndpoint {
            protocol: "cdp".to_string(),
            host: "127.0.0.1".to_string(),
            port: 9222,
            address: "http://127.0.0.1:9222".to_string(),
        };
        let json = serde_json::to_value(endpoint).unwrap();
        assert_eq!(json["host"], "127.0.0.1");
        assert_eq!(json["port"], 9222);
    }

    #[test]
    fn default_capabilities_are_disabled() {
        let caps = RuntimeCapabilities::default();
        assert!(!caps.automation);
        assert!(!caps.snapshots);
        assert_eq!(caps.protocol, "unknown");
    }

    #[test]
    fn default_resource_limits_are_sane() {
        let limits = ResourceLimits::default();
        assert!(limits.max_concurrent_runtimes > 0);
        assert!(limits.max_concurrent_sessions > 0);
        assert!(limits.startup_timeout_ms > 0);
        assert!(limits.shutdown_timeout_ms < limits.startup_timeout_ms);
        assert!(limits.health_check_interval_ms > 0);
    }

    #[test]
    fn descriptor_serializes_expected_fields() {
        let descriptor = RuntimeDescriptor {
            runtime_id: "rt_1".to_string(),
            engine: Engine::Chromium,
            provider_id: "dummy".to_string(),
            version: "0.0.0".to_string(),
            state: RuntimeState::Running,
            process_id: Some(1234),
            endpoint: None,
            started_at_ms: Some(5),
            startup_duration_ms: Some(1234),
            created_at_ms: 1000,
            capabilities: RuntimeCapabilities::default(),
            health: RuntimeHealth {
                process_alive: true,
                endpoint_available: false,
                state: RuntimeState::Running,
                last_check_at_ms: Some(1000),
                last_error: None,
                uptime_ms: 5,
            },
            profile_id: None,
        };
        let json = serde_json::to_value(&descriptor).unwrap();
        assert_eq!(json["runtimeId"], "rt_1");
        assert_eq!(json["state"], "RUNNING");
        assert_eq!(json["engine"], "chromium");
        assert_eq!(json["processId"], 1234);
        assert_eq!(json["startupDurationMs"], 1234);
        assert_eq!(json["health"]["processAlive"], true);
    }
}
