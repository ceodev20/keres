//! Dispatch seam between the task system and the agent runtime (Stage 23).
//!
//! The task system NEVER executes browser work itself — it composes the
//! prompt, starts an agent execution through this trait, and observes the
//! outcome through the same records the desktop UI reads (stage23.md §2:
//! "the Task System describes and manages the work"). The production
//! implementation wraps [`crate::agent::AgentService`]; hermetic tests inject
//! fakes.

use crate::agent::model::{AgentSummary, ExecutionRecord};
use crate::agent::runtime::ExecutionDescriptor;
use crate::errors::KeresError;

pub trait TaskRunner: Send + Sync {
    /// Starts one agent execution. Returns the live descriptor.
    fn start(&self, agent_id: &str, prompt: &str) -> Result<ExecutionDescriptor, KeresError>;

    /// Cooperative cancellation of a live execution.
    fn cancel(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Pause at the next safe point.
    fn pause(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Resume a paused execution.
    fn resume(&self, execution_id: &str) -> Result<(), KeresError>;

    /// Live descriptors for eligibility checks and completion polling.
    fn list_running(&self) -> Vec<ExecutionDescriptor>;

    /// Loads one FINISHED execution record (records exist only at terminal
    /// states; a crash leaves no record by contract).
    fn load_record(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError>;

    /// Referential info for validation (id/name/profile binding). Errors mean
    /// "does not exist / unreadable" — never partial data.
    fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError>;

    /// The engine family bound to a profile ("chromium" | "gecko" |
    /// "camoufox"), used to check `required_engine`.
    fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError>;
}

/// Production adapter over the Stage 19 service plus the profile manager
/// (engine lookups for `required_engine` checks).
pub struct AgentServiceRunner {
    service: std::sync::Arc<crate::agent::AgentService>,
    profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
}

impl AgentServiceRunner {
    pub fn new(
        service: std::sync::Arc<crate::agent::AgentService>,
        profiles: std::sync::Arc<crate::profile::manager::ProfileManager>,
    ) -> Self {
        Self { service, profiles }
    }
}

impl TaskRunner for AgentServiceRunner {
    fn start(&self, agent_id: &str, prompt: &str) -> Result<ExecutionDescriptor, KeresError> {
        self.service.run(agent_id, prompt)
    }

    fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.cancel(execution_id)
    }

    fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.pause(execution_id)
    }

    fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
        self.service.resume(execution_id)
    }

    fn list_running(&self) -> Vec<ExecutionDescriptor> {
        self.service.list_running()
    }

    fn load_record(
        &self,
        agent_id: &str,
        execution_id: &str,
    ) -> Result<ExecutionRecord, KeresError> {
        self.service.store.load_execution(agent_id, execution_id)
    }

    fn agent_info(&self, agent_id: &str) -> Result<AgentSummary, KeresError> {
        self.service
            .store
            .load(agent_id)
            .map(|definition| definition.summary())
    }

    fn profile_engine(&self, profile_id: &str) -> Result<String, KeresError> {
        let descriptor = self.profiles.get(profile_id)?;
        Ok(descriptor.engine.to_string())
    }
}
