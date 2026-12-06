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
    state
        .workspace()
        .environments
        .get(&profile_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn environment_regenerate(
    state: State<AppState>,
    profile_id: String,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    // Identity regeneration is a profile mutation (enterprise Stage 18).
    state
        .workspace()
        .enterprise
        .guarded(
            "environment.regenerate",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || {
                // The regenerated identity keeps the profile's engine preference so the
                // declared browser family stays coherent with the profile.
                let descriptor = state.workspace().profiles.get(&profile_id)?;
                state
                    .workspace()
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
        .workspace()
        .enterprise
        .guarded(
            "environment.update",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || state.workspace().environments.update(&profile_id, &request),
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn environment_validate(
    state: State<AppState>,
    environment: EnvironmentModel,
) -> Result<ValidationReport, KeresErrorDto> {
    Ok(state.workspace().environments.validate_model(&environment))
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
        .workspace()
        .environments
        .audit(&profile_id, resolved)
        .map_err(Into::into)
}

/// Pins a stopped profile's browser OS appearance (`host` = this machine,
/// `windows`/`linux`/`macos`/`android`/`ios` = pinned signals that travel
/// with the profile, ADR-035 + Stage 30). The frontend confirms first: sites
/// may see a new environment. A mobile pin on a desktop device (or vice
/// versa) is refused — change the device first.
#[tauri::command]
pub fn environment_set_appearance(
    state: State<AppState>,
    profile_id: String,
    target_os: String,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .enterprise
        .guarded(
            "environment.appearance",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || {
                // The profile's real engine (not the stored family) drives
                // regeneration so the Camoufox mobile refusal applies here
                // exactly as at creation.
                let descriptor = state.workspace().profiles.get(&profile_id)?;
                state.workspace().environments.set_appearance(
                    &profile_id,
                    &target_os,
                    descriptor.engine,
                )
            },
        )
        .map_err(Into::into)
}

/// Changes a stopped profile's device class (`desktop`/`laptop`/`tablet`/
/// `mobile`, Stage 30). Same guards and coherence contract as
/// `environment_set_appearance`: refused while running, refused when the
/// device contradicts the pinned OS (pin the OS first, then the device).
#[tauri::command]
pub fn environment_set_device(
    state: State<AppState>,
    profile_id: String,
    device: String,
) -> Result<EnvironmentDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .enterprise
        .guarded(
            "environment.device",
            crate::enterprise::Permission::ProfileUpdate,
            Some(crate::enterprise::ResourceKind::Profile),
            Some(&profile_id),
            || {
                let descriptor = state.workspace().profiles.get(&profile_id)?;
                state
                    .workspace()
                    .environments
                    .set_device(&profile_id, &device, descriptor.engine)
            },
        )
        .map_err(Into::into)
}
