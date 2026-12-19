//! Operator broadcast feed commands (Stage 31): refresh polls the public
//! feed and merges local seen/dismissed state; the rest only touch local
//! state. Refresh failures are silent by contract — the UI keeps its last
//! feed and retries on the next poll (offline machines must never toast).

use tauri::State;

use crate::auth::BackendInfo;
use crate::errors::{KeresError, KeresErrorDto};
use crate::notifications::FeedItem;
use crate::state::AppState;

/// The account server announcements poll. An explicit custom URL wins;
/// otherwise the built-in default backend serves the public feed — the
/// default mode must still hear operator broadcasts (a silent bell for
/// every default-config install was a real bug). Blank means no backend
/// at all (unreachable build config), never a default install.
fn effective_url(backend: &BackendInfo) -> Option<&str> {
    backend
        .url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .or(Some(backend.default_url.as_str()))
        .filter(|url| !url.trim().is_empty())
}

fn audience_for(status_signed_in: bool, plan: &str) -> &'static str {
    if !status_signed_in {
        "anonymous"
    } else if (plan == "pro" || plan == "plus") {
        "pro"
    } else {
        "free"
    }
}

fn sync_pwa_alert(auth: &crate::auth::AuthManager, workspace_id: &str, id: &str, resolve: bool) {
    if !id.starts_with("al_") || !auth.is_signed_in() {
        return;
    }
    let Some(token) = auth.personal_feed_token() else {
        return;
    };
    let backend = auth.backend_info();
    let Some(url) = effective_url(&backend) else {
        return;
    };
    let Ok(client) = crate::cloud::control::ControlClient::new(url, &token) else {
        return;
    };
    let result = if resolve {
        client.resolve_pwa_alert(workspace_id, id)
    } else {
        client.acknowledge_pwa_alert(workspace_id, id)
    };
    if let Err(error) = result {
        log::warn!("notification read sync failed for {id}: {}", error.message);
    }
}

#[tauri::command]
pub async fn notif_refresh(state: State<'_, AppState>) -> Result<Vec<FeedItem>, KeresErrorDto> {
    let auth = state.auth.clone();
    let notifications = state.notifications.clone();
    let workspace_id = state.workspace().workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<FeedItem>, KeresError> {
        let status = auth.status();
        let backend = auth.backend_info();
        let token = auth.personal_feed_token();
        let url = effective_url(&backend).map(str::to_string);
        // Workflow alerts live in the same inbox as announcements on the
        // phone. Build them first, then let NotificationManager merge the
        // combined feed once. Appending after refresh made every alert look
        // unread on every poll and let the announcement merge prune its state.
        let mut extras = Vec::new();
        if status.signed_in {
            if let (Some(token), Some(url)) = (token.as_deref(), url.as_deref()) {
                if let Ok(client) = crate::cloud::control::ControlClient::new(url, token) {
                    if let Ok(feed) = client.list_pwa_alerts(&workspace_id) {
                        if let Some(alerts) = feed.get("alerts").and_then(|value| value.as_array())
                        {
                            for alert in alerts {
                                let id = alert
                                    .get("id")
                                    .and_then(|value| value.as_str())
                                    .unwrap_or_default();
                                if id.is_empty() {
                                    continue;
                                }
                                let state = alert
                                    .get("state")
                                    .and_then(|value| value.as_str())
                                    .unwrap_or("open");
                                if state != "open" {
                                    notifications.mark_seen(id);
                                }
                                if matches!(state, "resolved" | "superseded" | "expired") {
                                    notifications.dismiss(id);
                                }
                                let created_at_ms = alert
                                    .get("createdAt")
                                    .and_then(|value| value.as_str())
                                    .and_then(|value| {
                                        chrono::DateTime::parse_from_rfc3339(value).ok()
                                    })
                                    .map(|stamp| stamp.timestamp_millis().max(0) as u64)
                                    .unwrap_or_else(crate::runtime::model::now_millis);
                                let severity = alert
                                    .get("severity")
                                    .and_then(|value| value.as_str())
                                    .unwrap_or("info");
                                extras.push(crate::notifications::BroadcastItem {
                                    id: id.to_string(),
                                    title: alert
                                        .get("title")
                                        .and_then(|value| value.as_str())
                                        .unwrap_or("Keres alert")
                                        .to_string(),
                                    body: alert
                                        .get("body")
                                        .and_then(|value| value.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                    priority: if severity == "critical" || severity == "error" {
                                        "high".to_string()
                                    } else {
                                        "normal".to_string()
                                    },
                                    audiences: Vec::new(),
                                    link: alert
                                        .get("deepLink")
                                        .and_then(|value| value.as_str())
                                        .map(str::to_string),
                                    created_at_ms,
                                });
                            }
                        }
                    }
                }
            }
        }
        notifications.refresh_with_extra(
            url.as_deref(),
            audience_for(status.signed_in, &status.plan),
            token.as_deref(),
            extras,
        )
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "notification state task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(url: Option<&str>) -> BackendInfo {
        BackendInfo {
            mode: "test".to_string(),
            url: url.map(str::to_string),
            default_url: "https://api.keresruntime.com".to_string(),
            env_override: false,
        }
    }

    #[test]
    fn default_installs_poll_the_default_backend() {
        // The silent-bell regression: Local mode carries url None, but the
        // public feed must still be reachable.
        assert_eq!(
            effective_url(&info(None)),
            Some("https://api.keresruntime.com")
        );
    }

    #[test]
    fn custom_url_wins_and_blank_falls_back() {
        assert_eq!(
            effective_url(&info(Some("https://example.test"))),
            Some("https://example.test")
        );
        assert_eq!(
            effective_url(&info(Some("   "))),
            Some("https://api.keresruntime.com")
        );
    }
}

#[tauri::command]
pub async fn notif_mark_seen(state: State<'_, AppState>, id: String) -> Result<(), KeresErrorDto> {
    let notifications = state.notifications.clone();
    let auth = state.auth.clone();
    let workspace_id = state.workspace().workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = id.trim().to_string();
        notifications.mark_seen(&id);
        sync_pwa_alert(auth.as_ref(), &workspace_id, &id, false);
        Ok::<(), KeresError>(())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "notification state task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn notif_mark_all_seen(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<(), KeresErrorDto> {
    let notifications = state.notifications.clone();
    let auth = state.auth.clone();
    let workspace_id = state.workspace().workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        notifications.mark_all_seen(&ids);
        for id in &ids {
            sync_pwa_alert(auth.as_ref(), &workspace_id, id, false);
        }
        Ok::<(), KeresError>(())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "notification state task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}

#[tauri::command]
pub async fn notif_dismiss(state: State<'_, AppState>, id: String) -> Result<(), KeresErrorDto> {
    let notifications = state.notifications.clone();
    let auth = state.auth.clone();
    let workspace_id = state.workspace().workspace_id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = id.trim().to_string();
        notifications.dismiss(&id);
        sync_pwa_alert(auth.as_ref(), &workspace_id, &id, true);
        Ok::<(), KeresError>(())
    })
    .await
    .map_err(|error| {
        KeresErrorDto::from(KeresError::internal(format!(
            "notification state task panicked: {error}"
        )))
    })?
    .map_err(Into::into)
}
