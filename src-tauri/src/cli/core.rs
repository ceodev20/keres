//! Headless Keres Core for the CLI (Stage 28).
//!
//! Builds the exact same manager stack as the Desktop (`run()` in the crate
//! root) through the shared `build_*` constructors, minus the Tauri event
//! fan-out. Same storage dirs (see `StoragePaths::resolve_headless`), same
//! keyring, same dispatcher threads — one Keres, two interfaces.

use std::sync::Arc;

use crate::agent;
use crate::auth::AuthManager;
use crate::automation::manager::AutomationManager;
use crate::config::manager::ConfigManager;
use crate::config::AppConfig;
use crate::engines::EngineRegistry;
use crate::enterprise::EnterpriseManager;
use crate::errors::KeresError;
use crate::fingerprint::manager::EnvironmentManager;
use crate::fingerprint::repository::EnvironmentRepository;
use crate::gateway::auth::TokenService as GatewayTokenService;
use crate::gateway::core::GatewayCore;
use crate::gateway_app::GatewayState;
use crate::human;
use crate::integrations;
use crate::mcp::auth::TokenService;
use crate::mcp::backend::ManagerToolBackend;
use crate::mcp::server::ServerCore;
use crate::mcp_app::McpState;
use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};
use crate::network::manager::NetworkManager;
use crate::profile::manager::ProfileManager;
use crate::runtime::manager::RuntimeManager;
use crate::session::manager::SessionManager;
use crate::sidecar::SidecarManager;
use crate::state::AppState;
use crate::storage::StoragePaths;
use crate::updates::UpdateManager;
use crate::{
    build_agents, build_automation, build_network, build_profiles, build_runtime, build_sessions,
    build_tasks, build_updates,
};

/// The full headless Core. Field names mirror [`AppState`] so Desktop/CLI
/// behavior can be compared side by side during review.
#[allow(dead_code)]
pub struct CliCore {
    pub storage: StoragePaths,
    pub config: AppConfig,
    pub config_manager: ConfigManager,
    pub runtime: Arc<RuntimeManager>,
    pub sessions: Arc<SessionManager>,
    pub automation: Arc<AutomationManager>,
    pub profiles: Arc<ProfileManager>,
    pub environments: Arc<EnvironmentManager>,
    pub network: Arc<NetworkManager>,
    pub engines: Arc<EngineRegistry>,
    pub mcp: Arc<McpState>,
    pub gateway: Arc<GatewayState>,
    pub enterprise: Arc<EnterpriseManager>,
    pub agents: Arc<agent::AgentService>,
    pub tasks: Arc<crate::tasks::TaskManager>,
    pub watches: Arc<crate::watch::WatchManager>,
    pub recordings: Arc<agent::recording::RecordingStore>,
    pub compiled: Arc<agent::compiler::CompiledStore>,
    pub human_recordings: Arc<human::recording::HumanRecordingStore>,
    pub updates: Arc<UpdateManager>,
    pub sidecar: Arc<SidecarManager>,
    pub composio: Arc<integrations::composio::ComposioManager>,
    pub auth: Arc<AuthManager>,
}

impl CliCore {
    /// Boots the Core exactly like Desktop startup: dirs, sweeps, config,
    /// managers, dispatcher threads. No windows, no prompts, no fakes.
    ///
    /// A short-lived command owns NO listeners: the MCP and gateway ports
    /// belong to the desktop app (or a headless server). Binding them here
    /// made every `keres` command fail with "address already in use"
    /// whenever the app was open — the CLI was unusable in the normal case.
    pub fn open() -> Result<Self, KeresError> {
        Self::open_inner(
            false,
            Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
        )
    }

    /// Boots the Core with an explicit credential store. The cloud runner
    /// passes an in-memory store seeded from the encrypted bundle so AI
    /// provider keys are available without an OS keyring (and never written
    /// to disk).
    pub fn open_with_credentials(
        credentials: Arc<dyn CredentialStore>,
    ) -> Result<Self, KeresError> {
        Self::open_inner(false, credentials)
    }

    /// Boots the Core for a LONG-RUNNING headless process (the developer
    /// gateway). The gateway listener is started; the MCP listener stays off
    /// so the serving process does not own the AI-access port either.
    pub fn open_for_serving() -> Result<Self, KeresError> {
        Self::open_inner(
            true,
            Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
        )
    }

    fn open_inner(
        serve_gateway: bool,
        credentials: Arc<dyn CredentialStore>,
    ) -> Result<Self, KeresError> {
        let storage = StoragePaths::resolve_headless()?;
        storage.ensure_dirs()?;
        // The headless runtime logs to a file too: without this, every
        // `log::warn!` from the runtime (a covered click target, a stale
        // session, a failed launch) vanished, and a headless bug could not
        // be diagnosed at all.
        super::logging::init(&storage.log_dir);

        // Removed features must not leave secrets behind in the OS keyring.
        // Best-effort and idempotent, so it never blocks CLI startup.
        crate::network::credential_store::purge_legacy_credentials(&KeyringCredentialStore);

        // Same startup hygiene as the Desktop: reclaim orphaned browser
        // processes and regenerable caches before spawning anything new.
        let sweep_report = crate::runtime::orphan::sweep_managed_dirs(
            &storage.runtime_dir,
            &crate::runtime::orphan::SystemInspector,
        );
        if sweep_report.scanned > 0 {
            log::warn!(
                "startup orphan sweep: scanned {}, reclaimed {:?}",
                sweep_report.scanned,
                sweep_report.terminated,
            );
        }
        let cache_report =
            crate::profile::housekeeping::sweep_profile_caches(&storage.profiles_dir);
        if !cache_report.is_empty() {
            log::info!(
                "startup cache sweep: {} profiles, reclaimed {}",
                cache_report.profiles_scanned,
                crate::profile::housekeeping::format_bytes(cache_report.bytes_reclaimed),
            );
        }

        let config_manager = ConfigManager::new(storage.config_file.clone());
        let config = config_manager.load()?;

        let engines = Arc::new(EngineRegistry::new(storage.runtime_dir.clone()));
        let runtime = build_runtime(None, &engines);
        let downloads_dir = storage.ai_files_dir.join("Downloads");
        std::fs::create_dir_all(&downloads_dir).map_err(|error| {
            KeresError::storage("unable to create the Downloads folder")
                .with_context(error.to_string())
        })?;
        runtime.set_downloads_dir(downloads_dir);
        let sessions = build_sessions(None, &runtime);
        let automation = build_automation(None, &sessions);
        let human_recordings = Arc::new(human::recording::HumanRecordingStore::new(
            storage.human_recordings_dir.clone(),
        ));
        let environment_runtime = runtime.clone();
        let environments = Arc::new(EnvironmentManager::new(
            EnvironmentRepository::new(storage.profiles_dir.clone()),
            Box::new(move |profile_id| environment_runtime.profile_has_active_runtime(profile_id)),
        ));
        let network = build_network(None, Arc::clone(&credentials));
        let profiles = build_profiles(
            None,
            storage.profiles_dir.clone(),
            &runtime,
            &engines,
            Arc::clone(&environments),
            Arc::clone(&network),
        );
        profiles.arm_crash_auto_restart();

        let backend = Arc::new(ManagerToolBackend {
            sessions: Arc::clone(&sessions),
            profiles: Arc::clone(&profiles),
            automation: Arc::clone(&automation),
            human_recordings: Arc::clone(&human_recordings),
        });
        let mcp = Arc::new(McpState::new(
            Arc::new(ServerCore::new(
                Arc::clone(&backend) as Arc<dyn crate::mcp::backend::ToolBackend>
            )),
            Arc::new(TokenService::new(Arc::clone(&credentials))),
            storage.app_data_dir.clone(),
        ));
        // The MCP listener belongs to the desktop app; a short-lived CLI
        // command must not own that port (it would fail with "address
        // already in use" whenever the app is open). The preset still
        // applies — it is what the tools would run under.
        mcp.core.set_preset(config.mcp.default_preset);
        let gateway_core = Arc::new(GatewayCore::new(
            Arc::clone(&backend) as Arc<dyn crate::mcp::backend::ToolBackend>
        ));
        gateway_core.set_preset(config.mcp.default_preset);
        let gateway = Arc::new(GatewayState::new(
            gateway_core,
            Arc::new(GatewayTokenService::new(Arc::clone(&credentials))),
            storage.app_data_dir.clone(),
        ));
        if serve_gateway {
            gateway.apply_settings(&config.gateway, automation.events(), sessions.events())?;
        }

        let updates = build_updates(
            storage.cache_dir.join("updates"),
            env!("CARGO_PKG_VERSION").to_string(),
        );

        let enterprise = EnterpriseManager::open(&storage.data_dir)?;
        enterprise.adopt_profiles(
            &profiles
                .list()
                .into_iter()
                .map(|descriptor| descriptor.id)
                .collect::<Vec<_>>(),
        )?;

        let sidecar = Arc::new(SidecarManager::new(storage.runtime_dir.join("keres-local")));

        let composio = Arc::new(integrations::composio::ComposioManager::new(
            Arc::clone(&credentials),
            Arc::new(integrations::composio::HttpComposioClient::new(
                integrations::composio::DEFAULT_BASE_URL,
            )),
        ));
        composio.set_mode(config.integrations.mode);

        let auth = Arc::new(AuthManager::production(
            storage.app_data_dir.clone(),
            Arc::clone(&credentials),
            &config.account.backend_url,
            "cli",
        ));
        // Same once-daily anonymous heartbeat as the desktop (ADR-042),
        // synchronous here: CLI processes exit in milliseconds, so a
        // background thread would die mid-report. At most one short call
        // per day; unconfigured/opted-out installs return immediately.
        // Never in tests (hermetic suites phone nothing home).
        if !cfg!(test) {
            auth.report_install_heartbeat();
        }
        // ADR-038: `connectors run` passes the Pro-or-grandfathered gate.
        composio.set_auth_gate(Arc::clone(&auth));
        // Launch-policy gate (enterprise policy + Camoufox entitlement).
        profiles.set_launch_policy(Arc::new(crate::auth::EntitlementLaunchGate::wrapping(
            crate::enterprise::EnterpriseLaunchGate {
                active_runtimes: {
                    let runtime = Arc::clone(&runtime);
                    Arc::new(move || runtime.list_runtimes().len())
                },
                enterprise: Arc::clone(&enterprise),
            },
            Arc::clone(&auth),
            {
                let engines = Arc::clone(&engines);
                Arc::new(move |engine| engines.is_usable(engine))
            },
        )));

        let agents = build_agents(
            None,
            &storage,
            &runtime,
            &profiles,
            &sessions,
            &automation,
            &enterprise,
            &sidecar,
            Arc::clone(&credentials),
            &auth,
        )?;
        agents.runtime.attach_connectors(Arc::clone(&composio));

        let recordings = Arc::new(agent::recording::RecordingStore::new(
            storage.recordings_dir.clone(),
        ));
        let compiled = Arc::new(agent::compiler::CompiledStore::new(
            storage.recordings_dir.clone(),
        ));
        // Note: the Desktop wires MCP workflow capture here (session events →
        // human recordings). The CLI skips it deliberately: capture is a
        // best-effort observation hook, and automation runs identically
        // without it.
        let promote_stash = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
        let tasks = build_tasks(
            None,
            storage.tasks_dir.clone(),
            &agents,
            &profiles,
            Arc::clone(&recordings),
            &composio,
            &sessions,
            &automation,
            &human_recordings,
            &storage,
            &auth,
            &promote_stash,
        )?;
        // Delivery runs in the CLI/cloud runner too. Without this, a cloud
        // schedule could finish and alert Keres Remote while Gmail/Slack/
        // Discord never received the result.
        tasks.attach_delivery_executor(
            Arc::clone(&composio) as Arc<dyn crate::tasks::delivery::DeliveryExecutor>
        );
        let watch_events = Arc::new(crate::watch::WatchEventBus::new());
        if let (Ok(control), Ok(token)) = (
            std::env::var("KERES_CONTROL_URL"),
            std::env::var("KERES_MACHINE_TOKEN"),
        ) {
            if !control.trim().is_empty() && !token.trim().is_empty() {
                let machine_id = std::env::var("KERES_MACHINE_ID").unwrap_or_default();
                watch_events.subscribe(Box::new(move |event| {
                    let crate::watch::WatchEventPayload::Triggered {
                        task_id,
                        watcher_id,
                        event_type,
                        key,
                        summary,
                    } = event
                    else {
                        return;
                    };
                    let config = crate::cloud::client::CloudClientConfig {
                        control_url: control.clone(),
                        machine_token: token.clone(),
                        machine_id: machine_id.clone(),
                    };
                    if let Ok(client) = crate::cloud::client::CloudClient::new(config) {
                        let _ = client.send_notification(serde_json::json!({
                            "title": "Keres watch started",
                            "body": summary,
                            "taskId": task_id,
                            "severity": "info",
                            "dedupeKey": format!("watch:{watcher_id}:{key}:{}", event_type.as_str()),
                        }));
                    }
                }));
            }
        }
        let watches = crate::watch::WatchManager::new(
            storage.tasks_dir.clone(),
            Arc::clone(&sessions),
            Arc::clone(&automation),
            Arc::clone(&tasks),
            Arc::clone(&profiles),
            watch_events,
        );
        // Same ghost-healing adoption as the desktop: tasks on disk
        // without registry entries become deletable again. Best-effort.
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
        };

        // ADR-041 D2g: same enforcement floors as the desktop — a
        // suspended machine refuses spawning, sessions, driving, agent
        // effects, and task work from the CLI too. Reads, stops, sign-out,
        // and export stay open.
        runtime.set_auth_gate(Arc::clone(&auth));
        sessions.set_auth_gate(Arc::clone(&auth));
        automation.set_auth_gate(Arc::clone(&auth));
        agents.set_auth_gate(Arc::clone(&auth));
        tasks.set_auth_gate(Arc::clone(&auth));

        log::info!(
            "keres-cli {} headless core ready",
            env!("CARGO_PKG_VERSION")
        );
        Ok(Self {
            storage,
            config,
            config_manager,
            runtime,
            sessions,
            automation,
            profiles,
            environments,
            network,
            engines,
            mcp,
            gateway,
            enterprise,
            agents,
            tasks,
            watches,
            recordings,
            compiled,
            human_recordings,
            updates,
            sidecar,
            composio,
            auth,
        })
    }

    /// Ordered shutdown mirroring the Desktop `ExitRequested` handler:
    /// interfaces first, then tasks (so attempts persist), agents, sidecar,
    /// sessions, and finally the browser runtimes.
    /// Starts the live-watch supervisor and arms every task that carries
    /// watches. Used by `KERES_MODE=always_on` (managed or BYO runner).
    pub fn start_watches(&self) -> Result<usize, KeresError> {
        self.watches.set_cloud_mode(true);
        // Keep queue dispatch alive for watch-triggered work; only stop the
        // control plane's schedules from firing twice on this machine.
        self.tasks.set_schedule_scan_enabled(false);
        self.watches.start();
        let mut armed = 0usize;
        for task in self.tasks.list()? {
            if task.watches.is_empty() {
                continue;
            }
            match self.watches.arm(&task.id) {
                Ok(_) => armed += 1,
                Err(error) => log::warn!(
                    "always-on watch could not arm {}: {}",
                    task.id,
                    error.message
                ),
            }
        }
        Ok(armed)
    }

    pub fn shutdown(&self) {
        self.watches.shutdown_all();
        self.mcp.stop();
        self.gateway.stop();
        self.tasks.shutdown_all();
        self.agents.shutdown_all();
        self.sidecar.stop();
        self.sessions.shutdown_all();
        self.runtime.shutdown_all();
    }

    /// Enforces the Stage 26 monetization boundary: the CLI surface needs
    /// Keres Pro (`Feature::cli`). Auth, diagnostics, and updates stay
    /// ungated so users can always sign in, inspect, and patch.
    pub fn require_cli(&self) -> Result<(), KeresError> {
        match crate::auth::model::Feature::from_key("cli") {
            Some(feature) => self.auth.require_feature(feature),
            None => Err(KeresError::internal("CLI feature flag is not defined")),
        }
    }

    /// Keeps `AppState` field parity compiler-checked: every field the
    /// Desktop wires must exist here too (except Tauri-only plumbing).
    #[allow(dead_code)]
    fn _assert_parity(state: &AppState) -> Self {
        let _ = (
            &state.workspace().storage,
            &state.runtime,
            &state.sessions,
            &state.automation,
            &state.workspace().profiles,
            &state.workspace().environments,
            &state.network,
            &state.engines,
            &state.mcp,
            &state.gateway,
            &state.workspace().enterprise,
            &state.workspace().agents,
            &state.workspace().tasks,
            &state.workspace().recordings,
            &state.workspace().compiled,
            &state.workspace().human_recordings,
            &state.updates,
            &state.sidecar,
            &state.composio,
            &state.auth,
        );
        unreachable!("parity assertion only — never called")
    }
}
