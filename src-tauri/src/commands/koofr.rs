//! Koofr backup-sync IPC (Stage 29 setup surface).
//!
//! Thin wrappers over [`crate::koofr::KoofrManager`]. The app password
//! travels the IPC boundary only inside `koofr_connect` (same precedent as
//! provider API keys) and is written straight to the OS keyring — it is
//! never logged, never returned, and never persisted anywhere else.
//!
//! Honest scope: manual backup sync (upload / list / download `.kbackup`
//! files). There is deliberately no auto-sync toggle: continuous two-way
//! merge is future work, and the UI says so.

use std::sync::Arc;
use tauri::State;

use crate::auth::model::Feature;
use crate::backup::{ensure_extension, BackupManager, CreateOptions};
use crate::errors::{KeresError, KeresErrorDto};
use crate::koofr::{
    KoofrManager, KoofrRemoteFile, KoofrStatus, KoofrTestReport, KoofrUploadResult,
};
use crate::network::credential_store::KeyringCredentialStore;
use crate::state::AppState;

fn manager(state: &State<'_, AppState>) -> KoofrManager {
    KoofrManager::new(
        state.storage.clone(),
        Arc::new(KeyringCredentialStore)
            as Arc<dyn crate::network::credential_store::CredentialStore>,
    )
}

/// ADR-038: Koofr sync is Pro. Linking a NEW account always requires Pro;
/// every other action passes for Pro or for a pre-existing link (local
/// keyring state — no network, so offline use is unaffected). Status,
/// disconnect, and local backup-file creation are never gated.
fn require_sync(auth: &crate::auth::AuthManager, linked: bool) -> Result<(), KeresError> {
    auth.require_feature_or_grandfathered(Feature::Sync, linked)
}

fn is_linked(state: &State<'_, AppState>) -> bool {
    manager(state)
        .status()
        .map(|status| status.connected)
        .unwrap_or(false)
}

#[tauri::command]
pub fn koofr_status(state: State<'_, AppState>) -> Result<KoofrStatus, KeresErrorDto> {
    manager(&state).status().map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrConnectRequest {
    pub email: String,
    pub app_password: String,
}

#[tauri::command]
pub fn koofr_connect(
    state: State<'_, AppState>,
    request: KoofrConnectRequest,
) -> Result<KoofrStatus, KeresErrorDto> {
    // A new link — Pro only (grandfathering covers existing links, which
    // never pass through here).
    state
        .auth
        .require_feature(Feature::Sync)
        .map_err(KeresErrorDto::from)?;
    let status = manager(&state)
        .connect(&request.email, &request.app_password)
        .map_err(KeresErrorDto::from)?;
    state.enterprise.record_event(
        "koofr.connected",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        None,
    );
    Ok(status)
}

#[tauri::command]
pub fn koofr_disconnect(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    manager(&state).disconnect().map_err(KeresErrorDto::from)?;
    state.enterprise.record_event(
        "koofr.disconnected",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn koofr_test(state: State<'_, AppState>) -> Result<KoofrTestReport, KeresErrorDto> {
    require_sync(&state.auth, is_linked(&state)).map_err(KeresErrorDto::from)?;
    manager(&state)
        .test_connection()
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn koofr_list(state: State<'_, AppState>) -> Result<Vec<KoofrRemoteFile>, KeresErrorDto> {
    require_sync(&state.auth, is_linked(&state)).map_err(KeresErrorDto::from)?;
    manager(&state).list_backups().map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrUploadRequest {
    /// Local `.kbackup` file to upload.
    pub path: String,
}

#[tauri::command]
pub fn koofr_upload(
    state: State<'_, AppState>,
    request: KoofrUploadRequest,
) -> Result<KoofrUploadResult, KeresErrorDto> {
    require_sync(&state.auth, is_linked(&state)).map_err(KeresErrorDto::from)?;
    let result = manager(&state)
        .upload_file(std::path::Path::new(&request.path))
        .map_err(KeresErrorDto::from)?;
    state.enterprise.record_event(
        "koofr.uploaded",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        Some(format!("name={} bytes={}", result.name, result.bytes)),
    );
    Ok(result)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrBackupNowRequest {
    #[serde(default)]
    pub encrypt: bool,
    /// Required when `encrypt` is set. Memory-only, never logged.
    #[serde(default)]
    pub password: Option<String>,
}

#[tauri::command]
pub fn koofr_backup_now(
    state: State<'_, AppState>,
    request: KoofrBackupNowRequest,
) -> Result<KoofrUploadResult, KeresErrorDto> {
    require_sync(&state.auth, is_linked(&state)).map_err(KeresErrorDto::from)?;
    let koofr = manager(&state);
    // Fresh full-workspace snapshot in temp staging, uploaded, then removed.
    // History is recorded by the backup engine itself (`backup_history`).
    let stamp = crate::runtime::model::now_millis();
    let staged = koofr.staging_file(&format!("backup-{stamp}.kbackup"));
    let options = CreateOptions {
        encrypt: request.encrypt,
        ..CreateOptions::all()
    };
    let live: Vec<String> = state
        .profiles
        .list()
        .into_iter()
        .filter(|d| d.runtime_id.is_some())
        .map(|d| d.id)
        .collect();
    let backup = BackupManager::new(state.storage.clone());
    let create = || {
        // Engine-internal staging (temp scratch, uploaded then deleted):
        // bypasses the user-facing destination guard, which exists to stop
        // users backing up *into* the live workspace — not applicable here.
        backup.create_workspace_staging(&staged, &options, &live, request.password.as_deref())
    };
    let result = match create() {
        Ok(_) => koofr.upload_file(&staged),
        Err(error) => Err(error),
    };
    let _ = std::fs::remove_file(&staged);
    let result = result.map_err(KeresErrorDto::from)?;
    state.enterprise.record_event(
        "koofr.uploaded",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        Some(format!("name={} bytes={}", result.name, result.bytes)),
    );
    Ok(result)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KoofrDownloadRequest {
    /// Remote file name (from `koofr_list`).
    pub name: String,
    /// Local destination (`.kbackup` appended when missing).
    pub path: String,
}

#[tauri::command]
pub fn koofr_download(
    state: State<'_, AppState>,
    request: KoofrDownloadRequest,
) -> Result<String, KeresErrorDto> {
    require_sync(&state.auth, is_linked(&state)).map_err(KeresErrorDto::from)?;
    let dest = ensure_extension(request.path.trim());
    let path = manager(&state)
        .download_file(&request.name, std::path::Path::new(&dest))
        .map_err(KeresErrorDto::from)?;
    Ok(path.display().to_string())
}
