mod automation;
mod commands;
mod config;
mod engines;
mod errors;
mod fingerprint;
mod gateway;
mod gateway_app;
mod lab;
mod logging;
mod mcp;
mod mcp_app;
mod network;
#[cfg(test)]
mod perf;
mod platform;
mod profile;
mod runtime;
#[cfg(test)]
mod security_baseline;
mod session;
mod state;
mod storage;
mod updates;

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
use mcp::backend::ManagerToolBackend;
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
use state::AppState;
use storage::StoragePaths;

fn build_runtime(app: &tauri::AppHandle, engines: &EngineRegistry) -> Arc<RuntimeManager> {
    let registry = Arc::new(RuntimeRegistry::new());
    let providers = Arc::new(ProviderRegistry::new());
    engines.register_into(&providers);
    log::debug!("runtime providers registered: {:?}", providers.list());

    let events = Arc::new(EventBus::new());
    let emitter = app.clone();
    events.subscribe(Box::new(move |event: &RuntimeEvent| {
        use tauri::Emitter;
        let _ = emitter.emit(runtime::RUNTIME_EVENT_CHANNEL, event);
    }));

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

fn build_profiles(
    app: &tauri::AppHandle,
    profiles_dir: std::path::PathBuf,
    runtime: &Arc<RuntimeManager>,
    engines: &Arc<EngineRegistry>,
    environments: Arc<EnvironmentManager>,
    network: Arc<NetworkManager>,
) -> Arc<ProfileManager> {
    let events = Arc::new(ProfileEventBus::new());
    let emitter = app.clone();
    events.subscribe(Box::new(move |event: &ProfileEvent| {
        use tauri::Emitter;
        let _ = emitter.emit(profile::PROFILE_EVENT_CHANNEL, event);
    }));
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

fn build_network(
    app: &tauri::AppHandle,
    credentials: Arc<dyn CredentialStore>,
) -> Arc<NetworkManager> {
    let events = Arc::new(NetworkEventBus::new());
    let emitter = app.clone();
    events.subscribe(Box::new(move |event: &NetworkEvent| {
        use tauri::Emitter;
        let _ = emitter.emit(network::NETWORK_EVENT_CHANNEL, event);
    }));
    Arc::new(NetworkManager::new(credentials, events))
}

fn build_sessions(app: &tauri::AppHandle, runtime: &Arc<RuntimeManager>) -> Arc<SessionManager> {
    let events = Arc::new(SessionEventBus::new());
    let emitter = app.clone();
    events.subscribe(Box::new(move |event: &SessionEvent| {
        use tauri::Emitter;
        let _ = emitter.emit(session::SESSION_EVENT_CHANNEL, event);
    }));
    let manager = SessionManager::new(Arc::clone(runtime), events);
    manager.arm_runtime_monitor();
    manager
}

fn build_automation(
    app: &tauri::AppHandle,
    sessions: &Arc<SessionManager>,
) -> Arc<AutomationManager> {
    let events = Arc::new(AutomationEventBus::new());
    let emitter = app.clone();
    events.subscribe(Box::new(move |event: &AutomationEvent| {
        use tauri::Emitter;
        let _ = emitter.emit(automation::AUTOMATION_EVENT_CHANNEL, event);
    }));
    AutomationManager::new(Arc::clone(sessions), events)
}

fn build_updates(
    staging_dir: std::path::PathBuf,
    current_version: String,
) -> Arc<updates::UpdateManager> {
    Arc::new(updates::UpdateManager::production(
        staging_dir,
        current_version,
    ))
}

fn run_startup_update_check(state: &AppState) {
    // Fire-and-forget startup check (Stage 17): log-only on result so a feed
    // failure never nags the user at boot. Uses the built-in default feed
    // unless a custom one is configured; respects the user's off switch.
    let update = state.config.read().unwrap().update.clone();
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

            let config_manager = ConfigManager::new(storage.config_file.clone());
            let config = config_manager.load()?;

            log::set_max_level(config.logging.level.as_level_filter());

            let engines = Arc::new(EngineRegistry::new(storage.runtime_dir.clone()));
            let runtime = build_runtime(app.handle(), &engines);
            let sessions = build_sessions(app.handle(), &runtime);
            let automation = build_automation(app.handle(), &sessions);
            let environment_runtime = runtime.clone();
            let environments = Arc::new(EnvironmentManager::new(
                EnvironmentRepository::new(storage.profiles_dir.clone()),
                Box::new(move |profile_id| {
                    environment_runtime.profile_has_active_runtime(profile_id)
                }),
            ));
            // Production always wires the OS keyring for proxy credentials.
            let network = build_network(
                app.handle(),
                Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
            );
            let profiles = build_profiles(
                app.handle(),
                storage.profiles_dir.clone(),
                &runtime,
                &engines,
                Arc::clone(&environments),
                Arc::clone(&network),
            );
            // Opt-in crash recovery reacts to runtime crashes (Stage 15).
            profiles.arm_crash_auto_restart();

            // Native MCP (Stage 11) + Automation Gateway (Stage 12): both are
            // interfaces onto the SAME browser-control seam (ManagerToolBackend),
            // each with its own transport and keyring-scoped token.
            let backend = Arc::new(ManagerToolBackend {
                sessions: Arc::clone(&sessions),
                profiles: Arc::clone(&profiles),
                automation: Arc::clone(&automation),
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
                storage.data_dir.clone(),
            ));
            mcp.apply_settings(&config.mcp)?;

            let gateway_core = Arc::new(GatewayCore::new(
                Arc::clone(&backend) as Arc<dyn mcp::backend::ToolBackend>
            ));
            gateway_core.set_preset(config.mcp.default_preset);
            let gateway = Arc::new(GatewayState::new(
                gateway_core,
                Arc::new(GatewayTokenService::new(
                    Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>
                )),
                storage.data_dir.clone(),
            ));
            gateway.apply_settings(&config.gateway, automation.events(), sessions.events())?;

            let updates = build_updates(
                storage.cache_dir.join("updates"),
                app.package_info().version.to_string(),
            );

            app.manage(AppState {
                storage,
                config: RwLock::new(config),
                config_manager,
                runtime: runtime.clone(),
                sessions,
                automation,
                profiles,
                environments,
                network,
                engines,
                mcp,
                gateway,
                updates,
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
            commands::app::app_info,
            commands::app::app_health,
            commands::config::config_get,
            commands::config::config_update,
            commands::engine::engine_status,
            commands::engine::engine_install,
            commands::engine::engine_discover,
            commands::engine::engine_diagnostics,
            commands::engine::engine_update_check,
            commands::engine::engine_rollback,
            commands::paths::paths_list,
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
            commands::environment::environment_get,
            commands::environment::environment_regenerate,
            commands::environment::environment_update,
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
            commands::session::session_permissions_for_owner,
            commands::automation::automation_execute,
            commands::automation::automation_capabilities,
            commands::automation::automation_open_dialogs,
            commands::automation::automation_cancel,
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
        ])
        .build(tauri::generate_context!())
        .expect("error while building Keres application");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                // Interface layers first: disconnecting clients must not race
                // runtime shutdown, and endpoint files must not outlive us.
                state.mcp.stop();
                state.gateway.stop();
                state.sessions.shutdown_all();
                state.runtime.shutdown_all();
            }
        }
    });
}
