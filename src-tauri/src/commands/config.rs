use serde::Deserialize;
use tauri::State;

use crate::config::{AppConfig, LogLevel, Theme};
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConfigUpdates {
    pub theme: Option<Theme>,
    pub language: Option<String>,
    pub log_level: Option<LogLevel>,
    /// Update feed URL (Stage 17). Empty string clears it (disables update
    /// checking); non-empty must pass the same URL policy the update manager
    /// enforces (HTTPS, or loopback HTTP for tests/dev).
    pub feed_url: Option<String>,
}

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

#[tauri::command]
pub fn config_get(state: State<AppState>) -> Result<AppConfig, KeresErrorDto> {
    let config = state.config.read().map_err(|_| lock_poisoned().to_dto())?;
    Ok(config.clone())
}

#[tauri::command]
pub fn config_update(
    state: State<AppState>,
    updates: ConfigUpdates,
) -> Result<AppConfig, KeresErrorDto> {
    let mut config = state.config.write().map_err(|_| lock_poisoned().to_dto())?;

    if let Some(theme) = updates.theme {
        config.application.theme = theme;
    }
    if let Some(language) = updates.language {
        validate_language(&language)?;
        config.application.language = language;
    }
    if let Some(level) = updates.log_level {
        config.logging.level = level;
    }
    if let Some(feed_url) = updates.feed_url {
        let trimmed = feed_url.trim().to_string();
        if !trimmed.is_empty() {
            crate::updates::model::validate_update_url(&trimmed)?;
        }
        config.update.feed_url = trimmed;
    }

    state
        .config_manager
        .save(&config)
        .map_err(|error| error.to_dto())?;

    log::info!(
        "application configuration updated (theme={}, language={}, log_level={})",
        config.application.theme,
        config.application.language,
        config.logging.level
    );

    Ok(config.clone())
}

fn validate_language(language: &str) -> Result<(), KeresError> {
    let trimmed = language.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_argument("language must not be empty"));
    }
    if trimmed.len() > 16 {
        return Err(KeresError::invalid_argument("language code is too long"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(KeresError::invalid_argument(
            "language code contains unsupported characters",
        ));
    }
    Ok(())
}
