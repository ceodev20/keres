//! Keres Cloud runner contract (Stage 31B, ADR-060).
//!
//! These types mirror `api/CLOUD_API.md`. They are intentionally small and
//! additive: the runner does not know about Fly, Supabase, or any provider
//! API. It only knows the control-plane contract.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimedJob {
    pub job_id: String,
    pub machine_id: String,
    pub task_id: String,
    #[serde(default)]
    pub workspace_id: String,
    pub occurrence_id: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub bundle_id: Option<String>,
    #[serde(default)]
    pub job_token: String,
    /// Escrow-unwrapped data key, present only for escrow bundles.
    #[serde(default)]
    pub bundle_key: Option<String>,
    #[serde(default)]
    pub download_path: Option<String>,
    #[serde(default)]
    pub profile_bundle_id: Option<String>,
    #[serde(default)]
    pub profile_bundle_key: Option<String>,
    #[serde(default)]
    pub profile_download_path: Option<String>,
    #[serde(default)]
    pub deadline_ms: u64,
    /// Earliest instant this occurrence may execute (its scheduled time).
    #[serde(default)]
    pub not_before_ms: u64,
    /// Event trigger variables bound into recorded steps as `{{trigger.*}}`.
    #[serde(default)]
    pub trigger_vars: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub trigger_event_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimResponse {
    #[serde(default)]
    pub job: Option<ClaimedJob>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobResult {
    pub status: String,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_context: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heartbeat {
    pub phase: String,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveSession {
    pub session_id: String,
    #[serde(default)]
    pub profile_id: String,
    #[serde(default)]
    pub login_url: String,
    #[serde(default)]
    pub mobile: bool,
    #[serde(default)]
    pub viewport_width: u32,
    #[serde(default)]
    pub viewport_height: u32,
    #[serde(default)]
    pub viewport_dpr: f64,
    #[serde(default)]
    pub x11_mode: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub stream_origin: String,
    #[serde(default)]
    pub bundle_id: String,
    #[serde(default)]
    pub bundle_download_path: String,
    #[serde(default)]
    pub bundle_source: String,
    #[serde(default)]
    pub bundle_key: String,
    #[serde(default)]
    pub workspace_id: String,
    #[serde(default)]
    pub image_version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveClaimResponse {
    #[serde(default)]
    pub session: Option<InteractiveSession>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveSessionStatus {
    #[serde(default)]
    pub session_id: String,
    pub state: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub state_status: String,
    #[serde(default)]
    pub state_error: String,
    #[serde(default)]
    pub error_code: String,
    #[serde(default)]
    pub error_message: String,
    #[serde(default)]
    pub save_progress: String,
    #[serde(default)]
    pub save_retry_requested_at_ms: u64,
    #[serde(default)]
    pub latest_bundle_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineStatus {
    pub machine_id: String,
    pub state: String,
    #[serde(default)]
    pub key_mode: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageResponse {
    pub minutes_used: u64,
    pub minutes_cap: u64,
}
