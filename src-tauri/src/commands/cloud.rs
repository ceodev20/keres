//! Cloud execution IPC (Stage 31D, ADR-060).
//!
//! Thin desktop surface over the Keres control plane. The desktop never sees
//! a provider token and never talks to Fly directly.

use tauri::State;
use zeroize::Zeroizing;

use crate::auth::AuthManager;
use crate::cloud::control::SyncScheduleRequest;
use crate::cloud::control::{
    CloudEnrollDto, CloudFileEntryDto, CloudFilesListDto, CloudJobDto, CloudMachineDto,
    CloudScheduleDefinitionDto, CloudStatusDto, ControlClient, EnableCloudRequest, RemoteLoginDto,
    RemotePasskeyDto,
};
use crate::cloud::sync;
use crate::errors::{ErrorCategory, KeresError, KeresErrorDto};
use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};
use crate::state::AppState;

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

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncResult {
    pub bundle_id: String,
    pub bytes: u64,
    pub key_mode: String,
}
#[tauri::command]
pub async fn task_report_remote_alert(
    state: State<'_, AppState>,
    task_id: String,
    status: String,
    error_code: Option<String>,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), KeresError> {
        let definition = tasks.get(&task_id)?;
        let remote = definition.delivery.as_ref().map(|item| item.remote).unwrap_or(false);
        if !remote || definition.schedule.is_none() {
            return Ok(());
        }
        if matches!(definition.execution_target, crate::tasks::model::ExecutionTarget::Cloud) {
            return Ok(());
        }
        let attempts = tasks.attempts(&task_id)?;
        let last = attempts.last();
        if status != "missed" && status != "started" {
            let scheduled = last
                .and_then(|attempt| attempt.trigger.as_ref())
                .map(|trigger| matches!(trigger.source, crate::tasks::model::TriggerSource::Scheduled))
                .unwrap_or(false);
            if !scheduled {
                return Ok(());
            }
        }
        let summary = last
            .and_then(|attempt| {
                attempt
                    .error
                    .as_ref()
                    .map(|error| error.message.clone())
                    .or_else(|| attempt.result_summary.clone())
            })
            .unwrap_or_default();
        let run_id = last
            .map(|attempt| attempt.attempt_id.clone())
            .unwrap_or_else(|| format!("local:{task_id}"));
        let run_number = last.map(|attempt| attempt.attempt_number).unwrap_or(0);
        let code = error_code
            .or_else(|| last.and_then(|attempt| attempt.error.as_ref()?.code.clone()))
            .unwrap_or_default();
        let effective_status = if status == "failed" {
            let lowered = code.to_ascii_lowercase();
            if lowered.contains("unlock") {
                "needs_unlock".to_string()
            } else if lowered.contains("login") || lowered.contains("auth") {
                "needs_login".to_string()
            } else {
                status.clone()
            }
        } else {
            status.clone()
        };
        let body = serde_json::json!({
            "event": if effective_status == "started" { "run_started" } else { "run_terminal" },
            "status": effective_status,
            "taskId": definition.id,
            "taskName": definition.name,
            "scheduleId": definition.id,
            "runId": run_id,
            "runNumber": run_number,
            "errorCode": code,
            "summary": summary,
            "alertPolicy": {
                "events": ["completed", "failed", "missed", "needs_login", "needs_unlock", "recovered"],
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
pub async fn cloud_sync_profile(
    state: State<'_, AppState>,
    profile_group_id: String,
    key_mode: Option<String>,
) -> Result<CloudSyncResult, KeresErrorDto> {
    let auth = state.auth.clone();
    let storage = state.storage.clone();
    let tasks = state.tasks.clone();
    let profiles = state.profiles.clone();
    let composio = state.composio.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let key_mode = key_mode.unwrap_or_else(|| "escrow".to_string());
        let credentials = KeyringCredentialStore;
        let (_, stored_key) = credentials
            .get(CLOUD_BUNDLE_KEY_ID)?
            .unwrap_or_else(|| (String::new(), String::new()));
        let data_key = if stored_key.trim().is_empty() {
            use rand::RngCore;
            let mut bytes = [0u8; 32];
            rand::thread_rng().fill_bytes(&mut bytes);
            use base64::Engine as _;
            let key = base64::engine::general_purpose::STANDARD.encode(bytes);
            credentials.set(CLOUD_BUNDLE_KEY_ID, "cloud-bundle", &key)?;
            key
        } else {
            stored_key
        };
        let passphrase = Zeroizing::new(data_key.clone());
        let mut provider_keys = Vec::new();
        if key_mode == "escrow" {
            for kind in crate::agent::model::ProviderKind::USER_SELECTABLE {
                let id = crate::agent::manager::credential_id(kind);
                if let Ok(Some((_, key))) = credentials.get(&id) {
                    if !key.trim().is_empty() {
                        provider_keys.push((kind.as_str().to_string(), key));
                    }
                }
            }
            // Delivery execution needs the Composio project key too. It
            // travels inside the same encrypted escrow envelope and is
            // restored into the runner's in-memory credential store.
            // Managed mode (ADR-072) never escrows a key: the runner calls
            // the Keres backend with its job token instead.
            if composio.effective_mode() == crate::config::IntegrationMode::Byo {
                if let Ok(Some((_, key))) =
                    credentials.get(crate::integrations::composio::manager::API_KEY_CREDENTIAL_ID)
                {
                    if !key.trim().is_empty() {
                        provider_keys.push(("composio".to_string(), key));
                    }
                }
            }
        }
        let output = storage.temp_dir.join(format!(
            "keres-cloud-bundle-{}.json",
            crate::runtime::model::now_millis()
        ));
        let created = sync::create_bundle(&storage, &passphrase, &provider_keys, &output);
        let result = created.and_then(|created| {
            let bytes = std::fs::read(&output)
                .map_err(|error| KeresError::io("unable to read the cloud bundle", error))?;
            let client = client(&auth)?;
            let bundle_id = client.sync_bundle(
                &profile_group_id,
                1,
                &created.sha256,
                created.bytes,
                &key_mode,
                if key_mode == "escrow" {
                    Some(data_key.as_str())
                } else {
                    None
                },
                &bytes,
            )?;
            if let Ok(definitions) = tasks.list() {
                let catalog: Vec<(String, String)> = definitions
                    .iter()
                    .filter(|task| {
                        matches!(
                            task.execution_target,
                            crate::tasks::model::ExecutionTarget::Cloud
                        ) && task.schedule.is_none()
                    })
                    .map(|task| (task.id.clone(), task.name.clone()))
                    .collect();
                let _ = client.sync_task_catalog(&profile_group_id, &catalog);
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
            let _ = client.sync_profile_catalog(&profile_catalog);
            Ok(CloudSyncResult {
                bundle_id,
                bytes: created.bytes,
                key_mode,
            })
        });
        let _ = std::fs::remove_file(&output);
        result
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_sync_profile_catalog(state: State<'_, AppState>) -> Result<u64, KeresErrorDto> {
    let auth = state.auth.clone();
    let profiles = state.profiles.clone();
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
        client(&auth)?.sync_profile_catalog(&catalog)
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
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let definitions = tasks.list()?;
        let catalog: Vec<(String, String)> = definitions
            .into_iter()
            .filter(|task| {
                matches!(
                    task.execution_target,
                    crate::tasks::model::ExecutionTarget::Cloud
                ) && task.schedule.is_none()
            })
            .map(|task| (task.id, task.name))
            .collect();
        client(&auth)?.sync_task_catalog(&profile_group_id, &catalog)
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
    let tasks = state.tasks.clone();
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
        let status = client.status()?;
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
        client.sync_schedule(&SyncScheduleRequest {
            task_id: &task_id,
            task_name: &definition.name,
            schedule_label: &schedule_label,
            profile_group_id: &machine.profile_group_id,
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
) -> Result<CloudEnrollDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.enroll_byo(&profile_group_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}
#[tauri::command]
pub async fn cloud_close_remote_login(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.close_remote_login(&session_id))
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
    let path = path.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.list_cloud_files(&path))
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
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.upload_cloud_file(&path, &local_path)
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
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.download_cloud_file(&path, &destination)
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
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.delete_cloud_path(&path))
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
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.create_cloud_folder(&path))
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
    let temp_dir = state.storage.temp_dir.clone();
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
            client(&auth)?.download_cloud_file(&path, local.to_string_lossy().as_ref())?;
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
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.copy_cloud_path(&from_path, &to_path)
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
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.move_cloud_path(&from_path, &to_path)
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
pub async fn cloud_status(state: State<'_, AppState>) -> Result<CloudStatusDto, KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.status())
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
        };
        client(&auth)?.enable(&request)
    })
    .await
    .map_err(join_error)?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_disable(
    state: State<'_, AppState>,
    machine_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.disable(&machine_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_remove(
    state: State<'_, AppState>,
    machine_id: String,
) -> Result<(), KeresErrorDto> {
    let auth = state.auth.clone();
    tauri::async_runtime::spawn_blocking(move || client(&auth)?.remove(&machine_id))
        .await
        .map_err(join_error)?
        .map_err(Into::into)
}

#[tauri::command]
pub async fn cloud_run_now(
    state: State<'_, AppState>,
    task_id: String,
    profile_group_id: String,
) -> Result<CloudJobDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let tasks = state.tasks.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let task_name = tasks
            .get(&task_id)
            .map(|definition| definition.name)
            .unwrap_or_default();
        client(&auth)?.run_now(&task_id, &task_name, &profile_group_id)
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
) -> Result<RemoteLoginDto, KeresErrorDto> {
    let auth = state.auth.clone();
    let login_url = login_url.unwrap_or_else(|| "about:blank".to_string());
    tauri::async_runtime::spawn_blocking(move || {
        client(&auth)?.remote_login(&machine_id, &profile_id, &login_url)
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
