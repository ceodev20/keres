mod commands;
mod config;
mod engines;
mod errors;
mod logging;
mod platform;
mod profile;
mod runtime;
mod state;
mod storage;

use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use tauri::Manager;

use config::manager::ConfigManager;
use engines::core::selection::RegistrySelector;
use engines::EngineRegistry;
use profile::{ProfileEvent, ProfileEventBus, ProfileManager, ProfileRepository};
use runtime::health::HealthMonitor;
use runtime::manager::RuntimeManager;
use runtime::model::ResourceLimits;
use runtime::provider::ProviderRegistry;
use runtime::registry::RuntimeRegistry;
use runtime::{EventBus, RuntimeEvent};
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
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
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

            let config_manager = ConfigManager::new(storage.config_file.clone());
            let config = config_manager.load()?;

            log::set_max_level(config.logging.level.as_level_filter());

            let engines = Arc::new(EngineRegistry::new(storage.runtime_dir.clone()));
            let runtime = build_runtime(app.handle(), &engines);
            let profiles = build_profiles(
                app.handle(),
                storage.profiles_dir.clone(),
                &runtime,
                &engines,
            );

            app.manage(AppState {
                storage,
                config: RwLock::new(config),
                config_manager,
                runtime: runtime.clone(),
                profiles,
                engines,
                started_at: Instant::now(),
            });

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
            commands::paths::paths_list,
            commands::runtime::runtime_create,
            commands::runtime::runtime_start,
            commands::runtime::runtime_stop,
            commands::runtime::runtime_restart,
            commands::runtime::runtime_get,
            commands::runtime::runtime_list,
            commands::runtime::runtime_health,
            commands::runtime::runtime_capabilities,
            commands::runtime::runtime_endpoint,
            commands::runtime::runtime_cdp_status,
            commands::runtime::runtime_bidi_status,
            commands::profile::profile_create,
            commands::profile::profile_get,
            commands::profile::profile_list,
            commands::profile::profile_update,
            commands::profile::profile_delete,
            commands::profile::profile_launch,
            commands::profile::profile_stop,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Keres application");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.runtime.shutdown_all();
            }
        }
    });
}
