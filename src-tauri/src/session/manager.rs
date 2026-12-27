//! Session Manager (Stage 9).
//!
//! Owns active sessions and pages. Engine-agnostic: it talks to the browser
//! through the [`BrowserSession`] protocol adapters and never depends on CDP or
//! BiDi directly. Responsibilities:
//!
//! - create / look up / close sessions,
//! - one active session per running runtime (BiDi binds a session to its
//!   WebSocket; multiple sessions per runtime arrive with Playwright-style
//!   contexts, Stage 12),
//! - page lifecycle (create / close / list) with Keres-level page ids,
//! - ownership + permission enforcement per operation,
//! - session events on `session://event`,
//! - crash/stop handling: a runtime that stops closes its sessions; a runtime
//!   that crashes marks them Interrupted → Failed (no silent auto-restore).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use crate::auth::AuthManager;

use crate::engines::protocol::protocol_for;
use crate::engines::protocol::session_for;
use crate::engines::protocol::AutomationSession;
use crate::errors::KeresError;
use crate::runtime::events::RuntimeEvent;
use crate::runtime::manager::RuntimeManager;
use crate::runtime::model::{now_millis, Engine};
use crate::runtime::state::RuntimeState;
use crate::session::events::{SessionEvent, SessionEventBus};
use crate::session::model::{
    allocate_page_id, allocate_session_id, PageModel, PageState, SessionCapabilities,
    SessionDescriptor, SessionModel, SessionOwner, SessionPermission, SessionPermissions,
    SessionState,
};

/// The default session quota lives in `ResourceLimits::default()`
/// (`max_concurrent_sessions`, Stage 15); the session manager reads the limit
/// from its runtime manager so it stays validated with every other quota.
/// Hard ceiling for the protocol handshake inside `create_session`. Every
/// layer below has its own timeouts, but this guarantees a stuck handshake
/// can never wedge a caller (gateway/MCP/IPC) without an answer.
const SESSION_CONNECT_CEILING: std::time::Duration = std::time::Duration::from_secs(45);

#[cfg(test)]
fn session_connect_ceiling() -> std::time::Duration {
    // Env-gated LIVE checks (KERES_TEST_AGENT_LIVE=1, KERES_TEST_TASK_LIVE=1)
    // drive a REAL browser from test builds; they need the production ceiling,
    // not the hermetic 200 ms stub that keeps fake-session tests fast.
    if std::env::var_os("KERES_TEST_AGENT_LIVE").is_some()
        || std::env::var_os("KERES_TEST_REAL_AGENTS").is_some()
        || std::env::var_os("KERES_TEST_TASK_LIVE").is_some()
    {
        return SESSION_CONNECT_CEILING;
    }
    std::time::Duration::from_millis(200)
}

#[cfg(not(test))]
fn session_connect_ceiling() -> std::time::Duration {
    SESSION_CONNECT_CEILING
}

/// The engine + permissions a ready session exposes to the Automation Manager
/// (Stage 10). Kept separate from the protocol connection.
pub struct AutomationContext {
    pub engine: Engine,
    pub permissions: SessionPermissions,
}

/// Produces the protocol session for an engine/endpoint. Injected so the
/// manager is testable without a real browser; production uses [`session_for`].
/// The produced session is both a [`BrowserSession`] and an automation backend
/// (Stage 10) so the same live connection serves both layers.
pub type SessionFactory = std::sync::Arc<
    dyn Fn(
            Engine,
            &crate::runtime::model::RuntimeEndpoint,
        ) -> Result<Box<dyn AutomationSession>, KeresError>
        + Send
        + Sync,
>;

/// One live session: the authoritative model plus its protocol connection.
pub(crate) struct SessionEntry {
    pub session_id: String,
    pub runtime_id: String,
    pub engine: Engine,
    pub model: Mutex<SessionModel>,
    pub browser: Mutex<Box<dyn AutomationSession>>,
    close_requested: AtomicBool,
}

pub struct SessionManager {
    runtime: Arc<RuntimeManager>,
    events: Arc<SessionEventBus>,
    sessions: Mutex<HashMap<String, Arc<SessionEntry>>>,
    create_lock: Mutex<()>,
    factory: SessionFactory,
    runtime_monitor_armed: Mutex<bool>,
    /// Suspension enforcement (ADR-041 D2g): no new sessions on a blocked
    /// machine — driving needs a session, and sessions start here (MCP
    /// included). Same `set_auth_gate` precedent as Composio; `None` only
    /// in tests, production always wires it.
    auth_gate: RwLock<Option<Arc<AuthManager>>>,
}

impl SessionManager {
    pub fn new(runtime: Arc<RuntimeManager>, events: Arc<SessionEventBus>) -> Arc<Self> {
        Self::with_factory(runtime, events, std::sync::Arc::new(session_for))
    }

    /// The session event bus, for interface layers that fan events out
    /// (Tauri emit, the Stage 12 gateway pump).
    pub fn events(&self) -> Arc<SessionEventBus> {
        Arc::clone(&self.events)
    }

    /// Constructor with an injectable protocol-session factory (tests).
    pub fn with_factory(
        runtime: Arc<RuntimeManager>,
        events: Arc<SessionEventBus>,
        factory: SessionFactory,
    ) -> Arc<Self> {
        Arc::new(Self {
            runtime,
            events,
            sessions: Mutex::new(HashMap::new()),
            create_lock: Mutex::new(()),
            factory,
            runtime_monitor_armed: Mutex::new(false),
            auth_gate: RwLock::new(None),
        })
    }

    /// Installs suspension enforcement. Called once during startup,
    /// desktop and CLI.
    pub fn set_auth_gate(&self, auth: Arc<AuthManager>) {
        if let Ok(mut gate) = self.auth_gate.write() {
            *gate = Some(auth);
        }
    }

    fn deny_if_suspended(&self) -> Result<(), KeresError> {
        if let Some(auth) = self.auth_gate.read().ok().and_then(|gate| gate.clone()) {
            auth.deny_if_suspended()?;
        }
        Ok(())
    }

    /// Subscribes to runtime lifecycle events so sessions are invalidated when
    /// their runtime stops or crashes. Must be called once after construction.
    pub fn arm_runtime_monitor(self: &Arc<Self>) {
        let mut armed = self
            .runtime_monitor_armed
            .lock()
            .expect("session monitor lock poisoned");
        if *armed {
            return;
        }
        *armed = true;
        let events = self.runtime.events();
        let manager = Arc::clone(self);
        events.subscribe(Box::new(move |event: &RuntimeEvent| {
            manager.on_runtime_event(event);
        }));
    }

    // --- session lifecycle -------------------------------------------------

    pub fn create_session(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
    ) -> Result<SessionDescriptor, KeresError> {
        let permissions = SessionPermissions::for_owner(&owner);
        self.create_session_with_permissions(runtime_id, owner, permissions)
    }

    /// Creates a session with explicit permissions instead of owner defaults.
    ///
    /// Used by the MCP layer (Stage 11): an MCP connection owns its sessions as
    /// [`SessionOwner::ApiClient`], whose defaults are observation-only, but the
    /// user explicitly granted an access preset in Settings. The override is a
    /// user-authorized policy, never a silent escalation (AGENTS.md §19/§51).
    pub fn create_session_with_permissions(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
        permissions: SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError> {
        self.deny_if_suspended()?;
        // Serialize session creation without holding the registry lock across
        // model locks or callbacks. One active session per runtime is checked
        // below; concurrent create calls are rare and this keeps the check
        // race-free without a lock-order hazard.
        let _create_guard = self
            .create_lock
            .lock()
            .expect("session create lock poisoned");
        // The runtime must exist, be running, and expose an endpoint.
        let runtime = self
            .runtime
            .get_runtime(runtime_id)
            .map_err(|_| KeresError::runtime_unavailable(runtime_id))?;
        if runtime.state != RuntimeState::Running {
            return Err(KeresError::runtime_unavailable(runtime_id));
        }
        let endpoint = self
            .runtime
            .get_runtime_endpoint(runtime_id)
            .map_err(|_| KeresError::runtime_unavailable(runtime_id))?;

        // Connect the protocol session before touching the registry. The
        // handshake runs on a worker thread with a hard ceiling so a wedged
        // browser endpoint surfaces as a structured error, not a silent hang.
        let engine = runtime.engine;
        let connect_result = {
            let factory = std::sync::Arc::clone(&self.factory);
            let (tx, rx) = std::sync::mpsc::channel();
            let handle = std::thread::Builder::new()
                .name("session-connect".to_string())
                .spawn(move || {
                    let _ = tx.send(factory(engine, &endpoint));
                })
                .map_err(|_| KeresError::session_start_failed("failed to spawn connect worker"))?;
            drop(handle);
            match rx.recv_timeout(session_connect_ceiling()) {
                Ok(result) => result,
                Err(_) => {
                    log::error!(
                        "session for runtime {runtime_id} exceeded the {SESSION_CONNECT_CEILING:?} connect ceiling"
                    );
                    Err(KeresError::session_start_failed(
                        "the automation handshake exceeded its time ceiling",
                    ))
                }
            }
        };
        let browser = connect_result.map_err(|error| {
            log::error!(
                "session for runtime {runtime_id} failed to connect: {}",
                error.message
            );
            KeresError::session_start_failed(error.message)
        })?;

        // Snapshot entries under the registry lock, then inspect each model
        // outside it. Never hold the registry lock while locking a session
        // model: event forwarders and callbacks legitimately lock models.
        let existing: Vec<Arc<SessionEntry>> = {
            let sessions = self
                .sessions
                .lock()
                .expect("session registry lock poisoned");
            sessions.values().cloned().collect()
        };
        let active_for_runtime = existing.iter().any(|entry| {
            entry.runtime_id == runtime_id && is_active(&entry.model.lock().unwrap().state)
        });
        if active_for_runtime {
            drop(browser);
            return Err(KeresError::session_already_exists(runtime_id));
        }
        let active_count = existing
            .iter()
            .filter(|entry| is_active(&entry.model.lock().unwrap().state))
            .count();
        // Stage 15: the session quota moved from a bare constant into the typed
        // `ResourceLimits`, so it is validated and owned with every other quota.
        let max_sessions = self.runtime.limits().max_concurrent_sessions;
        if active_count >= max_sessions {
            drop(browser);
            return Err(KeresError::session_limit_reached(max_sessions));
        }

        let session_id = allocate_session_id();
        let capabilities = SessionCapabilities::for_engine(runtime.engine);
        let now = now_millis();
        let owner_snapshot = owner.clone();
        let model = SessionModel {
            session_id: session_id.clone(),
            runtime_id: runtime_id.to_string(),
            profile_id: runtime.profile_id.clone(),
            engine: runtime.engine,
            state: SessionState::Ready,
            owner,
            permissions,
            capabilities,
            pages: Vec::new(),
            created_at_ms: now,
            started_at_ms: Some(now),
            last_activity_at_ms: now,
        };
        let entry = Arc::new(SessionEntry {
            session_id: session_id.clone(),
            runtime_id: runtime_id.to_string(),
            engine: runtime.engine,
            model: Mutex::new(model),
            browser: Mutex::new(browser),
            close_requested: AtomicBool::new(false),
        });
        {
            let mut sessions = self
                .sessions
                .lock()
                .expect("session registry lock poisoned");
            // Drop any stale failed/closed entries for this runtime so the map
            // stays clean across runtime restarts (a restarted runtime keeps
            // its runtime id).
            sessions.retain(|_, entry| entry.runtime_id != runtime_id);
            sessions.insert(session_id.clone(), Arc::clone(&entry));
        }

        // Compute every event field before publishing: event subscribers may
        // re-enter SessionManager and locking the model across publish is a
        // self-deadlock (McpCapture looks up the session on SessionCreated).
        self.events.publish(SessionEvent::SessionCreated {
            session_id: session_id.clone(),
            runtime_id: runtime_id.to_string(),
            engine: runtime.engine,
            owner: owner_snapshot,
        });
        self.events.publish(SessionEvent::SessionReady {
            session_id: session_id.clone(),
        });
        self.spawn_event_forwarder(Arc::clone(&entry));
        log::info!(
            "session {} created for runtime {} (engine: {})",
            session_id,
            runtime_id,
            runtime.engine
        );
        let descriptor = entry.model.lock().unwrap().descriptor();
        Ok(descriptor)
    }

    pub fn get_session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        let entry = self.entry(session_id)?;
        let descriptor = entry.model.lock().unwrap().descriptor();
        Ok(descriptor)
    }

    pub fn list_sessions(&self) -> Vec<SessionDescriptor> {
        // Clone the entries under the registry lock and release it before
        // locking models. Otherwise a model waiter (for example a session
        // creation publishing to a re-entrant subscriber) can hold models
        // while list_sessions holds the registry, freezing every later call.
        let entries: Vec<Arc<SessionEntry>> = {
            let sessions = self
                .sessions
                .lock()
                .expect("session registry lock poisoned");
            sessions.values().cloned().collect()
        };
        let mut descriptors: Vec<SessionDescriptor> = entries
            .iter()
            .map(|entry| entry.model.lock().unwrap().descriptor())
            .collect();
        descriptors.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        descriptors
    }

    // --- automation access (Stage 10) --------------------------------------

    /// The engine + permissions of a ready session, used by the Automation
    /// Manager to enforce ownership, permission, and capability checks.
    pub fn automation_context(&self, session_id: &str) -> Result<AutomationContext, KeresError> {
        let entry = self.entry(session_id)?;
        let model = entry.model.lock().unwrap();
        ensure_ready(&model)?;
        Ok(AutomationContext {
            engine: model.engine,
            permissions: model.permissions.clone(),
        })
    }

    /// Resolves a Keres page id to its native protocol id (CDP target id /
    /// BiDi context id) after validating the session and page ownership.
    pub fn resolve_native_page(
        &self,
        session_id: &str,
        page_id: &str,
    ) -> Result<String, KeresError> {
        let entry = self.entry(session_id)?;
        let model = entry.model.lock().unwrap();
        ensure_ready(&model)?;
        let native_id = model
            .pages
            .iter()
            .find(|page| page.page_id == page_id)
            .map(|page| page.native_id.clone())
            .ok_or_else(|| KeresError::page_not_found(page_id))?;
        Ok(native_id)
    }

    /// Runs `f` against the session's live automation backend. All protocol
    /// traffic is serialized through this lock, preserving the one-command-at-a-
    /// time contract both protocols require.
    pub fn with_backend<R>(
        &self,
        session_id: &str,
        f: impl FnOnce(&mut Box<dyn AutomationSession>) -> Result<R, KeresError>,
    ) -> Result<R, KeresError> {
        let entry = self.entry(session_id)?;
        let mut browser = entry.browser.lock().expect("session browser lock poisoned");
        f(&mut browser)
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), KeresError> {
        let entry = self
            .sessions
            .lock()
            .expect("session registry lock poisoned")
            .get(session_id)
            .cloned()
            .ok_or_else(|| KeresError::session_not_found(session_id))?;

        if entry.close_requested.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        {
            let model = entry.model.lock().unwrap();
            match model.state {
                SessionState::Closed | SessionState::Failed => {
                    return Err(KeresError::session_already_closed(session_id));
                }
                _ => {}
            }
        }

        self.events.publish(SessionEvent::SessionClosing {
            session_id: session_id.to_string(),
        });
        // Close the protocol connection (a BiDi session ends when its
        // WebSocket closes).
        entry.browser.lock().unwrap().close();

        let mut model = entry.model.lock().unwrap();
        for page in &mut model.pages {
            page.state = PageState::Closed;
        }
        model.state = SessionState::Closed;
        model.touch();
        drop(model);

        self.sessions
            .lock()
            .expect("session registry lock poisoned")
            .remove(session_id);
        self.events.publish(SessionEvent::SessionClosed {
            session_id: session_id.to_string(),
        });
        log::info!("session {session_id} closed");
        Ok(())
    }

    // --- pages -------------------------------------------------------------

    pub fn list_pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError> {
        let entry = self.entry(session_id)?;
        {
            let model = entry.model.lock().unwrap();
            ensure_ready(&model)?;
            ensure_permission(&model, SessionPermission::PageList)?;
        }
        self.sync_pages(&entry)
    }

    pub fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError> {
        self.deny_if_suspended()?;
        let entry = self.entry(session_id)?;
        {
            let mut model = entry.model.lock().unwrap();
            ensure_ready(&model)?;
            ensure_permission(&model, SessionPermission::PageCreate)?;
            model.state = SessionState::Active;
            model.touch();
        }
        self.events.publish(SessionEvent::SessionActive {
            session_id: session_id.to_string(),
        });
        let native = entry
            .browser
            .lock()
            .unwrap()
            .create_page()
            .inspect_err(|error| {
                // A failed tab mutation must not fail the session: the other
                // tabs stay usable, and the caller reports the failure honestly.
                // (Observed live: a restart closing an already-vanished churn tab
                // killed the whole session, turning every later step into
                // SESSION_INTERRUPTED.) Only a crashed runtime kills sessions.
                log::warn!(
                    "session {} create page failed ({}); session stays alive",
                    entry.session_id,
                    error.message
                );
            })?;
        let page = PageModel {
            page_id: allocate_page_id(),
            session_id: session_id.to_string(),
            native_id: native.native_id,
            url: native.url,
            title: native.title,
            state: PageState::Created,
            created_at_ms: now_millis(),
        };
        let mut model = entry.model.lock().unwrap();
        // create_page is the one push path that cannot assume freshness: a
        // lifecycle event for the same native can win the race and register
        // the tab first. Deduplicate — two page ids over one native sends
        // later steps at a destroyed duplicate ("context not found").
        let created_native = page.native_id.clone();
        if let Some(existing) = model
            .pages
            .iter()
            .find(|known| known.native_id == created_native)
            .cloned()
        {
            log::info!(
                "session {} create page: native {} already tracked as {}; reusing",
                entry.session_id,
                existing.native_id,
                existing.page_id
            );
            return Ok(existing);
        }
        model.pages.push(page.clone());
        model.touch();
        drop(model);
        self.events.publish(SessionEvent::PageCreated {
            session_id: session_id.to_string(),
            page: page.clone(),
        });
        Ok(page)
    }

    pub fn close_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        let entry = self.entry(session_id)?;
        let native_id = {
            let model = entry.model.lock().unwrap();
            ensure_ready(&model)?;
            ensure_permission(&model, SessionPermission::PageClose)?;
            let page = model
                .pages
                .iter()
                .find(|page| page.page_id == page_id)
                .ok_or_else(|| KeresError::page_not_found(page_id))?;
            page.native_id.clone()
        };
        // Closing is advisory: a tab that is already gone (churn) must not
        // take the session down with it — see create_page above. The error
        // still reaches the caller; the tab leaves the model either way.
        entry
            .browser
            .lock()
            .unwrap()
            .close_page(&native_id)
            .inspect_err(|error| {
                log::warn!(
                    "session {} close page failed ({}); session stays alive",
                    entry.session_id,
                    error.message
                );
            })?;
        let mut model = entry.model.lock().unwrap();
        model.pages.retain(|page| page.page_id != page_id);
        model.touch();
        drop(model);
        self.events.publish(SessionEvent::PageClosed {
            session_id: session_id.to_string(),
            page_id: page_id.to_string(),
        });
        Ok(())
    }

    pub fn activate_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        let entry = self.entry(session_id)?;
        let native_id = {
            let model = entry.model.lock().unwrap();
            ensure_ready(&model)?;
            ensure_permission(&model, SessionPermission::PageList)?;
            let page = model
                .pages
                .iter()
                .find(|page| page.page_id == page_id)
                .ok_or_else(|| KeresError::page_not_found(page_id))?;
            page.native_id.clone()
        };
        // Activation is a courtesy (bring the working tab forward), never a
        // reason to kill the session — see create_page above.
        entry
            .browser
            .lock()
            .unwrap()
            .activate_page(&native_id)
            .inspect_err(|error| {
                log::warn!(
                    "session {} activate page failed ({}); session stays alive",
                    entry.session_id,
                    error.message
                );
            })?;
        Ok(())
    }

    // --- lifecycle helpers -------------------------------------------------

    /// Refreshes the page list from the browser and reconciles the model, so
    /// tabs the browser opened on its own become tracked pages. Removal of
    /// closed tabs belongs to explicit close_page and destroyed-context
    /// lifecycle events (see below), never to the census itself.
    ///
    /// Reconciliation only ADDS and UPDATES, never drops: a census that
    /// transiently misses a live tab (target-list flap mid-navigation,
    /// Gecko startup churn) must not delete it — the next census re-adding
    /// it under a FRESH page id orphans every in-flight reference and sends
    /// later steps at the wrong tab (observed live: replay ops landing on a
    /// blank stray tab after a flap). Removal belongs to the precise paths:
    /// explicit close_page and destroyed-context lifecycle events.
    ///
    /// A failed census NEVER fails the session: tab churn (fresh-profile
    /// startup bursts, tabs opening/closing mid-list) and transient protocol
    /// blips make listing flaky — especially BiDi getTree — and killing a
    /// healthy session over a stale page list turned every later operation
    /// into SESSION_INTERRUPTED. Callers keep working on the last known
    /// pages; a truly dead browser surfaces honestly at the next operation
    /// (connect failure) and through the runtime monitors.
    fn sync_pages(&self, entry: &Arc<SessionEntry>) -> Result<Vec<PageModel>, KeresError> {
        let native_pages = match entry.browser.lock().unwrap().list_pages() {
            Ok(pages) => pages,
            Err(error) => {
                log::warn!(
                    "session {} page sync failed ({}); keeping last known pages",
                    entry.session_id,
                    error.message
                );
                let model = entry.model.lock().unwrap();
                return Ok(model.pages.clone());
            }
        };
        let mut model = entry.model.lock().unwrap();
        for native in &native_pages {
            if let Some(page) = model
                .pages
                .iter_mut()
                .find(|page| page.native_id == native.native_id)
            {
                page.url = native.url.clone();
                page.title = native.title.clone();
                page.state = PageState::Ready;
            } else {
                let session_id = model.session_id.clone();
                model.pages.push(PageModel {
                    page_id: allocate_page_id(),
                    session_id,
                    native_id: native.native_id.clone(),
                    url: native.url.clone(),
                    title: native.title.clone(),
                    state: PageState::Ready,
                    created_at_ms: now_millis(),
                });
            }
        }
        // Prune tabs the user closed in the browser: without this, dead
        // targets linger in the session forever and every consumer that
        // walks list_pages (notably the human recorder's listen/drain loop)
        // reports a permanent "can't attach" issue for a tab that no longer
        // exists. Only prunes on a successful native listing (a failed sync
        // keeps last-known pages above) and never touches entries that have
        // no native id yet (freshly created, not yet synced).
        let live: std::collections::HashSet<&str> = native_pages
            .iter()
            .map(|native| native.native_id.as_str())
            .collect();
        let before = model.pages.len();
        let session_id = model.session_id.clone();
        model.pages.retain(|page| {
            if page.native_id.is_empty() || live.contains(page.native_id.as_str()) {
                return true;
            }
            log::info!(
                "session {session_id} dropping closed tab {} (native {})",
                page.page_id,
                page.native_id
            );
            false
        });
        if model.pages.len() != before {
            model.touch();
        }
        model.touch();
        Ok(model.pages.clone())
    }

    fn entry(&self, session_id: &str) -> Result<Arc<SessionEntry>, KeresError> {
        self.sessions
            .lock()
            .expect("session registry lock poisoned")
            .get(session_id)
            .cloned()
            .ok_or_else(|| KeresError::session_not_found(session_id))
    }

    /// Marks the session failed after the browser runtime itself died
    /// (crashed/stopped). Tab-level operation failures (create/close/
    /// activate/list) never come here — they are reported to the caller
    /// while the session stays alive, because killing a healthy session
    /// over one bad tab turned every later step into SESSION_INTERRUPTED.
    fn mark_failed(&self, entry: &Arc<SessionEntry>, reason: &str) {
        {
            let mut model = entry.model.lock().unwrap();
            if matches!(model.state, SessionState::Closed | SessionState::Failed) {
                return;
            }
            model.state = SessionState::Interrupted;
        }
        self.events.publish(SessionEvent::SessionInterrupted {
            session_id: entry.session_id.clone(),
            reason: reason.to_string(),
        });
        {
            let mut model = entry.model.lock().unwrap();
            if matches!(model.state, SessionState::Closed | SessionState::Failed) {
                return;
            }
            for page in &mut model.pages {
                page.state = PageState::Closed;
            }
            model.state = SessionState::Failed;
            model.touch();
        }
        self.events.publish(SessionEvent::SessionFailed {
            session_id: entry.session_id.clone(),
            code: Some("SESSION_INTERRUPTED".to_string()),
        });
    }

    fn on_runtime_event(&self, event: &RuntimeEvent) {
        match event {
            RuntimeEvent::RuntimeStopped { runtime_id }
            | RuntimeEvent::RuntimeFailed { runtime_id } => {
                let sessions: Vec<String> = self
                    .sessions
                    .lock()
                    .expect("session registry lock poisoned")
                    .iter()
                    .filter(|(_, entry)| entry.runtime_id == *runtime_id)
                    .map(|(id, _)| id.clone())
                    .collect();
                for session_id in sessions {
                    if let Err(error) = self.close_session(&session_id) {
                        log::debug!(
                            "session {session_id} close during runtime stop: {}",
                            error.message
                        );
                    }
                }
            }
            RuntimeEvent::RuntimeCrashed { runtime_id } => {
                let entries: Vec<Arc<SessionEntry>> = self
                    .sessions
                    .lock()
                    .expect("session registry lock poisoned")
                    .iter()
                    .filter(|(_, entry)| entry.runtime_id == *runtime_id)
                    .map(|(_, entry)| entry.clone())
                    .collect();
                for entry in entries {
                    self.mark_failed(&entry, "the browser runtime crashed");
                }
            }
            _ => {}
        }
    }

    /// Closes every session. Called at application shutdown before or after the
    /// runtime manager stops runtimes (both paths are safe and idempotent).
    pub fn shutdown_all(&self) {
        let session_ids: Vec<String> = self
            .sessions
            .lock()
            .expect("session registry lock poisoned")
            .keys()
            .cloned()
            .collect();
        for session_id in session_ids {
            if let Err(error) = self.close_session(&session_id) {
                log::debug!("session {session_id} shutdown: {}", error.message);
            }
        }
    }

    // --- protocol event forwarding ----------------------------------------

    fn spawn_event_forwarder(&self, entry: Arc<SessionEntry>) {
        let events_rx = entry.browser.lock().unwrap().subscribe_events();
        let adapter = crate::engines::protocol::adapter_for(entry.engine);
        // Camoufox is a Gecko-family engine served by the same BiDi adapter,
        // so the invariant is protocol-level, not exact-engine equality.
        debug_assert_eq!(adapter.protocol(), protocol_for(entry.engine));
        let translator = adapter.event_translator();
        let bus = Arc::clone(&self.events);
        let session_id = entry.session_id.clone();
        let runtime_id = entry.runtime_id.clone();
        let engine = entry.engine;
        std::thread::Builder::new()
            .name(format!("session-events-{session_id}"))
            .spawn(move || {
                let mut rx = events_rx;
                loop {
                    match rx.blocking_recv() {
                        Ok(value) => {
                            if let Some(browser_event) = translator.translate(&runtime_id, &value) {
                                bus.publish(SessionEvent::BrowserEvent {
                                    session_id: session_id.clone(),
                                    runtime_id: runtime_id.clone(),
                                    kind: browser_event.kind,
                                    data: browser_event.data,
                                });
                            }
                            update_pages_from_event(&entry, &session_id, engine, &value, &bus);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            })
            .expect("failed to spawn session event forwarder");
    }
}

// --- helpers ----------------------------------------------------------------

fn is_active(state: &SessionState) -> bool {
    !matches!(state, SessionState::Closed | SessionState::Failed)
}

fn ensure_ready(model: &SessionModel) -> Result<(), KeresError> {
    match model.state {
        SessionState::Ready | SessionState::Active | SessionState::Idle => Ok(()),
        // A session that reached `Failed` died unexpectedly (runtime crash or a
        // browser operation failure), not through a user close. Reporting the
        // interruption is more honest than "already closed".
        SessionState::Interrupted | SessionState::Recovering | SessionState::Failed => {
            Err(KeresError::session_interrupted(&model.session_id))
        }
        SessionState::Closed => Err(KeresError::session_already_closed(&model.session_id)),
        _ => Err(KeresError::session_not_ready(&model.session_id)),
    }
}

fn ensure_permission(
    model: &SessionModel,
    permission: SessionPermission,
) -> Result<(), KeresError> {
    if model.permissions.allows(permission) {
        Ok(())
    } else {
        Err(KeresError::session_permission_denied(
            owner_label(&model.owner),
            permission_label(permission),
        ))
    }
}

fn owner_label(owner: &SessionOwner) -> String {
    match owner {
        SessionOwner::User { id } => format!("user({})", id.as_deref().unwrap_or("local")),
        SessionOwner::Agent { id } => format!("agent({id})"),
        SessionOwner::Task { id } => format!("task({id})"),
        SessionOwner::System => "system".to_string(),
        SessionOwner::ApiClient { id } => format!("api_client({id})"),
    }
}

fn permission_label(permission: SessionPermission) -> &'static str {
    match permission {
        SessionPermission::SessionRead => "read the session",
        SessionPermission::SessionControl => "control the session",
        SessionPermission::PageList => "list pages",
        SessionPermission::PageCreate => "create pages",
        SessionPermission::PageClose => "close pages",
        SessionPermission::AutomationNavigate => "navigate the browser",
        SessionPermission::AutomationInput => "send browser input",
        SessionPermission::AutomationScreenshot => "take screenshots",
        SessionPermission::AutomationSnapshot => "capture page snapshots",
        SessionPermission::AutomationEvaluate => "evaluate scripts",
        SessionPermission::AutomationCookies => "access cookies",
        SessionPermission::AutomationStorage => "access storage",
        SessionPermission::AutomationDownloads => "access downloads",
        SessionPermission::AutomationNetworkObserve => "observe network activity",
        SessionPermission::AutomationNetworkBody => "read network response bodies",
        SessionPermission::AutomationFileUpload => "upload files into pages",
        SessionPermission::AutomationNetworkIntercept => "intercept network requests",
    }
}

/// Keeps the model's page registry in sync with protocol lifecycle events so
/// the page list reflects pages the browser opens or closes on its own. Runs on
/// the session's event-forwarder task; never awaits while holding a lock.
fn update_pages_from_event(
    entry: &Arc<SessionEntry>,
    session_id: &str,
    engine: Engine,
    value: &serde_json::Value,
    bus: &SessionEventBus,
) {
    let method = value
        .get("method")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let params = value.get("params").cloned().unwrap_or_default();
    match engine {
        Engine::Chromium => {
            let target_type = params
                .get("targetInfo")
                .and_then(|info| info.get("type"))
                .and_then(|v| v.as_str());
            if target_type.is_some() && target_type != Some("page") {
                return;
            }
            match method {
                "Target.targetCreated" => {
                    let native_id = params
                        .get("targetInfo")
                        .and_then(|info| info.get("targetId"))
                        .and_then(|v| v.as_str());
                    let url = params
                        .get("targetInfo")
                        .and_then(|info| info.get("url"))
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    add_page(entry, session_id, native_id, url, bus);
                }
                "Target.targetDestroyed" => {
                    let native_id = params.get("targetId").and_then(|v| v.as_str());
                    remove_page(entry, session_id, native_id, bus);
                }
                "Target.targetInfoChanged" => {
                    let native_id = params
                        .get("targetInfo")
                        .and_then(|info| info.get("targetId"))
                        .and_then(|v| v.as_str());
                    let url = params
                        .get("targetInfo")
                        .and_then(|info| info.get("url"))
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    let title = params
                        .get("targetInfo")
                        .and_then(|info| info.get("title"))
                        .and_then(|v| v.as_str())
                        .unwrap_or_default();
                    update_page(entry, session_id, native_id, url, title, bus);
                }
                _ => {}
            }
        }
        Engine::Gecko | Engine::Camoufox => match method {
            "browsingContext.contextCreated" => {
                let native_id = params.get("context").and_then(|v| v.as_str());
                let url = params
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                add_page(entry, session_id, native_id, url, bus);
            }
            "browsingContext.contextDestroyed" => {
                let native_id = params.get("context").and_then(|v| v.as_str());
                remove_page(entry, session_id, native_id, bus);
            }
            "browsingContext.navigationStarted"
            | "browsingContext.navigationCommitted"
            | "browsingContext.domContentLoaded"
            | "browsingContext.load" => {
                let native_id = params.get("context").and_then(|v| v.as_str());
                let url = params
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                update_page(entry, session_id, native_id, url, "", bus);
            }
            _ => {}
        },
    }
}

fn add_page(
    entry: &Arc<SessionEntry>,
    session_id: &str,
    native_id: Option<&str>,
    url: &str,
    bus: &SessionEventBus,
) {
    let Some(native_id) = native_id else { return };
    let created = {
        let mut model = entry.model.lock().unwrap();
        if model.pages.iter().any(|page| page.native_id == native_id) {
            return;
        }
        let page = PageModel {
            page_id: allocate_page_id(),
            session_id: session_id.to_string(),
            native_id: native_id.to_string(),
            url: url.to_string(),
            title: String::new(),
            state: PageState::Ready,
            created_at_ms: now_millis(),
        };
        model.pages.push(page.clone());
        model.touch();
        page
    };
    bus.publish(SessionEvent::PageCreated {
        session_id: session_id.to_string(),
        page: created,
    });
}

fn remove_page(
    entry: &Arc<SessionEntry>,
    session_id: &str,
    native_id: Option<&str>,
    bus: &SessionEventBus,
) {
    let Some(native_id) = native_id else { return };
    // Remove EVERY entry over the native: duplicates (create/event races)
    // must not leave a dangling twin pointing at the destroyed context —
    // later steps would address it and die with "context not found".
    let removed = {
        let mut model = entry.model.lock().unwrap();
        let removed: Vec<String> = model
            .pages
            .iter()
            .filter(|page| page.native_id == native_id)
            .map(|page| page.page_id.clone())
            .collect();
        if removed.is_empty() {
            return;
        }
        model.pages.retain(|page| page.native_id != native_id);
        model.touch();
        removed
    };
    for page_id in removed {
        bus.publish(SessionEvent::PageClosed {
            session_id: session_id.to_string(),
            page_id,
        });
    }
}

fn update_page(
    entry: &Arc<SessionEntry>,
    session_id: &str,
    native_id: Option<&str>,
    url: &str,
    title: &str,
    bus: &SessionEventBus,
) {
    let Some(native_id) = native_id else { return };
    let updated = {
        let mut model = entry.model.lock().unwrap();
        let Some(page) = model
            .pages
            .iter_mut()
            .find(|page| page.native_id == native_id)
        else {
            return;
        };
        if !url.is_empty() {
            page.url = url.to_string();
        }
        if !title.is_empty() {
            page.title = title.to_string();
        }
        page.state = PageState::Active;
        let updated = page.clone();
        model.touch();
        updated
    };
    bus.publish(SessionEvent::PageUpdated {
        session_id: session_id.to_string(),
        page: updated,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::events::EventBus;
    use crate::runtime::health::HealthMonitor;
    use crate::runtime::model::RuntimeConfig;
    use crate::runtime::model::RuntimeEndpoint;
    use crate::runtime::process::ManagedProcess;
    use crate::runtime::provider::{ProviderRegistry, RuntimeProvider, SpawnedRuntime};
    use crate::runtime::registry::RuntimeRegistry;
    use crate::runtime::state::RuntimeState;
    use std::time::Duration;

    // --- test double: a provider that yields a running runtime with an endpoint.

    struct TestProvider;

    impl RuntimeProvider for TestProvider {
        fn id(&self) -> &str {
            "test"
        }
        fn family(&self) -> Engine {
            Engine::Chromium
        }
        fn version(&self) -> String {
            "0.0.0-test".to_string()
        }
        fn capabilities(&self) -> crate::runtime::model::RuntimeCapabilities {
            crate::runtime::model::RuntimeCapabilities {
                protocol: "cdp".to_string(),
                ..Default::default()
            }
        }
        fn spawn(&self, _config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
            #[cfg(windows)]
            let mut command = {
                let mut c = std::process::Command::new("cmd");
                c.args(["/C", "ping -n 2147483647 127.0.0.1 > nul"]);
                c
            };
            #[cfg(unix)]
            let mut command = {
                let mut c = std::process::Command::new("sh");
                c.args(["-c", "sleep 2147483647"]);
                c
            };
            let process = ManagedProcess::spawn("test-runtime", &mut command)?;
            Ok(SpawnedRuntime {
                process,
                endpoint: Some(RuntimeEndpoint {
                    protocol: "cdp".to_string(),
                    host: "127.0.0.1".to_string(),
                    port: 1,
                    address: "http://127.0.0.1:1".to_string(),
                }),
            })
        }
    }

    // --- test double: an in-memory protocol session.

    struct FakeSession {
        pages: Arc<Mutex<Vec<crate::engines::protocol::session::NativePage>>>,
        closed: std::sync::atomic::AtomicBool,
    }

    impl FakeSession {
        fn new() -> Self {
            Self {
                pages: Arc::new(Mutex::new(Vec::new())),
                closed: std::sync::atomic::AtomicBool::new(false),
            }
        }

        /// Test double whose native tab list the test can mutate directly —
        /// simulates the user closing a tab in the browser UI itself (which
        /// bypasses `close_page`, so the session model goes stale).
        fn with_pages(
            pages: Arc<Mutex<Vec<crate::engines::protocol::session::NativePage>>>,
        ) -> Self {
            Self {
                pages,
                closed: std::sync::atomic::AtomicBool::new(false),
            }
        }
    }

    impl crate::engines::protocol::BrowserSession for FakeSession {
        fn protocol(&self) -> &'static str {
            "test"
        }
        fn list_pages(
            &self,
        ) -> Result<Vec<crate::engines::protocol::session::NativePage>, KeresError> {
            Ok(self.pages.lock().unwrap().clone())
        }
        fn create_page(&self) -> Result<crate::engines::protocol::session::NativePage, KeresError> {
            let mut pages = self.pages.lock().unwrap();
            let native_id = format!("native_{}", pages.len());
            let page = crate::engines::protocol::session::NativePage {
                native_id: native_id.clone(),
                url: "about:blank".to_string(),
                title: String::new(),
            };
            pages.push(page.clone());
            Ok(page)
        }
        fn close_page(&self, native_id: &str) -> Result<(), KeresError> {
            self.pages
                .lock()
                .unwrap()
                .retain(|p| p.native_id != native_id);
            Ok(())
        }
        fn activate_page(&self, _native_id: &str) -> Result<(), KeresError> {
            Ok(())
        }
        fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<serde_json::Value> {
            let (tx, rx) = tokio::sync::broadcast::channel(16);
            let _ = tx;
            rx
        }
        fn close(&self) {
            self.closed.store(true, Ordering::SeqCst);
        }
    }

    impl crate::engines::protocol::AutomationBackend for FakeSession {
        fn engine(&self) -> Engine {
            Engine::Chromium
        }
    }

    // --- harness.

    fn test_runtime_manager() -> Arc<RuntimeManager> {
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(TestProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            Duration::from_millis(10),
        ));
        RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            crate::runtime::model::ResourceLimits::default(),
        )
    }

    fn fake_factory() -> SessionFactory {
        std::sync::Arc::new(|_engine, _endpoint| {
            Ok(Box::new(FakeSession::new()) as Box<dyn AutomationSession>)
        })
    }

    fn started_runtime(runtime: &Arc<RuntimeManager>) -> String {
        let created = runtime
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let started = runtime.start_runtime(&created.runtime_id).unwrap();
        assert_eq!(started.state, RuntimeState::Running);
        started.runtime_id
    }

    fn harness() -> (
        Arc<SessionManager>,
        Arc<RuntimeManager>,
        Arc<SessionEventBus>,
    ) {
        let runtime = test_runtime_manager();
        let events = Arc::new(SessionEventBus::new());
        let manager =
            SessionManager::with_factory(runtime.clone(), Arc::clone(&events), fake_factory());
        (manager, runtime, events)
    }

    /// Suspension floor (ADR-041 D2g): driving needs a session, and
    /// sessions start here — desktop, CLI, and MCP alike. Reads and closes
    /// stay open.
    #[test]
    fn suspended_machine_creates_no_sessions_or_pages() {
        use crate::auth::manager::AuthManager;
        let (manager, _runtime, _events) = harness();
        let (_dir, auth) = AuthManager::suspended_harness_for_tests();
        manager.set_auth_gate(Arc::new(auth));
        let error = manager
            .create_session("rt_nope", SessionOwner::User { id: None })
            .unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
        let error = manager.create_page("sess_nope").unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(manager.list_sessions().is_empty());
    }

    #[test]
    fn create_requires_running_runtime() {
        let (manager, runtime, _events) = harness();
        let created = runtime
            .create_runtime(Engine::Chromium, None, None, None, false, None, None)
            .unwrap();
        let error = manager
            .create_session(&created.runtime_id, SessionOwner::User { id: None })
            .unwrap_err();
        assert_eq!(error.code, "RUNTIME_UNAVAILABLE");
        runtime.shutdown_all();
    }

    #[test]
    fn a_wedged_handshake_fails_fast_instead_of_hanging_forever() {
        let runtime = test_runtime_manager();
        let events = Arc::new(SessionEventBus::new());
        let manager = SessionManager::with_factory(
            std::sync::Arc::clone(&runtime),
            Arc::clone(&events),
            std::sync::Arc::new(|_engine, _endpoint| {
                // Simulates a browser endpoint that never answers the
                // handshake; the ceiling must convert this into an error.
                std::thread::sleep(std::time::Duration::from_secs(5));
                Ok(Box::new(FakeSession::new()) as Box<dyn AutomationSession>)
            }),
        );
        let runtime_id = started_runtime(&runtime);
        let started = std::time::Instant::now();
        let error = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap_err();
        assert_eq!(error.code, "SESSION_START_FAILED");
        assert!(error.message.contains("ceiling"));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        runtime.shutdown_all();
    }

    #[test]
    fn create_session_returns_ready_descriptor() {
        let (manager, runtime, events) = harness();
        let received = std::sync::Arc::new(Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        events.subscribe(Arc::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        let runtime_id = started_runtime(&runtime);
        let descriptor = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        assert_eq!(descriptor.state, SessionState::Ready);
        assert_eq!(descriptor.runtime_id, runtime_id);
        assert_eq!(descriptor.engine, Engine::Chromium);
        assert_eq!(descriptor.page_count, 0);
        assert!(manager.get_session(&descriptor.session_id).is_ok());
        let events = received.lock().unwrap();
        assert!(events
            .iter()
            .any(|e| matches!(e, SessionEvent::SessionCreated { .. })));
        assert!(events
            .iter()
            .any(|e| matches!(e, SessionEvent::SessionReady { .. })));
        drop(events);
        manager.close_session(&descriptor.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn session_event_subscribers_can_reenter_without_deadlock() {
        // Regression: SessionCreated used to hold entry.model across publish;
        // McpCapture's subscriber calls get_session(), which relocks the same
        // mutex. list_sessions() then waited on that model while holding the
        // registry lock, freezing every subsequent MCP call.
        let (manager, runtime, events) = harness();
        let seen = Arc::new(Mutex::new(None::<(String, usize)>));
        let reentrant = Arc::clone(&manager);
        let captured = Arc::clone(&seen);
        events.subscribe(Arc::new(move |event| {
            if let SessionEvent::SessionCreated { session_id, .. } = event {
                let looked_up = reentrant
                    .get_session(session_id)
                    .expect("subscriber can read the session it was told about");
                let listed = reentrant.list_sessions().len();
                *captured.lock().unwrap() = Some((looked_up.session_id, listed));
            }
        }));
        let runtime_id = started_runtime(&runtime);
        let worker = Arc::clone(&manager);
        let (tx, rx) = std::sync::mpsc::channel();
        let join = std::thread::spawn(move || {
            let _ = tx.send(worker.create_session(&runtime_id, SessionOwner::User { id: None }));
        });
        let created = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("session creation deadlocked while publishing SessionCreated")
            .expect("session created");
        join.join().expect("creator thread");
        let (looked_up, listed) = seen.lock().unwrap().clone().expect("subscriber ran");
        assert_eq!(looked_up, created.session_id);
        assert_eq!(listed, 1);
        assert_eq!(manager.list_sessions().len(), 1);
        manager.close_session(&created.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn one_active_session_per_runtime() {
        let (manager, runtime, _events) = harness();
        let runtime_id = started_runtime(&runtime);
        manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        let error = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap_err();
        assert_eq!(error.code, "SESSION_ALREADY_EXISTS");
        manager
            .close_session(&manager.list_sessions()[0].session_id)
            .unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn agent_owner_is_read_only() {
        let (manager, runtime, _events) = harness();
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(
                &runtime_id,
                SessionOwner::Agent {
                    id: "agent_1".into(),
                },
            )
            .unwrap();
        let error = manager.create_page(&session.session_id).unwrap_err();
        assert_eq!(error.code, "SESSION_PERMISSION_DENIED");
        manager.close_session(&session.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn create_list_close_pages() {
        let (manager, runtime, _events) = harness();
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        let page = manager.create_page(&session.session_id).unwrap();
        assert!(page.page_id.starts_with("page_"));
        assert!(page.native_id.starts_with("native_"));
        assert_eq!(manager.list_pages(&session.session_id).unwrap().len(), 1);
        manager
            .close_page(&session.session_id, &page.page_id)
            .unwrap();
        assert!(manager.list_pages(&session.session_id).unwrap().is_empty());
        manager.close_session(&session.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn list_pages_prunes_tabs_closed_in_the_browser() {
        // A tab the user closes directly in the browser UI vanishes natively
        // without going through close_page, so the session model goes stale.
        // The next sync must drop it — otherwise the recorder's listen loop
        // reports a permanent "can't attach" issue for a tab that no longer
        // exists.
        let shared = Arc::new(Mutex::new(Vec::<
            crate::engines::protocol::session::NativePage,
        >::new()));
        let runtime = test_runtime_manager();
        let events = Arc::new(SessionEventBus::new());
        let manager =
            SessionManager::with_factory(std::sync::Arc::clone(&runtime), Arc::clone(&events), {
                let shared = Arc::clone(&shared);
                std::sync::Arc::new(move |_engine, _endpoint| {
                    Ok(Box::new(FakeSession::with_pages(Arc::clone(&shared)))
                        as Box<dyn AutomationSession>)
                })
            });
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        let first = manager.create_page(&session.session_id).unwrap();
        let second = manager.create_page(&session.session_id).unwrap();
        assert_eq!(manager.list_pages(&session.session_id).unwrap().len(), 2);
        // User closes the first tab in the browser itself.
        shared
            .lock()
            .unwrap()
            .retain(|p| p.native_id != first.native_id);
        let pages = manager.list_pages(&session.session_id).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page_id, second.page_id);
        // And a repeat sync stays stable (no resurrection, no further loss).
        let pages = manager.list_pages(&session.session_id).unwrap();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].page_id, second.page_id);
        manager.close_session(&session.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn close_session_removes_it() {
        let (manager, runtime, _events) = harness();
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        manager.close_session(&session.session_id).unwrap();
        let error = manager.get_session(&session.session_id).unwrap_err();
        assert_eq!(error.code, "SESSION_NOT_FOUND");
        runtime.shutdown_all();
    }

    #[test]
    fn concurrent_sessions_are_isolated() {
        let (manager, runtime, _events) = harness();
        let runtime_a = started_runtime(&runtime);
        let runtime_b = started_runtime(&runtime);
        let create = |runtime_id: &str| {
            for attempt in 0..3 {
                match manager.create_session(runtime_id, SessionOwner::User { id: None }) {
                    Ok(session) => return session,
                    Err(error) if error.code == "SESSION_START_FAILED" && attempt < 2 => {
                        // A parallel suite can briefly starve the automation
                        // handshake; retry the same runtime before failing.
                        std::thread::sleep(Duration::from_millis(300));
                    }
                    Err(error) => panic!("session create failed: {error:?}"),
                }
            }
            unreachable!("retry loop always returns or panics")
        };
        let a = create(&runtime_a);
        let b = create(&runtime_b);
        let page_a = manager.create_page(&a.session_id).unwrap();
        assert_eq!(manager.list_pages(&b.session_id).unwrap().len(), 0);
        manager.close_session(&a.session_id).unwrap();
        assert!(manager.get_session(&b.session_id).is_ok());
        let _ = page_a;
        manager.close_session(&b.session_id).unwrap();
        runtime.shutdown_all();
    }

    #[test]
    fn runtime_stop_closes_its_sessions() {
        let (manager, runtime, _events) = harness();
        manager.arm_runtime_monitor();
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        runtime.stop_runtime(&runtime_id).unwrap();
        let error = manager.get_session(&session.session_id).unwrap_err();
        assert_eq!(error.code, "SESSION_NOT_FOUND");
        runtime.shutdown_all();
    }

    #[test]
    fn runtime_crash_marks_session_failed() {
        let (manager, runtime, _events) = harness();
        manager.arm_runtime_monitor();
        let runtime_id = started_runtime(&runtime);
        let session = manager
            .create_session(&runtime_id, SessionOwner::User { id: None })
            .unwrap();
        // Simulate the health monitor detecting an unexpected process exit.
        runtime.events().publish(RuntimeEvent::RuntimeCrashed {
            runtime_id: runtime_id.clone(),
        });
        let descriptor = manager.get_session(&session.session_id).unwrap();
        assert_eq!(descriptor.state, SessionState::Failed);
        // A failed session cannot be used.
        let error = manager.create_page(&session.session_id).unwrap_err();
        assert_eq!(error.code, "SESSION_INTERRUPTED");
        runtime.shutdown_all();
    }

    #[test]
    fn unknown_session_errors_are_structured() {
        let (manager, runtime, _events) = harness();
        assert_eq!(
            manager.get_session("missing").unwrap_err().code,
            "SESSION_NOT_FOUND"
        );
        assert_eq!(
            manager.close_page("missing", "page_1").unwrap_err().code,
            "SESSION_NOT_FOUND"
        );
        runtime.shutdown_all();
    }
}
