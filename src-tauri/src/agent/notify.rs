//! External run-report delivery (ADR-037 D7).
//!
//! After an execution finishes, its recorded summary is fanned out to the
//! user's configured report channels (Composio-connected Gmail, Slack, …).
//! The report is metadata only — agent/step counts, status, denied tools,
//! the agent's own result summary — never page content, previews, or
//! secrets (AGENTS.md §22).
//!
//! Delivery is best-effort and schema-driven: the send tool's input schema
//! decides which arguments exist, and required string params are filled by
//! name heuristics (recipient/channel ← destination, subject/body ← report).
//! A channel whose required params cannot be satisfied is skipped with a
//! warning, never sent half-formed. Delivery never fails the run.

use serde_json::{Map, Value};

use crate::config::ReportChannel;
use crate::integrations::composio::{ComposioManager, ExecuteRequest};

/// Report body cap: enough for counts + summary, never a data dump.
pub const MAX_REPORT_BODY_CHARS: usize = 2_000;
/// Subject cap for email-style send tools.
pub const MAX_REPORT_SUBJECT_CHARS: usize = 140;

/// The recorded facts about one finished execution, already secret-free.
pub struct RunReport {
    pub agent_name: String,
    pub status: String,
    pub completed_steps: usize,
    pub failed_steps: usize,
    pub denied_steps: usize,
    pub denied_tools: Vec<String>,
    pub summary: Option<String>,
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}

pub fn build_report_subject(report: &RunReport) -> String {
    truncate_chars(
        &format!(
            "Keres run report: {} — {}",
            report.agent_name, report.status
        ),
        MAX_REPORT_SUBJECT_CHARS,
    )
}

pub fn build_report_body(report: &RunReport) -> String {
    let mut body = format!(
        "{} finished with status {}. Steps: {} completed, {} failed, {} auto-denied.",
        report.agent_name,
        report.status,
        report.completed_steps,
        report.failed_steps,
        report.denied_steps
    );
    if !report.denied_tools.is_empty() {
        body.push_str(&format!(" Denied: {}.", report.denied_tools.join(", ")));
    }
    if let Some(summary) = report
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        body.push_str(&format!(" Summary: {summary}"));
    }
    truncate_chars(&body, MAX_REPORT_BODY_CHARS)
}

/// Build send-tool arguments from its JSON Schema. Returns `None` when a
/// required property cannot be satisfied (unknown shape → skip honestly).
/// Properties carrying their own `default` are left to the server.
pub fn build_send_args(
    schema: &Value,
    destination: &str,
    subject: &str,
    body: &str,
) -> Option<Value> {
    let properties = schema.get("properties")?.as_object()?;
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut args = Map::new();
    for name in required {
        let lowered = name.to_ascii_lowercase();
        let prop = properties.get(name);
        // A server-side default means "optional in practice".
        if prop.and_then(|p| p.get("default")).is_some() {
            continue;
        }
        let value = if lowered.contains("recipient")
            || lowered == "email"
            || lowered == "to"
            || lowered.contains("channel")
            || lowered == "chat"
        {
            destination
        } else if lowered.contains("subject") || lowered == "title" {
            subject
        } else if ["body", "text", "message", "content"].contains(&lowered.as_str()) {
            body
        } else {
            return None;
        };
        args.insert(name.to_string(), Value::String(value.to_string()));
    }
    Some(Value::Object(args))
}

/// Send one report through one channel. All failures are logged warnings;
/// the run already finished and delivery must not rewrite its outcome.
pub fn send_run_report(
    manager: &ComposioManager,
    channel: &ReportChannel,
    subject: &str,
    body: &str,
) {
    let schema = match manager.get_tool(&channel.tool_slug) {
        Ok(tool) => tool.input_schema,
        Err(error) => {
            log::warn!(
                "run report to '{}' skipped: cannot read send-tool schema ({error})",
                channel.destination
            );
            return;
        }
    };
    let Some(arguments) = build_send_args(&schema, &channel.destination, subject, body) else {
        log::warn!(
            "run report to '{}' skipped: send tool '{}' needs inputs Keres cannot fill",
            channel.destination,
            channel.tool_slug
        );
        return;
    };
    let request = ExecuteRequest {
        tool_slug: channel.tool_slug.clone(),
        arguments,
        connected_account_id: Some(channel.account_id.clone()),
    };
    if let Err(error) = manager.execute(&request) {
        log::warn!(
            "run report to '{}' failed ({error}); report kept in run history",
            channel.destination
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn slack_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "channel": {"type": "string"},
                "text": {"type": "string"},
            },
            "required": ["channel", "text"],
        })
    }

    fn gmail_schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "recipient_email": {"type": "string"},
                "subject": {"type": "string"},
                "body": {"type": "string"},
            },
            "required": ["recipient_email", "subject", "body"],
        })
    }

    #[test]
    fn slack_shape_fills_channel_and_text() {
        let args = build_send_args(&slack_schema(), "#general", "subj", "hello").expect("args");
        assert_eq!(args["channel"], Value::String("#general".into()));
        assert_eq!(args["text"], Value::String("hello".into()));
    }

    #[test]
    fn gmail_shape_fills_recipient_subject_body() {
        let args = build_send_args(&gmail_schema(), "a@b.c", "subj", "hello").expect("args");
        assert_eq!(args["recipient_email"], Value::String("a@b.c".into()));
        assert_eq!(args["subject"], Value::String("subj".into()));
        assert_eq!(args["body"], Value::String("hello".into()));
    }

    #[test]
    fn unknown_required_param_skips_honestly() {
        let schema = json!({
            "type": "object",
            "properties": {"mystery_handle": {"type": "string"}},
            "required": ["mystery_handle"],
        });
        assert!(build_send_args(&schema, "d", "s", "b").is_none());
    }

    #[test]
    fn server_defaulted_params_are_left_alone() {
        let schema = json!({
            "type": "object",
            "properties": {
                "text": {"type": "string"},
                "as_user": {"type": "boolean", "default": true},
            },
            "required": ["text", "as_user"],
        });
        let args = build_send_args(&schema, "d", "s", "hello").expect("args");
        assert_eq!(args["text"], Value::String("hello".into()));
        assert!(args.get("as_user").is_none());
    }

    #[test]
    fn report_body_counts_and_truncates() {
        let report = RunReport {
            agent_name: "Sales".into(),
            status: "completed".into(),
            completed_steps: 12,
            failed_steps: 0,
            denied_steps: 1,
            denied_tools: vec!["send_message".into()],
            summary: Some(" quests ".into()),
        };
        let body = build_report_body(&report);
        assert!(body.contains("12 completed"));
        assert!(body.contains("send_message"));
        assert!(body.contains("quests"));
        let long = "x".repeat(MAX_REPORT_BODY_CHARS + 50);
        let big = RunReport {
            summary: Some(long),
            ..RunReport {
                agent_name: "A".into(),
                status: "failed".into(),
                completed_steps: 0,
                failed_steps: 1,
                denied_steps: 0,
                denied_tools: vec![],
                summary: None,
            }
        };
        assert!(build_report_body(&big).chars().count() <= MAX_REPORT_BODY_CHARS);
    }
}
