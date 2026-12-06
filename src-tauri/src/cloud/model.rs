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
    pub deadline_ms: u64,
    /// Earliest instant this occurrence may execute (its scheduled time).
    #[serde(default)]
    pub not_before_ms: u64,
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heartbeat {
    pub phase: String,
    pub at_ms: u64,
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
