//! IPC surface for browser environments (Stage 7).
//!
//! These commands are the frontend's access to profile identity. Regeneration
//! and update are explicit, user-confirmed actions in the UI; the commands
//! themselves are intentionally thin and delegate to the environment manager.

use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::fingerprint::audit::EnvironmentAudit;
use crate::fingerprint::manager::EnvironmentUpdateRequest;
use crate::fingerprint::manifest::EnvironmentDescriptor;
use crate::fingerprint::model::EnvironmentModel;
use crate::fingerprint::validator::ValidationReport;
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
pub fn environment_get(
    state: State<AppState>,
    profile_id: String,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state.environments.get(&profile_id).map_err(Into::into)
}

#[tauri::command]
pub fn environment_regenerate(
    state: State<AppState>,
    profile_id: String,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    // Identity regeneration is a profile mutation (enterprise Stage 18).
    state
        .enterprise
        .guarded(
            "environment.regenerate",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || {
                // The regenerated identity keeps the profile's engine preference so the
                // declared browser family stays coherent with the profile.
                let descriptor = state.profiles.get(&profile_id)?;
                state
                    .environments
                    .regenerate(&profile_id, descriptor.engine)
            },
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn environment_update(
    state: State<AppState>,
    profile_id: String,
    request: EnvironmentUpdateRequest,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .enterprise
        .guarded(
            "environment.update",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || state.environments.update(&profile_id, &request),
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn environment_validate(
    state: State<AppState>,
    environment: EnvironmentModel,
) -> Result<ValidationReport, KeresErrorDto> {
    Ok(state.environments.validate_model(&environment))
}

#[tauri::command]
pub fn environment_audit(
    state: State<AppState>,
    profile_id: String,
) -> Result<EnvironmentAudit, KeresErrorDto> {
    validate_id(&profile_id)?;
    // Audit against the engine actually bound to the profile, if any; a
    // stopped profile is audited without a resolved engine.
    let resolved = state
        .runtime
        .find_active_runtime_for_profile(&profile_id)
        .map(|runtime| runtime.engine);
    state
        .environments
        .audit(&profile_id, resolved)
        .map_err(Into::into)
}
