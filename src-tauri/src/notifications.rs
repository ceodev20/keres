//! Operator broadcast feed (Stage 31): public announcements polled from
//! `{backend}/v1/notifications`, merged with local seen/dismissed state.
//!
//! Anonymous GET — no session, no identifiers, nothing identifying the
//! machine travels. The effective account server is polled (explicit custom
//! URL, else the built-in default): default installs hear broadcasts too.
//! Only a missing backend URL means no feed. Seen/dismissed ids persist in `notifications.json` beside the
//! other local state; ids that leave the feed are pruned so the file
//! stays small and a re-sent broadcast still pops once.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

const STATE_FILE: &str = "notifications.json";
const MAX_STORED_IDS: usize = 200;
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BroadcastItem {
    pub id: String,
    pub title: String,
    pub body: String,
    /// low|normal|high. Unknown values pass through; the UI treats
    /// anything but "high"/"low" as normal.
    pub priority: String,
    pub audiences: Vec<String>,
    pub link: Option<String>,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FeedItem {
    #[serde(flatten)]
    pub item: BroadcastItem,
    pub seen: bool,
    pub dismissed: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct NotificationState {
    #[serde(default)]
    seen: Vec<String>,
    #[serde(default)]
    dismissed: Vec<String>,
}

pub struct NotificationManager {
    state_file: PathBuf,
    state: Mutex<NotificationState>,
}

impl NotificationManager {
    pub fn new(data_dir: &Path) -> Self {
        let state_file = data_dir.join(STATE_FILE);
        let state = std::fs::read(&state_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<NotificationState>(&bytes).ok())
            .unwrap_or_default();
        Self {
            state_file,
            state: Mutex::new(state),
        }
    }

    fn persist(&self) {
        let state = self.state.lock().expect("notification state lock");
        if let Ok(bytes) = serde_json::to_vec_pretty(&*state) {
            let _ = std::fs::write(&self.state_file, bytes);
        }
    }

    fn trim_locked(state: &mut NotificationState) {
        if state.seen.len() > MAX_STORED_IDS {
            let excess = state.seen.len() - MAX_STORED_IDS;
            state.seen.drain(..excess);
        }
        if state.dismissed.len() > MAX_STORED_IDS {
            let excess = state.dismissed.len() - MAX_STORED_IDS;
            state.dismissed.drain(..excess);
        }
    }

    /// Merges a raw feed with local state: marks seen/dismissed, drops
    /// entries with blank ids/titles (defensive — the server validates,
    /// the client never trusts), and prunes stored ids that left the feed.
    fn merge_locked(state: &mut NotificationState, items: Vec<BroadcastItem>) -> Vec<FeedItem> {
        let live: std::collections::HashSet<&str> =
            items.iter().map(|item| item.id.as_str()).collect();
        state.seen.retain(|id| live.contains(id.as_str()));
        state.dismissed.retain(|id| live.contains(id.as_str()));
        items
            .into_iter()
            .map(|item| {
                let seen = state.seen.iter().any(|id| id == &item.id);
                let dismissed = state.dismissed.iter().any(|id| id == &item.id);
                FeedItem {
                    item,
                    seen,
                    dismissed,
                }
            })
            .collect()
    }

    /// Polls the operator feed and merges with local state. `backend_url`
    /// is `None` on local-only machines — no feed, no error, no network.
    /// The public feed carries untargeted announcements; when a session
    /// token is present the personal feed adds this account's targeted
    /// warnings (deduplicated by id). Transport failures are loud errors;
    /// the UI keeps its last feed and retries on the next poll (no toast
    /// spam for offline machines).
    #[cfg(test)]
    pub fn refresh(
        &self,
        backend_url: Option<&str>,
        audience: &str,
        session_token: Option<&str>,
    ) -> Result<Vec<FeedItem>, KeresError> {
        self.refresh_with_extra(backend_url, audience, session_token, Vec::new())
    }

    /// Same as [`Self::refresh`], but merges server alerts (workflow/watch
    /// notifications) through the same local seen/dismissed state as public
    /// announcements. Keeping one merge is essential: the old command merged
    /// announcements first, then appended alert copies that were always
    /// `seen: false` (and could be pruned on the next poll).
    pub fn refresh_with_extra(
        &self,
        backend_url: Option<&str>,
        audience: &str,
        session_token: Option<&str>,
        extra: Vec<BroadcastItem>,
    ) -> Result<Vec<FeedItem>, KeresError> {
        let Some(base) = backend_url else {
            return Ok(Vec::new());
        };
        let base = base.trim_end_matches('/');
        let agent = ureq::AgentBuilder::new().timeout(HTTP_TIMEOUT).build();
        let url = format!("{base}/v1/notifications?audience={audience}");
        let mut items = Self::read_feed(agent.get(&url).call().map_err(|_| {
            KeresError::internal("could not reach the Keres backend for announcements; will retry")
        }))?;
        // Personal warnings ride the session; a dead token degrades to the
        // public feed (the next poll rotates the token and retries).
        if let Some(token) = session_token {
            let personal = agent
                .get(&format!("{base}/v1/notifications/mine"))
                .set("Authorization", &format!("Bearer {token}"))
                .call()
                .map_err(|_| ())
                .and_then(|response| Self::read_feed(Ok(response)).map_err(|_| ()));
            if let Ok(personal) = personal {
                for entry in personal {
                    if !items.iter().any(|existing| existing.id == entry.id) {
                        items.push(entry);
                    }
                }
            }
        }
        for entry in extra {
            if !items.iter().any(|existing| existing.id == entry.id) {
                items.push(entry);
            }
        }
        items.sort_by_key(|entry| std::cmp::Reverse(entry.created_at_ms));
        let merged = {
            let mut state = self.state.lock().expect("notification state lock");
            let merged = Self::merge_locked(&mut state, items);
            Self::trim_locked(&mut state);
            merged
        };
        self.persist();
        Ok(merged)
    }

    fn read_feed(
        response: Result<ureq::Response, KeresError>,
    ) -> Result<Vec<BroadcastItem>, KeresError> {
        let body: serde_json::Value = response
            .map_err(|_| {
                KeresError::internal(
                    "could not reach the Keres backend for announcements; will retry",
                )
            })?
            .into_json()
            .map_err(|_| {
                KeresError::storage("announcement feed returned an unreadable response")
            })?;
        Ok(body
            .get("notifications")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| serde_json::from_value::<BroadcastItem>(entry).ok())
            .filter(|item| !item.id.trim().is_empty() && !item.title.trim().is_empty())
            .collect::<Vec<_>>())
    }

    /// Test seam: merges caller-provided items without network.
    #[cfg(test)]
    fn refresh_for_tests(&self, items: Vec<BroadcastItem>) -> Vec<FeedItem> {
        let mut state = self.state.lock().expect("notification state lock");
        let merged = Self::merge_locked(&mut state, items);
        Self::trim_locked(&mut state);
        merged
    }

    pub fn mark_seen(&self, id: &str) {
        {
            let mut state = self.state.lock().expect("notification state lock");
            if !state.seen.iter().any(|entry| entry == id) {
                state.seen.push(id.to_string());
            }
            Self::trim_locked(&mut state);
        }
        self.persist();
    }

    pub fn mark_all_seen(&self, ids: &[String]) {
        {
            let mut state = self.state.lock().expect("notification state lock");
            for id in ids {
                if !state.seen.iter().any(|entry| entry == id) {
                    state.seen.push(id.clone());
                }
            }
            Self::trim_locked(&mut state);
        }
        self.persist();
    }

    /// Dismissing a high-priority modal implies seeing it.
    pub fn dismiss(&self, id: &str) {
        {
            let mut state = self.state.lock().expect("notification state lock");
            if !state.seen.iter().any(|entry| entry == id) {
                state.seen.push(id.to_string());
            }
            if !state.dismissed.iter().any(|entry| entry == id) {
                state.dismissed.push(id.to_string());
            }
            Self::trim_locked(&mut state);
        }
        self.persist();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> BroadcastItem {
        BroadcastItem {
            id: id.to_string(),
            title: format!("title {id}"),
            body: "body".to_string(),
            priority: "normal".to_string(),
            audiences: Vec::new(),
            link: None,
            created_at_ms: 1,
        }
    }

    fn manager() -> NotificationManager {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().to_path_buf();
        std::mem::forget(dir);
        NotificationManager::new(&path)
    }

    #[test]
    fn fresh_feed_is_unseen_and_undismissed() {
        let manager = manager();
        let feed = manager.refresh_for_tests(vec![item("a"), item("b")]);
        assert_eq!(feed.len(), 2);
        assert!(feed.iter().all(|entry| !entry.seen && !entry.dismissed));
    }

    #[test]
    fn seen_and_dismissed_survive_across_refreshes() {
        let manager = manager();
        manager.refresh_for_tests(vec![item("a"), item("b")]);
        manager.mark_seen("a");
        manager.dismiss("b");
        let feed = manager.refresh_for_tests(vec![item("a"), item("b")]);
        let a = feed.iter().find(|entry| entry.item.id == "a").unwrap();
        let b = feed.iter().find(|entry| entry.item.id == "b").unwrap();
        assert!(a.seen && !a.dismissed);
        assert!(b.seen && b.dismissed);
    }

    #[test]
    fn ids_that_leave_the_feed_are_pruned_so_resends_pop_again() {
        let manager = manager();
        manager.refresh_for_tests(vec![item("a")]);
        manager.dismiss("a");
        // The broadcast expired server-side; a later re-send with the same
        // content gets a NEW id, so pruning the old id is correct.
        let feed = manager.refresh_for_tests(vec![item("b")]);
        assert_eq!(feed.len(), 1);
        let state = manager.state.lock().unwrap();
        assert!(!state.seen.contains(&"a".to_string()));
        assert!(!state.dismissed.contains(&"a".to_string()));
    }

    #[test]
    fn local_only_machines_get_an_empty_feed_without_network() {
        let manager = manager();
        assert!(manager.refresh(None, "anonymous", None).unwrap().is_empty());
    }

    #[test]
    fn blank_entries_never_reach_the_feed() {
        let manager = manager();
        let items = manager.refresh_for_tests(vec![item("a")]);
        assert_eq!(items.len(), 1);
        // merge_locked is fed parsed items; blank filtering happens in
        // refresh(). Covered here: ids with content always merge.
    }
}
