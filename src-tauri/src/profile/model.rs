use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::state::RuntimeState;

pub const PROFILE_SCHEMA_VERSION: u32 = 1;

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
/// level; proxy implementation and application arrive in Stage 8.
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

/// Network configuration attached to a profile. Never stores credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileNetwork {
    pub mode: NetworkMode,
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
    pub status: ProfileState,
    pub runtime_id: Option<String>,
    pub error: Option<String>,
    pub data_dir: String,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Input for creating a profile. Only `name` is required; safe defaults are
/// generated for everything else.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileRequest {
    pub name: String,
    pub engine: Option<ProfileEngine>,
    pub environment: Option<ProfileEnvironment>,
    pub network: Option<ProfileNetwork>,
    pub startup_url: Option<String>,
    pub headless: Option<bool>,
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
    pub clear_startup_url: bool,
    pub headless: Option<bool>,
}

/// Validates the metadata schema version. Unknown versions are rejected instead
/// of being silently rewritten, so profile data is never lost.
pub fn migrate(metadata: ProfileMetadata) -> Result<ProfileMetadata, KeresError> {
    match metadata.schema_version {
        PROFILE_SCHEMA_VERSION => Ok(metadata),
        version if version < PROFILE_SCHEMA_VERSION => Err(
            KeresError::profile_data_corrupted(format!(
                "profile {} metadata schema version {version} is older than supported version {PROFILE_SCHEMA_VERSION}; no migration path exists yet",
                metadata.id
            )),
        ),
        version => Err(KeresError::profile_data_corrupted(format!(
            "profile {} metadata schema version {version} is newer than supported version {PROFILE_SCHEMA_VERSION}",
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
        assert_eq!(json["schemaVersion"], 1);
        assert_eq!(json["id"], "profile_1");
        assert_eq!(json["name"], "Marketing");
        assert_eq!(json["engine"], "automatic");
        assert_eq!(json["environment"], "standard");
        assert_eq!(json["network"]["mode"], "direct");
        assert_eq!(json["headless"], false);
        assert_eq!(json["startupUrl"], serde_json::Value::Null);
    }

    #[test]
    fn migrate_accepts_current_version() {
        assert!(migrate(sample()).is_ok());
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
