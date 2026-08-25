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
    /// Update feed URL (Stage 17). Empty string clears it — which now means
    /// "use the built-in default feed", not "disabled" (disabling is the
    /// `updatesEnabled` toggle).
    pub feed_url: Option<String>,
    /// Master switch for update checking (Settings → Updates).
    pub updates_enabled: Option<bool>,
    /// Whether the startup background check runs (requires updatesEnabled).
    pub check_on_startup: Option<bool>,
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
    // Enterprise policy (Stage 18): settings changes require the
    // settings-manage permission and must respect managed-settings pins.
    // The pin check compares the serialized before/after configs, so a pin
    // on `update` also blocks nested fields like `update.feedUrl`.
    state
        .enterprise
        .guarded(
            "settings.update",
            crate::enterprise::Permission::SettingsManage,
            None,
            None,
            || {
                // Snapshot before/after as serialized configs so pin checks
                // see exact leaf-path changes. The read happens BEFORE the
                // write guard is taken (same-lock re-entry would deadlock).
                let before =
                    serde_json::to_value(&*state.config.read().map_err(|_| lock_poisoned())?)
                        .map_err(|error| KeresError::internal(error.to_string()))?;
                let mut config = state.config.write().map_err(|_| lock_poisoned())?;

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
                if let Some(enabled) = updates.updates_enabled {
                    config.update.enabled = enabled;
                }
                if let Some(check) = updates.check_on_startup {
                    config.update.check_on_startup = check;
                }

                let after = serde_json::to_value(&*config)
                    .map_err(|error| KeresError::internal(error.to_string()))?;
                state.enterprise.check_config_change(&before, &after)?;

                state.config_manager.save(&config)?;

                log::info!(
                    "application configuration updated (theme={}, language={}, log_level={})",
                    config.application.theme,
                    config.application.language,
                    config.logging.level
                );

                Ok(config.clone())
            },
        )
        .map_err(Into::into)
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
