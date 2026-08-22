//! The seam between MCP tools and Keres managers.
//!
//! Tools never touch managers directly; they go through [`ToolBackend`]. The
//! production implementation ([`ManagerToolBackend`]) delegates to the real
//! Session/Profile/Automation managers. Tests inject fakes, keeping the whole
//! MCP layer hermetic (same pattern as the Stage 9/10 session factories).

use std::sync::Arc;

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationRequest};
use crate::errors::KeresError;
use crate::profile::manager::ProfileManager;
use crate::profile::model::ProfileDescriptor;
use crate::session::manager::SessionManager;
use crate::session::model::{PageModel, SessionDescriptor, SessionOwner, SessionPermissions};

/// Everything an MCP tool needs from the runtime, expressed in Keres types.
pub trait ToolBackend: Send + Sync {
    fn list_sessions(&self) -> Vec<SessionDescriptor>;
    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError>;
    /// Creates a session bound to a running runtime with explicit permissions
    /// (the user-granted access preset).
    fn create_session(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
        permissions: SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError>;
    fn close_session(&self, session_id: &str) -> Result<(), KeresError>;
    fn pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError>;
    fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError>;
    fn close_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError>;
    /// Best-effort cooperative cancellation of a running action (MCP
    /// `notifications/cancelled` maps onto this).
    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError>;

    fn profiles(&self) -> Vec<ProfileDescriptor>;
    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;
    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;
    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;

    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError>;
    fn automation_capabilities(
        &self,
        session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError>;
}

/// Production backend over the real Keres managers.
pub struct ManagerToolBackend {
    pub sessions: Arc<SessionManager>,
    pub profiles: Arc<ProfileManager>,
    pub automation: Arc<crate::automation::manager::AutomationManager>,
}
impl ToolBackend for ManagerToolBackend {
    fn list_sessions(&self) -> Vec<SessionDescriptor> {
        self.sessions.list_sessions()
    }

    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        self.sessions.get_session(session_id)
    }

    fn create_session(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
        permissions: SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError> {
        self.sessions
            .create_session_with_permissions(runtime_id, owner, permissions)
    }

    fn close_session(&self, session_id: &str) -> Result<(), KeresError> {
        self.sessions.close_session(session_id)
    }

    fn pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError> {
        self.sessions.list_pages(session_id)
    }

    fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError> {
        self.sessions.create_page(session_id)
    }

    fn close_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.sessions.close_page(session_id, page_id)
    }

    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError> {
        self.automation.cancel(action_id)
    }

    fn profiles(&self) -> Vec<ProfileDescriptor> {
        self.profiles.list()
    }

    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.profiles.get(profile_id)
    }

    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.profiles.launch(profile_id)
    }

    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.profiles.stop(profile_id)
    }

    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        self.automation.execute(request)
    }

    fn automation_capabilities(
        &self,
        session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError> {
        self.automation.capabilities(session_id)
    }
}
