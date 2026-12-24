//! Minimal control-plane client for the cloud runner.
//!
//! Only outbound HTTPS is used (ADR-060). The runner never opens an inbound
//! management port and never talks to a provider API.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use crate::errors::{ErrorCategory, KeresError};

use super::model::{
    ClaimResponse, ClaimedJob, Heartbeat, InteractiveClaimResponse, InteractiveSession,
    InteractiveSessionStatus, JobResult, MachineStatus,
};

#[derive(Debug, Clone)]
pub struct CloudClientConfig {
    pub control_url: String,
    pub machine_token: String,
    pub machine_id: String,
}

pub struct CloudClient {
    base_url: String,
    machine_token: String,
    machine_id: String,
    agent: ureq::Agent,
}

impl CloudClient {
    pub fn new(config: CloudClientConfig) -> Result<Self, KeresError> {
        let base_url = normalize_base_url(&config.control_url)?;
        if config.machine_token.trim().is_empty() {
            return Err(cloud_error(
                "CLOUD_UNAUTHORIZED",
                "KERES_MACHINE_TOKEN is required",
            ));
        }
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(35))
            .timeout_write(Duration::from_secs(35))
            .build();
        Ok(Self {
            base_url,
            machine_token: config.machine_token,
            machine_id: config.machine_id,
            agent,
        })
    }

    fn request(&self, method: &str, path: &str) -> ureq::Request {
        let url = format!("{}{}", self.base_url, path);
        self.agent
            .request(method, &url)
            .set("authorization", &format!("Bearer {}", self.machine_token))
            .set("content-type", "application/json")
    }

    pub fn control_url(&self) -> &str {
        &self.base_url
    }

    pub fn machine_token(&self) -> &str {
        &self.machine_token
    }

    pub fn machine_id(&self) -> &str {
        &self.machine_id
    }

    /// Claims a pending interactive browser session for a self-hosted runner.
    pub fn claim_interactive(&self) -> Result<Option<InteractiveSession>, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/runner/interactive/claim")
            .timeout(Duration::from_secs(15))
            .send_json(serde_json::json!({}))
            .map_err(transport_error)?;
        let claim = response
            .into_json::<InteractiveClaimResponse>()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(claim.session)
    }

    /// Reads the current state of an interactive session for close polling.
    pub fn session_status(&self, session_id: &str) -> Result<InteractiveSessionStatus, KeresError> {
        let response = self
            .request(
                "GET",
                &format!(
                    "/v1/cloud/runner/sessions/{}/status",
                    encode_query(session_id)
                ),
            )
            .timeout(Duration::from_secs(10))
            .call()
            .map_err(transport_error)?;
        response
            .into_json::<InteractiveSessionStatus>()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    /// Managed integrations transport for this job (ADR-072). Delivery runs
    /// with the machine token plus the short-lived job token, so the backend
    /// can execute under the account that owns this job without escrowing any
    /// shared key onto the machine.
    pub fn integration_remote(
        &self,
        job: &ClaimedJob,
    ) -> crate::integrations::composio::client::RemoteConfig {
        crate::integrations::composio::client::RemoteConfig {
            base_url: self.base_url.clone(),
            token: self.machine_token.clone(),
            extra_headers: vec![
                ("x-keres-job-id".to_string(), job.job_id.clone()),
                ("x-keres-job-token".to_string(), job.job_token.clone()),
            ],
        }
    }

    pub fn ready(
        &self,
        runner_version: &str,
        image_version: &str,
    ) -> Result<MachineStatus, KeresError> {
        let public_base_url = std::env::var("KERES_PUBLIC_URL").unwrap_or_default();
        let body = serde_json::json!({
            "runnerVersion": runner_version,
            "imageVersion": image_version,
            "taskSchemaVersion": crate::tasks::model::TASK_SCHEMA_VERSION,
            "publicBaseUrl": public_base_url,
        });
        let response = self
            .request("POST", "/v1/cloud/runner/ready")
            .send_json(body)
            .map_err(transport_error)?;
        response
            .into_json::<MachineStatus>()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))
    }

    pub fn claim(&self) -> Result<Option<ClaimedJob>, KeresError> {
        let response = self
            .request("POST", "/v1/cloud/jobs/claim")
            .send_json(serde_json::json!({ "limit": 1 }))
            .map_err(transport_error)?;
        let claim = response
            .into_json::<ClaimResponse>()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(claim.job)
    }

    pub fn heartbeat(&self, job: &ClaimedJob, phase: &str, now_ms: u64) -> Result<(), KeresError> {
        self.request("POST", &format!("/v1/cloud/jobs/{}/heartbeat", job.job_id))
            .set("x-keres-job-token", &job.job_token)
            .send_json(Heartbeat {
                phase: phase.to_string(),
                at_ms: now_ms,
            })
            .map_err(transport_error)?;
        Ok(())
    }

    pub fn report(&self, job: &ClaimedJob, result: &JobResult) -> Result<(), KeresError> {
        self.request("POST", &format!("/v1/cloud/jobs/{}/result", job.job_id))
            .set("x-keres-job-token", &job.job_token)
            .send_json(result)
            .map_err(transport_error)?;
        Ok(())
    }

    pub fn sleep(&self) -> Result<(), KeresError> {
        let response = self
            .request(
                "POST",
                &format!("/v1/cloud/machines/{}/sleep", self.machine_id),
            )
            .send_json(serde_json::json!({}))
            .map_err(transport_error)?;
        // The machine id is implicit in the token; the control plane ignores
        // a placeholder path segment for this endpoint.
        let _ = response;
        Ok(())
    }

    /// Downloads an encrypted bundle to `destination`. Callers verify the
    /// SHA-256 envelope and decrypt before extracting.
    pub fn authorize_control(&self, session_id: &str, token: &str) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!(
                "/v1/cloud/runner/sessions/{}/authorize",
                encode_query(session_id)
            ),
        )
        .timeout(Duration::from_secs(10))
        .send_json(serde_json::json!({ "token": token }))
        .map_err(transport_error)?;
        Ok(())
    }

    /// Reports a workflow alert from a cloud runner. Machine-token auth;
    /// the control plane resolves the account and workspace.
    pub fn send_notification(&self, body: serde_json::Value) -> Result<(), KeresError> {
        self.request("POST", "/v1/cloud/notifications")
            .send_json(body)
            .map_err(transport_error)?;
        Ok(())
    }

    /// Latest encrypted bundle for an always-on runner (machine token).
    pub fn latest_bundle(&self) -> Result<Option<serde_json::Value>, KeresError> {
        let response = self
            .request("GET", "/v1/cloud/runner/bundle")
            .call()
            .map_err(transport_error)?;
        let body: serde_json::Value = response
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        Ok(body.get("bundle").cloned().filter(|value| !value.is_null()))
    }

    pub fn download_bundle(&self, path: &str, destination: &Path) -> Result<(), KeresError> {
        let response = self.request("GET", path).call().map_err(transport_error)?;
        let mut reader = response.into_reader();
        let mut file = std::fs::File::create(destination)
            .map_err(|error| KeresError::io("unable to create cloud bundle file", error))?;
        std::io::copy(&mut reader, &mut file)
            .map_err(|error| KeresError::io("unable to write cloud bundle", error))?;
        Ok(())
    }

    /// Registers and uploads a cloud-origin profile bundle. The machine token
    /// authenticates the same account as the desktop. The base bundle id lets
    /// the control plane reject a stale writer.
    pub fn sync_profile_bundle(
        &self,
        workspace_id: &str,
        profile_group_id: &str,
        base_bundle_id: &str,
        sha256: &str,
        bytes: u64,
        data_key_b64: &str,
        bundle_bytes: &[u8],
        session_id: &str,
    ) -> Result<String, KeresError> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Synced {
            bundle_id: String,
            upload_path: String,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Started {
            upload_id: String,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Part {
            part_number: u32,
            etag: String,
        }
        let synced: Synced = self
            .request("POST", "/v1/cloud/profiles/sync")
            .send_json(serde_json::json!({
                "workspaceId": workspace_id,
                "profileGroupId": profile_group_id,
                "baseBundleId": base_bundle_id,
                "revision": 1,
                "sha256": sha256,
                "bytes": bytes,
                "keyMode": "escrow",
                "dataKeyB64": data_key_b64,
                "source": "cloud",
                "bundleScope": "profile",
                "sessionId": session_id,
            }))
            .map_err(transport_error)?
            .into_json()
            .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
        if bundle_bytes.len() > 90_000_000 {
            let started: Started = self
                .request(
                    "POST",
                    &format!("{}/start", synced.upload_path.trim_end_matches('/')),
                )
                .send_json(serde_json::json!({}))
                .map_err(transport_error)?
                .into_json()
                .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
            let mut parts = Vec::new();
            for (index, chunk) in bundle_bytes.chunks(20_000_000).enumerate() {
                let part_number = (index + 1) as u32;
                let part: Part = self
                    .request(
                        "PUT",
                        &format!(
                            "{}/part?uploadId={}&partNumber={}",
                            synced.upload_path.trim_end_matches('/'),
                            encode_query(&started.upload_id),
                            part_number
                        ),
                    )
                    .timeout(Duration::from_secs(300))
                    .set("content-type", "application/octet-stream")
                    .send_bytes(chunk)
                    .map_err(transport_error)?
                    .into_json()
                    .map_err(|error| cloud_error("CLOUD_PROTOCOL_ERROR", &error.to_string()))?;
                parts.push(serde_json::json!({
                    "partNumber": part.part_number,
                    "etag": part.etag,
                }));
            }
            let complete_path = format!("{}/complete", synced.upload_path.trim_end_matches('/'));
            let complete_path = if session_id.is_empty() {
                complete_path
            } else {
                format!("{complete_path}?sessionId={}", encode_query(session_id))
            };
            self.request("POST", &complete_path)
                .timeout(Duration::from_secs(120))
                .send_json(serde_json::json!({
                    "uploadId": started.upload_id,
                    "parts": parts,
                }))
                .map_err(transport_error)?;
        } else {
            let upload_path = if session_id.is_empty() {
                synced.upload_path.clone()
            } else {
                format!(
                    "{}?sessionId={}",
                    synced.upload_path,
                    encode_query(session_id)
                )
            };
            self.request("POST", &upload_path)
                .timeout(Duration::from_secs(300))
                .set("content-type", "application/octet-stream")
                .send_bytes(bundle_bytes)
                .map_err(transport_error)?;
        }
        Ok(synced.bundle_id)
    }

    /// Reports interactive browser startup progress or a safe failure reason.
    pub fn mark_session_phase(
        &self,
        session_id: &str,
        phase: &str,
        error_code: &str,
        error_message: &str,
    ) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!(
                "/v1/cloud/runner/sessions/{}/phase",
                encode_query(session_id)
            ),
        )
        .timeout(Duration::from_secs(10))
        .send_json(serde_json::json!({
            "phase": phase,
            "errorCode": error_code,
            "errorMessage": error_message,
        }))
        .map_err(transport_error)?;
        Ok(())
    }

    /// Acknowledges that an interactive session exported its profile state.
    pub fn mark_session_state(
        &self,
        session_id: &str,
        bundle_id: &str,
        status: &str,
        error_message: &str,
    ) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!(
                "/v1/cloud/runner/sessions/{}/state",
                encode_query(session_id)
            ),
        )
        .timeout(Duration::from_secs(10))
        .send_json(serde_json::json!({
            "bundleId": bundle_id,
            "status": status,
            "errorMessage": error_message,
        }))
        .map_err(transport_error)?;
        Ok(())
    }

    /// Reports save progress while the session remains in `saving` state.
    pub fn mark_session_state_progress(
        &self,
        session_id: &str,
        progress: &str,
    ) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!(
                "/v1/cloud/runner/sessions/{}/state",
                encode_query(session_id)
            ),
        )
        .timeout(Duration::from_secs(10))
        .send_json(serde_json::json!({
            "bundleId": "",
            "status": "saving",
            "errorMessage": "",
            "progress": progress,
        }))
        .map_err(transport_error)?;
        Ok(())
    }

    /// Uploads a task artifact into the account's Cloud Files namespace.
    /// The machine token authorizes the same account as the desktop session.
    pub fn upload_artifact(
        &self,
        workspace_id: &str,
        path: &str,
        bytes: &[u8],
    ) -> Result<(), KeresError> {
        self.request(
            "POST",
            &format!(
                "/v1/cloud/files/upload?path={}&workspaceId={}",
                encode_query(path),
                encode_query(workspace_id)
            ),
        )
        .timeout(Duration::from_secs(300))
        .set("content-type", "application/octet-stream")
        .send_bytes(bytes)
        .map_err(transport_error)?;
        Ok(())
    }

    /// Reads a small response body (used by diagnostics/tests).
    #[allow(dead_code)]
    pub fn get_text(&self, path: &str) -> Result<String, KeresError> {
        let response = self.request("GET", path).call().map_err(transport_error)?;
        let mut text = String::new();
        response
            .into_reader()
            .read_to_string(&mut text)
            .map_err(|error| KeresError::io("unable to read response", error))?;
        Ok(text)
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

fn normalize_base_url(raw: &str) -> Result<String, KeresError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(cloud_error(
            "CLOUD_NOT_CONFIGURED",
            "KERES_CONTROL_URL is required",
        ));
    }
    let parsed = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| {
            cloud_error(
                "CLOUD_INVALID_URL",
                "KERES_CONTROL_URL must be an https:// URL",
            )
        })?;
    if parsed.is_empty() {
        return Err(cloud_error("CLOUD_INVALID_URL", "Invalid control URL"));
    }
    // Plain HTTP is allowed only for local development. Production uses TLS.
    if trimmed.starts_with("http://") {
        let host = parsed.split('/').next().unwrap_or("");
        let local = host.starts_with("localhost") || host.starts_with("127.0.0.1");
        if !local && !cfg!(test) {
            return Err(cloud_error(
                "CLOUD_INVALID_URL",
                "Plain HTTP is allowed only for localhost",
            ));
        }
    }
    Ok(trimmed.to_string())
}

fn transport_error(error: ureq::Error) -> KeresError {
    match error {
        ureq::Error::Status(status, response) => {
            let text = response.into_string().unwrap_or_default();
            let parsed: Option<serde_json::Value> = serde_json::from_str(&text).ok();
            let code = parsed
                .as_ref()
                .and_then(|value| value.get("code"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let message = parsed
                .as_ref()
                .and_then(|value| value.get("message"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("control plane returned HTTP {status}"));
            match code {
                "CLOUD_PROFILE_CONFLICT" => return cloud_error("CLOUD_PROFILE_CONFLICT", &message),
                "CLOUD_SESSION_EXPIRED" => return cloud_error("CLOUD_SESSION_EXPIRED", &message),
                "CLOUD_SESSION_CLOSED" => return cloud_error("CLOUD_SESSION_CLOSED", &message),
                "CLOUD_UNAUTHORIZED" => return cloud_error("CLOUD_UNAUTHORIZED", &message),
                "CLOUD_PROFILE_STATE_UNREADABLE" => {
                    return cloud_error("CLOUD_PROFILE_STATE_UNREADABLE", &message)
                }
                "CLOUD_RUNNER_OUTDATED" => return cloud_error("CLOUD_RUNNER_OUTDATED", &message),
                "CLOUD_BUSY" => return cloud_error("CLOUD_BUSY", &message),
                _ => {}
            }
            cloud_error(
                "CLOUD_CONTROL_UNAVAILABLE",
                &format!("control plane returned HTTP {status}: {message}"),
            )
        }
        ureq::Error::Transport(error) => cloud_error(
            "CLOUD_CONTROL_UNAVAILABLE",
            &format!("control plane unreachable: {error}"),
        ),
    }
}

pub fn cloud_error(code: &'static str, message: &str) -> KeresError {
    KeresError::new(code, ErrorCategory::Network, message.to_string())
}
