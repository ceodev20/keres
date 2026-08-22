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
use crate::errors::KeresError;
use crate::mcp::backend::ToolBackend;
use crate::profile::model::ProfileDescriptor;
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
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self {
            fail_evaluation_capability: false,
            executed: Mutex::new(Vec::new()),
            cancelled: Mutex::new(Vec::new()),
            owned_session_ids: Mutex::new(vec!["s1".to_string()]),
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
