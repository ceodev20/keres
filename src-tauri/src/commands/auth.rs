//! Keres account IPC commands (Stage 26 — ADR-031).
//!
//! Identity bootstrap cannot depend on enterprise authorization: sign-in is
//! what *establishes* identity, while `enterprise.guarded` *consumes* it.
//! These commands therefore call the [`AuthManager`] directly and record
//! IDs-only audit events best-effort (never tokens, emails, or device ids
//! in user-facing text). Reads always succeed locally — auth status must
//! work with no account and no network (local-first).

use serde::Serialize;
use tauri::State;

use crate::auth::{AuthStatusDto, BackendInfo, DeviceDto, Entitlement, Feature, SignInLink};
use crate::enterprise::AuditResult;
use crate::errors::{KeresError, KeresErrorDto};
use crate::state::AppState;

fn audit(state: &AppState, action: &'static str, result: AuditResult, detail: Option<String>) {
    state
        .enterprise
        .record_event(action, None, None, result, detail);
}

fn validate_link_id(link_id: &str) -> Result<(), KeresErrorDto> {
    if link_id.trim().is_empty() || link_id.len() > 160 {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "sign-in request reference is invalid",
        )));
    }
    Ok(())
}

fn validate_device_id(device_id: &str) -> Result<(), KeresErrorDto> {
    if device_id.trim().is_empty() || device_id.len() > 160 {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "device reference is invalid",
        )));
    }
    Ok(())
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> Result<AuthStatusDto, KeresErrorDto> {
    Ok(state.auth.status())
}

#[tauri::command]
pub fn auth_sign_in(state: State<'_, AppState>, email: Option<String>) -> Result<SignInLink, KeresErrorDto> {
    if email.as_deref().is_some_and(|e| e.len() > 256) {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "that email address is too long",
        )));
    }
    let outcome = state.auth.begin_sign_in(email);
    match &outcome {
        Ok(_) => audit(&state, "auth.sign_in_started", AuditResult::Allowed, None),
        Err(error) => audit(
            &state,
            "auth.sign_in_started",
            AuditResult::Failed,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn auth_poll(state: State<'_, AppState>, link_id: String) -> Result<bool, KeresErrorDto> {
    validate_link_id(&link_id)?;
    let outcome = state.auth.poll_sign_in(&link_id);
    match &outcome {
        Ok(true) => audit(&state, "auth.sign_in", AuditResult::Allowed, None),
        Ok(false) => {}
        Err(error) => audit(
            &state,
            "auth.sign_in",
            AuditResult::Failed,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn auth_sign_out(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    let outcome = state.auth.sign_out();
    match &outcome {
        Ok(()) => audit(&state, "auth.sign_out", AuditResult::Allowed, None),
        Err(error) => audit(
            &state,
            "auth.sign_out",
            AuditResult::Failed,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn auth_devices(state: State<'_, AppState>) -> Result<Vec<DeviceDto>, KeresErrorDto> {
    state.auth.devices().map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn auth_device_revoke(
    state: State<'_, AppState>,
    device_id: String,
) -> Result<(), KeresErrorDto> {
    validate_device_id(&device_id)?;
    let outcome = state.auth.revoke_device(&device_id);
    match &outcome {
        Ok(()) => audit(&state, "auth.device_revoke", AuditResult::Allowed, None),
        Err(error) => audit(
            &state,
            "auth.device_revoke",
            AuditResult::Denied,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitlementDto {
    pub plan: String,
    pub profile_cap: Option<usize>,
    pub sync_enabled: bool,
    pub cli_enabled: bool,
    pub cloud_enabled: bool,
    pub stale: bool,
    pub valid_until_ms: u64,
}

impl From<Entitlement> for EntitlementDto {
    fn from(entitlement: Entitlement) -> Self {
        Self {
            plan: entitlement.plan.as_str().to_string(),
            profile_cap: entitlement.profile_cap,
            sync_enabled: entitlement.sync_enabled,
            cli_enabled: entitlement.cli_enabled,
            cloud_enabled: entitlement.cloud_enabled,
            stale: entitlement.stale,
            valid_until_ms: entitlement.valid_until_ms,
        }
    }
}

#[tauri::command]
pub fn auth_entitlements(state: State<'_, AppState>) -> Result<EntitlementDto, KeresErrorDto> {
    state
        .auth
        .refresh_entitlements()
        .map(EntitlementDto::from)
        .map_err(KeresErrorDto::from)
}

#[tauri::command]
pub fn auth_require_feature(
    state: State<'_, AppState>,
    feature: String,
) -> Result<bool, KeresErrorDto> {    let key = feature.trim().to_lowercase();
    let parsed = Feature::from_key(&key).ok_or_else(|| {
        KeresErrorDto::from(KeresError::invalid_argument(
            "unknown feature; expected profiles.unlimited, sync, cli, or cloud",
        ))
    })?;
    // Entitled-but-not-yet-implemented features (sync/cli/cloud until
    // Stages 28/29/31) still return true here: entitlement and availability
    // are separate concerns, and the UI layers "coming soon" copy on top.
    // Denial surfaces as structured ENTITLEMENT_REQUIRED, never silent false.
    state
        .auth
        .require_feature(parsed)
        .map(|()| true)
        .map_err(KeresErrorDto::from)
}

/// Current account server for Settings. Always succeeds locally: reports
/// which server sign-in would use (or local-only), the default, and whether
/// an environment override is in force. No network, no secrets.
#[tauri::command]
pub fn auth_backend(state: State<'_, AppState>) -> Result<BackendInfo, KeresErrorDto> {
    Ok(state.auth.backend_info())
}

/// Starts a Pro checkout for the signed-in account. Returns the hosted
/// payment URL for the UI to open in a browser. The Lemon Squeezy webhook
/// flips the entitlement afterwards; the app learns about it on Refresh.
/// Requires sign-in (the account id travels as checkout custom data).
#[tauri::command]
pub fn auth_checkout(state: State<'_, AppState>) -> Result<CheckoutLink, KeresErrorDto> {
    let outcome = state.auth.checkout().map(|url| CheckoutLink { url });
    match &outcome {
        Ok(_) => audit(&state, "auth.checkout_started", AuditResult::Allowed, None),
        Err(error) => audit(
            &state,
            "auth.checkout_started",
            AuditResult::Failed,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutLink {
    pub url: String,
}

/// Changes the account server at runtime (Settings → Keres account →
/// Advanced). `None`/blank means local-only; anything else must be an https
/// URL. The choice is persisted to AppConfig and takes effect immediately —
/// no restart, no rebuild. Like the other auth commands this bypasses
/// `enterprise.guarded` (server selection is what *enables* identity) and
/// records an IDs-only audit event. The URL itself is safe to log: it
/// carries no key material.
#[tauri::command]
pub fn auth_set_backend(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<BackendInfo, KeresErrorDto> {
    let normalized = match url {
        None => None,
        Some(raw) => crate::auth::provider::validate_backend_url(&raw)
            .map_err(KeresErrorDto::from)?
            .map(|_| raw.trim().trim_end_matches('/').to_string()),
    };
    {
        let mut config = state.config.write().map_err(|_| lock_poisoned())?;
        config.account.backend_url = normalized.clone().unwrap_or_default();
        config.account.validate().map_err(KeresErrorDto::from)?;
        state
            .config_manager
            .save(&config)
            .map_err(KeresErrorDto::from)?;
    }
    let info = state
        .auth
        .set_backend_url(normalized.clone())
        .map_err(KeresErrorDto::from)?;
    audit(
        &state,
        "auth.backend_change",
        AuditResult::Allowed,
        Some(info.mode.clone()),
    );
    log::info!(
        "account server set to {}",
        normalized.as_deref().unwrap_or("local-only")
    );
    Ok(info)
}

fn lock_poisoned() -> KeresError {
    KeresError::internal("account state is unavailable")
}
