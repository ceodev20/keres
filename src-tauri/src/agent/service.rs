//! Application-facing agent service (Stage 19).
//!
//! Small facade bundling the three agent collaborators so IPC stays terse:
//! definitions store, AI provider manager, execution runtime.

use std::sync::{Arc, RwLock};

use crate::agent::manager::AiProviderManager;
use crate::agent::provider::AdapterStatus;
use crate::agent::runtime::{AgentRuntime, ExecutionDescriptor};
use crate::agent::store::AgentStore;
use crate::auth::AuthManager;
use crate::errors::KeresError;

pub struct AgentService {
    pub store: Arc<AgentStore>,
    pub providers: Arc<AiProviderManager>,
    pub runtime: Arc<AgentRuntime>,
    /// Suspension enforcement (ADR-041 D2g): `run`, `resume`,
    /// `approval_decide`, and `interpret_prompt` all cause model/external
    /// effects. Same `set_auth_gate` precedent as Composio; `None` only in
    /// tests, production always wires it.
    auth_gate: RwLock<Option<Arc<AuthManager>>>,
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
            auth_gate: RwLock::new(None),
        }
    }

    /// Installs suspension enforcement. Called once during startup,
    /// desktop and CLI.
    pub fn set_auth_gate(&self, auth: Arc<AuthManager>) {
        if let Ok(mut gate) = self.auth_gate.write() {
            *gate = Some(auth);
        }
    }

    fn deny_if_suspended(&self) -> Result<(), KeresError> {
        if let Some(auth) = self.auth_gate.read().ok().and_then(|gate| gate.clone()) {
            auth.deny_if_suspended()?;
        }
        Ok(())
    }

    pub fn store_clone(&self) -> Arc<AgentStore> {
        Arc::clone(&self.store)
    }

    pub fn providers(&self) -> Arc<AiProviderManager> {
        Arc::clone(&self.providers)
    }

    pub fn run(&self, agent_id: &str, goal: &str) -> Result<ExecutionDescriptor, KeresError> {
        self.deny_if_suspended()?;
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
        self.deny_if_suspended()?;
        let definition = self.store.load(agent_id)?;
        crate::agent::interpreter::interpret(
            &self.providers,
            definition.provider_id,
            &definition.model,
            raw,
        )
    }

    /// Plan a workflow from plain English plus optional read-only page
    /// reconnaissance. Never launches a browser here; the command layer does
    /// recon first, then calls this model step.
    pub fn plan_workflow(
        &self,
        agent_id: &str,
        prompt: &str,
        recon: &[crate::workflows::recon::ReconPage],
        allow_vision: bool,
        target: crate::workflows::apps::PlanTarget,
        app_catalog: Option<&crate::workflows::apps::AppCatalog>,
        use_connected_apps: bool,
        checkpoint_path: Option<&std::path::Path>,
        progress: &dyn Fn(String),
    ) -> Result<crate::workflows::authoring::WorkflowPlan, KeresError> {
        self.deny_if_suspended()?;
        let definition = self.store.load(agent_id)?;
        crate::workflows::authoring::generate_plan(
            &self.providers,
            &definition,
            prompt,
            recon,
            allow_vision,
            target,
            app_catalog,
            use_connected_apps,
            checkpoint_path,
            progress,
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
        self.deny_if_suspended()?;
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
        self.deny_if_suspended()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::manager::AuthManager;
    use crate::engines::core::selection::EngineSelector;
    use crate::profile::model::ProfileEngine;
    use crate::runtime::model::Engine;

    struct StubSelector;

    impl EngineSelector for StubSelector {
        fn resolve(&self, preference: ProfileEngine) -> Result<Engine, KeresError> {
            match preference {
                ProfileEngine::Chromium => Ok(Engine::Chromium),
                ProfileEngine::Gecko => Ok(Engine::Gecko),
                ProfileEngine::Camoufox => Ok(Engine::Camoufox),
                ProfileEngine::Automatic => Ok(Engine::Chromium),
            }
        }

        fn ensure_launchable(&self, _engine: Engine) -> Result<(), KeresError> {
            Ok(())
        }
    }

    /// Suspension floor (ADR-041 D2g): agent runs, prompt interpretation,
    /// resumes, and approval decisions all cause model/external effects,
    /// so all four refuse on a blocked machine — including model-only runs
    /// that never touch a browser. Cancels, pauses, lists, and memory
    /// reads stay open.
    #[test]
    fn suspended_machine_runs_no_agents() {
        use crate::agent::events::AgentEventBus;
        use crate::agent::manager::AiProviderManager;
        use crate::agent::memory::MemoryStore;
        use crate::agent::runtime::AgentRuntime;
        use crate::agent::store::AgentStore;
        use crate::automation::events::AutomationEventBus;
        use crate::automation::manager::AutomationManager;
        use crate::fingerprint::manager::EnvironmentManager;
        use crate::fingerprint::repository::EnvironmentRepository;
        use crate::network::credential_store::InMemoryCredentialStore;
        use crate::network::events::NetworkEventBus as NetworkEvents;
        use crate::network::manager::NetworkManager;
        use crate::profile::events::ProfileEventBus;
        use crate::profile::manager::ProfileManager;
        use crate::profile::repository::ProfileRepository;
        use crate::runtime::dummy_provider::DummyProvider;
        use crate::runtime::events::EventBus;
        use crate::runtime::health::HealthMonitor;
        use crate::runtime::manager::RuntimeManager;
        use crate::runtime::model::ResourceLimits;
        use crate::runtime::provider::ProviderRegistry;
        use crate::runtime::registry::RuntimeRegistry;
        use crate::session::events::SessionEventBus;
        use crate::session::manager::SessionManager;

        let temp = tempfile::tempdir().unwrap();
        let registry = Arc::new(RuntimeRegistry::new());
        let providers = Arc::new(ProviderRegistry::new());
        providers.register(Arc::new(DummyProvider));
        let events = Arc::new(EventBus::new());
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&events),
            std::time::Duration::from_millis(10),
        ));
        let runtime_manager = RuntimeManager::new(
            registry,
            providers,
            events,
            health,
            ResourceLimits::default(),
        );
        let repository = ProfileRepository::new(temp.path().join("profiles"));
        repository.ensure_root().unwrap();
        let env_runtime = Arc::clone(&runtime_manager);
        let profiles = Arc::new(ProfileManager::new(
            repository,
            Arc::new(ProfileEventBus::new()),
            Arc::clone(&runtime_manager),
            Arc::new(StubSelector),
            Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(temp.path().join("profiles")),
                Box::new(move |profile_id| env_runtime.profile_has_active_runtime(profile_id)),
            )),
            Arc::new(NetworkManager::new(
                Arc::new(InMemoryCredentialStore::new()),
                Arc::new(NetworkEvents::new()),
            )),
        ));
        let sessions = SessionManager::new(
            Arc::clone(&runtime_manager),
            Arc::new(SessionEventBus::new()),
        );
        let automation =
            AutomationManager::new(Arc::clone(&sessions), Arc::new(AutomationEventBus::new()));
        let store = Arc::new(AgentStore::new(temp.path().join("agents")));
        let ai_providers = Arc::new(AiProviderManager::with_mock(
            std::collections::HashMap::new(),
            Arc::new(InMemoryCredentialStore::new()),
            AgentStore::new(temp.path().join("agents_providers")),
        ));
        let service = AgentService::new(
            Arc::clone(&store),
            Arc::clone(&ai_providers),
            AgentRuntime::new(
                store,
                ai_providers,
                profiles,
                runtime_manager,
                sessions,
                automation,
                Arc::new(MemoryStore::new(temp.path().join("memory"))),
                Arc::new(AgentEventBus::new()),
            ),
        );
        let (_dir, auth) = AuthManager::suspended_harness_for_tests();
        service.set_auth_gate(Arc::new(auth));
        let error = service.run("agent_nope", "do things").unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
        let error = service.resume("exec_nope").unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        let error = service.approval_decide("appr_nope", true).unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        // Reads stay open.
        assert!(service.list_running().is_empty());
    }
}
