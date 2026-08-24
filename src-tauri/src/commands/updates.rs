//! Update commands (Stage 17).
//!
//! All network work runs on `spawn_blocking`. The status surface never
//! includes feed contents beyond version/notes; artifact URLs are the same
//! ones the manager downloads from.

use serde::Serialize;
use tauri::State;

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
    pub feed_url_configured: bool,
    pub last_check: Option<CachedCheck>,
}

fn read_feed_url(state: &AppState) -> String {
    state
        .config
        .read()
        .unwrap()
        .update
        .feed_url
        .trim()
        .to_string()
}

/// Current update configuration plus the cached last-check result.
#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> UpdatesStatus {
    let config = state.config.read().unwrap();
    let update = &config.update;
    let last_check = state.updates.last_check.read().unwrap().clone();
    UpdatesStatus {
        current_version: state.updates.current_version(),
        channel: update.channel.clone(),
        enabled: update.enabled,
        check_on_startup: update.check_on_startup,
        feed_url_configured: !update.feed_url.trim().is_empty(),
        last_check,
    }
}

/// Runs a check now (blocking network call, off the UI thread). Errors are
/// structured; an unconfigured feed is reported, not silently skipped.
#[tauri::command]
pub async fn update_check_now(
    state: State<'_, AppState>,
) -> Result<UpdateCheckOutcome, crate::errors::KeresErrorDto> {
    let feed_url = read_feed_url(&state);
    let manager = std::sync::Arc::clone(&state.updates);
    let outcome = tauri::async_runtime::spawn_blocking(move || manager.check(&feed_url))
        .await
        .map_err(|error| crate::errors::KeresError::internal(error.to_string()))??;
    Ok(outcome)
}

/// Downloads + verifies + stages + launches the installer for the last
/// checked update. The app exits right after launch so MSI/NSIS can replace
/// files.
#[tauri::command]
pub async fn update_install(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateInstallResult, crate::errors::KeresErrorDto> {
    use crate::errors::KeresError;

    // Re-check so the install always matches a fresh manifest (and refuses
    // when up to date instead of replaying stale info).
    let feed_url = read_feed_url(&state);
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
