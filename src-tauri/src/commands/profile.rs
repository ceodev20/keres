use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::profile::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
use crate::state::AppState;

fn validate_id(profile_id: &str) -> Result<(), KeresErrorDto> {
    if profile_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "profile_id must not be empty",
        )));
    }
    Ok(())
}

#[tauri::command]
pub fn profile_create(
    state: State<AppState>,
    request: CreateProfileRequest,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    state.profiles.create(&request).map_err(Into::into)
}

#[tauri::command]
pub fn profile_get(
    state: State<AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state.profiles.get(&profile_id).map_err(Into::into)
}

#[tauri::command]
pub fn profile_list(state: State<AppState>) -> Result<Vec<ProfileDescriptor>, KeresErrorDto> {
    Ok(state.profiles.list())
}

#[tauri::command]
pub fn profile_update(
    state: State<AppState>,
    profile_id: String,
    request: UpdateProfileRequest,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .profiles
        .update(&profile_id, &request)
        .map_err(Into::into)
}

#[tauri::command]
pub fn profile_delete(
    state: State<AppState>,
    profile_id: String,
    force: Option<bool>,
) -> Result<(), KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .profiles
        .delete(&profile_id, force.unwrap_or(false))
        .map_err(KeresErrorDto::from)?;
    state.network.delete_profile(&profile_id);
    Ok(())
}

#[tauri::command]
pub async fn profile_launch(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    let profiles = state.profiles.clone();
    tauri::async_runtime::spawn_blocking(move || profiles.launch(&profile_id))
        .await
        .map_err(|error| {
            KeresErrorDto::from(KeresError::internal(format!(
                "profile launch task panicked: {error}"
            )))
        })?
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn profile_stop(
    state: State<AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state.profiles.stop(&profile_id).map_err(Into::into)
}
