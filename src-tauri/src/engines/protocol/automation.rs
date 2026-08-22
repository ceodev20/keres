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
    NavigationWaitUntil, NetworkRequestSummary, PageSnapshot, ScreenshotData, ScreenshotOptions,
    SnapshotLimits, StorageEntry, StorageType,
};
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// Opaque native element handle (CDP object id / BiDi shared id). Never exposed
/// to consumers; Keres element refs map to it in the manager's registry.
pub type NativeElementHandle = String;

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
