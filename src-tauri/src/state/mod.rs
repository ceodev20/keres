use std::sync::{Arc, RwLock};
use std::time::Instant;

use crate::agent::service::AgentService;
use crate::auth::AuthManager;
use crate::automation::manager::AutomationManager;
use crate::config::manager::ConfigManager;
use crate::config::AppConfig;
use crate::engines::EngineRegistry;
use crate::enterprise::EnterpriseManager;
use crate::fingerprint::manager::EnvironmentManager;
use crate::gateway_app::GatewayState;
use crate::mcp_app::McpState;
use crate::network::manager::NetworkManager;
use crate::notifications::NotificationManager;
use crate::profile::manager::ProfileManager;
use crate::runtime::manager::RuntimeManager;
use crate::session::manager::SessionManager;
use crate::sidecar::SidecarManager;
use crate::storage::StoragePaths;
use crate::updates::UpdateManager;

pub struct AppState {
    pub storage: StoragePaths,
    pub config: RwLock<AppConfig>,
    pub config_manager: ConfigManager,
    pub updates: Arc<UpdateManager>,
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
    /// Agent platform integration (Stage 19).
    pub agents: Arc<AgentService>,
    /// Task system (Stage 23): durable tasks, queue, dispatcher.
    pub tasks: Arc<crate::tasks::TaskManager>,
    /// Compiled task recordings (recording/playback stage).
    pub recordings: Arc<crate::agent::recording::RecordingStore>,
    /// Compiled-artifact store (replay compiler IR).
    pub compiled: Arc<crate::agent::compiler::CompiledStore>,
    /// Human interactive recordings (human recorder).
    pub human_recordings: Arc<crate::human::recording::HumanRecordingStore>,
    /// Live replay stop flags, keyed by frontend-generated run id. A replay
    /// command registers its flag before playback and removes it after; the
    /// cancel command sets it. Lets the user stop a run mid-flight.
    pub replay_cancels: Arc<
        std::sync::Mutex<std::collections::HashMap<String, Arc<std::sync::atomic::AtomicBool>>>,
    >,
    /// Promotion verdicts from the latest successful replay per recording
    /// ("Save actions as steps"). Memory-only: actions die with the browser
    /// session, so a restart (or a new replay) clears them — preview/apply
    /// say so instead of promoting a stale plan.
    pub promote_stash: Arc<
        std::sync::Mutex<
            std::collections::HashMap<String, Vec<crate::human::promote::PromotedCandidate>>,
        >,
    >,
    /// Built-in local-model sidecar (ADR-023).
    pub sidecar: Arc<SidecarManager>,
    /// External-service integrations (Stage 25): Composio boundary.
    pub composio: Arc<crate::integrations::composio::ComposioManager>,
    /// Keres account + licensing (Stage 26): local-first, optional sign-in.
    pub auth: Arc<AuthManager>,
    /// Operator broadcasts (Stage 31): bell icon + high-priority modal.
    pub notifications: Arc<NotificationManager>,
    pub started_at: Instant,
}
