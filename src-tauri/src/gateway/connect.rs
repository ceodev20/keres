//! Shared "attach to, or launch, a profile and bind a session" logic.
//!
//! Two client surfaces need the exact same attach semantics: the Keres
//! Automation Gateway (`connect { profileId }`) and the Playwright protocol
//! server (`chromium.connect(...)`). The rules are security-relevant, so they
//! live in ONE place:
//!
//! - an existing API-client-owned session on the profile's runtime is reused;
//! - desktop-user sessions are NEVER adopted — their permissions would leak
//!   to the connecting client;
//! - the session carries exactly the permissions of the user-chosen access
//!   preset;
//! - the first page is created when the session has none, so a client always
//!   has something to drive.

use crate::config::McpAccessPreset;
use crate::errors::KeresError;
use crate::mcp::backend::ToolBackend;
use crate::mcp::preset;
use crate::profile::model::ProfileState;
use crate::session::model::{PageModel, SessionOwner};

/// The outcome of connecting a client to a profile.
#[derive(Debug, Clone)]
pub struct ConnectedSession {
    /// The Keres session the client drives.
    pub session_id: String,
    /// The engine backing the session (`chromium`, `gecko`, `camoufox`).
    pub engine: String,
    /// True when an existing API-client-owned session was reused.
    pub attached: bool,
    /// The session's pages, in creation order.
    pub pages: Vec<PageModel>,
}

/// Attaches to (or launches) a profile and binds a session for `connection_id`.
///
/// `connection_id` becomes the session's owner id, so two clients never share
/// a session and one client can always prove which session it owns.
pub fn connect_to_profile(
    backend: &dyn ToolBackend,
    connection_id: &str,
    profile_id: &str,
    access_preset: McpAccessPreset,
) -> Result<ConnectedSession, KeresError> {
    let profile = backend.profile(profile_id)?;
    log::info!(
        "[connect] profile fetched id={} runtime_id={:?}",
        profile.id,
        profile.runtime_id
    );

    // Attach semantics: an existing API-client-owned session on this runtime
    // is reused. Desktop-user sessions are never adopted.
    if let Some(runtime_id) = &profile.runtime_id {
        let existing = backend
            .list_sessions()
            .into_iter()
            .find(|session| &session.runtime_id == runtime_id);
        log::info!(
            "[connect] attach scan existing={:?}",
            existing.as_ref().map(|s| (&s.session_id, &s.runtime_id))
        );
        if let Some(session) = existing {
            if !matches!(&session.owner, SessionOwner::ApiClient { .. }) {
                return Err(KeresError::gateway_permission_denied(
                    "this profile is currently open in the Keres desktop UI; stop it or drive it from there",
                ));
            }
            let pages = backend.pages(&session.session_id)?;
            log::info!("[connect] attach pages={} done", pages.len());
            return Ok(ConnectedSession {
                session_id: session.session_id,
                engine: session.engine.to_string(),
                attached: true,
                pages,
            });
        }
    }

    // Launch when needed, then bind a session carrying exactly the
    // user-granted preset permissions.
    let runtime_id = match (&profile.runtime_id, profile.status) {
        (Some(runtime_id), ProfileState::Running | ProfileState::Starting) => runtime_id.clone(),
        _ => {
            log::info!("[connect] launching profile...");
            let descriptor = backend.launch_profile(&profile.id)?;
            let runtime_id = descriptor
                .runtime_id
                .ok_or_else(|| KeresError::runtime_unavailable(&profile.id))?;
            log::info!("[connect] launch done runtime_id={runtime_id}");
            runtime_id
        }
    };
    let permissions = preset::session_permissions(access_preset);
    log::info!("[connect] creating session on {runtime_id}...");
    let descriptor = backend.create_session(
        &runtime_id,
        SessionOwner::ApiClient {
            id: connection_id.to_string(),
        },
        permissions,
    )?;
    log::info!("[connect] session created {}", descriptor.session_id);
    let mut pages = backend.pages(&descriptor.session_id)?;
    log::info!("[connect] pages listed={} closing..", pages.len());
    if pages.is_empty() {
        backend.create_page(&descriptor.session_id)?;
        pages = backend.pages(&descriptor.session_id)?;
        log::info!("[connect] first page created, pages={}", pages.len());
    }
    log::info!("[connect] COMPLETE session={}", descriptor.session_id);
    Ok(ConnectedSession {
        session_id: descriptor.session_id,
        engine: descriptor.engine.to_string(),
        attached: false,
        pages,
    })
}
