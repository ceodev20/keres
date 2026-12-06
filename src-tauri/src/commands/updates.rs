//! Update commands (Stage 17).
//!
//! All network work runs on `spawn_blocking`. Updates are straightforward by
//! default: when automatic updates are enabled (the default), an empty feed
//! URL resolves to the built-in default feed, so "Check for updates" works
//! with zero configuration. The status surface never includes feed contents
//! beyond version/notes; artifact URLs are the same ones the manager
//! downloads from.

use serde::Serialize;
use tauri::State;

use crate::errors::KeresError;
use crate::state::AppState;
use crate::updates::manager::CachedCheck;
use crate::updates::UpdateCheckOutcome;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesStatus {
    pub current_version: String,
    pub channel: String,
    pub enabled: bool,
    pub check_on_startup: bool,
    /// True when a custom feed URL is configured; false means the built-in
    /// default feed is used.
    pub feed_url_configured: bool,
    pub uses_default_feed: bool,
    pub last_check: Option<CachedCheck>,
}

fn lock_poisoned() -> KeresError {
    KeresError::internal("application state lock is poisoned")
}

/// The feed URL a check would use right now: the user's custom URL, or the
/// built-in default when none is configured. Errors only when automatic
/// updates are disabled — a user choice surfaced honestly, not a malfunction.
fn effective_feed_url(state: &AppState) -> Result<String, KeresError> {
    let workspace = state.workspace();
    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
    if !config.update.enabled {
        return Err(KeresError::update_not_configured());
    }
    Ok(crate::updates::model::effective_feed_url(
        &config.update.feed_url,
    ))
}

/// Current update configuration plus the cached last-check result.
#[tauri::command]
pub fn update_status(
    state: State<'_, AppState>,
) -> Result<UpdatesStatus, crate::errors::KeresErrorDto> {
    let workspace = state.workspace();
    let config = workspace.config.read().map_err(|_| lock_poisoned())?;
    let update = &config.update;
    let last_check = state.updates.last_check.read().unwrap().clone();
    Ok(UpdatesStatus {
        current_version: state.updates.current_version(),
        channel: update.channel.clone(),
        enabled: update.enabled,
        check_on_startup: update.check_on_startup,
        feed_url_configured: !update.feed_url.trim().is_empty(),
        uses_default_feed: update.feed_url.trim().is_empty(),
        last_check,
    })
}

/// Runs a check now (blocking network call, off the UI thread). Refuses when
/// automatic updates are off; otherwise always has a feed (built-in default
/// or custom).
#[tauri::command]
pub async fn update_check_now(
    state: State<'_, AppState>,
) -> Result<UpdateCheckOutcome, crate::errors::KeresErrorDto> {
    let feed_url = effective_feed_url(&state)?;
    let manager = std::sync::Arc::clone(&state.updates);
    let outcome = tauri::async_runtime::spawn_blocking(move || manager.check(&feed_url))
        .await
        .map_err(|error| KeresError::internal(error.to_string()))??;
    Ok(outcome)
}

/// Downloads + verifies + stages + launches the installer for a freshly
/// checked update. The app exits right after launch so MSI/NSIS can replace
/// files.
#[tauri::command]
pub async fn update_install(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateInstallResult, crate::errors::KeresErrorDto> {
    // Re-check so the install always matches a fresh manifest (and refuses
    // when up to date instead of replaying stale info).
    let feed_url = effective_feed_url(&state)?;
    let manager = std::sync::Arc::clone(&state.updates);
    let fresh_feed_url = feed_url.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || manager.check(&fresh_feed_url))
        .await
        .map_err(|error| KeresError::internal(error.to_string()))??;

    let info = match outcome {
        UpdateCheckOutcome::Available { info } => info,
        UpdateCheckOutcome::UpToDate { .. } => {
            return Err(KeresError::update_nothing_staged().into())
        }
    };

    let manager = std::sync::Arc::clone(&state.updates);
    let staged = tauri::async_runtime::spawn_blocking(move || manager.download_and_install(&info))
        .await
        .map_err(|error| KeresError::internal(error.to_string()))??;

    // Hand the machine to the installer. ExitRequested shutdown ordering
    // (MCP/gateway → sessions → runtimes) already runs on exit.
    log::info!("update staged and installer launched at {staged}; exiting for installation");
    app.exit(0);

    Ok(UpdateInstallResult {
        launched_installer: true,
        staged_path: staged,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallResult {
    pub launched_installer: bool,
    pub staged_path: String,
}
