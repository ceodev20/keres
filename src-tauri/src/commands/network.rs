//! Network IPC commands (Stage 8).
//!
//! These are the only surface the frontend talks to for network. Secrets never
//! cross IPC: `credential_set` sends username/password once into the keyring
//! store and the profile only ever carries a `credential_id` back.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::errors::{KeresError, KeresErrorDto};
use crate::network::model::{NetworkStatus, NetworkTestResult};
use crate::profile::model::ProxyAuth;
use crate::profile::UpdateProfileRequest;
use crate::state::AppState;

fn validate_id(profile_id: &str) -> Result<(), KeresErrorDto> {
    if profile_id.trim().is_empty() {
        return Err(KeresErrorDto::from(KeresError::invalid_argument(
            "profile_id must not be empty",
        )));
    }
    Ok(())
}

/// Live per-profile network status.
#[tauri::command]
pub fn network_get(
    state: State<AppState>,
    profile_id: String,
) -> Result<NetworkStatus, KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    Ok(state.network.status(&profile_id))
}

/// Validates the stored network configuration. Returns Ok when the profile is
/// ready to launch; otherwise a `NETWORK_CONFIGURATION_INVALID`-style error.
#[tauri::command]
pub fn network_validate(state: State<AppState>, profile_id: String) -> Result<(), KeresErrorDto> {
    validate_id(&profile_id)?;
    let descriptor = state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    state
        .network
        .validate(&descriptor.network)
        .map_err(KeresErrorDto::from)
}

/// Runs a network test through the profile's resolved proxy, on the same
/// engine the profile would launch with. Blocking network I/O runs on a worker
/// thread; results and per-profile state are returned to the caller.
#[tauri::command]
pub async fn network_test(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<NetworkTestResult, KeresErrorDto> {
    validate_id(&profile_id)?;
    let descriptor = state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    let engine = state
        .workspace()
        .profiles
        .resolve_engine_preference(descriptor.engine)
        .map_err(KeresErrorDto::from)?;
    let network = descriptor.network.clone();
    let network_manager = state.network.clone();
    let profile_id = profile_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        network_manager.test(&profile_id, &network, engine)
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "network test task panicked: {error}"
        )))
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialSetRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialSetResponse {
    pub credential_id: String,
}

/// Stores proxy credentials in the OS keyring and attaches the generated
/// `credential_id` to the profile's proxy. The password never crosses IPC in
/// the response and is never persisted in profile metadata.
#[tauri::command]
pub fn credential_set(
    state: State<AppState>,
    profile_id: String,
    request: CredentialSetRequest,
) -> Result<CredentialSetResponse, KeresErrorDto> {
    validate_id(&profile_id)?;
    // Enterprise guard (Stage 18): credentials are profile-sensitive.
    state
        .workspace()
        .enterprise
        .enforce_local(
            crate::enterprise::Permission::ProfileCredentials,
            Some((&crate::enterprise::ResourceKind::Profile, &profile_id)),
        )
        .map_err(KeresErrorDto::from)?;
    let descriptor = state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    if descriptor.network.proxy.is_none() {
        return Err(KeresErrorDto::from(
            KeresError::network_configuration_invalid(
                "the profile has no proxy to attach credentials to",
            ),
        ));
    }
    let existing = descriptor
        .network
        .proxy
        .as_ref()
        .and_then(|proxy| match &proxy.auth {
            ProxyAuth::Credentials { credential_id } => Some(credential_id.clone()),
            ProxyAuth::None => None,
        });
    let credential_id = state
        .network
        .store_credentials(existing.as_deref(), &request.username, &request.password)
        .map_err(KeresErrorDto::from)?;

    let mut network = descriptor.network.clone();
    if let Some(proxy) = network.proxy.as_mut() {
        proxy.auth = ProxyAuth::Credentials {
            credential_id: credential_id.clone(),
        };
    }
    state
        .workspace()
        .profiles
        .update(
            &profile_id,
            &UpdateProfileRequest {
                network: Some(network),
                ..Default::default()
            },
        )
        .map_err(KeresErrorDto::from)?;
    state.network.on_configured(&profile_id);
    Ok(CredentialSetResponse { credential_id })
}

/// Removes the profile's proxy credential reference and deletes the secret
/// from the OS keyring.
#[tauri::command]
pub fn credential_clear(state: State<AppState>, profile_id: String) -> Result<(), KeresErrorDto> {
    validate_id(&profile_id)?;
    state
        .workspace()
        .enterprise
        .enforce_local(
            crate::enterprise::Permission::ProfileCredentials,
            Some((&crate::enterprise::ResourceKind::Profile, &profile_id)),
        )
        .map_err(KeresErrorDto::from)?;
    let descriptor = state
        .workspace()
        .profiles
        .get(&profile_id)
        .map_err(KeresErrorDto::from)?;
    let existing = descriptor
        .network
        .proxy
        .as_ref()
        .and_then(|proxy| match &proxy.auth {
            ProxyAuth::Credentials { credential_id } => Some(credential_id.clone()),
            ProxyAuth::None => None,
        });
    if let Some(credential_id) = existing {
        let mut network = descriptor.network.clone();
        if let Some(proxy) = network.proxy.as_mut() {
            proxy.auth = ProxyAuth::None;
        }
        state
            .workspace()
            .profiles
            .update(
                &profile_id,
                &UpdateProfileRequest {
                    network: Some(network),
                    ..Default::default()
                },
            )
            .map_err(KeresErrorDto::from)?;
        state
            .network
            .clear_credentials(&credential_id)
            .map_err(KeresErrorDto::from)?;
        state.network.on_configured(&profile_id);
    }
    Ok(())
}
