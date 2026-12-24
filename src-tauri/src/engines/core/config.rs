//! Engine configuration translation (Stage 6 §8).
//!
//! Keres configuration is expressed at the product level; the selected engine
//! translates it into its own implementation. Raw engine flags must never
//! become the public Keres configuration model — they stay inside the engine
//! launchers.
//!
//! This stage establishes the translation seam. The environment preset is
//! carried through as a hint but is **not applied** here: coherent environment
//! application is the fingerprint stage (Stage 7), and network proxy
//! application is Stage 8.
//!
//! The launch flows currently consume `RuntimeConfig` directly; providers move
//! to `EngineConfig` as they are touched, so the model is not yet constructed
//! by production code paths (`dead_code` suppressed until then).

#![allow(dead_code)]

use std::path::PathBuf;

use crate::fingerprint::manifest::EnvironmentManifest;
use crate::runtime::model::{ResourceLimits, RuntimeConfig};

/// Product-level configuration handed to an engine for launch. Everything here
/// is Keres vocabulary; the engine decides what native flags/prefs it maps to.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineConfig {
    pub runtime_id: String,
    pub headless: bool,
    pub startup_url: Option<String>,
    /// Profile browser-data directory, or `None` for a profile-less runtime.
    pub profile_data_dir: Option<PathBuf>,
    /// Proxy URL (Stage 8). `None` means direct. Never contains credentials.
    pub proxy_url: Option<String>,
    /// The profile's browser environment manifest (Stage 7). `None` for
    /// profile-less runtimes.
    pub environment: Option<EnvironmentManifest>,
    pub resource_limits: ResourceLimits,
}

impl From<&RuntimeConfig> for EngineConfig {
    fn from(config: &RuntimeConfig) -> Self {
        Self {
            runtime_id: config.runtime_id.clone(),
            headless: config.headless,
            startup_url: config.startup_url.clone(),
            profile_data_dir: config.profile_data_dir.clone(),
            proxy_url: config.proxy_url.clone(),
            environment: config.environment.clone(),
            resource_limits: config.resource_limits,
        }
    }
}

/// Engine-neutral launch material produced by a translator. The engine launcher
/// converts it into a native `LaunchSpec`/command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineLaunchSpec {
    pub executable: PathBuf,
    /// User-data directory (Chromium) or profile directory (Gecko).
    pub data_dir: PathBuf,
    pub port: u16,
    pub headless: bool,
    pub proxy_url: Option<String>,
    pub startup_url: Option<String>,
}

/// Contract for translating product-level `EngineConfig` into engine-neutral
/// launch material. Translation is pure: it performs no I/O and mutates no
/// shared state, so it can be unit-tested without a browser.
pub trait EngineConfigTranslator: Send + Sync {
    fn engine(&self) -> crate::runtime::model::Engine;

    fn translate(&self, config: &EngineConfig, executable: PathBuf, port: u16) -> EngineLaunchSpec;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime_config() -> RuntimeConfig {
        RuntimeConfig {
            runtime_id: "rt_1".to_string(),
            engine: crate::runtime::model::Engine::Chromium,
            profile_id: None,
            profile_data_dir: None,
            proxy_url: None,
            headless: true,
            startup_url: Some("https://example.com".to_string()),
            environment: None,
            downloads_dir: None,
            chromium_browser: None,
            resource_limits: ResourceLimits::default(),
        }
    }

    #[test]
    fn engine_config_derives_from_runtime_config() {
        let config = EngineConfig::from(&runtime_config());
        assert_eq!(config.runtime_id, "rt_1");
        assert!(config.headless);
        assert_eq!(config.startup_url.as_deref(), Some("https://example.com"));
        assert!(config.environment.is_none());
    }

    #[test]
    fn engine_launch_spec_carries_the_translated_material() {
        let spec = EngineLaunchSpec {
            executable: PathBuf::from("chrome"),
            data_dir: PathBuf::from(r"C:\profiles\p1"),
            port: 9222,
            headless: true,
            proxy_url: None,
            startup_url: None,
        };
        assert_eq!(spec.port, 9222);
        assert_eq!(spec.executable, PathBuf::from("chrome"));
    }
}
