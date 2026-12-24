use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::state::RuntimeState;

pub const PROFILE_SCHEMA_VERSION: u32 = 3;

/// A profile's preferred engine family. `Automatic` resolves to the first
/// provider available at launch time. The profile layer treats this purely as
/// data: it never depends on engine-specific behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileEngine {
    #[default]
    Automatic,
    Chromium,
    Gecko,
    /// The patched Gecko variant (Camoufox). Explicit choice only; automatic
    /// selection never resolves to it.
    Camoufox,
}

impl std::fmt::Display for ProfileEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileEngine::Automatic => write!(f, "automatic"),
            ProfileEngine::Chromium => write!(f, "chromium"),
            ProfileEngine::Gecko => write!(f, "gecko"),
            ProfileEngine::Camoufox => write!(f, "camoufox"),
        }
    }
}

/// A profile environment preset. Stage 3 stores environments as data with safe
/// defaults; applying environment behavior belongs to the engine and fingerprint
/// stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProfileEnvironment {
    #[default]
    Standard,
    Private,
    Automation,
    Developer,
    Custom,
}

impl std::fmt::Display for ProfileEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileEnvironment::Standard => write!(f, "standard"),
            ProfileEnvironment::Private => write!(f, "private"),
            ProfileEnvironment::Automation => write!(f, "automation"),
            ProfileEnvironment::Developer => write!(f, "developer"),
            ProfileEnvironment::Custom => write!(f, "custom"),
        }
    }
}

/// Profile network mode. `Proxy` is representable and validated at the data
/// level; applying a proxy belongs to the network layer (Stage 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkMode {
    #[default]
    Direct,
    Proxy,
}

impl std::fmt::Display for NetworkMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetworkMode::Direct => write!(f, "direct"),
            NetworkMode::Proxy => write!(f, "proxy"),
        }
    }
}

/// Proxy protocol used by a profile's proxy connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyProtocol {
    #[default]
    Http,
    Https,
    Socks5,
}

impl std::fmt::Display for ProxyProtocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProxyProtocol::Http => write!(f, "http"),
            ProxyProtocol::Https => write!(f, "https"),
            ProxyProtocol::Socks5 => write!(f, "socks5"),
        }
    }
}

/// How a proxy authenticates. `Credentials` holds only a reference to a
/// credential stored in the OS keyring — never the secret itself.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(
    rename_all = "camelCase",
    tag = "type",
    rename_all_fields = "camelCase"
)]
pub enum ProxyAuth {
    #[default]
    None,
    Credentials {
        credential_id: String,
    },
}

/// Proxy endpoint configuration attached to a profile. Contains no secrets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    pub protocol: ProxyProtocol,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub auth: ProxyAuth,
}

/// DNS resolution strategy. Stage 8 reserves the field with a single value:
/// the engine manages DNS. Custom DNS behavior is future work and must not be
/// faked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DnsMode {
    #[default]
    Automatic,
}

/// Network configuration attached to a profile. Never stores credentials.
///
/// `proxy` and `dns_mode` are defaulted on deserialization so schema v1 files
/// (which carried only `mode`) migrate cleanly: an old proxy profile keeps
/// `mode: "proxy"` with `proxy: None`, which validation refuses at launch with
/// an explicit error instead of silently connecting direct.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileNetwork {
    pub mode: NetworkMode,
    #[serde(default)]
    pub proxy: Option<ProxyConfig>,
    #[serde(default)]
    pub dns_mode: DnsMode,
}

/// Persistent profile metadata. Contains configuration only — never cookies,
/// tokens, or credentials. One profile = one metadata file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMetadata {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub engine: ProfileEngine,
    pub environment: ProfileEnvironment,
    pub network: ProfileNetwork,
    pub startup_url: Option<String>,
    pub headless: bool,
    /// Opt-in automatic relaunch after the runtime crashes (Stage 15).
    /// Default off. Never restores sessions; capped by an in-memory budget.
    #[serde(default)]
    pub auto_restart: bool,
    #[serde(default)]
    pub chromium_browser: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

impl ProfileMetadata {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        name: String,
        engine: ProfileEngine,
        environment: ProfileEnvironment,
        network: ProfileNetwork,
        startup_url: Option<String>,
        headless: bool,
        created_at_ms: u64,
    ) -> Self {
        Self {
            schema_version: PROFILE_SCHEMA_VERSION,
            id,
            name,
            engine,
            environment,
            network,
            startup_url,
            headless,
            auto_restart: false,
            chromium_browser: String::new(),
            created_at_ms,
            updated_at_ms: created_at_ms,
        }
    }
}

/// Derived live state of a profile. This is never persisted: it is computed
/// from the runtime registry (or marks unreadable profiles as `Error`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProfileState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Crashed,
    Error,
}

impl ProfileState {
    pub fn from_runtime(state: RuntimeState) -> Self {
        match state {
            RuntimeState::Starting => ProfileState::Starting,
            RuntimeState::Running => ProfileState::Running,
            RuntimeState::Stopping => ProfileState::Stopping,
            RuntimeState::Crashed => ProfileState::Crashed,
            RuntimeState::Failed => ProfileState::Error,
            RuntimeState::Created | RuntimeState::Stopped => ProfileState::Stopped,
        }
    }
}

/// An IPC-safe snapshot of a profile: persistent metadata merged with the live
/// runtime state. `data_dir` is exposed for diagnostics only. `error` carries a
/// stable error code when the profile could not be loaded or its browser data
/// is missing (e.g. `PROFILE_DATA_MISSING`, `PROFILE_DATA_CORRUPTED`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileDescriptor {
    pub id: String,
    pub name: String,
    pub engine: ProfileEngine,
    pub environment: ProfileEnvironment,
    pub network: ProfileNetwork,
    pub startup_url: Option<String>,
    pub headless: bool,
    pub auto_restart: bool,
    pub chromium_browser: String,
    pub status: ProfileState,
    pub runtime_id: Option<String>,
    pub error: Option<String>,
    pub data_dir: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Input for creating a profile. Only `name` is required; safe defaults are
/// generated for everything else. `appearance` pins the browser OS signals
/// (`host` = this machine, `windows`/`linux`/`macos`/`android`/`ios` = pinned
/// choice that travels with the profile, ADR-035); `None` mirrors the
/// machine. `device` picks the device class (`desktop`/`laptop`/`tablet`/
/// `mobile`, Stage 30); `None` keeps the legacy seed-drawn desktop/laptop.
/// Mobile devices require a mobile OS pin and vice versa — incoherent pairs
/// fail creation with a message, never silent coercion.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileRequest {
    pub name: String,
    pub engine: Option<ProfileEngine>,
    pub environment: Option<ProfileEnvironment>,
    pub appearance: Option<String>,
    pub device: Option<String>,
    pub network: Option<ProfileNetwork>,
    pub startup_url: Option<String>,
    pub headless: Option<bool>,
    pub auto_restart: Option<bool>,
    pub chromium_browser: Option<String>,
}

/// Partial update applied to a profile. `None` fields are left unchanged;
/// `clear_startup_url` explicitly removes the start page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProfileRequest {
    pub name: Option<String>,
    pub engine: Option<ProfileEngine>,
    pub environment: Option<ProfileEnvironment>,
    pub network: Option<ProfileNetwork>,
    pub startup_url: Option<String>,
    #[serde(default)]
    pub clear_startup_url: Option<bool>,
    pub headless: Option<bool>,
    pub auto_restart: Option<bool>,
    pub chromium_browser: Option<String>,
}

/// Validates the metadata schema version. Unknown versions are rejected instead
/// of being silently rewritten, so profile data is never lost.
///
/// Schema v1 (Stage 3, `mode` only) migrates to v2: `proxy` and `dns_mode` are
/// defaulted during deserialization. Schema v2 migrates to v3 (Stage 15):
/// `auto_restart` is defaulted to `false` — an explicit opt-in is never
/// invented for existing profiles.
pub fn migrate(metadata: ProfileMetadata) -> Result<ProfileMetadata, KeresError> {
    match metadata.schema_version {
        1 | 2 => {
            let mut metadata = metadata;
            metadata.schema_version = PROFILE_SCHEMA_VERSION;
            Ok(metadata)
        }
        PROFILE_SCHEMA_VERSION => Ok(metadata),
        version => Err(KeresError::profile_data_corrupted(format!(
            "profile {} metadata schema version {version} is not supported (expected {PROFILE_SCHEMA_VERSION})",
            metadata.id
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProfileMetadata {
        ProfileMetadata::new(
            "profile_1".to_string(),
            "Marketing".to_string(),
            ProfileEngine::Automatic,
            ProfileEnvironment::Standard,
            ProfileNetwork::default(),
            None,
            false,
            1000,
        )
    }

    #[test]
    fn default_engine_serializes_as_automatic() {
        assert_eq!(
            serde_json::to_string(&ProfileEngine::Automatic).unwrap(),
            "\"automatic\""
        );
        assert_eq!(
            serde_json::to_string(&ProfileEngine::Chromium).unwrap(),
            "\"chromium\""
        );
        assert_eq!(
            serde_json::to_string(&ProfileEngine::Gecko).unwrap(),
            "\"gecko\""
        );
        assert_eq!(
            serde_json::to_string(&ProfileEngine::Camoufox).unwrap(),
            "\"camoufox\""
        );
    }

    #[test]
    fn environment_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&ProfileEnvironment::Developer).unwrap(),
            "\"developer\""
        );
    }

    #[test]
    fn network_mode_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&NetworkMode::Direct).unwrap(),
            "\"direct\""
        );
        assert_eq!(
            serde_json::to_string(&NetworkMode::Proxy).unwrap(),
            "\"proxy\""
        );
    }

    #[test]
    fn metadata_round_trips_through_json() {
        let metadata = sample();
        let json = serde_json::to_string(&metadata).unwrap();
        let decoded: ProfileMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(metadata, decoded);
    }

    #[test]
    fn metadata_serializes_expected_field_names() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["schemaVersion"], 3);
        assert_eq!(json["id"], "profile_1");
        assert_eq!(json["name"], "Marketing");
        assert_eq!(json["engine"], "automatic");
        assert_eq!(json["environment"], "standard");
        assert_eq!(json["network"]["mode"], "direct");
        assert_eq!(json["network"]["proxy"], serde_json::Value::Null);
        assert_eq!(json["network"]["dnsMode"], "automatic");
        assert_eq!(json["headless"], false);
        assert_eq!(json["autoRestart"], false);
        assert_eq!(json["startupUrl"], serde_json::Value::Null);
    }

    #[test]
    fn migrate_accepts_current_version() {
        assert!(migrate(sample()).is_ok());
    }

    #[test]
    fn migrate_upgrades_v1_metadata() {
        let mut legacy = sample();
        legacy.schema_version = 1;
        let migrated = migrate(legacy).unwrap();
        assert_eq!(migrated.schema_version, PROFILE_SCHEMA_VERSION);
        assert_eq!(migrated.network.mode, NetworkMode::Direct);
        assert_eq!(migrated.network.proxy, None);
        assert_eq!(migrated.network.dns_mode, DnsMode::Automatic);
        assert!(!migrated.auto_restart);
    }

    #[test]
    fn migrate_upgrades_v2_metadata_preserving_auto_restart() {
        let mut v2 = sample();
        v2.schema_version = 2;
        v2.auto_restart = true;
        let migrated = migrate(v2).unwrap();
        assert_eq!(migrated.schema_version, PROFILE_SCHEMA_VERSION);
        assert!(migrated.auto_restart);
    }

    #[test]
    fn v3_auto_restart_defaults_false_when_absent() {
        let json = serde_json::json!({
            "schemaVersion": 3,
            "id": "profile_1",
            "name": "NoToggle",
            "engine": "automatic",
            "environment": "standard",
            "network": { "mode": "direct" },
            "startupUrl": null,
            "headless": false,
            "createdAtMs": 1000,
            "updatedAtMs": 1000
        });
        let metadata: ProfileMetadata = serde_json::from_value(json).unwrap();
        assert!(!metadata.auto_restart);
    }

    #[test]
    fn v1_network_shape_deserializes_with_defaults() {
        let json = serde_json::json!({
            "schemaVersion": 1,
            "id": "profile_1",
            "name": "Legacy",
            "engine": "automatic",
            "environment": "standard",
            "network": { "mode": "proxy" },
            "startupUrl": null,
            "headless": false,
            "createdAtMs": 1000,
            "updatedAtMs": 1000
        });
        let metadata: ProfileMetadata = serde_json::from_value(json).unwrap();
        assert_eq!(metadata.schema_version, 1);
        assert_eq!(metadata.network.mode, NetworkMode::Proxy);
        assert_eq!(metadata.network.proxy, None);
        assert_eq!(metadata.network.dns_mode, DnsMode::Automatic);
    }

    #[test]
    fn update_request_allows_partial_network_without_clear_startup_url() {
        let json = serde_json::json!({
            "network": {
                "mode": "proxy",
                "proxy": {
                    "protocol": "https",
                    "host": "31.59.20.176",
                    "port": 6754,
                    "auth": { "type": "none" }
                },
                "dnsMode": "automatic"
            }
        });
        let request: UpdateProfileRequest = serde_json::from_value(json).unwrap();
        assert_eq!(request.clear_startup_url, None);
        let network = request.network.unwrap();
        assert_eq!(network.mode, NetworkMode::Proxy);
        assert_eq!(network.proxy.as_ref().unwrap().host, "31.59.20.176");
        assert_eq!(network.proxy.as_ref().unwrap().port, 6754);
    }

    #[test]
    fn proxy_network_round_trips_through_json() {
        let network = ProfileNetwork {
            mode: NetworkMode::Proxy,
            proxy: Some(ProxyConfig {
                protocol: ProxyProtocol::Socks5,
                host: "proxy.example.com".to_string(),
                port: 1080,
                auth: ProxyAuth::Credentials {
                    credential_id: "cred_1".to_string(),
                },
            }),
            dns_mode: DnsMode::Automatic,
        };
        let json = serde_json::to_value(&network).unwrap();
        assert_eq!(json["mode"], "proxy");
        assert_eq!(json["proxy"]["protocol"], "socks5");
        assert_eq!(json["proxy"]["host"], "proxy.example.com");
        assert_eq!(json["proxy"]["port"], 1080);
        assert_eq!(json["proxy"]["auth"]["type"], "credentials");
        assert_eq!(json["proxy"]["auth"]["credentialId"], "cred_1");
        assert_eq!(json["dnsMode"], "automatic");
        let decoded: ProfileNetwork = serde_json::from_value(json).unwrap();
        assert_eq!(decoded, network);
    }

    #[test]
    fn migrate_rejects_unknown_versions() {
        let mut newer = sample();
        newer.schema_version = PROFILE_SCHEMA_VERSION + 1;
        let error = migrate(newer).unwrap_err();
        assert_eq!(error.code, "PROFILE_DATA_CORRUPTED");

        let mut older = sample();
        older.schema_version = 0;
        let error = migrate(older).unwrap_err();
        assert_eq!(error.code, "PROFILE_DATA_CORRUPTED");
    }

    #[test]
    fn profile_state_maps_runtime_states() {
        assert_eq!(
            ProfileState::from_runtime(RuntimeState::Running),
            ProfileState::Running
        );
        assert_eq!(
            ProfileState::from_runtime(RuntimeState::Failed),
            ProfileState::Error
        );
        assert_eq!(
            ProfileState::from_runtime(RuntimeState::Stopped),
            ProfileState::Stopped
        );
    }

    #[test]
    fn profile_state_serializes_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&ProfileState::Running).unwrap(),
            "\"RUNNING\""
        );
        assert_eq!(
            serde_json::to_string(&ProfileState::Stopped).unwrap(),
            "\"STOPPED\""
        );
        assert_eq!(
            serde_json::to_string(&ProfileState::Error).unwrap(),
            "\"ERROR\""
        );
    }
}
