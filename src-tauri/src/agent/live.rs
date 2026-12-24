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

/// Minimal stderr logger so live tests surface agent-runtime INFO logs
/// (launch, tool dispatch, phase changes) — tests otherwise silence `log`.
fn init_test_logger() {
    use log::LevelFilter;
    struct TestLogger;
    impl log::Log for TestLogger {
        fn enabled(&self, _metadata: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            if record.target().starts_with("keres") || record.target().starts_with("agent") {
                eprintln!("[test] {}: {}", record.level(), record.args());
            }
        }
        fn flush(&self) {}
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = log::set_boxed_logger(Box::new(TestLogger));
        log::set_max_level(LevelFilter::Debug);
    });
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
                    thought_signature: None,
                }],
                input_tokens: Some(10),
                output_tokens: Some(4),

                finish_reason: None,
            },
            crate::agent::provider::ChatResponse {
                text: None,
                tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                    id: "live_snap".to_string(),
                    name: "snapshot".to_string(),
                    arguments: serde_json::json!({}),
                    thought_signature: None,
                }],
                input_tokens: Some(12),
                output_tokens: Some(4),

                finish_reason: None,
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
                    thought_signature: None,
                }],
                input_tokens: Some(14),
                output_tokens: Some(6),

                finish_reason: None,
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
fn recording_replays_the_same_steps_llm_free_over_real_chromium() {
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

    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::{CredentialStore, InMemoryCredentialStore};
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environment_runtime = Arc::clone(&runtime_manager);
    let profiles = Arc::new(ProfileManager::new(
        ProfileRepository::new(temp.path().join("profiles")),
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(temp.path().join("profiles")),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        )),
        Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let profile = profiles
        .create(&CreateProfileRequest {
            name: "Replay live".to_string(),
            ..Default::default()
            })
        .expect("profile created");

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
                    id: "replay_nav".to_string(),
                    name: "navigate".to_string(),
                    arguments: serde_json::json!({"url": "https://example.com"}),
                    thought_signature: None,
                }],
                input_tokens: None,
                output_tokens: None,

                finish_reason: None,
            },
            crate::agent::provider::ChatResponse {
                text: None,
                tool_calls: vec![crate::agent::provider::NormalizedToolCall {
                    id: "replay_finish".to_string(),
                    name: tools::FINISH_TOOL.to_string(),
                    arguments: serde_json::json!({
                        "summary": "reached the blank page",
                        "success": true
                    }),
                    thought_signature: None,
                }],
                input_tokens: None,
                output_tokens: None,

                finish_reason: None,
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

    let definition = crate::agent::model::AgentDefinition {
        id: crate::runtime::id::next_agent_id(),
        name: "Replay probe".to_string(),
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
    // The test constructor derives the recordings dir from the agents dir.
    let recordings = crate::agent::recording::RecordingStore::new(temp.path().join("recordings"));

    // 1. Live run compiles a recording (2 steps + finish). The goal avoids
    // "open/visit/go to" so the deterministic auto-navigate planner cannot
    // inject a spurious step; example.com is a reliable navigation target.
    let descriptor = runtime
        .run(&definition.id, "Load example.com and finish")
        .expect("execution accepted");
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
    assert_eq!(
        store.list_executions(&definition.id).unwrap()[0].status,
        crate::agent::model::ExecutionStatus::Completed,
        "live steps: {:?}",
        store.list_executions(&definition.id).unwrap()[0].steps,
    );

    // The recording persisted automatically with the full step stream.
    let recorded_list = recordings.list().expect("recordings listed");
    assert_eq!(recorded_list.len(), 1);
    let recording = &recorded_list[0];
    assert_eq!(recording.source_execution_id, descriptor.execution_id);
    assert_eq!(
        recording.status,
        crate::agent::recording::RecordingStatus::Completed
    );
    assert_eq!(recording.steps.len(), 2); // navigate + finish
    assert_eq!(recording.steps[0].tool, "navigate");
    assert_eq!(recording.steps[1].tool, "finish");
    assert!(recording.finished_cleanly());

    // 2. Replay the compiled task LLM-free and confirm the same steps ran.
    let replay = runtime
        .playback(&recording.recording_id, None)
        .expect("playback accepted");
    let deadline = Instant::now() + Duration::from_secs(150);
    loop {
        let records = store.list_executions(&definition.id).expect("history read");
        if records
            .iter()
            .any(|r| r.execution_id == replay.execution_id)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "recording replay did not finish within 90 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let replay_record = store
        .list_executions(&definition.id)
        .unwrap()
        .into_iter()
        .find(|r| r.execution_id == replay.execution_id)
        .unwrap();
    assert_eq!(
        replay_record.status,
        crate::agent::model::ExecutionStatus::Completed,
        "replay steps: {:?}",
        replay_record.steps
    );
    // The replayed step stream mirrors the recording (minus the finish step,
    // which is consumed as the terminal verdict, not re-executed).
    assert!(replay_record.steps.iter().any(|s| s.tool == "navigate"));
    assert!(replay_record
        .steps
        .iter()
        .all(|s| s.status == crate::agent::model::StepStatus::Completed));

    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the replay"
    );
}

#[test]
fn recording_replay_flows_generated_values_over_real_chromium() {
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

    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::credential_store::InMemoryCredentialStore;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environment_runtime = Arc::clone(&runtime_manager);
    let profiles = Arc::new(ProfileManager::new(
        ProfileRepository::new(temp.path().join("profiles")),
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(temp.path().join("profiles")),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        )),
        Arc::new(NetworkManager::new(
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let profile = profiles
        .create(&CreateProfileRequest {
            name: "Replay flow live".to_string(),
            ..Default::default()
            })
        .expect("profile created");

    let store = Arc::new(crate::agent::store::AgentStore::new(
        temp.path().join("agents"),
    ));
    let definition = crate::agent::model::AgentDefinition {
        id: crate::runtime::id::next_agent_id(),
        name: "Replay flow probe".to_string(),
        description: String::new(),
        profile_id: profile.id.clone(),
        provider_id: crate::agent::model::ProviderKind::Mock,
        model: "mock-model".to_string(),
        // evaluate is Advanced tier: only the fully-automate level grants it.
        permission_preset: crate::config::McpAccessPreset::FullyAutomate,
        limits: crate::agent::model::ExecutionLimits::sanitized(10, 10, 180_000, 2, 0),
        observation_level: crate::agent::model::ObservationLevel::Standard,
        memory_policy: crate::agent::memory::MemoryPolicy::default(),
        // evaluate (arbitrary JS) is Script-class → Ask under the Balanced
        // default; Autonomous lets it run, so replay (which fails Ask closed)
        // may execute it.
        approval_policy: crate::agent::policy::ApprovalPolicy {
            preset: crate::agent::policy::ApprovalPreset::Autonomous,
            ..Default::default()
        },
        created_at_ms: 0,
        updated_at_ms: 0,
        schema_version: crate::agent::model::AGENT_SCHEMA_VERSION,
    };
    store.create(definition.clone()).expect("definition saved");

    let agent_events = Arc::new(crate::agent::events::AgentEventBus::new());
    // Playback never calls the provider — an empty mock manager is enough.
    let providers_manager = crate::agent::manager::AiProviderManager::with_mock(
        std::collections::HashMap::new(),
        Arc::new(InMemoryCredentialStore::new()),
        crate::agent::store::AgentStore::new(temp.path().join("agents")),
    );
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
    let recordings = crate::agent::recording::RecordingStore::new(temp.path().join("recordings"));

    // Build the recording deterministically (offline): the agent generated a
    // code "424242" via evaluate and wrote it to the workspace. On replay the
    // SAME evaluate script runs over real Chromium and produces a DIFFERENT
    // code; the compiler's value-flow edge must flow the fresh code into
    // write_file instead of the compiled one.
    let mut writer = crate::agent::recording::RecordingWriter::new(
        "exec_flow",
        &definition.id,
        &definition.name,
        &profile.id,
        "Save a fresh generated code and finish",
    );
    writer.begin_step(
        "navigate",
        serde_json::json!({"url": "https://example.com"}),
        Some("page_1".into()),
        vec![],
    );
    writer.complete_step(
        crate::agent::model::StepStatus::Completed,
        None,
        Some(serde_json::json!({"status": "COMPLETED"})),
        120,
        Some("page_1".into()),
        Some("https://example.com".into()),
    );
    writer.begin_step(
        "evaluate",
        serde_json::json!({"script": "JSON.stringify({code: String(Math.floor(Math.random()*1000000))})"}),
        Some("page_1".into()),
        vec![],
    );
    writer.complete_step(
        crate::agent::model::StepStatus::Completed,
        None,
        Some(serde_json::json!("{\"code\":\"424242\"}")),
        5,
        Some("page_1".into()),
        Some("https://example.com".into()),
    );
    writer.begin_step(
        "write_file",
        serde_json::json!({"path": "generated.txt", "content": "code=424242"}),
        Some("page_1".into()),
        vec![],
    );
    writer.complete_step(
        crate::agent::model::StepStatus::Completed,
        None,
        Some(serde_json::json!({"written": true})),
        3,
        Some("page_1".into()),
        Some("https://example.com".into()),
    );
    writer.record_finish("generated and saved a code", true);
    let recording = writer.finalize(crate::agent::recording::RecordingStatus::Completed, 500);
    recordings.save(&recording).expect("recording saved");

    // The compiler proves the value flow evaluate → write_file.
    let compiled = crate::agent::compiler::compile_recording(&recording);
    assert_eq!(compiled.stats.query_count, 1);
    assert!(compiled.edges.iter().any(|edge| {
        edge.from_seq == 2
            && edge.to_seq == 3
            && edge.recorded_value == "424242"
            && edge.role.as_deref() == Some("code")
    }));

    // Replay LLM-free over real Chromium; the write_file must carry a FRESH
    // code, not the compiled "424242".
    init_test_logger();
    let replay = runtime
        .playback(&recording.recording_id, None)
        .expect("playback accepted");
    let deadline = Instant::now() + Duration::from_secs(150);
    loop {
        let records = store.list_executions(&definition.id).expect("history read");
        if records
            .iter()
            .any(|record| record.execution_id == replay.execution_id)
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "recording replay did not finish within 150 s"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let replay_record = store
        .list_executions(&definition.id)
        .unwrap()
        .into_iter()
        .find(|record| record.execution_id == replay.execution_id)
        .unwrap();
    assert_eq!(
        replay_record.status,
        crate::agent::model::ExecutionStatus::Completed,
        "replay steps: {:?}",
        replay_record.steps
    );

    // The workspace file must now hold the freshly generated code.
    let workspace_file = temp
        .path()
        .join("agents")
        .join(&definition.id)
        .join("workspace")
        .join("generated.txt");
    let written = std::fs::read_to_string(&workspace_file).expect("workspace file written");
    let written = written.trim();
    assert!(
        written.starts_with("code=") && written.len() > "code=".len(),
        "unexpected file content: {written}"
    );
    assert_ne!(
        written, "code=424242",
        "replay must write the FRESH generated code, not the compiled one"
    );
    let code = written.trim_start_matches("code=");
    assert!(
        !code.is_empty() && code.chars().all(|c| c.is_ascii_digit()),
        "fresh code is not a numeric code: {written}"
    );

    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the replay"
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
                thought_signature: None,
            }],
            input_tokens: Some(10),
            output_tokens: Some(4),

            finish_reason: None,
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
                thought_signature: None,
            }],
            input_tokens: Some(10),
            output_tokens: Some(4),

            finish_reason: None,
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

/// Small-model round: drive the USER'S REAL agents (e.g. one bound to
/// keres_local's Qwen GGUF sidecar, one to ollama_cloud gemma4) through the
/// FULL production stack — real keyring credentials, real profiles, real
/// Chromium, real sidecar — against the canonical failing goal
/// ("open Google and click on sign in button").
///
/// Gated behind `KERES_TEST_REAL_AGENTS=1` so ordinary suites never touch
/// user data or spend tokens. Optional allowlist:
/// `KERES_TEST_REAL_AGENTS_ONLY=<name-substring>[,<substring>…]`.
///
/// Assertions are honest about what intelligence cannot guarantee: every
/// terminal status is acceptable EXCEPT crashes/panics; what MUST hold is
/// bounded behavior (steps within limits, browser cleaned up, record
/// persisted with an observation pipeline that worked).
#[test]
fn real_agents_smoke_over_installed_stack() {
    use crate::network::credential_store::KeyringCredentialStore;
    use crate::sidecar::SidecarManager;

    if std::env::var_os("KERES_TEST_REAL_AGENTS").is_none() {
        eprintln!(
            "skipping: set KERES_TEST_REAL_AGENTS=1 to drive the real configured \
             agents (uses keyring + downloads-free local model + tokens)"
        );
        return;
    }

    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist for the real-agent smoke");
    };
    let base = appdata.join("com.keres.browser");

    let store = Arc::new(crate::agent::store::AgentStore::new(base.join("agents")));
    let all = store.list().expect("read real agents");
    assert!(!all.is_empty(), "no agents configured");
    let allowlist: Option<Vec<String>> =
        std::env::var("KERES_TEST_REAL_AGENTS_ONLY")
            .ok()
            .map(|value| {
                value
                    .split(',')
                    .map(|entry| entry.trim().to_lowercase())
                    .filter(|entry| !entry.is_empty())
                    .collect()
            });
    let probe_mode = allowlist
        .as_ref()
        .map(|list| list.iter().any(|entry| entry == "probe"))
        .unwrap_or(false);
    let targets: Vec<_> = all
        .into_iter()
        .filter(|agent| match (&allowlist, probe_mode) {
            (_, true) => true, // probe mode runs no agents at all
            (Some(list), _) => list.iter().any(|needle| {
                if let Some(kind) = needle.strip_prefix("provider:") {
                    agent.provider_id.as_str() == kind
                } else {
                    agent.name.to_lowercase().contains(needle)
                }
            }),
            (None, _) => true,
        })
        .collect();
    assert!(
        !targets.is_empty() || probe_mode,
        "allowlist filtered out every agent"
    );
    for agent in &targets {
        println!(
            "[smoke] agent '{}' provider={} model={} profile={}",
            agent.name,
            agent.provider_id.as_str(),
            agent.model,
            agent.profile_id
        );
    }

    // --- production stack over REAL roots -----------------------------------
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

    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );

    let repository = ProfileRepository::new(base.join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(base.join("profiles")),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    let providers_manager = crate::agent::manager::AiProviderManager::new(
        crate::agent::manager::production_adapters(),
        Arc::new(KeyringCredentialStore),
        crate::agent::store::AgentStore::new(base.join("agents")),
    );
    let sidecar = Arc::new(SidecarManager::new(runtimes_dir.join("keres-local")));
    providers_manager.attach_sidecar(Arc::clone(&sidecar));

    let runtime = crate::agent::runtime::AgentRuntime::new(
        Arc::clone(&store),
        Arc::new(providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::new(crate::agent::memory::MemoryStore::new(base.join("agents"))),
        Arc::new(crate::agent::events::AgentEventBus::new()),
    );

    // --- run each agent against the canonical goal --------------------------
    // --- engine probe: does THIS harness navigate at all? ------------------
    // Isolates "engine/harness problem" from "model sends a bad URL" when a
    // real agent's navigate fails instantly.
    {
        let probe_descriptor = runtime_manager
            .create_runtime(
                Engine::Chromium,
                None,
                None,
                None,
                true,
                Some("about:blank".to_string()),
                None,
            )
            .expect("probe runtime create");
        let started = runtime_manager
            .start_runtime(&probe_descriptor.runtime_id)
            .expect("probe runtime start");
        let perms = crate::agent::permissions::session_permissions(McpAccessPreset::FullyAutomate);
        let probe_session = sessions
            .create_session_with_permissions(
                &started.runtime_id,
                SessionOwner::Agent {
                    id: "smoke_probe".to_string(),
                },
                perms,
            )
            .expect("probe session");
        let probe_page = sessions
            .list_pages(&probe_session.session_id)
            .expect("probe pages")[0]
            .page_id
            .clone();
        let probe_result = automation.execute(crate::automation::model::AutomationRequest {
            session_id: probe_session.session_id.clone(),
            action_id: None,
            operation: tools::build_operation(
                "navigate",
                &probe_page,
                &serde_json::json!({ "url": "https://example.com" }),
            )
            .expect("probe op"),
        });
        match &probe_result {
            Ok(result) => println!(
                "[smoke] PROBE navigate https://example.com -> {:?} error={:?}",
                result.status, result.error
            ),
            Err(error) => {
                println!("[smoke] PROBE navigate https://example.com -> execute error {error}")
            }
        }
        // Count elements on the STABLE example.com page (interactive flags).
        let mut example_snap = automation.execute(crate::automation::model::AutomationRequest {
            session_id: probe_session.session_id.clone(),
            action_id: None,
            operation: tools::build_operation("snapshot", &probe_page, &serde_json::json!({}))
                .expect("probe snap example"),
        });
        for _ in 0..4 {
            if example_snap
                .as_ref()
                .map(|r| r.data.is_some())
                .unwrap_or(false)
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
            example_snap = automation.execute(crate::automation::model::AutomationRequest {
                session_id: probe_session.session_id.clone(),
                action_id: None,
                operation: tools::build_operation("snapshot", &probe_page, &serde_json::json!({}))
                    .expect("probe snap example retry"),
            });
        }
        match &example_snap {
            Err(error) => println!("[smoke] EXAMPLE snapshot execute error {error}"),
            Ok(result) => {
                let raw = result.data.clone().unwrap_or(serde_json::Value::Null);
                let value = raw.get("snapshot").cloned().unwrap_or(raw);
                let page: Result<crate::automation::model::PageSnapshot, _> =
                    serde_json::from_value(value);
                match page {
                    Ok(page) => {
                        println!(
                            "[smoke] EXAMPLE snapshot elements={} truncated={}",
                            page.elements.len(),
                            page.truncated
                        );
                        fn dump(
                            els: &[crate::automation::model::SnapshotElement],
                            depth: usize,
                            out: &mut Vec<String>,
                        ) {
                            for el in els {
                                out.push(format!(
                                    "{}[{}] tag={} role={:?} name={:?} text={:?} sel={:?}",
                                    "  ".repeat(depth.min(2)),
                                    el.ref_id,
                                    el.tag,
                                    el.role,
                                    el.name,
                                    el.text,
                                    el.selector
                                ));
                                dump(&el.children, depth + 1, out);
                            }
                        }
                        let mut lines = Vec::new();
                        dump(&page.elements, 0, &mut lines);
                        for line in lines.iter().take(20) {
                            println!("[smoke]   {line}");
                        }
                    }
                    Err(error) => println!("[smoke] EXAMPLE snapshot parse error {error}"),
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1500));
        // Diagnostic: what does google.com's interactive snapshot actually
        // contain for "sign in"? This tells us whether the deterministic
        // click executor can ever fire here.
        let probe_google = automation.execute(crate::automation::model::AutomationRequest {
            session_id: probe_session.session_id.clone(),
            action_id: None,
            operation: tools::build_operation(
                "navigate",
                &probe_page,
                &serde_json::json!({ "url": "https://google.com" }),
            )
            .expect("probe op google"),
        });
        match &probe_google {
            Ok(result) => println!(
                "[smoke] PROBE navigate https://google.com -> {:?} error={:?}",
                result.status, result.error
            ),
            Err(error) => println!("[smoke] PROBE google navigate execute error {error}"),
        }
        std::thread::sleep(std::time::Duration::from_millis(2500));
        let mut snap = automation.execute(crate::automation::model::AutomationRequest {
            session_id: probe_session.session_id.clone(),
            action_id: None,
            operation: tools::build_operation("snapshot", &probe_page, &serde_json::json!({}))
                .expect("probe snap"),
        });
        // Flaky DNS on this host: retry the snapshot until it yields real
        // element data (the agent path gets real data via its own wait).
        for _attempt in 0..5 {
            if snap.as_ref().map(|r| r.data.is_some()).unwrap_or(false) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
            snap = automation.execute(crate::automation::model::AutomationRequest {
                session_id: probe_session.session_id.clone(),
                action_id: None,
                operation: tools::build_operation("snapshot", &probe_page, &serde_json::json!({}))
                    .expect("probe snap retry"),
            });
        }
        match &snap {
            Err(error) => println!("[smoke] GOOGLE snapshot execute error {error}"),
            Ok(snap) => {
                let raw = snap.data.clone().unwrap_or(serde_json::Value::Null);
                let value = raw.get("snapshot").cloned().unwrap_or(raw);
                if let Ok(page) =
                    serde_json::from_value::<crate::automation::model::PageSnapshot>(value.clone())
                {
                    println!(
                        "[smoke] GOOGLE snapshot: {} elements (truncated={})",
                        page.elements.len(),
                        page.truncated
                    );
                    fn walk(
                        els: &[crate::automation::model::SnapshotElement],
                        acc: &mut Vec<String>,
                    ) {
                        for el in els {
                            let hay = format!(
                                "{} {} {}",
                                el.role.clone().unwrap_or_default(),
                                el.name.clone().unwrap_or_default(),
                                el.text.clone().unwrap_or_default()
                            );
                            if hay.to_lowercase().contains("sign")
                                || hay.to_lowercase().contains("google")
                            {
                                acc.push(format!(
                                    "[{}] {} name={:?} text={:?}",
                                    el.ref_id, el.tag, el.name, el.text
                                ));
                            }
                            walk(&el.children, acc);
                        }
                    }
                    let mut acc = Vec::new();
                    walk(&page.elements, &mut acc);
                    // Also dump the full interactive control list (first 20) so we
                    // can see what the matcher could ever find.
                    let mut all_interactive = Vec::new();
                    fn walk_all(
                        els: &[crate::automation::model::SnapshotElement],
                        acc: &mut Vec<String>,
                    ) {
                        for el in els {
                            let role = el.role.clone().unwrap_or_default();
                            if matches!(
                                role.as_str(),
                                "button" | "link" | "textbox" | "searchbox" | "combobox" | "tab"
                            ) {
                                acc.push(format!(
                                    "[{}] role={} name={:?} text={:?}",
                                    el.ref_id, role, el.name, el.text
                                ));
                            }
                            walk_all(&el.children, acc);
                        }
                    }
                    walk_all(&page.elements, &mut all_interactive);
                    for line in acc.iter().take(15) {
                        println!("[smoke]   el: {line}");
                    }
                    println!("[smoke]   INTERACTIVE({}):", all_interactive.len());
                    for line in all_interactive.iter().take(20) {
                        println!("[smoke]     {line}");
                    }
                    println!("[smoke]   ({} sign/google-ish elements total)", acc.len());
                } else {
                    let raw = serde_json::to_string(&value).unwrap_or_default();
                    println!(
                        "[smoke] GOOGLE snapshot PARSE FAILED; raw head: {}",
                        &raw[..raw.len().min(300)]
                    );
                }
            }
        }
        let _ = sessions.close_session(&probe_session.session_id);
        runtime_manager
            .stop_runtime(&probe_descriptor.runtime_id)
            .expect("probe runtime stop");
        // Fast diagnostic mode: only run the engine probe, skip the agents.
        if std::env::var("KERES_TEST_REAL_AGENTS_ONLY")
            .map(|value| value.eq_ignore_ascii_case("probe"))
            .unwrap_or(false)
        {
            return;
        }
    }

    let goal = std::env::var("KERES_TEST_REAL_AGENTS_GOAL")
        .unwrap_or_else(|_| "open Google and click on sign in button".into());
    // Self-sufficiency: make sure the built-in runtime artifacts exist before
    // a keres_local agent runs (same acquisition path as the UI Install
    // button; no-op when already installed).
    for agent in targets
        .iter()
        .filter(|agent| agent.provider_id == crate::agent::model::ProviderKind::KeresLocal)
    {
        let needs_binary = !sidecar.status().binary_installed;
        let needs_model = !sidecar.has_model(&agent.model);
        if needs_binary || needs_model {
            println!(
                "[smoke] acquiring built-in runtime (binary={needs_binary}, model={needs_model})..."
            );
            let manifest = crate::sidecar::manifest::fetch_manifest(
                None,
                crate::sidecar::manifest::DEFAULT_SIDECAR_MANIFEST_URL,
            )
            .expect("mirror manifest reachable");
            crate::sidecar::manifest::install_sidecar(sidecar.root(), &manifest)
                .expect("sidecar install");
            crate::sidecar::manifest::install_model(sidecar.root(), &manifest, &agent.model)
                .expect("model install");
        }
    }
    for agent in &targets {
        println!("[smoke] running '{}' ...", agent.name);
        let started = Instant::now();
        let descriptor = match runtime.run(&agent.id, &goal) {
            Ok(descriptor) => descriptor,
            Err(error) => {
                // Preflight refusals (model not installed, key missing) are
                // honest outcomes worth reporting, not harness failures —
                // but they DO mean the stack is not excellent yet.
                panic!("'{}' refused to start: {error}", agent.name);
            }
        };

        // Generous wall clock: CPU inference on 0.5B can be slow per turn.
        let deadline = Instant::now() + Duration::from_secs(15 * 60);
        let record = loop {
            let records = store.list_executions(&agent.id);
            if let Ok(records) = &records {
                if let Some(record) = records
                    .iter()
                    .find(|record| record.execution_id == descriptor.execution_id)
                {
                    break record.clone();
                }
            }
            assert!(
                Instant::now() < deadline,
                "'{}' did not finish within 15 min",
                agent.name
            );
            std::thread::sleep(Duration::from_millis(500));
        };
        let elapsed = started.elapsed();

        println!(
            "[smoke] '{}' -> {:?} in {:.1}s, {} steps",
            agent.name,
            record.status,
            elapsed.as_secs_f32(),
            record.steps.len()
        );
        for step in &record.steps {
            println!(
                "[smoke]   {:<10} {:<9} {}{}",
                step.tool,
                format!("{:?}", step.status).to_lowercase(),
                step.duration_ms,
                step.error_code
                    .as_deref()
                    .map(|code| format!("  ({code})"))
                    .unwrap_or_default()
            );
        }
        if let Some(summary) = &record.result_summary {
            println!("[smoke]   summary: {summary}");
        }

        // Honest excellence contract:
        assert!(
            record
                .steps
                .iter()
                .any(|step| matches!(step.tool.as_str(), "navigate" | "snapshot")
                    && step.status == crate::agent::model::StepStatus::Completed),
            "'{}': observation pipeline never completed a step: {:?}",
            agent.name,
            record.steps
        );
        let hard_cap = agent.limits.max_steps + 2;
        assert!(
            (record.steps.len() as u32) <= hard_cap,
            "'{}': exceeded its own step budget",
            agent.name
        );
        match record.status {
            crate::agent::model::ExecutionStatus::Completed => {
                // Excellent: finished with an explicit answer.
            }
            crate::agent::model::ExecutionStatus::PartialSuccess => {
                println!(
                    "[smoke]   NOTE: partial success — inspect steps above; stall-breaker \
                     or denied actions may be involved"
                );
            }
            other => {
                println!("[smoke]   NOTE: terminal status {other:?} — acceptable but review");
            }
        }
    }

    // No browser may survive any run.
    sidecar.stop();
    runtime_manager.shutdown_all();
    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|entry| entry.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive the smoke runs"
    );
}

/// Nairaland login smoke — deterministic, no LLM.
/// Gated by `KERES_TEST_NAIRALAND=1` and creds in `NAIRALAND_TEST_USER` / `NAIRALAND_TEST_PASS`.
/// Uses the real profile `profile_1787686329291_0` (Chromium, where Cloudflare was manually cleared)
/// so the clearance cookie is reused. Flow: launch profile → session → navigate → handle
/// Cloudflare poll → snapshot → find username/password inputs → fill → click login → verify → scroll to bottom.
#[test]
fn nairaland_login_smoke() {
    use crate::network::credential_store::KeyringCredentialStore;

    if std::env::var_os("KERES_TEST_NAIRALAND").is_none() {
        eprintln!("skipping: set KERES_TEST_NAIRALAND=1 with NAIRALAND_TEST_USER/PASS to run nairaland login smoke");
        return;
    }
    let username = std::env::var("NAIRALAND_TEST_USER").expect("NAIRALAND_TEST_USER must be set");
    let password = std::env::var("NAIRALAND_TEST_PASS").expect("NAIRALAND_TEST_PASS must be set");
    assert!(
        !username.is_empty() && !password.is_empty(),
        "creds must be non-empty"
    );
    // Do not log the password — only lengths
    println!(
        "[nairaland] creds user_len={} pass_len={}",
        username.len(),
        password.len()
    );

    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");
    let profile_id = "profile_1787686329291_0";

    // --- build real stack (same as real_agents_smoke, but we drive automation deterministically) ---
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
    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );
    let repository = ProfileRepository::new(base.join("profiles"));
    repository.ensure_root().expect("profiles root");
    let env_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(base.join("profiles")),
        Box::new(move |pid| env_runtime.profile_has_active_runtime(pid)),
    ));
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        environments,
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));

    // Ensure no stale runtime for this profile
    if let Some(rt) = runtime_manager.find_active_runtime_for_profile(profile_id) {
        let _ = runtime_manager.stop_runtime(&rt.runtime_id);
        std::thread::sleep(Duration::from_secs(1));
    }

    println!(
        "[nairaland] launching profile {profile_id} (Chromium, Cloudflare-cleared data dir)..."
    );
    let _desc = profiles
        .launch(profile_id)
        .expect("profile launch — check chromium installed and not locked");
    let rt = runtime_manager
        .find_active_runtime_for_profile(profile_id)
        .expect("runtime after launch");
    println!("[nairaland] runtime {} started", rt.runtime_id);

    // Session with fully_automate perms (same as gemma4 agent)
    let perms = crate::agent::permissions::session_permissions(McpAccessPreset::FullyAutomate);
    let sess = sessions
        .create_session_with_permissions(
            &rt.runtime_id,
            SessionOwner::Agent {
                id: "nairaland_smoke".into(),
            },
            perms,
        )
        .expect("session");
    let page_id = sessions.list_pages(&sess.session_id).expect("pages")[0]
        .page_id
        .clone();
    println!("[nairaland] session {} page {page_id}", sess.session_id);

    // Helper: execute with error context
    let exec = |op: crate::automation::model::AutomationOperation| {
        automation.execute(crate::automation::model::AutomationRequest {
            session_id: sess.session_id.clone(),
            action_id: None,
            operation: op,
        })
    };

    // 1. Navigate to login
    let login_url = "https://www.nairaland.com/login";
    println!("[nairaland] navigating to {login_url}...");
    let nav = exec(
        tools::build_operation(
            "navigate",
            &page_id,
            &serde_json::json!({ "url": login_url }),
        )
        .unwrap(),
    );
    match &nav {
        Ok(r) => println!("[nairaland] navigate -> {:?} err={:?}", r.status, r.error),
        Err(e) => println!("[nairaland] navigate error {e}"),
    }
    std::thread::sleep(Duration::from_secs(3));

    // Cloudflare poll — if title/body contains challenge text, wait up to 30s (user said manually fixed, so this should pass quickly)
    for i in 0..15 {
        let snap =
            exec(tools::build_operation("snapshot", &page_id, &serde_json::json!({})).unwrap());
        if let Ok(r) = &snap {
            if let Some(data) = &r.data {
                let raw = data.get("snapshot").cloned().unwrap_or(data.clone());
                if let Ok(ps) =
                    serde_json::from_value::<crate::automation::model::PageSnapshot>(raw.clone())
                {
                    let title_lower = ps.title.to_lowercase();
                    let body_has_cf = format!("{:?}", ps.elements)
                        .to_lowercase()
                        .contains("just a moment")
                        || title_lower.contains("just a moment");
                    if body_has_cf {
                        println!(
                            "[nairaland] Cloudflare challenge detected (attempt {i}), waiting..."
                        );
                        std::thread::sleep(Duration::from_secs(2));
                        continue;
                    } else {
                        println!(
                            "[nairaland] page title: {} elements={}",
                            ps.title,
                            ps.elements.len()
                        );
                        break;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }

    // Snapshot after nav
    let snap_res =
        exec(tools::build_operation("snapshot", &page_id, &serde_json::json!({})).unwrap())
            .expect("snapshot");
    let raw = snap_res.data.clone().unwrap_or(serde_json::Value::Null);
    let val = raw.get("snapshot").cloned().unwrap_or(raw);
    let ps = serde_json::from_value::<crate::automation::model::PageSnapshot>(val)
        .expect("parse snapshot");
    println!(
        "[nairaland] snapshot url={} title={} elements={}",
        ps.url,
        ps.title,
        ps.elements.len()
    );
    // Check if already logged in
    let already_logged_in = {
        let s = serde_json::to_string(&ps)
            .unwrap_or_default()
            .to_lowercase();
        s.contains(&username.to_lowercase()) && (s.contains("logout") || s.contains("welcome"))
    };
    if already_logged_in {
        println!(
            "[nairaland] already appears logged in as {}, skipping login fill",
            &username[..2.min(username.len())]
        );
    } else {
        // Find username and password inputs via snapshot attributes
        fn find_input(ps: &crate::automation::model::PageSnapshot, needle: &str) -> Option<String> {
            let mut out: Option<String> = None;
            fn walk(
                els: &[crate::automation::model::SnapshotElement],
                needle: &str,
                out: &mut Option<String>,
            ) {
                for el in els {
                    if el.tag == "input" {
                        let name = el
                            .attributes
                            .get("name")
                            .map(|s| s.to_lowercase())
                            .unwrap_or_default();
                        let typ = el
                            .attributes
                            .get("type")
                            .map(|s| s.to_lowercase())
                            .unwrap_or_default();
                        let placeholder = el
                            .attributes
                            .get("placeholder")
                            .map(|s| s.to_lowercase())
                            .unwrap_or_default();
                        let hay = format!(
                            "{name} {typ} {placeholder} {}",
                            el.role.clone().unwrap_or_default().to_lowercase()
                        );
                        let is_match = if needle == "password" {
                            typ == "password"
                        } else {
                            name.contains("name")
                                || name.contains("user")
                                || placeholder.contains("user")
                                || hay.contains("username")
                        };
                        if is_match && out.is_none() {
                            *out = Some(el.ref_id.clone());
                        }
                    }
                    walk(&el.children, needle, out);
                }
            }
            walk(&ps.elements, needle, &mut out);
            // fallback: first textbox for username
            if out.is_none() && needle == "username" {
                fn walk2(
                    els: &[crate::automation::model::SnapshotElement],
                    out: &mut Option<String>,
                ) {
                    for el in els {
                        if el.tag == "input"
                            && el.role.as_deref() == Some("textbox")
                            && out.is_none()
                        {
                            *out = Some(el.ref_id.clone());
                        }
                        walk2(&el.children, out);
                    }
                }
                walk2(&ps.elements, &mut out);
            }
            out
        }
        let user_ref = find_input(&ps, "username");
        let pass_ref = find_input(&ps, "password");
        println!(
            "[nairaland] found user_ref={:?} pass_ref={:?}",
            user_ref, pass_ref
        );
        if let (Some(u_ref), Some(p_ref)) = (user_ref, pass_ref) {
            // Fill username and password (values come from env, not logged)
            let r1 = exec(
                tools::build_operation(
                    "fill",
                    &page_id,
                    &serde_json::json!({ "target": { "ref": u_ref }, "value": username }),
                )
                .unwrap(),
            );
            println!(
                "[nairaland] fill user -> {:?}",
                r1.as_ref().map(|r| &r.status)
            );
            let r2 = exec(
                tools::build_operation(
                    "fill",
                    &page_id,
                    &serde_json::json!({ "target": { "ref": p_ref }, "value": password }),
                )
                .unwrap(),
            );
            println!(
                "[nairaland] fill pass -> {:?}",
                r2.as_ref().map(|r| &r.status)
            );
            // Find submit button: look for button/input with type submit or text login
            let submit_ref = {
                let mut out: Option<String> = None;
                fn walk(
                    els: &[crate::automation::model::SnapshotElement],
                    out: &mut Option<String>,
                ) {
                    for el in els {
                        let txt = format!(
                            "{} {} {}",
                            el.text.clone().unwrap_or_default(),
                            el.name.clone().unwrap_or_default(),
                            el.attributes.get("type").cloned().unwrap_or_default()
                        )
                        .to_lowercase();
                        let is_submit = (el.tag == "button" || el.tag == "input")
                            && (txt.contains("login")
                                || txt.contains("sign")
                                || el
                                    .attributes
                                    .get("type")
                                    .map(|t| t.to_lowercase() == "submit")
                                    .unwrap_or(false));
                        if is_submit && out.is_none() {
                            *out = Some(el.ref_id.clone());
                        }
                        walk(&el.children, out);
                    }
                }
                walk(&ps.elements, &mut out);
                out
            };
            println!("[nairaland] submit_ref={:?}", submit_ref);
            if let Some(s_ref) = submit_ref {
                let r3 = exec(
                    tools::build_operation(
                        "click",
                        &page_id,
                        &serde_json::json!({ "target": { "ref": s_ref } }),
                    )
                    .unwrap(),
                );
                println!(
                    "[nairaland] click submit -> {:?}",
                    r3.as_ref().map(|r| &r.status)
                );
            } else {
                // fallback: press Enter on password field
                let r3 = exec(
                    tools::build_operation(
                        "press",
                        &page_id,
                        &serde_json::json!({ "target": { "ref": p_ref }, "key": "Enter" }),
                    )
                    .unwrap(),
                );
                println!(
                    "[nairaland] press Enter -> {:?}",
                    r3.as_ref().map(|r| &r.status)
                );
            }
            std::thread::sleep(Duration::from_secs(3));
        } else {
            println!("[nairaland] WARNING: could not find username/password inputs — dumping first 10 elements");
            fn dump(
                els: &[crate::automation::model::SnapshotElement],
                d: usize,
                out: &mut Vec<String>,
            ) {
                for el in els.iter().take(10) {
                    out.push(format!(
                        "{}[{}] tag={} role={:?} name={:?} text={:?} attrs={:?}",
                        "  ".repeat(d),
                        el.ref_id,
                        el.tag,
                        el.role,
                        el.name,
                        el.text,
                        el.attributes
                    ));
                    dump(&el.children, d + 1, out);
                }
            }
            let mut lines = Vec::new();
            dump(&ps.elements, 0, &mut lines);
            for l in lines.iter().take(20) {
                println!("[nairaland]   {l}");
            }
            panic!("login inputs not found — check Nairaland markup or Cloudflare still active");
        }
        // Verify login
        let snap2 =
            exec(tools::build_operation("snapshot", &page_id, &serde_json::json!({})).unwrap())
                .expect("post-login snapshot");
        let raw2 = snap2.data.clone().unwrap_or(serde_json::Value::Null);
        let val2 = raw2.get("snapshot").cloned().unwrap_or(raw2);
        let ps2 = serde_json::from_value::<crate::automation::model::PageSnapshot>(val2)
            .expect("parse ps2");
        println!("[nairaland] post-login url={} title={}", ps2.url, ps2.title);
        let s2 = serde_json::to_string(&ps2)
            .unwrap_or_default()
            .to_lowercase();
        if s2.contains("incorrect") || s2.contains("invalid") || s2.contains("failed") {
            println!("[nairaland] login appears failed — page contains error text");
        }
    }

    // 2. Scroll to bottom
    println!("[nairaland] scrolling to bottom...");
    for i in 0..6 {
        let ev = exec(tools::build_operation("evaluate", &page_id, &serde_json::json!({ "script": "window.scrollTo(0, document.body.scrollHeight); document.body.scrollHeight" })).unwrap());
        match &ev {
            Ok(r) => println!(
                "[nairaland] scroll {i} -> status {:?} data {:?}",
                r.status, r.data
            ),
            Err(e) => println!("[nairaland] scroll {i} err {e}"),
        }
        std::thread::sleep(Duration::from_millis(800));
    }
    // Final snapshot to prove we are at bottom — count elements and url
    let final_snap =
        exec(tools::build_operation("snapshot", &page_id, &serde_json::json!({})).unwrap())
            .expect("final snapshot");
    let rawf = final_snap.data.clone().unwrap_or(serde_json::Value::Null);
    let valf = rawf.get("snapshot").cloned().unwrap_or(rawf);
    let psf = serde_json::from_value::<crate::automation::model::PageSnapshot>(valf)
        .expect("parse final");
    println!(
        "[nairaland] final url={} title={} elements={} truncated={}",
        psf.url,
        psf.title,
        psf.elements.len(),
        psf.truncated
    );
    let eval_bottom = exec(tools::build_operation("evaluate", &page_id, &serde_json::json!({ "script": "({ scrollY: window.scrollY, innerH: window.innerHeight, scrollH: document.body.scrollHeight })" })).unwrap());
    println!(
        "[nairaland] bottom metrics -> {:?}",
        eval_bottom.as_ref().map(|r| &r.data)
    );

    // Cleanup
    let _ = sessions.close_session(&sess.session_id);
    let _ = profiles.stop(profile_id);
    runtime_manager.shutdown_all();
    println!("[nairaland] smoke done — no browser should remain");
    assert!(
        runtime_manager
            .list_runtimes()
            .iter()
            .all(|e| e.state != crate::runtime::state::RuntimeState::Running),
        "no browser may survive"
    );
}

/// Repro: replay a real compiled recording over the installed stack and
/// surface the exact backend error (gated like the real-agent smoke).
#[test]
fn recording_replay_over_installed_stack_repro() {
    use crate::network::credential_store::KeyringCredentialStore;
    use crate::sidecar::SidecarManager;

    if std::env::var_os("KERES_TEST_REAL_AGENTS").is_none() {
        eprintln!("skipping: set KERES_TEST_REAL_AGENTS=1 to reproduce the replay path");
        return;
    }
    let Some(appdata) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else {
        panic!("APPDATA must exist");
    };
    let base = appdata.join("com.keres.browser");

    let store = Arc::new(crate::agent::store::AgentStore::new(base.join("agents")));
    let recordings = crate::agent::recording::RecordingStore::new(base.join("recordings"));
    let all = recordings.list().expect("list recordings");
    eprintln!("[repro] {} recording(s) present", all.len());
    let Some(recording) = all.first() else {
        eprintln!("[repro] no recordings to replay");
        return;
    };
    eprintln!(
        "[repro] replaying {} status={:?} agent={} steps={}",
        recording.recording_id,
        recording.status,
        recording.agent_id,
        recording.steps.len()
    );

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
    let sessions = SessionManager::new(
        Arc::clone(&runtime_manager),
        Arc::new(crate::session::events::SessionEventBus::new()),
    );
    let automation = AutomationManager::new(
        Arc::clone(&sessions),
        Arc::new(crate::automation::events::AutomationEventBus::new()),
    );
    let repository = ProfileRepository::new(base.join("profiles"));
    repository.ensure_root().expect("profiles root");
    let environment_runtime = Arc::clone(&runtime_manager);
    use crate::fingerprint::manager::EnvironmentManager;
    use crate::fingerprint::repository::EnvironmentRepository;
    use crate::network::events::NetworkEventBus as NetworkEvents;
    use crate::network::manager::NetworkManager;
    let profiles = Arc::new(ProfileManager::new(
        repository,
        Arc::new(ProfileEventBus::new()),
        Arc::clone(&runtime_manager),
        Arc::new(ChromiumSelector),
        Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(base.join("profiles")),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        )),
        Arc::new(NetworkManager::new(
            Arc::new(KeyringCredentialStore),
            Arc::new(NetworkEvents::new()),
        )),
    ));
    let providers_manager = crate::agent::manager::AiProviderManager::new(
        crate::agent::manager::production_adapters(),
        Arc::new(KeyringCredentialStore),
        crate::agent::store::AgentStore::new(base.join("agents")),
    );
    let sidecar = Arc::new(SidecarManager::new(runtimes_dir.join("keres-local")));
    providers_manager.attach_sidecar(Arc::clone(&sidecar));

    let runtime = crate::agent::runtime::AgentRuntime::new(
        Arc::clone(&store),
        Arc::new(providers_manager),
        Arc::clone(&profiles),
        Arc::clone(&runtime_manager),
        Arc::clone(&sessions),
        Arc::clone(&automation),
        Arc::new(crate::agent::memory::MemoryStore::new(base.join("agents"))),
        Arc::new(crate::agent::events::AgentEventBus::new()),
    );

    match runtime.playback(&recording.recording_id, None) {
        Ok(descriptor) => {
            eprintln!(
                "[repro] playback accepted: exec={}",
                descriptor.execution_id
            );
            // A full-task replay re-sleeps recorded waits (20-30 s each) and
            // climbs the ~45 s element retry ladder on drifted targets: give
            // it room well beyond the 120 s that sufficed for short repros.
            let deadline = Instant::now() + Duration::from_secs(12 * 60);
            loop {
                let records = store
                    .list_executions(&recording.agent_id)
                    .unwrap_or_default();
                if records
                    .iter()
                    .any(|r| r.execution_id == descriptor.execution_id)
                {
                    let record = records
                        .iter()
                        .find(|r| r.execution_id == descriptor.execution_id)
                        .unwrap();
                    eprintln!(
                        "[repro] replay result: status={:?} steps={} failure={:?}",
                        record.status,
                        record.steps.len(),
                        record.failure.as_ref().map(|f| (&f.code, &f.message))
                    );
                    for s in &record.steps {
                        eprintln!(
                            "[repro]   step {} {} {:?} {:?}",
                            s.seq, s.tool, s.status, s.error_code
                        );
                    }
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "replay did not finish within 12 min"
                );
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        Err(error) => eprintln!(
            "[repro] playback REFUSED: code={} message={}",
            error.code, error.message
        ),
    }
    runtime_manager.shutdown_all();
}
