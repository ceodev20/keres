use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

pub mod manager;

pub const CONFIG_SCHEMA_VERSION: u32 = 1;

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
            },
        }
    }
}

pub fn migrate(config: AppConfig) -> Result<AppConfig, KeresError> {
    match config.schema_version {
        CONFIG_SCHEMA_VERSION => Ok(config),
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
