//! Cloud execution IPC (Stage 31D, ADR-060).
//!
//! Thin desktop surface over the Keres control plane. The desktop never sees
//! a provider token and never talks to Fly directly.

use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use tauri::State;
use zeroize::Zeroizing;

use crate::auth::AuthManager;
use crate::cloud::control::SyncScheduleRequest;
use crate::cloud::control::{
    CloudEnrollDto, CloudFileEntryDto, CloudFilesListDto, CloudJobDto, CloudMachineDto,
    CloudScheduleDefinitionDto, CloudStatusDto, ControlClient, EnableCloudRequest, LatestBundleDto,
    RemoteLoginDto, RemoteLoginStatusDto, RemotePasskeyDto,
};
use crate::cloud::portable_state;
use crate::cloud::profile_state::{self, CloudProfileSyncMetadata, ProfileSyncState};
use crate::cloud::sync;
use crate::errors::{ErrorCategory, KeresError, KeresErrorDto};
use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};
use crate::state::AppState;
use crate::storage::StoragePaths;

fn task_profile_group_id(
    storage: &StoragePaths,
    human: &crate::human::recording::HumanRecordingStore,
    task: &crate::tasks::model::TaskDefinition,
    fallback: &str,
) -> String {
    if let Some(workflow_id) = task.workflow_id.as_deref() {
        let store = crate::workflows::store::WorkflowStore::new(storage.workflows_dir.clone());
        if let Ok(workflow) = store.load(workflow_id) {
            if let Some(profile_id) = workflow
                .default_profile_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                return profile_id.to_string();
            }
        }
        if let Ok(recording) = human.load(workflow_id) {
            let profile_id = recording.profile_id.trim();
            if !profile_id.is_empty() {
                return profile_id.to_string();
            }
        }
    }
    if let Some(recording_id) = task.recording_id.as_deref() {
        if let Ok(recording) = human.load(recording_id) {
            let profile_id = recording.profile_id.trim();
            if !profile_id.is_empty() {
                return profile_id.to_string();
            }
        }
    }
    if let Some(profile_id) = task
        .watches
        .first()
        .map(|watch| watch.profile_id.trim())
        .filter(|id| !id.is_empty())
    {
        return profile_id.to_string();
    }
    fallback.to_string()
}

fn client(auth: &AuthManager) -> Result<ControlClient, KeresError> {
    if !auth.is_signed_in() {
        return Err(KeresError::new(
            "AUTH_SIGN_IN_REQUIRED",
            crate::errors::ErrorCategory::Cloud,
            "Sign in to Keres to use cloud execution.".to_string(),
        ));
    }
    let backend = auth.backend_info();
    let url = backend.url.as_deref().unwrap_or("");
    // After a restart the provider starts with only the keyring refresh token.
    // Force a session refresh before failing: the account is signed in, the
    // short-lived access token simply has not been minted yet.
    let mut token = auth.personal_feed_token().unwrap_or_default();
    if token.trim().is_empty() {
        let _ = auth.refresh_entitlements();
        token = auth.personal_feed_token().unwrap_or_default();
    }
    ControlClient::new(url, &token)
}

const CLOUD_BUNDLE_KEY_ID: &str = "cloud.bundle.data-key";

static PUBLISHING_PROFILES: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

struct PublishGuard {
    profile_id: String,
}

impl Drop for PublishGuard {
    fn drop(&mut self) {
        if let Ok(mut publishing) = PUBLISHING_PROFILES.lock() {
            publishing.remove(&self.profile_id);
        }
    }
}

fn begin_publish(profile_id: &str) -> Option<PublishGuard> {
    let mut publishing = PUBLISHING_PROFILES.lock().ok()?;
    if !publishing.insert(profile_id.to_string()) {
        return None;
    }
    Some(PublishGuard {
        profile_id: profile_id.to_string(),
    })
}

fn cloud_data_key() -> Result<String, KeresError> {
    let credentials = KeyringCredentialStore;
    let (_, stored_key) = credentials
        .get(CLOUD_BUNDLE_KEY_ID)?
        .unwrap_or_else(|| (String::new(), String::new()));
    if !stored_key.trim().is_empty() {
        return Ok(stored_key);
    }
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    use base64::Engine as _;
    let key = base64::engine::general_purpose::STANDARD.encode(bytes);
    credentials.set(CLOUD_BUNDLE_KEY_ID, "cloud-bundle", &key)?;
    Ok(key)
}

fn cloud_provider_keys(
    composio: &crate::integrations::composio::manager::ComposioManager,
) -> Vec<(String, String)> {
    let credentials = KeyringCredentialStore;
    let mut provider_keys = Vec::new();
    for kind in crate::agent::model::ProviderKind::USER_SELECTABLE {
        let id = crate::agent::manager::credential_id(kind);
        if let Ok(Some((_, key))) = credentials.get(&id) {
            if !key.trim().is_empty() {
                provider_keys.push((kind.as_str().to_string(), key));
            }
        }
    }
    if composio.effective_mode() == crate::config::IntegrationMode::Byo {
        if let Ok(Some((_, key))) =
            credentials.get(crate::integrations::composio::manager::API_KEY_CREDENTIAL_ID)
        {
            if !key.trim().is_empty() {
                provider_keys.push(("composio".to_string(), key));
            }
        }
    }
    provider_keys
}

fn upload_profile_bundle(
    auth: &AuthManager,
    storage: &StoragePaths,
    composio: &crate::integrations::composio::manager::ComposioManager,
    profile_id: &str,
    key_mode: &str,
    base_bundle_id: &str,
    source: &str,
) -> Result<CloudSyncResult, KeresError> {
    let key_mode = if key_mode == "device" {
        "device"
    } else {
        "escrow"
    };
    let data_key = cloud_data_key()?;
    let passphrase = Zeroizing::new(data_key.clone());
    let provider_keys = if key_mode == "escrow" {
        cloud_provider_keys(composio)
    } else {
        Vec::new()
    };
    let output = storage.temp_dir.join(format!(
        "keres-cloud-bundle-{}.json",
        crate::runtime::model::now_millis()
    ));
    let created =
        sync::create_profile_bundle(storage, &passphrase, &provider_keys, profile_id, &output);
    let result = created.and_then(|created| {
        let bytes = std::fs::read(&output)
            .map_err(|error| KeresError::io("unable to read the cloud bundle", error))?;
        let client = client(auth)?;
        let bundle_id = client.sync_bundle(
            Some(storage.workspace_id.as_str()),
            profile_id,
            1,
            &created.sha256,
            created.bytes,
            key_mode,
            if key_mode == "escrow" {
                Some(data_key.as_str())
            } else {
                None
            },
            base_bundle_id,
            source,
            &bytes,
        )?;
        Ok(CloudSyncResult {
            bundle_id,
            bytes: created.bytes,
            key_mode: key_mode.to_string(),
        })
    });
    let _ = std::fs::remove_file(&output);
    result
}

fn synced_metadata(
    bundle_id: &str,
    created_at_ms: u64,
    local_updated_at_ms: u64,
    source: &str,
) -> CloudProfileSyncMetadata {
    CloudProfileSyncMetadata {
        bundle_id: bundle_id.to_string(),
        cloud_created_at_ms: created_at_ms,
        local_updated_at_ms,
        synced_at_ms: crate::runtime::model::now_millis(),
        source: source.to_string(),
        pending_local_changes: false,
        pending_since_ms: 0,
    }
}

fn read_sync_metadata(
    storage: &StoragePaths,
    profile_id: &str,
) -> Option<CloudProfileSyncMetadata> {
    match profile_state::read_metadata(storage, profile_id) {
        Ok(metadata) => metadata,
        Err(error) => {
            log::warn!("cloud sync metadata for {profile_id} is unreadable: {error}");
            None
        }
    }
}

fn sync_state_name(state: ProfileSyncState) -> &'static str {
    match state {
        ProfileSyncState::NoCloud => "noCloud",
        ProfileSyncState::UpToDate => "upToDate",
        ProfileSyncState::CloudNewer => "cloudNewer",
        ProfileSyncState::LocalNewer => "localNewer",
        ProfileSyncState::Conflict => "conflict",
    }
}

fn sync_state_message(state: ProfileSyncState) -> &'static str {
    match state {
        ProfileSyncState::NoCloud => "This profile does not have cloud browser state yet.",
        ProfileSyncState::UpToDate => "Cloud browser state is up to date.",
        ProfileSyncState::CloudNewer => "Cloud has newer browser state.",
        ProfileSyncState::LocalNewer => "This computer has newer browser state.",
        ProfileSyncState::Conflict => {
            "Cloud and this computer both changed. Choose which browser state to keep."
        }
    }
}

fn sync_status(
    profile_id: &str,
    state: &str,
    latest: Option<&LatestBundleDto>,
    local_updated_at_ms: u64,
    pending: bool,
    message: &str,
) -> CloudProfileSyncStatus {
    CloudProfileSyncStatus {
        profile_id: profile_id.to_string(),
        state: state.to_string(),
        bundle_id: latest.map(|item| item.bundle_id.clone()),
        source: latest.map(|item| item.source.clone()),
        bytes: latest.map(|item| item.bytes).unwrap_or(0),
        created_at_ms: latest.map(|item| item.created_at_ms).unwrap_or(0),
        local_updated_at_ms,
        pending,
        message: message.to_string(),
    }
}

fn unavailable_status(
    profile_id: &str,
    local_updated_at_ms: u64,
    pending: bool,
    message: String,
) -> CloudProfileSyncStatus {
    sync_status(
        profile_id,
        "unavailable",
        None,
        local_updated_at_ms,
        pending,
        &message,
    )
}

fn apply_profile_bundle(
    auth: &AuthManager,
    storage: &StoragePaths,
    profiles: &crate::profile::ProfileManager,
    runtime: &crate::runtime::manager::RuntimeManager,
    sessions: &crate::session::manager::SessionManager,
    automation: &crate::automation::manager::AutomationManager,
    profile_id: &str,
    latest: &LatestBundleDto,
) -> Result<CloudProfilePullResult, KeresError> {
    // Portable login state is applied lazily on the next local profile launch;
    // launching a hidden browser here made Quit unnecessarily slow.
    let _ = (runtime, sessions, automation);
    let data_key = cloud_data_key()?;
    let passphrase = Zeroizing::new(data_key);
    let _ = profiles.stop(profile_id);
    let output = storage.temp_dir.join(format!(
        "keres-cloud-pull-{}.kbundle",
        crate::runtime::model::now_millis()
    ));
    let result = client(auth)
        .and_then(|client| client.download_bundle(&latest.download_path, &output))
        .and_then(|()| {
            sync::install_profile_bundle(&output, Some(&passphrase), profile_id, storage)?;
            let local_updated_at_ms =
                profile_state::latest_modified_ms(&storage.profiles_dir.join(profile_id));
            let metadata = synced_metadata(
                &latest.bundle_id,
                latest.created_at_ms,
                local_updated_at_ms,
                &latest.source,
            );
            profile_state::write_metadata(storage, profile_id, &metadata)?;
            Ok(CloudProfilePullResult {
                bundle_id: latest.bundle_id.clone(),
                source: latest.source.clone(),
                bytes: latest.bytes,
                created_at_ms: latest.created_at_ms,
                applied: true,
                local_updated_at_ms,
                state: "pulled".to_string(),
            })
        });
    let _ = std::fs::remove_file(&output);
    result
}

fn mark_pending_sync(
    storage: &StoragePaths,
    profile_id: &str,
    existing: Option<CloudProfileSyncMetadata>,
    latest: Option<&LatestBundleDto>,
) {
    let mut metadata = existing.unwrap_or_default();
    if let Some(latest) = latest {
        if metadata.bundle_id.is_empty() {
            metadata.bundle_id = latest.bundle_id.clone();
            metadata.cloud_created_at_ms = latest.created_at_ms;
            metadata.source = latest.source.clone();
        }
    }
    profile_state::mark_pending(&mut metadata, crate::runtime::model::now_millis());
    if let Err(error) = profile_state::write_metadata(storage, profile_id, &metadata) {
        log::warn!("could not mark cloud sync pending for {profile_id}: {error}");
    }
}

fn publish_profile_inner(
    auth: &AuthManager,
    storage: &StoragePaths,
    composio: &crate::integrations::composio::manager::ComposioManager,
    profile_id: &str,
    force: bool,
) -> Result<CloudProfileSyncStatus, KeresError> {
    let local_updated_at_ms =
        profile_state::latest_modified_ms(&storage.profiles_dir.join(profile_id));
    let metadata = read_sync_metadata(storage, profile_id);
    let Some(_publish_guard) = begin_publish(profile_id) else {
        return Ok(sync_status(
            profile_id,
            "pending",
            None,
            local_updated_at_ms,
            true,
            "A cloud save is already in progress for this profile.",
        ));
    };
    let pending = metadata
        .as_ref()
        .map(|item| item.pending_local_changes)
        .unwrap_or(false);
    let client = match client(auth) {
        Ok(client) => client,
        Err(error) => {
            mark_pending_sync(storage, profile_id, metadata, None);
            return Ok(unavailable_status(
                profile_id,
                local_updated_at_ms,
                true,
                error.message,
            ));
        }
    };
    let latest = match client.latest_bundle_optional(&storage.workspace_id, profile_id) {
        Ok(latest) => latest,
        Err(error) => {
            mark_pending_sync(storage, profile_id, metadata, None);
            return Ok(unavailable_status(
                profile_id,
                local_updated_at_ms,
                true,
                error.message,
            ));
        }
    };
    let state = profile_state::assess(
        metadata.as_ref(),
        latest.as_ref().map(|item| item.bundle_id.as_str()),
        latest.as_ref().map(|item| item.created_at_ms).unwrap_or(0),
        local_updated_at_ms,
    );
    if latest.is_none() {
        return Ok(sync_status(
            profile_id,
            "noCloud",
            None,
            local_updated_at_ms,
            pending,
            sync_state_message(ProfileSyncState::NoCloud),
        ));
    }
    if !force {
        match state {
            ProfileSyncState::NoCloud => {
                return Ok(sync_status(
                    profile_id,
                    "noCloud",
                    latest.as_ref(),
                    local_updated_at_ms,
                    pending,
                    sync_state_message(ProfileSyncState::NoCloud),
                ));
            }
            ProfileSyncState::UpToDate => {
                return Ok(sync_status(
                    profile_id,
                    "upToDate",
                    latest.as_ref(),
                    local_updated_at_ms,
                    pending,
                    sync_state_message(ProfileSyncState::UpToDate),
                ));
            }
            ProfileSyncState::CloudNewer => {
                return Ok(sync_status(
                    profile_id,
                    "cloudNewer",
                    latest.as_ref(),
                    local_updated_at_ms,
                    pending,
                    sync_state_message(ProfileSyncState::CloudNewer),
                ));
            }
            ProfileSyncState::Conflict => {
                mark_pending_sync(storage, profile_id, metadata, latest.as_ref());
                return Ok(sync_status(
                    profile_id,
                    "conflict",
                    latest.as_ref(),
                    local_updated_at_ms,
                    true,
                    sync_state_message(ProfileSyncState::Conflict),
                ));
            }
            ProfileSyncState::LocalNewer => {}
        }
    }
    let base_bundle_id = if force {
        ""
    } else {
        latest
            .as_ref()
            .map(|item| item.bundle_id.as_str())
            .unwrap_or("")
    };
    mark_pending_sync(storage, profile_id, metadata.clone(), latest.as_ref());
    match upload_profile_bundle(
        auth,
        storage,
        composio,
        profile_id,
        "escrow",
        base_bundle_id,
        "desktop",
    ) {
        Ok(result) => {
            let metadata = synced_metadata(
                &result.bundle_id,
                crate::runtime::model::now_millis(),
                local_updated_at_ms,
                "desktop",
            );
            if let Err(error) = profile_state::write_metadata(storage, profile_id, &metadata) {
                log::warn!("could not record cloud sync metadata for {profile_id}: {error}");
            }
            Ok(CloudProfileSyncStatus {
                profile_id: profile_id.to_string(),
                state: "uploaded".to_string(),
                bundle_id: Some(result.bundle_id),
                source: Some("desktop".to_string()),
                bytes: result.bytes,
                created_at_ms: crate::runtime::model::now_millis(),
                local_updated_at_ms,
                pending: false,
                message: "This computer's browser state was saved to Cloud.".to_string(),
            })
        }
        Err(error) => {
            mark_pending_sync(storage, profile_id, metadata, latest.as_ref());
            let state = if error.code == "CLOUD_PROFILE_CONFLICT" {
                "conflict"
            } else {
                "pending"
            };
            Ok(CloudProfileSyncStatus {
                profile_id: profile_id.to_string(),
                state: state.to_string(),
                bundle_id: latest.as_ref().map(|item| item.bundle_id.clone()),
                source: latest.as_ref().map(|item| item.source.clone()),
                bytes: latest.as_ref().map(|item| item.bytes).unwrap_or(0),
                created_at_ms: latest.as_ref().map(|item| item.created_at_ms).unwrap_or(0),
                local_updated_at_ms,
                pending: true,
                message: error.message,
            })
        }
    }
}

fn probe_profile_status(
    auth: &AuthManager,
    storage: &StoragePaths,
    profile_id: &str,
) -> Result<CloudProfileSyncStatus, KeresError> {
    let local_updated_at_ms =
        profile_state::latest_modified_ms(&storage.profiles_dir.join(profile_id));
    let metadata = read_sync_metadata(storage, profile_id);
    let pending = metadata
        .as_ref()
        .map(|item| item.pending_local_changes)
        .unwrap_or(false);
    let client = match client(auth) {
        Ok(client) => client,
        Err(error) => {
            return Ok(unavailable_status(
                profile_id,
                local_updated_at_ms,
                pending,
                error.message,
            ));
        }
    };
    let latest = match client.latest_bundle_optional(&storage.workspace_id, profile_id) {
        Ok(latest) => latest,
        Err(error) => {
            return Ok(unavailable_status(
                profile_id,
                local_updated_at_ms,
                pending,
                error.message,
            ));
        }
    };
    let state = profile_state::assess(
        metadata.as_ref(),
        latest.as_ref().map(|item| item.bundle_id.as_str()),
        latest.as_ref().map(|item| item.created_at_ms).unwrap_or(0),
        local_updated_at_ms,
    );
    Ok(sync_status(
        profile_id,
        sync_state_name(state),
        latest.as_ref(),
        local_updated_at_ms,
        pending,
        sync_state_message(state),
    ))
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncResult {
    pub bundle_id: String,
    pub bytes: u64,
    pub key_mode: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudProfilePullResult {
    pub bundle_id: String,
    pub source: String,
    pub bytes: u64,
    pub created_at_ms: u64,
    pub applied: bool,
    pub local_updated_at_ms: u64,
    pub state: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudProfileSyncStatus {
    pub profile_id: String,
    pub state: String,
    pub bundle_id: Option<String>,
    pub source: Option<String>,
    pub bytes: u64,
    pub created_at_ms: u64,
    pub local_updated_at_ms: u64,
    pub pending: bool,
    pub message: String,
}
#[tauri::command]
pub async fn task_report_remote_alert(
    state: State<'_, AppState>,
    task_id: String,
    status: String,
    error_code: Option<String>,
    summary: Option<String>,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.workspace().tasks.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), KeresError> {
        let definition = tasks.get(&task_id)?;
        let remote = definition
            .delivery
            .as_ref()
            .map(|item| item.remote)
            .unwrap_or(false);
        let watching = !definition.watches.is_empty();
        if !remote || (definition.schedule.is_none() && !watching) {
            return Ok(());
        }
        if matches!(
            definition.execution_target,
            crate::tasks::model::ExecutionTarget::Cloud
        ) {
            return Ok(());
        }
        // Local watches own their alert step. No synthetic started/completed
        // notification: the terminal event archived "started" almost
        // immediately, producing a stale badge and a misleading phone push.
        if watching && matches!(status.as_str(), "started" | "triggered" | "completed") {
            return Ok(());
        }
        let attempts = tasks.attempts(&task_id)?;
        let last = attempts.last();
        let summary = summary
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                last.and_then(|attempt| {
                    attempt
                        .error
                        .as_ref()
                        .map(|error| error.message.clone())
                        .or_else(|| attempt.result_summary.clone())
                })
            })
            .unwrap_or_default();
        let summary: String = summary.chars().take(1_000).collect();
        let run_id = last
            .map(|attempt| attempt.attempt_id.clone())
            .unwrap_or_else(|| format!("local:{task_id}"));
        let run_number = last.map(|attempt| attempt.attempt_number).unwrap_or(0);
        let code = error_code
            .or_else(|| last.and_then(|attempt| attempt.error.as_ref()?.code.clone()))
            .unwrap_or_default();
        let requested = if status == "triggered" {
            "started".to_string()
        } else {
            status.clone()
        };
        let effective_status = if requested == "failed" {
            let lowered = code.to_ascii_lowercase();
            if lowered.contains("unlock") {
                "needs_unlock".to_string()
            } else if lowered.contains("login") || lowered.contains("auth") {
                "needs_login".to_string()
            } else {
                requested.clone()
            }
        } else {
            requested.clone()
        };
        // A local watch already has a purposeful alert step. Its synthetic
        // "started" alert was the badge that appeared and was immediately
        // archived on the next terminal event; the custom watch message is
        // the only user-facing notification. Keep failure-class alerts as a
        // safety net if the workflow itself cannot reach its alert step.
        let events = if watching {
            vec![
                "failed",
                "missed",
                "needs_login",
                "needs_unlock",
                "recovered",
            ]
        } else {
            vec![
                "completed",
                "failed",
                "missed",
                "needs_login",
                "needs_unlock",
                "recovered",
            ]
        };
        let body = serde_json::json!({
            "event": if effective_status == "started" { "run_started" } else { "run_terminal" },
            "status": effective_status,
            "workspaceId": workspace_id,
            "taskId": definition.id,
            "taskName": definition.name,
            "scheduleId": definition.id,
            "runId": run_id,
            "runNumber": run_number,
            "errorCode": code,
            "summary": summary,
            "alertPolicy": {
                "events": events,
                "destinations": ["keres_remote"],
                "autoArchive": "next_run"
            }
        });
        client(&auth)?.report_schedule_event(&body)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_locations(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.call_cloud_api("GET", "/v1/cloud/locations", None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_get_settings(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = workspace_id.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let path = format!(
            "/v1/cloud/settings?workspaceId={}",
            workspace_id.replace('%', "%25")
        );
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_update_settings(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
    input: serde_json::Value,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = workspace_id.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let path = format!(
            "/v1/cloud/settings?workspaceId={}",
            workspace_id.replace('%', "%25")
        );
        client(&auth)?.call_cloud_api("PATCH", &path, Some(&input))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

fn trigger_id_path(trigger_id: &str, suffix: &str) -> String {
    format!(
        "/v1/triggers/{}{}",
        trigger_id.replace('%', "%25").replace('/', "%2F"),
        suffix
    )
}

#[tauri::command]
pub async fn trigger_catalog(
    state: State<'_, AppState>,
    toolkit: Option<String>,
    query: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut params: Vec<String> = Vec::new();
        if let Some(toolkit) = toolkit.filter(|value| !value.trim().is_empty()) {
            params.push(format!("toolkit={}", toolkit.replace('%', "%25")));
        }
        if let Some(query) = query.filter(|value| !value.trim().is_empty()) {
            params.push(format!("query={}", query.replace('%', "%25").replace(' ', "%20")));
        }
        let path = if params.is_empty() {
            "/v1/triggers/catalog".to_string()
        } else {
            format!("/v1/triggers/catalog?{}", params.join("&"))
        };
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_status(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = match workspace_id.filter(|value| !value.trim().is_empty()) {
            Some(workspace_id) => format!(
                "/v1/triggers/status?workspaceId={}",
                workspace_id.replace('%', "%25")
            ),
            None => "/v1/triggers/status".to_string(),
        };
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_list(
    state: State<'_, AppState>,
    task_id: Option<String>,
    workspace_id: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut params: Vec<String> = Vec::new();
        if let Some(task_id) = task_id.filter(|value| !value.trim().is_empty()) {
            params.push(format!("taskId={}", task_id.replace('%', "%25")));
        }
        if let Some(workspace_id) = workspace_id.filter(|value| !value.trim().is_empty()) {
            params.push(format!("workspaceId={}", workspace_id.replace('%', "%25")));
        }
        let path = if params.is_empty() {
            "/v1/triggers".to_string()
        } else {
            format!("/v1/triggers?{}", params.join("&"))
        };
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_create(
    state: State<'_, AppState>,
    input: serde_json::Value,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.call_cloud_api("POST", "/v1/triggers", Some(&input))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_update(
    state: State<'_, AppState>,
    trigger_id: String,
    input: serde_json::Value,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = trigger_id_path(&trigger_id, "");
        client(&auth)?.call_cloud_api("PATCH", &path, Some(&input))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_delete(
    state: State<'_, AppState>,
    trigger_id: String,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = trigger_id_path(&trigger_id, "");
        client(&auth)?.call_cloud_api("DELETE", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_sample(
    state: State<'_, AppState>,
    trigger_id: String,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = trigger_id_path(&trigger_id, "/sample");
        client(&auth)?.call_cloud_api("POST", &path, Some(&serde_json::json!({})))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn trigger_events(
    state: State<'_, AppState>,
    trigger_id: String,
    limit: Option<u32>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = trigger_id_path(
            &trigger_id,
            &format!("/events?limit={}", limit.unwrap_or(30).clamp(1, 100)),
        );
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_network_usage(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = workspace_id.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let path = format!(
            "/v1/cloud/network-usage?workspaceId={}",
            workspace_id.replace('%', "%25")
        );
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_network_runs(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<serde_json::Value, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = workspace_id.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let path = format!(
            "/v1/cloud/network-runs?workspaceId={}",
            workspace_id.replace('%', "%25")
        );
        client(&auth)?.call_cloud_api("GET", &path, None)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_profile(
    state: State<'_, AppState>,
    profile_group_id: String,
    key_mode: Option<String>,
) -> Result<CloudSyncResult, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let workspace_id = storage.workspace_id.clone();
    let tasks = state.workspace().tasks.clone();
    let profiles = state.workspace().profiles.clone();
    let human = state.workspace().human_recordings.clone();
    let composio = state.composio.clone();
    let runtime = state.runtime.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<CloudSyncResult, KeresError> {
        let key_mode = key_mode.unwrap_or_else(|| "escrow".to_string());
        // Capture logical login state from a running local browser so a
        // login made on this computer can be applied on another OS/engine.
        if runtime
            .find_active_runtime_for_profile(&profile_group_id)
            .is_some()
        {
            match portable_state::capture(&runtime, &sessions, &automation, &profile_group_id) {
                Ok(Some(state)) => {
                    if let Err(error) = portable_state::save(&storage, &profile_group_id, &state) {
                        log::warn!("cloud_portable_state_save_failed {}", error.message);
                    }
                }
                Ok(None) => {}
                Err(error) => log::warn!("cloud_portable_state_capture_failed {}", error.message),
            }
        }
        let base_bundle_id = client(&auth)?
            .latest_bundle_optional(&storage.workspace_id, &profile_group_id)
            .ok()
            .flatten()
            .map(|latest| latest.bundle_id)
            .unwrap_or_default();
        let result = upload_profile_bundle(
            &auth,
            &storage,
            &composio,
            &profile_group_id,
            &key_mode,
            &base_bundle_id,
            "desktop",
        )?;
        let local_updated_at_ms =
            profile_state::latest_modified_ms(&storage.profiles_dir.join(&profile_group_id));
        let metadata = synced_metadata(
            &result.bundle_id,
            crate::runtime::model::now_millis(),
            local_updated_at_ms,
            "desktop",
        );
        if let Err(error) = profile_state::write_metadata(&storage, &profile_group_id, &metadata) {
            log::warn!("could not record cloud sync metadata for {profile_group_id}: {error}");
        }
        let client = client(&auth)?;
        if let Ok(definitions) = tasks.list() {
            let catalog: Vec<(String, String, String)> = definitions
                .iter()
                .filter(|task| {
                    matches!(
                        task.execution_target,
                        crate::tasks::model::ExecutionTarget::Cloud
                    ) && task.schedule.is_none()
                })
                .map(|task| {
                    (
                        task.id.clone(),
                        task.name.clone(),
                        task_profile_group_id(&storage, &human, task, &profile_group_id),
                    )
                })
                .collect();
            let _ = client.sync_task_catalog(Some(workspace_id.as_str()), &catalog);
        }
        let profile_catalog: Vec<(String, String, String)> = profiles
            .list()
            .into_iter()
            .map(|profile| {
                (
                    profile.id,
                    profile.name,
                    format!("{:?}", profile.engine).to_lowercase(),
                )
            })
            .collect();
        let _ = client.sync_profile_catalog(Some(workspace_id.as_str()), &profile_catalog);
        Ok(result)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_pull_profile(
    state: State<'_, AppState>,
    profile_id: String,
    force: Option<bool>,
) -> Result<CloudProfilePullResult, KeresErrorDto> {
    let force = force.unwrap_or(false);
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let profiles = state.workspace().profiles.clone();
    let runtime = state.runtime.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<CloudProfilePullResult, KeresError> {
        profiles.get(&profile_id)?;
        let workspace_id = storage.workspace_id.clone();
        let local_updated_at_ms =
            profile_state::latest_modified_ms(&storage.profiles_dir.join(&profile_id));
        let metadata = read_sync_metadata(&storage, &profile_id);
        let client = client(&auth)?;
        let latest = client.latest_bundle(&workspace_id, &profile_id)?;
        let state = profile_state::assess(
            metadata.as_ref(),
            Some(latest.bundle_id.as_str()),
            latest.created_at_ms,
            local_updated_at_ms,
        );
        if !force && state != ProfileSyncState::CloudNewer {
            return Ok(CloudProfilePullResult {
                bundle_id: latest.bundle_id,
                source: latest.source,
                bytes: latest.bytes,
                created_at_ms: latest.created_at_ms,
                applied: false,
                local_updated_at_ms,
                state: sync_state_name(state).to_string(),
            });
        }
        apply_profile_bundle(
            &auth,
            &storage,
            &profiles,
            &runtime,
            &sessions,
            &automation,
            &profile_id,
            &latest,
        )
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

/// Checks cloud state before a manual desktop profile launch. Cloud changes are
/// applied automatically; a genuine two-sided conflict is returned to the UI so
/// the launch can pause until the user chooses a version.
#[tauri::command]
pub async fn cloud_profile_launch_plan(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<CloudProfileSyncStatus, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let profiles = state.workspace().profiles.clone();
    let runtime = state.runtime.clone();
    let sessions = state.sessions.clone();
    let automation = state.automation.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<CloudProfileSyncStatus, KeresError> {
        let descriptor = profiles.get(&profile_id)?;
        let local_updated_at_ms =
            profile_state::latest_modified_ms(&storage.profiles_dir.join(&profile_id));
        if matches!(
            descriptor.status,
            crate::profile::model::ProfileState::Starting
                | crate::profile::model::ProfileState::Running
        ) {
            return Ok(sync_status(
                &profile_id,
                "running",
                None,
                local_updated_at_ms,
                false,
                "This profile is already running.",
            ));
        }
        let metadata = read_sync_metadata(&storage, &profile_id);
        let pending = metadata
            .as_ref()
            .map(|item| item.pending_local_changes)
            .unwrap_or(false);
        let client = match client(&auth) {
            Ok(client) => client,
            Err(error) => {
                return Ok(unavailable_status(
                    &profile_id,
                    local_updated_at_ms,
                    pending,
                    error.message,
                ));
            }
        };
        let latest = match client.latest_bundle_optional(&storage.workspace_id, &profile_id) {
            Ok(latest) => latest,
            Err(error) => {
                return Ok(unavailable_status(
                    &profile_id,
                    local_updated_at_ms,
                    pending,
                    error.message,
                ));
            }
        };
        let state = profile_state::assess(
            metadata.as_ref(),
            latest.as_ref().map(|item| item.bundle_id.as_str()),
            latest.as_ref().map(|item| item.created_at_ms).unwrap_or(0),
            local_updated_at_ms,
        );
        if state == ProfileSyncState::CloudNewer {
            let Some(latest) = latest else {
                return Ok(sync_status(
                    &profile_id,
                    "noCloud",
                    None,
                    local_updated_at_ms,
                    pending,
                    sync_state_message(ProfileSyncState::NoCloud),
                ));
            };
            return match apply_profile_bundle(
                &auth,
                &storage,
                &profiles,
                &runtime,
                &sessions,
                &automation,
                &profile_id,
                &latest,
            ) {
                Ok(result) => Ok(sync_status(
                    &profile_id,
                    "pulled",
                    Some(&latest),
                    result.local_updated_at_ms,
                    false,
                    "Cloud browser changes were applied before launch.",
                )),
                Err(error) => Ok(unavailable_status(
                    &profile_id,
                    local_updated_at_ms,
                    pending,
                    format!("Cloud state could not be applied: {}", error.message),
                )),
            };
        }
        Ok(sync_status(
            &profile_id,
            sync_state_name(state),
            latest.as_ref(),
            local_updated_at_ms,
            pending,
            sync_state_message(state),
        ))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_profile_sync_status(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<CloudProfileSyncStatus, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let profiles = state.workspace().profiles.clone();
    tauri::async_runtime::spawn_blocking(move || {
        profiles.get(&profile_id)?;
        probe_profile_status(&auth, &storage, &profile_id)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

/// Saves a stopped local profile to Cloud when this computer has newer state.
/// Automatic callers pass force=false; explicit recovery actions may force an
/// upload after the user has chosen this computer's state.
#[tauri::command]
pub async fn cloud_profile_publish(
    state: State<'_, AppState>,
    profile_id: String,
    force: Option<bool>,
) -> Result<CloudProfileSyncStatus, KeresErrorDto> {
    let force = force.unwrap_or(false);
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let profiles = state.workspace().profiles.clone();
    let composio = state.composio.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<CloudProfileSyncStatus, KeresError> {
        let descriptor = profiles.get(&profile_id)?;
        let local_updated_at_ms =
            profile_state::latest_modified_ms(&storage.profiles_dir.join(&profile_id));
        if matches!(
            descriptor.status,
            crate::profile::model::ProfileState::Starting
                | crate::profile::model::ProfileState::Running
        ) {
            return Ok(sync_status(
                &profile_id,
                "running",
                None,
                local_updated_at_ms,
                false,
                "Stop the browser before saving its state to Cloud.",
            ));
        }
        publish_profile_inner(&auth, &storage, &composio, &profile_id, force)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

/// Retries uploads that failed while the app was shutting down or offline.
/// Called once at startup. Cloud-side conflicts stay pending instead of being
/// forced over a newer PWA copy.
#[tauri::command]
pub async fn cloud_flush_pending_profiles(
    state: State<'_, AppState>,
) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let profiles = state.workspace().profiles.clone();
    let composio = state.composio.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<u64, KeresError> {
        let mut uploaded = 0;
        for descriptor in profiles.list() {
            let Some(metadata) = read_sync_metadata(&storage, &descriptor.id) else {
                continue;
            };
            if !metadata.pending_local_changes {
                continue;
            }
            if matches!(
                descriptor.status,
                crate::profile::model::ProfileState::Starting
                    | crate::profile::model::ProfileState::Running
            ) {
                continue;
            }
            if let Ok(status) =
                publish_profile_inner(&auth, &storage, &composio, &descriptor.id, false)
            {
                if status.state == "uploaded" {
                    uploaded += 1;
                }
            }
        }
        Ok(uploaded)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_profile_catalog(state: State<'_, AppState>) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    let profiles = state.workspace().profiles.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let catalog: Vec<(String, String, String)> = profiles
            .list()
            .into_iter()
            .map(|profile| {
                (
                    profile.id,
                    profile.name,
                    format!("{:?}", profile.engine).to_lowercase(),
                )
            })
            .collect();
        client(&auth)?.sync_profile_catalog(Some(workspace_id.as_str()), &catalog)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_task_catalog(
    state: State<'_, AppState>,
    profile_group_id: String,
) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.workspace().storage.clone();
    let storage_for_catalog = storage.clone();
    let workspace_id = storage.workspace_id.clone();
    let tasks = state.workspace().tasks.clone();
    let human = state.workspace().human_recordings.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let definitions = tasks.list()?;
        let catalog: Vec<(String, String, String)> = definitions
            .into_iter()
            .filter(|task| {
                matches!(
                    task.execution_target,
                    crate::tasks::model::ExecutionTarget::Cloud
                ) && task.schedule.is_none()
            })
            .map(|task| {
                let profile =
                    task_profile_group_id(&storage_for_catalog, &human, &task, &profile_group_id);
                (task.id, task.name, profile)
            })
            .collect();
        client(&auth)?.sync_task_catalog(Some(workspace_id.as_str()), &catalog)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

const REMOTE_PASSKEY_PREFIX: &str = "remote.passkey.";

fn remote_passkey_id(id: &str) -> String {
    format!("{REMOTE_PASSKEY_PREFIX}{id}")
}

#[tauri::command]
pub async fn cloud_create_remote_passkey(
    state: State<'_, AppState>,
    label: Option<String>,
) -> Result<RemotePasskeyDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<RemotePasskeyDto, KeresError> {
        let label = label.unwrap_or_else(|| "Keres Remote device".to_string());
        let created = client(&auth)?.create_remote_passkey(&label)?;
        let store = KeyringCredentialStore;
        store.set(
            &remote_passkey_id(&created.id),
            &created.label,
            &created.passkey,
        )?;
        Ok(created)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_list_remote_passkeys(
    state: State<'_, AppState>,
) -> Result<Vec<RemotePasskeyDto>, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<RemotePasskeyDto>, KeresError> {
        let store = KeyringCredentialStore;
        let mut rows = client(&auth)?.list_remote_passkeys()?;
        for row in &mut rows {
            if let Ok(Some((label, _))) = store.get(&remote_passkey_id(&row.id)) {
                if row.label.is_empty() {
                    row.label = label;
                }
            }
        }
        Ok(rows)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_reveal_remote_passkey(id: String) -> Result<RemotePasskeyDto, KeresErrorDto> {
    tauri::async_runtime::spawn_blocking(move || -> Result<RemotePasskeyDto, KeresError> {
        let store = KeyringCredentialStore;
        let (label, passkey) = store.get(&remote_passkey_id(&id))?.ok_or_else(|| {
            KeresError::new(
                "REMOTE_PASSKEY_NOT_LOCAL",
                ErrorCategory::Cloud,
                "This passkey was generated on another device. Generate a new one here."
                    .to_string(),
            )
        })?;
        Ok(RemotePasskeyDto {
            id,
            label,
            passkey,
            device_id: String::new(),
            device_name: String::new(),
            created_at: String::new(),
            last_used_at: None,
        })
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_revoke_remote_passkey(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), KeresError> {
        client(&auth)?.revoke_remote_passkey(&id)?;
        KeyringCredentialStore.delete(&remote_passkey_id(&id))?;
        Ok(())
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_schedule(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.workspace().tasks.clone();
    let storage = state.workspace().storage.clone();
    let human = state.workspace().human_recordings.clone();
    let workspace_id = storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let definition = tasks.get(&task_id)?;
        let schedule = definition.schedule.clone().ok_or_else(|| {
            KeresError::new(
                "CLOUD_SCHEDULE_REQUIRED",
                ErrorCategory::Cloud,
                "Schedule the task before sending it to the cloud.".to_string(),
            )
        })?;
        let occurrences = crate::tasks::TaskManager::preview_schedule(&schedule, 2)?;
        let run_at_ms = occurrences.first().copied().ok_or_else(|| {
            KeresError::new(
                "CLOUD_SCHEDULE_EMPTY",
                ErrorCategory::Cloud,
                "The schedule has no upcoming run.".to_string(),
            )
        })?;
        let period_ms = occurrences
            .get(1)
            .map(|next| next.saturating_sub(run_at_ms))
            .unwrap_or(0);
        let client = client(&auth)?;
        let status = client.status(Some(workspace_id.as_str()))?;
        let machine = status.machines.first().ok_or_else(|| {
            KeresError::new(
                "CLOUD_NOT_CONFIGURED",
                ErrorCategory::Cloud,
                "Enable Keres Cloud before scheduling a cloud run.".to_string(),
            )
        })?;
        let recurrence = serde_json::to_value(&schedule.kind)
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_else(|| "daily".to_string());
        let missed = match schedule.missed_policy {
            crate::tasks::schedule::MissedRunPolicy::RunOnRecovery => "run_on_recovery",
            crate::tasks::schedule::MissedRunPolicy::Skip => "skip",
        };
        let schedule_label = schedule_label(&schedule);
        let cloud_definition = CloudScheduleDefinitionDto {
            kind: recurrence.clone(),
            timezone: schedule.timezone.clone(),
            utc_offset_minutes: Some(schedule.utc_offset_minutes),
            run_at_ms: schedule.run_at_ms,
            hour: schedule.hour,
            minute: schedule.minute,
            days_of_week: schedule.days_of_week.clone(),
            day_of_month: schedule.day_of_month,
            month_policy: serde_json::to_value(schedule.month_policy)
                .ok()
                .and_then(|value| value.as_str().map(str::to_string)),
            interval_ms: schedule.interval_ms,
            anchor_ms: schedule.anchor_ms,
            cron_expr: schedule.cron_expr.clone(),
            start_at_ms: schedule.start_at_ms,
            end_at_ms: schedule.end_at_ms,
        };
        let remote_alerts = definition.delivery.as_ref().map(|d| d.remote).unwrap_or(false);
        let alert_policy = remote_alerts.then(|| {
            serde_json::json!({
                "events": ["completed", "failed", "missed", "needs_login", "needs_unlock", "recovered"],
                "destinations": ["keres_remote"],
                "autoArchive": "next_run"
            })
        });
        let profile_group_id =
            task_profile_group_id(&storage, &human, &definition, &machine.profile_group_id);
        client.sync_schedule(&SyncScheduleRequest {
            task_id: &task_id,
            workspace_id: workspace_id.as_str(),
            task_name: &definition.name,
            schedule_label: &schedule_label,
            profile_group_id: &profile_group_id,
            recurrence: &recurrence,
            period_ms,
            run_at_ms,
            end_at_ms: schedule.end_at_ms,
            timezone: &schedule.timezone,
            missed_policy: missed,
            definition: cloud_definition,
            alert_policy,
        })
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_enroll_server(
    state: State<'_, AppState>,
    profile_group_id: String,
    always_on: Option<bool>,
) -> Result<CloudEnrollDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.enroll_byo(
            &profile_group_id,
            Some(workspace_id.as_str()),
            always_on.unwrap_or(false),
        )
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_remote_login_status(
    state: State<'_, AppState>,
    session_id: String,
    token: String,
) -> Result<RemoteLoginStatusDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.remote_login_status(&session_id, &token)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_close_remote_login(
    state: State<'_, AppState>,
    session_id: String,
    skip_save: Option<bool>,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let skip_save = skip_save.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.close_remote_login(&session_id, skip_save)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_retry_remote_login(
    state: State<'_, AppState>,
    session_id: String,
    token: String,
) -> Result<crate::cloud::control::RemoteLoginStatusDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.retry_remote_login_save(&session_id, &token)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_files_list(
    state: State<'_, AppState>,
    path: Option<String>,
) -> Result<CloudFilesListDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    let path = path.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.list_cloud_files(&workspace_id, &path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_upload(
    state: State<'_, AppState>,
    path: String,
    local_path: String,
) -> Result<CloudFileEntryDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.upload_cloud_file(&workspace_id, &path, &local_path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_download(
    state: State<'_, AppState>,
    path: String,
    destination: String,
) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.download_cloud_file(&workspace_id, &path, &destination)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_delete(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.delete_cloud_path(&workspace_id, &path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_create_folder(
    state: State<'_, AppState>,
    path: String,
) -> Result<CloudFileEntryDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.create_cloud_folder(&workspace_id, &path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFilePreviewDto {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pages: Option<usize>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}

fn preview_mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        _ => return None,
    })
}

#[tauri::command]
pub async fn cloud_files_preview(
    state: State<'_, AppState>,
    path: String,
) -> Result<CloudFilePreviewDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    let temp_dir = state.workspace().storage.temp_dir.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<CloudFilePreviewDto, KeresError> {
        use base64::Engine as _;
        let extension = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        let local = temp_dir.join(format!(
            "keres-cloud-preview-{}.{}",
            crate::runtime::model::now_millis(),
            if extension.is_empty() {
                "bin"
            } else {
                extension.as_str()
            }
        ));
        let result = (|| {
            client(&auth)?.download_cloud_file(
                &workspace_id,
                &path,
                local.to_string_lossy().as_ref(),
            )?;
            let metadata = std::fs::metadata(&local)
                .map_err(|error| KeresError::io("unable to inspect cloud file", error))?;
            if let Some(mime) = preview_mime(&extension) {
                const LIMIT: u64 = 12 * 1024 * 1024;
                if metadata.len() > LIMIT {
                    return Err(KeresError::invalid_argument(
                        "file is too large for inline preview; download it instead",
                    ));
                }
                let bytes = std::fs::read(&local)
                    .map_err(|error| KeresError::io("unable to read cloud file", error))?;
                return Ok(CloudFilePreviewDto {
                    kind: "media".to_string(),
                    mime: Some(mime.to_string()),
                    base64: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
                    content: None,
                    pages: None,
                    columns: Vec::new(),
                    rows: Vec::new(),
                    truncated: false,
                });
            }
            let document = crate::documents::read_document(&local, None)?;
            let content = if document.text.is_empty() {
                None
            } else {
                Some(document.text)
            };
            let kind = if !document.rows.is_empty() || !document.columns.is_empty() {
                "sheet"
            } else if content.is_some() || document.pages.is_some() {
                "document"
            } else {
                "none"
            };
            Ok(CloudFilePreviewDto {
                kind: kind.to_string(),
                mime: None,
                base64: None,
                content,
                pages: document.pages,
                columns: document.columns,
                rows: document.rows,
                truncated: document.truncated,
            })
        })();
        let _ = std::fs::remove_file(&local);
        result
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_copy(
    state: State<'_, AppState>,
    from_path: String,
    to_path: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.copy_cloud_path(&workspace_id, &from_path, &to_path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_files_move(
    state: State<'_, AppState>,
    from_path: String,
    to_path: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.move_cloud_path(&workspace_id, &from_path, &to_path)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_schedule_action(
    state: State<'_, AppState>,
    schedule_id: String,
    action: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?
            .set_schedule_state(&schedule_id, &action)
            .map(|_| ())
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_schedule_delete(
    state: State<'_, AppState>,
    schedule_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.delete_schedule(&schedule_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

/// Delete a cloud copy's server footprint (schedules, jobs, catalog entry).
#[tauri::command]
pub async fn cloud_task_delete(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.delete_task(&task_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_checkout(
    state: State<'_, AppState>,
    product_key: String,
    quantity: Option<u64>,
) -> Result<String, KeresErrorDto> {
    let auth = state.auth.clone();
    let account_id = auth
        .account_id()
        .ok_or_else(KeresError::auth_required)
        .map_err(KeresErrorDto::from)?;
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.checkout(&account_id, &product_key, quantity.unwrap_or(1))
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_cancel_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<CloudJobDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.cancel_job(&job_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_delete_job(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.delete_job(&job_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_clear_jobs(state: State<'_, AppState>) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.clear_jobs())
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_status(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<CloudStatusDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.status(workspace_id.as_deref()))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_enable(
    state: State<'_, AppState>,
    profile_group_id: String,
    key_mode: Option<String>,
    size: Option<String>,
    cloud_pack: Option<String>,
    region: Option<String>,
    connection_mode: Option<String>,
    workspace_id: Option<String>,
) -> Result<CloudMachineDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let request = EnableCloudRequest {
            mode: "managed",
            profile_group_id,
            region: region.unwrap_or_else(|| "fra".to_string()),
            size: size.unwrap_or_else(|| "standard".to_string()),
            cloud_pack: cloud_pack.unwrap_or_else(|| "balanced".to_string()),
            key_mode: key_mode.unwrap_or_else(|| "device".to_string()),
            connection_mode,
            workspace_id: workspace_id.filter(|id| !id.is_empty()),
        };
        client(&auth)?.enable(&request)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_watch(
    state: State<'_, AppState>,
    task_id: String,
) -> Result<crate::tasks::model::TaskDefinition, KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.workspace().tasks.clone();
    let watches = state.workspace().watches.clone();
    let workspace_id = state.workspace().storage.workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let task = tasks.get(&task_id)?;
        if task.watches.is_empty() {
            return Err(KeresError::task_invalid(
                "this task has no live watch configured",
            ));
        }
        let status = client(&auth)?.status(Some(workspace_id.as_str()))?;
        let machine = status.machines.first().ok_or_else(|| {
            KeresError::new(
                "CLOUD_NOT_CONFIGURED",
                ErrorCategory::Cloud,
                "Turn on Always-On first.".to_string(),
            )
        })?;
        if !machine.always_on {
            return Err(KeresError::new(
                "CLOUD_ALWAYS_ON_REQUIRED",
                ErrorCategory::Cloud,
                "Turn on Always-On Watchers before moving this watch to Cloud.".to_string(),
            ));
        }
        let _ = watches.disarm(&task_id);
        tasks.set_execution_target(&task_id, crate::tasks::model::ExecutionTarget::Cloud)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_disable(
    state: State<'_, AppState>,
    machine_id: String,
    workspace_id: Option<String>,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.disable(&machine_id, workspace_id.as_deref())
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_remove(
    state: State<'_, AppState>,
    machine_id: String,
    workspace_id: Option<String>,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.remove(&machine_id, workspace_id.as_deref())
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_run_now(
    state: State<'_, AppState>,
    task_id: String,
    profile_group_id: String,
    workspace_id: Option<String>,
) -> Result<CloudJobDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.workspace().tasks.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let task_name = tasks
            .get(&task_id)
            .map(|definition| definition.name)
            .unwrap_or_default();
        client(&auth)?.run_now(
            &task_id,
            &task_name,
            &profile_group_id,
            workspace_id.as_deref(),
        )
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_remote_login(
    state: State<'_, AppState>,
    machine_id: String,
    profile_id: String,
    login_url: Option<String>,
    viewport_width: Option<u32>,
    viewport_height: Option<u32>,
    viewport_dpr: Option<f64>,
) -> Result<RemoteLoginDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let login_url = login_url.unwrap_or_else(|| "about:blank".to_string());
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.remote_login_with_viewport(
            &machine_id,
            &profile_id,
            &login_url,
            viewport_width,
            viewport_height,
            viewport_dpr,
        )
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

fn join_error(error: tauri::Error) -> KeresErrorDto {
    KeresErrorDto::from(KeresError::internal(format!(
        "cloud state task failed: {error}"
    )))
}

fn schedule_label(schedule: &crate::tasks::schedule::Schedule) -> String {
    use crate::tasks::schedule::ScheduleKind;
    let time = match (schedule.hour, schedule.minute) {
        (Some(hour), Some(minute)) => format!(" at {hour:02}:{minute:02}"),
        _ => String::new(),
    };
    match schedule.kind {
        ScheduleKind::Once => "Once".to_string(),
        ScheduleKind::Daily => format!("Every day{time}"),
        ScheduleKind::Weekly => {
            if schedule.days_of_week == [0, 1, 2, 3, 4] {
                format!("Every weekday{time}")
            } else {
                format!("Every week{time}")
            }
        }
        ScheduleKind::Monthly => format!(
            "Monthly on day {}{time}",
            schedule.day_of_month.unwrap_or(1)
        ),
        ScheduleKind::Interval => {
            let hours = (schedule.interval_ms.unwrap_or(0) / 3_600_000).max(1);
            format!("Every {hours} hour{}", if hours == 1 { "" } else { "s" })
        }
        ScheduleKind::Cron => "Custom schedule".to_string(),
    }
}
