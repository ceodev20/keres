//! Workflow alert steps: one deterministic alert at any point in a replay.
//!
//! Two mediums share this module: Keres (in-app + PWA) and any connected
//! Composio messaging app. Delivery never rewrites task status; callers decide
//! whether a failed alert is fatal (advanced `stopOnFailure` only).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::auth::AuthManager;
use crate::cloud::control::ControlClient;
use crate::errors::KeresError;
use crate::tasks::delivery::{DeliveryChannel, RenderContext};

pub const MAX_ALERT_TITLE_CHARS: usize = 200;
pub const MAX_ALERT_MESSAGE_CHARS: usize = 2_000;
pub const MAX_ALERT_CHANNELS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertStep {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub message: String,
    /// Keres in-app + PWA notification.
    #[serde(default = "default_true")]
    pub remote: bool,
    /// Connected-app destinations (same shape as post-task delivery).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<DeliveryChannel>,
    /// Advanced: fail the workflow when no destination accepted the alert.
    #[serde(default)]
    pub stop_on_failure: bool,
    /// Structured alert fields (additive; all optional).
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deep_link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub metadata: serde_json::Value,
}

fn default_priority() -> String {
    "normal".to_string()
}

fn default_true() -> bool {
    true
}

impl AlertStep {
    pub fn validate(&self) -> Result<(), KeresError> {
        if self.title.trim().is_empty() && self.message.trim().is_empty() {
            return Err(KeresError::invalid_argument("an alert needs a message"));
        }
        if self.title.chars().count() > MAX_ALERT_TITLE_CHARS {
            return Err(KeresError::invalid_argument("the alert title is too long"));
        }
        if self.message.chars().count() > MAX_ALERT_MESSAGE_CHARS {
            return Err(KeresError::invalid_argument(
                "the alert message is too long",
            ));
        }
        if self.channels.len() > MAX_ALERT_CHANNELS {
            return Err(KeresError::invalid_argument(format!(
                "at most {MAX_ALERT_CHANNELS} app destinations per alert"
            )));
        }
        for channel in &self.channels {
            channel.validate()?;
        }
        if self.priority.chars().count() > 32 || self.priority.chars().any(char::is_control) {
            return Err(KeresError::invalid_argument("alert priority is invalid"));
        }
        if let Some(dedupe) = self.dedupe_key.as_deref() {
            if dedupe.chars().count() > 160 || dedupe.chars().any(char::is_control) {
                return Err(KeresError::invalid_argument("alert dedupeKey is invalid"));
            }
        }
        if self.actions.len() > 8 {
            return Err(KeresError::invalid_argument(
                "at most 8 alert actions are allowed",
            ));
        }
        if !self.remote && self.channels.is_empty() {
            return Err(KeresError::invalid_argument(
                "choose Keres or at least one connected app",
            ));
        }
        Ok(())
    }
}

/// Secret-free payload handed to the Keres sink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeresAlert {
    pub title: String,
    pub body: String,
    pub task_id: Option<String>,
    pub step_seq: Option<u32>,
    pub severity: String,
    pub priority: String,
    pub dedupe_key: Option<String>,
    pub deep_link: Option<String>,
    pub saved_file_path: Option<String>,
    pub actions: Vec<serde_json::Value>,
    pub metadata: serde_json::Value,
    pub workspace_id: Option<String>,
    /// One replay/run identity. Used as the server dedupe key so two watch
    /// events with the same alert title are two inbox entries, not one row
    /// whose occurrence counter silently replaces the old content.
    pub run_id: Option<String>,
}

pub trait KeresAlertSink: Send + Sync {
    fn send(&self, alert: &KeresAlert) -> Result<(), KeresError>;
}

/// Sends a Keres alert through the account server. Desktop and cloud runner
/// both construct this; the sink itself owns no secrets.
pub struct ControlAlertSink {
    auth: Arc<AuthManager>,
}

impl ControlAlertSink {
    pub fn new(auth: Arc<AuthManager>) -> Self {
        Self { auth }
    }
}

impl KeresAlertSink for ControlAlertSink {
    fn send(&self, alert: &KeresAlert) -> Result<(), KeresError> {
        if !self.auth.is_signed_in() {
            // Cloud runner: use the machine identity instead of a user session.
            if let (Ok(control), Ok(token)) = (
                std::env::var("KERES_CONTROL_URL"),
                std::env::var("KERES_MACHINE_TOKEN"),
            ) {
                if !control.trim().is_empty() && !token.trim().is_empty() {
                    let client = crate::cloud::client::CloudClient::new(
                        crate::cloud::client::CloudClientConfig {
                            control_url: control,
                            machine_token: token,
                            machine_id: std::env::var("KERES_MACHINE_ID").unwrap_or_default(),
                        },
                    )?;
                    return client.send_notification(serde_json::json!({
                        "title": alert.title,
                        "body": alert.body,
                        "taskId": alert.task_id,
                        "stepSeq": alert.step_seq,
                        "severity": alert.severity,
                        "priority": alert.priority,
                        "dedupeKey": alert.dedupe_key,
                        "deepLink": alert.deep_link,
                        "savedFilePath": alert.saved_file_path,
                        "actions": alert.actions,
                        "metadata": alert.metadata,
                        "workspaceId": alert.workspace_id,
                        "runId": alert.run_id,
                    }));
                }
            }
            return Err(KeresError::new(
                "AUTH_SIGN_IN_REQUIRED",
                crate::errors::ErrorCategory::Cloud,
                "Sign in to Keres to receive Keres alerts.".to_string(),
            ));
        }
        let token = self.auth.personal_feed_token().ok_or_else(|| {
            KeresError::new(
                "AUTH_SIGN_IN_REQUIRED",
                crate::errors::ErrorCategory::Cloud,
                "Sign in again to receive Keres alerts.".to_string(),
            )
        })?;
        let backend = self.auth.backend_info();
        let url = backend.url.as_deref().ok_or_else(|| {
            KeresError::new(
                "CLOUD_NOT_CONFIGURED",
                crate::errors::ErrorCategory::Cloud,
                "The Keres account server is not configured.".to_string(),
            )
        })?;
        let client = ControlClient::new(url, &token)?;
        let mut body = serde_json::json!({
            "title": alert.title.chars().take(MAX_ALERT_TITLE_CHARS).collect::<String>(),
            "body": alert.body.chars().take(MAX_ALERT_MESSAGE_CHARS).collect::<String>(),
            "taskId": alert.task_id,
            "stepSeq": alert.step_seq,
            "severity": alert.severity,
            "priority": alert.priority,
            "actions": alert.actions,
            "metadata": alert.metadata,
        });
        if let Some(deep_link) = alert.deep_link.as_deref().filter(|v| !v.is_empty()) {
            body["deepLink"] = serde_json::json!(deep_link);
        }
        if let Some(saved_file) = alert.saved_file_path.as_deref().filter(|v| !v.is_empty()) {
            body["savedFilePath"] = serde_json::json!(saved_file);
        }
        if let Some(workspace_id) = alert
            .workspace_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            body["workspaceId"] = serde_json::json!(workspace_id);
        }
        if let Some(dedupe) = alert.dedupe_key.as_deref().filter(|v| !v.is_empty()) {
            body["dedupeKey"] = serde_json::json!(dedupe);
        } else if let Some(run_id) = alert.run_id.as_deref().filter(|id| !id.is_empty()) {
            body["dedupeKey"] = serde_json::json!(format!(
                "workflow-alert:{run_id}:{}",
                alert.step_seq.unwrap_or(0)
            ));
        }
        client.send_alert(body)
    }
}

pub struct AlertContext<'a> {
    pub task_id: Option<&'a str>,
    pub task_name: &'a str,
    pub step_seq: Option<u32>,
    pub workspace_id: Option<&'a str>,
    pub run_id: Option<&'a str>,
}

/// Delivers one alert step. Keres + every app channel are attempted; the
/// returned error is for the caller's warning/stop policy.
pub fn send_alert_step(
    step: &AlertStep,
    context: &AlertContext<'_>,
    composio: Option<&crate::integrations::composio::ComposioManager>,
    keres: Option<&dyn KeresAlertSink>,
) -> Result<(), KeresError> {
    send_alert_step_detailed(step, context, composio, keres).map(|_| ())
}

/// Same delivery semantics as [`send_alert_step`], but returns non-fatal
/// partial-delivery warnings so callers (replay/task history/MCP) can show
/// which destination failed instead of only writing a log line.
pub fn send_alert_step_detailed(
    step: &AlertStep,
    context: &AlertContext<'_>,
    composio: Option<&crate::integrations::composio::ComposioManager>,
    keres: Option<&dyn KeresAlertSink>,
) -> Result<Vec<String>, KeresError> {
    step.validate()?;
    let title = if step.title.trim().is_empty() {
        format!("{} checkpoint", context.task_name)
    } else {
        step.title.clone()
    };
    let body = step.message.clone();
    let mut failures = Vec::new();
    if step.remote {
        let alert = KeresAlert {
            title: title.clone(),
            body: body.clone(),
            task_id: context.task_id.map(str::to_string),
            step_seq: context.step_seq,
            severity: step.priority.clone(),
            priority: step.priority.clone(),
            dedupe_key: step.dedupe_key.clone(),
            deep_link: step.deep_link.clone(),
            saved_file_path: step.saved_file_path.clone(),
            actions: step.actions.clone(),
            metadata: step.metadata.clone(),
            workspace_id: context.workspace_id.map(str::to_string),
            run_id: context.run_id.map(str::to_string),
        };
        match keres {
            Some(sink) => {
                if let Err(error) = sink.send(&alert) {
                    failures.push(format!("Keres: {}", error.message));
                }
            }
            None => failures.push("Keres: not connected".to_string()),
        }
    }
    if !step.channels.is_empty() {
        match composio {
            Some(manager) => {
                let rendered = RenderContext {
                    task_name: context.task_name.to_string(),
                    status: "checkpoint".to_string(),
                    summary: body.clone(),
                    message: body.clone(),
                    step: context
                        .step_seq
                        .map(|step| step.to_string())
                        .unwrap_or_default(),
                };
                for channel in &step.channels {
                    let request = crate::integrations::composio::ExecuteRequest {
                        tool_slug: channel.tool_slug.clone(),
                        arguments: channel.render_arguments(&rendered),
                        connected_account_id: channel.connected_account_id.clone(),
                    };
                    if let Err(error) = request
                        .validate()
                        .and_then(|()| manager.execute(&request))
                        .and_then(|result| {
                            if result.successful {
                                Ok(())
                            } else {
                                Err(KeresError::connector_provider_error(
                                    result.error.unwrap_or_else(|| {
                                        "the app did not accept the alert".into()
                                    }),
                                ))
                            }
                        })
                    {
                        failures.push(format!("{}: {}", channel.toolkit, error.message));
                    }
                }
            }
            None => failures.push("connected apps: not available".to_string()),
        }
    }
    if failures.is_empty() {
        Ok(Vec::new())
    } else if step.stop_on_failure {
        Err(KeresError::new(
            "ALERT_DELIVERY_FAILED",
            crate::errors::ErrorCategory::Automation,
            format!("the alert could not be sent: {}", failures.join("; ")),
        ))
    } else {
        log::warn!(
            "alert step {} could not reach every destination: {}",
            context.step_seq.unwrap_or(0),
            failures.join("; ")
        );
        Ok(failures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct MemorySink {
        sent: Mutex<Vec<KeresAlert>>,
    }

    impl KeresAlertSink for MemorySink {
        fn send(&self, alert: &KeresAlert) -> Result<(), KeresError> {
            self.sent.lock().expect("sink lock").push(alert.clone());
            Ok(())
        }
    }

    fn step() -> AlertStep {
        AlertStep {
            title: "Checkpoint".into(),
            message: "Reached".into(),
            remote: true,
            channels: vec![],
            stop_on_failure: false,
            priority: "normal".to_string(),
            dedupe_key: None,
            deep_link: None,
            saved_file_path: None,
            actions: Vec::new(),
            metadata: serde_json::Value::Null,
        }
    }

    #[test]
    fn validate_requires_a_destination() {
        let mut alert = step();
        alert.remote = false;
        assert!(alert.validate().is_err());
        alert.channels.push(DeliveryChannel {
            id: "a".into(),
            toolkit: "slack".into(),
            tool_slug: "SLACK_SEND_MESSAGE".into(),
            connected_account_id: None,
            arguments: serde_json::json!({"channel":"#ops","text":"{message}"}),
        });
        alert.validate().unwrap();
    }

    #[test]
    fn keres_alert_reaches_the_sink() {
        let sink = MemorySink {
            sent: Mutex::new(Vec::new()),
        };
        let context = AlertContext {
            task_id: Some("task_1"),
            task_name: "Task",
            step_seq: Some(3),
            workspace_id: Some("ws_test"),
            run_id: Some("run_test"),
        };
        send_alert_step(&step(), &context, None, Some(&sink)).unwrap();
        let sent = sink.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].body, "Reached");
        assert_eq!(sent[0].step_seq, Some(3));
        assert_eq!(sent[0].workspace_id.as_deref(), Some("ws_test"));
        assert_eq!(sent[0].run_id.as_deref(), Some("run_test"));
    }

    #[test]
    fn failed_delivery_is_fatal_only_when_configured() {
        let context = AlertContext {
            task_id: None,
            task_name: "Task",
            step_seq: Some(1),
            workspace_id: None,
            run_id: None,
        };
        let mut alert = step();
        // No sink and no channels: non-fatal by default.
        send_alert_step(&alert, &context, None, None).unwrap();
        alert.stop_on_failure = true;
        let error = send_alert_step(&alert, &context, None, None).unwrap_err();
        assert_eq!(error.code, "ALERT_DELIVERY_FAILED");
        alert.remote = false;
        alert.channels = vec![];
        assert!(send_alert_step(&alert, &context, None, None).is_err());
    }
}
