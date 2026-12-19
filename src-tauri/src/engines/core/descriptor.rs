//! Engine descriptor (Stage 6 §14).
//!
//! The IPC-safe snapshot of one engine: installation status, protocol,
//! capabilities, and compatibility. Never contains secrets or profile data.

use serde::Serialize;

use crate::engines::core::capabilities::EngineCapabilities;
use crate::engines::core::compatibility::{CompatibilityManager, CompatibilityReport};
use crate::engines::core::registry::EngineEntry;
use crate::engines::EnginePartialDownload;
use crate::runtime::model::Engine;

/// A stable, IPC-safe description of one engine's installation state.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDescriptor {
    pub engine: Engine,
    pub provider: String,
    /// `managed`, `system`, `env`, or `none`.
    pub source: String,
    pub version: Option<String>,
    pub executable: Option<String>,
    /// True when a compatible runtime is currently resolvable.
    pub available: bool,
    pub protocol: String,
    pub capabilities: EngineCapabilities,
    pub compatibility: CompatibilityReport,
    pub platform: String,
    pub architecture: String,
    pub download: Option<EnginePartialDownload>,
}

/// Builds the descriptor for an engine entry.
pub fn describe(entry: &EngineEntry) -> EngineDescriptor {
    let status = entry.manager.status();
    let compatibility = CompatibilityManager::evaluate(entry.engine, status.version.as_deref());
    let protocol = entry.provider.capabilities().protocol.clone();
    let available = status.source != "none" && compatibility.compatible;
    EngineDescriptor {
        engine: entry.engine,
        provider: status.provider,
        source: status.source,
        version: status.version.clone(),
        executable: status.executable.clone(),
        available,
        protocol,
        capabilities: entry.capabilities.clone(),
        compatibility,
        platform: crate::platform::os().to_string(),
        architecture: crate::platform::arch().to_string(),
        download: entry.manager.partial_download(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::core::registry::EngineRegistry;

    #[test]
    fn descriptor_builds_from_registry_entry() {
        let registry =
            EngineRegistry::new(std::env::temp_dir().join("keres_test_engine_descriptor"));
        let entry = registry.get(Engine::Chromium).unwrap();
        let descriptor = describe(entry);
        assert_eq!(descriptor.engine, Engine::Chromium);
        assert_eq!(descriptor.provider, "chromium");
        assert_eq!(descriptor.protocol, "cdp");
        assert!(!descriptor.capabilities.capabilities.is_empty());
        assert_eq!(descriptor.platform, crate::platform::os());
        assert_eq!(descriptor.architecture, crate::platform::arch());
    }
}
