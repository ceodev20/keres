//! Workspace backup & restore IPC (Stage 30 / ADR-036).
//!
//! Thin wrappers over [`crate::backup::BackupManager`]: the Desktop UI calls
//! these, the headless CLI calls the manager directly, and both share one
//! engine, one format, one history. Recovery is local-first and ungated —
//! backups are user-owned files, never a premium capability (the CLI surface
//! itself stays Pro-gated through `require_cli`).
//!
//! Destructive paths (`backup_restore` with `replace: true`) require the
//! frontend to confirm first; the backend additionally refuses live profiles
//! at creation time and validates every restored profile through the real
//! profile manager with rollback, mirroring the `.kprofile` contract.

use tauri::State;

use crate::backup::{
    ensure_extension, parse_selector_list, peek_archive, restore_single_profile,
    BackupHistoryEntry, BackupManager, BackupPeek, CreateOptions, InspectReport, RestoreOptions,
    RestoreReport, SingleRestoreReport, VerifyReport,
};
use crate::errors::KeresErrorDto;
use crate::state::AppState;

fn manager(state: &State<'_, AppState>) -> BackupManager {
    BackupManager::new(state.workspace().storage.clone())
}

fn live_profile_ids(state: &State<'_, AppState>) -> Vec<String> {
    state
        .workspace()
        .profiles
        .list()
        .into_iter()
        .filter(|d| d.runtime_id.is_some())
        .map(|d| d.id)
        .collect()
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupCreateRequest {
    /// Profile ids to include; `None`/empty means every profile.
    #[serde(default)]
    pub profile_ids: Option<Vec<String>>,
    #[serde(default = "default_true")]
    pub include_agents: bool,
    #[serde(default = "default_true")]
    pub include_tasks: bool,
    #[serde(default = "default_true")]
    pub include_config: bool,
    #[serde(default = "default_true")]
    pub include_enterprise: bool,
    #[serde(default)]
    pub include_recordings: bool,
    /// Destination file (`.kbackup` appended when missing). Must live outside
    /// the Keres workspace.
    pub output_path: String,
    #[serde(default)]
    pub encrypt: bool,
    /// Required when `encrypt` is set. Travels in memory only — never logged,
    /// never persisted.
    #[serde(default)]
    pub password: Option<String>,
}

fn default_true() -> bool {
    true
}

#[tauri::command]
pub fn backup_create(
    state: State<'_, AppState>,
    request: BackupCreateRequest,
) -> Result<BackupHistoryEntry, KeresErrorDto> {
    if request.output_path.trim().is_empty() {
        return Err(KeresErrorDto::from(
            crate::errors::KeresError::invalid_argument("output_path must not be empty"),
        ));
    }
    let profile_ids = request.profile_ids.filter(|ids| !ids.is_empty());
    if let Some(ids) = &profile_ids {
        for id in ids {
            state
                .workspace()
                .profiles
                .get(id)
                .map_err(KeresErrorDto::from)?;
        }
    }
    let options = CreateOptions {
        profile_ids,
        include_agents: request.include_agents,
        include_tasks: request.include_tasks,
        include_config: request.include_config,
        include_enterprise: request.include_enterprise,
        include_recordings: request.include_recordings,
        encrypt: request.encrypt,
    };
    let dest = ensure_extension(request.output_path.trim());
    let backup_manager = manager(&state);
    let is_pro = matches!(state.auth.status().plan.as_str(), "plus" | "pro");
    backup_manager
        .check_free_backup_allowed(is_pro)
        .map_err(KeresErrorDto::from)?;
    // Reserve before writing: a crash can cost one free slot, but a successful
    // archive can never be created without being counted.
    backup_manager
        .record_creation()
        .map_err(KeresErrorDto::from)?;
    let entry = match backup_manager.create_workspace(
        std::path::Path::new(&dest),
        &options,
        &live_profile_ids(&state),
        request.password.as_deref(),
    ) {
        Ok(entry) => entry,
        Err(error) => {
            let _ = backup_manager.release_creation();
            return Err(KeresErrorDto::from(error));
        }
    };
    state.workspace().enterprise.record_event(
        "backup.created",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        Some(format!("backup={} files={}", entry.backup_id, entry.files)),
    );
    Ok(entry)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupUsageDto {
    pub created: u32,
    pub limit: Option<u32>,
    pub remaining: Option<u32>,
    pub is_pro: bool,
}

#[tauri::command]
pub fn backup_usage(state: State<'_, AppState>) -> Result<BackupUsageDto, KeresErrorDto> {
    let is_pro = matches!(state.auth.status().plan.as_str(), "plus" | "pro");
    let created = manager(&state)
        .created_count()
        .map_err(KeresErrorDto::from)?;
    let limit = if is_pro {
        None
    } else {
        Some(crate::backup::FREE_BACKUP_LIMIT)
    };
    Ok(BackupUsageDto {
        created,
        limit,
        remaining: limit.map(|limit| limit.saturating_sub(created)),
        is_pro,
    })
}

#[tauri::command]
pub fn backup_inspect(
    state: State<'_, AppState>,
    path: String,
) -> Result<InspectReport, KeresErrorDto> {
    manager(&state)
        .inspect(std::path::Path::new(&path))
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn backup_verify(
    state: State<'_, AppState>,
    path: String,
) -> Result<VerifyReport, KeresErrorDto> {
    manager(&state)
        .verify(std::path::Path::new(&path))
        .map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreRequest {
    pub path: String,
    /// `kind:id` selectors (`profile:abc`, `tasks`, `config`, …); empty means
    /// everything in the archive.
    #[serde(default)]
    pub only: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Overwrite conflicting live items (frontend must confirm first).
    #[serde(default)]
    pub replace: bool,
    /// Rename a single restored profile to this display name.
    #[serde(default)]
    pub rename_profile_to: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
}

#[tauri::command]
pub fn backup_restore(
    state: State<'_, AppState>,
    request: BackupRestoreRequest,
) -> Result<RestoreReport, KeresErrorDto> {
    let only = request
        .only
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let exclude = request
        .exclude
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let options = RestoreOptions {
        only: parse_selector_list(Some(&only)).map_err(KeresErrorDto::from)?,
        exclude: parse_selector_list(Some(&exclude)).map_err(KeresErrorDto::from)?,
        replace: request.replace,
        rename_profile_to: request
            .rename_profile_to
            .filter(|name| !name.trim().is_empty()),
    };
    let report = manager(&state)
        .restore(
            std::path::Path::new(&request.path),
            &options,
            request.password.as_deref(),
        )
        .map_err(KeresErrorDto::from)?;
    if !report.restored_profiles.is_empty() {
        let _ = state
            .workspace()
            .enterprise
            .adopt_profiles(&report.restored_profiles);
        for id in &report.restored_profiles {
            if let Err(error) = state.workspace().profiles.get(id) {
                for stale in &report.restored_profiles {
                    let _ = state.workspace().profiles.delete(stale, true);
                }
                return Err(KeresErrorDto::from(error));
            }
        }
    }
    state.workspace().enterprise.record_event(
        "backup.restored",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        Some(format!(
            "profiles={} tasks={}",
            report.restored_profiles.len(),
            report.restored_tasks.len()
        )),
    );
    Ok(report)
}

#[tauri::command]
pub fn backup_history(
    state: State<'_, AppState>,
) -> Result<Vec<BackupHistoryEntry>, KeresErrorDto> {
    manager(&state).list_history().map_err(KeresErrorDto::from)
}

/// Minimal archive screening for UI routing (workspace vs single-profile
/// flow). Reads only `manifest.json` — never extracts.
#[tauri::command]
pub fn backup_peek(state: State<'_, AppState>, path: String) -> Result<BackupPeek, KeresErrorDto> {
    let _ = &state;
    peek_archive(&path).map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRestoreProfileRequest {
    pub path: String,
    /// Display name for the restored profile (`--as` in the CLI).
    #[serde(default)]
    pub name: Option<String>,
}

/// Restores one `.kprofile` archive: the same shared engine the CLI uses
/// (staging, integrity ledger, vault validation, manager validation with
/// rollback, ownership adoption). An existing target profile is a hard
/// error — the UI must ask the user to delete or rename first.
#[tauri::command]
pub fn backup_restore_profile(
    state: State<'_, AppState>,
    request: BackupRestoreProfileRequest,
) -> Result<SingleRestoreReport, KeresErrorDto> {
    let report = restore_single_profile(
        &state.workspace().storage,
        &state.workspace().profiles,
        &state.workspace().enterprise,
        &state.workspace().environments,
        &request.path,
        request.name.as_deref(),
    )
    .map_err(KeresErrorDto::from)?;
    state.workspace().enterprise.record_event(
        "backup.restored_profile",
        None,
        None,
        crate::enterprise::AuditResult::Allowed,
        Some(format!("profile={}", report.profile_id)),
    );
    Ok(report)
}
