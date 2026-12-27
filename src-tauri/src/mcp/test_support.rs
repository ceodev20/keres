//! Shared hermetic fixtures for MCP layer tests (never compiled in release).
//!
//! The fake implements [`ToolBackend`] over plain data structures so the whole
//! MCP surface (server core + transports) is exercised without managers,
//! browsers, or network access — mirroring the Stage 9/10 factory-injection
//! pattern.

#![cfg(test)]

use std::sync::Mutex;

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationOperation, AutomationRequest};
use crate::config::McpAccessPreset;
use crate::errors::{ErrorCategory, KeresError};
use crate::human::mcp_replay::{
    self, WorkflowReplayOutcome, WorkflowReplayRequest, WorkflowSummary,
};
use crate::human::recording::HumanRecording;
use crate::mcp::backend::ToolBackend;
use crate::profile::model::{CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest};
use crate::runtime::model::Engine;
use crate::session::model::{
    PageModel, PageState, SessionCapabilities, SessionDescriptor, SessionOwner, SessionPermissions,
    SessionState,
};

/// Configurable fake. Tests mutate flags before wiring the server core.
pub struct FakeBackend {
    /// Makes `execute_automation` fail evaluate operations with an honest
    /// capability error (exercises the `-32002` mapping).
    pub fail_evaluation_capability: bool,
    /// Every executed operation, in order.
    pub executed: Mutex<Vec<AutomationOperation>>,
    /// Cancelled action ids, in order.
    pub cancelled: Mutex<Vec<String>>,
    /// Sessions reported by `list_sessions`.
    pub owned_session_ids: Mutex<Vec<String>>,
    /// Saved workflows served by `workflow_list` / `workflow_get`.
    pub workflows: Mutex<Vec<HumanRecording>>,
    /// Temp workspace root for upload tests (none = no workspace).
    pub workspace_root: Mutex<Option<std::path::PathBuf>>,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self {
            fail_evaluation_capability: false,
            executed: Mutex::new(Vec::new()),
            cancelled: Mutex::new(Vec::new()),
            owned_session_ids: Mutex::new(vec!["s1".to_string()]),
            workflows: Mutex::new(Vec::new()),
            workspace_root: Mutex::new(None),
        }
    }
}

impl FakeBackend {
    pub fn descriptor(session_id: &str) -> SessionDescriptor {
        SessionDescriptor {
            session_id: session_id.to_string(),
            runtime_id: format!("runtime_for_{session_id}"),
            profile_id: Some("profile_demo".to_string()),
            engine: Engine::Chromium,
            state: SessionState::Ready,
            owner: SessionOwner::ApiClient {
                id: "mcp_test".to_string(),
            },
            capabilities: SessionCapabilities::for_engine(Engine::Chromium),
            page_count: 1,
            created_at_ms: 1,
            started_at_ms: Some(1),
            last_activity_at_ms: 1,
        }
    }

    pub fn page(session_id: &str) -> PageModel {
        PageModel {
            page_id: format!("{session_id}_page_1"),
            session_id: session_id.to_string(),
            native_id: "native".to_string(),
            url: "about:blank".to_string(),
            title: String::new(),
            state: PageState::Ready,
            created_at_ms: 1,
        }
    }
}

impl ToolBackend for FakeBackend {
    fn workspace_files_root(&self) -> Option<std::path::PathBuf> {
        self.workspace_root
            .lock()
            .ok()
            .and_then(|root| root.clone())
    }

    fn list_sessions(&self) -> Vec<SessionDescriptor> {
        self.owned_session_ids
            .lock()
            .expect("owned ids poisoned")
            .iter()
            .map(|id| Self::descriptor(id))
            .collect()
    }

    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        Ok(Self::descriptor(session_id))
    }

    fn create_session(
        &self,
        runtime_id: &str,
        owner: SessionOwner,
        permissions: SessionPermissions,
    ) -> Result<SessionDescriptor, KeresError> {
        assert!(
            permissions.automation_snapshot || permissions.automation_navigate,
            "preset permissions must never be empty"
        );
        let mut descriptor = Self::descriptor("created");
        descriptor.runtime_id = runtime_id.to_string();
        descriptor.owner = owner;
        Ok(descriptor)
    }

    fn close_session(&self, _session_id: &str) -> Result<(), KeresError> {
        Ok(())
    }

    fn pages(&self, session_id: &str) -> Result<Vec<PageModel>, KeresError> {
        Ok(vec![Self::page(session_id)])
    }

    fn create_page(&self, session_id: &str) -> Result<PageModel, KeresError> {
        Ok(Self::page(session_id))
    }

    fn close_page(&self, _session_id: &str, _page_id: &str) -> Result<(), KeresError> {
        Ok(())
    }

    fn activate_page(&self, _session_id: &str, _page_id: &str) -> Result<(), KeresError> {
        Ok(())
    }

    fn cancel_action(&self, action_id: &str) -> Result<(), KeresError> {
        self.cancelled
            .lock()
            .expect("cancelled lock poisoned")
            .push(action_id.to_string());
        Ok(())
    }

    fn profiles(&self) -> Vec<ProfileDescriptor> {
        Vec::new()
    }

    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        Err(KeresError::profile_not_found(profile_id))
    }

    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        Err(KeresError::profile_not_found(profile_id))
    }

    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        Err(KeresError::profile_not_found(profile_id))
    }

    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        let mut descriptor = ProfileDescriptor {
            id: "created_profile".to_string(),
            name: request.name,
            engine: request.engine.unwrap_or_default(),
            environment: request.environment.unwrap_or_default(),
            network: request.network.unwrap_or_default(),
            startup_url: request.startup_url,
            headless: request.headless.unwrap_or(false),
            auto_restart: request.auto_restart.unwrap_or(false),
            status: crate::profile::model::ProfileState::Stopped,
            runtime_id: None,
            error: None,
            data_dir: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
            chromium_browser: String::new(),
        };
        let _ = &mut descriptor;
        Ok(descriptor)
    }

    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        if let Some(name) = request.name {
            let _ = name;
        }
        Err(KeresError::profile_not_found(profile_id))
    }

    fn delete_profile(&self, profile_id: &str, _force: bool) -> Result<(), KeresError> {
        Err(KeresError::profile_not_found(profile_id))
    }

    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError> {
        Ok(self
            .workflows
            .lock()
            .expect("workflows poisoned")
            .iter()
            .map(mcp_replay::summarize)
            .collect())
    }

    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError> {
        self.workflows
            .lock()
            .expect("workflows poisoned")
            .iter()
            .find(|recording| recording.recording_id == recording_id)
            .map(mcp_replay::redacted_detail)
            .ok_or_else(|| {
                KeresError::new(
                    "HUMAN_RECORDING_NOT_FOUND",
                    ErrorCategory::Agent,
                    format!("human recording '{recording_id}' was not found"),
                )
            })
    }

    fn workflow_replay(
        &self,
        _request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError> {
        // Server-side replay needs the real managers; hermetic tests cover
        // the pure replay logic (guards, redaction, var filtering) in
        // human::mcp_replay and the handler error mapping here.
        Err(KeresError::internal(
            "workflow replay needs the production backend",
        ))
    }

    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        if let AutomationOperation::Evaluate { .. } = &request.operation {
            if self.fail_evaluation_capability {
                return Err(KeresError::automation_capability_unsupported(
                    Engine::Gecko,
                    "fingerprint.evaluation",
                    None,
                ));
            }
        }
        self.executed
            .lock()
            .expect("executed lock poisoned")
            .push(request.operation);
        Ok(ActionResult::completed(
            request.action_id.unwrap_or_default(),
            0,
            Some(serde_json::json!({"url": "https://example.com/", "title": "Example"})),
        ))
    }

    fn automation_capabilities(
        &self,
        _session_id: &str,
    ) -> Result<AutomationCapabilities, KeresError> {
        Ok(AutomationCapabilities::for_engine(Engine::Chromium))
    }
}

/// Convenience constructor pairing a fake backend with a preset.
pub fn core_with_backend(
    backend: FakeBackend,
    preset: McpAccessPreset,
) -> std::sync::Arc<crate::mcp::server::ServerCore> {
    let core = std::sync::Arc::new(crate::mcp::server::ServerCore::new(std::sync::Arc::new(
        backend,
    )));
    core.set_preset(preset);
    core
}
