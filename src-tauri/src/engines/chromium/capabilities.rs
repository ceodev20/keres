//! Chromium capability report.
//!
//! Capabilities are a promise, not proof: they describe what the provider *can*
//! do once a runtime is running. The matrix drives the compact runtime snapshot;
//! network control stays `Unsupported` until Stage 8 (proxy application) exists.

use crate::engines::core::capabilities::{
    CapabilitySupport, EngineCapabilities, CAP_COOKIES, CAP_DOWNLOADS, CAP_EVALUATION,
    CAP_EXTENSIONS, CAP_HEADLESS, CAP_INPUT, CAP_NAVIGATION, CAP_NETWORK_CONTROL, CAP_SCREENSHOTS,
    CAP_SNAPSHOTS, CAP_STORAGE, CAP_TABS, CAP_WINDOWS,
};
use crate::runtime::model::RuntimeCapabilities;

pub const CHROMIUM_PROTOCOL: &str = "cdp";

/// The normalized Chromium capability matrix.
pub fn chromium_capability_matrix() -> EngineCapabilities {
    let mut capabilities = EngineCapabilities::default();
    capabilities.push(CAP_NAVIGATION, CapabilitySupport::Supported, None);
    capabilities.push(CAP_TABS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_WINDOWS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_INPUT, CapabilitySupport::Supported, None);
    capabilities.push(CAP_SCREENSHOTS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_SNAPSHOTS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_EVALUATION, CapabilitySupport::Supported, None);
    capabilities.push(CAP_DOWNLOADS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_COOKIES, CapabilitySupport::Supported, None);
    capabilities.push(CAP_STORAGE, CapabilitySupport::Supported, None);
    capabilities.push(CAP_EXTENSIONS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_HEADLESS, CapabilitySupport::Supported, None);
    capabilities.push(
        CAP_NETWORK_CONTROL,
        CapabilitySupport::Unsupported,
        Some("arrives in Stage 8"),
    );
    capabilities
}

/// The compact runtime snapshot projected from the capability matrix.
pub fn chromium_capabilities() -> RuntimeCapabilities {
    chromium_capability_matrix().runtime_snapshot(CHROMIUM_PROTOCOL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_reports_cdp_capabilities() {
        let caps = chromium_capabilities();
        assert!(caps.automation);
        assert!(caps.screenshots);
        assert!(caps.snapshots);
        assert!(caps.javascript);
        assert!(caps.downloads);
        assert!(!caps.network_control);
        assert_eq!(caps.protocol, CHROMIUM_PROTOCOL);
    }

    #[test]
    fn chromium_matrix_covers_the_negotiation_keys() {
        let matrix = chromium_capability_matrix();
        for key in [
            CAP_NAVIGATION,
            CAP_TABS,
            CAP_WINDOWS,
            CAP_INPUT,
            CAP_SCREENSHOTS,
            CAP_SNAPSHOTS,
            CAP_EVALUATION,
            CAP_DOWNLOADS,
            CAP_COOKIES,
            CAP_STORAGE,
            CAP_EXTENSIONS,
            CAP_HEADLESS,
        ] {
            assert_eq!(
                matrix.level(key),
                CapabilitySupport::Supported,
                "expected {key} to be supported by Chromium"
            );
        }
        assert_eq!(
            matrix.level(CAP_NETWORK_CONTROL),
            CapabilitySupport::Unsupported
        );
    }
}
