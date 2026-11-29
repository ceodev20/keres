//! Session model (Stage 9).
//!
//! The authoritative in-memory representation of an active Keres session and
//! its pages. Sessions are transient: they live exactly as long as their
//! runtime and carry only live automation state, never profile data (profiles
//! own persistent identity, runtimes own the browser process, sessions own the
//! active interaction — AGENTS.md §9/§11).

use serde::{Deserialize, Serialize};

use crate::runtime::id::{next_page_id, next_session_id};
use crate::runtime::model::{now_millis, Engine};

/// Deterministic session lifecycle states. Transitions are enforced by the
/// Session Manager; no session may rely on implicit state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    Created,
    Starting,
    Ready,
    Active,
    Idle,
    Closing,
    Closed,
    Failed,
    Interrupted,
    Recovering,
}

/// Browser UI pages (new-tab, settings, internal screens) can never be
/// automated: CDP refuses the attach and every later op fails with a
/// confusing session error. Page selection for AI runs must skip these.
/// `about:blank` stays drivable (navigations land there). Pure,
/// unit-tested.
pub fn is_privileged_page_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("about:") {
        return !lower.starts_with("about:blank");
    }
    lower.starts_with("chrome://")
        || lower.starts_with("chrome-search://")
        || lower.starts_with("edge://")
        || lower.starts_with("moz-")
        || lower.starts_with("view-source:")
}

/// Who controls the session. Ownership answers "who owns this session";
/// permissions answer "what that owner may do" — the two must never be merged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "lowercase",
    tag = "type",
    rename_all_fields = "camelCase"
)]
pub enum SessionOwner {
    User { id: Option<String> },
    Agent { id: String },
    Task { id: String },
    System,
    ApiClient { id: String },
}

/// Capability-level permissions evaluated before every privileged operation.
/// The central authorization layer (later stages) supplies the policy; this
/// stage establishes the boundary and defaults.
///
/// Automation permissions (Stage 10) separate browser actions from observation:
/// an owner may navigate and interact without reading cookies, or snapshot a
/// page without writing storage. Programmatic owners default to observation
/// only until the central authorization layer grants more (AGENTS.md §19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionPermission {
    SessionRead,
    SessionControl,
    PageList,
    PageCreate,
    PageClose,
    AutomationNavigate,
    AutomationInput,
    AutomationScreenshot,
    AutomationSnapshot,
    AutomationEvaluate,
    AutomationCookies,
    AutomationStorage,
    AutomationDownloads,
    AutomationNetworkObserve,
    AutomationNetworkBody,
    AutomationFileUpload,
    AutomationNetworkIntercept,
}

/// The permission set attached to a session, derived from its owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPermissions {
    pub session_read: bool,
    pub session_control: bool,
    pub page_list: bool,
    pub page_create: bool,
    pub page_close: bool,
    pub automation_navigate: bool,
    pub automation_input: bool,
    pub automation_screenshot: bool,
    pub automation_snapshot: bool,
    pub automation_evaluate: bool,
    pub automation_cookies: bool,
    pub automation_storage: bool,
    pub automation_downloads: bool,
    pub automation_network_observe: bool,
    pub automation_network_body: bool,
    pub automation_file_upload: bool,
    pub automation_network_intercept: bool,
}

impl SessionPermissions {
    pub fn full() -> Self {
        Self {
            session_read: true,
            session_control: true,
            page_list: true,
            page_create: true,
            page_close: true,
            automation_navigate: true,
            automation_input: true,
            automation_screenshot: true,
            automation_snapshot: true,
            automation_evaluate: true,
            automation_cookies: true,
            automation_storage: true,
            automation_downloads: true,
            automation_network_observe: true,
            automation_network_body: true,
            automation_file_upload: true,
            automation_network_intercept: true,
        }
    }

    /// Default permission boundary per owner. Local users and Keres itself
    /// receive full control; programmatic owners (agents, tasks, API clients)
    /// receive read/observe rights until the central authorization layer grants
    /// more (AGENTS.md §19). This is the honest Stage 10 default, not a product
    /// promise about future agent capabilities.
    pub fn for_owner(owner: &SessionOwner) -> Self {
        match owner {
            SessionOwner::User { .. } | SessionOwner::System => Self::full(),
            SessionOwner::Agent { .. }
            | SessionOwner::Task { .. }
            | SessionOwner::ApiClient { .. } => Self {
                session_read: true,
                session_control: false,
                page_list: true,
                page_create: false,
                page_close: false,
                // Programmatic owners can observe (snapshot, network
                // observation) but not drive the browser or read sensitive
                // data until central authorization grants more.
                automation_navigate: false,
                automation_input: false,
                automation_screenshot: false,
                automation_snapshot: true,
                automation_evaluate: false,
                automation_cookies: false,
                automation_storage: false,
                automation_downloads: false,
                automation_network_observe: true,
                automation_network_body: false,
                // File upload and network interception are privileged
                // automation: they can move local data or alter page behavior,
                // so programmatic owners never receive them by default.
                automation_file_upload: false,
                automation_network_intercept: false,
            },
        }
    }

    pub fn allows(&self, permission: SessionPermission) -> bool {
        match permission {
            SessionPermission::SessionRead => self.session_read,
            SessionPermission::SessionControl => self.session_control,
            SessionPermission::PageList => self.page_list,
            SessionPermission::PageCreate => self.page_create,
            SessionPermission::PageClose => self.page_close,
            SessionPermission::AutomationNavigate => self.automation_navigate,
            SessionPermission::AutomationInput => self.automation_input,
            SessionPermission::AutomationScreenshot => self.automation_screenshot,
            SessionPermission::AutomationSnapshot => self.automation_snapshot,
            SessionPermission::AutomationEvaluate => self.automation_evaluate,
            SessionPermission::AutomationCookies => self.automation_cookies,
            SessionPermission::AutomationStorage => self.automation_storage,
            SessionPermission::AutomationDownloads => self.automation_downloads,
            SessionPermission::AutomationNetworkObserve => self.automation_network_observe,
            SessionPermission::AutomationNetworkBody => self.automation_network_body,
            SessionPermission::AutomationFileUpload => self.automation_file_upload,
            SessionPermission::AutomationNetworkIntercept => self.automation_network_intercept,
        }
    }
}

/// What the running runtime (not the caller) can actually do. Capabilities
/// describe the engine; permissions describe the caller. A session exposes both,
/// honestly per engine — never a fabricated feature set (AGENTS.md §23/§48).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCapabilities {
    pub engine: Engine,
    pub protocol: String,
    /// Create/list/close pages are supported over this session's protocol.
    pub page_ops: bool,
    /// The session receives navigation lifecycle events (url/title changes).
    pub navigation_events: bool,
    /// Whether the session can declare the `navigator.webdriver` signal.
    /// Always `false` on stock engines (each has a fixed posture: clean
    /// Chromium presents false, BiDi Gecko is forced true, Camoufox masks
    /// false); a patched runtime may control it.
    pub webdriver_disclosure: bool,
    /// The `navigator.webdriver` value the browser reports in this session.
    pub webdriver_value: bool,
}

impl SessionCapabilities {
    pub fn for_engine(engine: Engine) -> Self {
        match engine {
            Engine::Chromium => Self {
                engine,
                protocol: "cdp".to_string(),
                page_ops: true,
                // Browser-level CDP emits `Target.targetInfoChanged` (url/title);
                // full per-page load lifecycle arrives with per-target sessions
                // (Stage 10).
                navigation_events: true,
                // Stage 30 (ADR-007 amendment): Keres never passes
                // `--enable-automation`, so a clean Chromium launch reports
                // `navigator.webdriver = false` and the signal is not
                // controllable — same fixed posture as the other engines.
                webdriver_disclosure: false,
                webdriver_value: false,
            },
            Engine::Gecko => Self {
                engine,
                protocol: "bidi".to_string(),
                page_ops: true,
                // BiDi surfaces the full navigation lifecycle.
                navigation_events: true,
                // BiDi requires the Remote Agent, which forces
                // `navigator.webdriver = true`; stock Gecko cannot mask it.
                webdriver_disclosure: false,
                webdriver_value: true,
            },
            Engine::Camoufox => Self {
                engine,
                protocol: "bidi".to_string(),
                page_ops: true,
                navigation_events: true,
                // Camoufox patches `navigator.webdriver` to always report
                // `false`; the disclosure setting is not representable.
                webdriver_disclosure: false,
                webdriver_value: false,
            },
        }
    }
}

/// Keres-level page. `page_id` is session-scoped and independent of the native
/// protocol identifier (`native_id`: CDP target id / BiDi context id), so the
/// rest of Keres never depends on protocol object identities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageModel {
    pub page_id: String,
    pub session_id: String,
    pub native_id: String,
    pub url: String,
    pub title: String,
    pub state: PageState,
    pub created_at_ms: u64,
}

/// Explicit page lifecycle states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PageState {
    Created,
    Loading,
    Ready,
    Active,
    Closing,
    Closed,
    Failed,
}

/// The authoritative in-memory session record.
#[derive(Debug, Clone)]
pub struct SessionModel {
    pub session_id: String,
    pub runtime_id: String,
    pub profile_id: Option<String>,
    pub engine: Engine,
    pub state: SessionState,
    pub owner: SessionOwner,
    pub permissions: SessionPermissions,
    pub capabilities: SessionCapabilities,
    pub pages: Vec<PageModel>,
    pub created_at_ms: u64,
    pub started_at_ms: Option<u64>,
    pub last_activity_at_ms: u64,
}

impl SessionModel {
    pub fn touch(&mut self) {
        self.last_activity_at_ms = now_millis();
    }

    pub fn descriptor(&self) -> SessionDescriptor {
        SessionDescriptor {
            session_id: self.session_id.clone(),
            runtime_id: self.runtime_id.clone(),
            profile_id: self.profile_id.clone(),
            engine: self.engine,
            state: self.state,
            owner: self.owner.clone(),
            capabilities: self.capabilities.clone(),
            page_count: self.pages.len(),
            created_at_ms: self.created_at_ms,
            started_at_ms: self.started_at_ms,
            last_activity_at_ms: self.last_activity_at_ms,
        }
    }
}

/// IPC-safe snapshot of a session.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDescriptor {
    pub session_id: String,
    pub runtime_id: String,
    pub profile_id: Option<String>,
    pub engine: Engine,
    pub state: SessionState,
    pub owner: SessionOwner,
    pub capabilities: SessionCapabilities,
    pub page_count: usize,
    pub created_at_ms: u64,
    pub started_at_ms: Option<u64>,
    pub last_activity_at_ms: u64,
}

/// Allocates a unique, never-reused session id.
pub fn allocate_session_id() -> String {
    next_session_id()
}

/// Allocates a unique, session-scoped page id.
pub fn allocate_page_id() -> String {
    next_page_id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_states_serialize_as_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&SessionState::Interrupted).unwrap(),
            "\"INTERRUPTED\""
        );
        assert_eq!(
            serde_json::to_string(&SessionState::Recovering).unwrap(),
            "\"RECOVERING\""
        );
    }

    #[test]
    fn owner_serializes_with_type_tag() {
        let owner = SessionOwner::Agent {
            id: "agent_1".to_string(),
        };
        let json = serde_json::to_value(&owner).unwrap();
        assert_eq!(json["type"], "agent");
        assert_eq!(json["id"], "agent_1");
    }

    #[test]
    fn local_user_and_system_get_full_permissions() {
        assert!(
            SessionPermissions::for_owner(&SessionOwner::User { id: None })
                .allows(SessionPermission::PageCreate)
        );
        assert!(SessionPermissions::for_owner(&SessionOwner::System)
            .allows(SessionPermission::SessionControl));
    }

    #[test]
    fn programmatic_owners_start_read_only() {
        let perms = SessionPermissions::for_owner(&SessionOwner::Task {
            id: "task_1".to_string(),
        });
        assert!(perms.allows(SessionPermission::SessionRead));
        assert!(perms.allows(SessionPermission::PageList));
        assert!(!perms.allows(SessionPermission::PageCreate));
        assert!(!perms.allows(SessionPermission::PageClose));
        assert!(!perms.allows(SessionPermission::SessionControl));
    }

    #[test]
    fn programmatic_owners_get_observation_only_automation() {
        let perms = SessionPermissions::for_owner(&SessionOwner::Agent {
            id: "agent_1".to_string(),
        });
        assert!(perms.allows(SessionPermission::AutomationSnapshot));
        assert!(perms.allows(SessionPermission::AutomationNetworkObserve));
        assert!(!perms.allows(SessionPermission::AutomationNavigate));
        assert!(!perms.allows(SessionPermission::AutomationInput));
        assert!(!perms.allows(SessionPermission::AutomationEvaluate));
        assert!(!perms.allows(SessionPermission::AutomationCookies));
        assert!(!perms.allows(SessionPermission::AutomationStorage));
    }

    #[test]
    fn privileged_page_urls_are_undrivable() {
        for url in [
            "chrome://newtab/",
            "chrome://new-tab-page/",
            "chrome-search://local-ntp/local-ntp.html",
            "edge://settings/",
            "about:newtab",
            "moz-about:home",
            "view-source:https://example.com/",
            "  CHROME://SETTINGS  ",
        ] {
            assert!(is_privileged_page_url(url), "{url}");
        }
        for url in [
            "https://www.nairaland.com/",
            "about:blank",
            "",
            "data:text/html,<h1>hi</h1>",
        ] {
            assert!(!is_privileged_page_url(url), "{url}");
        }
    }

    #[test]
    fn local_users_get_full_automation() {
        let perms = SessionPermissions::for_owner(&SessionOwner::User { id: None });
        assert!(perms.allows(SessionPermission::AutomationNavigate));
        assert!(perms.allows(SessionPermission::AutomationInput));
        assert!(perms.allows(SessionPermission::AutomationEvaluate));
        assert!(perms.allows(SessionPermission::AutomationCookies));
        assert!(perms.allows(SessionPermission::AutomationStorage));
    }

    #[test]
    fn capabilities_are_honest_per_engine() {
        // Stage 30: no stock engine discloses automation anymore — Chromium
        // launches clean (false, fixed), Gecko is forced true by BiDi,
        // Camoufox masks false.
        assert!(!SessionCapabilities::for_engine(Engine::Chromium).webdriver_disclosure);
        assert!(!SessionCapabilities::for_engine(Engine::Chromium).webdriver_value);
        assert!(!SessionCapabilities::for_engine(Engine::Gecko).webdriver_disclosure);
        assert!(!SessionCapabilities::for_engine(Engine::Camoufox).webdriver_disclosure);
        assert!(!SessionCapabilities::for_engine(Engine::Camoufox).webdriver_value);
        assert_eq!(
            SessionCapabilities::for_engine(Engine::Gecko).protocol,
            "bidi"
        );
    }

    #[test]
    fn descriptor_exposes_page_count_not_page_content() {
        let model = SessionModel {
            session_id: "s_1".to_string(),
            runtime_id: "rt_1".to_string(),
            profile_id: Some("profile_1".to_string()),
            engine: Engine::Chromium,
            state: SessionState::Active,
            owner: SessionOwner::User { id: None },
            permissions: SessionPermissions::full(),
            capabilities: SessionCapabilities::for_engine(Engine::Chromium),
            pages: vec![PageModel {
                page_id: "page_1".to_string(),
                session_id: "s_1".to_string(),
                native_id: "target-1".to_string(),
                url: "https://example.com".to_string(),
                title: "Example".to_string(),
                state: PageState::Ready,
                created_at_ms: 1,
            }],
            created_at_ms: 1,
            started_at_ms: Some(2),
            last_activity_at_ms: 2,
        };
        let json = serde_json::to_value(model.descriptor()).unwrap();
        assert_eq!(json["sessionId"], "s_1");
        assert_eq!(json["pageCount"], 1);
        assert_eq!(json["engine"], "chromium");
    }

    #[test]
    fn page_ids_are_unique_and_prefixed() {
        assert!(allocate_page_id().starts_with("page_"));
        assert_ne!(allocate_page_id(), allocate_page_id());
    }
}
