use std::sync::{Arc, RwLock};
use std::time::Instant;

use crate::config::manager::ConfigManager;
use crate::config::AppConfig;
use crate::engines::EngineRegistry;
use crate::fingerprint::manager::EnvironmentManager;
use crate::network::manager::NetworkManager;
use crate::profile::manager::ProfileManager;
use crate::runtime::manager::RuntimeManager;
use crate::session::manager::SessionManager;
use crate::storage::StoragePaths;

pub struct AppState {
    pub storage: StoragePaths,
    pub config: RwLock<AppConfig>,
    pub config_manager: ConfigManager,
    pub runtime: Arc<RuntimeManager>,
    pub sessions: Arc<SessionManager>,
    pub profiles: Arc<ProfileManager>,
    pub environments: Arc<EnvironmentManager>,
    pub network: Arc<NetworkManager>,
    pub engines: Arc<EngineRegistry>,
    pub started_at: Instant,
}
