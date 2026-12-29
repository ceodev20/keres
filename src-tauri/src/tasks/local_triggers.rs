//! Local file and polling triggers stored per workspace. Managed by
//! TaskManager ticks; events are admitted through `queue_event` so they share
//! preflight, authority, profile locking, and trigger.* variables.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::errors::KeresError;

const MAX_BODY_VARS: usize = 4000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalTrigger {
    pub id: String,
    pub name: String,
    pub task_id: String,
    /// `file` or `poll`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default = "default_interval")]
    pub interval_ms: u64,
    #[serde(default = "default_true")]
    pub active: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

fn default_interval() -> u64 {
    30_000
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TriggerState {
    #[serde(default)]
    baseline: bool,
    #[serde(default)]
    last_size: u64,
    #[serde(default)]
    last_modified_ms: u64,
    #[serde(default)]
    last_hash: String,
    #[serde(default)]
    last_checked_ms: u64,
    #[serde(default)]
    last_fired_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalTriggerFile {
    #[serde(default)]
    triggers: Vec<LocalTrigger>,
    #[serde(default)]
    states: HashMap<String, TriggerState>,
}

pub struct LocalTriggerEvent {
    pub task_id: String,
    pub trigger_id: String,
    pub event_id: String,
    pub vars: HashMap<String, String>,
}

fn store_path(tasks_dir: &Path) -> std::path::PathBuf {
    tasks_dir.join("local_triggers.json")
}

fn load(tasks_dir: &Path) -> LocalTriggerFile {
    std::fs::read(store_path(tasks_dir))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save(tasks_dir: &Path, store: &LocalTriggerFile) -> Result<(), KeresError> {
    let bytes = serde_json::to_vec_pretty(store)
        .map_err(|_| KeresError::storage("unable to encode local triggers"))?;
    crate::storage::atomic_write(&store_path(tasks_dir), &bytes)
}

fn sha_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn list(tasks_dir: &Path) -> Value {
    let store = load(tasks_dir);
    json!({ "triggers": store.triggers, "count": store.triggers.len() })
}

pub fn create(
    tasks_dir: &Path,
    workspace_root: &Path,
    name: &str,
    task_id: &str,
    kind: &str,
    path: Option<&str>,
    url: Option<&str>,
    interval_ms: Option<u64>,
) -> Result<LocalTrigger, KeresError> {
    let kind = kind.trim().to_ascii_lowercase();
    if task_id.trim().is_empty() {
        return Err(KeresError::invalid_argument("taskId is required"));
    }
    let now = crate::runtime::model::now_millis();
    let (path, url) = match kind.as_str() {
        "file" => {
            let raw = path.unwrap_or("").trim();
            if raw.is_empty() {
                return Err(KeresError::invalid_argument(
                    "file trigger needs a workspace-relative path",
                ));
            }
            let _ = crate::agent::workspace::resolve_sandboxed(workspace_root, raw)
                .map_err(|error| KeresError::invalid_argument(error.message))?;
            (Some(raw.replace('\\', "/")), None)
        }
        "poll" => {
            let raw = url.unwrap_or("").trim().to_string();
            if !(raw.starts_with("http://") || raw.starts_with("https://")) {
                return Err(KeresError::invalid_argument(
                    "poll trigger needs an http(s) url",
                ));
            }
            (None, Some(raw))
        }
        other => {
            return Err(KeresError::invalid_argument(format!(
                "unknown local trigger kind '{other}' (expected file or poll)"
            )))
        }
    };
    let mut store = load(tasks_dir);
    let trigger = LocalTrigger {
        id: crate::runtime::id::next_human_recording_id().replace("hrec_", "ltrg_"),
        name: if name.trim().is_empty() {
            "Local trigger".to_string()
        } else {
            name.trim().chars().take(120).collect()
        },
        task_id: task_id.trim().to_string(),
        kind,
        path,
        url,
        interval_ms: interval_ms.unwrap_or(30_000).clamp(5_000, 86_400_000),
        active: true,
        created_at_ms: now,
        updated_at_ms: now,
    };
    store.triggers.push(trigger.clone());
    save(tasks_dir, &store)?;
    Ok(trigger)
}

pub fn delete(tasks_dir: &Path, id: &str) -> Result<bool, KeresError> {
    let mut store = load(tasks_dir);
    let before = store.triggers.len();
    store.triggers.retain(|trigger| trigger.id != id);
    if store.triggers.len() == before {
        return Ok(false);
    }
    store.states.remove(id);
    save(tasks_dir, &store)?;
    Ok(true)
}

pub fn set_active(
    tasks_dir: &Path,
    id: &str,
    active: bool,
) -> Result<Option<LocalTrigger>, KeresError> {
    let mut store = load(tasks_dir);
    let now = crate::runtime::model::now_millis();
    let mut found = None;
    for trigger in &mut store.triggers {
        if trigger.id == id {
            trigger.active = active;
            trigger.updated_at_ms = now;
            store.states.remove(id);
            found = Some(trigger.clone());
            break;
        }
    }
    if found.is_some() {
        save(tasks_dir, &store)?;
    }
    Ok(found)
}

fn vars_for(
    trigger: &LocalTrigger,
    event: &str,
    extra: &[(&str, String)],
) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    vars.insert("trigger.id".to_string(), trigger.id.clone());
    vars.insert("trigger.source".to_string(), trigger.kind.clone());
    vars.insert("trigger.event".to_string(), event.to_string());
    vars.insert("trigger.task_id".to_string(), trigger.task_id.clone());
    for (key, value) in extra {
        vars.insert(key.to_string(), value.clone());
    }
    vars
}

/// Polls active local triggers and returns events to enqueue. State is
/// persisted after each poll; baseline changes never fire immediately.
pub fn poll(tasks_dir: &Path, workspace_root: &Path, now: u64) -> Vec<LocalTriggerEvent> {
    let mut store = load(tasks_dir);
    if store.triggers.is_empty() {
        return Vec::new();
    }
    let mut events = Vec::new();
    for trigger in &mut store.triggers {
        if !trigger.active {
            continue;
        }
        let state = store.states.entry(trigger.id.clone()).or_default();
        if state.last_fired_ms > 0 && now.saturating_sub(state.last_fired_ms) < 2000 {
            continue;
        }
        match trigger.kind.as_str() {
            "file" => {
                let Some(raw_path) = trigger.path.as_deref() else {
                    continue;
                };
                let resolved = crate::agent::workspace::resolve_sandboxed(workspace_root, raw_path);
                let Ok(resolved) = resolved else {
                    continue;
                };
                let meta = std::fs::metadata(&resolved).ok();
                match meta {
                    Some(meta) if meta.is_file() => {
                        let size = meta.len();
                        let modified = modified_ms(&meta);
                        let changed = state.last_size != size || state.last_modified_ms != modified;
                        if !state.baseline {
                            state.baseline = true;
                            state.last_size = size;
                            state.last_modified_ms = modified;
                        } else if changed {
                            state.last_size = size;
                            state.last_modified_ms = modified;
                            state.last_fired_ms = now;
                            let mut vars = vars_for(
                                trigger,
                                "changed",
                                &[
                                    ("trigger.path", raw_path.to_string()),
                                    ("trigger.size", size.to_string()),
                                ],
                            );
                            let event_id = format!("file:{}:{}", trigger.id, now);
                            vars.insert("trigger.event_id".to_string(), event_id.clone());
                            events.push(LocalTriggerEvent {
                                task_id: trigger.task_id.clone(),
                                trigger_id: trigger.id.clone(),
                                event_id,
                                vars,
                            });
                        }
                    }
                    _ => {
                        if state.baseline && (state.last_size != 0 || state.last_modified_ms != 0) {
                            state.baseline = false;
                            state.last_size = 0;
                            state.last_modified_ms = 0;
                            state.last_fired_ms = now;
                            let mut vars = vars_for(
                                trigger,
                                "deleted",
                                &[("trigger.path", raw_path.to_string())],
                            );
                            let event_id = format!("file:{}:{}", trigger.id, now);
                            vars.insert("trigger.event_id".to_string(), event_id.clone());
                            events.push(LocalTriggerEvent {
                                task_id: trigger.task_id.clone(),
                                trigger_id: trigger.id.clone(),
                                event_id,
                                vars,
                            });
                        }
                    }
                }
            }
            "poll" => {
                let Some(url) = trigger.url.as_deref() else {
                    continue;
                };
                if now.saturating_sub(state.last_checked_ms) < trigger.interval_ms {
                    continue;
                }
                state.last_checked_ms = now;
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(10))
                    .build();
                let Ok(response) = agent.get(url).call() else {
                    continue;
                };
                let Ok(body) = response.into_string() else {
                    continue;
                };
                let hash = sha_hex(body.as_bytes());
                if !state.baseline {
                    state.baseline = true;
                    state.last_hash = hash;
                } else if state.last_hash != hash {
                    state.last_hash = hash.clone();
                    state.last_fired_ms = now;
                    let preview: String = body.chars().take(MAX_BODY_VARS).collect();
                    let vars = vars_for(
                        trigger,
                        "changed",
                        &[
                            ("trigger.url", url.to_string()),
                            ("trigger.hash", hash),
                            ("trigger.body", preview),
                        ],
                    );
                    let event_id = format!("poll:{}:{}", trigger.id, now);
                    let mut vars = vars;
                    vars.insert("trigger.event_id".to_string(), event_id.clone());
                    events.push(LocalTriggerEvent {
                        task_id: trigger.task_id.clone(),
                        trigger_id: trigger.id.clone(),
                        event_id,
                        vars,
                    });
                }
            }
            _ => {}
        }
    }
    let _ = save(tasks_dir, &store);
    events
}
