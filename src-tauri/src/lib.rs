#![allow(clippy::too_many_arguments)]

mod agent;
mod auth;
mod automation;
mod backup;
pub mod cli;
pub mod cloud;
mod commands;
mod config;
mod display;
mod documents;
mod engines;
mod enterprise;
mod errors;
mod fingerprint;
mod gateway;
mod gateway_app;
mod human;
mod images;
mod integrations;
mod lab;
mod logging;
mod mcp;
mod mcp_app;
mod media;
mod network;
mod notifications;
#[cfg(test)]
mod perf;
mod platform;
mod playwright_protocol;
mod profile;
mod runtime;
#[cfg(test)]
mod security_baseline;
mod session;
mod session_vault;
mod sidecar;
mod state;
mod storage;
mod tasks;
mod updates;
mod watch;
mod workflows;

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use tauri::Manager;

use automation::events::{AutomationEvent, AutomationEventBus};
use automation::manager::AutomationManager;
use config::manager::ConfigManager;
use engines::core::selection::RegistrySelector;
use engines::EngineRegistry;
use fingerprint::manager::EnvironmentManager;
use fingerprint::repository::EnvironmentRepository;
use gateway::auth::TokenService as GatewayTokenService;
use gateway::core::GatewayCore;
use gateway_app::GatewayState;
use mcp::auth::TokenService;
use mcp::backend::WorkspaceToolBackend;
use mcp::server::ServerCore;
use mcp_app::McpState;
use network::credential_store::{CredentialStore, KeyringCredentialStore};
use network::events::{NetworkEvent, NetworkEventBus};
use network::manager::NetworkManager;
use profile::{ProfileEvent, ProfileEventBus, ProfileManager, ProfileRepository};
use runtime::health::HealthMonitor;
use runtime::manager::RuntimeManager;
use runtime::model::ResourceLimits;
use runtime::provider::ProviderRegistry;
use runtime::registry::RuntimeRegistry;
use runtime::{EventBus, RuntimeEvent};
use session::events::{SessionEvent, SessionEventBus};
use session::manager::SessionManager;
use sidecar::SidecarManager;
use state::{AppState, WorkspaceRegistry};
use storage::StoragePaths;

/// Shared Core builders (Stage 28): every builder accepts an optional Tauri
/// app handle. The Desktop passes `Some` so runtime events fan out to the
/// frontend; the headless CLI passes `None` and the same managers run without
/// any UI subscription. One wiring, two interfaces — never a second runtime.
pub(crate) fn build_runtime(
    app: Option<&tauri::AppHandle>,
    engines: &EngineRegistry,
) -> Arc<RuntimeManager> {
    let registry = Arc::new(RuntimeRegistry::new());
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    log::debug!("runtime providers registered: {:?}", providers.list());

    let events = Arc::new(EventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &RuntimeEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(runtime::RUNTIME_EVENT_CHANNEL, event);
        }));
    }

    let limits = ResourceLimits::default();
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&events),
        Duration::from_millis(limits.health_check_interval_ms),
    ));

    let manager = RuntimeManager::new(registry, providers, events, health, limits);
    manager.start_health_monitor();
    manager
}

pub(crate) fn build_profiles(
    app: Option<&tauri::AppHandle>,
    profiles_dir: std::path::PathBuf,
    runtime: &Arc<RuntimeManager>,
    engines: &Arc<EngineRegistry>,
    environments: Arc<EnvironmentManager>,
    network: Arc<NetworkManager>,
) -> Arc<ProfileManager> {
    let events = Arc::new(ProfileEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &ProfileEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(profile::PROFILE_EVENT_CHANNEL, event);
        }));
    }
    let selector = Arc::new(RegistrySelector::new(Arc::clone(engines)));
    Arc::new(ProfileManager::new(
        ProfileRepository::new(profiles_dir),
        events,
        Arc::clone(runtime),
        selector,
        environments,
        network,
    ))
}

pub(crate) fn build_network(
    app: Option<&tauri::AppHandle>,
    credentials: Arc<dyn CredentialStore>,
) -> Arc<NetworkManager> {
    let events = Arc::new(NetworkEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &NetworkEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(network::NETWORK_EVENT_CHANNEL, event);
        }));
    }
    Arc::new(NetworkManager::new(credentials, events))
}

pub(crate) fn build_sessions(
    app: Option<&tauri::AppHandle>,
    runtime: &Arc<RuntimeManager>,
) -> Arc<SessionManager> {
    let events = Arc::new(SessionEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(std::sync::Arc::new(move |event: &SessionEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(session::SESSION_EVENT_CHANNEL, event);
        }));
    }
    let manager = SessionManager::new(Arc::clone(runtime), events);
    manager.arm_runtime_monitor();
    manager
}

pub(crate) fn build_automation(
    app: Option<&tauri::AppHandle>,
    sessions: &Arc<SessionManager>,
) -> Arc<AutomationManager> {
    let events = Arc::new(AutomationEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &AutomationEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(automation::AUTOMATION_EVENT_CHANNEL, event);
        }));
    }
    AutomationManager::new(Arc::clone(sessions), events)
}

pub(crate) fn build_updates(
    staging_dir: std::path::PathBuf,
    current_version: String,
) -> Arc<updates::UpdateManager> {
    Arc::new(updates::UpdateManager::production(
        staging_dir,
        current_version,
    ))
}

/// Wires the Stage 19 agent service: definition store, AI provider registry
/// (keyring-backed), and the execution runtime. Events emit on
/// `agent://event` through the same bus→Tauri pattern as every other layer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_agents(
    app: Option<&tauri::AppHandle>,
    storage: &StoragePaths,
    runtime: &Arc<RuntimeManager>,
    profiles: &Arc<ProfileManager>,
    sessions: &Arc<SessionManager>,
    automation: &Arc<AutomationManager>,
    enterprise: &std::sync::Arc<enterprise::EnterpriseManager>,
    sidecar: &std::sync::Arc<sidecar::SidecarManager>,
    credentials: std::sync::Arc<dyn CredentialStore>,
    auth: &Arc<auth::AuthManager>,
) -> Result<Arc<agent::AgentService>, KeresErrorBox> {
    use agent::manager::{production_adapters, AiProviderManager};
    use agent::runtime::AgentRuntime;
    use agent::store::AgentStore;

    let events = Arc::new(agent::events::AgentEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &agent::AgentEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(agent::AGENT_EVENT_CHANNEL, event);
        }));
    }

    let store = Arc::new(AgentStore::new(storage.agents_dir.clone()));
    let mut adapters = production_adapters();
    adapters.insert(
        agent::model::ProviderKind::Managed,
        Arc::new(agent::provider::managed::ManagedAiAdapter::new(
            Arc::clone(auth),
            storage.workspace_id.clone(),
        )),
    );
    let providers = Arc::new(AiProviderManager::new(
        adapters,
        credentials,
        AgentStore::new(storage.agents_dir.clone()),
    ));
    providers.attach_sidecar(Arc::clone(sidecar));
    let recordings = Arc::new(agent::recording::RecordingStore::new(
        storage.recordings_dir.clone(),
    ));
    let compiled = Arc::new(agent::compiler::CompiledStore::new(
        storage.recordings_dir.clone(),
    ));
    let agent_runtime = AgentRuntime::with_audit(
        Arc::clone(&store),
        Arc::clone(&providers),
        Arc::clone(profiles),
        Arc::clone(runtime),
        Arc::clone(sessions),
        Arc::clone(automation),
        Arc::new(agent::memory::MemoryStore::new(storage.agents_dir.clone())),
        Arc::clone(&events),
        Arc::new(EnterprisePermissionAudit {
            enterprise: Arc::clone(enterprise),
        }),
        recordings,
        compiled,
    );
    // Stage 21 housekeeping: deterministic expiry pass at startup.
    agent_runtime.sweep_memory_at_startup();
    let service = Arc::new(agent::AgentService::new(store, providers, agent_runtime));
    agent::approval_relay::spawn(
        events,
        Arc::downgrade(&service),
        Arc::clone(auth),
        storage.workspace_id.clone(),
    );
    Ok(service)
}

/// Stage 22 audit sink: funnels permission/approval events into the existing
/// enterprise append-only audit store (ADR-022 D5). Metadata only — never
/// action previews or payloads.
struct EnterprisePermissionAudit {
    enterprise: std::sync::Arc<enterprise::EnterpriseManager>,
}

impl agent::approvals::PermissionAudit for EnterprisePermissionAudit {
    fn record(&self, event: agent::approvals::PermissionAuditEvent) {
        use crate::enterprise::AuditResult;
        let result = match event.outcome.as_str() {
            "allow" | "approved" | "granted" | "resumed" => AuditResult::Allowed,
            "deny" | "denied" | "expired" | "cancelled" | "stopped" | "paused" => {
                AuditResult::Denied
            }
            _ => AuditResult::Failed,
        };
        let mut detail = format!("execution={}", event.execution_id);
        if let Some(tool) = &event.tool {
            detail.push_str(&format!(";tool={tool}"));
        }
        if let Some(approval_id) = &event.approval_id {
            detail.push_str(&format!(";approval={approval_id}"));
        }
        self.enterprise.record_event(
            event.action,
            Some(crate::enterprise::model::ResourceKind::Agent),
            if event.agent_id.is_empty() {
                None
            } else {
                Some(event.agent_id.as_str())
            },
            result,
            Some(detail),
        );
    }
}

/// Wires the Stage 23 task system: durable store over `<data>/tasks`, the
/// AgentService-backed dispatch seam, and the single dispatcher tick thread.
/// Startup recovery reclassifies interrupted attempts deterministically.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_tasks(
    app: Option<&tauri::AppHandle>,
    tasks_dir: std::path::PathBuf,
    agents: &Arc<agent::AgentService>,
    profiles: &Arc<ProfileManager>,
    recordings: Arc<agent::recording::RecordingStore>,
    composio: &Arc<integrations::composio::ComposioManager>,
    sessions: &Arc<session::manager::SessionManager>,
    automation: &Arc<automation::manager::AutomationManager>,
    human_recordings: &Arc<human::recording::HumanRecordingStore>,
    storage: &StoragePaths,
    auth: &Arc<auth::AuthManager>,
    promote_stash: &Arc<
        std::sync::Mutex<std::collections::HashMap<String, Vec<human::promote::PromotedCandidate>>>,
    >,
) -> Result<Arc<tasks::TaskManager>, KeresErrorBox> {
    use tasks::runner::RecordingRunner;

    let events = Arc::new(tasks::events::TaskEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        events.subscribe(Box::new(move |event: &tasks::TaskEvent| {
            use tauri::Emitter;
            let _ = emitter.emit(tasks::TASK_EVENT_CHANNEL, event);
        }));
    }

    let manager = tasks::TaskManager::new(
        tasks_dir,
        Arc::new(RecordingRunner::new(
            Arc::clone(agents),
            Arc::clone(profiles),
            recordings,
            Arc::clone(human_recordings),
            Arc::clone(sessions),
            Arc::clone(automation),
            storage.clone(),
            Arc::clone(composio),
            Some(
                Arc::new(tasks::alert::ControlAlertSink::new(Arc::clone(auth)))
                    as Arc<dyn tasks::alert::KeresAlertSink>,
            ),
            Arc::new(crate::workflows::WorkflowStore::new(
                storage.workflows_dir.clone(),
            )),
            Arc::clone(promote_stash),
            Arc::clone(&events),
        )),
        events,
    );
    // Stage 25 delivery: finished attempts hand results to Composio on a
    // detached worker. Decoupled — delivery can never rewrite task status.
    manager.attach_delivery_executor(
        Arc::clone(composio) as Arc<dyn tasks::delivery::DeliveryExecutor>
    );
    let recovered = manager.recover()?;
    if recovered > 0 {
        log::info!("task recovery touched {recovered} task(s)");
    }
    manager.start_dispatcher();
    Ok(manager)
}

type KeresErrorBox = crate::errors::KeresError;

fn run_startup_update_check(state: &AppState) {
    // Fire-and-forget startup check (Stage 17): log-only on result so a feed
    // failure never nags the user at boot. Uses the built-in default feed
    // unless a custom one is configured; respects the user's off switch.
    let workspace = state.workspace();
    let update = workspace.config.read().unwrap().update.clone();
    if !update.enabled || !update.check_on_startup {
        return;
    }
    let manager = Arc::clone(&state.updates);
    let feed_url = updates::model::effective_feed_url(&update.feed_url);
    tauri::async_runtime::spawn_blocking(move || match manager.check(&feed_url) {
        Ok(outcome) => log::info!("startup update check: {outcome:?}"),
        Err(error) => log::info!("startup update check unavailable: {error}"),
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The stdio MCP proxy runs before Tauri initializes: it must own
    // stdin/stdout exclusively, and the logging plugin must never write to a
    // channel that speaks JSON-RPC.
    if mcp::stdio_proxy::requested() {
        let code = mcp::stdio_proxy::run();
        std::process::exit(code);
    }

    let default_config = config::AppConfig::default();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // External URLs (Composio OAuth sign-in pages) open in the system
        // browser through this plugin; without it Tauri blocks new windows
        // and sign-in links silently do nothing (Stage 25 fix).
        .plugin(tauri_plugin_opener::init())
        .plugin(
            logging::build_logger(
                default_config.logging.max_file_size_bytes,
                default_config.logging.max_files,
            )
            .build(),
        )
        .setup(|app| {
            let storage = StoragePaths::resolve(app.path())?;
            storage.ensure_dirs()?;

            // Removed features must not leave secrets behind in the OS
            // keyring. Best-effort and idempotent, so it never blocks startup.
            network::credential_store::purge_legacy_credentials(&KeyringCredentialStore);

            // Reclaim browser processes orphaned by a previous hard crash
            // before anything can spawn new ones (Stage 15). Only processes
            // proven Keres-owned are touched.
            let sweep_report = runtime::orphan::sweep_managed_dirs(
                &storage.runtime_dir,
                &runtime::orphan::SystemInspector,
            );
            if sweep_report.scanned > 0 {
                log::warn!(
                    "startup orphan sweep: scanned {}, reclaimed {:?}, stale {:?}, mismatched {:?}",
                    sweep_report.scanned,
                    sweep_report.terminated,
                    sweep_report.already_dead,
                    sweep_report.mismatched
                );
            }

            // Reclaim regenerable browser-data caches (allowlist-only; user
            // data never touched). Best-effort and logged, like the orphan
            // sweep above — a busy machine otherwise fills its disk with
            // Chromium/Gecko caches and metrics logs until builds fail.
            let cache_report = profile::housekeeping::sweep_profile_caches(&storage.profiles_dir);
            if !cache_report.is_empty() {
                log::info!(
                    "startup cache sweep: {} profiles, {} entries, reclaimed {}",
                    cache_report.profiles_scanned,
                    cache_report.entries_removed,
                    profile::housekeeping::format_bytes(cache_report.bytes_reclaimed),
                );
            }

            let startup_config = ConfigManager::new(storage.config_file.clone()).load()?;
            log::set_max_level(startup_config.logging.level.as_level_filter());

            let engines = Arc::new(EngineRegistry::new(storage.runtime_dir.clone()));
            let runtime = build_runtime(Some(app.handle()), &engines);
            let sessions = build_sessions(Some(app.handle()), &runtime);
            let automation = build_automation(Some(app.handle()), &sessions);
            let network = build_network(
                Some(app.handle()),
                Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
            );
            let sidecar = Arc::new(sidecar::SidecarManager::new(
                storage.runtime_dir.join("keres-local"),
            ));
            let composio = Arc::new(integrations::composio::ComposioManager::new(
                Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
                Arc::new(integrations::composio::HttpComposioClient::new(
                    integrations::composio::DEFAULT_BASE_URL,
                )),
            ));
            composio.set_mode(startup_config.integrations.mode);
            let auth = Arc::new(auth::AuthManager::production(
                storage.app_data_dir.clone(),
                Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
                &startup_config.account.backend_url,
                "desktop",
            ));
            {
                let heartbeat = Arc::clone(&auth);
                std::thread::spawn(move || heartbeat.install_heartbeat_loop());
            }
            let notifications = Arc::new(notifications::NotificationManager::new(
                &storage.app_data_dir,
            ));
            composio.set_auth_gate(Arc::clone(&auth));
            let updates = build_updates(
                storage.cache_dir.join("updates"),
                app.package_info().version.to_string(),
            );

            runtime.set_auth_gate(Arc::clone(&auth));
            sessions.set_auth_gate(Arc::clone(&auth));
            automation.set_auth_gate(Arc::clone(&auth));

            let core = build_workspace_core(
                Some(app.handle()),
                storage,
                &runtime,
                &engines,
                &sessions,
                &automation,
                &network,
                &sidecar,
                &composio,
                &auth,
            )?;

            let workspaces = Arc::new(WorkspaceRegistry::new(core));
            let active_core = workspaces.active();
            let backend = Arc::new(WorkspaceToolBackend {
                sessions: Arc::clone(&sessions),
                automation: Arc::clone(&automation),
                workspaces: Arc::clone(&workspaces),
                auth: Arc::clone(&auth),
                runtime: Arc::clone(&runtime),
            });
            let mcp_tokens = Arc::new(TokenService::new(
                Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>
            ));
            let mcp_core = Arc::new(ServerCore::new(
                Arc::clone(&backend) as Arc<dyn mcp::backend::ToolBackend>
            ));
            let mcp = Arc::new(McpState::new(
                mcp_core,
                mcp_tokens,
                active_core.storage.app_data_dir.clone(),
            ));
            mcp.apply_settings(&startup_config.mcp)?;
            let gateway_core = Arc::new(GatewayCore::new(
                Arc::clone(&backend) as Arc<dyn mcp::backend::ToolBackend>
            ));
            gateway_core.set_preset(startup_config.mcp.default_preset);
            let gateway = Arc::new(GatewayState::new(
                gateway_core,
                Arc::new(GatewayTokenService::new(
                    Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>
                )),
                active_core.storage.app_data_dir.clone(),
            ));
            gateway.apply_settings(
                &startup_config.gateway,
                automation.events(),
                sessions.events(),
            )?;

            app.manage(AppState {
                workspaces,
                network,
                runtime,
                sessions,
                automation,
                engines,
                mcp,
                gateway,
                updates,
                sidecar,
                composio,
                auth,
                notifications,
                started_at: Instant::now(),
            });

            // Opt-in startup update check (no-op unless a feed is configured).
            run_startup_update_check(app.state::<AppState>().inner());

            log::info!(
                "Keres {} starting on {} ({})",
                app.package_info().version,
                platform::os(),
                platform::arch()
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::alert::alert_test,
            commands::app::app_info,
            commands::app::app_health,
            commands::cloud::cloud_status,
            commands::cloud::cloud_enable,
            commands::cloud::cloud_sync_watch,
            commands::cloud::cloud_disable,
            commands::cloud::cloud_remove,
            commands::cloud::cloud_run_now,
            commands::cloud::cloud_remote_login,
            commands::cloud::cloud_remote_login_status,
            commands::cloud::cloud_locations,
            commands::cloud::cloud_get_settings,
            commands::cloud::cloud_update_settings,
            commands::cloud::trigger_status,
            commands::cloud::trigger_list,
            commands::cloud::trigger_create,
            commands::cloud::trigger_update,
            commands::cloud::trigger_delete,
            commands::cloud::trigger_sample,
            commands::cloud::trigger_events,
            commands::cloud::cloud_network_usage,
            commands::cloud::cloud_network_runs,
            commands::cloud::cloud_sync_profile,
            commands::cloud::cloud_pull_profile,
            commands::cloud::cloud_profile_launch_plan,
            commands::cloud::cloud_profile_sync_status,
            commands::cloud::cloud_profile_publish,
            commands::cloud::cloud_flush_pending_profiles,
            commands::cloud::cloud_sync_profile_catalog,
            commands::cloud::cloud_sync_task_catalog,
            commands::cloud::task_report_remote_alert,
            commands::cloud::cloud_sync_schedule,
            commands::cloud::cloud_create_remote_passkey,
            commands::cloud::cloud_list_remote_passkeys,
            commands::cloud::cloud_reveal_remote_passkey,
            commands::cloud::cloud_revoke_remote_passkey,
            commands::cloud::cloud_enroll_server,
            commands::cloud::cloud_close_remote_login,
            commands::cloud::cloud_retry_remote_login,
            commands::cloud::cloud_files_list,
            commands::cloud::cloud_files_upload,
            commands::cloud::cloud_files_download,
            commands::cloud::cloud_files_delete,
            commands::cloud::cloud_files_create_folder,
            commands::cloud::cloud_files_copy,
            commands::cloud::cloud_files_preview,
            commands::cloud::cloud_files_move,
            commands::cloud::cloud_clear_jobs,
            commands::cloud::cloud_cancel_job,
            commands::cloud::cloud_delete_job,
            commands::cloud::cloud_checkout,
            commands::cloud::cloud_schedule_action,
            commands::cloud::cloud_schedule_delete,
            commands::cloud::cloud_task_delete,
            commands::config::config_get,
            commands::config::config_update,
            commands::agent::agent_create,
            commands::agent::agent_update,
            commands::agent::agent_delete,
            commands::agent::agent_list,
            commands::agent::agent_get,
            commands::agent::agent_run,
            commands::agent::agent_interpret_prompt,
            commands::agent::agent_cancel,
            commands::agent::agent_running,
            commands::agent::agent_pause,
            commands::agent::agent_resume,
            commands::agent::agent_approvals_list,
            commands::agent::agent_approval_decide,
            commands::agent::agent_executions,
            commands::agent::agent_execution_get,
            commands::agent::agent_execution_trace,
            commands::agent::agent_execution_delete,
            commands::agent::agent_executions_clear,
            commands::agent::agent_memory_list,
            commands::agent::agent_memory_add,
            commands::agent::agent_memory_delete,
            commands::agent::agent_memory_clear,
            commands::auth::auth_status,
            commands::tenancy::tenancy_list,
            commands::tenancy::tenancy_update_workspace,
            commands::tenancy::tenancy_set_availability,
            commands::tenancy::tenancy_create_workspace,
            commands::tenancy::tenancy_update_workspace_info,
            commands::tenancy::tenancy_client_keys_list,
            commands::tenancy::tenancy_client_key_create,
            commands::tenancy::tenancy_client_key_revoke,
            commands::tenancy::tenancy_client_seats_list,
            commands::tenancy::tenancy_client_seat_revoke,
            commands::tenancy::tenancy_credits,
            commands::tenancy::billing_catalog,
            commands::tenancy::billing_summary,
            commands::tenancy::billing_checkout,
            commands::auth::auth_sign_in,
            commands::auth::auth_poll,
            commands::auth::auth_sign_out,
            commands::auth::auth_disconnect_all,
            commands::auth::auth_devices,
            commands::auth::auth_devices_refresh,
            commands::auth::auth_device_revoke,
            commands::auth::auth_device_approve,
            commands::auth::auth_telemetry,
            commands::auth::auth_beat_now,
            commands::auth::auth_entitlements,
            commands::auth::auth_require_feature,
            commands::auth::auth_backend,
            commands::auth::auth_set_backend,
            commands::auth::auth_checkout,
            commands::auth::auth_claim_purchase,
            commands::agent::ai_provider_status,
            commands::agent::ai_provider_configure,
            commands::agent::ai_provider_disconnect,
            commands::agent::ai_provider_test,
            commands::agent::ai_provider_set_base_url,
            commands::agent::ai_provider_set_model,
            commands::agent::ai_provider_set_default,
            commands::agent::sidecar_status,
            commands::agent::sidecar_install,
            commands::agent::sidecar_start,
            commands::agent::sidecar_stop,
            commands::task::task_create,
            commands::task::task_update,
            commands::task::task_get,
            commands::task::task_list,
            commands::task::task_delete,
            commands::task::task_validate,
            commands::task::task_activate,
            commands::task::task_run,
            commands::task::task_rearm,
            commands::task::task_cancel,
            commands::task::task_pause,
            commands::task::task_resume,
            commands::task::task_duplicate,
            commands::task::task_attempts,
            commands::task::task_attempt_get,
            commands::task::task_attempt_trace,
            commands::task::task_attempt_failure_artifact,
            commands::task::task_attempt_open_failure,
            commands::task::task_deliveries,
            commands::task::task_set_schedule,
            commands::task::task_clear_schedule,
            commands::task::task_pause_schedule,
            commands::task::task_resume_schedule,
            commands::task::task_disable_schedule,
            commands::task::task_enable_schedule,
            commands::task::task_schedule_preview,
            commands::watch::watch_configure,
            commands::watch::watch_arm,
            commands::watch::watch_disarm,
            commands::watch::watch_pause,
            commands::watch::watch_resume,
            commands::watch::watch_status,
            commands::watch::watch_list,
            commands::watch::watch_history,
            commands::watch::watch_test,
            commands::watch::watch_pick_area,
            commands::watch::watch_pick_field,
            commands::watch::watch_outline,
            commands::watch::watch_pick_target,
            commands::watch::watch_release_target,
            commands::watch::watch_open_preview,
            commands::watch::watch_release_preview,
            commands::watch::watch_check_now,
            commands::recording::recording_list,
            commands::recording::recording_get,
            commands::recording::recording_compiled,
            commands::recording::recording_delete,
            commands::recording::recording_replay,
            commands::human::human_recording_list,
            commands::human::human_recording_get,
            commands::human::human_recording_compiled,
            commands::human::human_recording_save,
            commands::human::human_recording_delete,
            commands::human::human_recording_capture_script,
            commands::human::human_recording_drain_script,
            commands::human::human_script_verify,
            commands::human::human_script_generate,
            commands::human::human_recording_pause_script,
            commands::human::human_recording_resume_script,
            commands::human::human_recording_clear_capture_script,
            commands::human::human_recording_extract_preview_script,
            commands::human::human_recording_highlight_script,
            commands::human::human_recording_replay,
            commands::human::human_recording_replay_draft,
            commands::human::human_recording_promote_preview,
            commands::human::human_recording_promote_apply,
            commands::human::human_recording_cancel_replay,
            commands::authoring::workflow_authoring_draft_list,
            commands::authoring::workflow_authoring_draft_get,
            commands::authoring::workflow_authoring_draft_update,
            commands::authoring::workflow_authoring_draft_update_steps,
            commands::authoring::workflow_authoring_capture_control,
            commands::workflow::workflow_list,
            commands::workflow::workflow_plan,
            commands::workflow::workflow_import,
            commands::workflow::workflow_get,
            commands::workflow::workflow_save,
            commands::workflow::workflow_promote_preview,
            commands::workflow::workflow_promote_apply,
            commands::workflow::workflow_delete,
            commands::workflow::workflow_revisions,
            commands::workflow::workflow_get_revision,
            commands::workflow::workflow_migrate,
            commands::workflow::workflow_ensure,
            commands::human::human_ai_clean,
            commands::human::human_ai_run,
            commands::human::human_file_preview,
            commands::human::human_file_mapped_preview,
            commands::files::human_files_list,
            commands::files::human_files_abspath,
            commands::files::human_files_mkdir,
            commands::files::human_files_rename,
            commands::files::human_files_delete,
            commands::files::human_files_copy,
            commands::files::human_files_move,
            commands::files::human_files_read_text,
            commands::files::human_files_read_bytes,
            commands::files::human_files_write_bytes,
            commands::files::human_files_import_plan,
            commands::files::human_files_import_apply,
            commands::files::human_files_export,
            commands::files::human_files_reveal,
            commands::files::human_files_pdf_text,
            commands::files::human_files_open_pdf,
            commands::files::human_files_sheet_preview,
            commands::files::human_files_docx_text,
            commands::human::human_save_extract_file,
            commands::human::human_stage_upload_file,
            commands::human::human_clipboard_read,
            commands::human::human_clipboard_write,
            commands::human::human_resolve_upload_path,
            commands::human::human_live_tabs,
            commands::engine::engine_status,
            commands::engine::engine_install,
            commands::engine::engine_install_pause,
            commands::engine::engine_discover,
            commands::engine::engine_chromium_candidates,
            commands::engine::engine_diagnostics,
            commands::engine::engine_update_check,
            commands::engine::engine_rollback,
            commands::paths::paths_list,
            commands::workspace::workspace_active,
            commands::workspace::workspace_activate,
            commands::runtime::runtime_create,
            commands::runtime::runtime_start,
            commands::runtime::runtime_stop,
            commands::runtime::runtime_restart,
            commands::runtime::runtime_recover,
            commands::runtime::runtime_get,
            commands::runtime::runtime_list,
            commands::runtime::runtime_health,
            commands::runtime::runtime_capabilities,
            commands::runtime::runtime_endpoint,
            commands::runtime::runtime_cdp_status,
            commands::runtime::runtime_bidi_status,
            commands::metrics::metrics_snapshot,
            commands::profile::profile_create,
            commands::profile::profile_get,
            commands::profile::profile_list,
            commands::profile::profile_update,
            commands::profile::profile_delete,
            commands::profile::profile_launch,
            commands::profile::profile_stop,
            commands::profile::profiles_housekeeping_sweep,
            commands::environment::environment_get,
            commands::environment::environment_regenerate,
            commands::environment::environment_update,
            commands::environment::environment_set_appearance,
            commands::environment::environment_set_device,
            commands::environment::environment_validate,
            commands::environment::environment_audit,
            commands::network::network_get,
            commands::network::network_validate,
            commands::network::network_test,
            commands::network::credential_set,
            commands::network::credential_clear,
            commands::session::session_create,
            commands::session::session_get,
            commands::session::session_list,
            commands::session::session_close,
            commands::session::session_pages,
            commands::session::session_create_page,
            commands::session::session_close_page,
            commands::session::session_activate_page,
            commands::session::session_permissions_for_owner,
            commands::automation::automation_execute,
            commands::automation::automation_capabilities,
            commands::automation::automation_open_dialogs,
            commands::automation::automation_cancel,
            commands::backup::backup_create,
            commands::backup::backup_usage,
            commands::backup::backup_inspect,
            commands::backup::backup_verify,
            commands::backup::backup_restore,
            commands::backup::backup_history,
            commands::backup::backup_peek,
            commands::backup::backup_restore_profile,
            commands::mcp::mcp_status,
            commands::mcp::mcp_configure,
            commands::mcp::mcp_rotate_token,
            commands::mcp::mcp_reveal_token,
            commands::gateway::gateway_status,
            commands::gateway::gateway_configure,
            commands::gateway::gateway_rotate_token,
            commands::gateway::gateway_reveal_token,
            commands::gateway::dev_access_configure,
            commands::updates::update_status,
            commands::updates::update_check_now,
            commands::updates::update_install,
            commands::notify::notif_refresh,
            commands::notify::notif_mark_seen,
            commands::notify::notif_mark_all_seen,
            commands::notify::notif_dismiss,
            commands::enterprise::enterprise_status,
            commands::enterprise::enterprise_org_get,
            commands::enterprise::enterprise_org_rename,
            commands::enterprise::enterprise_workspace_list,
            commands::enterprise::enterprise_workspace_create,
            commands::enterprise::enterprise_member_list,
            commands::enterprise::enterprise_team_list,
            commands::enterprise::enterprise_team_create,
            commands::enterprise::enterprise_policy_get,
            commands::enterprise::enterprise_policy_set,
            commands::enterprise::enterprise_audit_query,
            commands::integrations::integrations_status,
            commands::integrations::integrations_mode,
            commands::integrations::integrations_set_mode,
            commands::integrations::integrations_trial,
            commands::integrations::integrations_set_key,
            commands::integrations::integrations_clear_key,
            commands::integrations::integrations_test,
            commands::integrations::integrations_toolkits,
            commands::integrations::integrations_tools,
            commands::integrations::integrations_accounts,
            commands::integrations::integrations_auth_configs,
            commands::integrations::integrations_connect,
            commands::integrations::integrations_connect_service,
            commands::integrations::integrations_toolkit_auth,
            commands::integrations::integrations_connect_with_key,
            commands::integrations::integrations_disconnect,
            commands::integrations::integrations_set_account_enabled,
            commands::integrations::integrations_execute_tool,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Keres application");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                // Interface layers first: disconnecting clients must not race
                // runtime shutdown, and endpoint files must not outlive us.
                // Agent workers cancel next so they persist before browsers
                // stop (Stage 19 shutdown ordering).
                state.mcp.stop();
                state.gateway.stop();
                // Tasks first: cancelling attempts propagates through the
                // agent runtime while it is still alive (Stage 23 ordering).
                for core in state.workspaces.all() {
                    core.watches.shutdown_all();
                    core.tasks.shutdown_all();
                    core.agents.shutdown_all();
                }
                // Built-in AI sidecar next (ADR-023): no agent can need it
                // anymore, and its port must not outlive us.
                state.sidecar.stop();
                // A browser may still be open at shutdown. Mark its cloud
                // bookkeeping dirty so the next launch retries the upload
                // instead of silently leaving the PWA on an older copy.
                for core in state.workspaces.all() {
                    for profile in core.profiles.list() {
                        if !matches!(
                            profile.status,
                            crate::profile::model::ProfileState::Starting
                                | crate::profile::model::ProfileState::Running
                        ) {
                            continue;
                        }
                        if let Ok(Some(mut metadata)) =
                            crate::cloud::profile_state::read_metadata(&core.storage, &profile.id)
                        {
                            crate::cloud::profile_state::mark_pending(
                                &mut metadata,
                                crate::runtime::model::now_millis(),
                            );
                            let _ = crate::cloud::profile_state::write_metadata(
                                &core.storage,
                                &profile.id,
                                &metadata,
                            );
                        }
                    }
                }
                state.sessions.shutdown_all();
                state.runtime.shutdown_all();
            }
        }
    });
}

/// Builds every manager that is scoped to one physical workspace.
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_workspace_core(
    app: Option<&tauri::AppHandle>,
    storage: StoragePaths,
    runtime: &Arc<RuntimeManager>,
    engines: &Arc<EngineRegistry>,
    sessions: &Arc<SessionManager>,
    automation: &Arc<AutomationManager>,
    network: &Arc<NetworkManager>,
    sidecar: &Arc<SidecarManager>,
    composio: &Arc<integrations::composio::ComposioManager>,
    auth: &Arc<auth::AuthManager>,
) -> Result<Arc<state::WorkspaceCore>, KeresErrorBox> {
    let downloads_dir = storage.ai_files_dir.join("Downloads");
    std::fs::create_dir_all(&downloads_dir).map_err(|error| {
        KeresErrorBox::storage("unable to create the Downloads folder")
            .with_context(error.to_string())
    })?;
    runtime.set_downloads_dir(downloads_dir);

    let config_manager = ConfigManager::new(storage.config_file.clone());
    let config = config_manager.load()?;

    let human_recordings = Arc::new(human::recording::HumanRecordingStore::new(
        storage.human_recordings_dir.clone(),
    ));
    let environment_runtime = Arc::clone(runtime);
    let environments = Arc::new(EnvironmentManager::new(
        EnvironmentRepository::new(storage.profiles_dir.clone()),
        Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
    ));
    let profiles = build_profiles(
        app,
        storage.profiles_dir.clone(),
        runtime,
        engines,
        Arc::clone(&environments),
        Arc::clone(network),
    );
    profiles.arm_crash_auto_restart();

    let enterprise = enterprise::EnterpriseManager::open(&storage.data_dir)?;
    enterprise.adopt_profiles(
        &profiles
            .list()
            .into_iter()
            .map(|descriptor| descriptor.id)
            .collect::<Vec<_>>(),
    )?;
    profiles.set_launch_policy(Arc::new(auth::EntitlementLaunchGate::wrapping(
        enterprise::EnterpriseLaunchGate {
            active_runtimes: {
                let runtime = Arc::clone(runtime);
                Arc::new(move || runtime.list_runtimes().len())
            },
            enterprise: Arc::clone(&enterprise),
        },
        Arc::clone(auth),
        {
            let engines = Arc::clone(engines);
            Arc::new(move |engine| engines.is_usable(engine))
        },
    )));

    let agents = build_agents(
        app,
        &storage,
        runtime,
        &profiles,
        sessions,
        automation,
        &enterprise,
        sidecar,
        Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
        auth,
    )?;
    agents.runtime.attach_connectors(Arc::clone(composio));

    let recordings = Arc::new(agent::recording::RecordingStore::new(
        storage.recordings_dir.clone(),
    ));
    let compiled = Arc::new(agent::compiler::CompiledStore::new(
        storage.recordings_dir.clone(),
    ));
    let mcp_capture =
        human::mcp_capture::McpCapture::new(Arc::clone(sessions), Arc::clone(&human_recordings));
    sessions.events().subscribe(std::sync::Arc::new({
        let capture = Arc::clone(&mcp_capture);
        move |event: &session::events::SessionEvent| capture.on_session_event(event)
    }));
    automation.set_mcp_capture(mcp_capture);

    let promote_stash = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
    let tasks = build_tasks(
        app,
        storage.tasks_dir.clone(),
        &agents,
        &profiles,
        Arc::clone(&recordings),
        composio,
        sessions,
        automation,
        &human_recordings,
        &storage,
        auth,
        &promote_stash,
    )?;
    match tasks.list() {
        Ok(definitions) => {
            let ids = definitions
                .into_iter()
                .map(|task| task.id)
                .collect::<Vec<_>>();
            if let Err(error) = enterprise.adopt_tasks(&ids) {
                log::warn!("task ownership adoption failed: {error}");
            }
        }
        Err(error) => log::warn!("task listing for ownership adoption failed: {error}"),
    }

    agents.set_auth_gate(Arc::clone(auth));
    tasks.set_auth_gate(Arc::clone(auth));

    let watch_events = Arc::new(watch::WatchEventBus::new());
    if let Some(app) = app {
        let emitter = app.clone();
        watch_events.subscribe(Box::new(move |event: &watch::WatchEventPayload| {
            use tauri::Emitter;
            let _ = emitter.emit(watch::WATCH_EVENT_CHANNEL, event);
        }));
    }
    let watches = watch::WatchManager::new(
        storage.tasks_dir.clone(),
        Arc::clone(sessions),
        Arc::clone(automation),
        Arc::clone(&tasks),
        Arc::clone(&profiles),
        watch_events,
    );
    watches.start();

    // ADR-100: shared workflow authoring service (drafts, capture, proofs,
    // task/watch/schedule creation, workspace files). One instance per
    // workspace; MCP tools and UI both use it.
    let authoring_events: crate::workflows::authoring_service::AuthoringEventSink = {
        let app = app.cloned();
        Arc::new(move |payload| {
            if let Some(app) = app.as_ref() {
                use tauri::Emitter;
                let _ = app.emit(
                    crate::workflows::authoring_service::AUTHORING_EVENT_CHANNEL,
                    payload,
                );
            }
        })
    };
    let authoring = workflows::authoring_service::WorkflowAuthoring::new(
        storage.workspace_id.clone(),
        storage.clone(),
        Arc::clone(&human_recordings),
        Arc::clone(&profiles),
        Arc::clone(&agents),
        Arc::clone(sessions),
        Arc::clone(automation),
        Arc::clone(&tasks),
        Arc::clone(&watches),
        Arc::clone(&enterprise),
        Arc::clone(composio),
        Some(
            Arc::new(tasks::alert::ControlAlertSink::new(Arc::clone(auth)))
                as Arc<dyn tasks::alert::KeresAlertSink>,
        ),
        Arc::clone(&promote_stash),
        authoring_events,
    );
    sessions.events().subscribe(std::sync::Arc::new({
        let authoring = Arc::clone(&authoring);
        move |event: &session::events::SessionEvent| authoring.on_session_event(event)
    }));
    automation.set_authoring_capture(Arc::clone(&authoring));

    let autonomy_settings = config.autonomy.clone();
    agents.runtime.apply_autonomy_settings(&autonomy_settings);

    Ok(Arc::new(state::WorkspaceCore {
        workspace_id: storage.workspace_id.clone(),
        storage,
        config: RwLock::new(config),
        config_manager,
        profiles,
        environments,
        enterprise,
        agents,
        tasks,
        recordings,
        compiled,
        human_recordings,
        watches,
        replay_cancels: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        promote_stash,
        authoring,
    }))
}
