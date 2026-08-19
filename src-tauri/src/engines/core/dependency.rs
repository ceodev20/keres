//! External engine integration metadata (Stage 6 §15).
//!
//! Every browser runtime Keres integrates is a replaceable dependency with a
//! recorded source, license, integrity approach, and update channel. This
//! record is documentation-as-data: it is the single place to look up what a
//! managed runtime is and where it came from. It never contains credentials.
//!
//! The metadata is consumed by future install/update flows; until then it
//! remains documentation-as-data, so `dead_code` is suppressed here.

#![allow(dead_code)]

use serde::Serialize;

use crate::runtime::model::Engine;

/// Provenance and integration facts for one external engine runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDependency {
    pub engine: Engine,
    /// Upstream project / distribution the runtime comes from.
    pub source: String,
    /// Upstream version channel (e.g. "stable").
    pub update_channel: String,
    /// License of the distributed runtime.
    pub license: String,
    /// Integrity approach used by Keres (never a raw checksum that could be
    /// mistaken for a secret; just the mechanism name).
    pub integrity: String,
    /// Keres modifications applied to the upstream runtime.
    pub modifications: Vec<String>,
}

/// Provenance for the engines Keres integrates today.
pub fn dependency_for(engine: Engine) -> Option<EngineDependency> {
    match engine {
        Engine::Chromium => Some(EngineDependency {
            engine,
            source: "googlechromelabs/chrome-for-testing".to_string(),
            update_channel: "stable".to_string(),
            license: "BSD-3-Clause (Chromium)".to_string(),
            integrity: "zip CRC-32 verification during extraction".to_string(),
            modifications: vec!["managed launch flags (launcher.rs allowlist)".to_string()],
        }),
        Engine::Gecko => Some(EngineDependency {
            engine,
            source: "Mozilla Firefox (official MSI)".to_string(),
            update_channel: "release".to_string(),
            license: "MPL-2.0".to_string(),
            integrity: "MSI administrative extraction (msiexec /a)".to_string(),
            modifications: vec!["allowlisted user.js preferences (profile_adapter.rs)".to_string()],
        }),
        Engine::Camoufox => Some(EngineDependency {
            engine,
            source: "daijro/camoufox (Gecko fork)".to_string(),
            update_channel: "stable".to_string(),
            license: "MPL-2.0".to_string(),
            integrity: "release sha256 digest verification".to_string(),
            modifications: vec![
                "CAMOU_CONFIG masking document (camoufox/masking.rs)".to_string(),
                "base allowlisted user.js preferences".to_string(),
            ],
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_dependency_is_recorded() {
        let dependency = dependency_for(Engine::Chromium).unwrap();
        assert_eq!(dependency.engine, Engine::Chromium);
        assert!(!dependency.source.is_empty());
        assert!(!dependency.license.is_empty());
    }

    #[test]
    fn gecko_dependency_is_recorded() {
        let dependency = dependency_for(Engine::Gecko).unwrap();
        assert_eq!(dependency.engine, Engine::Gecko);
        assert!(dependency.source.contains("Mozilla"));
    }

    #[test]
    fn camoufox_dependency_is_recorded() {
        let dependency = dependency_for(Engine::Camoufox).unwrap();
        assert_eq!(dependency.engine, Engine::Camoufox);
        assert!(dependency.source.contains("camoufox"));
        assert!(dependency.integrity.contains("sha256"));
    }

    #[test]
    fn dependencies_serialize_without_secrets() {
        let json = serde_json::to_value(dependency_for(Engine::Chromium).unwrap()).unwrap();
        assert_eq!(json["engine"], "chromium");
        assert!(json["modifications"].is_array());
        let serialized = serde_json::to_string(&json).unwrap();
        assert!(!serialized.to_lowercase().contains("password"));
        assert!(!serialized.to_lowercase().contains("token"));
        assert!(!serialized.to_lowercase().contains("cookie"));
    }
}
