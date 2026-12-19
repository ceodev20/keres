//! Automation model (Stage 10).
//!
//! Keres-owned domain objects for the engine-neutral Automation API. These
//! types are what every consumer (desktop UX, CLI, MCP, agents, Playwright
//! compatibility) talks to; protocol-specific identifiers (CDP target ids /
//! object ids, BiDi context ids / shared ids) never appear in the model.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::runtime::id::next_action_id;

/// How an element is targeted by an operation: either resolved from a
/// [`Locator`] at operation time (fresh, resilient) or via an ephemeral
/// [`SnapshotElement`] reference id (fast, AI-friendly). Refs are session- and
/// page-scoped and are invalidated when the page navigates or closes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ElementTarget {
    Locator {
        locator: Locator,
    },
    Ref {
        ref_id: String,
    },
    /// An element inside an `<iframe>`: `frame` selects the iframe element
    /// itself, `locator` selects the target element within that frame's
    /// document (cross-origin safe). Snapshot refs do not exist for frames.
    Frame {
        frame: Locator,
        locator: Locator,
    },
}

/// Engine-neutral element locator. Resolution semantics are Keres-owned and
/// translated per protocol by the engine adapters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Locator {
    Css {
        selector: String,
    },
    XPath {
        expression: String,
    },
    Text {
        text: String,
        exact: bool,
    },
    Role {
        role: String,
        name: Option<String>,
    },
    Label {
        text: String,
    },
    Placeholder {
        text: String,
    },
    TestId {
        id: String,
    },
    /// A descendant chain: every part after the first must match INSIDE the
    /// match of the part before it (Playwright's `>>` separator).
    ///
    /// Chains exist because the Playwright selector language is a server-side
    /// contract — the client sends a selector string, and the server resolves
    /// it. Keeping the chain engine-neutral means both protocol adapters
    /// resolve it identically, and the Keres-native client can use the same
    /// construct.
    Chained {
        parts: Vec<Locator>,
    },
}

/// Navigation completion policy. `network_idle` is a reserved forward contract;
/// not every engine can express it, so it is capability-gated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NavigationWaitUntil {
    Commit,
    DomContentLoaded,
    #[default]
    Load,
    #[serde(rename = "network_idle")]
    NetworkIdle,
}

/// Keres-neutral result of a navigation operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigationResult {
    pub page_id: String,
    pub url: String,
    pub status: NavigationStatus,
    pub title: Option<String>,
    pub http_status: Option<u16>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NavigationStatus {
    Completed,
    Failed,
    Timeout,
    Aborted,
}

/// The lifecycle outcome of an automation action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ActionStatus {
    Completed,
    Failed,
    Cancelled,
    Timeout,
}

/// Structured result for every automation action. `data` carries
/// operation-specific payloads (evaluation results, snapshots, ...); `error`
/// is a Keres error DTO when the action failed. Values never include secrets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub action_id: String,
    pub status: ActionStatus,
    pub duration_ms: u64,
    pub data: Option<serde_json::Value>,
    pub error: Option<crate::errors::KeresErrorDto>,
}

impl ActionResult {
    pub fn completed(action_id: String, started_ms: u64, data: Option<serde_json::Value>) -> Self {
        Self {
            action_id,
            status: ActionStatus::Completed,
            duration_ms: now_ms() - started_ms,
            data,
            error: None,
        }
    }
}

/// Limits applied to page snapshots so results stay small and deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotLimits {
    #[serde(default = "default_max_elements")]
    pub max_elements: usize,
    #[serde(default = "default_max_text_length")]
    pub max_text_length: usize,
    #[serde(default)]
    pub interactive_only: bool,
    #[serde(default)]
    pub visible_only: bool,
}

fn default_max_elements() -> usize {
    200
}

fn default_max_text_length() -> usize {
    200
}

impl Default for SnapshotLimits {
    fn default() -> Self {
        Self {
            max_elements: default_max_elements(),
            max_text_length: default_max_text_length(),
            interactive_only: false,
            visible_only: false,
        }
    }
}

/// A single element in a page snapshot. Refs are usable as `ElementTarget::Ref`
/// for immediate follow-up actions (Playwright-MCP style); they are ephemeral.
/// `selector` is a stable CSS path used internally to re-resolve the element;
/// it is honest locator metadata, not a protocol identifier.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotElement {
    pub ref_id: String,
    pub tag: String,
    pub role: Option<String>,
    pub name: Option<String>,
    pub text: Option<String>,
    pub value: Option<String>,
    pub states: ElementStates,
    pub attributes: std::collections::BTreeMap<String, String>,
    pub selector: Option<String>,
    pub children: Vec<SnapshotElement>,
}

/// Honest element states a snapshot can report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElementStates {
    #[serde(default)]
    pub visible: bool,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub editable: bool,
}

/// A normalized, machine-readable view of a page optimized for automation and
/// AI consumption — never a raw DOM dump.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSnapshot {
    pub page_id: String,
    pub url: String,
    pub title: String,
    pub elements: Vec<SnapshotElement>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScreenshotMode {
    Viewport,
    FullPage,
    Element,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ScreenshotFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotOptions {
    pub mode: ScreenshotMode,
    pub format: ScreenshotFormat,
    pub quality: Option<u8>,
    pub full_page: bool,
}

impl Default for ScreenshotOptions {
    fn default() -> Self {
        Self {
            mode: ScreenshotMode::Viewport,
            format: ScreenshotFormat::Png,
            quality: None,
            full_page: false,
        }
    }
}

/// Screenshot payload transferred over IPC as base64. Never logged.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotData {
    pub format: ScreenshotFormat,
    pub mime: String,
    pub base64: String,
    pub width: u32,
    pub height: u32,
}

/// Keres cookie representation. Values are sensitive and must never be logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieModel {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    pub expires_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StorageType {
    Local,
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageEntry {
    pub key: String,
    pub value: String,
}

/// A browser dialog observed through the automation layer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogInfo {
    pub page_id: String,
    pub kind: DialogKind,
    pub message: String,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
    BeforeUnload,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadHandle {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub mime: Option<String>,
    pub state: DownloadState,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DownloadState {
    InProgress,
    Completed,
    Failed,
    Cancelled,
}

/// A frame within a page. `frame_id` is the native frame identifier kept
/// opaque to consumers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameInfo {
    pub frame_id: String,
    pub parent_id: Option<String>,
    pub url: String,
    pub name: Option<String>,
}

/// Network observation summary. Keres observes request/response metadata only;
/// bodies are never captured by default (privacy, AGENTS.md §22).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkRequestSummary {
    pub request_id: String,
    pub url: String,
    pub method: String,
    pub resource_type: Option<String>,
    pub mime: Option<String>,
    pub status: Option<u16>,
    pub started_at_ms: u64,
    pub completed_at_ms: Option<u64>,
    pub failed: bool,
    /// Raw request headers captured for transport-context sniffing. This is
    /// deliberately never serialized through the public network summaries:
    /// headers can carry Authorization/session material. Only the internal
    /// request-context operation reads it.
    #[serde(default, skip_serializing)]
    pub request_headers: BTreeMap<String, String>,
}

/// Internal transport context captured from a real browser document request.
/// Values are sensitive and must stay in Rust; scripts only receive header/cookie
/// NAMES, never values. No `Debug` impl on purpose.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRequestContext {
    pub url: String,
    pub method: String,
    pub request_headers: BTreeMap<String, String>,
    pub cookies: Vec<CookieModel>,
    pub captured_at_ms: u64,
}

/// Condition a wait-for-selector operation resolves against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WaitForSelectorState {
    Visible,
    Hidden,
    Attached,
    Detached,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LoadState {
    DomContentLoaded,
    Load,
    NetworkIdle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UrlPattern {
    /// Internally-tagged newtype variants cannot carry plain strings through
    /// serde, so patterns are struct variants (`{"type":"exact","value":…}`).
    Exact {
        value: String,
    },
    Glob {
        value: String,
    },
    Contains {
        value: String,
    },
}

/// A captured response body from a page's own network activity. Bodies are
/// sensitive: they are returned in memory only, never logged, and the caller
/// decides whether to save them. `truncated` is honest about the byte cap.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkCaptureData {
    pub request_id: String,
    pub url: String,
    pub method: String,
    pub status: Option<u16>,
    pub mime: Option<String>,
    pub body: String,
    pub truncated: bool,
}

/// The complete, typed set of automation operations. A single structured
/// tagged enum (not a generic stringly-typed executor) keeps the IPC surface
/// small and lets Stage 11 map MCP tools directly onto it.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum AutomationOperation {
    Navigate {
        page_id: String,
        url: String,
        wait_until: Option<NavigationWaitUntil>,
    },
    Reload {
        page_id: String,
    },
    Back {
        page_id: String,
    },
    Forward {
        page_id: String,
    },
    Click {
        page_id: String,
        target: ElementTarget,
        click_count: Option<u32>,
    },
    DoubleClick {
        page_id: String,
        target: ElementTarget,
    },
    Fill {
        page_id: String,
        target: ElementTarget,
        value: String,
    },
    TypeText {
        page_id: String,
        target: ElementTarget,
        text: String,
    },
    Press {
        page_id: String,
        target: ElementTarget,
        key: String,
    },
    SelectOption {
        page_id: String,
        target: ElementTarget,
        values: Vec<String>,
    },
    Check {
        page_id: String,
        target: ElementTarget,
    },
    Uncheck {
        page_id: String,
        target: ElementTarget,
    },
    Hover {
        page_id: String,
        target: ElementTarget,
    },
    Focus {
        page_id: String,
        target: ElementTarget,
    },
    Blur {
        page_id: String,
        target: ElementTarget,
    },
    Scroll {
        page_id: String,
        x: i64,
        y: i64,
    },
    ScrollIntoView {
        page_id: String,
        target: ElementTarget,
    },
    KeyDown {
        page_id: String,
        key: String,
    },
    KeyUp {
        page_id: String,
        key: String,
    },
    InsertText {
        page_id: String,
        text: String,
    },
    MouseMove {
        page_id: String,
        x: f64,
        y: f64,
    },
    MouseClick {
        page_id: String,
        x: f64,
        y: f64,
        click_count: u32,
    },
    MouseDown {
        page_id: String,
    },
    MouseUp {
        page_id: String,
    },
    Wheel {
        page_id: String,
        delta_x: f64,
        delta_y: f64,
    },
    WaitForSelector {
        page_id: String,
        locator: Locator,
        state: WaitForSelectorState,
        timeout_ms: Option<u64>,
    },
    WaitForUrl {
        page_id: String,
        pattern: UrlPattern,
        timeout_ms: Option<u64>,
    },
    WaitForLoadState {
        page_id: String,
        state: LoadState,
        timeout_ms: Option<u64>,
    },
    WaitForFunction {
        page_id: String,
        script: String,
        timeout_ms: Option<u64>,
    },
    WaitForTimeout {
        page_id: String,
        ms: u64,
    },
    Evaluate {
        page_id: String,
        script: String,
    },
    /// Evaluate a script inside an iframe's own document. Unlike the
    /// frame-aware element actions, this works cross-origin because the
    /// engine executes it in the child frame's JS context.
    EvaluateInFrame {
        page_id: String,
        frame: Locator,
        script: String,
    },
    Snapshot {
        page_id: String,
        limits: Option<SnapshotLimits>,
    },
    Screenshot {
        page_id: String,
        options: ScreenshotOptions,
    },
    ScreenshotElement {
        page_id: String,
        target: ElementTarget,
        format: ScreenshotFormat,
        quality: Option<u8>,
    },
    GetText {
        page_id: String,
        target: ElementTarget,
    },
    GetAttribute {
        page_id: String,
        target: ElementTarget,
        name: String,
    },
    GetProperty {
        page_id: String,
        target: ElementTarget,
        name: String,
    },
    GetHtml {
        page_id: String,
        target: ElementTarget,
    },
    IsVisible {
        page_id: String,
        target: ElementTarget,
    },
    IsEnabled {
        page_id: String,
        target: ElementTarget,
    },
    IsChecked {
        page_id: String,
        target: ElementTarget,
    },
    IsEditable {
        page_id: String,
        target: ElementTarget,
    },
    /// Counts the elements a target matches. Read-only inspection.
    ///
    /// This exists because Playwright resolves selectors server-side and
    /// enforces *strict mode*: an ambiguous selector is an error, not a
    /// silent "first match wins". The count is what makes that check
    /// possible without changing the meaning of every other operation.
    CountMatches {
        page_id: String,
        target: ElementTarget,
    },
    GetCookies {
        page_id: String,
    },
    SetCookie {
        page_id: String,
        cookie: CookieModel,
    },
    DeleteCookie {
        page_id: String,
        name: String,
        url: String,
    },
    ClearCookies {
        page_id: String,
    },
    GetStorage {
        page_id: String,
        storage_type: StorageType,
    },
    SetStorage {
        page_id: String,
        storage_type: StorageType,
        key: String,
        value: String,
    },
    RemoveStorage {
        page_id: String,
        storage_type: StorageType,
        key: String,
    },
    ClearStorage {
        page_id: String,
        storage_type: StorageType,
    },
    ListFrames {
        page_id: String,
    },
    DialogAccept {
        page_id: String,
    },
    DialogDismiss {
        page_id: String,
    },
    DialogInput {
        page_id: String,
        text: String,
    },
    ListDownloads,
    ListNetworkRequests {
        page_id: String,
    },
    /// Capture the browser's real document request headers and cookies so a
    /// script can replay the request through its HTTP client. Results are
    /// sensitive and consumed only by the internal script bridge, never by
    /// MCP or the public network summary surface.
    InspectRequestContext {
        page_id: String,
        url: Option<String>,
    },
    /// Wait for a page request matching `url_pattern` to finish, then read
    /// its response body. Bodies are opt-in and capped by the caller.
    WaitForResponse {
        page_id: String,
        url_pattern: String,
        method: Option<String>,
        timeout_ms: Option<u64>,
        max_bytes: Option<usize>,
        /// When true, a request that already completed before the wait began
        /// can satisfy the capture. Useful immediately after a navigation that
        /// already triggered the API; the URL pattern keeps it scoped.
        #[serde(default)]
        include_existing: bool,
    },
    /// Sets the files of an `<input type="file">`. Paths must be absolute and
    /// are read by the BROWSER process, never by Keres. Advanced tier.
    SetInputFiles {
        page_id: String,
        target: ElementTarget,
        files: Vec<String>,
    },
    /// Exports the Playwright `storageState` shape for the page's origin:
    /// cookies plus local/session storage. Advanced tier.
    ExportStorageState {
        page_id: String,
    },
    /// Imports a [`StorageStateModel`]: cookies apply browser-wide; origin
    /// storage entries apply only to the targeted page when its origin
    /// matches (never navigates as a side effect). Advanced tier.
    ImportStorageState {
        page_id: String,
        state: StorageStateModel,
    },
    /// Registers a declarative network route. Requests matching `pattern`
    /// are aborted or fulfilled per [`RouteAction`]; non-matching requests
    /// continue untouched. Advanced tier.
    AddRoute {
        page_id: String,
        pattern: UrlPattern,
        action: RouteAction,
    },
    /// Removes routes. Without a pattern, every route on the page is removed.
    ClearRoutes {
        page_id: String,
        pattern: Option<UrlPattern>,
    },
    Batch {
        actions: Vec<BatchAction>,
    },
}

/// What Keres does with a network request matched by a route. Declarative by
/// design: rules are registered up front, never decided per request from a
/// client callback (one governed contract, no pause/resume round trips).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RouteAction {
    /// Block the request (network-level failure).
    Abort,
    /// Answer the request without it reaching the network. Bodies are base64
    /// and capped at the gateway frame budget.
    Fulfill {
        status: u16,
        #[serde(default)]
        headers: std::collections::BTreeMap<String, String>,
        #[serde(default)]
        body_base64: Option<String>,
    },
}

/// One origin's web storage in a [`StorageStateModel`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageOriginState {
    pub origin: String,
    #[serde(default)]
    pub local_storage: Vec<StorageEntry>,
    #[serde(default)]
    pub session_storage: Vec<StorageEntry>,
}

/// The Playwright-compatible `storageState` document: cookies plus per-origin
/// storage. Cookie values are sensitive and must never be logged (§22).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageStateModel {
    #[serde(default)]
    pub cookies: Vec<CookieModel>,
    #[serde(default)]
    pub origins: Vec<StorageOriginState>,
}

/// A batch action executed by [`AutomationOperation::Batch`]. Preserves
/// ordering and per-action identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchAction {
    pub action_id: Option<String>,
    pub operation: Box<AutomationOperation>,
}

/// Outcome of a batch. Browser actions are not transactional: execution stops
/// at the first failure and the result reports exactly what ran.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    pub completed: usize,
    pub failed: bool,
    pub remaining: usize,
    pub results: Vec<ActionResult>,
}

/// One automation request from a caller. `action_id` may be supplied by the
/// caller for correlation or generated by Keres.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationRequest {
    pub session_id: String,
    pub action_id: Option<String>,
    pub operation: AutomationOperation,
}

/// Default timeout values applied when a caller does not specify one.
#[allow(dead_code)]
pub mod timeouts {
    /// Full-load navigation budget. Real content pages (news/forum ads,
    /// trackers) routinely keep `readyState` at interactive past 30 s; replay
    /// only needs the DOM, so callers use DomContentLoaded unless they ask
    /// for a full load explicitly.
    pub const NAVIGATION_MS: u64 = 60_000;
    pub const ACTION_MS: u64 = 10_000;
    pub const EVALUATE_MS: u64 = 30_000;
    pub const WAIT_MS: u64 = 30_000;
    pub const WAIT_INTERVAL_MS: u64 = 100;
}

/// Allocates an action id, optionally honoring a caller-supplied one.
pub fn allocate_action_id(requested: Option<String>) -> String {
    requested.unwrap_or_else(next_action_id)
}

fn now_ms() -> u64 {
    crate::runtime::model::now_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locator_serializes_with_type_tag() {
        let locator = Locator::Role {
            role: "button".to_string(),
            name: Some("Submit".to_string()),
        };
        let json = serde_json::to_value(&locator).unwrap();
        assert_eq!(json["type"], "role");
        assert_eq!(json["role"], "button");
        assert_eq!(json["name"], "Submit");
    }

    #[test]
    fn element_target_supports_locator_and_ref() {
        let locator_target = ElementTarget::Locator {
            locator: Locator::Css {
                selector: "#submit".to_string(),
            },
        };
        let json = serde_json::to_value(&locator_target).unwrap();
        assert_eq!(json["type"], "locator");
        assert_eq!(json["locator"]["type"], "css");
        assert_eq!(json["locator"]["selector"], "#submit");
        let ref_target = ElementTarget::Ref {
            ref_id: "el_1".to_string(),
        };
        let json = serde_json::to_value(&ref_target).unwrap();
        assert_eq!(json["type"], "ref");
        assert_eq!(json["refId"], "el_1");
    }

    #[test]
    fn operation_serializes_and_deserializes() {
        let op = AutomationOperation::Navigate {
            page_id: "page_1".to_string(),
            url: "https://example.com".to_string(),
            wait_until: None,
        };
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["type"], "navigate");
        assert_eq!(json["pageId"], "page_1");
        let roundtrip: AutomationOperation = serde_json::from_value(json).unwrap();
        assert!(
            matches!(roundtrip, AutomationOperation::Navigate { url, .. } if url == "https://example.com")
        );
    }

    #[test]
    fn snapshot_limits_default_to_sane_values() {
        let limits = SnapshotLimits::default();
        assert_eq!(limits.max_elements, 200);
        assert_eq!(limits.max_text_length, 200);
        assert!(!limits.interactive_only);
        assert!(!limits.visible_only);
    }

    #[test]
    fn screenshot_element_operation_serializes() {
        let op = AutomationOperation::ScreenshotElement {
            page_id: "page_1".to_string(),
            target: ElementTarget::Ref {
                ref_id: "el_1".to_string(),
            },
            format: ScreenshotFormat::Png,
            quality: None,
        };
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["type"], "screenshotElement");
        assert_eq!(json["target"]["type"], "ref");
        let roundtrip: AutomationOperation = serde_json::from_value(json).unwrap();
        assert!(matches!(
            roundtrip,
            AutomationOperation::ScreenshotElement { .. }
        ));
    }

    #[test]
    fn action_id_honors_caller_supplied_value() {
        assert_eq!(allocate_action_id(Some("custom_1".to_string())), "custom_1");
        assert!(allocate_action_id(None).starts_with("action_"));
    }

    #[test]
    fn wait_until_defaults_to_load() {
        assert_eq!(NavigationWaitUntil::default(), NavigationWaitUntil::Load);
    }

    #[test]
    fn frame_target_serializes_with_frame_and_inner_locators() {
        let target = ElementTarget::Frame {
            frame: Locator::Css {
                selector: "#payment".to_string(),
            },
            locator: Locator::Css {
                selector: "input#cc".to_string(),
            },
        };
        let json = serde_json::to_value(&target).unwrap();
        assert_eq!(json["type"], "frame");
        assert_eq!(json["frame"]["selector"], "#payment");
        assert_eq!(json["locator"]["selector"], "input#cc");
        let roundtrip: ElementTarget = serde_json::from_value(json).unwrap();
        assert!(matches!(roundtrip, ElementTarget::Frame { .. }));
    }

    #[test]
    fn route_actions_round_trip_through_json() {
        for action in [
            RouteAction::Abort,
            RouteAction::Fulfill {
                status: 200,
                headers: [("content-type".to_string(), "application/json".to_string())]
                    .into_iter()
                    .collect(),
                body_base64: Some("e30=".to_string()),
            },
        ] {
            let json = serde_json::to_value(&action).unwrap();
            let roundtrip: RouteAction = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(roundtrip, action);
            if let RouteAction::Fulfill { .. } = roundtrip {
                assert_eq!(json["kind"], "fulfill");
            }
        }
    }

    #[test]
    fn set_input_files_and_storage_state_serialize() {
        let op = AutomationOperation::SetInputFiles {
            page_id: "page_1".to_string(),
            target: ElementTarget::Locator {
                locator: Locator::Css {
                    selector: "input[type=file]".to_string(),
                },
            },
            files: vec!["C:\\tmp\\a.png".to_string()],
        };
        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["type"], "setInputFiles");
        assert_eq!(json["files"][0], "C:\\tmp\\a.png");

        let state = StorageStateModel {
            cookies: Vec::new(),
            origins: vec![StorageOriginState {
                origin: "https://example.com".to_string(),
                local_storage: vec![StorageEntry {
                    key: "k".to_string(),
                    value: "v".to_string(),
                }],
                session_storage: Vec::new(),
            }],
        };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["origins"][0]["origin"], "https://example.com");
        let state_op = AutomationOperation::ImportStorageState {
            page_id: "page_1".to_string(),
            state,
        };
        let json = serde_json::to_value(&state_op).unwrap();
        assert_eq!(json["type"], "importStorageState");
        assert_eq!(json["state"]["origins"][0]["localStorage"][0]["key"], "k");
    }

    #[test]
    fn url_pattern_round_trips_through_json() {
        // Internally-tagged newtype variants cannot carry plain strings
        // through serde; the struct-variant shape must survive a round trip.
        for pattern in [
            UrlPattern::Exact {
                value: "https://example.com/".to_string(),
            },
            UrlPattern::Glob {
                value: "https://x/*/pricing".to_string(),
            },
            UrlPattern::Contains {
                value: "pricing".to_string(),
            },
        ] {
            let json = serde_json::to_value(&pattern).unwrap();
            let roundtrip: UrlPattern = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(roundtrip, pattern);
        }
        let glob = serde_json::json!({ "type": "glob", "value": "https://x/*" });
        let parsed: UrlPattern = serde_json::from_value(glob).unwrap();
        assert!(matches!(parsed, UrlPattern::Glob { .. }));
    }

    #[test]
    fn request_headers_never_enter_public_network_summaries() {
        let summary = NetworkRequestSummary {
            request_id: "req_1".to_string(),
            url: "https://example.com/".to_string(),
            method: "GET".to_string(),
            resource_type: Some("Document".to_string()),
            mime: None,
            status: Some(200),
            started_at_ms: 1,
            completed_at_ms: Some(2),
            failed: false,
            request_headers: BTreeMap::from([
                ("cookie".to_string(), "secret=value".to_string()),
                ("authorization".to_string(), "Bearer secret".to_string()),
            ]),
        };
        let json = serde_json::to_string(&summary).unwrap();
        assert!(!json.contains("secret"), "{json}");
        assert!(!json.contains("requestHeaders"), "{json}");
        assert!(json.contains("req_1"));
    }
}
