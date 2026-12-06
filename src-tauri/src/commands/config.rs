use serde::Deserialize;
use tauri::State;

use crate::config::{AppConfig, AutonomyPreset, LogLevel, ReportChannel, Theme};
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
    /// Global autonomy preset (ADR-037 D6): automatic | supervised |
    /// ask_always. Unknown strings are rejected, never coerced.
    pub autonomy_preset: Option<AutonomyPreset>,
    /// Whether finished runs report completion / failure through the
    /// notification channels (ADR-037 D7).
    pub notify_on_completion: Option<bool>,
    pub notify_on_failure: Option<bool>,
    /// External report destinations (Composio account + send tool +
    /// destination). Replaces the whole list; max 8 channels.
    pub report_channels: Option<Vec<ReportChannel>>,
}

/// Max external report channels: enough for Gmail + Slack + a spare, small
/// enough to keep run-completion fan-out bounded and reviewable.
pub const MAX_REPORT_CHANNELS: usize = 8;

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

#[tauri::command]
pub fn config_get(state: State<AppState>) -> Result<AppConfig, KeresErrorDto> {
    let workspace = state.workspace();
    let config = workspace
        .config
        .read()
        .map_err(|_| lock_poisoned().to_dto())?;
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
    let workspace = state.workspace();
    workspace.enterprise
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
                    serde_json::to_value(&*workspace.config.read().map_err(|_| lock_poisoned())?)
                        .map_err(|error| KeresError::internal(error.to_string()))?;
                let mut config = workspace.config.write().map_err(|_| lock_poisoned())?;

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
                if let Some(preset) = updates.autonomy_preset {
                    config.autonomy.preset = preset;
                }
                if let Some(notify) = updates.notify_on_completion {
                    config.autonomy.notify_on_completion = notify;
                }
                if let Some(notify) = updates.notify_on_failure {
                    config.autonomy.notify_on_failure = notify;
                }
                if let Some(channels) = updates.report_channels {
                    validate_report_channels(&channels)?;
                    config.autonomy.report_channels = channels;
                }

                let after = serde_json::to_value(&*config)
                    .map_err(|error| KeresError::internal(error.to_string()))?;
                workspace.enterprise.check_config_change(&before, &after)?;

                workspace.config_manager.save(&config)?;

                // Live-apply the autonomy settings to the agent runtime so
                // the next ASK decision honors them without a restart
                // (ADR-037 D6). Best-effort: a poisoned lock skips the
                // live-apply but never fails the settings save itself.
                workspace
                    .agents
                    .runtime
                    .apply_autonomy_settings(&config.autonomy);

                log::info!(
                    "application configuration updated (theme={}, language={}, log_level={}, autonomy={:?})",
                    config.application.theme,
                    config.application.language,
                    config.logging.level,
                    config.autonomy.preset
                );

                Ok(config.clone())
            },
        )
        .map_err(Into::into)
}

/// Report channels are identifiers + a destination, all bounded. An empty
/// list disables external reports (Keres built-in channel only).
fn validate_report_channels(channels: &[ReportChannel]) -> Result<(), KeresError> {
    if channels.len() > MAX_REPORT_CHANNELS {
        return Err(KeresError::invalid_argument(
            "too many report channels (max 8)",
        ));
    }
    for channel in channels {
        if channel.account_id.trim().is_empty() || channel.account_id.len() > 128 {
            return Err(KeresError::invalid_argument(
                "report channel account reference is invalid",
            ));
        }
        if channel.tool_slug.trim().is_empty() || channel.tool_slug.len() > 128 {
            return Err(KeresError::invalid_argument(
                "report channel tool reference is invalid",
            ));
        }
        if channel.destination.trim().is_empty() || channel.destination.len() > 256 {
            return Err(KeresError::invalid_argument(
                "report channel destination is invalid",
            ));
        }
    }
    Ok(())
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
