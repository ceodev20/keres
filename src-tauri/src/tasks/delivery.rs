//! Post-task delivery through external connectors (Stage 25).
//!
//! When an attempt finishes, its result may be handed to an external service
//! (Slack message, email, CRM record) through Composio:
//!
//! ```text
//! Attempt terminal
//!     ↓  (task status already decided — delivery never rewrites it)
//! Delivery worker (detached thread, best-effort)
//!     ↓  idempotent per attempt+channel, bounded retries
//! Composio → External Service
//!     ↓
//! DeliveryRecord (Delivered / Failed / Skipped) + DeliveryFinished event
//! ```
//!
//! Decoupling rules (OUTPUT_ARCHITECTURE §53):
//! - A task is COMPLETED even when its notification FAILED. Delivery has its
//!   own records, its own retries, and its own events.
//! - Delivery failures never requeue attempts and never change task status.
//! - Skips (not connected, no usable account, bad config) are recorded
//!   honestly as `Skipped`, never faked as delivered.

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::integrations::composio::ExecuteRequest;

/// Maximum delivery channels per task. A task notifies a handful of places;
/// anything more is a workflow engine, which Keres is not (TASK_ARCHITECTURE
/// §64–66 stays data-model-only).
pub const MAX_DELIVERY_CHANNELS: usize = 4;
/// Attempts per delivery (initial try + retries).
pub const MAX_DELIVERY_ATTEMPTS: u32 = 3;
/// Backoff between delivery attempts (fixed; delivery is already async).
pub const DELIVERY_BACKOFF_MS: u64 = 10_000;
/// Static argument payload bound per channel.
pub const MAX_CHANNEL_ARGUMENTS_BYTES: usize = 8 * 1024;
pub const MAX_TOOLKIT_LEN: usize = 80;

// --- configuration (lives on the task definition) ------------------------------

/// Where a finished attempt's result goes. `None` on the definition means
/// Keres-only (result saved, no external delivery).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDelivery {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<DeliveryChannel>,
    /// Keres Remote push/in-app alerts for this task.
    #[serde(default)]
    pub remote: bool,
}

/// One external destination. `arguments` is a static JSON object supporting
/// `{task}`, `{status}`, and `{summary}` placeholders inside any string
/// value; without placeholders it passes through unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryChannel {
    pub id: String,
    /// Toolkit the channel targets (e.g. `"slack"`), used for account
    /// preflight and honest skips.
    pub toolkit: String,
    /// Composio tool slug (e.g. `"SLACK_SEND_MESSAGE"`).
    pub tool_slug: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_account_id: Option<String>,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

impl DeliveryChannel {
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.id.trim().is_empty() || self.id.len() > 80 {
            return Err(KeresError::task_invalid(
                "a delivery channel needs a stable id",
            ));
        }
        if self.toolkit.trim().is_empty() || self.toolkit.len() > MAX_TOOLKIT_LEN {
            return Err(KeresError::task_invalid(
                "a delivery channel needs a service (e.g. slack, gmail)",
            ));
        }
        if self.tool_slug.trim().is_empty()
            || self.tool_slug.len() > crate::integrations::composio::model::MAX_TOOL_SLUG_LEN
        {
            return Err(KeresError::task_invalid(
                "a delivery channel needs a valid action",
            ));
        }
        if !self.arguments.is_object() {
            return Err(KeresError::task_invalid(
                "delivery arguments must be a JSON object",
            ));
        }
        let raw = serde_json::to_string(&self.arguments)
            .map_err(|_| KeresError::task_invalid("delivery arguments are not serializable"))?;
        if raw.len() > MAX_CHANNEL_ARGUMENTS_BYTES {
            return Err(KeresError::task_invalid("delivery arguments are too large"));
        }
        Ok(())
    }

    /// Renders static arguments for one finished attempt. Placeholders
    /// `{task}`, `{status}`, `{summary}` expand inside string values;
    /// everything else passes through byte-identical.
    pub fn render_arguments(&self, context: &RenderContext) -> serde_json::Value {
        render_value(&self.arguments, context)
    }
}

/// Template values for one finished attempt.
#[derive(Debug, Clone)]
pub struct RenderContext {
    pub task_name: String,
    pub status: String,
    pub summary: String,
    /// Alert-step message. Empty for post-task delivery.
    pub message: String,
    /// Alert-step number. Empty for post-task delivery.
    pub step: String,
}

fn render_value(value: &serde_json::Value, context: &RenderContext) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => serde_json::Value::String(
            text.replace("{task}", &context.task_name)
                .replace("{status}", &context.status)
                .replace("{summary}", &context.summary)
                .replace("{message}", &context.message)
                .replace("{step}", &context.step),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .iter()
                .map(|item| render_value(item, context))
                .collect(),
        ),
        serde_json::Value::Object(map) => serde_json::Value::Object(
            map.iter()
                .map(|(key, item)| (key.clone(), render_value(item, context)))
                .collect(),
        ),
        other => other.clone(),
    }
}

// --- records ---------------------------------------------------------------------

/// Delivery outcome. `Skipped` is honest non-delivery (not connected, no
/// usable account, invalid config) — distinct from `Failed` (attempted, and
/// the attempt is retryable or exhausted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Pending,
    Delivered,
    Failed,
    Skipped,
}

impl DeliveryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            DeliveryStatus::Pending => "pending",
            DeliveryStatus::Delivered => "delivered",
            DeliveryStatus::Failed => "failed",
            DeliveryStatus::Skipped => "skipped",
        }
    }
}

/// One channel's delivery for one attempt. Immutable once terminal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryRecord {
    pub delivery_id: String,
    pub task_id: String,
    pub attempt_id: String,
    pub channel_id: String,
    pub tool_slug: String,
    pub status: DeliveryStatus,
    pub attempts: u32,
    /// `"{attempt_id}:{channel_id}"` — a retry resumes the same record,
    /// never a duplicate delivery.
    pub idempotency_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    pub created_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
}

impl DeliveryRecord {
    pub fn is_terminal(&self) -> bool {
        !matches!(self.status, DeliveryStatus::Pending)
    }
}

/// Whether a connector error code may be retried by the delivery worker.
/// Only transport/provider failures retry; auth, permission, validation,
/// and missing-resource failures become terminal (Failed) or honest
/// Skipped without a single retry.
pub fn error_retryable(code: Option<&str>) -> bool {
    matches!(
        code,
        Some(
            "CONNECTOR_RATE_LIMITED"
                | "CONNECTOR_TIMEOUT"
                | "CONNECTOR_NETWORK_ERROR"
                | "CONNECTOR_PROVIDER_ERROR"
        )
    )
}

/// Codes that mean "do not attempt": nothing to execute against.
pub fn error_skip(code: Option<&str>) -> bool {
    matches!(
        code,
        Some(
            "CONNECTOR_NOT_CONFIGURED"
                | "CONNECTOR_AUTH_REQUIRED"
                | "CONNECTOR_INVALID_REQUEST"
                | "CONNECTOR_NOT_FOUND"
        )
    )
}

// --- executor boundary -------------------------------------------------------------

/// One delivery attempt against a connector. Implemented by the Composio
/// manager; tests inject fakes. Synchronous and bounded by the client's own
/// timeouts — the worker thread owns retry/backoff.
pub trait DeliveryExecutor: Send + Sync {
    fn deliver(
        &self,
        idempotency_key: &str,
        request: &ExecuteRequest,
    ) -> Result<crate::integrations::composio::ExecuteResult, KeresError>;
}

// --- store --------------------------------------------------------------------------

/// Runs every channel for one finished attempt on the calling thread.
/// Intended for a detached worker thread: bounded retries with fixed
/// backoff, honest Skips, and one terminal record + event per channel.
/// Never touches task status — decoupling is structural, not a convention.
pub fn run_channel_deliveries(
    store: &DeliveryStore,
    events: &super::events::TaskEventBus,
    executor: Option<&dyn DeliveryExecutor>,
    task_id: &str,
    task_name: &str,
    attempt: &super::model::AttemptRecord,
    channels: &[DeliveryChannel],
) {
    let context = RenderContext {
        task_name: task_name.to_string(),
        status: attempt_status_label(attempt.status),
        summary: attempt
            .result_summary
            .clone()
            .unwrap_or_else(|| format!("the task {}", attempt_status_label(attempt.status))),
        message: String::new(),
        step: String::new(),
    };
    for channel in channels {
        let record = DeliveryRecord {
            delivery_id: crate::runtime::id::next_delivery_id(),
            task_id: task_id.to_string(),
            attempt_id: attempt.attempt_id.clone(),
            channel_id: channel.id.clone(),
            tool_slug: channel.tool_slug.clone(),
            status: DeliveryStatus::Pending,
            attempts: 0,
            idempotency_key: format!("{}:{}", attempt.attempt_id, channel.id),
            error_code: None,
            created_at_ms: crate::runtime::model::now_millis(),
            finished_at_ms: None,
        };
        if store.save(&record).is_err() {
            continue;
        }
        let finished = deliver_one(store, executor, &record, channel, &context);
        debug_assert!(
            finished.is_terminal(),
            "the delivery worker only produces terminal records"
        );
        events.publish(super::events::TaskEvent::DeliveryFinished {
            task_id: task_id.to_string(),
            attempt_id: attempt.attempt_id.clone(),
            delivery_id: finished.delivery_id.clone(),
            channel_id: finished.channel_id.clone(),
            status: finished.status.as_str().to_string(),
            error_code: finished.error_code.clone(),
        });
    }
}

fn deliver_one(
    store: &DeliveryStore,
    executor: Option<&dyn DeliveryExecutor>,
    initial: &DeliveryRecord,
    channel: &DeliveryChannel,
    context: &RenderContext,
) -> DeliveryRecord {
    let mut record = initial.clone();
    let finish = |store: &DeliveryStore,
                  record: &mut DeliveryRecord,
                  status: DeliveryStatus,
                  error_code: Option<String>| {
        record.status = status;
        record.error_code = error_code;
        record.finished_at_ms = Some(crate::runtime::model::now_millis());
        let _ = store.save(record);
        record.clone()
    };
    let Some(executor) = executor else {
        return finish(
            store,
            &mut record,
            DeliveryStatus::Skipped,
            Some("CONNECTOR_NOT_CONFIGURED".to_string()),
        );
    };
    let request = ExecuteRequest {
        tool_slug: channel.tool_slug.clone(),
        arguments: channel.render_arguments(context),
        connected_account_id: channel.connected_account_id.clone(),
    };
    if request.validate().is_err() {
        return finish(
            store,
            &mut record,
            DeliveryStatus::Skipped,
            Some("CONNECTOR_INVALID_REQUEST".to_string()),
        );
    }
    loop {
        record.attempts += 1;
        match executor.deliver(&record.idempotency_key, &request) {
            Ok(result) if result.successful => {
                return finish(store, &mut record, DeliveryStatus::Delivered, None);
            }
            Ok(result) => {
                let code = result
                    .error_code
                    .clone()
                    .unwrap_or_else(|| "CONNECTOR_PROVIDER_ERROR".to_string());
                if error_skip(Some(&code)) {
                    return finish(store, &mut record, DeliveryStatus::Skipped, Some(code));
                }
                if !error_retryable(Some(&code)) || record.attempts >= MAX_DELIVERY_ATTEMPTS {
                    return finish(store, &mut record, DeliveryStatus::Failed, Some(code));
                }
            }
            Err(error) => {
                let code = error.code.to_string();
                if error_skip(Some(&code)) {
                    return finish(store, &mut record, DeliveryStatus::Skipped, Some(code));
                }
                if !error_retryable(Some(&code)) || record.attempts >= MAX_DELIVERY_ATTEMPTS {
                    return finish(store, &mut record, DeliveryStatus::Failed, Some(code));
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(DELIVERY_BACKOFF_MS));
    }
}

fn attempt_status_label(status: super::model::AttemptStatus) -> String {
    match status {
        super::model::AttemptStatus::Running => "running".to_string(),
        super::model::AttemptStatus::Completed => "completed".to_string(),
        super::model::AttemptStatus::Failed => "failed".to_string(),
        super::model::AttemptStatus::Cancelled => "cancelled".to_string(),
        super::model::AttemptStatus::Interrupted => "interrupted".to_string(),
    }
}

/// Delivery persistence beside attempts:
///
/// ```text
/// <tasks_dir>/<task_id>/deliveries/<delivery_id>.json
/// ```
#[derive(Debug, Clone)]
pub struct DeliveryStore {
    tasks_dir: std::path::PathBuf,
}

impl DeliveryStore {
    pub fn new(tasks_dir: std::path::PathBuf) -> Self {
        Self { tasks_dir }
    }

    fn deliveries_dir(&self, task_id: &str) -> Result<std::path::PathBuf, KeresError> {
        super::store::validate_task_id(task_id)?;
        Ok(self.tasks_dir.join(task_id).join("deliveries"))
    }

    fn delivery_file(
        &self,
        task_id: &str,
        delivery_id: &str,
    ) -> Result<std::path::PathBuf, KeresError> {
        validate_delivery_id(delivery_id)?;
        Ok(self
            .deliveries_dir(task_id)?
            .join(format!("{delivery_id}.json")))
    }

    pub fn save(&self, record: &DeliveryRecord) -> Result<(), KeresError> {
        let path = self.delivery_file(&record.task_id, &record.delivery_id)?;
        let bytes = serde_json::to_vec_pretty(record)
            .map_err(|error| KeresError::storage(error.to_string()))?;
        crate::storage::atomic_write(&path, &bytes)
            .map_err(|error| error.with_context("saving delivery record"))
    }

    pub fn list(&self, task_id: &str) -> Result<Vec<DeliveryRecord>, KeresError> {
        let dir = self.deliveries_dir(task_id)?;
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry in std::fs::read_dir(&dir)
            .map_err(|error| KeresError::io("listing deliveries directory", error))?
        {
            let entry = entry
                .map_err(|error| KeresError::io("reading deliveries directory entry", error))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            match std::fs::read(&path)
                .map_err(|error| KeresError::io("reading delivery file", error))
                .and_then(|bytes| {
                    serde_json::from_slice::<DeliveryRecord>(&bytes)
                        .map_err(|error| KeresError::task_data_corrupted(error.to_string()))
                }) {
                Ok(record) => records.push(record),
                Err(error) => {
                    log::warn!("skipping unreadable delivery file: {error}");
                }
            }
        }
        records.sort_by_key(|record| record.created_at_ms);
        Ok(records)
    }
}

fn validate_delivery_id(id: &str) -> Result<(), KeresError> {
    let id = id.trim();
    if id.is_empty()
        || id.len() > 80
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(KeresError::task_invalid("the delivery id is invalid"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_render_inside_strings_only() {
        let channel = DeliveryChannel {
            id: "del_1".to_string(),
            toolkit: "slack".to_string(),
            tool_slug: "SLACK_SEND_MESSAGE".to_string(),
            connected_account_id: None,
            arguments: serde_json::json!({
                "channel": "#ops",
                "text": "{task} {status}: {summary}",
                "count": 3,
                "nested": {"note": "no placeholders here"}
            }),
        };
        let context = RenderContext {
            task_name: "Morning follow-up".to_string(),
            status: "completed".to_string(),
            summary: "12 checked, 2 sent".to_string(),
            message: String::new(),
            step: String::new(),
        };
        let rendered = channel.render_arguments(&context);
        assert_eq!(rendered["channel"], "#ops");
        assert_eq!(
            rendered["text"],
            "Morning follow-up completed: 12 checked, 2 sent"
        );
        assert_eq!(rendered["count"], 3);
    }

    #[test]
    fn channel_validation_bounds() {
        let mut channel = DeliveryChannel {
            id: "del_1".to_string(),
            toolkit: "slack".to_string(),
            tool_slug: "SLACK_SEND_MESSAGE".to_string(),
            connected_account_id: None,
            arguments: serde_json::json!({}),
        };
        assert!(channel.validate().is_ok());
        channel.tool_slug = String::new();
        assert!(channel.validate().is_err());
    }

    #[test]
    fn retry_and_skip_classes_are_disjoint() {
        for code in [
            "CONNECTOR_RATE_LIMITED",
            "CONNECTOR_TIMEOUT",
            "CONNECTOR_NETWORK_ERROR",
            "CONNECTOR_PROVIDER_ERROR",
        ] {
            assert!(error_retryable(Some(code)), "{code}");
            assert!(!error_skip(Some(code)), "{code}");
        }
        for code in [
            "CONNECTOR_NOT_CONFIGURED",
            "CONNECTOR_AUTH_REQUIRED",
            "CONNECTOR_INVALID_REQUEST",
            "CONNECTOR_NOT_FOUND",
        ] {
            assert!(error_skip(Some(code)), "{code}");
            assert!(!error_retryable(Some(code)), "{code}");
        }
        // Unknown codes: neither retry nor skip — terminal failure, honest.
        assert!(!error_retryable(Some("CONNECTOR_PERMISSION_DENIED")));
        assert!(!error_skip(Some("CONNECTOR_PERMISSION_DENIED")));
        assert!(!error_retryable(None));
    }
}
