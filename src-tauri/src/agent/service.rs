//! Application-facing agent service (Stage 19).
//!
//! Small facade bundling the three agent collaborators so IPC stays terse:
//! definitions store, AI provider manager, execution runtime.

use std::sync::Arc;

use crate::agent::manager::AiProviderManager;
use crate::agent::provider::AdapterStatus;
use crate::agent::runtime::{AgentRuntime, ExecutionDescriptor};
use crate::agent::store::AgentStore;
use crate::errors::KeresError;

pub struct AgentService {
    pub store: Arc<AgentStore>,
    pub providers: Arc<AiProviderManager>,
    pub runtime: Arc<AgentRuntime>,
}

impl AgentService {
    pub fn new(
        store: Arc<AgentStore>,
        providers: Arc<AiProviderManager>,
        runtime: Arc<AgentRuntime>,
    ) -> Self {
        Self {
            store,
            providers,
            runtime,
        }
    }

    pub fn store_clone(&self) -> Arc<AgentStore> {
        Arc::clone(&self.store)
    }

    pub fn providers(&self) -> Arc<AiProviderManager> {
        Arc::clone(&self.providers)
    }

    pub fn run(&self, agent_id: &str, goal: &str) -> Result<ExecutionDescriptor, KeresError> {
        self.runtime.run(agent_id, goal)
    }

    /// Stage 23/24 helper: distills a raw user prompt through the configured
    /// provider into a structured, agent-friendly goal. The agent definition
    /// supplies the provider + model; failures preserve the raw prompt as the
    /// goal so the caller can always run.
    pub fn interpret_prompt(
        &self,
        agent_id: &str,
        raw: &str,
    ) -> Result<crate::agent::interpreter::InterpretedPrompt, KeresError> {
        let definition = self.store.load(agent_id)?;
        crate::agent::interpreter::interpret(
            &self.providers,
            definition.provider_id,
            &definition.model,
            raw,
        )
    }

    pub fn cancel(&self, execution_id: &str) -> Result<(), KeresError> {
        self.runtime.cancel(execution_id)
    }

    /// Stage 22: pauses an execution at its next safe point.
    pub fn pause(&self, execution_id: &str) -> Result<(), KeresError> {
        self.runtime.pause(execution_id)
    }

    /// Stage 22: resumes a paused execution.
    pub fn resume(&self, execution_id: &str) -> Result<(), KeresError> {
        self.runtime.resume(execution_id)
    }

    /// Stage 22: pending approval requests across all executions.
    pub fn approvals_list(&self) -> Vec<crate::agent::approvals::ApprovalRequest> {
        self.runtime.approvals_list()
    }

    /// Stage 22: delivers the first human decision for one approval request
    /// (single-use; replays are structured errors).
    pub fn approval_decide(
        &self,
        approval_id: &str,
        approve: bool,
    ) -> Result<crate::agent::approvals::ApprovalRequest, KeresError> {
        self.runtime.approval_decide(approval_id, approve)
    }

    pub fn list_running(&self) -> Vec<ExecutionDescriptor> {
        self.runtime.list_running()
    }

    /// Cancels workers and waits (bounded) for final records to persist.
    pub fn shutdown_all(&self) {
        self.runtime.shutdown_all();
    }

    pub fn is_agent_running(&self, agent_id: &str) -> bool {
        self.list_running()
            .iter()
            .any(|descriptor| descriptor.agent_id == agent_id)
    }

    /// Live provider status for the Settings surface.
    pub fn provider_status(&self) -> Vec<AdapterStatus> {
        self.providers.status()
    }

    /// Stage 21 memory surfaces (delegated to the runtime, which owns the
    /// memory store and the event bus).
    pub fn memory_list(
        &self,
        agent_id: &str,
    ) -> Result<Vec<crate::agent::memory::MemoryItem>, KeresError> {
        self.runtime.memory_list(agent_id)
    }

    pub fn memory_add_note(
        &self,
        agent_id: &str,
        content: &str,
        kind: Option<crate::agent::memory::MemoryKind>,
        importance: Option<crate::agent::memory::MemoryImportance>,
    ) -> Result<crate::agent::memory::MemoryItem, KeresError> {
        self.runtime
            .memory_add_note(agent_id, content, kind, importance)
    }

    pub fn memory_delete(&self, agent_id: &str, memory_id: &str) -> Result<bool, KeresError> {
        self.runtime.memory_delete(agent_id, memory_id)
    }

    pub fn memory_clear(&self, agent_id: &str) -> Result<usize, KeresError> {
        self.runtime.memory_clear(agent_id)
    }

    /// Finished-execution history management (delegated to the runtime,
    /// which owns both the store and the running-execution guard).
    pub fn execution_delete(&self, agent_id: &str, execution_id: &str) -> Result<bool, KeresError> {
        self.runtime.execution_delete(agent_id, execution_id)
    }

    pub fn executions_clear(&self, agent_id: &str) -> Result<usize, KeresError> {
        self.runtime.executions_clear(agent_id)
    }
}
