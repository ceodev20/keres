//! Keres account IPC commands (Stage 26 — ADR-031).
//!
//! Identity bootstrap cannot depend on enterprise authorization: sign-in is
//! what *establishes* identity, while `enterprise.guarded` *consumes* it.
//! These commands therefore call the [`AuthManager`] directly and record
//! IDs-only audit events best-effort (never tokens, emails, or device ids
//! in user-facing text). Reads always succeed locally — auth status must
//! work with no account and no network (local-first).

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use crate::agent::model::ProviderKind;
use crate::auth::{AuthStatusDto, BackendInfo, DeviceDto, Entitlement, Feature, SignInLink};
use crate::enterprise::AuditResult;
use crate::errors::{KeresError, KeresErrorDto};
use crate::koofr::KoofrManager;
use crate::network::credential_store::KeyringCredentialStore;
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
pub fn auth_sign_in(
    state: State<'_, AppState>,
    email: Option<String>,
) -> Result<SignInLink, KeresErrorDto> {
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

/// Pulls the authoritative device registry and merges standing locally
/// (ADR-040). Settings calls this when the account card opens so the owner
/// sees pending machines awaiting approval. Offline failure keeps the local
/// view honestly instead of failing the read.
#[tauri::command]
pub fn auth_devices_refresh(state: State<'_, AppState>) -> Result<Vec<DeviceDto>, KeresErrorDto> {
    state.auth.refresh_devices().map_err(KeresErrorDto::from)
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

/// Owner approval from this machine (ADR-040): `approved=true` activates a
/// pending device, `false` denies it. The caller must itself be active —
/// enforced server-side, so a pending machine can never approve itself.
#[tauri::command]
pub fn auth_device_approve(
    state: State<'_, AppState>,
    device_id: String,
    approved: bool,
) -> Result<(), KeresErrorDto> {
    validate_device_id(&device_id)?;
    let outcome = state.auth.approve_device(&device_id, approved);
    match &outcome {
        Ok(()) => audit(&state, "auth.device_approve", AuditResult::Allowed, None),
        Err(error) => audit(
            &state,
            "auth.device_approve",
            AuditResult::Denied,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallTelemetry {
    pub install_id: String,
    pub last_beat_ms: u64,
}

/// This machine's anonymous install identity (ADR-042): the random id plus
/// the last successful heartbeat, so the owner can match the machine to
/// its operator-console row when suspending it. Always succeeds locally.
#[tauri::command]
pub fn auth_telemetry(state: State<'_, AppState>) -> Result<InstallTelemetry, KeresErrorDto> {
    let (install_id, last_beat_ms) = state.auth.install_telemetry();
    Ok(InstallTelemetry {
        install_id,
        last_beat_ms,
    })
}

/// Forces an install heartbeat now (ADR-041 D2f "I've upgraded" check:
/// refresh entitlements, force the beat that can clear a paid ban, reload
/// status). Best-effort like the loop — outcome lands in the log and the
/// next status read, never in an error surface.
#[tauri::command]
pub fn auth_beat_now(state: State<'_, AppState>) -> Result<(), KeresErrorDto> {
    state.auth.report_install_heartbeat_forced();
    Ok(())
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
) -> Result<bool, KeresErrorDto> {
    let key = feature.trim().to_lowercase();
    let parsed = Feature::from_key(&key).ok_or_else(|| {
        KeresErrorDto::from(KeresError::invalid_argument(
            "unknown feature; expected profiles.unlimited, sync, cli, cloud, integrations, or camoufox",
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

/// Links a dead-end purchase (paid restore): asks the server to activate
/// this pending device when the account is Pro and no active device exists
/// to approve it. Refresh flows call this before re-reading entitlements so
/// a completed payment heals the approval notice by itself. Transport
/// failures stay errors; explicit verdicts (`NOT_PRO`, `NEEDS_APPROVAL`)
/// ride inside the outcome for the UI to act on.
#[tauri::command]
pub fn auth_claim_purchase(
    state: State<'_, AppState>,
) -> Result<crate::auth::model::ClaimOutcome, KeresErrorDto> {
    let outcome = state.auth.claim_purchase();
    match &outcome {
        Ok(claimed) if claimed.activated => {
            audit(&state, "auth.purchase_claimed", AuditResult::Allowed, None)
        }
        Ok(claimed) => audit(
            &state,
            "auth.purchase_claimed",
            AuditResult::Allowed,
            Some(claimed.code.clone()),
        ),
        Err(error) => audit(
            &state,
            "auth.purchase_claimed",
            AuditResult::Failed,
            Some(error.code.to_string()),
        ),
    }
    outcome.map_err(KeresErrorDto::from)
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

/// Wipe report for [`auth_disconnect_all`]: plain-language item names, never
/// key material or identifiers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectAllReport {
    pub cleared: Vec<String>,
    pub failed: Vec<String>,
}

/// Disconnects EVERYTHING at once (Settings → Keres account → Disconnect
/// everything): the account session plus every integration credential on this
/// machine (Composio key, Koofr link, all AI provider keys).
///
/// Best-effort sweep, local-only (no network): every step is attempted even
/// when an earlier one fails, so one wedged credential can't block the rest.
/// All four sub-operations are individually idempotent and already covered by
/// their own commands — this only orchestrates them in one user-confirmed
/// action. Like the other auth commands it bypasses `enterprise.guarded`
/// (identity teardown, not resource access) and records one audit event.
///
/// Deliberately NOT touched: profiles, tasks, recordings, and local backups
/// have their own delete flows — silently nuking user data from an account
/// card would be worse than leaving it. The UI says exactly this.
///
/// Server-side grants are NOT revoked here (that needs the network and the
/// very credentials being deleted): Composio service connections and the
/// Koofr app password stay valid at their providers until revoked there.
/// The UI must say so.
#[tauri::command]
pub fn auth_disconnect_all(
    state: State<'_, AppState>,
) -> Result<DisconnectAllReport, KeresErrorDto> {
    let mut report = DisconnectAllReport {
        cleared: Vec::new(),
        failed: Vec::new(),
    };

    // 1. Keres account session (refresh token, account, Free entitlement).
    match state.auth.sign_out() {
        Ok(()) => report.cleared.push("Keres account session".to_string()),
        Err(error) => report
            .failed
            .push(format!("Keres account session: {error}")),
    }

    // 2. Composio project key. Server-side service connections go stale
    // without it (see doc comment) but are not revoked.
    match state.composio.clear_api_key() {
        Ok(()) => report.cleared.push("Composio key".to_string()),
        Err(error) => report.failed.push(format!("Composio key: {error}")),
    }

    // 3. Koofr link (local token; the app password stays valid at Koofr
    // until revoked there).
    let koofr = KoofrManager::new(
        state.storage.clone(),
        Arc::new(KeyringCredentialStore)
            as Arc<dyn crate::network::credential_store::CredentialStore>,
    );
    match koofr.disconnect() {
        Ok(()) => report.cleared.push("Koofr link".to_string()),
        Err(error) => report.failed.push(format!("Koofr link: {error}")),
    }

    // 4. AI provider keys — only kinds that actually have one saved, so the
    // report doesn't claim to clear fifteen keys when two were stored.
    let providers = state.agents.providers();
    let mut keys = 0u32;
    for kind in ProviderKind::USER_SELECTABLE {
        if !providers.has_credentials(kind) {
            continue;
        }
        match providers.clear_credentials(kind) {
            Ok(()) => keys += 1,
            Err(error) => report
                .failed
                .push(format!("{} key: {error}", kind.display_name())),
        }
    }
    if keys > 0 {
        report.cleared.push(format!(
            "{keys} AI provider key{}",
            if keys == 1 { "" } else { "s" }
        ));
    }

    let detail = format!(
        "cleared {} ({})",
        report.cleared.len(),
        report.cleared.join(", ")
    );
    audit(
        &state,
        "auth.disconnect_all",
        if report.failed.is_empty() {
            AuditResult::Allowed
        } else {
            AuditResult::Failed
        },
        Some(if report.failed.is_empty() {
            detail
        } else {
            format!("{detail}; failed: {}", report.failed.join(", "))
        }),
    );
    Ok(report)
}
