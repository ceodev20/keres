//! Portable logical browser login state for Cloud profiles.
//!
//! Raw Chromium profile cookies are OS-bound (for example DPAPI on Windows)
//! and cannot be decrypted inside a Linux Cloud runner. This module carries
//! the engine-neutral `StorageStateModel` (cookies + per-origin storage) in a
//! dedicated file next to the encrypted profile bundle. The file is created
//! with restrictive permissions and is only ever read/written through the
//! already-encrypted Cloud profile bundle; values are never logged.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{
    AutomationOperation, AutomationRequest, StorageOriginState, StorageStateModel,
};
use crate::cli::core::CliCore;
use crate::errors::{ErrorCategory, KeresError};
use crate::runtime::manager::RuntimeManager;
use crate::session::manager::SessionManager;
use crate::session::model::{PageState, SessionOwner};
use crate::storage::StoragePaths;

pub const PORTABLE_STATE_DIR: &str = "portable-state";
const MAX_COOKIES: usize = 5_000;
const MAX_ORIGINS: usize = 2_000;

fn portable_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(code, ErrorCategory::Cloud, message.to_string())
}

fn safe_profile_id(profile_id: &str) -> bool {
    !profile_id.is_empty()
        && !profile_id.contains('/')
        && !profile_id.contains('\\')
        && !profile_id.contains("..")
}

pub fn state_path(storage: &StoragePaths, profile_id: &str) -> Option<PathBuf> {
    safe_profile_id(profile_id).then(|| {
        storage
            .data_dir
            .join(PORTABLE_STATE_DIR)
            .join(format!("{profile_id}.json"))
    })
}

fn validate_bounds(state: &StorageStateModel) -> Result<(), KeresError> {
    if state.cookies.len() > MAX_COOKIES || state.origins.len() > MAX_ORIGINS {
        return Err(portable_error(
            "CLOUD_PORTABLE_STATE_TOO_LARGE",
            "portable login state exceeds safe limits",
        ));
    }
    for origin in &state.origins {
        if origin.local_storage.len() > MAX_ORIGINS || origin.session_storage.len() > MAX_ORIGINS {
            return Err(portable_error(
                "CLOUD_PORTABLE_STATE_TOO_LARGE",
                "portable login storage exceeds safe limits",
            ));
        }
    }
    Ok(())
}

pub fn load(
    storage: &StoragePaths,
    profile_id: &str,
) -> Result<Option<StorageStateModel>, KeresError> {
    let Some(path) = state_path(storage, profile_id) else {
        return Ok(None);
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(KeresError::io("unable to read portable login state", error)),
    };
    let state: StorageStateModel = serde_json::from_slice(&bytes).map_err(|parse_error| {
        portable_error(
            "CLOUD_PORTABLE_STATE_INVALID",
            &format!("portable login state could not be read: {parse_error}"),
        )
    })?;
    validate_bounds(&state)?;
    Ok(Some(state))
}

pub fn clear(storage: &StoragePaths, profile_id: &str) {
    if let Some(path) = state_path(storage, profile_id) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn save(
    storage: &StoragePaths,
    profile_id: &str,
    state: &StorageStateModel,
) -> Result<(), KeresError> {
    validate_bounds(state)?;
    let Some(path) = state_path(storage, profile_id) else {
        return Err(portable_error(
            "CLOUD_PORTABLE_STATE_INVALID",
            "invalid profile id for portable login state",
        ));
    };
    let payload = serde_json::to_vec(state).map_err(|parse_error| {
        portable_error("CLOUD_PORTABLE_STATE_INVALID", &parse_error.to_string())
    })?;
    crate::storage::atomic_write(&path, &payload)
}

/// Captures cookies and per-tab origin storage from the profile's live
/// runtime. Runs through the browser's own automation backend so OS-bound
/// cookie encryption is handled by the browser rather than by Keres.
pub fn capture_from_core(
    core: &CliCore,
    profile_id: &str,
) -> Result<Option<StorageStateModel>, KeresError> {
    capture(&core.runtime, &core.sessions, &core.automation, profile_id)
}

pub fn capture(
    runtime: &RuntimeManager,
    sessions: &SessionManager,
    automation: &AutomationManager,
    profile_id: &str,
) -> Result<Option<StorageStateModel>, KeresError> {
    let (session_id, page_ids) = live_pages(runtime, sessions, profile_id, true)?;
    let mut cookies = Vec::new();
    let mut seen_cookies = std::collections::HashSet::new();
    let mut origins: BTreeMap<String, StorageOriginState> = BTreeMap::new();
    let mut captured = 0usize;
    for page_id in page_ids {
        let result = automation.execute(AutomationRequest {
            session_id: session_id.clone(),
            action_id: None,
            operation: AutomationOperation::ExportStorageState {
                page_id: page_id.clone(),
            },
        });
        let Ok(result) = result else {
            continue;
        };
        let state: StorageStateModel =
            serde_json::from_value(result.data.unwrap_or_default()).unwrap_or_default();
        captured += 1;
        for cookie in state.cookies {
            let key = serde_json::to_string(&cookie).unwrap_or_default();
            if seen_cookies.insert(key) {
                cookies.push(cookie);
            }
        }
        for origin in state.origins {
            if !origin.origin.is_empty() {
                origins.insert(origin.origin.clone(), origin);
            }
        }
    }
    let _ = sessions.close_session(&session_id);
    if captured == 0 || (cookies.is_empty() && origins.is_empty()) {
        return Ok(None);
    }
    let state = StorageStateModel {
        cookies,
        origins: origins.into_values().collect(),
    };
    validate_bounds(&state)?;
    Ok(Some(state))
}

/// Applies portable cookies/storage to the profile's live runtime. Cookies are
/// browser-wide; origin storage is applied to matching pages immediately and
/// is otherwise skipped by the automation backend (reported only as counts).
pub fn apply_to_core(
    core: &CliCore,
    profile_id: &str,
    state: &StorageStateModel,
) -> Result<(), KeresError> {
    apply(
        &core.runtime,
        &core.sessions,
        &core.automation,
        profile_id,
        state,
    )
}

pub fn apply(
    runtime: &RuntimeManager,
    sessions: &SessionManager,
    automation: &AutomationManager,
    profile_id: &str,
    state: &StorageStateModel,
) -> Result<(), KeresError> {
    validate_bounds(state)?;
    if state.cookies.is_empty() && state.origins.is_empty() {
        return Ok(());
    }
    let (session_id, page_ids) = live_pages(runtime, sessions, profile_id, true)?;
    let mut last_error = None;
    let mut applied = 0usize;
    for page_id in page_ids {
        match automation.execute(AutomationRequest {
            session_id: session_id.clone(),
            action_id: None,
            operation: AutomationOperation::ImportStorageState {
                page_id,
                state: state.clone(),
            },
        }) {
            Ok(_) => {
                applied += 1;
                last_error = None;
            }
            Err(error) => last_error = Some(error),
        }
    }
    let _ = sessions.close_session(&session_id);
    log::info!(
        "cloud_portable_state_imported cookies={} origins={} pages={}",
        state.cookies.len(),
        state.origins.len(),
        applied
    );
    if applied == 0 {
        if let Some(error) = last_error {
            log::warn!("cloud_portable_state_import_failed {}", error.message);
        }
    }
    Ok(())
}

fn live_pages(
    runtime_manager: &RuntimeManager,
    sessions: &SessionManager,
    profile_id: &str,
    create_if_empty: bool,
) -> Result<(String, Vec<String>), KeresError> {
    for attempt in 0..20 {
        let Some(runtime) = runtime_manager.find_active_runtime_for_profile(profile_id) else {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        };
        match sessions.create_session(&runtime.runtime_id, SessionOwner::System) {
            Ok(session) => {
                let mut pages = sessions.list_pages(&session.session_id)?;
                if pages.is_empty() && create_if_empty {
                    match sessions.create_page(&session.session_id) {
                        Ok(page) => pages.push(page),
                        Err(error) => {
                            let _ = sessions.close_session(&session.session_id);
                            return Err(error);
                        }
                    }
                }
                let ids: Vec<String> = pages
                    .iter()
                    .filter(|page| matches!(page.state, PageState::Ready | PageState::Active))
                    .map(|page| page.page_id.clone())
                    .collect();
                if ids.is_empty() {
                    let _ = sessions.close_session(&session.session_id);
                    if attempt >= 19 {
                        return Err(portable_error(
                            "CLOUD_PORTABLE_NO_PAGE",
                            "the browser opened without a usable page",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
                return Ok((session.session_id, ids));
            }
            Err(_) if attempt < 19 => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(error) => return Err(error),
        }
    }
    Err(portable_error(
        "CLOUD_PORTABLE_NO_RUNTIME",
        "the browser runtime was not ready for login state transfer",
    ))
}
