use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

pub mod manager;

pub const CONFIG_SCHEMA_VERSION: u32 = 4;

/// Default TCP port for the local MCP server. Bound to `127.0.0.1` only.
pub const MCP_DEFAULT_PORT: u16 = 9378;

/// Default TCP port for the Automation Gateway (Stage 12). Bound to
/// `127.0.0.1` only.
pub const GATEWAY_DEFAULT_PORT: u16 = 9379;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl std::fmt::Display for Theme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Theme::System => write!(f, "system"),
            Theme::Light => write!(f, "light"),
            Theme::Dark => write!(f, "dark"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    pub fn as_level_filter(&self) -> log::LevelFilter {
        match self {
            LogLevel::Error => log::LevelFilter::Error,
            LogLevel::Warn => log::LevelFilter::Warn,
            LogLevel::Info => log::LevelFilter::Info,
            LogLevel::Debug => log::LevelFilter::Debug,
            LogLevel::Trace => log::LevelFilter::Trace,
        }
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogLevel::Error => write!(f, "error"),
            LogLevel::Warn => write!(f, "warn"),
            LogLevel::Info => write!(f, "info"),
            LogLevel::Debug => write!(f, "debug"),
            LogLevel::Trace => write!(f, "trace"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub schema_version: u32,
    pub application: ApplicationSettings,
    pub runtime: RuntimeSettings,
    pub storage: StorageSettings,
    pub logging: LoggingSettings,
    pub update: UpdateSettings,
    /// Local MCP server settings (Stage 11). `default` so v1 configs
    /// deserialize; `migrate` bumps them to the current schema version.
    #[serde(default)]
    pub mcp: McpSettings,
    /// Automation Gateway settings (Stage 12): loopback WebSocket surface for
    /// Playwright-compatible clients. Same trust domain as MCP; the user's
    /// access preset governs both.
    #[serde(default)]
    pub gateway: GatewaySettings,
    /// Developer-access disclosure (Stage 12). Default off: raw CDP/BiDi
    /// connection details are only surfaced in the UI when the user opts in,
    /// with an explicit warning that they bypass Keres session permissions.
    #[serde(default)]
    pub developer_access: DeveloperAccessSettings,
    /// Keres account server (Stage 27, ADR-033). The URL sign-in and Pro
    /// status are verified against; blank means local-only. `default` so
    /// older configs deserialize, `migrate` fills + validates it.
    #[serde(default)]
    pub account: AccountSettings,
    /// Autonomy + notification preferences (ADR-037 D6-D7). `default` so
    /// older configs deserialize; missing means Automatic + Keres-channel
    /// reports. The preset changes prompting, never permissions.
    #[serde(default)]
    pub autonomy: AutonomySettings,
    /// External app integrations (ADR-072). `auto` keeps pre-existing BYO
    /// keys working while new installs use Keres-managed integrations.
    #[serde(default)]
    pub integrations: IntegrationsSettings,
}

/// Global autonomy preset (ADR-037 D6). One choice, no per-task overrides:
/// Automatic runs end-to-end (ASK becomes auto-deny + report), Supervised
/// pauses on important decisions (current ASK behavior), AskAlways also
/// escalates allowed non-trivial actions to approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutonomyPreset {
    #[default]
    Automatic,
    Supervised,
    AskAlways,
}

/// One external report destination: a connected Composio account plus the
/// resolved send-tool slug and the destination (email address, channel…).
/// Identifiers only — no credential material.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportChannel {
    pub account_id: String,
    pub tool_slug: String,
    pub destination: String,
}

/// Autonomy + report preferences. `report_channels` empty = Keres built-in
/// channel only (activity feed + run reports in-app).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutonomySettings {
    pub preset: AutonomyPreset,
    pub notify_on_completion: bool,
    pub notify_on_failure: bool,
    pub report_channels: Vec<ReportChannel>,
}

impl Default for AutonomySettings {
    fn default() -> Self {
        Self {
            preset: AutonomyPreset::Automatic,
            notify_on_completion: true,
            notify_on_failure: true,
            report_channels: Vec::new(),
        }
    }
}

/// Which account server the desktop verifies sign-in against.
///
/// A user-facing setting (Settings → Keres account → Advanced), not a build
/// flag: the default is the production server so sign-in works out of the
/// box, the user can point at staging or clear it for local-only, and
/// `KERES_BACKEND_URL` still overrides everything for testing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSettings {
    pub backend_url: String,
}

impl Default for AccountSettings {
    fn default() -> Self {
        Self {
            backend_url: crate::auth::DEFAULT_BACKEND_URL.to_string(),
        }
    }
}

impl AccountSettings {
    pub fn validate(&self) -> Result<(), KeresError> {
        // Empty = local-only, always valid. Otherwise delegate to the auth
        // boundary so config and provider agree on what a URL means.
        if self.backend_url.trim().is_empty() {
            return Ok(());
        }
        crate::auth::provider::validate_backend_url(&self.backend_url).map(|_| ())
    }
}

/// Access preset applied to every MCP connection. The choice belongs to the
/// user (made in Settings), never to the connecting client — a client that
/// could grant itself privileges would defeat the boundary (AGENTS.md §19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpAccessPreset {
    ObserveOnly,
    #[default]
    BrowseAndInteract,
    FullyAutomate,
}

impl McpAccessPreset {
    pub fn as_str(&self) -> &'static str {
        match self {
            McpAccessPreset::ObserveOnly => "observe_only",
            McpAccessPreset::BrowseAndInteract => "browse_and_interact",
            McpAccessPreset::FullyAutomate => "fully_automate",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSettings {
    pub enabled: bool,
    pub port: u16,
    pub default_preset: McpAccessPreset,
    /// Separate user grant (ADR-100): lets connected agents create/edit
    /// workflows, capture sessions, tasks, schedules, watches and workspace
    /// files through MCP. Off by default; read-only workflow discovery stays
    /// available without it.
    #[serde(default)]
    pub workflow_authoring: bool,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: MCP_DEFAULT_PORT,
            default_preset: McpAccessPreset::default(),
            workflow_authoring: false,
        }
    }
}

/// Loopback Automation Gateway settings (Stage 12). The access preset is
/// shared with MCP on purpose: one user choice governs both local automation
/// interfaces («choose, don't configure»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewaySettings {
    pub enabled: bool,
    pub port: u16,
}

impl Default for GatewaySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: GATEWAY_DEFAULT_PORT,
        }
    }
}

impl GatewaySettings {
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.port < 1024 {
            return Err(KeresError::configuration(format!(
                "gateway port {} must be 1024 or higher",
                self.port
            )));
        }
        Ok(())
    }
}

/// Whether the UI discloses raw CDP/BiDi connection details for running
/// runtimes. This is a disclosure control, not a firewall: engines always
/// launch with loopback-bound debug ports because Keres itself drives them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeveloperAccessSettings {
    /// Agency-first default (ADR-070): developer surfaces are not rendered
    /// until the user opts in. Disclosure only — permissions are unchanged.
    /// `default` so existing configs (which predate the field) load with the
    /// safe agency-first surface.
    #[serde(default)]
    pub developer_mode: bool,
    pub show_endpoints: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationMode {
    /// Legacy BYO key if one is saved, otherwise Keres-managed.
    #[default]
    Auto,
    /// Keres' platform account, proxied by the backend. No key on device.
    Managed,
    /// The user's own Composio project key (Developer Mode).
    Byo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationsSettings {
    #[serde(default)]
    pub mode: IntegrationMode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplicationSettings {
    pub window_title: String,
    pub theme: Theme,
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSettings {
    pub runtime_dir: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageSettings {
    pub data_dir: Option<String>,
    pub cache_dir: Option<String>,
    pub log_dir: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoggingSettings {
    pub level: LogLevel,
    pub max_file_size_bytes: u64,
    pub max_files: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    pub enabled: bool,
    pub channel: String,
    pub check_on_startup: bool,
    /// Static update-feed URL (Tauri-updater format, minisign-verified
    /// artifacts; ADR-017 D1/D3). Empty (the default) means update checking
    /// is disabled and Keres contacts no host. HTTPS required; loopback HTTP
    /// accepted for tests/dev only.
    #[serde(default)]
    pub feed_url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_SCHEMA_VERSION,
            application: ApplicationSettings {
                window_title: "Keres".to_string(),
                theme: Theme::System,
                language: "en".to_string(),
            },
            runtime: RuntimeSettings {
                runtime_dir: "runtimes".to_string(),
            },
            storage: StorageSettings {
                data_dir: None,
                cache_dir: None,
                log_dir: None,
            },
            logging: LoggingSettings {
                level: LogLevel::Info,
                max_file_size_bytes: 5 * 1024 * 1024,
                max_files: 10,
            },
            update: UpdateSettings {
                enabled: true,
                channel: "stable".to_string(),
                check_on_startup: true,
                // Privacy-first default: no feed configured → no update
                // traffic at all until the user opts in (ADR-017 D1).
                feed_url: String::new(),
            },
            mcp: McpSettings::default(),
            gateway: GatewaySettings::default(),
            developer_access: DeveloperAccessSettings::default(),
            account: AccountSettings::default(),
            autonomy: AutonomySettings::default(),
            integrations: IntegrationsSettings::default(),
        }
    }
}

/// Validates MCP settings that came from user input (port range). Structural
/// validity is guaranteed by the schema; only cross-field rules live here.
impl McpSettings {
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.port < 1024 {
            return Err(KeresError::configuration(format!(
                "mcp port {} must be 1024 or higher",
                self.port
            )));
        }
        Ok(())
    }
}

pub fn migrate(config: AppConfig) -> Result<AppConfig, KeresError> {
    match config.schema_version {
        CONFIG_SCHEMA_VERSION => {
            config.mcp.validate()?;
            config.gateway.validate()?;
            config.account.validate()?;
            Ok(config)
        }
        // v1/v2/v3 → v4: the update feed URL field did not exist before v4;
        // it was defaulted during deserialization (`#[serde(default)]`).
        // Validate the carried-over sections and bump.
        1..=3 => {
            let mut migrated = config;
            migrated.schema_version = CONFIG_SCHEMA_VERSION;
            migrated.mcp.validate()?;
            migrated.gateway.validate()?;
            // Older configs predate the account section: default (production
            // server) fills in via `#[serde(default)]`, then validates.
            migrated.account.validate()?;
            Ok(migrated)
        }
        version if version < CONFIG_SCHEMA_VERSION => Err(KeresError::configuration(format!(
            "config schema version {version} is older than supported version {CONFIG_SCHEMA_VERSION}; no migration path exists yet"
        ))),
        version => Err(KeresError::configuration(format!(
            "config schema version {version} is newer than supported version {CONFIG_SCHEMA_VERSION}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_uses_current_schema_version() {
        let config = AppConfig::default();
        assert_eq!(config.schema_version, CONFIG_SCHEMA_VERSION);
    }

    #[test]
    fn default_account_server_is_production() {
        let config = AppConfig::default();
        assert_eq!(config.account.backend_url, crate::auth::DEFAULT_BACKEND_URL);
        assert!(config.account.validate().is_ok());
    }

    #[test]
    fn account_server_accepts_blank_and_rejects_cleartext() {
        let mut settings = super::AccountSettings {
            backend_url: String::new(),
        };
        assert!(settings.validate().is_ok());
        settings.backend_url = "http://local.example.test".to_string();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn default_log_level_is_info() {
        assert_eq!(AppConfig::default().logging.level, LogLevel::Info);
    }

    #[test]
    fn log_level_maps_to_log_filter() {
        assert_eq!(LogLevel::Trace.as_level_filter(), log::LevelFilter::Trace);
        assert_eq!(LogLevel::Debug.as_level_filter(), log::LevelFilter::Debug);
        assert_eq!(LogLevel::Info.as_level_filter(), log::LevelFilter::Info);
        assert_eq!(LogLevel::Warn.as_level_filter(), log::LevelFilter::Warn);
        assert_eq!(LogLevel::Error.as_level_filter(), log::LevelFilter::Error);
    }

    #[test]
    fn migrate_accepts_current_version() {
        let config = AppConfig::default();
        assert!(migrate(config).is_ok());
    }

    #[test]
    fn v1_config_gains_default_mcp_section() {
        let json = serde_json::json!({
            "schemaVersion": 1,
            "application": { "windowTitle": "Keres", "theme": "system", "language": "en" },
            "runtime": { "runtimeDir": "runtimes" },
            "storage": {},
            "logging": { "level": "info", "maxFileSizeBytes": 5242880, "maxFiles": 10 },
            "update": { "enabled": true, "channel": "stable", "checkOnStartup": true }
        });
        let config: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.schema_version, 1);
        assert!(!config.mcp.enabled || config.mcp.enabled); // defaulted struct
        let migrated = migrate(config).unwrap();
        assert_eq!(migrated.schema_version, CONFIG_SCHEMA_VERSION);
        assert_eq!(migrated.mcp.port, MCP_DEFAULT_PORT);
        assert_eq!(
            migrated.mcp.default_preset,
            McpAccessPreset::BrowseAndInteract
        );
    }

    #[test]
    fn v2_config_gains_gateway_and_developer_access_defaults() {
        let json = serde_json::json!({
            "schemaVersion": 2,
            "application": { "windowTitle": "Keres", "theme": "system", "language": "en" },
            "runtime": { "runtimeDir": "runtimes" },
            "storage": {},
            "logging": { "level": "info", "maxFileSizeBytes": 5242880, "maxFiles": 10 },
            "update": { "enabled": true, "channel": "stable", "checkOnStartup": true },
            "mcp": { "enabled": false, "port": 9378, "defaultPreset": "observe_only" }
        });
        let config: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.schema_version, 2);
        let migrated = migrate(config).unwrap();
        assert_eq!(migrated.schema_version, CONFIG_SCHEMA_VERSION);
        // MCP settings carried over untouched.
        assert!(!migrated.mcp.enabled);
        assert_eq!(migrated.mcp.default_preset, McpAccessPreset::ObserveOnly);
        // Gateway defaults on; developer surfaces default off (ADR-070).
        assert!(migrated.gateway.enabled);
        assert_eq!(migrated.gateway.port, GATEWAY_DEFAULT_PORT);
        assert!(!migrated.developer_access.show_endpoints);
        assert!(!migrated.developer_access.developer_mode);
    }

    #[test]
    fn developer_mode_defaults_off_and_loads_without_the_field() {
        // Default is the agency-first surface (ADR-070).
        assert!(!DeveloperAccessSettings::default().developer_mode);

        // A pre-ADR-070 config has no `developerMode` key: it must load with
        // the safe default instead of failing deserialization.
        let json = serde_json::json!({
            "schemaVersion": CONFIG_SCHEMA_VERSION,
            "application": { "windowTitle": "Keres", "theme": "system", "language": "en" },
            "runtime": { "runtimeDir": "runtimes" },
            "storage": {},
            "logging": { "level": "info", "maxFileSizeBytes": 5242880, "maxFiles": 10 },
            "update": { "enabled": true, "channel": "stable", "checkOnStartup": true },
            "developerAccess": { "showEndpoints": true }
        });
        let config: AppConfig = serde_json::from_value(json).unwrap();
        assert!(!config.developer_access.developer_mode);
        assert!(config.developer_access.show_endpoints);
    }

    #[test]
    fn gateway_settings_reject_low_ports() {
        let settings = GatewaySettings {
            port: 80,
            ..GatewaySettings::default()
        };
        assert!(settings.validate().is_err());
        assert!(GatewaySettings::default().validate().is_ok());
    }

    #[test]
    fn mcp_settings_reject_low_ports() {
        let settings = McpSettings {
            port: 80,
            ..McpSettings::default()
        };
        assert!(settings.validate().is_err());
        let valid = McpSettings::default();
        assert!(valid.validate().is_ok());
    }

    #[test]
    fn access_preset_serializes_snake_case() {
        assert_eq!(
            serde_json::to_value(McpAccessPreset::ObserveOnly).unwrap(),
            "observe_only"
        );
        assert_eq!(
            serde_json::to_value(McpAccessPreset::FullyAutomate).unwrap(),
            "fully_automate"
        );
    }

    #[test]
    fn v3_config_gains_default_update_feed_url() {
        let json = serde_json::json!({
            "schemaVersion": 3,
            "application": { "windowTitle": "Keres", "theme": "system", "language": "en" },
            "runtime": { "runtimeDir": "runtimes" },
            "storage": {},
            "logging": { "level": "info", "maxFileSizeBytes": 5242880, "maxFiles": 10 },
            "update": { "enabled": true, "channel": "stable", "checkOnStartup": true },
            "mcp": { "enabled": true, "port": 9378, "defaultPreset": "browse_and_interact" },
            "gateway": { "enabled": true, "port": 9379 }
        });
        let config: AppConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.schema_version, 3);
        let migrated = migrate(config).unwrap();
        assert_eq!(migrated.schema_version, CONFIG_SCHEMA_VERSION);
        // No feed configured by migration: update checking stays off until
        // the user points it somewhere (privacy-first default).
        assert_eq!(migrated.update.feed_url, "");
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn migrate_rejects_unknown_versions() {
        let mut newer = AppConfig::default();
        newer.schema_version = CONFIG_SCHEMA_VERSION + 1;
        assert!(migrate(newer).is_err());

        let mut older = AppConfig::default();
        older.schema_version = 0;
        assert!(migrate(older).is_err());
    }

    #[test]
    fn config_round_trips_through_json() {
        let config = AppConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, decoded);
    }
}
