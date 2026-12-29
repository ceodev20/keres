//! Live watch orchestration: browser target, supervisor, event drain, and task queueing.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::automation::manager::AutomationManager;
use crate::automation::model::{
    ActionStatus, AutomationOperation, AutomationRequest, NavigationWaitUntil,
};
use crate::errors::{ErrorCategory, KeresError};
use crate::profile::manager::ProfileManager;
use crate::session::manager::SessionManager;
use crate::session::model::{SessionOwner, SessionPermissions, SessionState};
use crate::tasks::manager::TaskManager;
use crate::tasks::model::{TaskDefinition, TaskStatus};
use crate::watch::events::{WatchEventBus, WatchEventPayload};
use crate::watch::model::{
    watcher_id_for, PageOutline, PickedTarget, WatchEvent, WatchEventKind, WatchEventResult,
    WatchEventSummary, WatchFilter, WatchOpenMode, WatchPhase, WatchPreview, WatchState,
    WatchStatus, WatchTrigger, MAX_EVENT_AGE_MS,
};
use crate::watch::store::WatchStore;
use crate::watch::supervisor;

const POLL_MS: u64 = 500;
const MAX_PENDING_EVENTS: usize = 20;
const MAX_SEEN_EVENTS: usize = 500;
const PICK_TIMEOUT_MS: u64 = 60_000;
const REFRESH_SETTLE_MS: u64 = 1_000;
const REFRESH_TIMEOUT_MS: u64 = 20_000;
const REFRESH_RETRY_MS: u64 = 5_000;

#[derive(Clone)]
struct TargetHandle {
    profile_id: String,
    session_id: String,
    page_id: String,
    owns_session: bool,
    owns_page: bool,
    owns_runtime: bool,
}

#[derive(Debug, Clone, Default)]
struct SnapshotItem {
    key: String,
    text: String,
    href: String,
    fields: HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct SnapshotRule {
    items: Vec<SnapshotItem>,
    /// Values read from the page (not from each item) at snapshot time. Static
    /// refresh-and-diff events must carry these too; otherwise an alert that
    /// references `{{captured_page_value}}` fails only after a reload.
    page_fields: HashMap<String, String>,
    text: String,
    visible: bool,
    found: bool,
}

struct WatchRuntime {
    handle: TargetHandle,
    watches: Vec<WatchTrigger>,
    state: WatchState,
    pending: VecDeque<WatchEvent>,
    seen: HashMap<String, u64>,
    history: VecDeque<WatchEventSummary>,
    last_emit: HashMap<String, u64>,
    last_change_ms: u64,
    last_reload_ms: u64,
    reload_started_ms: u64,
    reload_installed: bool,
    reload_retry_at: u64,
    last_install_check: u64,
    paused_by_run: bool,
    last_pending_emitted: usize,
    snapshot: HashMap<String, SnapshotRule>,
    snapshot_ready: bool,
}

impl WatchRuntime {
    fn primary(&self) -> &WatchTrigger {
        &self.watches[0]
    }

    fn watch_for(&self, watcher_id: &str) -> &WatchTrigger {
        self.watches
            .iter()
            .find(|watch| {
                crate::watch::model::watcher_id_for(&self.state.task_id, watch) == watcher_id
            })
            .unwrap_or_else(|| self.primary())
    }
}

pub struct WatchManager {
    store: WatchStore,
    sessions: Arc<SessionManager>,
    automation: Arc<AutomationManager>,
    tasks: Arc<TaskManager>,
    profiles: Arc<ProfileManager>,
    events: Arc<WatchEventBus>,
    runtimes: Mutex<HashMap<String, Arc<Mutex<WatchRuntime>>>>,
    prepared: Mutex<HashMap<String, TargetHandle>>,
    previews: Mutex<HashMap<String, TargetHandle>>,
    shutdown: AtomicBool,
    cloud_mode: AtomicBool,
    started: AtomicBool,
}

impl WatchManager {
    pub fn new(
        tasks_dir: std::path::PathBuf,
        sessions: Arc<SessionManager>,
        automation: Arc<AutomationManager>,
        tasks: Arc<TaskManager>,
        profiles: Arc<ProfileManager>,
        events: Arc<WatchEventBus>,
    ) -> Arc<Self> {
        Arc::new(Self {
            store: WatchStore::new(tasks_dir),
            sessions,
            automation,
            tasks,
            profiles,
            events,
            runtimes: Mutex::new(HashMap::new()),
            prepared: Mutex::new(HashMap::new()),
            previews: Mutex::new(HashMap::new()),
            shutdown: AtomicBool::new(false),
            cloud_mode: AtomicBool::new(false),
            started: AtomicBool::new(false),
        })
    }

    /// Marks this manager as the Cloud owner. Desktop keeps the default so a
    /// Cloud-owned task cannot be re-armed locally after a restart.
    pub fn set_cloud_mode(&self, enabled: bool) {
        self.cloud_mode.store(enabled, Ordering::Relaxed);
    }

    pub fn start(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::Relaxed) {
            return;
        }
        let manager = Arc::clone(self);
        std::thread::Builder::new()
            .name("keres-watch-poller".to_string())
            .spawn(move || {
                while !manager.shutdown.load(Ordering::Relaxed) {
                    manager.poll_once();
                    std::thread::sleep(Duration::from_millis(POLL_MS));
                }
            })
            .ok();
        let recovery = Arc::clone(self);
        std::thread::Builder::new()
            .name("keres-watch-recovery".to_string())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1_500));
                recovery.recover();
            })
            .ok();
    }

    pub fn shutdown_all(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let entries: Vec<Arc<Mutex<WatchRuntime>>> = {
            let mut map = self.runtimes.lock().expect("watch runtimes lock");
            map.drain().map(|(_, runtime)| runtime).collect()
        };
        for entry in entries {
            let mut runtime = entry.lock().expect("watch runtime lock");
            self.stop_runtime(&mut runtime, true);
        }
        let prepared: Vec<TargetHandle> = {
            let mut map = self.prepared.lock().expect("watch prepared lock");
            map.drain().map(|(_, handle)| handle).collect()
        };
        for handle in prepared {
            self.close_handle(&handle);
        }
        let previews: Vec<TargetHandle> = {
            let mut map = self.previews.lock().expect("watch previews lock");
            map.drain().map(|(_, handle)| handle).collect()
        };
        for handle in previews {
            self.close_handle(&handle);
        }
    }

    fn preview_key(profile_id: &str, page_url: &str) -> String {
        format!(
            "{profile_id}|{}",
            page_url.split('#').next().unwrap_or(page_url)
        )
    }

    pub fn recover(&self) {
        for state in self.store.list() {
            if !state.armed {
                continue;
            }
            let Ok(task) = self.tasks.get(&state.task_id) else {
                continue;
            };
            if task.watches.is_empty() {
                let _ = self.store.delete(&state.task_id);
                continue;
            }
            if self.arm(&state.task_id).is_ok() {
                continue;
            }
            let mut next = state.clone();
            next.phase = WatchPhase::NeedsAttention;
            next.armed = true;
            next.last_error = "Keres restarted, but the watched page could not reconnect yet; call watch_arm to retry.".to_string();
            next.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&next);
        }
    }

    pub fn arm(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let task = self.tasks.get(task_id)?;
        let watches = task.watches.clone();
        let watch = watches
            .first()
            .cloned()
            .ok_or_else(|| KeresError::task_invalid("this task has no live watch configured"))?;
        for watch in &watches {
            watch.validate()?;
        }
        if task.execution_target == crate::tasks::model::ExecutionTarget::Cloud
            && !self.cloud_mode.load(Ordering::Relaxed)
        {
            return Err(KeresError::task_invalid(
                "this watch is owned by the Always-On Cloud runner",
            ));
        }
        if task.workflow_id.is_none() && task.recording_id.is_none() {
            return Err(KeresError::task_invalid(
                "a live watch needs a recorded workflow to run",
            ));
        }
        match task.status {
            TaskStatus::Draft => {
                self.tasks.activate(task_id)?;
            }
            TaskStatus::Disabled | TaskStatus::Expired => {
                return Err(KeresError::task_state_invalid(
                    task.status.as_str(),
                    TaskStatus::Ready.as_str(),
                ));
            }
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => {
                self.tasks.rearm(task_id)?;
            }
            _ => {}
        }
        let retry_runtime = {
            let mut map = self.runtimes.lock().expect("watch runtimes lock");
            match map.get(task_id) {
                Some(existing) => {
                    let phase = existing.lock().expect("watch runtime lock").state.phase;
                    if phase != WatchPhase::NeedsAttention {
                        return self.status(task_id);
                    }
                    map.remove(task_id)
                }
                None => None,
            }
        };
        if let Some(existing) = retry_runtime {
            if let Ok(mut runtime) = existing.lock() {
                self.close_handle(&runtime.handle);
                runtime.state.session_id.clear();
                runtime.state.page_id.clear();
                runtime.state.last_error.clear();
            }
        }
        let preview = self
            .previews
            .lock()
            .expect("watch previews lock")
            .remove(&Self::preview_key(&watch.profile_id, &watch.page_url));
        let handle = match preview {
            Some(handle) => handle,
            None => match self
                .prepared
                .lock()
                .expect("watch prepared lock")
                .remove(task_id)
            {
                Some(handle) => handle,
                None => self.ensure_target(&watch, true, false)?,
            },
        };
        match self.install(task_id, &handle, &watches) {
            Ok(()) => {}
            Err(error) => {
                self.close_handle(&handle);
                return Err(error);
            }
        }
        let snapshot = self.snapshot_rules(&handle).unwrap_or_default();
        let snapshot_ready = snapshot
            .get(&watcher_id_for(task_id, &watch))
            .map(|rule| rule.visible || !rule.items.is_empty())
            .unwrap_or(false);
        let item_count = snapshot
            .get(&watcher_id_for(task_id, &watch))
            .map(|rule| rule.items.len() as u64)
            .unwrap_or(0);
        let now = crate::runtime::model::now_millis();
        let mut state = WatchState::new(task_id, &watch);
        state.phase = if snapshot_ready {
            WatchPhase::Armed
        } else {
            WatchPhase::Arming
        };
        state.armed = true;
        state.session_id = handle.session_id.clone();
        state.page_id = handle.page_id.clone();
        state.item_count = item_count;
        state.last_check_at_ms = now;
        state.updated_at_ms = now;
        self.store.save(&state)?;
        let watcher_id = state.watcher_id.clone();
        let runtime = WatchRuntime {
            handle,
            watches,
            state: state.clone(),
            pending: VecDeque::new(),
            seen: HashMap::new(),
            history: VecDeque::new(),
            last_emit: HashMap::new(),
            last_change_ms: now,
            last_reload_ms: now,
            reload_started_ms: if snapshot_ready { 0 } else { now },
            reload_installed: true,
            reload_retry_at: 0,
            last_install_check: now,
            paused_by_run: false,
            last_pending_emitted: 0,
            snapshot_ready,
            snapshot,
        };
        self.runtimes
            .lock()
            .expect("watch runtimes lock")
            .insert(task_id.to_string(), Arc::new(Mutex::new(runtime)));
        self.events.publish(WatchEventPayload::Armed {
            task_id: task_id.to_string(),
            watcher_id,
            phase: "armed".to_string(),
        });
        self.status(task_id)
    }

    pub fn disarm(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let runtime = self
            .runtimes
            .lock()
            .expect("watch runtimes lock")
            .remove(task_id);
        if let Some(runtime) = runtime {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            self.stop_runtime(&mut runtime, false);
        }
        if let Some(handle) = self
            .prepared
            .lock()
            .expect("watch prepared lock")
            .remove(task_id)
        {
            self.close_handle(&handle);
        }
        let mut state = self.store.load(task_id).unwrap_or_else(|| WatchState {
            task_id: task_id.to_string(),
            watcher_id: format!("watch_{task_id}"),
            phase: WatchPhase::Stopped,
            armed: false,
            paused: false,
            profile_id: String::new(),
            session_id: String::new(),
            page_id: String::new(),
            last_event_at_ms: 0,
            last_error: String::new(),
            event_count: 0,
            item_count: 0,
            last_diff_count: 0,
            last_check_at_ms: 0,
            last_reload_at_ms: 0,
            updated_at_ms: crate::runtime::model::now_millis(),
        });
        state.phase = WatchPhase::Stopped;
        state.armed = false;
        state.paused = false;
        state.session_id.clear();
        state.page_id.clear();
        state.updated_at_ms = crate::runtime::model::now_millis();
        let _ = self.store.save(&state);
        self.events.publish(WatchEventPayload::Disarmed {
            task_id: task_id.to_string(),
            watcher_id: state.watcher_id.clone(),
        });
        self.status(task_id)
    }

    pub fn pause(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        if let Some(runtime) = self.runtime(task_id) {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            self.evaluate_watch(
                &runtime.handle,
                runtime.primary(),
                supervisor::pause_script(),
            )
            .ok();
            runtime.state.paused = true;
            runtime.state.phase = WatchPhase::Paused;
            runtime.state.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&runtime.state);
            self.events.publish(WatchEventPayload::Paused {
                task_id: task_id.to_string(),
                watcher_id: runtime.state.watcher_id.clone(),
            });
        }
        self.status(task_id)
    }

    pub fn resume(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        if let Some(runtime) = self.runtime(task_id) {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            self.evaluate_watch(
                &runtime.handle,
                runtime.primary(),
                supervisor::resume_script(),
            )
            .ok();
            runtime.state.paused = false;
            runtime.state.phase = WatchPhase::Armed;
            runtime.state.last_error.clear();
            runtime.state.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&runtime.state);
            self.events.publish(WatchEventPayload::Resumed {
                task_id: task_id.to_string(),
                watcher_id: runtime.state.watcher_id.clone(),
            });
        }
        self.status(task_id)
    }

    pub fn status(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let task = self.tasks.get(task_id)?;
        let watch = task.watches.first().cloned();
        let stored = self.store.load(task_id);
        let runtime = self.runtime(task_id);
        let mut state = match (runtime.as_ref(), stored) {
            (Some(runtime), _) => runtime.lock().expect("watch runtime lock").state.clone(),
            (None, Some(state)) => state,
            (None, None) => WatchState::new(
                task_id,
                watch.as_ref().ok_or_else(|| {
                    KeresError::task_invalid("this task has no live watch configured")
                })?,
            ),
        };
        let pending = runtime
            .as_ref()
            .map(|runtime| runtime.lock().expect("watch runtime lock").pending.len())
            .unwrap_or(0);
        if runtime.is_none() && state.armed {
            state.phase = WatchPhase::NeedsAttention;
        }
        if task.watches.is_empty() {
            state.phase = WatchPhase::Stopped;
            state.armed = false;
        }
        let event = watch
            .as_ref()
            .map(|watch| watch.event)
            .unwrap_or(WatchEventKind::TextChanged);
        Ok(WatchStatus {
            task_id: task_id.to_string(),
            watcher_id: state.watcher_id,
            task_name: task.name,
            profile_id: state.profile_id,
            page_url: watch
                .as_ref()
                .map(|watch| watch.page_url.clone())
                .unwrap_or_default(),
            selector: watch
                .as_ref()
                .map(|watch| watch.target.selector.clone())
                .unwrap_or_default(),
            event,
            phase: state.phase,
            armed: state.armed,
            paused: state.paused,
            session_id: state.session_id,
            page_id: state.page_id,
            last_event_at_ms: state.last_event_at_ms,
            last_error: state.last_error,
            event_count: state.event_count,
            item_count: state.item_count,
            last_diff_count: state.last_diff_count,
            last_check_at_ms: state.last_check_at_ms,
            last_reload_at_ms: state.last_reload_at_ms,
            pending,
            updated_at_ms: state.updated_at_ms,
        })
    }

    pub fn list(&self) -> Vec<WatchStatus> {
        self.tasks
            .list()
            .unwrap_or_default()
            .into_iter()
            .filter(|task| !task.watches.is_empty())
            .filter_map(|task| self.status(&task.id).ok())
            .collect()
    }

    /// Delivers the synthetic test event through the real task queue on the
    /// armed watch page. Detection-only tests use [`test`]; this mode proves
    /// queue -> attempt -> workflow -> alert/restore end to end.
    pub fn test_deliver(&self, task_id: &str) -> Result<WatchEventResult, KeresError> {
        let task = self.tasks.get(task_id)?;
        let watch =
            task.watches.first().cloned().ok_or_else(|| {
                KeresError::task_invalid("this task has no live watch configured")
            })?;
        let runtime = self
            .runtime(task_id)
            .ok_or_else(|| KeresError::task_state_invalid("not armed", "armed"))?;
        let now = crate::runtime::model::now_millis();
        let event = WatchEvent {
            watcher_id: watcher_id_for(task_id, &watch),
            event: watch.event,
            key: format!("test_{now}"),
            text: "Keres watch test".to_string(),
            match_group: "test".to_string(),
            href: String::new(),
            url: watch.page_url.clone(),
            title: task.name.clone(),
            ts_ms: now,
            fields: HashMap::new(),
            page_fields: HashMap::new(),
        }
        .sanitized();
        let (session_id, page_id, was_paused) = {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            if runtime.state.phase == WatchPhase::NeedsAttention
                || runtime.state.session_id.is_empty()
                || runtime.state.page_id.is_empty()
            {
                return Err(KeresError::task_state_invalid("needs attention", "armed"));
            }
            let was_paused = runtime.paused_by_run;
            if !was_paused {
                self.evaluate_watch(
                    &runtime.handle,
                    runtime.primary(),
                    supervisor::pause_script(),
                )
                .ok();
                runtime.paused_by_run = true;
            }
            (
                runtime.handle.session_id.clone(),
                runtime.handle.page_id.clone(),
                was_paused,
            )
        };
        let target = crate::tasks::model::ReplayTarget {
            session_id: session_id.clone(),
            page_id: page_id.clone(),
            skip_first_step: false,
            close_after: false,
        };
        match self.tasks.queue_watch(task_id, event.clone(), target) {
            Ok(_) => {
                if let Some(runtime) = self.runtime(task_id) {
                    let mut runtime = runtime.lock().expect("watch runtime lock");
                    runtime.state.phase = WatchPhase::Running;
                    runtime.state.updated_at_ms = crate::runtime::model::now_millis();
                    runtime.history.push_front(WatchEventSummary {
                        at_ms: now,
                        event: event.event,
                        key: event.key.clone(),
                        summary: format!("test: {}", event.summary()),
                        url: event.url.clone(),
                        attempt_id: None,
                    });
                    if runtime.history.len() > 50 {
                        runtime.history.pop_back();
                    }
                    let _ = self.store.save(&runtime.state);
                }
                Ok(WatchEventResult {
                    event,
                    queued: true,
                })
            }
            Err(error) => {
                if !was_paused {
                    if let Some(runtime) = self.runtime(task_id) {
                        let mut runtime = runtime.lock().expect("watch runtime lock");
                        runtime.paused_by_run = false;
                        self.evaluate_watch(
                            &runtime.handle,
                            runtime.primary(),
                            supervisor::resume_script(),
                        )
                        .ok();
                    }
                }
                Err(error)
            }
        }
    }

    pub fn history(&self, task_id: &str, limit: usize) -> Vec<WatchEventSummary> {
        self.runtime(task_id)
            .and_then(|runtime| {
                runtime
                    .lock()
                    .ok()
                    .map(|runtime| runtime.history.iter().rev().take(limit).cloned().collect())
            })
            .unwrap_or_default()
    }

    pub fn test(&self, task_id: &str) -> Result<WatchEventResult, KeresError> {
        let task = self.tasks.get(task_id)?;
        let watch =
            task.watches.first().cloned().ok_or_else(|| {
                KeresError::task_invalid("this task has no live watch configured")
            })?;
        let now = crate::runtime::model::now_millis();
        let event = WatchEvent {
            watcher_id: watcher_id_for(task_id, &watch),
            event: watch.event,
            key: format!("test_{now}"),
            text: "Keres watch test".to_string(),
            match_group: "test".to_string(),
            href: String::new(),
            url: watch.page_url.clone(),
            title: task.name.clone(),
            ts_ms: now,
            fields: HashMap::new(),
            page_fields: HashMap::new(),
        }
        .sanitized();
        Ok(WatchEventResult {
            event,
            queued: false,
        })
    }

    fn preview_watch(profile_id: &str, page_url: &str) -> WatchTrigger {
        WatchTrigger {
            watcher_id: "preview".to_string(),
            profile_id: profile_id.to_string(),
            page_url: page_url.to_string(),
            target: crate::watch::model::WatchTarget {
                selector: "body".to_string(),
                locator: None,
                frame_selector: None,
            },
            event: WatchEventKind::ChildAdded,
            filter: None,
            cooldown_ms: 1_500,
            alert_include_text: true,
            health: crate::watch::model::WatchHealth::default(),
            attribute: "class".to_string(),
            item_key_attribute: "href".to_string(),
            open_mode: WatchOpenMode::SameTab,
            item_selector: None,
            list_edge: crate::watch::model::WatchListEdge::Any,
            ignore_scroll_ms: 0,
            fields: Vec::new(),
        }
    }

    /// Opens (or reuses) a browser page and keeps it alive for area selection.
    /// The returned handle is reused by outline/pick and by `arm`, so the tab
    /// never closes while the user is still setting up the watch.
    fn preview_target(&self, profile_id: &str, page_url: &str) -> Result<TargetHandle, KeresError> {
        let key = Self::preview_key(profile_id, page_url);
        if let Some(handle) = self
            .previews
            .lock()
            .expect("watch previews lock")
            .get(&key)
            .cloned()
        {
            let pages = self
                .sessions
                .list_pages(&handle.session_id)
                .unwrap_or_default();
            if pages.iter().any(|page| page.page_id == handle.page_id) {
                return Ok(handle);
            }
        }
        let watch = Self::preview_watch(profile_id, page_url);
        let handle = self.ensure_target(&watch, true, true)?;
        self.previews
            .lock()
            .expect("watch previews lock")
            .insert(key, handle.clone());
        Ok(handle)
    }

    pub fn open_preview(
        &self,
        profile_id: &str,
        page_url: &str,
    ) -> Result<WatchPreview, KeresError> {
        let handle = self.preview_target(profile_id, page_url)?;
        Ok(WatchPreview {
            profile_id: profile_id.to_string(),
            session_id: handle.session_id,
            page_id: handle.page_id,
            page_url: page_url.to_string(),
        })
    }

    pub fn release_preview(&self, profile_id: &str, page_url: &str) {
        let key = Self::preview_key(profile_id, page_url);
        let handle = self
            .previews
            .lock()
            .expect("watch previews lock")
            .remove(&key);
        let Some(handle) = handle else {
            return;
        };
        // Never tear down a browser that an armed watch is actively using.
        let armed = self
            .runtimes
            .lock()
            .expect("watch runtimes lock")
            .values()
            .any(|runtime| {
                runtime
                    .lock()
                    .map(|runtime| runtime.handle.session_id == handle.session_id)
                    .unwrap_or(false)
            });
        if !armed {
            self.close_handle(&handle);
        }
    }

    pub fn pick_area(&self, profile_id: &str, page_url: &str) -> Result<PickedTarget, KeresError> {
        let handle = self.preview_target(profile_id, page_url)?;
        self.pick_on_handle(&handle)
    }

    /// Pick one detail inside the first item of a watched container. The
    /// returned selector is relative to that item, so every new item can be
    /// read with the same field.
    pub fn pick_field(
        &self,
        profile_id: &str,
        page_url: &str,
        container_selector: &str,
        item_selector: Option<&str>,
    ) -> Result<PickedTarget, KeresError> {
        let handle = self.preview_target(profile_id, page_url)?;
        self.evaluate(
            &handle.session_id,
            &handle.page_id,
            supervisor::field_picker_cancel(),
        )
        .ok();
        let entered = self.evaluate(
            &handle.session_id,
            &handle.page_id,
            &supervisor::field_picker_enter(container_selector, item_selector),
        )?;
        if entered
            .as_str()
            .is_some_and(|value| value.contains("container_not_found"))
        {
            return Err(KeresError::invalid_argument(
                "the watched area is no longer on the page",
            ));
        }
        let deadline = crate::runtime::model::now_millis() + PICK_TIMEOUT_MS;
        let mut result = None;
        while crate::runtime::model::now_millis() < deadline {
            std::thread::sleep(Duration::from_millis(250));
            let data = self.evaluate(
                &handle.session_id,
                &handle.page_id,
                supervisor::field_picker_poll(),
            )?;
            let raw = data
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
            if raw.is_empty() || raw == "null" {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if value.get("cancelled").and_then(|value| value.as_bool()) == Some(true) {
                break;
            }
            if let Some(selector) = value.get("selector").and_then(|value| value.as_str()) {
                result = Some(PickedTarget {
                    selector: selector.to_string(),
                    tag: value
                        .get("tag")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    text: value
                        .get("text")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    role: None,
                    name: None,
                    href: None,
                    page_url: value
                        .get("pageUrl")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    page_mode: value
                        .get("pageMode")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    item_count: 0,
                    item_selector: None,
                    item_tag: None,
                    key_attribute: None,
                    sample_key: None,
                    samples: Vec::new(),
                    attribute: value
                        .get("attribute")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                });
                break;
            }
        }
        self.evaluate(
            &handle.session_id,
            &handle.page_id,
            supervisor::field_picker_cancel(),
        )
        .ok();
        result.ok_or_else(|| {
            KeresError::invalid_argument("no value was picked before the picker closed")
        })
    }

    /// Builds a readable page outline (areas, lists, forms, dialogs) without
    /// exposing raw selectors to normal users. The selector stays internal.
    pub fn outline_area(
        &self,
        profile_id: &str,
        page_url: &str,
    ) -> Result<PageOutline, KeresError> {
        let handle = self.preview_target(profile_id, page_url)?;
        self.read_outline(&handle, page_url)
    }

    /// Read the page outline on an already-open MCP-owned session/page. Used
    /// by agents to configure a watch without opening a competing preview
    /// session on the same profile.
    pub fn outline_page(&self, session_id: &str, page_id: &str) -> Result<PageOutline, KeresError> {
        self.sessions.get_session(session_id)?;
        let pages = self.sessions.list_pages(session_id)?;
        let page = pages
            .iter()
            .find(|page| page.page_id == page_id)
            .ok_or_else(|| KeresError::page_not_found(page_id))?;
        let handle = TargetHandle {
            profile_id: String::new(),
            session_id: session_id.to_string(),
            page_id: page_id.to_string(),
            owns_session: false,
            owns_page: false,
            owns_runtime: false,
        };
        self.read_outline(&handle, &page.url)
    }

    fn read_outline(
        &self,
        handle: &TargetHandle,
        page_url: &str,
    ) -> Result<PageOutline, KeresError> {
        let mut last_error = String::new();
        for attempt in 0..2 {
            let data = self.evaluate(
                &handle.session_id,
                &handle.page_id,
                supervisor::outline_script(),
            )?;
            let raw = data
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
            match serde_json::from_str::<PageOutline>(&raw) {
                Ok(outline) => return Ok(outline),
                Err(error) => {
                    last_error = format!("{error}");
                    if attempt == 0 {
                        // A page that is still swapping its document can return
                        // the previous shell for one beat. Re-read once before
                        // surfacing a failure to the user.
                        log::debug!(
                            "watch outline parse failed on {page_url}; retrying: {last_error}"
                        );
                        std::thread::sleep(Duration::from_millis(350));
                    }
                }
            }
        }
        log::warn!("watch outline unreadable at {page_url}: {last_error}");
        Err(KeresError::internal(format!(
            "Keres could not read the page structure at {page_url}. Reopen the page and try again."
        )))
    }

    fn pick_on_handle(&self, handle: &TargetHandle) -> Result<PickedTarget, KeresError> {
        // Navigation and a previous cancelled picker can leave stale in-page
        // state. Reset first, then retry injection until the page is ready.
        self.evaluate(
            &handle.session_id,
            &handle.page_id,
            supervisor::picker_cancel(),
        )
        .ok();
        std::thread::sleep(Duration::from_millis(250));
        let mut picked = false;
        for attempt in 0..30 {
            match self.evaluate(
                &handle.session_id,
                &handle.page_id,
                supervisor::picker_enter(),
            ) {
                Ok(_) => {
                    picked = true;
                    break;
                }
                Err(error) if attempt < 29 => {
                    log::debug!("watch picker not ready yet: {}", error.message);
                    std::thread::sleep(Duration::from_millis(500));
                }
                Err(error) => return Err(error),
            }
        }
        if !picked {
            return Err(KeresError::internal(
                "the page did not become ready for picking",
            ));
        }
        let deadline = crate::runtime::model::now_millis() + PICK_TIMEOUT_MS;
        let mut result: Option<PickedTarget> = None;
        while crate::runtime::model::now_millis() < deadline {
            std::thread::sleep(Duration::from_millis(250));
            let data = self.evaluate(
                &handle.session_id,
                &handle.page_id,
                supervisor::picker_poll(),
            )?;
            let raw = data
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
            if raw.is_empty() || raw == "null" {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if value.get("cancelled").and_then(|value| value.as_bool()) == Some(true) {
                break;
            }
            if let Some(selector) = value.get("selector").and_then(|value| value.as_str()) {
                result = Some(PickedTarget {
                    selector: selector.to_string(),
                    tag: value
                        .get("tag")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    text: value
                        .get("text")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    role: value
                        .get("role")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    name: value
                        .get("name")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    href: value
                        .get("href")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    page_url: value
                        .get("pageUrl")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    page_mode: value
                        .get("pageMode")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    item_count: value
                        .get("itemCount")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0),
                    item_selector: value
                        .get("itemSelector")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    item_tag: value
                        .get("itemTag")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    key_attribute: value
                        .get("keyAttribute")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    sample_key: value
                        .get("sampleKey")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    samples: value
                        .get("samples")
                        .and_then(|value| value.as_array())
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|item| item.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    attribute: value
                        .get("attribute")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                });
                break;
            }
        }
        self.evaluate(
            &handle.session_id,
            &handle.page_id,
            supervisor::picker_cancel(),
        )
        .ok();
        result.ok_or_else(|| {
            KeresError::invalid_argument("no area was picked before the picker closed")
        })
    }
    pub fn pick_target(&self, task_id: &str) -> Result<PickedTarget, KeresError> {
        let task = self.tasks.get(task_id)?;
        let watch = task
            .watches
            .first()
            .cloned()
            .ok_or_else(|| KeresError::task_invalid("configure the watch first"))?;
        let handle = self.ensure_target(&watch, true, false)?;
        self.evaluate_watch(&handle, &watch, supervisor::picker_enter())?;
        let deadline = crate::runtime::model::now_millis() + PICK_TIMEOUT_MS;
        let mut result: Option<PickedTarget> = None;
        while crate::runtime::model::now_millis() < deadline {
            std::thread::sleep(Duration::from_millis(250));
            let data = self.evaluate_watch(&handle, &watch, supervisor::picker_poll())?;
            let raw = data
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
            if raw.is_empty() || raw == "null" {
                continue;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            if value.get("cancelled").and_then(|value| value.as_bool()) == Some(true) {
                break;
            }
            if let Some(selector) = value.get("selector").and_then(|value| value.as_str()) {
                result = Some(PickedTarget {
                    selector: selector.to_string(),
                    tag: value
                        .get("tag")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    text: value
                        .get("text")
                        .and_then(|value| value.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    role: value
                        .get("role")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    name: value
                        .get("name")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    href: value
                        .get("href")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    page_url: value
                        .get("pageUrl")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    page_mode: value
                        .get("pageMode")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    item_count: value
                        .get("itemCount")
                        .and_then(|value| value.as_u64())
                        .unwrap_or(0),
                    item_selector: value
                        .get("itemSelector")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    item_tag: value
                        .get("itemTag")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    key_attribute: value
                        .get("keyAttribute")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    sample_key: value
                        .get("sampleKey")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                    samples: value
                        .get("samples")
                        .and_then(|value| value.as_array())
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|item| item.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                    attribute: value
                        .get("attribute")
                        .and_then(|value| value.as_str())
                        .map(str::to_string),
                });
                break;
            }
        }
        self.evaluate_watch(&handle, &watch, supervisor::picker_cancel())
            .ok();
        match result {
            Some(target) => {
                self.prepared
                    .lock()
                    .expect("watch prepared lock")
                    .insert(task_id.to_string(), handle);
                Ok(target)
            }
            None => {
                self.close_handle(&handle);
                Err(KeresError::invalid_argument(
                    "no area was picked before the picker closed",
                ))
            }
        }
    }

    pub fn release_target(&self, task_id: &str) {
        if let Some(handle) = self
            .prepared
            .lock()
            .expect("watch prepared lock")
            .remove(task_id)
        {
            self.close_handle(&handle);
        }
    }

    fn runtime(&self, task_id: &str) -> Option<Arc<Mutex<WatchRuntime>>> {
        self.runtimes
            .lock()
            .expect("watch runtimes lock")
            .get(task_id)
            .cloned()
    }

    /// Builds the replay target for one event. Same-tab watches reuse the
    /// watched page; new-tab watches open the item URL in a child page first.
    /// The second tuple value is the child page to close if queueing fails.
    fn target_for_event(
        &self,
        runtime: &WatchRuntime,
        event: &WatchEvent,
    ) -> Result<(crate::tasks::model::ReplayTarget, Option<String>), KeresError> {
        let watch = runtime.watch_for(&event.watcher_id);
        let skip_first_step = watch.open_mode != WatchOpenMode::SameTab;
        let close_after = watch.open_mode == WatchOpenMode::NewTabCloseAfter;
        if !skip_first_step {
            return Ok((
                crate::tasks::model::ReplayTarget {
                    session_id: runtime.handle.session_id.clone(),
                    page_id: runtime.handle.page_id.clone(),
                    skip_first_step: false,
                    close_after: false,
                },
                None,
            ));
        }
        let href = event.href.trim();
        if !(href.starts_with("http://") || href.starts_with("https://")) {
            return Err(KeresError::task_invalid(
                "the new item link must be an http or https address",
            ));
        }
        let page = self.sessions.create_page(&runtime.handle.session_id)?;
        let opened = page.page_id.clone();
        let result = self.automation.execute(AutomationRequest {
            session_id: runtime.handle.session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: opened.clone(),
                url: href.to_string(),
                wait_until: Some(NavigationWaitUntil::DomContentLoaded),
            },
        });
        match result {
            Ok(result) if result.status == ActionStatus::Completed => {}
            Ok(result) => {
                let _ = self
                    .sessions
                    .close_page(&runtime.handle.session_id, &opened);
                return Err(KeresError::task_invalid(format!(
                    "could not open the new item tab: {}",
                    result
                        .error
                        .map(|error| error.message)
                        .unwrap_or_else(|| "navigation failed".to_string())
                )));
            }
            Err(error) => {
                let _ = self
                    .sessions
                    .close_page(&runtime.handle.session_id, &opened);
                return Err(error);
            }
        }
        let _ = self
            .sessions
            .activate_page(&runtime.handle.session_id, &opened);
        Ok((
            crate::tasks::model::ReplayTarget {
                session_id: runtime.handle.session_id.clone(),
                page_id: opened.clone(),
                skip_first_step: true,
                close_after,
            },
            Some(opened),
        ))
    }

    fn poll_once(&self) {
        let entries: Vec<(String, Arc<Mutex<WatchRuntime>>)> = {
            let map = self.runtimes.lock().expect("watch runtimes lock");
            map.iter()
                .map(|(task_id, runtime)| (task_id.clone(), Arc::clone(runtime)))
                .collect()
        };
        for (task_id, runtime) in entries {
            let Ok(mut runtime) = runtime.lock() else {
                continue;
            };
            if !runtime.state.armed
                || matches!(
                    runtime.state.phase,
                    WatchPhase::Stopped | WatchPhase::NeedsAttention
                )
            {
                continue;
            }
            if let Err(error) = self.poll_runtime(&task_id, &mut runtime) {
                self.mark_needs(&mut runtime, "WATCH_POLL_FAILED", &error.message);
                log::warn!("watch {task_id} poll failed: {}", error.message);
            }
        }
    }

    fn poll_runtime(&self, task_id: &str, runtime: &mut WatchRuntime) -> Result<(), KeresError> {
        let task = self.tasks.get(task_id)?;
        if task.watches.is_empty() {
            runtime.state.phase = WatchPhase::Stopped;
            runtime.state.armed = false;
            let _ = self.store.save(&runtime.state);
            return Ok(());
        }
        if matches!(
            task.status,
            TaskStatus::Queued
                | TaskStatus::Running
                | TaskStatus::Paused
                | TaskStatus::Retrying
                | TaskStatus::Cancelling
        ) {
            if !runtime.paused_by_run {
                self.evaluate_watch(
                    &runtime.handle,
                    runtime.primary(),
                    supervisor::pause_script(),
                )
                .ok();
                runtime.paused_by_run = true;
            }
            runtime.state.phase = WatchPhase::Running;
            runtime.state.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&runtime.state);
            return Ok(());
        }
        if matches!(
            task.status,
            TaskStatus::Completed
                | TaskStatus::Failed
                | TaskStatus::Cancelled
                | TaskStatus::Expired
        ) {
            self.tasks.rearm(task_id)?;
        }
        if runtime.paused_by_run {
            match self.restore_watch_page(task_id, runtime) {
                Ok(reinstalled) => {
                    if !reinstalled {
                        self.evaluate_watch(
                            &runtime.handle,
                            runtime.primary(),
                            supervisor::resume_script(),
                        )
                        .ok();
                    }
                    runtime.paused_by_run = false;
                    runtime.state.phase = WatchPhase::Armed;
                    runtime.state.last_error.clear();
                    runtime.state.updated_at_ms = crate::runtime::model::now_millis();
                    let _ = self.store.save(&runtime.state);
                }
                Err(error) => {
                    self.mark_needs(runtime, "WATCH_PAGE_RESTORE_FAILED", &error.message);
                    return Ok(());
                }
            }
        }
        if runtime.state.paused {
            return Ok(());
        }
        let now = crate::runtime::model::now_millis();
        if runtime.reload_retry_at > 0 {
            if now < runtime.reload_retry_at {
                return Ok(());
            }
            runtime.reload_retry_at = 0;
            Self::begin_refresh(runtime, now);
        }
        if runtime.reload_started_ms > 0 && !self.finish_refresh(task_id, runtime, now)? {
            return Ok(());
        }
        if now.saturating_sub(runtime.last_install_check) >= 2_000 {
            runtime.last_install_check = now;
            let healthy = self
                .evaluate_watch(
                    &runtime.handle,
                    runtime.primary(),
                    supervisor::healthy_script(),
                )
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            if !healthy {
                log::info!(
                    "watch {task_id}: supervisor is not present after navigation; rebuilding baseline"
                );
                Self::begin_refresh(runtime, now);
            }
        }
        if runtime.reload_started_ms > 0 {
            return Ok(());
        }
        self.maybe_reload(runtime)?;
        if runtime.reload_started_ms > 0 || runtime.reload_retry_at > 0 {
            return Ok(());
        }
        let events = self.drain_events(&runtime.handle, runtime.primary())?;
        if !events.is_empty() {
            runtime.state.last_diff_count = events.len() as u64;
            runtime.state.last_check_at_ms = now;
            runtime.state.updated_at_ms = now;
            let _ = self.store.save(&runtime.state);
        }
        for event in events {
            self.ingest(runtime, event);
        }
        if !runtime.pending.is_empty() && task.status == TaskStatus::Ready {
            if let Some(event) = runtime.pending.pop_front() {
                let (target, opened_page) = match self.target_for_event(runtime, &event) {
                    Ok(value) => value,
                    Err(error) => {
                        log::warn!("watch {task_id} could not open target: {}", error.message);
                        runtime.pending.push_front(event);
                        runtime.state.last_error = error.message.clone();
                        runtime.state.updated_at_ms = crate::runtime::model::now_millis();
                        let _ = self.store.save(&runtime.state);
                        return Ok(());
                    }
                };
                self.evaluate(
                    &runtime.handle.session_id,
                    &runtime.handle.page_id,
                    supervisor::pause_script(),
                )
                .ok();
                runtime.paused_by_run = true;
                match self.tasks.queue_watch(task_id, event.clone(), target) {
                    Ok(_) => {
                        let now = crate::runtime::model::now_millis();
                        let summary = if runtime.watch_for(&event.watcher_id).alert_include_text {
                            event.summary()
                        } else {
                            format!("{} detected", event.event.as_str())
                        };
                        runtime.state.phase = WatchPhase::Running;
                        runtime.state.last_event_at_ms = now;
                        runtime.state.event_count = runtime.state.event_count.saturating_add(1);
                        runtime.state.updated_at_ms = now;
                        runtime.state.last_error.clear();
                        runtime.history.push_back(WatchEventSummary {
                            at_ms: now,
                            event: event.event,
                            key: event.key.clone(),
                            summary: summary.clone(),
                            url: event.url.clone(),
                            attempt_id: None,
                        });
                        while runtime.history.len() > 50 {
                            runtime.history.pop_front();
                        }
                        let _ = self.store.save(&runtime.state);
                        self.events.publish(WatchEventPayload::Triggered {
                            task_id: task_id.to_string(),
                            watcher_id: runtime.state.watcher_id.clone(),
                            event_type: event.event,
                            key: event.key.clone(),
                            summary,
                        });
                    }
                    Err(error) => {
                        log::warn!("watch {task_id} could not queue: {}", error.message);
                        if let Some(page) = opened_page.as_deref() {
                            let _ = self.sessions.close_page(&runtime.handle.session_id, page);
                        }
                        runtime.pending.push_front(event);
                        runtime.state.last_error = error.message.clone();
                        runtime.state.updated_at_ms = crate::runtime::model::now_millis();
                        let _ = self.store.save(&runtime.state);
                    }
                }
            }
        }
        if runtime.pending.len() != runtime.last_pending_emitted {
            runtime.last_pending_emitted = runtime.pending.len();
            self.events.publish(WatchEventPayload::Queued {
                task_id: task_id.to_string(),
                watcher_id: runtime.state.watcher_id.clone(),
                pending: runtime.pending.len(),
            });
        }
        Ok(())
    }

    /// After a watch-triggered task finishes, the SameTab workflow may have
    /// navigated the watched tab into a detail page (for example clicking a
    /// Gmail row). Return the tab to the watched URL, reinstall the
    /// supervisor, and rebaseline so the next event is detected. Returns true
    /// when the page was navigated/reinstalled, false when already there.
    fn restore_watch_page(
        &self,
        task_id: &str,
        runtime: &mut WatchRuntime,
    ) -> Result<bool, KeresError> {
        let watch = runtime.primary().clone();
        let session_id = runtime.handle.session_id.clone();
        let mut pages = self.sessions.list_pages(&session_id)?;
        let mut page_id = runtime.handle.page_id.clone();
        if !pages.iter().any(|page| page.page_id == page_id) {
            let created = self.sessions.create_page(&session_id)?;
            page_id = created.page_id.clone();
            runtime.handle.page_id = page_id.clone();
            pages.push(created);
        }
        let current = pages
            .iter()
            .find(|page| page.page_id == page_id)
            .map(|page| page.url.clone())
            .unwrap_or_default();
        if same_page(&current, &watch.page_url) {
            return Ok(false);
        }
        let result = self.automation.execute(AutomationRequest {
            session_id: session_id.clone(),
            action_id: None,
            operation: AutomationOperation::Navigate {
                page_id: page_id.clone(),
                url: watch.page_url.clone(),
                wait_until: Some(NavigationWaitUntil::DomContentLoaded),
            },
        })?;
        if result.status != ActionStatus::Completed {
            return Err(KeresError::navigation_failed(format!(
                "could not return the watch tab to {}",
                watch.page_url
            )));
        }
        self.evaluate(&session_id, &page_id, supervisor::shutdown_script())
            .ok();
        self.install(task_id, &runtime.handle, &runtime.watches)?;
        runtime.snapshot = self.snapshot_rules(&runtime.handle).unwrap_or_default();
        runtime.snapshot_ready = true;
        runtime.reload_installed = true;
        runtime.last_install_check = crate::runtime::model::now_millis();
        log::info!(
            "watch {task_id}: returned to {} and reinstalled the observer",
            watch.page_url
        );
        Ok(true)
    }

    fn begin_refresh(runtime: &mut WatchRuntime, now: u64) {
        runtime.reload_started_ms = now;
        runtime.reload_installed = false;
        runtime.reload_retry_at = 0;
    }

    /// Rebuilds the supervisor after a navigation/reload and compares the new
    /// page with the snapshot captured before the page went away. The caller
    /// must install before snapshotting: after a full reload the page script
    /// no longer exists.
    fn finish_refresh(
        &self,
        task_id: &str,
        runtime: &mut WatchRuntime,
        now: u64,
    ) -> Result<bool, KeresError> {
        let elapsed = now.saturating_sub(runtime.reload_started_ms);
        if elapsed < REFRESH_SETTLE_MS {
            return Ok(false);
        }
        if !runtime.reload_installed {
            match self.install(task_id, &runtime.handle, &runtime.watches) {
                Ok(()) => runtime.reload_installed = true,
                Err(error) => {
                    if elapsed < REFRESH_TIMEOUT_MS {
                        log::debug!(
                            "watch {task_id}: page is not ready for the supervisor yet: {}",
                            error.message
                        );
                        return Ok(false);
                    }
                    return self.defer_refresh(runtime, now, &error.message);
                }
            }
        }
        let next = match self.snapshot_rules(&runtime.handle) {
            Ok(next) => next,
            Err(error) => {
                if elapsed < REFRESH_TIMEOUT_MS {
                    log::debug!(
                        "watch {task_id}: page snapshot is not ready yet: {}",
                        error.message
                    );
                    return Ok(false);
                }
                return self.defer_refresh(runtime, now, &error.message);
            }
        };
        let ready = runtime.watches.iter().all(|watch| {
            next.get(&watcher_id_for(&runtime.state.task_id, watch))
                .map(|rule| rule.found)
                .unwrap_or(false)
        });
        if !ready {
            if elapsed >= REFRESH_TIMEOUT_MS {
                return self.defer_refresh(
                    runtime,
                    now,
                    "the watched area did not appear after refreshing the page",
                );
            }
            return Ok(false);
        }
        let primary_id = watcher_id_for(&runtime.state.task_id, runtime.primary());
        let old_count = runtime
            .snapshot
            .get(&primary_id)
            .map(|rule| rule.items.len())
            .unwrap_or(0);
        let events = Self::snapshot_events(runtime, &next);
        let diff_count = events.len() as u64;
        let item_count = next
            .get(&primary_id)
            .map(|rule| rule.items.len() as u64)
            .unwrap_or(0);
        runtime.snapshot = next;
        runtime.snapshot_ready = true;
        runtime.state.item_count = item_count;
        runtime.state.last_diff_count = diff_count;
        runtime.state.last_check_at_ms = now;
        runtime.state.updated_at_ms = now;
        runtime.state.last_error.clear();
        runtime.state.phase = WatchPhase::Armed;
        runtime.reload_started_ms = 0;
        runtime.reload_installed = false;
        runtime.reload_retry_at = 0;
        let _ = self.store.save(&runtime.state);
        log::info!(
            "watch {task_id}: refreshed baseline {old_count} -> {item_count} item(s), {diff_count} new"
        );
        for event in events {
            self.ingest(runtime, event);
        }
        Ok(true)
    }

    fn defer_refresh(
        &self,
        runtime: &mut WatchRuntime,
        now: u64,
        message: &str,
    ) -> Result<bool, KeresError> {
        runtime.reload_started_ms = 0;
        runtime.reload_installed = false;
        runtime.reload_retry_at = now.saturating_add(REFRESH_RETRY_MS);
        runtime.state.last_error = message.chars().take(500).collect();
        runtime.state.updated_at_ms = now;
        let _ = self.store.save(&runtime.state);
        log::warn!(
            "watch {}: {}; keeping the previous baseline and retrying",
            runtime.state.task_id,
            message
        );
        Ok(false)
    }

    fn ingest(&self, runtime: &mut WatchRuntime, event: WatchEvent) {
        let event = event.sanitized();
        let watch = runtime.watch_for(&event.watcher_id);
        if let Some(filter) = watch.filter.as_ref() {
            if !filter_matches(filter, &event.text) {
                return;
            }
        }
        let now = crate::runtime::model::now_millis();
        if now.saturating_sub(event.ts_ms) > MAX_EVENT_AGE_MS {
            return;
        }
        let key = format!("{}|{}|{}", event.watcher_id, event.key, event.text);
        if let Some(seen_at) = runtime.seen.get(&key) {
            if now.saturating_sub(*seen_at) < MAX_EVENT_AGE_MS {
                return;
            }
        }
        let watcher_id = crate::watch::model::watcher_id_for(&runtime.state.task_id, watch);
        if let Some(last) = runtime.last_emit.get(&watcher_id).copied() {
            if now.saturating_sub(last) < watch.cooldown_ms {
                return;
            }
        }
        runtime.last_emit.insert(watcher_id, now);
        runtime.last_change_ms = now;
        runtime.seen.insert(key, now);
        if runtime.seen.len() > MAX_SEEN_EVENTS {
            let cutoff = now.saturating_sub(MAX_EVENT_AGE_MS);
            runtime.seen.retain(|_, stamp| *stamp >= cutoff);
        }
        if runtime.pending.len() >= MAX_PENDING_EVENTS {
            runtime.pending.pop_front();
        }
        runtime.pending.push_back(event);
    }

    fn maybe_reload(&self, runtime: &mut WatchRuntime) -> Result<(), KeresError> {
        let now = crate::runtime::model::now_millis();
        let health = &runtime.primary().health;
        let reload_due = health.reload_after_minutes > 0
            && now.saturating_sub(runtime.last_reload_ms)
                >= health.reload_after_minutes.saturating_mul(60_000);
        let watchdog_due = health.watchdog_minutes > 0
            && now.saturating_sub(runtime.last_change_ms)
                >= health.watchdog_minutes.saturating_mul(60_000);
        if !reload_due && !watchdog_due {
            return Ok(());
        }
        self.automation
            .execute(AutomationRequest {
                session_id: runtime.handle.session_id.clone(),
                action_id: None,
                operation: AutomationOperation::Reload {
                    page_id: runtime.handle.page_id.clone(),
                },
            })
            .map_err(|error| {
                KeresError::internal(format!("watch reload failed: {}", error.message))
            })?;
        runtime.last_reload_ms = now;
        runtime.state.last_reload_at_ms = now;
        runtime.state.updated_at_ms = now;
        let _ = self.store.save(&runtime.state);
        Self::begin_refresh(runtime, now);
        Ok(())
    }

    fn snapshot_rules(
        &self,
        handle: &TargetHandle,
    ) -> Result<HashMap<String, SnapshotRule>, KeresError> {
        let data = self.evaluate(
            &handle.session_id,
            &handle.page_id,
            supervisor::snapshot_script(),
        )?;
        let raw = data
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
        if raw.is_empty() || raw == "null" {
            return Ok(HashMap::new());
        }
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        let mut out = HashMap::new();
        if let Some(map) = value.as_object() {
            for (watcher_id, rule) in map {
                let items = rule
                    .get("items")
                    .and_then(|value| value.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                let key = item.get("key").and_then(|value| value.as_str())?;
                                Some(SnapshotItem {
                                    key: key.to_string(),
                                    text: item
                                        .get("text")
                                        .and_then(|value| value.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                    href: item
                                        .get("href")
                                        .and_then(|value| value.as_str())
                                        .unwrap_or_default()
                                        .to_string(),
                                    fields: item
                                        .get("fields")
                                        .and_then(|value| value.as_object())
                                        .map(|fields| {
                                            fields
                                                .iter()
                                                .filter_map(|(key, value)| {
                                                    value.as_str().map(|value| {
                                                        (key.clone(), value.to_string())
                                                    })
                                                })
                                                .collect()
                                        })
                                        .unwrap_or_default(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                out.insert(
                    watcher_id.clone(),
                    SnapshotRule {
                        items,
                        page_fields: rule
                            .get("pageFields")
                            .and_then(|value| value.as_object())
                            .map(|fields| {
                                fields
                                    .iter()
                                    .filter_map(|(key, value)| {
                                        value.as_str().map(|value| (key.clone(), value.to_string()))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        text: rule
                            .get("text")
                            .and_then(|value| value.as_str())
                            .unwrap_or_default()
                            .to_string(),
                        visible: rule
                            .get("visible")
                            .and_then(|value| value.as_bool())
                            .unwrap_or(false),
                        found: rule
                            .get("found")
                            .and_then(|value| value.as_bool())
                            .unwrap_or(false),
                    },
                );
            }
        }
        Ok(out)
    }

    fn snapshot_events(
        runtime: &WatchRuntime,
        next: &HashMap<String, SnapshotRule>,
    ) -> Vec<WatchEvent> {
        if !runtime.snapshot_ready {
            return Vec::new();
        }
        let mut events = Vec::new();
        let now = crate::runtime::model::now_millis();
        for watch in &runtime.watches {
            let watcher_id = watcher_id_for(&runtime.state.task_id, watch);
            let Some(old) = runtime.snapshot.get(&watcher_id) else {
                continue;
            };
            let Some(new) = next.get(&watcher_id) else {
                continue;
            };
            let event = |key: String,
                         text: String,
                         href: String,
                         fields: HashMap<String, String>,
                         page_fields: HashMap<String, String>| WatchEvent {
                watcher_id: watcher_id.clone(),
                event: watch.event,
                key,
                text,
                match_group: String::new(),
                href,
                url: watch.page_url.clone(),
                title: String::new(),
                ts_ms: now,
                fields,
                page_fields,
            };
            match watch.event {
                WatchEventKind::ChildAdded | WatchEventKind::ChildRemoved => {
                    let identity = |item: &SnapshotItem| -> String {
                        let href = item.href.trim();
                        if !href.is_empty() {
                            return format!("href:{href}");
                        }
                        let text = item.text.split_whitespace().collect::<Vec<_>>().join(" ");
                        if !text.is_empty() {
                            return format!("text:{text}");
                        }
                        format!("key:{}", item.key.trim())
                    };
                    let old_keys: std::collections::HashSet<&str> =
                        old.items.iter().map(|item| item.key.as_str()).collect();
                    let new_keys: std::collections::HashSet<&str> =
                        new.items.iter().map(|item| item.key.as_str()).collect();
                    let old_ids: std::collections::HashSet<String> =
                        old.items.iter().map(identity).collect();
                    let new_ids: std::collections::HashSet<String> =
                        new.items.iter().map(identity).collect();
                    let mut emitted = std::collections::HashSet::new();
                    let (source, counterpart_keys, counterpart_ids) =
                        if watch.event == WatchEventKind::ChildAdded {
                            (&new.items, &old_keys, &old_ids)
                        } else {
                            (&old.items, &new_keys, &new_ids)
                        };
                    for item in source {
                        let key_is_new =
                            !item.key.is_empty() && !counterpart_keys.contains(item.key.as_str());
                        let identity_is_new = !counterpart_ids.contains(&identity(item));
                        let has_identity =
                            !item.href.trim().is_empty() || !item.text.trim().is_empty();
                        let is_new = if has_identity {
                            identity_is_new
                        } else {
                            key_is_new
                        };
                        if !is_new {
                            continue;
                        }
                        let dedupe = format!("{}|{}|{}", item.key, item.href, item.text);
                        if !emitted.insert(dedupe) {
                            continue;
                        }
                        events.push(event(
                            item.key.clone(),
                            item.text.clone(),
                            item.href.clone(),
                            item.fields.clone(),
                            new.page_fields.clone(),
                        ));
                    }
                }
                WatchEventKind::TextChanged | WatchEventKind::TextMatched => {
                    if old.text != new.text {
                        events.push(event(
                            String::new(),
                            new.text.clone(),
                            String::new(),
                            HashMap::new(),
                            new.page_fields.clone(),
                        ));
                    }
                }
                WatchEventKind::ElementAppeared | WatchEventKind::ElementHidden => {
                    let expected = watch.event == WatchEventKind::ElementAppeared;
                    if old.visible != new.visible && new.visible == expected {
                        events.push(event(
                            String::new(),
                            new.text.clone(),
                            String::new(),
                            HashMap::new(),
                            new.page_fields.clone(),
                        ));
                    }
                }
                WatchEventKind::AttributeChanged => {}
            }
        }
        events
    }

    pub fn refresh(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        self.check_now(task_id)
    }

    pub fn restore(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let Some(runtime) = self.runtime(task_id) else {
            return self.status(task_id);
        };
        {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            self.restore_watch_page(task_id, &mut runtime)?;
            runtime.state.phase = WatchPhase::Armed;
            runtime.state.last_error.clear();
            runtime.state.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&runtime.state);
        }
        self.status(task_id)
    }

    pub fn reset_baseline(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let Some(runtime) = self.runtime(task_id) else {
            return self.status(task_id);
        };
        {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            self.evaluate(
                &runtime.handle.session_id,
                &runtime.handle.page_id,
                supervisor::shutdown_script(),
            )
            .ok();
            self.install(task_id, &runtime.handle, &runtime.watches)?;
            let snapshot = self.snapshot_rules(&runtime.handle).unwrap_or_default();
            let primary_id = watcher_id_for(task_id, runtime.primary());
            let item_count = snapshot
                .get(&primary_id)
                .map(|rule| rule.items.len() as u64)
                .unwrap_or(0);
            runtime.snapshot = snapshot;
            runtime.snapshot_ready = true;
            runtime.reload_installed = true;
            runtime.last_install_check = crate::runtime::model::now_millis();
            runtime.state.item_count = item_count;
            runtime.state.last_diff_count = 0;
            runtime.state.last_error.clear();
            runtime.state.phase = if runtime.state.paused {
                WatchPhase::Paused
            } else {
                WatchPhase::Armed
            };
            runtime.state.updated_at_ms = crate::runtime::model::now_millis();
            let _ = self.store.save(&runtime.state);
        }
        self.status(task_id)
    }

    pub fn check_now(&self, task_id: &str) -> Result<WatchStatus, KeresError> {
        let Some(runtime) = self.runtime(task_id) else {
            return self.status(task_id);
        };
        {
            let mut runtime = runtime.lock().expect("watch runtime lock");
            if runtime.state.armed
                && !matches!(
                    runtime.state.phase,
                    WatchPhase::Stopped | WatchPhase::NeedsAttention
                )
            {
                self.automation
                    .execute(AutomationRequest {
                        session_id: runtime.handle.session_id.clone(),
                        action_id: None,
                        operation: AutomationOperation::Reload {
                            page_id: runtime.handle.page_id.clone(),
                        },
                    })
                    .map_err(|error| {
                        KeresError::internal(format!("watch check failed: {}", error.message))
                    })?;
                let now = crate::runtime::model::now_millis();
                runtime.last_reload_ms = now;
                runtime.state.last_reload_at_ms = now;
                runtime.state.updated_at_ms = now;
                // Poll re-installs the supervisor, snapshots the settled page,
                // and diffs it against the baseline captured before the reload.
                Self::begin_refresh(&mut runtime, now);
                let _ = self.store.save(&runtime.state);
            }
        }
        self.status(task_id)
    }

    fn drain_events(
        &self,
        handle: &TargetHandle,
        watch: &WatchTrigger,
    ) -> Result<Vec<WatchEvent>, KeresError> {
        let data = self.evaluate_watch(handle, watch, supervisor::drain_script())?;
        let raw = data
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| serde_json::to_string(&data).unwrap_or_default());
        if raw.is_empty() || raw == "null" {
            return Ok(Vec::new());
        }
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        let array = value.as_array().cloned().unwrap_or_default();
        let mut events = Vec::new();
        for item in array {
            if let Ok(event) = serde_json::from_value::<WatchEvent>(item) {
                events.push(event);
            }
        }
        Ok(events)
    }

    fn install(
        &self,
        task_id: &str,
        handle: &TargetHandle,
        watches: &[WatchTrigger],
    ) -> Result<(), KeresError> {
        let Some(primary) = watches.first() else {
            return Ok(());
        };
        let script = supervisor::install_script_many(task_id, watches);
        let data = self.evaluate_watch(handle, primary, &script)?;
        if data.get("ok").and_then(|value| value.as_bool()) == Some(true) {
            Ok(())
        } else {
            Err(KeresError::internal(format!(
                "the watch could not be installed: {}",
                data.get("error")
                    .and_then(|value| value.as_str())
                    .unwrap_or("unknown page error")
            )))
        }
    }

    fn evaluate_watch(
        &self,
        handle: &TargetHandle,
        watch: &WatchTrigger,
        script: &str,
    ) -> Result<serde_json::Value, KeresError> {
        let frame = watch
            .target
            .frame_selector
            .as_deref()
            .map(str::trim)
            .filter(|selector| !selector.is_empty());
        let operation = match frame {
            Some(selector) => AutomationOperation::EvaluateInFrame {
                page_id: handle.page_id.clone(),
                frame: crate::automation::model::Locator::Css {
                    selector: selector.to_string(),
                },
                script: script.to_string(),
            },
            None => AutomationOperation::Evaluate {
                page_id: handle.page_id.clone(),
                script: script.to_string(),
            },
        };
        let result = self.automation.execute(AutomationRequest {
            session_id: handle.session_id.clone(),
            action_id: None,
            operation,
        })?;
        if result.status != ActionStatus::Completed {
            return Err(KeresError::internal(format!(
                "watch page evaluation failed: {}",
                result
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "page did not respond".to_string())
            )));
        }
        Ok(result.data.unwrap_or(serde_json::Value::Null))
    }

    fn evaluate(
        &self,
        session_id: &str,
        page_id: &str,
        script: &str,
    ) -> Result<serde_json::Value, KeresError> {
        let result = self.automation.execute(AutomationRequest {
            session_id: session_id.to_string(),
            action_id: None,
            operation: AutomationOperation::Evaluate {
                page_id: page_id.to_string(),
                script: script.to_string(),
            },
        })?;
        if result.status != ActionStatus::Completed {
            return Err(KeresError::internal(format!(
                "watch page evaluation failed: {}",
                result
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "page did not respond".to_string())
            )));
        }
        Ok(result.data.unwrap_or(serde_json::Value::Null))
    }

    fn ensure_target(
        &self,
        watch: &WatchTrigger,
        allow_launch: bool,
        preview: bool,
    ) -> Result<TargetHandle, KeresError> {
        let mut profile = self.profiles.get(&watch.profile_id)?;
        let mut owns_runtime = false;
        if profile.runtime_id.is_none() {
            if !allow_launch {
                return Err(profile_unavailable(&watch.profile_id));
            }
            profile = self.profiles.launch(&watch.profile_id)?;
            owns_runtime = true;
        }
        let runtime_id = profile
            .runtime_id
            .clone()
            .ok_or_else(|| profile_unavailable(&watch.profile_id))?;
        let active_on_runtime: Vec<_> = self
            .sessions
            .list_sessions()
            .into_iter()
            .filter(|session| {
                session.runtime_id == runtime_id
                    && !matches!(session.state, SessionState::Closed | SessionState::Failed)
            })
            .collect();
        let existing = active_on_runtime
            .iter()
            .find(|session| matches!(session.owner, SessionOwner::User { .. }))
            .cloned();
        if existing.is_none() && !active_on_runtime.is_empty() {
            return Err(KeresError::new(
                "WATCH_SESSION_CONFLICT",
                crate::errors::ErrorCategory::Session,
                "this profile is open in an AI browser session; call browser_close for that session, then arm the watch. The watch opens its own task session.",
            ));
        }
        let (session_id, owns_session) = match existing {
            Some(session) => (session.session_id, false),
            None => (
                self.sessions
                    .create_session_with_permissions(
                        &runtime_id,
                        if preview {
                            SessionOwner::User {
                                id: Some(format!("watch_preview_{}", watch.profile_id)),
                            }
                        } else {
                            SessionOwner::Task {
                                id: format!("watch_{}", watch.profile_id),
                            }
                        },
                        SessionPermissions::full(),
                    )?
                    .session_id,
                true,
            ),
        };
        let pages = self.sessions.list_pages(&session_id)?;
        let matching = pages
            .iter()
            .find(|page| same_page(&page.url, &watch.page_url))
            .cloned();
        let (page_id, owns_page) = match matching {
            Some(page) => (page.page_id, false),
            None => {
                let page = self.sessions.create_page(&session_id)?;
                let mut last_error = None;
                let mut opened = false;
                for attempt in 0..2 {
                    let result = self.automation.execute(AutomationRequest {
                        session_id: session_id.clone(),
                        action_id: None,
                        operation: AutomationOperation::Navigate {
                            page_id: page.page_id.clone(),
                            url: watch.page_url.clone(),
                            wait_until: Some(NavigationWaitUntil::DomContentLoaded),
                        },
                    });
                    match result {
                        Ok(result) if result.status == ActionStatus::Completed => {
                            opened = true;
                            break;
                        }
                        Ok(result) => {
                            last_error = result.error.map(|error| error.message);
                        }
                        Err(error) => last_error = Some(error.message),
                    }
                    if attempt == 0 {
                        std::thread::sleep(Duration::from_millis(1_500));
                    }
                }
                if !opened {
                    let _ = self.sessions.close_page(&session_id, &page.page_id);
                    let detail = last_error
                        .map(|message| format!(": {message}"))
                        .unwrap_or_default();
                    return Err(KeresError::navigation_failed(format!(
                        "could not open {}{}",
                        watch.page_url, detail
                    )));
                }
                (page.page_id, true)
            }
        };
        Ok(TargetHandle {
            profile_id: watch.profile_id.clone(),
            session_id,
            page_id,
            owns_session,
            owns_page,
            owns_runtime,
        })
    }

    fn stop_runtime(&self, runtime: &mut WatchRuntime, preserve_intent: bool) {
        self.evaluate(
            &runtime.handle.session_id,
            &runtime.handle.page_id,
            supervisor::shutdown_script(),
        )
        .ok();
        self.close_handle(&runtime.handle);
        runtime.state.phase = WatchPhase::Stopped;
        if !preserve_intent {
            runtime.state.armed = false;
            runtime.state.paused = false;
        }
        runtime.state.session_id.clear();
        runtime.state.page_id.clear();
        if preserve_intent && runtime.state.armed {
            runtime.state.last_error =
                "Keres is shutting down; the watch will reconnect on restart.".to_string();
        }
        runtime.state.updated_at_ms = crate::runtime::model::now_millis();
        let _ = self.store.save(&runtime.state);
    }

    fn close_handle(&self, handle: &TargetHandle) {
        if handle.owns_page {
            self.sessions
                .close_page(&handle.session_id, &handle.page_id)
                .ok();
        }
        if handle.owns_session {
            self.sessions.close_session(&handle.session_id).ok();
        }
        if handle.owns_runtime {
            self.profiles.stop(&handle.profile_id).ok();
        }
    }

    fn mark_needs(&self, runtime: &mut WatchRuntime, code: &str, message: &str) {
        runtime.state.phase = WatchPhase::NeedsAttention;
        runtime.state.last_error = message.chars().take(500).collect();
        runtime.state.updated_at_ms = crate::runtime::model::now_millis();
        let _ = self.store.save(&runtime.state);
        self.events.publish(WatchEventPayload::NeedsAttention {
            task_id: runtime.state.task_id.clone(),
            watcher_id: runtime.state.watcher_id.clone(),
            code: code.to_string(),
            message: message.chars().take(500).collect(),
        });
    }
}

fn same_page(left: &str, right: &str) -> bool {
    let normalize = |value: &str| {
        value
            .split('#')
            .next()
            .unwrap_or(value)
            .trim_end_matches('/')
            .to_string()
    };
    !left.is_empty() && normalize(left) == normalize(right)
}

#[allow(dead_code)]
fn task_is_watchable(task: &TaskDefinition) -> bool {
    !task.watches.is_empty() && (task.workflow_id.is_some() || task.recording_id.is_some())
}

#[allow(dead_code)]
fn watcher_id(task: &TaskDefinition, watch: &WatchTrigger) -> String {
    watcher_id_for(&task.id, watch)
}

fn profile_unavailable(profile_id: &str) -> KeresError {
    KeresError::new(
        "PROFILE_UNAVAILABLE",
        ErrorCategory::Profile,
        format!("the profile {profile_id} is not running"),
    )
}

fn filter_matches(filter: &WatchFilter, text: &str) -> bool {
    let haystack = if filter.case_sensitive {
        text.to_string()
    } else {
        text.to_lowercase()
    };
    if let Some(contains) = filter.contains.as_ref() {
        let needle = if filter.case_sensitive {
            contains.clone()
        } else {
            contains.to_lowercase()
        };
        if !haystack.contains(&needle) {
            return false;
        }
    }
    if let Some(pattern) = filter.regex.as_ref() {
        let candidate = format!(
            "(?{}){}",
            if filter.case_sensitive { "" } else { "i" },
            pattern
        );
        let Ok(regex) = regex::Regex::new(&candidate) else {
            return false;
        };
        if !regex.is_match(text) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(event: WatchEventKind) -> WatchTrigger {
        WatchTrigger {
            watcher_id: "watch_1".into(),
            profile_id: "profile_1".into(),
            page_url: "https://example.com/feed".into(),
            target: crate::watch::model::WatchTarget {
                selector: "#feed".into(),
                locator: None,
                frame_selector: None,
            },
            event,
            filter: None,
            cooldown_ms: 1_500,
            alert_include_text: true,
            health: crate::watch::model::WatchHealth::default(),
            attribute: "class".into(),
            item_key_attribute: "href".into(),
            open_mode: WatchOpenMode::SameTab,
            item_selector: None,
            list_edge: crate::watch::model::WatchListEdge::Any,
            ignore_scroll_ms: 0,
            fields: Vec::new(),
        }
    }

    fn runtime(watch: WatchTrigger, old: Vec<SnapshotItem>, ready: bool) -> WatchRuntime {
        let state = WatchState::new("task_1", &watch);
        WatchRuntime {
            handle: TargetHandle {
                profile_id: "profile_1".into(),
                session_id: "s1".into(),
                page_id: "p1".into(),
                owns_session: false,
                owns_page: false,
                owns_runtime: false,
            },
            state,
            watches: vec![watch],
            pending: VecDeque::new(),
            seen: HashMap::new(),
            history: VecDeque::new(),
            last_emit: HashMap::new(),
            last_change_ms: 0,
            last_reload_ms: 0,
            reload_started_ms: 0,
            reload_installed: false,
            reload_retry_at: 0,
            last_install_check: 0,
            paused_by_run: false,
            last_pending_emitted: 0,
            snapshot_ready: ready,
            snapshot: HashMap::from([(
                "watch_1".to_string(),
                SnapshotRule {
                    page_fields: HashMap::new(),
                    items: old,
                    text: String::new(),
                    visible: true,
                    found: true,
                },
            )]),
        }
    }

    #[test]
    fn reload_diff_emits_only_real_new_items() {
        let watch = watch(WatchEventKind::ChildAdded);
        let old = vec![SnapshotItem {
            key: "/one".into(),
            text: "First".into(),
            href: "/one".into(),
            fields: HashMap::new(),
        }];
        let runtime = runtime(watch, old, true);
        let next = HashMap::from([(
            "watch_1".to_string(),
            SnapshotRule {
                page_fields: HashMap::new(),
                items: vec![
                    SnapshotItem {
                        key: "/one".into(),
                        text: "First".into(),
                        href: "/one".into(),
                        fields: HashMap::new(),
                    },
                    SnapshotItem {
                        key: "/two".into(),
                        text: "Second".into(),
                        href: "/two".into(),
                        fields: HashMap::new(),
                    },
                ],
                text: String::new(),
                visible: true,
                found: true,
            },
        )]);
        let events = WatchManager::snapshot_events(&runtime, &next);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].key, "/two");
        assert_eq!(events[0].text, "Second");
    }

    #[test]
    fn reload_diff_events_keep_page_fields() {
        let watch = watch(WatchEventKind::ChildAdded);
        let old = vec![SnapshotItem {
            key: "/one".into(),
            text: "First".into(),
            href: "/one".into(),
            fields: HashMap::new(),
        }];
        let runtime = runtime(watch, old.clone(), true);
        let next = HashMap::from([(
            "watch_1".to_string(),
            SnapshotRule {
                page_fields: HashMap::from([("front_badge".to_string(), "live".to_string())]),
                items: vec![
                    old[0].clone(),
                    SnapshotItem {
                        key: "/two".into(),
                        text: "Second".into(),
                        href: "/two".into(),
                        fields: HashMap::new(),
                    },
                ],
                text: String::new(),
                visible: true,
                found: true,
            },
        )]);
        let events = WatchManager::snapshot_events(&runtime, &next);
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].page_fields.get("front_badge").map(String::as_str),
            Some("live")
        );
    }

    #[test]
    fn reload_diff_falls_back_to_href_when_keys_are_empty() {
        let watch = watch(WatchEventKind::ChildAdded);
        let old = vec![SnapshotItem {
            key: String::new(),
            text: "First".into(),
            href: "/one".into(),
            fields: HashMap::new(),
        }];
        let runtime = runtime(watch, old, true);
        let next = HashMap::from([(
            "watch_1".to_string(),
            SnapshotRule {
                page_fields: HashMap::new(),
                items: vec![
                    SnapshotItem {
                        key: String::new(),
                        text: "First".into(),
                        href: "/one".into(),
                        fields: HashMap::new(),
                    },
                    SnapshotItem {
                        key: String::new(),
                        text: "Second".into(),
                        href: "/two".into(),
                        fields: HashMap::new(),
                    },
                ],
                text: String::new(),
                visible: true,
                found: true,
            },
        )]);
        let events = WatchManager::snapshot_events(&runtime, &next);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].href, "/two");
    }

    #[test]
    fn reload_diff_does_not_duplicate_when_only_the_key_changes() {
        let watch = watch(WatchEventKind::ChildAdded);
        let old = vec![SnapshotItem {
            key: "old_key".into(),
            text: "Same item".into(),
            href: "/same".into(),
            fields: HashMap::new(),
        }];
        let runtime = runtime(watch, old, true);
        let next = HashMap::from([(
            "watch_1".to_string(),
            SnapshotRule {
                page_fields: HashMap::new(),
                items: vec![SnapshotItem {
                    key: "new_key".into(),
                    text: "Same item".into(),
                    href: "/same".into(),
                    fields: HashMap::new(),
                }],
                text: String::new(),
                visible: true,
                found: true,
            },
        )]);
        assert!(WatchManager::snapshot_events(&runtime, &next).is_empty());
    }

    #[test]
    fn first_snapshot_never_emits_existing_items() {
        let watch = watch(WatchEventKind::ChildAdded);
        let runtime = runtime(watch, Vec::new(), false);
        let next = HashMap::from([(
            "watch_1".to_string(),
            SnapshotRule {
                page_fields: HashMap::new(),
                items: vec![SnapshotItem {
                    key: "/one".into(),
                    text: "First".into(),
                    href: "/one".into(),
                    fields: HashMap::new(),
                }],
                text: String::new(),
                visible: true,
                found: true,
            },
        )]);
        assert!(WatchManager::snapshot_events(&runtime, &next).is_empty());
    }
}
