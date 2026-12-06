use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::storage::{
    claim_legacy_default, is_valid_workspace_id, set_active_workspace, StoragePaths,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub workspace_id: String,
    pub workspace_dir: String,
}

#[tauri::command]
pub fn workspace_active(state: State<AppState>) -> WorkspaceInfo {
    WorkspaceInfo {
        workspace_id: state.workspace().storage.workspace_id.clone(),
        workspace_dir: state
            .workspace()
            .storage
            .workspace_dir
            .display()
            .to_string(),
    }
}

/// Switch to a workspace in-process. The other workspace cores remain loaded
/// so their browser runtimes survive; only the active scheduler changes.
#[tauri::command]
pub fn workspace_activate(
    app: AppHandle,
    state: State<AppState>,
    workspace_id: String,
) -> Result<(), KeresErrorDto> {
    if !is_valid_workspace_id(&workspace_id) {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "workspace id is invalid",
        )));
    }
    let current = state.workspace();
    if workspace_id == current.storage.workspace_id {
        return Ok(());
    }

    let app_data = current.storage.app_data_dir.clone();
    claim_legacy_default(&app_data, &workspace_id).map_err(KeresErrorDto::from)?;
    set_active_workspace(&app_data, &workspace_id).map_err(KeresErrorDto::from)?;

    let core = if let Some(core) = state.workspaces.get(&workspace_id) {
        core
    } else {
        let target = StoragePaths::from_workspace(
            app_data,
            current.storage.cache_dir.clone(),
            current.storage.log_dir.clone(),
            current.storage.temp_dir.clone(),
            &workspace_id,
        );
        target.ensure_dirs().map_err(KeresErrorDto::from)?;
        let built = crate::build_workspace_core(
            Some(&app),
            target,
            &state.runtime,
            &state.engines,
            &state.sessions,
            &state.automation,
            &state.network,
            &state.sidecar,
            &state.composio,
            &state.auth,
        )
        .map_err(KeresErrorDto::from)?;
        state.workspaces.insert(Arc::clone(&built));
        built
    };

    current.tasks.set_scheduler_enabled(false);
    core.tasks.set_scheduler_enabled(true);
    if state.workspaces.activate(&workspace_id).is_none() {
        return Err(KeresErrorDto::from(KeresError::internal(
            "workspace could not be activated",
        )));
    }
    if let Ok(config) = core.config.read() {
        if let Err(error) = state.mcp.apply_settings(&config.mcp) {
            log::warn!("workspace {workspace_id}: MCP settings not applied: {error}");
        }
        if let Err(error) = state.gateway.apply_settings(
            &config.gateway,
            state.automation.events(),
            state.sessions.events(),
        ) {
            log::warn!("workspace {workspace_id}: gateway settings not applied: {error}");
        }
        state.composio.set_mode(config.integrations.mode);
    }
    Ok(())
}
