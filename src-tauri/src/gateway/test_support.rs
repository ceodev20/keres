//! Shared hermetic fixtures for gateway layer tests (never compiled in
//! release). Mirrors `mcp::test_support`: a [`ToolBackend`] fake over plain
//! data structures so the whole gateway surface is exercised without
//! managers, browsers, or network access.

#![cfg(test)]

use std::sync::{Arc, Condvar, Mutex};

use crate::automation::capabilities::AutomationCapabilities;
use crate::automation::model::{ActionResult, AutomationRequest};
use crate::errors::{ErrorCategory, KeresError};
use crate::human::mcp_replay::{WorkflowReplayOutcome, WorkflowReplayRequest, WorkflowSummary};
use crate::human::recording::HumanRecording;
use crate::mcp::backend::ToolBackend;
use crate::profile::model::{
    CreateProfileRequest, ProfileDescriptor, ProfileEngine, ProfileEnvironment, ProfileNetwork,
    ProfileState, UpdateProfileRequest,
};
use crate::runtime::model::Engine;
use crate::session::model::{
    PageModel, PageState, SessionCapabilities, SessionDescriptor, SessionOwner, SessionPermissions,
    SessionState,
};

/// Counts pending "holds". Workers park while holds > 0; each release wakes
/// everyone when the count reaches zero. Used to keep operations in flight
/// for cancellation/concurrency tests.
#[derive(Default)]
struct Gate {
    holds: Mutex<usize>,
    released: Condvar,
}

impl Gate {
    fn hold(&self) {
        *self.holds.lock().expect("gate poisoned") += 1;
    }

    /// Parks until no holds remain. Never blocks forever: dropping the
    /// backend clears all holds.
    fn wait(&self) {
        let mut holds = self.holds.lock().expect("gate poisoned");
        while *holds > 0 {
            holds = self.released.wait(holds).expect("gate poisoned");
        }
    }

    fn release(&self) {
        let mut holds = self.holds.lock().expect("gate poisoned");
        *holds = holds.saturating_sub(1);
        if *holds == 0 {
            self.released.notify_all();
        }
    }

    fn clear(&self) {
        *self.holds.lock().expect("gate poisoned") = 0;
        self.released.notify_all();
    }
}

/// Configurable fake. Tests mutate state through the setter methods before
/// (or while) driving a [`crate::gateway::core::GatewayCore`].
pub struct GatewayFakeBackend {
    sessions: Mutex<Vec<SessionDescriptor>>,
    profiles: Mutex<Vec<ProfileDescriptor>>,
    executed: Mutex<Vec<AutomationRequest>>,
    cancelled: Mutex<Vec<String>>,
    launched: Mutex<Vec<String>>,
    gate: Arc<Gate>,
}

impl GatewayFakeBackend {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(vec![Self::descriptor("s1", default_owner())]),
            profiles: Mutex::new(Vec::new()),
            executed: Mutex::new(Vec::new()),
            cancelled: Mutex::new(Vec::new()),
            launched: Mutex::new(Vec::new()),
            gate: Arc::new(Gate::default()),
        }
    }

    pub fn descriptor(session_id: &str, owner: SessionOwner) -> SessionDescriptor {
        SessionDescriptor {
            session_id: session_id.to_string(),
            runtime_id: format!("rt_{session_id}"),
            profile_id: Some("profile_demo".to_string()),
            engine: Engine::Chromium,
            state: SessionState::Ready,
            owner,
            capabilities: SessionCapabilities::for_engine(Engine::Chromium),
            page_count: 1,
            created_at_ms: 1,
            started_at_ms: Some(1),
            last_activity_at_ms: 1,
        }
    }

    pub fn running_profile(id: &str) -> ProfileDescriptor {
        ProfileDescriptor {
            id: id.to_string(),
            name: id.to_string(),
            engine: ProfileEngine::Chromium,
            environment: ProfileEnvironment::default(),
            network: ProfileNetwork::default(),
            startup_url: None,
            headless: true,
            auto_restart: false,
            chromium_browser: String::new(),
            status: ProfileState::Running,
            runtime_id: None,
            error: None,
            data_dir: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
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

    // --- test configuration ---------------------------------------------------

    pub fn set_session_owner(&self, session_id: &str, owner: SessionOwner) {
        let mut sessions = self.sessions.lock().expect("sessions poisoned");
        if let Some(descriptor) = sessions
            .iter_mut()
            .find(|descriptor| descriptor.session_id == session_id)
        {
            descriptor.owner = owner;
        }
    }

    pub fn set_listed_sessions(&self, sessions: Vec<SessionDescriptor>) {
        *self.sessions.lock().expect("sessions poisoned") = sessions;
    }

    pub fn set_profile(&self, profile: Option<ProfileDescriptor>) {
        *self.profiles.lock().expect("profiles poisoned") =
            profile.map(|p| vec![p]).unwrap_or_default();
    }

    pub fn set_profiles(&self, profiles: Vec<ProfileDescriptor>) {
        *self.profiles.lock().expect("profiles poisoned") = profiles;
    }

    /// Arms one hold: the next `execute_automation` call parks until a
    /// matching [`Self::release_execution`] (or backend drop).
    pub fn hold_next_execution(&self) {
        self.gate.hold();
    }

    pub fn release_execution(&self) {
        self.gate.release();
    }

    // --- observation ----------------------------------------------------------

    pub fn executed(&self) -> Vec<AutomationRequest> {
        self.executed.lock().expect("executed poisoned").clone()
    }

    pub fn cancelled(&self) -> Vec<String> {
        self.cancelled.lock().expect("cancelled poisoned").clone()
    }

    pub fn launched(&self) -> Vec<String> {
        self.launched.lock().expect("launched poisoned").clone()
    }
}

fn default_owner() -> SessionOwner {
    SessionOwner::ApiClient {
        id: "gateway_test".to_string(),
    }
}

impl ToolBackend for GatewayFakeBackend {
    fn list_sessions(&self) -> Vec<SessionDescriptor> {
        self.sessions.lock().expect("sessions poisoned").clone()
    }

    fn session(&self, session_id: &str) -> Result<SessionDescriptor, KeresError> {
        let sessions = self.sessions.lock().expect("sessions poisoned");
        Ok(sessions
            .iter()
            .find(|descriptor| descriptor.session_id == session_id)
            .cloned()
            .unwrap_or_else(|| Self::descriptor(session_id, default_owner())))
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
        let mut descriptor = Self::descriptor("created", owner);
        descriptor.runtime_id = runtime_id.to_string();
        self.sessions
            .lock()
            .expect("sessions poisoned")
            .push(descriptor.clone());
        Ok(descriptor)
    }

    fn close_session(&self, session_id: &str) -> Result<(), KeresError> {
        self.sessions
            .lock()
            .expect("sessions poisoned")
            .retain(|descriptor| descriptor.session_id != session_id);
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
            .expect("cancelled poisoned")
            .push(action_id.to_string());
        Ok(())
    }

    fn profiles(&self) -> Vec<ProfileDescriptor> {
        self.profiles.lock().expect("profiles poisoned").clone()
    }

    fn profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.profiles()
            .into_iter()
            .find(|profile| profile.id == profile_id)
            .ok_or_else(|| KeresError::profile_not_found(profile_id))
    }

    fn launch_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        self.launched
            .lock()
            .expect("launched poisoned")
            .push(profile_id.to_string());
        let mut profiles = self.profiles.lock().expect("profiles poisoned");
        match profiles.iter_mut().find(|profile| profile.id == profile_id) {
            Some(profile) => {
                profile.status = ProfileState::Running;
                profile.runtime_id = Some(format!("rt_for_{profile_id}"));
                Ok(profile.clone())
            }
            None => Err(KeresError::profile_not_found(profile_id)),
        }
    }

    fn stop_profile(&self, profile_id: &str) -> Result<ProfileDescriptor, KeresError> {
        let mut profiles = self.profiles.lock().expect("profiles poisoned");
        match profiles.iter_mut().find(|profile| profile.id == profile_id) {
            Some(profile) => {
                profile.status = ProfileState::Stopped;
                profile.runtime_id = None;
                Ok(profile.clone())
            }
            None => Err(KeresError::profile_not_found(profile_id)),
        }
    }

    fn create_profile(
        &self,
        request: CreateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        let descriptor = ProfileDescriptor {
            id: "created_profile".to_string(),
            name: request.name,
            engine: request.engine.unwrap_or_default(),
            environment: request.environment.unwrap_or_default(),
            network: request.network.unwrap_or_default(),
            startup_url: request.startup_url,
            headless: request.headless.unwrap_or(false),
            auto_restart: request.auto_restart.unwrap_or(false),
            status: ProfileState::Stopped,
            runtime_id: None,
            error: None,
            data_dir: String::new(),
            created_at_ms: 0,
            updated_at_ms: 0,
                chromium_browser: String::new(),
            };
        self.profiles
            .lock()
            .expect("profiles poisoned")
            .push(descriptor.clone());
        Ok(descriptor)
    }

    fn update_profile(
        &self,
        profile_id: &str,
        request: UpdateProfileRequest,
    ) -> Result<ProfileDescriptor, KeresError> {
        let mut profiles = self.profiles.lock().expect("profiles poisoned");
        match profiles.iter_mut().find(|profile| profile.id == profile_id) {
            Some(profile) => {
                if let Some(name) = request.name {
                    profile.name = name;
                }
                if let Some(engine) = request.engine {
                    profile.engine = engine;
                }
                if let Some(environment) = request.environment {
                    profile.environment = environment;
                }
                if let Some(network) = request.network {
                    profile.network = network;
                }
                if let Some(url) = request.startup_url {
                    profile.startup_url = Some(url);
                }
                if request.clear_startup_url == Some(true) {
                    profile.startup_url = None;
                }
                if let Some(headless) = request.headless {
                    profile.headless = headless;
                }
                if let Some(auto_restart) = request.auto_restart {
                    profile.auto_restart = auto_restart;
                }
                Ok(profile.clone())
            }
            None => Err(KeresError::profile_not_found(profile_id)),
        }
    }

    fn delete_profile(&self, profile_id: &str, _force: bool) -> Result<(), KeresError> {
        let mut profiles = self.profiles.lock().expect("profiles poisoned");
        let before = profiles.len();
        profiles.retain(|profile| profile.id != profile_id);
        if profiles.len() == before {
            return Err(KeresError::profile_not_found(profile_id));
        }
        Ok(())
    }

    fn workflow_summaries(&self) -> Result<Vec<WorkflowSummary>, KeresError> {
        Ok(Vec::new())
    }

    fn workflow_recording(&self, recording_id: &str) -> Result<HumanRecording, KeresError> {
        Err(KeresError::new(
            "HUMAN_RECORDING_NOT_FOUND",
            ErrorCategory::Agent,
            format!("human recording '{recording_id}' was not found"),
        ))
    }

    fn workflow_replay(
        &self,
        _request: WorkflowReplayRequest,
    ) -> Result<WorkflowReplayOutcome, KeresError> {
        Err(KeresError::internal(
            "workflow replay needs the production backend",
        ))
    }

    fn execute_automation(&self, request: AutomationRequest) -> Result<ActionResult, KeresError> {
        // Record first so tests can observe parked operations too.
        self.executed
            .lock()
            .expect("executed poisoned")
            .push(request.clone());
        // Park while holds remain (test coordination), then complete.
        self.gate.wait();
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

impl Default for GatewayFakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GatewayFakeBackend {
    fn drop(&mut self) {
        // Wake anything still parked so worker threads join cleanly.
        self.gate.clear();
    }
}
