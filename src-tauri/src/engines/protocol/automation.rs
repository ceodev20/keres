//! Engine-neutral automation backend contract (Stage 10).
//!
//! [`AutomationBackend`] is what the Automation Manager talks to. It is
//! implemented by the protocol session adapters (`CdpSession` for Chromium,
//! `BidiSession` for Gecko and Camoufox) so automation operations share the
//! same persistent connection as the session layer. Every method takes a native
//! page id (CDP target id / BiDi context id) and returns Keres-owned model
//! types; protocol identifiers never leak upward.
//!
//! Each method defaults to `CAPABILITY_UNSUPPORTED`, so an adapter implements
//! only what its protocol genuinely supports and never silently substitutes a
//! different behavior (AGENTS.md §41/§48, ADR-007).

use serde_json::Value;

use crate::automation::model::{
    CookieModel, DialogInfo, DownloadHandle, FrameInfo, Locator, NavigationResult,
    NavigationWaitUntil, NetworkRequestSummary, PageRequestContext, PageSnapshot, RouteAction,
    ScreenshotData, ScreenshotOptions, SnapshotLimits, StorageEntry, StorageType, UrlPattern,
};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// Opaque native element handle (CDP object id / BiDi shared id). Never exposed
/// to consumers; Keres element refs map to it in the manager's registry.
pub type NativeElementHandle = String;

/// Marker for frame-scoped element handles. Handles are internal to the
/// backend seam (never exposed to consumers), so the encoding is opaque:
/// `<US><frame_id><US><css-selector>`. CSS-path selectors produced by
/// `js::resolve_selector_expression` never contain control characters.
const FRAME_HANDLE_MARKER: char = '\u{1}';

/// Encodes a frame-scoped element handle (element inside an `<iframe>`).
pub fn encode_frame_handle(frame_id: &str, selector: &str) -> String {
    format!(
        "{}{}{}{}",
        FRAME_HANDLE_MARKER, frame_id, FRAME_HANDLE_MARKER, selector
    )
}

/// Parses an element handle into `(frame scope, css selector)`.
pub fn parse_element_handle(handle: &str) -> (Option<&str>, &str) {
    match handle.strip_prefix(FRAME_HANDLE_MARKER) {
        Some(rest) => match rest.split_once(FRAME_HANDLE_MARKER) {
            Some((frame_id, selector)) => (Some(frame_id), selector),
            None => (None, handle),
        },
        None => (None, handle),
    }
}

/// The automation backend implemented by each protocol session adapter.
pub trait AutomationBackend: Send {
    /// The engine this backend serves.
    fn engine(&self) -> Engine;

    // --- navigation ---------------------------------------------------------

    fn navigate(
        &self,
        _native_page_id: &str,
        _url: &str,
        _wait: NavigationWaitUntil,
    ) -> Result<NavigationResult, KeresError> {
        Err(self.unsupported("navigation"))
    }

    fn reload(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("reload"))
    }

    fn go_back(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("back"))
    }

    fn go_forward(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("forward"))
    }

    // --- locators -----------------------------------------------------------

    /// Resolves a locator to an opaque native element handle for the page. A
    /// `not found` result is a `Ok(None)`-style signal via `element_not_found`
    /// error so callers can distinguish "not there" from transport failures.
    fn resolve_element(
        &self,
        _native_page_id: &str,
        _locator: &Locator,
    ) -> Result<NativeElementHandle, KeresError> {
        Err(self.unsupported("locators"))
    }

    /// Resolves an element inside an `<iframe>` selected by `frame_locator`.
    /// Returns a frame-scoped handle ([`encode_frame_handle`]); every
    /// selector-based action accepts such handles transparently.
    fn resolve_frame_element(
        &self,
        _native_page_id: &str,
        _frame_locator: &Locator,
        _inner_locator: &Locator,
    ) -> Result<NativeElementHandle, KeresError> {
        Err(self.unsupported("frame-scoped locators"))
    }

    /// Counts the elements a locator matches on the page.
    ///
    /// Used to enforce strict mode: an ambiguous selector must be an error,
    /// not a silent "first match wins" (the Playwright protocol's contract).
    fn count_matches(&self, _native_page_id: &str, _locator: &Locator) -> Result<u32, KeresError> {
        Err(self.unsupported("match counting"))
    }

    // --- element actions ----------------------------------------------------

    fn click(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _click_count: u32,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("click"))
    }

    fn double_click(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("double click"))
    }

    fn fill(&self, _native_page_id: &str, _handle: &str, _value: &str) -> Result<(), KeresError> {
        Err(self.unsupported("fill"))
    }

    fn type_text(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _text: &str,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("type"))
    }

    fn press(&self, _native_page_id: &str, _handle: &str, _key: &str) -> Result<(), KeresError> {
        Err(self.unsupported("press"))
    }

    fn select_option(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _values: &[String],
    ) -> Result<(), KeresError> {
        Err(self.unsupported("select option"))
    }

    fn check(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("check"))
    }

    fn uncheck(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("uncheck"))
    }

    fn hover(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("hover"))
    }

    fn focus(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("focus"))
    }

    fn blur(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("blur"))
    }

    fn scroll_into_view(&self, _native_page_id: &str, _handle: &str) -> Result<(), KeresError> {
        Err(self.unsupported("scroll into view"))
    }

    fn scroll(&self, _native_page_id: &str, _x: i64, _y: i64) -> Result<(), KeresError> {
        Err(self.unsupported("scroll"))
    }

    // --- keyboard / mouse ---------------------------------------------------

    fn key_down(&self, _native_page_id: &str, _key: &str) -> Result<(), KeresError> {
        Err(self.unsupported("key down"))
    }

    fn key_up(&self, _native_page_id: &str, _key: &str) -> Result<(), KeresError> {
        Err(self.unsupported("key up"))
    }

    fn insert_text(&self, _native_page_id: &str, _text: &str) -> Result<(), KeresError> {
        Err(self.unsupported("insert text"))
    }

    fn mouse_move(&self, _native_page_id: &str, _x: f64, _y: f64) -> Result<(), KeresError> {
        Err(self.unsupported("mouse move"))
    }

    fn mouse_click_at(
        &self,
        _native_page_id: &str,
        _x: f64,
        _y: f64,
        _click_count: u32,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("mouse click"))
    }

    fn mouse_down(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("mouse down"))
    }

    fn mouse_up(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("mouse up"))
    }

    fn wheel(&self, _native_page_id: &str, _delta_x: f64, _delta_y: f64) -> Result<(), KeresError> {
        Err(self.unsupported("wheel"))
    }

    // --- DOM accessors ------------------------------------------------------

    fn get_text(&self, _native_page_id: &str, _handle: &str) -> Result<String, KeresError> {
        Err(self.unsupported("get text"))
    }

    fn get_attribute(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _name: &str,
    ) -> Result<Option<String>, KeresError> {
        Err(self.unsupported("get attribute"))
    }

    fn get_property(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _name: &str,
    ) -> Result<Value, KeresError> {
        Err(self.unsupported("get property"))
    }

    fn get_html(&self, _native_page_id: &str, _handle: &str) -> Result<String, KeresError> {
        Err(self.unsupported("get html"))
    }

    fn is_visible(&self, _native_page_id: &str, _handle: &str) -> Result<bool, KeresError> {
        Err(self.unsupported("is visible"))
    }

    fn is_enabled(&self, _native_page_id: &str, _handle: &str) -> Result<bool, KeresError> {
        Err(self.unsupported("is enabled"))
    }

    fn is_checked(&self, _native_page_id: &str, _handle: &str) -> Result<bool, KeresError> {
        Err(self.unsupported("is checked"))
    }

    fn is_editable(&self, _native_page_id: &str, _handle: &str) -> Result<bool, KeresError> {
        Err(self.unsupported("is editable"))
    }

    // --- evaluation / snapshot / screenshot ---------------------------------

    fn evaluate(&self, _native_page_id: &str, _script: &str) -> Result<Value, KeresError> {
        Err(self.unsupported("evaluation"))
    }

    /// Evaluates a script inside the document of an iframe. `frame_locator`
    /// selects the iframe element in the parent document; the script then runs
    /// in the child frame's context, which makes cross-origin frames work
    /// without requiring same-origin DOM access from the parent.
    fn evaluate_in_frame(
        &self,
        _native_page_id: &str,
        _frame_locator: &Locator,
        _script: &str,
    ) -> Result<Value, KeresError> {
        Err(self.unsupported("frame evaluation"))
    }

    fn snapshot(
        &self,
        _native_page_id: &str,
        _limits: &SnapshotLimits,
    ) -> Result<PageSnapshot, KeresError> {
        Err(self.unsupported("snapshots"))
    }

    fn screenshot(
        &self,
        _native_page_id: &str,
        _options: &ScreenshotOptions,
    ) -> Result<ScreenshotData, KeresError> {
        Err(self.unsupported("screenshots"))
    }

    fn screenshot_element(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _format: &crate::automation::model::ScreenshotFormat,
        _quality: Option<u8>,
    ) -> Result<ScreenshotData, KeresError> {
        Err(self.unsupported("element screenshots"))
    }

    // --- cookies / storage --------------------------------------------------

    fn get_cookies(&self, _native_page_id: &str) -> Result<Vec<CookieModel>, KeresError> {
        Err(self.unsupported("cookies"))
    }

    fn get_all_cookies(&self, native_page_id: &str) -> Result<Vec<CookieModel>, KeresError> {
        self.get_cookies(native_page_id)
    }

    fn set_cookie(&self, _native_page_id: &str, _cookie: &CookieModel) -> Result<(), KeresError> {
        Err(self.unsupported("cookies"))
    }

    fn delete_cookie(
        &self,
        _native_page_id: &str,
        _name: &str,
        _url: &str,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("cookies"))
    }

    fn clear_cookies(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("cookies"))
    }

    fn get_storage(
        &self,
        _native_page_id: &str,
        _storage_type: StorageType,
    ) -> Result<Vec<StorageEntry>, KeresError> {
        Err(self.unsupported("storage"))
    }

    fn set_storage(
        &self,
        _native_page_id: &str,
        _storage_type: StorageType,
        _key: &str,
        _value: &str,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("storage"))
    }

    fn remove_storage(
        &self,
        _native_page_id: &str,
        _storage_type: StorageType,
        _key: &str,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("storage"))
    }

    fn clear_storage(
        &self,
        _native_page_id: &str,
        _storage_type: StorageType,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("storage"))
    }

    // --- frames / dialogs ---------------------------------------------------

    fn list_frames(&self, _native_page_id: &str) -> Result<Vec<FrameInfo>, KeresError> {
        Err(self.unsupported("frames"))
    }

    fn dialog_accept(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("dialogs"))
    }

    fn dialog_dismiss(&self, _native_page_id: &str) -> Result<(), KeresError> {
        Err(self.unsupported("dialogs"))
    }

    fn dialog_input(&self, _native_page_id: &str, _text: &str) -> Result<(), KeresError> {
        Err(self.unsupported("dialogs"))
    }

    /// The currently open dialogs per page (updated by the adapter's event
    /// watcher). Used for observation.
    fn open_dialogs(&self) -> Vec<DialogInfo> {
        Vec::new()
    }

    // --- downloads / network observation ------------------------------------

    fn list_downloads(&self) -> Result<Vec<DownloadHandle>, KeresError> {
        Err(self.unsupported("downloads"))
    }

    fn list_network_requests(
        &self,
        _native_page_id: &str,
    ) -> Result<Vec<NetworkRequestSummary>, KeresError> {
        Err(self.unsupported("network observation"))
    }

    /// Capture the real document request's URL, method, headers, and cookies.
    /// This is the privileged transport-sniffing seam: the default is honest
    /// unsupported, and adapters must never fabricate a context.
    fn inspect_request_context(
        &self,
        _native_page_id: &str,
        _url: Option<&str>,
    ) -> Result<PageRequestContext, KeresError> {
        Err(self.unsupported("request context inspection"))
    }

    /// Read a completed response body. This is the privileged half of network
    /// observation: callers must have the body-capture permission and the
    /// engine must support it. The default is honest unsupported.
    fn network_response_body(
        &self,
        _native_page_id: &str,
        _request_id: &str,
    ) -> Result<(String, bool), KeresError> {
        Err(self.unsupported("network response bodies"))
    }

    // --- Stage 12B: upload, routes, frame-scoped actions ---------------------

    /// Sets the files of an `<input type="file">` resolved from `handle`.
    /// The browser process reads the paths; Keres never opens them.
    fn set_input_files(
        &self,
        _native_page_id: &str,
        _handle: &str,
        _files: &[String],
    ) -> Result<(), KeresError> {
        Err(self.unsupported("file upload"))
    }

    /// Registers a declarative network route for the page's target.
    fn add_route(
        &self,
        _native_page_id: &str,
        _pattern: &UrlPattern,
        _action: &RouteAction,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("network interception"))
    }

    /// Removes matching network routes (all when `pattern` is `None`).
    fn clear_routes(
        &self,
        _native_page_id: &str,
        _pattern: Option<&UrlPattern>,
    ) -> Result<(), KeresError> {
        Err(self.unsupported("network interception"))
    }

    /// The Keres error produced when a capability is not implemented.
    fn unsupported(&self, capability: &str) -> KeresError {
        KeresError::automation_capability_unsupported(
            self.engine(),
            capability,
            Some("not implemented by this adapter's protocol"),
        )
    }
}

/// A protocol session that is both a page-lifecycle session and an automation
/// backend. The session layer stores this so the Automation Manager can reuse
/// the same live connection.
pub trait AutomationSession: crate::engines::protocol::BrowserSession + AutomationBackend {}

impl<T: crate::engines::protocol::BrowserSession + AutomationBackend> AutomationSession for T {}
