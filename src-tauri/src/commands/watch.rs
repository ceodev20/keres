//! Live watch IPC.

use serde::Deserialize;
use tauri::State;

use crate::enterprise::authz::Permission;
use crate::enterprise::model::ResourceKind;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;
use crate::tasks::model::TaskDefinition;
use crate::watch::model::{
    PageOutline, PickedTarget, WatchEventResult, WatchEventSummary, WatchStatus, WatchTrigger,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchConfigureRequest {
    #[serde(default)]
    pub watch: Option<WatchTrigger>,
    #[serde(default)]
    pub watches: Vec<WatchTrigger>,
}

fn validate_task_id(task_id: &str) -> Result<(), KeresErrorDto> {
    if task_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "task_id must not be empty",
        )));
    }
    Ok(())
}

#[tauri::command]
pub async fn watch_configure(
    state: State<'_, AppState>,
    task_id: String,
    request: WatchConfigureRequest,
) -> Result<TaskDefinition, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let workspace = state.workspace();
    let tasks = workspace.tasks.clone();
    let enterprise = workspace.enterprise.clone();
    let watches = workspace.watches.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.watch.configure",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || {
                let _ = watches.disarm(&task_id);
                let mut configured = request.watches;
                if let Some(watch) = request.watch {
                    configured.push(watch);
                }
                tasks.set_watches(&task_id, configured)
            },
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch configure task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_arm(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let workspace = state.workspace();
    let watches = workspace.watches.clone();
    let enterprise = workspace.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.watch.arm",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || watches.arm(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch arm task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_disarm(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let workspace = state.workspace();
    let watches = workspace.watches.clone();
    let enterprise = workspace.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.watch.disarm",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || watches.disarm(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch disarm task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_pause(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let workspace = state.workspace();
    let watches = workspace.watches.clone();
    let enterprise = workspace.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.watch.pause",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || watches.pause(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch pause task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_resume(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let workspace = state.workspace();
    let watches = workspace.watches.clone();
    let enterprise = workspace.enterprise.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "task.watch.resume",
            Permission::TaskUpdate,
            Some(ResourceKind::Task),
            Some(&task_id),
            || watches.resume(&task_id),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch resume task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub fn watch_status(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    state
        .workspace()
        .watches
        .status(&task_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn watch_list(state: State<'_, AppState>) -> Vec<WatchStatus> {
    state.workspace().watches.list()
}

#[tauri::command]
pub fn watch_history(
    state: State<'_, AppState>,
    task_id: String,
    limit: Option<usize>,
) -> Vec<WatchEventSummary> {
    state
        .workspace()
        .watches
        .history(&task_id, limit.unwrap_or(20).clamp(1, 100))
}

#[tauri::command]
pub async fn watch_test(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchEventResult, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.test(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "watch test task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_pick_area(
    state: State<'_, AppState>,
    profile_id: String,
    page_url: String,
) -> Result<PickedTarget, KeresErrorDto> {
    if profile_id.trim().is_empty() || page_url.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "choose a profile and page before picking",
        )));
    }
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.pick_area(&profile_id, &page_url))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "watch picker task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_outline(
    state: State<'_, AppState>,
    profile_id: String,
    page_url: String,
) -> Result<PageOutline, KeresErrorDto> {
    if profile_id.trim().is_empty() || page_url.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "choose a browser and page first",
        )));
    }
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.outline_area(&profile_id, &page_url))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "page outline task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_pick_target(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<PickedTarget, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.pick_target(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "watch picker task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub fn watch_release_target(state: State<'_, AppState>, task_id: String) {
    state.workspace().watches.release_target(&task_id);
}

#[tauri::command]
pub async fn watch_open_preview(
    state: State<'_, AppState>,
    profile_id: String,
    page_url: String,
) -> Result<crate::watch::model::WatchPreview, KeresErrorDto> {
    if profile_id.trim().is_empty() || page_url.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "choose a browser and page first",
        )));
    }
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.open_preview(&profile_id, &page_url))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "page preview task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub fn watch_release_preview(state: State<'_, AppState>, profile_id: String, page_url: String) {
    state
        .workspace()
        .watches
        .release_preview(&profile_id, &page_url);
}

#[tauri::command]
pub async fn watch_check_now(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<WatchStatus, KeresErrorDto> {
    validate_task_id(&task_id)?;
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || watches.check_now(&task_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "watch check task panicked: {error}"
            )))
        })?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn watch_pick_field(
    state: State<'_, AppState>,
    profile_id: String,
    page_url: String,
    container_selector: String,
    item_selector: Option<String>,
) -> Result<PickedTarget, KeresErrorDto> {
    if profile_id.trim().is_empty()
        || page_url.trim().is_empty()
        || container_selector.trim().is_empty()
    {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "choose an area before picking a value",
        )));
    }
    let watches = state.workspace().watches.clone();
    tauri::async_runtime::spawn_blocking(move || {
        watches.pick_field(
            &profile_id,
            &page_url,
            &container_selector,
            item_selector.as_deref(),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "watch field picker task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
