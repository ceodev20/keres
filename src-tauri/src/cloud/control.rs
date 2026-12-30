//! Desktop control-plane client for Keres Cloud (Stage 31D).
//!
//! The desktop never talks to Fly or the provider. It presents the user's
//! Keres session token to the backend, which owns machine/job orchestration.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::errors::{ErrorCategory, KeresError};

#[derive(Debug, Clone)]
pub struct ControlClient {
    base_url: String,
    session_token: String,
    agent: ureq::Agent,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestBundleDto {
    pub bundle_id: String,
    pub profile_group_id: String,
    pub source: String,
    pub revision: u64,
    pub sha256: String,
    pub bytes: u64,
    pub created_at_ms: u64,
    pub download_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudMachineSpecsDto {
    pub cpu: String,
    pub memory_mb: u64,
    pub storage_gb: u64,
    pub region: String,
}

fn default_connection_mode() -> String {
    "automatic".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudMachineDto {
    pub machine_id: String,
    pub provider: String,
    pub profile_group_id: String,
    pub region: String,
    pub size: String,
    #[serde(default)]
    pub volume_gb: u64,
    pub key_mode: String,
    #[serde(default = "default_connection_mode")]
    pub connection_mode: String,
    #[serde(default)]
    pub fixed_ip: String,
    pub state: String,
    #[serde(default)]
    pub always_on: bool,
    pub image_version: String,
    #[serde(default)]
    pub runner_version: String,
    #[serde(default)]
    pub task_schema_version: u32,
    #[serde(default)]
    pub ready_at_ms: u64,
    #[serde(default)]
    pub last_wake_at_ms: u64,
    #[serde(default)]
    pub last_sleep_at_ms: u64,
    #[serde(default)]
    pub specs: Option<CloudMachineSpecsDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudJobDto {
    pub job_id: String,
    pub machine_id: String,
    pub task_id: String,
    #[serde(default)]
    pub task_name: String,
    #[serde(default)]
    pub schedule_label: String,
    pub occurrence_id: String,
    pub kind: String,
    pub state: String,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub created_at_ms: u64,
    #[serde(default)]
    pub not_before_ms: u64,
    #[serde(default)]
    pub finished_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudCapsDto {
    pub monthly_minutes: u64,
    pub max_job_minutes: u64,
    pub wake_buffer_ms: u64,
    pub boot_deadline_ms: u64,
    #[serde(default)]
    pub volume_gb: Option<u64>,
    #[serde(default)]
    pub cloud_files_quota_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudScheduleDto {
    pub schedule_id: String,
    pub task_id: String,
    #[serde(default)]
    pub task_name: String,
    #[serde(default)]
    pub schedule_label: String,
    pub profile_group_id: String,
    pub recurrence: String,
    pub period_ms: u64,
    pub run_at_ms: u64,
    pub wake_at_ms: u64,
    #[serde(default)]
    pub end_at_ms: Option<u64>,
    pub timezone: String,
    pub missed_policy: String,
    pub state: String,
    #[serde(default)]
    pub last_fired_at_ms: u64,
    #[serde(default)]
    pub last_error: String,
    #[serde(default)]
    pub missed_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAddonsDto {
    #[serde(default)]
    pub pack: String,
    #[serde(default)]
    pub included_compute_minutes: u64,
    #[serde(default)]
    pub monthly_compute_quantity: u64,
    #[serde(default)]
    pub addon_compute_minutes: u64,
    #[serde(default)]
    pub one_time_compute_minutes: u64,
    #[serde(default)]
    pub one_time_expires_at_ms: u64,
    #[serde(default)]
    pub monthly_storage_quantity: u64,
    #[serde(default)]
    pub monthly_storage: bool,
    #[serde(default)]
    pub storage_addon_gb: u64,
    #[serde(default)]
    pub one_time_storage_until_ms: u64,
    #[serde(default)]
    pub period_start_ms: u64,
    #[serde(default)]
    pub period_end_ms: u64,
    #[serde(default)]
    pub cloud_files_usage_bytes: u64,
    #[serde(default)]
    pub cloud_files_quota_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudUsageBreakdownDto {
    #[serde(default)]
    pub job_minutes: u64,
    #[serde(default)]
    pub interactive_minutes: u64,
    #[serde(default)]
    pub remaining_minutes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CloudWorkspaceSettingsDto {
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default = "default_max_job_minutes")]
    pub max_job_minutes: u32,
    #[serde(default = "default_browser_session_minutes")]
    pub browser_session_minutes: u32,
    #[serde(default)]
    pub default_profile_id: String,
    #[serde(default)]
    pub updated_at_ms: u64,
}

fn default_max_job_minutes() -> u32 {
    5
}

fn default_browser_session_minutes() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudStatusDto {
    pub enabled: bool,
    #[serde(default)]
    pub settings: Option<CloudWorkspaceSettingsDto>,
    pub machines: Vec<CloudMachineDto>,
    pub jobs: Vec<CloudJobDto>,
    #[serde(default)]
    pub schedules: Vec<CloudScheduleDto>,
    pub usage_minutes: u64,
    #[serde(default)]
    pub usage: Option<CloudUsageBreakdownDto>,
    #[serde(default)]
    pub period_start_ms: u64,
    pub caps: CloudCapsDto,
    #[serde(default)]
    pub addons: Option<CloudAddonsDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnableCloudRequest {
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    pub profile_group_id: String,
    pub region: String,
    pub size: String,
    pub cloud_pack: String,
    pub key_mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RunNowRequest<'a> {
    task_id: &'a str,
    task_name: &'a str,
    profile_group_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<&'a str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudEnrollDto {
    pub machine_id: String,
    pub token: String,
    pub control_url: String,
    pub run_command: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncTaskCatalogRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<&'a str>,
    tasks: Vec<SyncTaskCatalogEntry<'a>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncTaskCatalogEntry<'a> {
    task_id: &'a str,
    task_name: &'a str,
    profile_group_id: &'a str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncProfileCatalogRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<&'a str>,
    profiles: Vec<SyncProfileCatalogEntry<'a>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncProfileCatalogEntry<'a> {
    profile_id: &'a str,
    profile_name: &'a str,
    engine: &'a str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePasskeyDto {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub passkey: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemotePasskeyList {
    #[serde(default)]
    passkeys: Vec<RemotePasskeyDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteLoginDto {
    pub session_id: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub stream_url: String,
    #[serde(default)]
    pub websocket_url: String,
    #[serde(default)]
    pub ws_url: String,
    #[serde(default)]
    pub control_url: String,
    pub view_url: String,
    pub token: String,
    pub expires_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteLoginStatusDto {
    pub session_id: String,
    pub state: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub error_code: String,
    #[serde(default)]
    pub error_message: String,
    pub expires_at_ms: u64,
    #[serde(default)]
    pub state_status: String,
    #[serde(default)]
    pub state_error: String,
    #[serde(default)]
    pub state_saved_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_available: Option<bool>,
    #[serde(default)]
    pub stream_error_code: String,
    #[serde(default)]
    pub stream_error_message: String,
    #[serde(default)]
    pub save_progress: String,
    #[serde(default)]
    pub save_retry_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncBundleRequest<'a> {
    profile_group_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_id: Option<&'a str>,
    revision: u64,
    sha256: &'a str,
    bytes: u64,
    key_mode: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    data_key_b64: Option<&'a str>,
    source: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    base_bundle_id: &'a str,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncedBundleResponse {
    bundle_id: String,
    upload_path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadStartResponse {
    upload_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadPartResponse {
    part_number: u32,
    etag: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFileEntryDto {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub updated_ms: u64,
    #[serde(default)]
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFilesListDto {
    pub path: String,
    pub entries: Vec<CloudFileEntryDto>,
    pub usage_bytes: u64,
    pub quota_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudScheduleDefinitionDto {
    pub kind: String,
    pub timezone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_minutes: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub days_of_week: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_of_month: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month_policy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron_expr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncScheduleRequest<'a> {
    pub task_id: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub workspace_id: &'a str,
    pub task_name: &'a str,
    pub schedule_label: &'a str,
    pub profile_group_id: &'a str,
    pub recurrence: &'a str,
    pub period_ms: u64,
    pub run_at_ms: u64,
    pub end_at_ms: Option<u64>,
    pub timezone: &'a str,
    pub missed_policy: &'a str,
    pub definition: CloudScheduleDefinitionDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alert_policy: Option<serde_json::Value>,
}
impl ControlClient {
    pub fn new(base_url: &str, session_token: &str) -> Result<Self, KeresError> {
        let base_url = base_url.trim().trim_end_matches('/');
        if base_url.is_empty() {
            return Err(cloud_error(
                "CLOUD_NOT_CONFIGURED",
                "The Keres account server is not configured.",
            ));
        }
        if session_token.trim().is_empty() {
            return Err(cloud_error(
                "AUTH_SIGN_IN_REQUIRED",
                "Sign in to Keres to use cloud execution.",
            ));
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(30))
            .build();
        Ok(Self {
            base_url: base_url.to_string(),
            session_token: session_token.to_string(),
            agent,
        })
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        self.agent
            .request(method, &format!("{}{}", self.base_url, path))
            .set("authorization", &format!("Bearer {}", self.session_token))
            .set("content-type", "application/json")
    }

    /// Developer/CLI escape hatch over the same authenticated cloud API.
    /// Restricted to `/v1/cloud/` so it cannot become a generic backend
    /// proxy; every call still passes the normal session and entitlement
    /// checks on the server.
    pub fn call_cloud_api(
        &self,
        method: &str,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError> {
        let method = method.trim().to_ascii_uppercase();
        if !matches!(method.as_str(), "GET" | "POST" | "DELETE" | "PUT" | "PATCH") {
            return Err(cloud_error(
                "CLOUD_INVALID_REQUEST",
                "method must be GET, POST, PUT, PATCH, or DELETE",
            ));
        }
        if !path.starts_with("/v1/cloud/") && !path.starts_with("/v1/triggers") {
            return Err(cloud_error(
                "CLOUD_INVALID_REQUEST",
                "path must start with /v1/cloud/ or /v1/triggers",
            ));
        }
        let response = match body {
            Some(body) => self
                .request(&method, path)
                .send_json(body)
                .map_err(transport)?,
            None => self.request(&method, path).call().map_err(transport)?,
        };
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }
    /// Registers an encrypted bundle and uploads its bytes. Returns the bundle
    /// id on success. In escrow mode the data key is sent over TLS so the
    /// control plane can wrap it with the escrow secret (ADR-061).
    pub fn sync_bundle(
        &self,
        workspace_id: Option<&str>,
        profile_group_id: &str,
        revision: u64,
        sha256: &str,
        bytes: u64,
        key_mode: &str,
        data_key_b64: Option<&str>,
        base_bundle_id: &str,
        source: &str,
        bundle_bytes: &[u8],
    ) -> Result<String, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/profiles/sync")
            .send_json(SyncBundleRequest {
                profile_group_id,
                workspace_id: workspace_id.filter(|id| !id.is_empty()),
                revision,
                sha256,
                bytes,
                key_mode,
                data_key_b64,
                source,
                base_bundle_id,
            })
            .map_err(transport)?;
        let synced: SyncedBundleResponse = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        if bundle_bytes.len() > 10_000_000 {
            let start: UploadStartResponse = self
                .request(
                    "POST",
                    &format!("{}/start", synced.upload_path.trim_end_matches('/')),
                )
                .send_json(serde_json::json!({}))
                .map_err(transport)?
                .into_json()
                .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
            let mut parts = Vec::new();
            for (index, chunk) in bundle_bytes.chunks(20_000_000).enumerate() {
                let part_number = (index + 1) as u32;
                let part: UploadPartResponse = self
                    .request(
                        "PUT",
                        &format!(
                            "{}/part?uploadId={}&partNumber={}",
                            synced.upload_path.trim_end_matches('/'),
                            encode_component(&start.upload_id),
                            part_number
                        ),
                    )
                    .timeout(Duration::from_secs(300))
                    .set("content-type", "application/octet-stream")
                    .send_bytes(chunk)
                    .map_err(transport)?
                    .into_json()
                    .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
                parts.push(serde_json::json!({
                    "partNumber": part.part_number,
                    "etag": part.etag,
                }));
            }
            self.request(
                "POST",
                &format!("{}/complete", synced.upload_path.trim_end_matches('/')),
            )
            .timeout(Duration::from_secs(120))
            .send_json(serde_json::json!({
                "uploadId": start.upload_id,
                "parts": parts,
            }))
            .map_err(transport)?;
        } else {
            self.agent
                .request("POST", &format!("{}{}", self.base_url, synced.upload_path))
                .timeout(Duration::from_secs(300))
                .set("authorization", &format!("Bearer {}", self.session_token))
                .set("content-type", "application/octet-stream")
                .send_bytes(bundle_bytes)
                .map_err(transport)?;
        }
        Ok(synced.bundle_id)
    }

    pub fn create_remote_passkey(&self, label: &str) -> Result<RemotePasskeyDto, KeresError> {
        let response = self
            .request("POST", "/v1/pwa/passkeys")
            .send_json(serde_json::json!({ "label": label }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn list_remote_passkeys(&self) -> Result<Vec<RemotePasskeyDto>, KeresError> {
        let response = self
            .request("GET", "/v1/pwa/passkeys")
            .call()
            .map_err(transport)?;
        let body: RemotePasskeyList = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(body.passkeys)
    }

    pub fn revoke_remote_passkey(&self, id: &str) -> Result<(), KeresError> {
        self.request("DELETE", &format!("/v1/pwa/passkeys/{id}"))
            .call()
            .map_err(transport)?;
        Ok(())
    }
    /// Sends an ad-hoc workflow alert to the account notification center.
    /// Fetches the active workspace's PWA alert feed for the desktop bell.
    pub fn list_pwa_alerts(&self, workspace_id: &str) -> Result<serde_json::Value, KeresError> {
        let path = format!(
            "/v1/pwa/alerts?view=current&workspaceId={}",
            encode_query(workspace_id)
        );
        let response = self.request("GET", &path).call().map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }
    pub fn create_pwa_approval(
        &self,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, KeresError> {
        let response = self
            .request("POST", "/v1/pwa/approvals")
            .send_json(body)
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn get_pwa_approval(
        &self,
        workspace_id: &str,
        id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        let path = format!(
            "/v1/pwa/approvals/{}?workspaceId={}",
            encode_query(id),
            encode_query(workspace_id)
        );
        let response = self.request("GET", &path).call().map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn cancel_pwa_approval(&self, workspace_id: &str, id: &str) -> Result<(), KeresError> {
        let path = format!(
            "/v1/pwa/approvals/{}/cancel?workspaceId={}",
            encode_query(id),
            encode_query(workspace_id)
        );
        self.request("POST", &path).call().map_err(transport)?;
        Ok(())
    }

    pub fn send_alert(&self, body: serde_json::Value) -> Result<(), KeresError> {
        self.request("POST", "/v1/pwa/notifications")
            .send_json(body)
            .map_err(transport)?;
        Ok(())
    }

    /// Desktop read/dismiss actions for a PWA alert. The server accepts the
    /// desktop bearer session on these routes now, so marking an alert read in
    /// the desktop bell is visible to the phone instead of only this machine.
    pub fn acknowledge_pwa_alert(&self, workspace_id: &str, id: &str) -> Result<(), KeresError> {
        self.pwa_alert_action(workspace_id, id, "acknowledge")
    }

    pub fn resolve_pwa_alert(&self, workspace_id: &str, id: &str) -> Result<(), KeresError> {
        self.pwa_alert_action(workspace_id, id, "resolve")
    }

    fn pwa_alert_action(
        &self,
        workspace_id: &str,
        id: &str,
        action: &str,
    ) -> Result<(), KeresError> {
        let path = format!(
            "/v1/pwa/alerts/{}/{action}?workspaceId={}",
            encode_component(id),
            encode_query(workspace_id)
        );
        self.request("POST", &path)
            .send_json(serde_json::json!({}))
            .map_err(transport)?;
        Ok(())
    }

    pub fn report_schedule_event(&self, body: &serde_json::Value) -> Result<(), KeresError> {
        self.request("POST", "/v1/pwa/events")
            .send_json(body)
            .map_err(transport)?;
        Ok(())
    }
    pub fn sync_task_catalog(
        &self,
        workspace_id: Option<&str>,
        tasks: &[(String, String, String)],
    ) -> Result<u64, KeresError> {
        let entries = tasks
            .iter()
            .take(500)
            .map(
                |(task_id, task_name, profile_group_id)| SyncTaskCatalogEntry {
                    task_id,
                    task_name,
                    profile_group_id,
                },
            )
            .collect();
        let response = self
            .request("POST", "/v1/cloud/tasks/sync")
            .send_json(SyncTaskCatalogRequest {
                workspace_id: workspace_id.filter(|id| !id.is_empty()),
                tasks: entries,
            })
            .map_err(transport)?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(body
            .get("synced")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0))
    }

    pub fn sync_profile_catalog(
        &self,
        workspace_id: Option<&str>,
        profiles: &[(String, String, String)],
    ) -> Result<u64, KeresError> {
        let entries = profiles
            .iter()
            .take(500)
            .map(
                |(profile_id, profile_name, engine)| SyncProfileCatalogEntry {
                    profile_id,
                    profile_name,
                    engine,
                },
            )
            .collect();
        let response = self
            .request("POST", "/v1/cloud/profiles/catalog/sync")
            .send_json(SyncProfileCatalogRequest {
                workspace_id: workspace_id.filter(|id| !id.is_empty()),
                profiles: entries,
            })
            .map_err(transport)?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(body
            .get("synced")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0))
    }

    pub fn sync_schedule(&self, request: &SyncScheduleRequest<'_>) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/schedules/sync")
            .send_json(request)
            .map_err(transport)?;
        Ok(())
    }
    pub fn enroll_byo(
        &self,
        profile_group_id: &str,
        workspace_id: Option<&str>,
        always_on: bool,
    ) -> Result<CloudEnrollDto, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/enroll")
            .send_json(serde_json::json!({
                "profileGroupId": profile_group_id,
                "workspaceId": workspace_id.filter(|id| !id.is_empty()),
                "alwaysOn": always_on
            }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn remote_login_status(
        &self,
        session_id: &str,
        token: &str,
    ) -> Result<RemoteLoginStatusDto, KeresError> {
        let response = self
            .request(
                "POST",
                &format!("/v1/cloud/remote-login/{session_id}/heartbeat"),
            )
            .timeout(Duration::from_secs(10))
            .send_json(serde_json::json!({ "token": token }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn close_remote_login(&self, session_id: &str, skip_save: bool) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!("/v1/cloud/remote-login/{session_id}/close"),
        )
        .timeout(Duration::from_secs(20))
        .send_json(serde_json::json!({ "skipSave": skip_save }))
        .map_err(transport)?;
        Ok(())
    }

    pub fn retry_remote_login_save(
        &self,
        session_id: &str,
        token: &str,
    ) -> Result<RemoteLoginStatusDto, KeresError> {
        let response = self
            .request(
                "POST",
                &format!("/v1/cloud/remote-login/{session_id}/retry-save"),
            )
            .timeout(Duration::from_secs(20))
            .send_json(serde_json::json!({ "token": token }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }
    pub fn list_cloud_files(
        &self,
        workspace_id: &str,
        path: &str,
    ) -> Result<CloudFilesListDto, KeresError> {
        let response = self
            .request(
                "GET",
                &format!(
                    "/v1/cloud/files?path={}&workspaceId={}",
                    encode_query(path),
                    encode_query(workspace_id)
                ),
            )
            .call()
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn upload_cloud_file(
        &self,
        workspace_id: &str,
        path: &str,
        local_path: &str,
    ) -> Result<CloudFileEntryDto, KeresError> {
        let bytes = std::fs::read(local_path)
            .map_err(|error| KeresError::io("unable to read the local file", error))?;
        let response = self
            .request(
                "POST",
                &format!(
                    "/v1/cloud/files/upload?path={}&workspaceId={}",
                    encode_query(path),
                    encode_query(workspace_id)
                ),
            )
            .timeout(Duration::from_secs(300))
            .set("content-type", "application/octet-stream")
            .send_bytes(&bytes)
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    /// Latest encrypted profile bundle for a profile group, if one exists.
    pub fn latest_bundle(
        &self,
        workspace_id: &str,
        profile_group_id: &str,
    ) -> Result<LatestBundleDto, KeresError> {
        self.latest_bundle_optional(workspace_id, profile_group_id)?
            .ok_or_else(|| cloud_error("CLOUD_JOB_NOT_FOUND", "No cloud profile state exists yet."))
    }

    /// Latest bundle, treating HTTP 404 as "this profile has no cloud state"
    /// instead of a transport failure. Launch sync uses this to stay local-first.
    pub fn latest_bundle_optional(
        &self,
        workspace_id: &str,
        profile_group_id: &str,
    ) -> Result<Option<LatestBundleDto>, KeresError> {
        let response = self
            .request(
                "GET",
                &format!(
                    "/v1/cloud/profiles/{}/latest?workspaceId={}",
                    encode_query(profile_group_id),
                    encode_query(workspace_id)
                ),
            )
            .call();
        match response {
            Ok(response) => response
                .into_json()
                .map(Some)
                .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string())),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(error) => Err(transport(error)),
        }
    }

    pub fn download_bundle(&self, path: &str, destination: &Path) -> Result<(), KeresError> {
        let response = self
            .request("GET", path)
            .timeout(Duration::from_secs(300))
            .call()
            .map_err(transport)?;
        let mut reader = response.into_reader();
        let mut file = std::fs::File::create(destination)
            .map_err(|error| KeresError::io("unable to create cloud bundle", error))?;
        std::io::copy(&mut reader, &mut file)
            .map_err(|error| KeresError::io("unable to write cloud bundle", error))?;
        Ok(())
    }
    pub fn download_cloud_file(
        &self,
        workspace_id: &str,
        path: &str,
        destination: &str,
    ) -> Result<u64, KeresError> {
        if destination.trim().is_empty() {
            return Err(cloud_error(
                "CLOUD_INVALID_REQUEST",
                "A destination path is required.",
            ));
        }
        let response = self
            .request(
                "GET",
                &format!(
                    "/v1/cloud/files/download?path={}&workspaceId={}",
                    encode_query(path),
                    encode_query(workspace_id)
                ),
            )
            .timeout(Duration::from_secs(300))
            .call()
            .map_err(transport)?;
        let mut reader = response.into_reader();
        let mut file = std::fs::File::create(destination)
            .map_err(|error| KeresError::io("unable to create the destination file", error))?;
        let bytes = std::io::copy(&mut reader, &mut file)
            .map_err(|error| KeresError::io("unable to write the downloaded file", error))?;
        Ok(bytes)
    }

    pub fn delete_cloud_path(&self, workspace_id: &str, path: &str) -> Result<(), KeresError> {
        self.request(
            "DELETE",
            &format!(
                "/v1/cloud/files?path={}&workspaceId={}",
                encode_query(path),
                encode_query(workspace_id)
            ),
        )
        .call()
        .map_err(transport)?;
        Ok(())
    }

    pub fn create_cloud_folder(
        &self,
        workspace_id: &str,
        path: &str,
    ) -> Result<CloudFileEntryDto, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/files/folder")
            .send_json(serde_json::json!({ "path": path, "workspaceId": workspace_id }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn copy_cloud_path(
        &self,
        workspace_id: &str,
        from: &str,
        to: &str,
    ) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/files/copy")
            .send_json(serde_json::json!({
                "from": from,
                "to": to,
                "workspaceId": workspace_id,
            }))
            .map_err(transport)?;
        Ok(())
    }

    pub fn move_cloud_path(
        &self,
        workspace_id: &str,
        from: &str,
        to: &str,
    ) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/files/move")
            .send_json(serde_json::json!({
                "from": from,
                "to": to,
                "workspaceId": workspace_id,
            }))
            .map_err(transport)?;
        Ok(())
    }

    pub fn checkout(
        &self,
        account_id: &str,
        product_key: &str,
        quantity: u64,
    ) -> Result<String, KeresError> {
        let response = self
            .request("POST", "/v1/billing/checkout")
            .send_json(serde_json::json!({
                "accountId": account_id,
                "sku": match product_key {
                    "base" => "plan_pro",
                    "compute" | "compute_once" => "pack_10k",
                    "storage" | "storage_once" => "pack_10k",
                    _ => "plan_pro",
                },
                "quantity": quantity,
            }))
            .map_err(transport)?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        body.get("url")
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .ok_or_else(|| cloud_error("CLOUD_PROTOCOL_ERROR", "Checkout URL missing"))
    }

    pub fn set_schedule_state(
        &self,
        schedule_id: &str,
        action: &str,
    ) -> Result<CloudScheduleDto, KeresError> {
        let response = self
            .request(
                "POST",
                &format!(
                    "/v1/cloud/schedules/{}/{}",
                    encode_query(schedule_id),
                    action
                ),
            )
            .send_json(serde_json::json!({}))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn delete_schedule(&self, schedule_id: &str) -> Result<(), KeresError> {
        self.request(
            "DELETE",
            &format!("/v1/cloud/schedules/{}", encode_query(schedule_id)),
        )
        .call()
        .map_err(transport)?;
        Ok(())
    }

    /// Removes one cloud task's server-side footprint (schedules, jobs,
    /// catalog row). Used by the desktop "delete cloud copy" flow (ADR-071);
    /// the task definition itself is later deleted from the local copy.
    pub fn delete_task(&self, task_id: &str) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!("/v1/cloud/tasks/{}/delete", encode_query(task_id)),
        )
        .call()
        .map_err(transport)?;
        Ok(())
    }

    pub fn cancel_job(&self, job_id: &str) -> Result<CloudJobDto, KeresError> {
        let response = self
            .request(
                "POST",
                &format!("/v1/cloud/jobs/{}/cancel", encode_query(job_id)),
            )
            .send_json(serde_json::json!({}))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn delete_job(&self, job_id: &str) -> Result<(), KeresError> {
        self.request(
            "DELETE",
            &format!("/v1/cloud/jobs/{}", encode_query(job_id)),
        )
        .call()
        .map_err(transport)?;
        Ok(())
    }

    pub fn clear_jobs(&self) -> Result<u64, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/jobs/clear")
            .send_json(serde_json::json!({}))
            .map_err(transport)?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(body
            .get("cleared")
            .and_then(|value| value.as_u64())
            .unwrap_or(0))
    }

    pub fn status(&self, workspace_id: Option<&str>) -> Result<CloudStatusDto, KeresError> {
        let path = match workspace_id {
            Some(id) if !id.is_empty() => {
                format!("/v1/cloud/status?workspaceId={}", encode_query(id))
            }
            _ => "/v1/cloud/status".to_string(),
        };
        let response = self.request("GET", &path).call().map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn enable(&self, request: &EnableCloudRequest) -> Result<CloudMachineDto, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/enable")
            .send_json(request)
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn disable(&self, machine_id: &str, workspace_id: Option<&str>) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/disable")
            .send_json(serde_json::json!({
                "machineId": machine_id,
                "workspaceId": workspace_id.filter(|id| !id.is_empty()),
            }))
            .map_err(transport)?;
        Ok(())
    }

    pub fn remove(&self, machine_id: &str, workspace_id: Option<&str>) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/remove")
            .send_json(serde_json::json!({
                "machineId": machine_id,
                "workspaceId": workspace_id.filter(|id| !id.is_empty()),
            }))
            .map_err(transport)?;
        Ok(())
    }

    pub fn run_now(
        &self,
        task_id: &str,
        task_name: &str,
        profile_group_id: &str,
        workspace_id: Option<&str>,
    ) -> Result<CloudJobDto, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/run-now")
            .send_json(RunNowRequest {
                task_id,
                task_name,
                profile_group_id,
                workspace_id: workspace_id.filter(|id| !id.is_empty()),
            })
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn remote_login(
        &self,
        machine_id: &str,
        profile_id: &str,
        login_url: &str,
    ) -> Result<RemoteLoginDto, KeresError> {
        self.remote_login_with_viewport(machine_id, profile_id, login_url, None, None, None)
    }

    pub fn remote_login_with_viewport(
        &self,
        machine_id: &str,
        profile_id: &str,
        login_url: &str,
        viewport_width: Option<u32>,
        viewport_height: Option<u32>,
        viewport_dpr: Option<f64>,
    ) -> Result<RemoteLoginDto, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/remote-login")
            .send_json(serde_json::json!({
                "machineId": machine_id,
                "profileId": profile_id,
                "reason": "session_expired",
                "loginUrl": login_url,
                "viewportWidth": viewport_width,
                "viewportHeight": viewport_height,
                "viewportDpr": viewport_dpr,
            }))
            .map_err(transport)?;
        response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn transport(error: ureq::Error) -> KeresError {
    match error {
        ureq::Error::Status(status, response) => {
            let body: serde_json::Value = response.into_json().unwrap_or_default();
            let code = body
                .get("code")
                .and_then(|value| value.as_str())
                .unwrap_or("CLOUD_REQUEST_FAILED");
            let message = body
                .get("message")
                .and_then(|value| value.as_str())
                .unwrap_or("Cloud request was rejected.");
            // Codes are stable API values; map them into the static taxonomy
            // used by the UI without leaking a provider response body.
            let static_code = match code {
                "UPGRADE_REQUIRED" => "UPGRADE_REQUIRED",
                "CLOUD_QUOTA_EXCEEDED" => "CLOUD_QUOTA_EXCEEDED",
                "CLOUD_NOT_CONFIGURED" => "CLOUD_NOT_CONFIGURED",
                "AUTH_FORBIDDEN" => "AUTH_SIGN_IN_REQUIRED",
                _ => "CLOUD_REQUEST_FAILED",
            };
            cloud_error(static_code, message).with_context(format!("HTTP {status}"))
        }
        ureq::Error::Transport(error) => cloud_error(
            "CLOUD_CONTROL_UNAVAILABLE",
            &format!("Cloud service is unreachable: {error}"),
        ),
    }
}

fn cloud_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(code, ErrorCategory::Cloud, message.to_string())
}

#[cfg(test)]
mod tests {
    use super::{CloudStatusDto, RemoteLoginDto};

    #[test]
    fn cloud_status_preserves_workspace_settings() {
        let status: CloudStatusDto = serde_json::from_str(
            r#"{
                "enabled": true,
                "settings": {
                    "accountId": "acct-1",
                    "workspaceId": "ws-1",
                    "maxJobMinutes": 15,
                    "browserSessionMinutes": 60,
                    "defaultProfileId": "profile_1",
                    "updatedAtMs": 42
                },
                "machines": [],
                "jobs": [],
                "usageMinutes": 0,
                "caps": { "monthlyMinutes": 0, "maxJobMinutes": 30, "wakeBufferMs": 0, "bootDeadlineMs": 0 }
            }"#,
        )
        .expect("cloud status payload should deserialize");
        let settings = status
            .settings
            .as_ref()
            .expect("settings should be present");
        assert_eq!(settings.max_job_minutes, 15);
        assert_eq!(settings.browser_session_minutes, 60);
        assert_eq!(settings.default_profile_id, "profile_1");
        let serialized = serde_json::to_value(&status).expect("status should serialize");
        assert_eq!(serialized["settings"]["defaultProfileId"], "profile_1");
        assert_eq!(serialized["settings"]["browserSessionMinutes"], 60);
    }

    #[test]
    fn remote_login_dto_preserves_selkies_stream_fields() {
        let dto: RemoteLoginDto = serde_json::from_str(
            r#"{
                "sessionId": "session-1",
                "profileId": "profile-1",
                "transport": "selkies",
                "streamUrl": "https://api.keresruntime.com/v1/cloud/sessions/session-1/stream/",
                "websocketUrl": "",
                "wsUrl": "",
                "controlUrl": "",
                "viewUrl": "https://api.keresruntime.com/v1/cloud/sessions/session-1/vnc/",
                "token": "token-1",
                "expiresAtMs": 1234
            }"#,
        )
        .expect("cloud login payload should deserialize");

        assert_eq!(dto.transport, "selkies");
        assert_eq!(
            dto.stream_url,
            "https://api.keresruntime.com/v1/cloud/sessions/session-1/stream/"
        );

        let serialized = serde_json::to_value(&dto).expect("cloud login dto should serialize");
        assert_eq!(serialized["transport"], "selkies");
        assert_eq!(
            serialized["streamUrl"],
            "https://api.keresruntime.com/v1/cloud/sessions/session-1/stream/"
        );
    }

    #[test]
    fn remote_login_dto_defaults_transport_fields_for_legacy_payloads() {
        let dto: RemoteLoginDto = serde_json::from_str(
            r#"{
                "sessionId": "session-2",
                "websocketUrl": "wss://example.test/ws",
                "viewUrl": "https://example.test/vnc.html",
                "token": "token-2",
                "expiresAtMs": 5678
            }"#,
        )
        .expect("legacy cloud login payload should deserialize");

        assert!(dto.transport.is_empty());
        assert!(dto.stream_url.is_empty());
        assert_eq!(dto.websocket_url, "wss://example.test/ws");
    }
}
