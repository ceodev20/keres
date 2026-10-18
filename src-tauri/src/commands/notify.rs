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
    } else if plan == "pro" {
        "pro"
    } else {
        "free"
    }
}

#[tauri::command]
pub async fn notif_refresh(state: State<'_, AppState>) -> Result<Vec<FeedItem>, KeresErrorDto> {
    let auth = state.auth.clone();
    let notifications = state.notifications.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let status = auth.status();
        let backend = auth.backend_info();
        let token = auth.personal_feed_token();
        let url = effective_url(&backend).map(str::to_string);
        notifications.refresh(
            url.as_deref(),
            audience_for(status.signed_in, &status.plan),
            token.as_deref(),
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
    tauri::async_runtime::spawn_blocking(move || {
        notifications.mark_seen(id.trim());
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
    tauri::async_runtime::spawn_blocking(move || {
        notifications.mark_all_seen(&ids);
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
    tauri::async_runtime::spawn_blocking(move || {
        notifications.dismiss(id.trim());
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
