use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{migrate, AppConfig};
use crate::errors::KeresError;

pub struct ConfigManager {
    path: PathBuf,
}

impl ConfigManager {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    #[allow(dead_code)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<AppConfig, KeresError> {
        match fs::read_to_string(&self.path) {
            Ok(contents) => {
                let parsed: AppConfig = serde_json::from_str(&contents).map_err(|error| {
                    KeresError::configuration("config file is not valid JSON")
                        .with_context(format!("{}: {error}", self.path.display()))
                })?;
                migrate(parsed)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let config = AppConfig::default();
                self.save(&config)?;
                Ok(config)
            }
            Err(error) => Err(KeresError::storage("unable to read config file")
                .with_context(format!("{}: {error}", self.path.display()))),
        }
    }

    pub fn save(&self, config: &AppConfig) -> Result<(), KeresError> {
        let json = serde_json::to_string_pretty(config).map_err(|error| {
            KeresError::internal(format!("failed to serialize config: {error}"))
        })?;
        crate::storage::atomic_write(&self.path, json.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{LogLevel, Theme};

    #[test]
    fn load_creates_default_config_when_missing() {
        let temp = tempfile::tempdir().unwrap();
        let manager = ConfigManager::new(temp.path().join("config.json"));
        let config = manager.load().unwrap();
        assert_eq!(config.schema_version, crate::config::CONFIG_SCHEMA_VERSION);
        assert!(manager.path().exists());
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn save_and_load_round_trip() {
        let temp = tempfile::tempdir().unwrap();
        let manager = ConfigManager::new(temp.path().join("config.json"));
        let mut config = AppConfig::default();
        config.application.theme = Theme::Dark;
        config.application.language = "fr".to_string();
        config.logging.level = LogLevel::Debug;
        config.logging.max_files = 3;

        manager.save(&config).unwrap();
        let loaded = manager.load().unwrap();
        assert_eq!(loaded.application.theme, Theme::Dark);
        assert_eq!(loaded.application.language, "fr");
        assert_eq!(loaded.logging.level, LogLevel::Debug);
        assert_eq!(loaded.logging.max_files, 3);
    }

    #[test]
    fn invalid_json_returns_configuration_error() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, "not json at all").unwrap();
        let manager = ConfigManager::new(path);
        let error = manager.load().unwrap_err();
        assert_eq!(error.code, "INVALID_CONFIGURATION");
        assert!(error.context.is_some());
    }

    #[test]
    fn corrupt_file_is_not_silently_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.json");
        fs::write(&path, "garbage{").unwrap();
        let manager = ConfigManager::new(path.clone());
        assert!(manager.load().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "garbage{");
    }

    #[test]
    fn save_creates_parent_directories() {
        let temp = tempfile::tempdir().unwrap();
        let manager =
            ConfigManager::new(temp.path().join("nested").join("dir").join("config.json"));
        let config = AppConfig::default();
        manager.save(&config).unwrap();
        assert!(manager.path().exists());
    }

    #[test]
    fn save_fails_when_parent_cannot_be_created() {
        let temp = tempfile::tempdir().unwrap();
        let blocker = temp.path().join("blocker");
        fs::write(&blocker, "this is a file, not a directory").unwrap();
        let manager = ConfigManager::new(blocker.join("config.json"));
        assert!(manager.save(&AppConfig::default()).is_err());
    }
}
