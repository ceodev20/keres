//! Live task-path gate (test-only).
//!
//! Env-gated (`KERES_TEST_TASK_LIVE=1`) end-to-end over the REAL installed
//! stack — real agents store, real keyring, real Chromium, real sidecar —
//! skipped unless explicitly enabled, never faked (AGENTS.md §48). Proves the
//! Stage 23 pipeline: TaskManager → AgentServiceRunner → real agent execution
//! → attempt record with result → terminal lifecycle → re-arm history.

#![cfg(test)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::agent::manager::AiProviderManager;
use crate::agent::model::AgentSummary;
use crate::agent::runtime::AgentRuntime;
use crate::agent::service::AgentService;
use crate::engines::EngineRegistry;
use crate::errors::KeresError;
use crate::profile::events::ProfileEventBus;
use crate::profile::manager::ProfileManager;
use crate::profile::repository::ProfileRepository;
use crate::runtime::health::HealthMonitor;
use crate::runtime::manager::RuntimeManager;
use crate::runtime::model::{Engine, ResourceLimits};
use crate::runtime::provider::ProviderRegistry;
use crate::runtime::registry::RuntimeRegistry;
use crate::session::manager::SessionManager;
use crate::tasks::events::TaskEventBus;
use crate::tasks::manager::TaskManager;
use crate::tasks::model::{
    TaskConstraints, TaskDefinition, TaskRetryPolicy, TaskStatus, TASK_SCHEMA_VERSION,
};
use crate::tasks::runner::AgentServiceRunner;

/// The canonical live goal: deterministic page, benign read-only work, and an
/// explicit finish so every model can complete within bounded steps.
const DEFAULT_GOAL: &str = "Open https://example.com in the browser. Read the \
page heading, then immediately use the finish tool to report it.";

/// Mirror production selection for the harness (Automatic → Chromium; the
/// gate asserts a resolvable Chromium exists before it is useful).
struct AutoSelector;

impl crate::engines::core::selection::EngineSelector for AutoSelector {
    fn resolve(
        &self,
        preference: crate::profile::model::ProfileEngine,
    ) -> Result<Engine, KeresError> {
        Ok(match preference {
            crate::profile::model::ProfileEngine::Chromium => Engine::Chromium,
            crate::profile::model::ProfileEngine::Gecko => Engine::Gecko,
            crate::profile::model::ProfileEngine::Camoufox => Engine::Camoufox,
            crate::profile::model::ProfileEngine::Automatic => Engine::Chromium,
        })
    }

    fn ensure_launchable(&self, _engine: Engine) -> Result<(), KeresError> {
        Ok(())
    }
}

struct RealStack {
    runner: Arc<dyn crate::tasks::runner::TaskRunner>,
    agents: Vec<AgentSummary>,
}

/// Assembles the production pieces over the REAL appdata roots (mirrors
/// `agent::live`): real engine registry, runtime manager, sessions,
/// automation, profiles, providers, sidecar, and the Stage 19 service.
fn build_real_stack() -> RealStack {
    use crate::automation::manager::AutomationManager;
    use crate::network::credential_store::KeyringCredentialStore;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;

    let appdata = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .expect("APPDATA for the real-task smoke");
    let base = appdata.join("com.keres.browser");

    let runtimes_dir = base.join("runtimes");
    let engines = Arc::new(EngineRegistry::new(runtimes_dir.clone()));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);

    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_secs(5),
    ));
    let runtime_manager = RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    );

    let sessions = Arc::new(SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    ));
    let automation = Arc::new(AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    ));

    let repository = ProfileRepository::new(base.join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    let environments = Arc::new(crate::fingerprint::manager::EnvironmentManager::new(
        crate::fingerprint::repository::EnvironmentRepository::new(base.join("profiles")),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(AutoSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    let agent_store = Arc::new(crate::agent::store::AgentStore::new(base.join("agents")));
    let providers_manager = Arc::new(AiProviderManager::new(
        crate::agent::manager::production_adapters(),
        Arc::new(KeyringCredentialStore),
        crate::agent::store::AgentStore::new(base.join("agents")),
    ));
    let sidecar = Arc::new(crate::sidecar::SidecarManager::new(
        runtimes_dir.join("keres-local"),
    ));
    providers_manager.attach_sidecar(Arc::clone(&sidecar));

    let runtime = AgentRuntime::new(
        Arc::clone(&agent_store),
        Arc::clone(&providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::new(crate::agent::memory::MemoryStore::new(base.join("agents"))),
        Arc::new(crate::agent::events::AgentEventBus::new()),
    );
    let service = Arc::new(AgentService::new(
        Arc::clone(&agent_store),
        Arc::clone(&providers_manager),
        runtime,
    ));
    let agents = agent_store
        .list()
        .expect("read real agents")
        .iter()
        .map(|definition| definition.summary())
        .collect();

    RealStack {
        runner: Arc::new(AgentServiceRunner::new(service, Arc::clone(&profiles))),
        agents,
    }
}

#[test]
fn real_task_lifecycle_over_installed_stack() {
    if std::env::var_os("KERES_TEST_TASK_LIVE").is_none() {
        eprintln!(
            "skipping: set KERES_TEST_TASK_LIVE=1 to run a real task through the \
             configured agents (uses keyring + browsers + tokens)"
        );
        return;
    }

    let stack = build_real_stack();
    assert!(
        !stack.agents.is_empty(),
        "no agents configured on this machine"
    );

    // Which agents participate: default = every configured agent (typically
    // the user's keres_local + gemma4 pair). Filter via
    // KERES_TEST_TASK_AGENTS=<name-or-provider-substring>[,...].
    let allowlist: Option<Vec<String>> =
        std::env::var("KERES_TEST_TASK_AGENTS").ok().map(|value| {
            value
                .split(',')
                .map(|entry| entry.trim().to_lowercase())
                .filter(|entry| !entry.is_empty())
                .collect()
        });
    let targets: Vec<AgentSummary> = stack
        .agents
        .into_iter()
        .filter(|agent| match &allowlist {
            Some(list) => list.iter().any(|needle| {
                if let Some(kind) = needle.strip_prefix("provider:") {
                    agent.provider_id.as_str() == kind
                } else {
                    agent.name.to_lowercase().contains(needle)
                        || agent.id.to_lowercase().contains(needle)
                        || agent.provider_id.as_str().to_lowercase().contains(needle)
                        || agent.model.to_lowercase().contains(needle)
                }
            }),
            None => true,
        })
        .collect();
    assert!(!targets.is_empty(), "allowlist filtered out every agent");

    // Tasks live in a THROWAWAY directory — this gate must never write into
    // the user's real task store.
    let tasks_dir = std::env::temp_dir().join(format!(
        "keres-task-live-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_millis()
    ));
    std::fs::create_dir_all(&tasks_dir).expect("temp tasks dir");
    let manager = TaskManager::new(
        tasks_dir.clone(),
        stack.runner,
        Arc::new(TaskEventBus::new()),
    );

    let goal = match std::env::var("KERES_TEST_TASK_GOAL") {
        Ok(value) => value,
        Err(_) => std::env::var("KERES_TEST_TASK_GOAL_FILE")
            .ok()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_else(|| DEFAULT_GOAL.to_string()),
    };
    // Advanced goals (real registrations, multi-tab flows) legitimately need
    // more than the 7-minute smoke budget; override via env when running one.
    let attempt_timeout_secs: u64 = std::env::var("KERES_TEST_TASK_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(360);
    let loop_deadline = Instant::now() + Duration::from_secs(attempt_timeout_secs + 120);

    for agent in &targets {
        println!(
            "[task-live] agent '{}' provider={} model={}",
            agent.name,
            agent.provider_id.as_str(),
            agent.model
        );
        let request = TaskDefinition {
            id: String::new(),
            name: format!("Live check ({})", agent.name),
            description: String::new(),
            agent_id: agent.id.clone(),
            goal: goal.clone(),
            instructions: "You may use open_tab / switch_tab / list_tabs to keep Nairaland and Rambler each in its own tab — that is the smart way to handle two sites at once. Keep each site open and switch between them; never bounce a single tab back and forth.".to_string(),
            priority: Default::default(),
            output_policy: Default::default(),
            delivery: None,
            execution_target: Default::default(),
            cloud_copy_of: None,
            workflow_id: None,
            workflow_revision: None,
            constraints: TaskConstraints::sanitized(Some(attempt_timeout_secs * 1000), None),
            retry: TaskRetryPolicy::sanitized(2, 2_000),
            depends_on: Vec::new(),
            recording_id: None,
            schedule: None,
            watches: Vec::new(),
            deprecated_schedule_id: None,
            status: TaskStatus::Draft,
            version: 1,
            created_at_ms: 0,
            updated_at_ms: 0,
            schema_version: TASK_SCHEMA_VERSION,
            authority: None,
        };
        let task = manager.create(request).expect("create live task");
        manager.activate(&task.id).expect("activate");
        manager.queue(&task.id).expect("queue");

        let deadline = loop_deadline;
        loop {
            if let Err(error) = manager.tick() {
                println!("[task-live] tick error: {error}");
            }
            let status = manager.get(&task.id).expect("task").status;
            if matches!(
                status,
                TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
            ) {
                let attempts = manager.attempts(&task.id).expect("attempts");
                let latest = &attempts[0];
                println!(
                    "[task-live] -> {status:?} attempt={} summary={:?} error={:?}",
                    latest.attempt_number,
                    latest.result_summary.as_deref().unwrap_or(""),
                    latest.error.as_ref().map(|failure| failure.message.clone())
                );
                assert!(
                    matches!(status, TaskStatus::Completed),
                    "live task ended {status:?} — see attempt output above"
                );
                // Some models (e.g. gpt-oss) may complete via deterministic
                // finish without a summary on trivial goals; the task system's
                // job is the lifecycle, not the prose.
                break;
            }
            assert!(Instant::now() < deadline, "live task exceeded 7 minutes");
            std::thread::sleep(Duration::from_millis(500));
        }

        // Re-arm preserves history; the next run numbers a fresh attempt.
        manager.rearm(&task.id).expect("rearm");
        assert_eq!(manager.get(&task.id).unwrap().status, TaskStatus::Ready);
        assert_eq!(manager.attempts(&task.id).unwrap().len(), 1);
    }

    manager.shutdown_all();
    let _ = std::fs::remove_dir_all(&tasks_dir);
}
