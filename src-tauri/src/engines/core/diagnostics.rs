//! Standardized engine diagnostics (Stage 6 §13).
//!
//! Every engine reports the same diagnostics shape. The report contains engine
//! metadata, capabilities, and compatibility — and never profile data, cookies,
//! tokens, or other sensitive content (see `docs/SECURITY.md` and
//! `docs/LOGGING.md`).

use serde::Serialize;

use crate::engines::core::capabilities::EngineCapabilities;
use crate::engines::core::compatibility::CompatibilityReport;
use crate::engines::core::descriptor::describe;
use crate::engines::core::registry::EngineEntry;
use crate::runtime::model::Engine;

/// IPC-safe engine diagnostics for one engine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineDiagnostics {
    pub engine: Engine,
    pub provider: String,
    pub source: String,
    pub version: Option<String>,
    pub executable: Option<String>,
    pub platform: String,
    pub architecture: String,
    pub protocol: String,
    pub capabilities: EngineCapabilities,
    pub compatibility: CompatibilityReport,
    pub generated_at_ms: u64,
}

/// Builds standardized diagnostics for an engine entry.
pub fn engine_diagnostics(entry: &EngineEntry) -> EngineDiagnostics {
    let descriptor = describe(entry);
    EngineDiagnostics {
        engine: descriptor.engine,
        provider: descriptor.provider,
        source: descriptor.source,
        version: descriptor.version,
        executable: descriptor.executable,
        platform: descriptor.platform,
        architecture: descriptor.architecture,
        protocol: descriptor.protocol,
        capabilities: descriptor.capabilities,
        compatibility: descriptor.compatibility,
        generated_at_ms: crate::runtime::model::now_millis(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::core::capabilities::{
        CapabilitySupport, EngineCapabilities, CAP_NAVIGATION,
    };
    use crate::engines::core::compatibility::CompatibilityManager;

    fn sample() -> EngineDiagnostics {
        let mut capabilities = EngineCapabilities::default();
        capabilities.push(CAP_NAVIGATION, CapabilitySupport::Supported, None);
        EngineDiagnostics {
            engine: Engine::Gecko,
            provider: "gecko".to_string(),
            source: "managed".to_string(),
            version: Some("153.0.4".to_string()),
            executable: Some(r"C:\runtimes\gecko\firefox.exe".to_string()),
            platform: "windows".to_string(),
            architecture: "x86_64".to_string(),
            protocol: "bidi".to_string(),
            capabilities,
            compatibility: CompatibilityManager::evaluate(Engine::Gecko, Some("153.0.4")),
            generated_at_ms: 1000,
        }
    }

    #[test]
    fn diagnostics_serialize_without_secrets() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["engine"], "gecko");
        assert_eq!(json["source"], "managed");
        assert!(json["compatibility"]["compatible"] == serde_json::Value::Bool(true));
        let serialized = serde_json::to_string(&json).unwrap().to_lowercase();
        for sensitive in ["password", "token", "cookie", "sessionid"] {
            assert!(!serialized.contains(sensitive), "leaked {sensitive}");
        }
    }
}
