//! Gecko automation capabilities.
//!
//! The Gecko provider exposes BiDi-based automation over a WebSocket endpoint.
//! The matrix is honest about what Gecko does *not* provide through the current
//! automation boundary (e.g. no extension control), and network control stays
//! `Unsupported` until Stage 8.

use crate::engines::core::capabilities::{
    CapabilitySupport, EngineCapabilities, CAP_COOKIES, CAP_DOWNLOADS, CAP_EVALUATION,
    CAP_EXTENSIONS, CAP_HEADLESS, CAP_INPUT, CAP_NAVIGATION, CAP_NETWORK_CONTROL, CAP_SCREENSHOTS,
    CAP_SNAPSHOTS, CAP_STORAGE, CAP_TABS, CAP_WINDOWS,
};
use crate::runtime::model::RuntimeCapabilities;

pub const GECKO_PROTOCOL: &str = "bidi";

/// The normalized Gecko capability matrix.
pub fn gecko_capability_matrix() -> EngineCapabilities {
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
    capabilities.push(
        CAP_EXTENSIONS,
        CapabilitySupport::Unsupported,
        Some("no WebDriver BiDi extension control yet"),
    );
    capabilities.push(CAP_HEADLESS, CapabilitySupport::Supported, None);
    capabilities.push(
        CAP_NETWORK_CONTROL,
        CapabilitySupport::Unsupported,
        Some("arrives in Stage 8"),
    );
    capabilities
}

/// The compact runtime snapshot projected from the capability matrix.
pub fn gecko_capabilities() -> RuntimeCapabilities {
    gecko_capability_matrix().runtime_snapshot(GECKO_PROTOCOL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gecko_reports_bidi_capabilities() {
        let caps = gecko_capabilities();
        assert_eq!(caps.protocol, GECKO_PROTOCOL);
        assert!(caps.automation);
        assert!(caps.screenshots);
        assert!(!caps.network_control);
    }

    #[test]
    fn gecko_matrix_is_honest_about_extensions_and_network() {
        let matrix = gecko_capability_matrix();
        assert_eq!(matrix.level(CAP_NAVIGATION), CapabilitySupport::Supported);
        assert_eq!(matrix.level(CAP_EXTENSIONS), CapabilitySupport::Unsupported);
        assert_eq!(
            matrix.level(CAP_NETWORK_CONTROL),
            CapabilitySupport::Unsupported
        );
    }
}
