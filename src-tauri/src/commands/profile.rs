use tauri::State;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{AutomationOperation, AutomationRequest};
use crate::enterprise::{Permission, ResourceKind};
use crate::errors::{KeresError, KeresErrorDto};
use crate::profile::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
use crate::runtime::manager::RuntimeManager;
use crate::session::manager::SessionManager;
use crate::session::model::SessionOwner;
use crate::state::AppState;

fn navigate_to_startup(
    runtime: &RuntimeManager,
    sessions: &SessionManager,
    automation: &AutomationManager,
    profile_id: &str,
    url: &str,
) {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    for attempt in 0..20 {
        let Some(active) = runtime.find_active_runtime_for_profile(profile_id) else {
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        };
        let Ok(session) = sessions.create_session(&active.runtime_id, SessionOwner::System) else {
            if attempt < 19 {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            continue;
        };
        let mut pages = sessions.list_pages(&session.session_id).unwrap_or_default();
        if pages.is_empty() {
            if let Ok(page) = sessions.create_page(&session.session_id) {
                pages.push(page);
            }
        }
        let target = pages
            .iter()
            .find(|page| {
                matches!(
                    page.state,
                    crate::session::model::PageState::Ready
                        | crate::session::model::PageState::Active
                )
            })
            .or_else(|| pages.first())
            .map(|page| page.page_id.clone());
        if let Some(page_id) = target {
            let _ = automation.execute(AutomationRequest {
                session_id: session.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Navigate {
                    page_id,
                    url: url.to_string(),
                    wait_until: None,
                },
            });
        }
        let _ = sessions.close_session(&session.session_id);
        return;
    }
}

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
    // Stage 26 licensing gate: Free accounts are capped at FREE_PROFILE_CAP
    // profiles; Pro passes through. Evaluated before authorization so the
    // upgrade message is about the plan, not a permission denial.
    state
        .auth
        .check_profile_create(state.workspace().profiles.list().len())
        .map_err(KeresErrorDto::from)?;
    let descriptor = state
        .workspace()
        .enterprise
        .guarded(
            "profile.create",
            Permission::ProfileCreate,
            None,
            None,
            || state.workspace().profiles.create(&request),
        )
        .map_err(KeresErrorDto::from)?;
    // Ownership registration follows creation. A failure here must not
    // undo the profile: adoption sweeps re-register missing entries at
    // startup, so the resource can never be orphaned silently.
    if let Err(error) = state
        .workspace()
        .enterprise
        .register_resource(ResourceKind::Profile, &descriptor.id)
    {
        log::warn!(
            "ownership registration failed for {}: {error}",
            descriptor.id
        );
    }
    Ok(descriptor)
}

#[tauri::command]
pub fn profile_get(
    state: State<AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn profile_list(state: State<AppState>) -> Result<Vec<ProfileDescriptor>, KeresErrorDto> {
    Ok(state.workspace().profiles.list())
}

#[tauri::command]
pub fn profile_update(
    state: State<AppState>,
    profile_id: String,
    request: UpdateProfileRequest,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .enterprise
        .guarded(
            "profile.update",
            Permission::ProfileUpdate,
            Some(ResourceKind::Profile),
            Some(&profile_id),
            || state.workspace().profiles.update(&profile_id, &request),
        )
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
        .workspace()
        .enterprise
        .guarded(
            "profile.delete",
            Permission::ProfileDelete,
            Some(ResourceKind::Profile),
            Some(&profile_id),
            || {
                state
                    .workspace()
                    .profiles
                    .delete(&profile_id, force.unwrap_or(false))
            },
        )
        .map_err(KeresErrorDto::from)?;
    state.network.delete_profile(&profile_id);
    let _ = state
        .workspace()
        .enterprise
        .remove_resource(ResourceKind::Profile, &profile_id);
    Ok(())
}

#[tauri::command]
pub async fn profile_launch(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    let enterprise = state.workspace().enterprise.clone();
    let profiles = state.workspace().profiles.clone();
    let storage = state.workspace().storage.clone();
    let runtime = state.runtime.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let portable = match crate::cloud::portable_state::load(&storage, &profile_id) {
            Ok(state) => {
                state.filter(|state| !state.cookies.is_empty() || !state.origins.is_empty())
            }
            Err(error) => {
                log::warn!("cloud_portable_state_unreadable {}", error.message);
                None
            }
        };
        let has_portable = portable.is_some();
        let launched = enterprise.guarded(
            "profile.launch",
            Permission::ProfileLaunch,
            Some(ResourceKind::Profile),
            Some(&profile_id),
            || {
                if has_portable {
                    profiles.launch_deferred_startup(&profile_id)
                } else {
                    profiles.launch(&profile_id)
                }
            },
        )?;
        if let Some(portable) = portable {
            if let Err(error) = crate::cloud::portable_state::apply(
                &runtime,
                &sessions,
                &automation,
                &profile_id,
                &portable,
            ) {
                log::warn!("cloud_portable_state_apply_failed {}", error.message);
            }
            if let Some(url) = launched.startup_url.as_deref() {
                navigate_to_startup(&runtime, &sessions, &automation, &profile_id, url);
            }
            if let Ok(Some(mut metadata)) =
                crate::cloud::profile_state::read_metadata(&storage, &profile_id)
            {
                metadata.local_updated_at_ms = crate::cloud::profile_state::latest_modified_ms(
                    &storage.profiles_dir.join(&profile_id),
                );
                let _ =
                    crate::cloud::profile_state::write_metadata(&storage, &profile_id, &metadata);
            }
        }
        Ok::<_, KeresError>(launched)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "profile launch task panicked: {error}"
        )))
    })?;
    outcome.map_err(Into::into)
}

#[tauri::command]
pub fn profile_stop(
    state: State<AppState>,
    profile_id: String,
) -> Result<ProfileDescriptor, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .enterprise
        .guarded(
            "profile.stop",
            Permission::ProfileLaunch,
            Some(ResourceKind::Profile),
            Some(&profile_id),
            || state.workspace().profiles.stop(&profile_id),
        )
        .map_err(Into::into)
}

/// Reclaims regenerable browser-data caches across all profiles (allowlist-
/// only; cookies, storage, sessions, and preferences are never touched).
/// Returns what was reclaimed. Global maintenance: gated on ProfileUpdate
/// with no single-profile scope, so viewers cannot trigger it.
#[tauri::command]
pub async fn profiles_housekeeping_sweep(
    state: State<'_, AppState>,
) -> Result<crate::profile::housekeeping::HousekeepingReport, KeresErrorDto> {
    let enterprise = state.workspace().enterprise.clone();
    let profiles = state.workspace().profiles.clone();
    tauri::async_runtime::spawn_blocking(move || {
        enterprise.guarded(
            "profiles.housekeeping_sweep",
            Permission::ProfileUpdate,
            None,
            None,
            || Ok(profiles.housekeeping_sweep()),
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "profiles housekeeping sweep task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
