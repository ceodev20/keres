//! The seam between MCP tools and Keres managers.
//!
//! Tools never touch managers directly; they go through [`ToolBackend`]. The
//! production implementation ([`ManagerToolBackend`]) delegates to the real
//! Session/Profile/Automation managers. Tests inject fakes, keeping the whole
//! MCP layer hermetic (same pattern as the Stage 9/10 session factories).

use std::sync::Arc;

use serde_json::Value;

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationRequest};
use crate::errors::KeresError;
use crate::human::mcp_replay::{
    self, WorkflowReplayOutcome, WorkflowReplayRequest, WorkflowSummary,
};
use crate::human::recording::{HumanRecording, HumanRecordingStore};
use crate::profile::manager::ProfileManager;
use crate::profile::model::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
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
    /// Brings one page of a session to the front (recorder `tabSwitch`).
    fn activate_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError>;
    /// Best-effort cooperative cancellation of a running action (MCP
    /// `notifications/cancelled` maps onto this).
    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError>;

    fn profiles(&self) -> Vec<ProfileDescriptor>;
    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;
    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;
    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError>;
    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError>;
    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError>;
    fn delete_profile(&self, profile_id: &str, force: bool) -> Result<(), KeresError>;

    /// Saved-workflow metadata (values never included) for `workflow_list`.
    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError>;
    /// One saved workflow with secret-bearing step values redacted, for
    /// `workflow_get`. Replay executes server-side with the real values.
    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError>;
    /// Server-side workflow replay inside an MCP-owned session, for
    /// `workflow_replay`. Enforces session ownership + profile match.
    fn workflow_replay(
        &self,
        request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError>;

    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError>;
    fn automation_capabilities(
        &self,
        session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError>;

    /// Active workspace saved-files root. MCP tools that touch files resolve
    /// paths through this ONE sandbox; they never accept host paths.
    fn workspace_files_root(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// Whether the user enabled the ADR-100 workflow authoring grant.
    fn workflow_authoring_enabled(&self) -> bool {
        false
    }

    /// Dispatches one workflow authoring/capture/task/watch/file method to the
    /// shared authoring service. MCP handlers are thin adapters; tests and
    /// contexts without a workspace get an honest unavailable error.
    fn authoring_call(&self, _method: &str, _params: Value) -> Result<Value, KeresError> {
        Err(KeresError::internal(
            "workflow authoring is not available in this context",
        ))
    }
}

/// Production backend over the real Keres managers.
pub struct ManagerToolBackend {
    pub sessions: Arc<SessionManager>,
    pub profiles: Arc<ProfileManager>,
    pub automation: Arc<crate::automation::manager::AutomationManager>,
    pub human_recordings: Arc<HumanRecordingStore>,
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

    fn activate_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.sessions.activate_page(session_id, page_id)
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

    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.profiles.create(&request)
    }

    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.profiles.update(profile_id, &request)
    }

    fn delete_profile(&self, profile_id: &str, force: bool) -> Result<(), KeresError> {
        self.profiles.delete(profile_id, force)
    }

    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError> {
        Ok(self
            .human_recordings
            .list()?
            .iter()
            .map(mcp_replay::summarize)
            .collect())
    }

    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError> {
        Ok(mcp_replay::redacted_detail(
            &self.human_recordings.load(recording_id)?,
        ))
    }

    fn workflow_replay(
        &self,
        request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError> {
        mcp_replay::run_workflow(
            &self.automation,
            &self.sessions,
            &self.human_recordings,
            &request,
        )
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

/// Backend that resolves the workspace-scoped managers on every call while
/// keeping global session/automation services shared.
pub struct WorkspaceToolBackend {
    pub sessions: Arc<SessionManager>,
    pub automation: Arc<crate::automation::manager::AutomationManager>,
    pub workspaces: Arc<crate::state::WorkspaceRegistry>,
}

impl WorkspaceToolBackend {
    fn current(&self) -> ManagerToolBackend {
        let workspace = self.workspaces.active();
        ManagerToolBackend {
            sessions: Arc::clone(&self.sessions),
            profiles: Arc::clone(&workspace.profiles),
            automation: Arc::clone(&self.automation),
            human_recordings: Arc::clone(&workspace.human_recordings),
        }
    }
}

impl ToolBackend for WorkspaceToolBackend {
    fn list_sessions(&self) -> Vec<SessionDescriptor> {
        self.current().list_sessions()
    }
    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        self.current().session(session_id)
    }
    fn create_session(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
        permissions: SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError> {
        self.current()
            .create_session(runtime_id, owner, permissions)
    }
    fn close_session(&self, session_id: &str) -> Result<(), KeresError> {
        self.current().close_session(session_id)
    }
    fn pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError> {
        self.current().pages(session_id)
    }
    fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError> {
        self.current().create_page(session_id)
    }
    fn close_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.current().close_page(session_id, page_id)
    }
    fn activate_page(&self, session_id: &str, page_id: &str) -> Result<(), KeresError> {
        self.current().activate_page(session_id, page_id)
    }
    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError> {
        self.current().cancel_action(action_id)
    }
    fn profiles(&self) -> Vec<ProfileDescriptor> {
        self.current().profiles()
    }
    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.current().profile(profile_id)
    }
    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.current().launch_profile(profile_id)
    }
    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.current().stop_profile(profile_id)
    }
    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.current().create_profile(request)
    }
    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        self.current().update_profile(profile_id, request)
    }
    fn delete_profile(&self, profile_id: &str, force: bool) -> Result<(), KeresError> {
        self.current().delete_profile(profile_id, force)
    }
    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError> {
        self.current().workflow_summaries()
    }
    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError> {
        self.current().workflow_recording(recording_id)
    }
    fn workflow_replay(
        &self,
        request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError> {
        self.current().workflow_replay(request)
    }
    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        self.current().execute_automation(request)
    }
    fn automation_capabilities(
        &self,
        session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError> {
        self.current().automation_capabilities(session_id)
    }

    fn workspace_files_root(&self) -> Option<std::path::PathBuf> {
        Some(self.workspaces.active().storage.ai_files_dir.clone())
    }

    fn workflow_authoring_enabled(&self) -> bool {
        let workspace = self.workspaces.active();
        workspace
            .config
            .read()
            .map(|config| config.mcp.workflow_authoring)
            .unwrap_or(false)
    }

    fn authoring_call(&self, method: &str, params: Value) -> Result<Value, KeresError> {
        let workspace = self.workspaces.active();
        workspace.authoring.dispatch(method, params)
    }
}
