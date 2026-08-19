//! Cross-engine contract harness (Stage 6 §17).
//!
//! The shared engine-layer contract every registered engine must satisfy. The
//! harness runs the same engine-neutral assertions against every engine in the
//! registry, so a future engine (or a regression in Chromium/Gecko) is caught
//! through one shared suite instead of per-engine ad-hoc checks.
//!
//! The automation-level behaviors (navigation, cookies, screenshots, ...)
//! listed in the stage spec are exercised by the live integration tests and by
//! the session/automation stages; this harness covers the Stage 6 engine-layer
//! contract: discovery, capabilities, compatibility, and descriptors.

use crate::engines::core::capabilities::{CapabilitySupport, CAP_EVALUATION, CAP_NAVIGATION};
use crate::engines::core::descriptor::describe;
use crate::engines::core::registry::EngineRegistry;
use crate::runtime::model::Engine;

/// Valid installation source labels reported by engine managers.
///
/// The contract harness is only exercised by the engine-contract test (Stage 6
/// test suite); it is intentionally not wired into a runtime path yet. Both
/// items follow the same `allow(dead_code)` convention as the Stage 6 browser
/// foundation types (ADR-005 §7).
#[allow(dead_code)]
const VALID_SOURCES: [&str; 4] = ["managed", "system", "env", "none"];

/// Asserts the engine-layer contract for every engine in the registry. Panics
/// (with context) on the first violation.
#[allow(dead_code)]
pub fn assert_engine_contract(registry: &EngineRegistry) {
    assert!(
        registry.list().len() >= 2,
        "the registry must expose every engine; got {}",
        registry.list().len()
    );

    for entry in registry.list() {
        // Provider identity must agree with the engine family it serves.
        assert_eq!(
            entry.provider.family(),
            entry.engine,
            "provider family mismatch for {:?}",
            entry.engine
        );

        // Status is IPC-safe and never raises; its source is one of the
        // documented labels.
        let status = entry.manager.status();
        assert!(
            VALID_SOURCES.contains(&status.source.as_str()),
            "unexpected source {:?} for {:?}",
            status.source,
            entry.engine
        );
        assert_eq!(status.provider, entry.provider.id());

        // The capability matrix is canonical: it reports the full vocabulary
        // and only valid support levels.
        let matrix = &entry.capabilities;
        for capability in &matrix.capabilities {
            assert!(
                matches!(
                    capability.support,
                    CapabilitySupport::Supported
                        | CapabilitySupport::Unsupported
                        | CapabilitySupport::Partial
                        | CapabilitySupport::VersionDependent
                ),
                "invalid support level for {:?}.{}",
                entry.engine,
                capability.name
            );
        }
        assert!(
            matrix.capabilities.iter().any(|c| c.name == CAP_NAVIGATION),
            "{:?} matrix missing navigation",
            entry.engine
        );
        assert!(
            matrix.capabilities.iter().any(|c| c.name == CAP_EVALUATION),
            "{:?} matrix missing evaluation",
            entry.engine
        );

        // The descriptor is IPC-safe and internally consistent.
        let descriptor = describe(entry);
        assert_eq!(descriptor.engine, entry.engine);
        let expected_protocol = match entry.engine {
            Engine::Chromium => "cdp",
            Engine::Gecko | Engine::Camoufox => "bidi",
        };
        assert_eq!(descriptor.protocol, expected_protocol);
        assert_eq!(descriptor.compatibility.engine, entry.engine);
        serde_json::to_value(&descriptor).unwrap_or_else(|error| {
            panic!("{:?} descriptor must serialize: {error}", entry.engine)
        });

        // The runtime snapshot derives from the matrix without panicking.
        let snapshot = matrix.runtime_snapshot(&descriptor.protocol);
        assert!(
            !snapshot.protocol.is_empty(),
            "{:?} runtime snapshot lost its protocol",
            entry.engine
        );

        // Compatibility never reports a runtime as compatible without a
        // version.
        if descriptor.compatibility.compatible {
            assert!(
                descriptor.compatibility.actual_version.is_some(),
                "{:?} compatible report has no actual version",
                entry.engine
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::core::manager::EngineManager;

    #[test]
    fn every_registered_engine_passes_the_shared_contract() {
        let registry = EngineRegistry::new(std::env::temp_dir().join("keres_test_engine_contract"));
        assert_engine_contract(&registry);
    }

    #[test]
    fn engine_manager_contract_accepts_any_implementation() {
        // The engine layer consumes managers through `Arc<dyn EngineManager>`,
        // so a future engine plugs in by implementing the trait — no shared
        // system changes required.
        let manager: std::sync::Arc<dyn EngineManager> = std::sync::Arc::new(MockEngineManager);
        assert_eq!(manager.engine(), Engine::Chromium);
        assert_eq!(manager.status().provider, "mock");
        assert_eq!(manager.status().source, "none");
        assert!(manager.resolve().is_err());
    }

    struct MockEngineManager;

    impl EngineManager for MockEngineManager {
        fn engine(&self) -> Engine {
            Engine::Chromium
        }

        fn status(&self) -> crate::engines::EngineStatus {
            crate::engines::EngineStatus {
                engine: Engine::Chromium,
                provider: "mock".to_string(),
                source: "none".to_string(),
                version: None,
                executable: None,
            }
        }

        fn resolve(&self) -> Result<crate::engines::ResolvedExecutable, crate::errors::KeresError> {
            Err(crate::errors::KeresError::engine_runtime_unavailable(
                "mock engine has no runtime",
            ))
        }

        fn install(
            &self,
        ) -> Result<crate::engines::EngineInstallResult, crate::errors::KeresError> {
            Err(crate::errors::KeresError::engine_runtime_download_failed(
                "mock engine cannot be installed",
            ))
        }
    }
}
