use std::collections::HashMap;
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

/// Everything that belongs to one physical workspace.
pub struct WorkspaceCore {
    pub storage: StoragePaths,
    pub workspace_id: String,
    pub config: RwLock<AppConfig>,
    pub config_manager: ConfigManager,
    pub profiles: Arc<ProfileManager>,
    pub environments: Arc<EnvironmentManager>,
    pub enterprise: Arc<EnterpriseManager>,
    pub agents: Arc<AgentService>,
    pub tasks: Arc<crate::tasks::TaskManager>,
    pub recordings: Arc<crate::agent::recording::RecordingStore>,
    pub compiled: Arc<crate::agent::compiler::CompiledStore>,
    pub human_recordings: Arc<crate::human::recording::HumanRecordingStore>,
    pub watches: Arc<crate::watch::WatchManager>,
    pub replay_cancels: Arc<std::sync::Mutex<HashMap<String, Arc<std::sync::atomic::AtomicBool>>>>,
    pub promote_stash:
        Arc<std::sync::Mutex<HashMap<String, Vec<crate::human::promote::PromotedCandidate>>>>,
    pub authoring: Arc<crate::workflows::authoring_service::WorkflowAuthoring>,
}

/// Loaded workspace cores plus the currently active workspace.
pub struct WorkspaceRegistry {
    active: RwLock<Arc<WorkspaceCore>>,
    cores: RwLock<HashMap<String, Arc<WorkspaceCore>>>,
}

impl WorkspaceRegistry {
    pub fn new(core: Arc<WorkspaceCore>) -> Self {
        let mut cores = HashMap::new();
        cores.insert(core.workspace_id.clone(), Arc::clone(&core));
        Self {
            active: RwLock::new(core),
            cores: RwLock::new(cores),
        }
    }

    pub fn active(&self) -> Arc<WorkspaceCore> {
        Arc::clone(
            &self
                .active
                .read()
                .expect("workspace registry lock poisoned"),
        )
    }

    pub fn all(&self) -> Vec<Arc<WorkspaceCore>> {
        self.cores
            .read()
            .expect("workspace core lock poisoned")
            .values()
            .cloned()
            .collect()
    }

    pub fn get(&self, workspace_id: &str) -> Option<Arc<WorkspaceCore>> {
        self.cores
            .read()
            .expect("workspace core lock poisoned")
            .get(workspace_id)
            .cloned()
    }

    pub fn insert(&self, core: Arc<WorkspaceCore>) {
        self.cores
            .write()
            .expect("workspace core lock poisoned")
            .insert(core.workspace_id.clone(), core);
    }

    pub fn activate(&self, workspace_id: &str) -> Option<Arc<WorkspaceCore>> {
        let core = self.get(workspace_id)?;
        *self
            .active
            .write()
            .expect("workspace registry lock poisoned") = Arc::clone(&core);
        Some(core)
    }
}

pub struct AppState {
    pub workspaces: Arc<WorkspaceRegistry>,
    pub network: Arc<NetworkManager>,
    pub updates: Arc<UpdateManager>,
    pub runtime: Arc<RuntimeManager>,
    pub sessions: Arc<SessionManager>,
    pub automation: Arc<AutomationManager>,
    pub engines: Arc<EngineRegistry>,
    pub mcp: Arc<McpState>,
    pub gateway: Arc<GatewayState>,
    pub sidecar: Arc<SidecarManager>,
    pub composio: Arc<crate::integrations::composio::ComposioManager>,
    pub auth: Arc<AuthManager>,
    pub notifications: Arc<NotificationManager>,
    pub started_at: Instant,
}

impl AppState {
    pub fn workspace(&self) -> Arc<WorkspaceCore> {
        self.workspaces.active()
    }
}
