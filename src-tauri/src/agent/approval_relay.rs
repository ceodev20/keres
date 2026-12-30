//! Desktop -> PWA approval relay. Local ApprovalRegistry remains authoritative;
//! the relay only publishes the screened request and feeds a remote decision
//! back through the same `approval_decide` path.

use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::json;

use crate::agent::events::{AgentEvent, AgentEventBus};
use crate::agent::service::AgentService;
use crate::auth::AuthManager;
use crate::cloud::control::ControlClient;

pub fn spawn(
    events: Arc<AgentEventBus>,
    service: Weak<AgentService>,
    auth: Arc<AuthManager>,
    workspace_id: String,
) {
    events.subscribe(Box::new(move |event: &AgentEvent| {
        let AgentEvent::ApprovalRequested { approval_id, .. } = event else {
            return;
        };
        let Some(service) = service.upgrade() else {
            return;
        };
        if !auth.is_signed_in() {
            return;
        }
        let Some(token) = auth.personal_feed_token() else {
            return;
        };
        let Some(url) = auth.backend_info().url.clone() else {
            return;
        };
        let Some(request) = service
            .approvals_list()
            .into_iter()
            .find(|r| r.id == *approval_id)
        else {
            return;
        };
        let risk = serde_json::to_value(&request.risk)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "normal".to_string());
        let body = json!({
            "workspaceId": workspace_id,
            "executionId": request.execution_id,
            "agentId": request.agent_id,
            "tool": request.tool,
            "risk": risk,
            "reason": request.reason,
            "preview": request.preview.unwrap_or_default(),
        });
        let client = match ControlClient::new(&url, &token) {
            Ok(client) => client,
            Err(_) => return,
        };
        let created = match client.create_pwa_approval(body) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("approval relay publish failed: {}", error.message);
                return;
            }
        };
        let remote_id = created
            .get("approval")
            .and_then(|v| v.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if remote_id.is_empty() {
            return;
        }
        let local_id = request.id.clone();
        let workspace = workspace_id.clone();
        let service_weak = Arc::downgrade(&service);
        let _ = std::thread::Builder::new()
            .name(format!("approval-relay-{local_id}"))
            .spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(300);
                loop {
                    if std::time::Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(900));
                    let Some(service) = service_weak.upgrade() else {
                        break;
                    };
                    let still_local = service.approvals_list().iter().any(|r| r.id == local_id);
                    if !still_local {
                        break;
                    }
                    let Ok(value) = client.get_pwa_approval(&workspace, &remote_id) else {
                        continue;
                    };
                    let Some(approval) = value.get("approval") else {
                        continue;
                    };
                    let state = approval
                        .get("state")
                        .and_then(|v| v.as_str())
                        .unwrap_or("pending");
                    match state {
                        "approved" | "denied" => {
                            let _ = service.approval_decide(&local_id, state == "approved");
                            break;
                        }
                        "cancelled" | "expired" => break,
                        _ => {}
                    }
                }
            });
    }));
}
