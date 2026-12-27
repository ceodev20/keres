//! MCP workflow capture — external-agent runs become replayable recordings.
//!
//! Agent-owned sessions already record through the agent runtime and
//! user-owned sessions record through the injected capture script, but
//! MCP/API-client sessions had no recording at all: their runs vanished.
//! This module closes that gap. Every successful automation op on an
//! `ApiClient` session becomes a step, tab opens/closes arrive through
//! session events, and when the session ends the finished run is saved as a
//! normal human recording — replayable, editable, and AI-repairable like any
//! hand-recorded workflow.
//!
//! The adaptive part is preserved, not flattened: element targets keep their
//! structured [`Locator`] (role/text/testid survive; only raw CSS stays a
//! selector), so replay relocates semantically and the per-step resilience
//! defaults apply automatically. Steps that have no replayable human form
//! fall into two buckets, never faked: pure observers (snapshots, reads,
//! focus/blur, mouse paths) are skipped silently, while state-changing ops
//! (cookies, storage, routes, dialogs, raw evaluates, unbound text/keys) are
//! recorded as fidelity warnings — the saved run is marked `partial` and
//! lists what replay cannot reproduce, so divergence is declared instead of
//! discovered.
//!
//! Values (fills, urls) are stored locally exactly like hand-recorded
//! workflows and deleted the same way. Captures are capped per session so a
//! runaway agent cannot fill the disk.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use crate::automation::model::{AutomationOperation, ElementTarget, Locator};
use crate::human::recording::{HumanRecording, HumanRecordingStore, HumanStep, HumanStepKind};
use crate::session::events::SessionEvent;
use crate::session::manager::SessionManager;
use crate::session::model::SessionOwner;

/// Hard cap on captured steps per session. A runaway agent stops growing the
/// recording instead of filling the disk; the saved run keeps what fit.
pub const MAX_MCP_STEPS: usize = 500;

struct InProgress {
    profile_id: String,
    started_ms: u64,
    steps: Vec<HumanStep>,
    /// State-changing ops with no replayable step form (deduped op labels).
    /// Bounded by the op-variant count; forces a `partial` status at save.
    unrecorded: Vec<String>,
    /// Last known URL per Keres page id (from PageUpdated). Used for TabClose
    /// hints and history navigations so replays resolve the right tabs.
    page_urls: HashMap<String, String>,
}

/// Records MCP/API-client browser sessions as human recordings. Constructed
/// once at startup, fed from the session event bus and the automation
/// pipeline. All methods are best-effort and never fail a browser op.
pub struct McpCapture {
    sessions: Arc<SessionManager>,
    store: Arc<HumanRecordingStore>,
    active: Mutex<HashMap<String, InProgress>>,
}

impl McpCapture {
    pub fn new(sessions: Arc<SessionManager>, store: Arc<HumanRecordingStore>) -> Arc<Self> {
        Arc::new(Self {
            sessions,
            store,
            active: Mutex::new(HashMap::new()),
        })
    }

    /// Session-bus entry point. Subscribe this once at startup:
    /// `bus.subscribe(Box::new(move |e| capture.on_session_event(e)))`.
    pub fn on_session_event(&self, event: &SessionEvent) {
        match event {
            SessionEvent::SessionCreated {
                session_id,
                owner: SessionOwner::ApiClient { .. },
                ..
            } => {
                // Resolve the profile now (cheap, local). If it fails the
                // session simply isn't captured — never an error.
                if let Ok(desc) = self.sessions.get_session(session_id) {
                    let mut active = self.active.lock().expect("mcp capture lock poisoned");
                    active.entry(session_id.clone()).or_insert(InProgress {
                        profile_id: desc.profile_id.clone().unwrap_or_default(),
                        started_ms: crate::runtime::model::now_millis(),
                        steps: Vec::new(),
                        unrecorded: Vec::new(),
                        page_urls: HashMap::new(),
                    });
                    log::info!("mcp capture: recording session {session_id}");
                }
            }
            SessionEvent::PageCreated { session_id, page } => {
                let mut active = self.active.lock().expect("mcp capture lock poisoned");
                if let Some(run) = active.get_mut(session_id) {
                    run.page_urls.insert(page.page_id.clone(), page.url.clone());
                    // A fresh tab at replay; the Navigate steps that follow
                    // drive it to the recorded pages.
                    push_step(run, HumanStepKind::TabOpen, |s| {
                        s.page_url = Some(page.url.clone());
                    });
                }
            }
            SessionEvent::PageUpdated { session_id, page } => {
                let mut active = self.active.lock().expect("mcp capture lock poisoned");
                if let Some(run) = active.get_mut(session_id) {
                    run.page_urls.insert(page.page_id.clone(), page.url.clone());
                }
            }
            SessionEvent::PageClosed {
                session_id,
                page_id,
            } => {
                let mut active = self.active.lock().expect("mcp capture lock poisoned");
                if let Some(run) = active.get_mut(session_id) {
                    let hint = run.page_urls.remove(page_id).unwrap_or_default();
                    push_step(run, HumanStepKind::TabClose, |s| {
                        if !hint.is_empty() {
                            s.value = Some(hint);
                        }
                    });
                }
            }
            SessionEvent::SessionClosed { session_id } => {
                self.finalize(session_id, "completed");
            }
            SessionEvent::SessionFailed { session_id, .. } => {
                self.finalize(session_id, "partial");
            }
            _ => {}
        }
    }

    /// Automation-pipeline entry point. Call after an op finishes; only
    /// successful ops on captured sessions become steps.
    ///
    /// `ref_locator` carries the resolved locator for `Ref` targets (the
    /// caller owns the ref registry; refs are meaningless at replay).
    pub fn record_op(
        &self,
        session_id: &str,
        op: &AutomationOperation,
        succeeded: bool,
        ref_locator: Option<&Locator>,
    ) {
        if !succeeded {
            return;
        }
        let mut active = self.active.lock().expect("mcp capture lock poisoned");
        let Some(run) = active.get_mut(session_id) else {
            return;
        };
        if run.steps.len() >= MAX_MCP_STEPS {
            return;
        }
        let page_url = run
            .page_urls
            .get(op_page_id(op))
            .cloned()
            .or_else(|| self.live_page_url(session_id, op_page_id(op)));
        if let Some(step) = translate_op(op, ref_locator, page_url) {
            run.steps.push(step);
        } else if mutates_state(op) {
            // Honest fidelity tracking: a state change replay cannot
            // reproduce is declared on the saved run, never hidden.
            let label = op_label(op);
            if !run.unrecorded.iter().any(|seen| seen == label) {
                run.unrecorded.push(label.to_string());
            }
        }
    }

    fn live_page_url(&self, session_id: &str, page_id: &str) -> Option<String> {
        self.sessions
            .list_pages(session_id)
            .ok()?
            .into_iter()
            .find(|p| p.page_id == page_id)
            .map(|p| p.url)
    }

    /// Saves the finished run as a normal human recording and drops the
    /// buffer. Empty runs (no steps) are dropped silently. A run that
    /// performed state-changing ops with no replayable form is saved as
    /// `partial` with fidelity warnings, even when the session closed
    /// cleanly — replay runs but may diverge where those ops mattered.
    fn finalize(&self, session_id: &str, status: &str) {
        let run = {
            let mut active = self.active.lock().expect("mcp capture lock poisoned");
            active.remove(session_id)
        };
        let Some(mut run) = run else { return };
        if run.steps.is_empty() {
            return;
        }
        let now = crate::runtime::model::now_millis();
        for (i, step) in run.steps.iter_mut().enumerate() {
            step.seq = (i + 1) as u32;
        }
        let warnings: Vec<String> = run
            .unrecorded
            .iter()
            .map(|op| {
                format!("{op} has no replayable step form and was not captured; replay may diverge where it mattered")
            })
            .collect();
        let status = completion_status(status, warnings.is_empty());
        let recording = HumanRecording {
            // Schema 2: same version the recorder UI writes (the versioned
            // const is test-only; drafts construct the same literal).
            schema_version: 2,
            recording_id: format!("hrec_mcp_{now}"),
            name: format!("MCP workflow · {}", run.profile_id),
            profile_id: run.profile_id,
            engine: None,
            status: status.to_string(),
            created_at_ms: run.started_ms,
            updated_at_ms: now,
            duration_ms: now.saturating_sub(run.started_ms),
            steps: run.steps,
            ai_fix_budget: None,
            warnings,
        };
        match self.store.save(&recording) {
            Ok(()) => log::info!(
                "mcp capture: saved {} steps as '{}'",
                recording.steps.len(),
                recording.recording_id
            ),
            Err(e) => log::warn!("mcp capture: save failed: {}", e.message),
        }
    }
}

fn push_step(run: &mut InProgress, kind: HumanStepKind, fill: impl FnOnce(&mut HumanStep)) {
    if run.steps.len() >= MAX_MCP_STEPS {
        return;
    }
    let mut step = base_step(kind);
    fill(&mut step);
    run.steps.push(step);
}

fn base_step(kind: HumanStepKind) -> HumanStep {
    let mut meta = BTreeMap::new();
    meta.insert("origin".to_string(), "mcp".to_string());
    HumanStep {
        dynamic: None,
        alert: None,
        seq: 0,
        kind,
        label: None,
        selector: None,
        locator: None,
        tag: None,
        role: None,
        name: None,
        text: None,
        value: None,
        url: None,
        variable: None,
        attribute: None,
        key: None,
        condition: None,
        resilience: None,
        page_url: None,
        frame_selector: None,
        meta,
        transform: None,
        script: None,
        run_recording: None,
    }
}

/// The Keres page id an op acts on (every recordable op carries one).
fn op_page_id(op: &AutomationOperation) -> &str {
    match op {
        AutomationOperation::Navigate { page_id, .. }
        | AutomationOperation::Reload { page_id }
        | AutomationOperation::Back { page_id }
        | AutomationOperation::Forward { page_id }
        | AutomationOperation::Click { page_id, .. }
        | AutomationOperation::DoubleClick { page_id, .. }
        | AutomationOperation::Fill { page_id, .. }
        | AutomationOperation::TypeText { page_id, .. }
        | AutomationOperation::Press { page_id, .. }
        | AutomationOperation::SelectOption { page_id, .. }
        | AutomationOperation::Check { page_id, .. }
        | AutomationOperation::Uncheck { page_id, .. }
        | AutomationOperation::Hover { page_id, .. }
        | AutomationOperation::Scroll { page_id, .. }
        | AutomationOperation::ScrollIntoView { page_id, .. }
        | AutomationOperation::SetInputFiles { page_id, .. }
        | AutomationOperation::Screenshot { page_id, .. }
        | AutomationOperation::WaitForTimeout { page_id, .. } => page_id,
        _ => "",
    }
}

/// Splits an element target into (structured locator, plain CSS selector,
/// iframe selector). The locator is the adaptive form replay prefers; the
/// selector is kept whenever the effective locator is plain CSS (including
/// refs the caller resolved). `Frame` targets keep their iframe as the
/// step's frame selector (CSS form only — anything else falls back to the
/// engine's child-frame search at replay). `Ref` targets resolve through
/// the caller-supplied locator (refs die with the live session).
fn split_target(
    target: &ElementTarget,
    ref_locator: Option<&Locator>,
) -> (Option<Locator>, Option<String>, Option<String>) {
    let locator = match target {
        ElementTarget::Locator { locator } | ElementTarget::Frame { locator, .. } => {
            Some(locator.clone())
        }
        ElementTarget::Ref { .. } => ref_locator.cloned(),
    };
    let selector = match &locator {
        Some(Locator::Css { selector }) => Some(selector.clone()),
        _ => None,
    };
    let frame = match target {
        ElementTarget::Frame {
            frame: Locator::Css { selector },
            ..
        } => Some(selector.clone()),
        _ => None,
    };
    (locator, selector, frame)
}

/// Translates one successful automation op into a replayable human step.
/// Returns `None` for ops with no human-step form (reads, snapshots, raw
/// evaluates, focus/blur, mouse paths) — skipped, never faked.
pub(crate) fn translate_op(
    op: &AutomationOperation,
    ref_locator: Option<&Locator>,
    page_url: Option<String>,
) -> Option<HumanStep> {
    let mut step = match op {
        AutomationOperation::Navigate { url, .. } => {
            let mut s = base_step(HumanStepKind::Navigate);
            s.url = Some(url.clone());
            s
        }
        // History moves replay as "go to the page we ended up on", marked so
        // the folding is visible. Without a known URL there is no honest
        // step — the caller flags the op instead of saving a Navigate that
        // can only fail.
        AutomationOperation::Reload { .. }
        | AutomationOperation::Back { .. }
        | AutomationOperation::Forward { .. } => {
            let url = page_url.clone()?;
            let mut s = base_step(HumanStepKind::Navigate);
            s.url = Some(url);
            s.meta.insert(
                "foldedFrom".to_string(),
                match op {
                    AutomationOperation::Reload { .. } => "reload",
                    AutomationOperation::Back { .. } => "back",
                    _ => "forward",
                }
                .to_string(),
            );
            s
        }
        AutomationOperation::Click {
            target,
            click_count,
            ..
        } => {
            // A multi-click through browser_click's clickCount is a real
            // double-click semantically — replaying it as a single Click
            // would silently drop the dblclick behavior.
            let mut s = if matches!(click_count, Some(n) if *n >= 2) {
                base_step(HumanStepKind::DoubleClick)
            } else {
                base_step(HumanStepKind::Click)
            };
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s
        }
        AutomationOperation::DoubleClick { target, .. } => {
            let mut s = base_step(HumanStepKind::DoubleClick);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s
        }
        AutomationOperation::Hover { target, .. } => {
            let mut s = base_step(HumanStepKind::Hover);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s
        }
        AutomationOperation::Fill { target, value, .. } => {
            let mut s = base_step(HumanStepKind::Fill);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s.value = Some(value.clone());
            s
        }
        AutomationOperation::TypeText { target, text, .. } => {
            let mut s = base_step(HumanStepKind::Type);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s.value = Some(text.clone());
            s
        }
        AutomationOperation::Press { target, key, .. } => {
            let mut s = base_step(HumanStepKind::Press);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s.key = Some(key.clone());
            s
        }
        AutomationOperation::SelectOption { target, values, .. } => {
            let mut s = base_step(HumanStepKind::Select);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s.value = values.first().cloned();
            if values.len() > 1 {
                s.meta.insert("values".to_string(), values.join(","));
            }
            s
        }
        // A checkbox/radio click replays as a plain click on the same target.
        AutomationOperation::Check { target, .. } | AutomationOperation::Uncheck { target, .. } => {
            let mut s = base_step(HumanStepKind::Click);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s
        }
        AutomationOperation::Scroll { x, y, .. } => {
            let mut s = base_step(HumanStepKind::Scroll);
            s.value = Some(y.to_string());
            s.meta.insert("x".to_string(), x.to_string());
            s
        }
        AutomationOperation::SetInputFiles { target, files, .. } => {
            let mut s = base_step(HumanStepKind::Upload);
            let (locator, selector, frame) = split_target(target, ref_locator);
            s.locator = locator;
            s.selector = selector;
            s.frame_selector = frame;
            s.value = files.first().cloned();
            s
        }
        AutomationOperation::WaitForTimeout { ms, .. } => {
            let mut s = base_step(HumanStepKind::Wait);
            s.value = Some(ms.to_string());
            s
        }
        // Evidence marker: no-op at replay, documents the flow.
        AutomationOperation::Screenshot { .. } => base_step(HumanStepKind::Screenshot),
        // Page-level key press (the MCP page-press path synthesizes down+up
        // with no element): replays as a targetless Press, which playback
        // defaults to the page body. Anything else batched has no step form.
        AutomationOperation::Batch { actions } => {
            let (Some(first), Some(second)) = (actions.first(), actions.get(1)) else {
                return None;
            };
            if actions.len() != 2 {
                return None;
            }
            let (
                AutomationOperation::KeyDown {
                    page_id: down_page,
                    key: down_key,
                },
                AutomationOperation::KeyUp {
                    page_id: up_page,
                    key: up_key,
                },
            ) = (&*first.operation, &*second.operation)
            else {
                return None;
            };
            if down_page != up_page || down_key != up_key {
                return None;
            }
            let mut s = base_step(HumanStepKind::Press);
            s.key = Some(down_key.clone());
            s.page_url = page_url;
            return Some(s);
        }
        _ => return None,
    };
    // A target-bearing step with neither form is unreplayable — drop it
    // rather than saving a step that can only fail.
    if matches!(
        step.kind,
        HumanStepKind::Click
            | HumanStepKind::DoubleClick
            | HumanStepKind::Hover
            | HumanStepKind::Fill
            | HumanStepKind::Type
            | HumanStepKind::Press
            | HumanStepKind::Select
            | HumanStepKind::Upload
    ) && step.locator.is_none()
        && step.selector.is_none()
    {
        return None;
    }
    step.page_url = page_url;
    Some(step)
}

/// Short op label for fidelity warnings (variant name only, no payload —
/// warnings must never carry cookies, storage values, or scripts per §22).
fn op_label(op: &AutomationOperation) -> &'static str {
    match op {
        AutomationOperation::Navigate { .. } => "navigate",
        AutomationOperation::Reload { .. } => "reload",
        AutomationOperation::Back { .. } => "back",
        AutomationOperation::Forward { .. } => "forward",
        AutomationOperation::Click { .. } => "click",
        AutomationOperation::DoubleClick { .. } => "doubleClick",
        AutomationOperation::Fill { .. } => "fill",
        AutomationOperation::TypeText { .. } => "type",
        AutomationOperation::Press { .. } => "press",
        AutomationOperation::SelectOption { .. } => "select",
        AutomationOperation::Check { .. } => "check",
        AutomationOperation::Uncheck { .. } => "uncheck",
        AutomationOperation::Hover { .. } => "hover",
        AutomationOperation::Focus { .. } => "focus",
        AutomationOperation::Blur { .. } => "blur",
        AutomationOperation::Scroll { .. } => "scroll",
        AutomationOperation::ScrollIntoView { .. } => "scrollIntoView",
        AutomationOperation::KeyDown { .. } => "keyDown",
        AutomationOperation::KeyUp { .. } => "keyUp",
        AutomationOperation::InsertText { .. } => "insertText",
        AutomationOperation::MouseMove { .. } => "mouseMove",
        AutomationOperation::MouseClick { .. } => "mouseClick",
        AutomationOperation::MouseDown { .. } => "mouseDown",
        AutomationOperation::MouseUp { .. } => "mouseUp",
        AutomationOperation::Wheel { .. } => "wheel",
        AutomationOperation::WaitForSelector { .. } => "waitForSelector",
        AutomationOperation::WaitForUrl { .. } => "waitForUrl",
        AutomationOperation::WaitForLoadState { .. } => "waitForLoadState",
        AutomationOperation::WaitForFunction { .. } => "waitForFunction",
        AutomationOperation::WaitForTimeout { .. } => "wait",
        AutomationOperation::Evaluate { .. } => "evaluate",
        AutomationOperation::EvaluateInFrame { .. } => "evaluate_in_frame",
        AutomationOperation::Snapshot { .. } => "snapshot",
        AutomationOperation::Screenshot { .. } => "screenshot",
        AutomationOperation::ScreenshotElement { .. } => "screenshotElement",
        AutomationOperation::GetText { .. } => "getText",
        AutomationOperation::GetAttribute { .. } => "getAttribute",
        AutomationOperation::GetProperty { .. } => "getProperty",
        AutomationOperation::GetHtml { .. } => "getHtml",
        AutomationOperation::IsVisible { .. } => "isVisible",
        AutomationOperation::IsEnabled { .. } => "isEnabled",
        AutomationOperation::IsChecked { .. } => "isChecked",
        AutomationOperation::IsEditable { .. } => "isEditable",
        AutomationOperation::CountMatches { .. } => "countMatches",
        AutomationOperation::GetCookies { .. } => "getCookies",
        AutomationOperation::SetCookie { .. } => "setCookie",
        AutomationOperation::DeleteCookie { .. } => "deleteCookie",
        AutomationOperation::ClearCookies { .. } => "clearCookies",
        AutomationOperation::GetStorage { .. } => "getStorage",
        AutomationOperation::SetStorage { .. } => "setStorage",
        AutomationOperation::RemoveStorage { .. } => "removeStorage",
        AutomationOperation::ClearStorage { .. } => "clearStorage",
        AutomationOperation::ListFrames { .. } => "listFrames",
        AutomationOperation::DialogAccept { .. } => "dialogAccept",
        AutomationOperation::DialogDismiss { .. } => "dialogDismiss",
        AutomationOperation::DialogInput { .. } => "dialogInput",
        AutomationOperation::ListDownloads => "listDownloads",
        AutomationOperation::ListNetworkRequests { .. } => "listNetworkRequests",
        AutomationOperation::InspectRequestContext { .. } => "inspectRequestContext",
        AutomationOperation::SetInputFiles { .. } => "setInputFiles",
        AutomationOperation::ExportStorageState { .. } => "exportStorageState",
        AutomationOperation::ImportStorageState { .. } => "importStorageState",
        AutomationOperation::AddRoute { .. } => "addRoute",
        AutomationOperation::ClearRoutes { .. } => "clearRoutes",
        AutomationOperation::Batch { .. } => "batch",
        AutomationOperation::WaitForResponse { .. } => "wait_for_response",
    }
}

/// Whether an op with no step form can change replay outcome. Pure observers
/// are skipped silently; anything that mutates page, browser, or session
/// state is declared as a fidelity warning instead.
fn mutates_state(op: &AutomationOperation) -> bool {
    match op {
        AutomationOperation::SetCookie { .. }
        | AutomationOperation::DeleteCookie { .. }
        | AutomationOperation::ClearCookies { .. }
        | AutomationOperation::SetStorage { .. }
        | AutomationOperation::RemoveStorage { .. }
        | AutomationOperation::ClearStorage { .. }
        | AutomationOperation::ImportStorageState { .. }
        | AutomationOperation::AddRoute { .. }
        | AutomationOperation::ClearRoutes { .. }
        | AutomationOperation::DialogAccept { .. }
        | AutomationOperation::DialogDismiss { .. }
        | AutomationOperation::DialogInput { .. }
        | AutomationOperation::InsertText { .. }
        | AutomationOperation::KeyDown { .. }
        | AutomationOperation::KeyUp { .. }
        | AutomationOperation::MouseClick { .. }
        | AutomationOperation::MouseDown { .. }
        | AutomationOperation::MouseUp { .. }
        | AutomationOperation::Evaluate { .. }
        | AutomationOperation::EvaluateInFrame { .. }
        | AutomationOperation::Batch { .. }
        // History moves and scroll-into-view change page state; when they
        // have no honest step (unknown URL) that loss must be declared.
        | AutomationOperation::Reload { .. }
        | AutomationOperation::Back { .. }
        | AutomationOperation::Forward { .. }
        | AutomationOperation::ScrollIntoView { .. }
        | AutomationOperation::Wheel { .. } => true,
        _ => false,
    }
}

/// A cleanly closed session still yields a `partial` run when fidelity
/// warnings exist — replay runs but may diverge where those ops mattered.
fn completion_status(requested: &str, warnings_empty: bool) -> &str {
    if warnings_empty {
        requested
    } else {
        "partial"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigate_translates_with_url() {
        let op = AutomationOperation::Navigate {
            page_id: "p1".to_string(),
            url: "https://example.com".to_string(),
            wait_until: None,
        };
        let step = translate_op(&op, None, None).expect("step");
        assert_eq!(step.kind, HumanStepKind::Navigate);
        assert_eq!(step.url.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn click_keeps_semantic_locator() {
        let op = AutomationOperation::Click {
            page_id: "p1".to_string(),
            target: ElementTarget::Locator {
                locator: Locator::Role {
                    role: "button".to_string(),
                    name: Some("Buy".to_string()),
                },
            },
            click_count: Some(1),
        };
        let step = translate_op(&op, None, Some("https://shop.test".to_string())).expect("step");
        assert_eq!(step.kind, HumanStepKind::Click);
        assert!(matches!(step.locator, Some(Locator::Role { .. })));
        assert!(step.selector.is_none());
        assert_eq!(step.page_url.as_deref(), Some("https://shop.test"));
        assert_eq!(step.meta.get("origin").map(String::as_str), Some("mcp"));
    }

    #[test]
    fn ref_target_resolves_through_caller_locator() {
        let op = AutomationOperation::Fill {
            page_id: "p1".to_string(),
            target: ElementTarget::Ref {
                ref_id: "dead-at-replay".to_string(),
            },
            value: "hi".to_string(),
        };
        assert!(translate_op(&op, None, None).is_none());
        let resolved = Locator::Css {
            selector: "#q".to_string(),
        };
        let step = translate_op(&op, Some(&resolved), None).expect("step");
        assert_eq!(step.selector.as_deref(), Some("#q"));
        assert_eq!(step.value.as_deref(), Some("hi"));
    }

    #[test]
    fn reads_and_evaluates_are_skipped() {
        let snap = AutomationOperation::Snapshot {
            page_id: "p1".to_string(),
            limits: None,
        };
        assert!(translate_op(&snap, None, None).is_none());
        let eval = AutomationOperation::Evaluate {
            page_id: "p1".to_string(),
            script: "1+1".to_string(),
        };
        assert!(translate_op(&eval, None, None).is_none());
    }

    #[test]
    fn history_moves_replay_to_current_url() {
        let op = AutomationOperation::Reload {
            page_id: "p1".to_string(),
        };
        let step = translate_op(&op, None, Some("https://x.test/a".to_string())).expect("step");
        assert_eq!(step.kind, HumanStepKind::Navigate);
        assert_eq!(step.url.as_deref(), Some("https://x.test/a"));
        assert_eq!(
            step.meta.get("foldedFrom").map(String::as_str),
            Some("reload")
        );
    }

    #[test]
    fn history_move_without_url_has_no_honest_step() {
        for op in [
            AutomationOperation::Reload {
                page_id: "p1".to_string(),
            },
            AutomationOperation::Back {
                page_id: "p1".to_string(),
            },
        ] {
            assert!(translate_op(&op, None, None).is_none());
            assert!(mutates_state(&op), "history loss must be declared");
        }
    }

    #[test]
    fn multi_click_replays_as_double_click() {
        let target = ElementTarget::Locator {
            locator: Locator::Css {
                selector: "#ok".to_string(),
            },
        };
        let single = AutomationOperation::Click {
            page_id: "p1".to_string(),
            target: target.clone(),
            click_count: Some(1),
        };
        assert_eq!(
            translate_op(&single, None, None).expect("step").kind,
            HumanStepKind::Click
        );
        let double = AutomationOperation::Click {
            page_id: "p1".to_string(),
            target,
            click_count: Some(2),
        };
        assert_eq!(
            translate_op(&double, None, None).expect("step").kind,
            HumanStepKind::DoubleClick
        );
    }

    #[test]
    fn page_level_key_batch_replays_as_press() {
        use crate::automation::model::BatchAction;
        let op = AutomationOperation::Batch {
            actions: vec![
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::KeyDown {
                        page_id: "p1".to_string(),
                        key: "Enter".to_string(),
                    }),
                },
                BatchAction {
                    action_id: None,
                    operation: Box::new(AutomationOperation::KeyUp {
                        page_id: "p1".to_string(),
                        key: "Enter".to_string(),
                    }),
                },
            ],
        };
        let step = translate_op(&op, None, None).expect("press step");
        assert_eq!(step.kind, HumanStepKind::Press);
        assert_eq!(step.key.as_deref(), Some("Enter"));
        // Mismatched pairs have no honest form.
        let mixed = AutomationOperation::Batch {
            actions: vec![BatchAction {
                action_id: None,
                operation: Box::new(AutomationOperation::Snapshot {
                    page_id: "p1".to_string(),
                    limits: None,
                }),
            }],
        };
        assert!(translate_op(&mixed, None, None).is_none());
        assert!(mutates_state(&mixed));
    }

    #[test]
    fn state_changing_ops_are_flagged_observers_are_not() {
        for op in [
            AutomationOperation::SetCookie {
                page_id: "p1".to_string(),
                cookie: crate::automation::model::CookieModel {
                    name: "s".to_string(),
                    value: "v".to_string(),
                    domain: "x.test".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    http_only: false,
                    same_site: None,
                    expires_ms: None,
                },
            },
            AutomationOperation::Evaluate {
                page_id: "p1".to_string(),
                script: "1+1".to_string(),
            },
            AutomationOperation::DialogAccept {
                page_id: "p1".to_string(),
            },
        ] {
            assert!(translate_op(&op, None, None).is_none());
            assert!(mutates_state(&op), "{}", op_label(&op));
        }
        for op in [
            AutomationOperation::Snapshot {
                page_id: "p1".to_string(),
                limits: None,
            },
            AutomationOperation::GetCookies {
                page_id: "p1".to_string(),
            },
        ] {
            assert!(translate_op(&op, None, None).is_none());
            assert!(!mutates_state(&op), "{}", op_label(&op));
        }
    }

    #[test]
    fn warnings_force_partial_status() {
        assert_eq!(completion_status("completed", true), "completed");
        assert_eq!(completion_status("completed", false), "partial");
        assert_eq!(completion_status("partial", false), "partial");
    }
}
