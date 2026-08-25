//! Live agent-path gates (test-only).
//!
//! Two env-gated checks over a REAL headless Chromium, skipped unless
//! `KERES_TEST_AGENT_LIVE=1` (skipped, never faked — AGENTS.md §48):
//!
//! 1. `full_agent_runtime_completes_bounded_task_over_real_chromium` — the
//!    Stage 20 end-to-end: the real `AgentRuntime` runs a Mock-scripted
//!    navigate → verify → finish task through every production seam
//!    (definition store → preflight → profile launch → agent-owned session →
//!    phase machine → automation pipeline → record + sanitized trace on
//!    disk). No network AI is involved; what is proven is the execution
//!    machinery, not intelligence.
//! 2. `agent_tool_path_over_real_chromium` — the observe-preset permission
//!    boundary measured on a live browser (navigate/evaluate denied,
//!    snapshot allowed).

#![cfg(test)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::agent::tools;
use crate::automation::manager::AutomationManager;
use crate::config::McpAccessPreset;
use crate::engines::EngineRegistry;
use crate::errors::KeresError;
use crate::profile::events::ProfileEventBus;
use crate::profile::manager::ProfileManager;
use crate::profile::model::{CreateProfileRequest, ProfileEngine};
use crate::profile::repository::ProfileRepository;
use crate::runtime::health::HealthMonitor;
use crate::runtime::manager::RuntimeManager;
use crate::runtime::metrics;
use crate::runtime::model::{Engine, ResourceLimits};
use crate::runtime::provider::ProviderRegistry;
use crate::runtime::registry::RuntimeRegistry;
use crate::session::manager::SessionManager;
use crate::session::model::SessionOwner;

/// Engine selector for the live harness: always Chromium (the gate asserts a
/// resolvable Chromium exists before it is useful).
struct ChromiumSelector;

impl crate::engines::core::selection::EngineSelector for ChromiumSelector {
    fn resolve(&self, preference: ProfileEngine) -> Result<Engine, KeresError> {
        Ok(match preference {
            ProfileEngine::Chromium => Engine::Chromium,
            ProfileEngine::Gecko => Engine::Gecko,
            ProfileEngine::Camoufox => Engine::Camoufox,
            ProfileEngine::Automatic => Engine::Chromium,
        })
    }

    fn ensure_launchable(&self, _engine: Engine) -> Result<(), KeresError> {
        Ok(())
    }
}

fn live_enabled() -> bool {
    if std::env::var_os("KERES_TEST_AGENT_LIVE").is_some() {
        return true;
    }
    eprintln!(
        "skipping: set KERES_TEST_AGENT_LIVE=1 to run the live agent gates \
         (needs a resolvable Chromium)"
    );
    false
}

#[test]
fn full_agent_runtime_completes_bounded_task_over_real_chromium() {
    if !live_enabled() {
        return;
    }

    let temp = tempfile::tempdir().expect("temp dir");
    let runtime_dir = temp.path().join("runtimes");

    // Real engine + provider registries (same wiring as production).
    let engines = Arc::new(EngineRegistry::new(runtime_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);

    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        events.clone(),
        Duration::from_secs(5),
    ));
    let runtime_manager = RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    );

    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );

    // Real profile manager (hermetic credential store; no proxy configured).
    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::{CredentialStore, InMemoryCredentialStore};
    // Mirrors the profile-test wiring: the network event bus type lives in
    // `network::events` under its real name.
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("profiles")),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let profile = profiles
        .create(&CreateProfileRequest {
            name: "Agent live".to_string(),
            ..Default::default()
        })
        .expect("profile created");

    // Provider manager with the scripted mock injected (tests only).
    let store = Arc::new(crate::agent::store::AgentStore::new(
        temp.path().join("agents"),
    ));
    let mut adapters = std::collections::HashMap::new();
    adapters.insert(
        crate::agent::model::ProviderKind::Mock,
        Arc::new(crate::agent::provider::mock::MockAdapter::scripted(vec![
            crate::agent::provider::ChatResponse {
                text: None,
                tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                    id: "live_nav".to_string(),
                    name: "navigate".to_string(),
                    arguments: serde_json::json!({"url": "about:blank"}),
                }],
                input_tokens: Some(10),
                output_tokens: Some(4),
            },
            crate::agent::provider::ChatResponse {
                text: None,
                tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                    id: "live_snap".to_string(),
                    name: "snapshot".to_string(),
                    arguments: serde_json::json!({}),
                }],
                input_tokens: Some(12),
                output_tokens: Some(4),
            },
            crate::agent::provider::ChatResponse {
                text: None,
                tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                    id: "live_finish".to_string(),
                    name: tools::FINISH_TOOL.to_string(),
                    arguments: serde_json::json!({
                        "summary": "observed the blank page",
                        "success": true
                    }),
                }],
                input_tokens: Some(14),
                output_tokens: Some(6),
            },
        ])) as Arc<dyn crate::agent::provider::ProviderAdapter>,
    );
    // Preflight demands credentials for the bound provider; seed the mock's
    // entry directly (its IPC setter refuses Mock by design).
    let credentials = Arc::new(InMemoryCredentialStore::new());
    credentials
        .set(
            &crate::agent::manager::credential_id(crate::agent::model::ProviderKind::Mock),
            "",
            "live-gate-key",
        )
        .expect("seed mock credential");
    let providers_manager = crate::agent::manager::AiProviderManager::with_mock(
        adapters,
        credentials,
        crate::agent::store::AgentStore::new(temp.path().join("agents")),
    );

    let definition = crate::agent::model::AgentDefinition {
        id: crate::runtime::id::next_agent_id(),
        name: "Live probe".to_string(),
        description: String::new(),
        profile_id: profile.id.clone(),
        provider_id: crate::agent::model::ProviderKind::Mock,
        model: "mock-model".to_string(),
        permission_preset: McpAccessPreset::BrowseAndInteract,
        limits: crate::agent::model::ExecutionLimits::sanitized(10, 10, 120_000, 2, 0),
        observation_level: crate::agent::model::ObservationLevel::Standard,
        memory_policy: crate::agent::memory::MemoryPolicy::default(),
        approval_policy: crate::agent::policy::ApprovalPolicy::default(),
        created_at_ms: 0,
        updated_at_ms: 0,
        schema_version: crate::agent::model::AGENT_SCHEMA_VERSION,
    };
    store.create(definition.clone()).expect("definition saved");

    let agent_events = Arc::new(crate::agent::events::AgentEventBus::new());
    let finished = Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let finished = Arc::clone(&finished);
        agent_events.subscribe(Box::new(move |event| {
            if let crate::agent::AgentEvent::ExecutionFinished { status, .. } = event {
                finished.lock().expect("finished lock").push(*status);
            }
        }));
    }

    let runtime = crate::agent::runtime::AgentRuntime::new(
        Arc::clone(&store),
        Arc::new(providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::new(crate::agent::memory::MemoryStore::new(
            temp.path().join("agents"),
        )),
        Arc::clone(&agent_events),
    );

    let started_count = metrics::global().snapshot().agents.started;
    let descriptor = runtime
        .run(&definition.id, "Open about:blank and describe it")
        .expect("execution accepted");
    assert_eq!(descriptor.phase, "initializing");

    // Wait (bounded) for the worker to persist its final record.
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let records = store.list_executions(&definition.id).expect("history read");
        if !records.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "agent execution did not finish within 90 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    let record = &store.list_executions(&definition.id).unwrap()[0];
    assert_eq!(record.execution_id, descriptor.execution_id);
    assert_eq!(
        record.status,
        crate::agent::model::ExecutionStatus::Completed,
        "steps: {:?}",
        record.steps
    );
    assert_eq!(
        record.result_summary.as_deref(),
        Some("observed the blank page")
    );
    assert_eq!(record.steps.len(), 2);
    assert!(record
        .steps
        .iter()
        .all(|step| step.status == crate::agent::model::StepStatus::Completed));
    assert!(record.steps.iter().any(|step| step.tool == "navigate"));
    // The bus also reported the terminal status exactly once.
    assert_eq!(
        finished.lock().expect("finished lock").as_slice(),
        &[crate::agent::model::ExecutionStatus::Completed]
    );

    // The sanitized trace was written during the run and ends at `finished`.
    let trace = store
        .read_trace(&definition.id, &record.execution_id)
        .unwrap();
    assert_eq!(trace.first().expect("started line").kind, "started");
    assert!(trace
        .iter()
        .any(|event| event.kind == "tool_completed" && event.tool.as_deref() == Some("navigate")));
    let last = trace.last().expect("terminal line");
    assert_eq!(last.kind, "finished");
    assert_eq!(last.status.as_deref(), Some("completed"));

    // Counters observed the run start and its completion.
    let counters = metrics::global().snapshot().agents;
    assert!(counters.started > started_count);
    assert!(counters.completed >= 1);
    assert!(counters.tool_calls >= 2);

    // The browser was cleaned up by the runtime itself (every exit path).
    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the execution"
    );
}

#[test]
fn agent_tool_path_over_real_chromium() {
    if !live_enabled() {
        return;
    }

    let temp = tempfile::tempdir().expect("temp dir");
    let runtime_dir = temp.path().join("runtimes");

    let engines = Arc::new(EngineRegistry::new(runtime_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);

    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        events.clone(),
        Duration::from_secs(5),
    ));
    let runtime_manager = RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    );

    let descriptor = runtime_manager
        .create_runtime(
            Engine::Chromium,
            None,
            None,
            None,
            true,
            Some("about:blank".to_string()),
            None,
        )
        .expect("runtime should create");
    let started = runtime_manager
        .start_runtime(&descriptor.runtime_id)
        .expect("headless chromium should start");

    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );

    // Agent-owned session under the observe preset.
    let permissions = crate::agent::permissions::session_permissions(McpAccessPreset::ObserveOnly);
    let session = sessions
        .create_session_with_permissions(
            &started.runtime_id,
            SessionOwner::Agent {
                id: "agent_live".to_string(),
            },
            permissions,
        )
        .expect("agent session should attach");
    let page_id = sessions
        .list_pages(&session.session_id)
        .expect("pages listed")
        .first()
        .map(|page| page.page_id.clone())
        .expect("at least one page");

    let execute = |name: &str, args: serde_json::Value| {
        automation.execute(crate::automation::model::AutomationRequest {
            session_id: session.session_id.clone(),
            action_id: None,
            operation: tools::build_operation(name, &page_id, &args).expect("tool builds"),
        })
    };

    // Navigation is Standard tier → DENIED under observe-only at the session
    // permission pipeline. The pipeline reports denials as failed actions
    // carrying the original PERMISSION_DENIED code (the same shape an agent
    // loop receives and classifies as a denied step).
    let nav = execute("navigate", serde_json::json!({"url": "about:blank"}))
        .expect("execute answers with a result");
    assert_eq!(
        nav.status,
        crate::automation::model::ActionStatus::Failed,
        "observe-only agents must not be able to navigate"
    );
    let nav_code = nav
        .error
        .map(|error| error.code)
        .unwrap_or_else(|| String::from("<no code>"));
    assert!(
        nav_code.contains("PERMISSION") || nav_code.contains("CAPABILITY"),
        "expected a permission-shaped denial, got {nav_code}"
    );

    // Snapshot IS allowed under observe.
    let snap = execute("snapshot", serde_json::json!({})).expect("snapshot allowed");
    assert_eq!(
        snap.status,
        crate::automation::model::ActionStatus::Completed
    );

    // evaluate is Advanced tier → denied under observe (same failed-action
    // denial shape as navigation).
    let eval = execute("evaluate", serde_json::json!({"script": "1+1"}))
        .expect("execute answers with a result");
    assert_eq!(
        eval.status,
        crate::automation::model::ActionStatus::Failed,
        "evaluate must be denied under observe preset"
    );
    let eval_code = eval
        .error
        .map(|error| error.code)
        .unwrap_or_else(|| String::from("<no code>"));
    assert!(
        eval_code.contains("PERMISSION") || eval_code.contains("CAPABILITY"),
        "expected a permission-shaped denial, got {eval_code}"
    );

    // Cleanup mirrors the runtime's own exit path.
    let _ = sessions.close_session(&session.session_id);
    runtime_manager
        .stop_runtime(&started.runtime_id)
        .expect("browser should stop");
}

/// Stage 21 end-to-end (stage21.md §36) over a REAL headless Chromium:
/// execution 1 saves an approved fact via `memory_save`; execution 2 (same
/// agent, fresh browser) retrieves it into context — proven by the store's
/// `last_accessed` bump plus the read counter. This proves memory persists
/// *intentionally* (explicit tool call, admission-gated), never accidentally.
#[test]
fn agent_memory_persists_across_executions_over_real_chromium() {
    use crate::agent::memory::MemoryStore;

    if !live_enabled() {
        return;
    }

    let temp = tempfile::tempdir().expect("temp dir");
    let runtime_dir = temp.path().join("runtimes");

    let engines = Arc::new(EngineRegistry::new(runtime_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);

    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        events.clone(),
        Duration::from_secs(5),
    ));
    let runtime_manager = RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    );

    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );

    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::{CredentialStore, InMemoryCredentialStore};
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("profiles")),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let profile = profiles
        .create(&CreateProfileRequest {
            name: "Agent memory live".to_string(),
            ..Default::default()
        })
        .expect("profile created");

    let store = Arc::new(crate::agent::store::AgentStore::new(
        temp.path().join("agents"),
    ));
    // ONE shared mock script serves both executions: save→finish, then
    // snapshot→finish (the loop re-observes before finishing).
    let mut adapters = std::collections::HashMap::new();
    let tool_turn = |id: &str, name: String, arguments: serde_json::Value| {
        crate::agent::provider::ChatResponse {
            text: None,
            tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                id: id.to_string(),
                name,
                arguments,
            }],
            input_tokens: Some(10),
            output_tokens: Some(4),
        }
    };
    adapters.insert(
        crate::agent::model::ProviderKind::Mock,
        Arc::new(crate::agent::provider::mock::MockAdapter::scripted(vec![
            tool_turn(
                "live_mem_save",
                crate::agent::memory::MEMORY_SAVE_TOOL.to_string(),
                serde_json::json!({
                    "content": "the workspace booking link is https://example.test/book",
                    "kind": "preference"
                }),
            ),
            {
                let mut turn = tool_turn(
                    "live_mem_finish",
                    tools::FINISH_TOOL.to_string(),
                    serde_json::json!({"summary": "saved the booking link", "success": true}),
                );
                turn.input_tokens = Some(14);
                turn.output_tokens = Some(6);
                turn
            },
            tool_turn("live_snap2", "snapshot".to_string(), serde_json::json!({})),
            {
                let mut turn = tool_turn(
                    "live_finish2",
                    tools::FINISH_TOOL.to_string(),
                    serde_json::json!({"summary": "second run done", "success": true}),
                );
                turn.input_tokens = Some(16);
                turn.output_tokens = Some(6);
                turn
            },
        ])) as Arc<dyn crate::agent::provider::ProviderAdapter>,
    );
    let credentials = Arc::new(InMemoryCredentialStore::new());
    credentials
        .set(
            &crate::agent::manager::credential_id(crate::agent::model::ProviderKind::Mock),
            "",
            "live-gate-key",
        )
        .expect("seed mock credential");
    let providers_manager = crate::agent::manager::AiProviderManager::with_mock(
        adapters,
        credentials,
        crate::agent::store::AgentStore::new(temp.path().join("agents")),
    );

    let memory_policy = crate::agent::memory::MemoryPolicy {
        enabled: true,
        retention: crate::agent::memory::model::RetentionPreset::Days30,
    };
    let definition = crate::agent::model::AgentDefinition {
        id: crate::runtime::id::next_agent_id(),
        name: "Memory probe".to_string(),
        description: String::new(),
        profile_id: profile.id.clone(),
        provider_id: crate::agent::model::ProviderKind::Mock,
        model: "mock-model".to_string(),
        permission_preset: McpAccessPreset::BrowseAndInteract,
        limits: crate::agent::model::ExecutionLimits::sanitized(10, 10, 120_000, 2, 0),
        observation_level: crate::agent::model::ObservationLevel::Standard,
        memory_policy,
        approval_policy: crate::agent::policy::ApprovalPolicy::default(),
        created_at_ms: 0,
        updated_at_ms: 0,
        schema_version: crate::agent::model::AGENT_SCHEMA_VERSION,
    };
    store.create(definition.clone()).expect("definition saved");

    let agent_events = Arc::new(crate::agent::events::AgentEventBus::new());
    let finished = Arc::new(std::sync::Mutex::new(Vec::new()));
    let saved_events = Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let finished = Arc::clone(&finished);
        let saved_events = Arc::clone(&saved_events);
        agent_events.subscribe(Box::new(move |event| match event {
            crate::agent::AgentEvent::ExecutionFinished { status, .. } => {
                finished.lock().expect("finished lock").push(*status);
            }
            crate::agent::AgentEvent::MemorySaved { created, .. } => {
                saved_events.lock().expect("saved lock").push(*created);
            }
            _ => {}
        }));
    }

    let memory_store = Arc::new(MemoryStore::new(temp.path().join("agents")));
    let runtime = crate::agent::runtime::AgentRuntime::new(
        Arc::clone(&store),
        Arc::new(providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::clone(&memory_store),
        Arc::clone(&agent_events),
    );

    fn wait_for_record(
        store: &crate::agent::store::AgentStore,
        agent_id: &str,
    ) -> crate::agent::model::ExecutionRecord {
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let records = store.list_executions(agent_id).expect("history read");
            if let Some(record) = records.first() {
                return record.clone();
            }
            assert!(
                Instant::now() < deadline,
                "agent execution did not finish within 90 s"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    // --- Execution 1: learn + explicitly persist --------------------------
    runtime
        .run(&definition.id, "Find the booking link")
        .expect("execution 1 accepted");
    let record1 = wait_for_record(&store, &definition.id);
    assert_eq!(
        record1.status,
        crate::agent::model::ExecutionStatus::Completed,
        "steps: {:?}",
        record1.steps
    );
    assert!(record1
        .steps
        .iter()
        .any(|step| step.tool == crate::agent::memory::MEMORY_SAVE_TOOL
            && step.status == crate::agent::model::StepStatus::Completed));

    // Exactly one admitted save reached the store, admission-shaped.
    let items = memory_store.list(&definition.id).expect("memory listed");
    assert_eq!(items.len(), 1, "exactly one durable item expected");
    assert_eq!(
        items[0].content,
        "the workspace booking link is https://example.test/book"
    );
    assert_eq!(
        items[0].source,
        crate::agent::memory::model::MemorySource::Agent
    );
    assert_eq!(
        items[0].confidence,
        crate::agent::memory::model::MemoryConfidence::Inferred
    );
    assert_eq!(
        items[0].kind,
        crate::agent::memory::model::MemoryKind::Preference
    );
    // Retention policy computed a deterministic expiry.
    assert!(items[0].expires_at_ms.is_some());
    let accessed_after_save = items[0].last_accessed_at_ms;
    assert_eq!(
        saved_events.lock().expect("saved lock").as_slice(),
        &[true],
        "one created (not reinforced) save event expected"
    );

    // --- Execution 2: retrieve + continue ---------------------------------
    runtime
        .run(&definition.id, "Use the booking link again")
        .expect("execution 2 accepted");
    let deadline = Instant::now() + Duration::from_secs(90);
    while finished.lock().expect("finished lock").len() < 2 {
        assert!(
            Instant::now() < deadline,
            "execution 2 did not finish within 90 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let records = store.list_executions(&definition.id).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(
        records[0].status,
        crate::agent::model::ExecutionStatus::Completed,
        "steps: {:?}",
        records[0].steps
    );

    // The start-of-run retrieval touched the item — proof it was pulled into
    // context (current observation still outranks it per AGENT_MEMORY §77).
    let items = memory_store.list(&definition.id).unwrap();
    assert_eq!(items.len(), 1, "retrieval must not duplicate items");
    assert!(
        items[0].last_accessed_at_ms > accessed_after_save,
        "expected last_accessed bump from execution-2 retrieval"
    );

    // Counters observed both directions of the memory lifecycle.
    let counters = metrics::global().snapshot().agents;
    assert!(counters.memory_writes >= 1);
    assert!(counters.memory_reads >= 1);

    // No browser survives either run.
    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the executions"
    );
}

/// Stage 22 end-to-end over a REAL headless Chromium: an agent whose policy
/// says ASK for page interaction suspends in `WaitingForPermission`, a human
/// decision arrives over IPC (`approval_decide`), and the runtime either
/// executes exactly the bound action (approve) or records a structured
/// denial (deny). Proves the approval machinery against the real browser,
/// not just hermetically.
#[test]
fn agent_approval_flow_over_real_chromium() {
    if !live_enabled() {
        return;
    }

    let temp = tempfile::tempdir().expect("temp dir");
    let runtime_dir = temp.path().join("runtimes");

    let engines = Arc::new(EngineRegistry::new(runtime_dir));
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);

    let registry = Arc::new(RuntimeRegistry::new());
    let events = Arc::new(crate::runtime::EventBus::new());
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        events.clone(),
        Duration::from_secs(5),
    ));
    let runtime_manager = RuntimeManager::new(
        Arc::clone(&registry),
        providers,
        events,
        health,
        ResourceLimits::default(),
    );

    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );

    let repository = ProfileRepository::new(temp.path().join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::{CredentialStore, InMemoryCredentialStore};
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(temp.path().join("profiles")),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let profile = profiles
        .create(&CreateProfileRequest {
            name: "Agent approval live".to_string(),
            ..Default::default()
        })
        .expect("profile created");

    let store = Arc::new(crate::agent::store::AgentStore::new(
        temp.path().join("agents"),
    ));
    // Script serves both executions: exec1 click→finish(approved path);
    // exec2 click→finish(denied path). The click triggers ASK each time
    // because the policy below resolves interact→Ask.
    let mut adapters = std::collections::HashMap::new();
    let tool_turn = |id: &str, name: String, arguments: serde_json::Value| {
        crate::agent::provider::ChatResponse {
            text: None,
            tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                id: id.to_string(),
                name,
                arguments,
            }],
            input_tokens: Some(10),
            output_tokens: Some(4),
        }
    };
    let click_turn = tool_turn(
        "live_click",
        "click".to_string(),
        serde_json::json!({"target": {"selector": "body"}}),
    );
    adapters.insert(
        crate::agent::model::ProviderKind::Mock,
        Arc::new(crate::agent::provider::mock::MockAdapter::scripted(vec![
            click_turn.clone(),
            tool_turn(
                "live_finish_ok",
                tools::FINISH_TOOL.to_string(),
                serde_json::json!({"summary": "clicked after approval", "success": true}),
            ),
            click_turn,
            tool_turn(
                "live_finish_deny",
                tools::FINISH_TOOL.to_string(),
                serde_json::json!({"summary": "could not act", "success": false}),
            ),
        ])) as Arc<dyn crate::agent::provider::ProviderAdapter>,
    );
    let credentials = Arc::new(InMemoryCredentialStore::new());
    credentials
        .set(
            &crate::agent::manager::credential_id(crate::agent::model::ProviderKind::Mock),
            "",
            "live-gate-key",
        )
        .expect("seed mock credential");
    let providers_manager = crate::agent::manager::AiProviderManager::with_mock(
        adapters,
        credentials,
        crate::agent::store::AgentStore::new(temp.path().join("agents")),
    );

    // Safe preset: observe+navigate run freely, page interaction asks first.
    let approval_policy = crate::agent::policy::ApprovalPolicy {
        preset: crate::agent::policy::ApprovalPreset::Safe,
        ..Default::default()
    };
    let definition = crate::agent::model::AgentDefinition {
        id: crate::runtime::id::next_agent_id(),
        name: "Approval probe".to_string(),
        description: String::new(),
        profile_id: profile.id.clone(),
        provider_id: crate::agent::model::ProviderKind::Mock,
        model: "mock-model".to_string(),
        permission_preset: McpAccessPreset::BrowseAndInteract,
        limits: crate::agent::model::ExecutionLimits::sanitized(10, 10, 180_000, 2, 0),
        observation_level: crate::agent::model::ObservationLevel::Standard,
        memory_policy: crate::agent::memory::MemoryPolicy::default(),
        approval_policy,
        created_at_ms: 0,
        updated_at_ms: 0,
        schema_version: crate::agent::model::AGENT_SCHEMA_VERSION,
    };
    store.create(definition.clone()).expect("definition saved");

    let agent_events = Arc::new(crate::agent::events::AgentEventBus::new());
    let finished = Arc::new(std::sync::Mutex::new(Vec::new()));
    let approval_events = Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let finished = Arc::clone(&finished);
        let approval_events = Arc::clone(&approval_events);
        agent_events.subscribe(Box::new(move |event| match event {
            crate::agent::AgentEvent::ExecutionFinished { status, .. } => {
                finished.lock().expect("finished lock").push(*status);
            }
            crate::agent::AgentEvent::ApprovalResolved { outcome, .. } => {
                approval_events
                    .lock()
                    .expect("approval lock")
                    .push(outcome.clone());
            }
            _ => {}
        }));
    }

    let runtime = crate::agent::runtime::AgentRuntime::new(
        Arc::clone(&store),
        Arc::new(providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::new(crate::agent::memory::MemoryStore::new(
            temp.path().join("agents"),
        )),
        Arc::clone(&agent_events),
    );

    fn wait_for_approval(runtime: &crate::agent::runtime::AgentRuntime) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let pending = runtime.approvals_list();
            if let Some(request) = pending.first() {
                return request.id.clone();
            }
            assert!(Instant::now() < deadline, "approval request never appeared");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    // --- Execution 1: ASK → human approves → action runs -------------------
    runtime
        .run(&definition.id, "Click something")
        .expect("execution 1 accepted");
    let approval_id = wait_for_approval(&runtime);
    // Replay protection is observable before deciding too: unknown ids refuse.
    assert!(runtime
        .approval_decide("approval_does_not_exist", true)
        .is_err());
    runtime
        .approval_decide(&approval_id, true)
        .expect("first decision wins");

    let deadline = Instant::now() + Duration::from_secs(90);
    while finished.lock().expect("finished lock").is_empty() {
        assert!(Instant::now() < deadline, "execution 1 did not finish");
        std::thread::sleep(Duration::from_millis(100));
    }
    let records = store.list_executions(&definition.id).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0].status,
        crate::agent::model::ExecutionStatus::Completed,
        "steps: {:?}",
        records[0].steps
    );
    let click_step = records[0]
        .steps
        .iter()
        .find(|step| step.tool == "click")
        .expect("click step recorded");
    assert_eq!(
        click_step.status,
        crate::agent::model::StepStatus::Completed
    );
    assert_eq!(
        finished.lock().expect("finished lock").as_slice(),
        &[crate::agent::model::ExecutionStatus::Completed]
    );
    assert_eq!(
        approval_events.lock().expect("approval lock").as_slice(),
        &["approved".to_string()]
    );
    // The sanitized trace carries the approval lifecycle as metadata only.
    let trace = store
        .read_trace(&definition.id, &records[0].execution_id)
        .unwrap();
    assert!(trace.iter().any(|event| event.kind == "approval_requested"));
    assert!(trace
        .iter()
        .any(|event| event.kind == "approval_resolved"
            && event.status.as_deref() == Some("approved")));

    // --- Execution 2: ASK → human denies → structured refusal --------------
    runtime
        .run(&definition.id, "Click again")
        .expect("execution 2 accepted");
    let approval_id2 = wait_for_approval(&runtime);
    runtime
        .approval_decide(&approval_id2, false)
        .expect("deny accepted");

    let deadline = Instant::now() + Duration::from_secs(90);
    while finished.lock().expect("finished lock").len() < 2 {
        assert!(Instant::now() < deadline, "execution 2 did not finish");
        std::thread::sleep(Duration::from_millis(100));
    }
    let records = store.list_executions(&definition.id).unwrap();
    assert_eq!(records.len(), 2);
    let denied_click = records[0]
        .steps
        .iter()
        .find(|step| step.tool == "click")
        .expect("denied click recorded");
    assert_eq!(
        denied_click.status,
        crate::agent::model::StepStatus::Denied,
        "a denied approval must classify as a denied step"
    );
    assert_eq!(
        denied_click.error_code.as_deref(),
        Some("AGENT_APPROVAL_DENIED"),
        "stable refusal code expected"
    );
    assert_eq!(
        approval_events.lock().expect("approval lock").as_slice(),
        &["approved".to_string(), "denied".to_string()]
    );

    // Counters observed the full approval lifecycle.
    let counters = metrics::global().snapshot().agents;
    assert!(counters.approvals_requested >= 2);
    assert!(counters.approvals_granted >= 1);
    assert!(counters.approvals_denied >= 1);

    // No browser survives either run.
    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the executions"
    );
}
