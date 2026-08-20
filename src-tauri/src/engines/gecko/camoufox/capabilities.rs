//! Camoufox automation and fingerprint capabilities (Stage 7A).
//!
//! Camoufox is a patched Gecko whose masking is applied at the C++ level, so
//! the fingerprint capabilities are the honest "supported" answers for the
//! surfaces the variant actually controls. The matrix is still a promise, not
//! proof — a capability is reported only when the runtime provides it.

use crate::engines::core::capabilities::{
    CapabilitySupport, EngineCapabilities, CAP_COOKIES, CAP_DOWNLOADS, CAP_EVALUATION,
    CAP_EXTENSIONS, CAP_FINGERPRINT_AUDIO, CAP_FINGERPRINT_BEHAVIOR,
    CAP_FINGERPRINT_BROWSER_IDENTITY, CAP_FINGERPRINT_CANVAS, CAP_FINGERPRINT_DISPLAY,
    CAP_FINGERPRINT_FONTS, CAP_FINGERPRINT_GRAPHICS, CAP_FINGERPRINT_LOCALE, CAP_FINGERPRINT_MEDIA,
    CAP_FINGERPRINT_TIMEZONE, CAP_HEADLESS, CAP_INPUT, CAP_NAVIGATION, CAP_NETWORK_CONTROL,
    CAP_NETWORK_PROXY_AUTH, CAP_NETWORK_PROXY_HTTP, CAP_NETWORK_PROXY_HTTPS,
    CAP_NETWORK_PROXY_SOCKS5, CAP_SCREENSHOTS, CAP_SNAPSHOTS, CAP_STORAGE, CAP_TABS, CAP_WINDOWS,
};
use crate::runtime::model::RuntimeCapabilities;

pub const CAMOUFOX_PROTOCOL: &str = "bidi";

/// The normalized Camoufox capability matrix.
pub fn camoufox_capability_matrix() -> EngineCapabilities {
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
        Some("no extension control through the automation boundary"),
    );
    capabilities.push(CAP_HEADLESS, CapabilitySupport::Supported, None);
    capabilities.push(
        CAP_NETWORK_CONTROL,
        CapabilitySupport::Supported,
        Some("via network.proxy.* user.js preferences"),
    );
    capabilities.push(CAP_NETWORK_PROXY_HTTP, CapabilitySupport::Supported, None);
    capabilities.push(CAP_NETWORK_PROXY_HTTPS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_NETWORK_PROXY_SOCKS5, CapabilitySupport::Supported, None);
    capabilities.push(
        CAP_NETWORK_PROXY_AUTH,
        CapabilitySupport::Supported,
        Some(
            "credentialed SOCKS5 via a local bridge; authenticated HTTP/HTTPS proxies are refused",
        ),
    );
    // Fingerprint capabilities (Stage 7A): masking is applied at the C++
    // layer and driven by the `CAMOU_CONFIG` document, so the surfaces
    // Camoufox controls are reported as Supported. Behavior disclosure is the
    // deliberate exception: Camoufox always presents `navigator.webdriver =
    // false`, so an automation preset that wants honest disclosure cannot be
    // represented.
    capabilities.push(
        CAP_FINGERPRINT_BROWSER_IDENTITY,
        CapabilitySupport::Supported,
        Some("masked navigator/UA at the C++ layer"),
    );
    capabilities.push(
        CAP_FINGERPRINT_LOCALE,
        CapabilitySupport::Supported,
        Some("locale:language / locale:region / navigator.languages"),
    );
    capabilities.push(
        CAP_FINGERPRINT_TIMEZONE,
        CapabilitySupport::Supported,
        Some("timezone via CAMOU_CONFIG"),
    );
    capabilities.push(
        CAP_FINGERPRINT_DISPLAY,
        CapabilitySupport::Supported,
        Some("screen.* via CAMOU_CONFIG"),
    );
    capabilities.push(
        CAP_FINGERPRINT_CANVAS,
        CapabilitySupport::Supported,
        Some("built-in Resist Fingerprinting canvas masking"),
    );
    capabilities.push(
        CAP_FINGERPRINT_FONTS,
        CapabilitySupport::Supported,
        Some("fonts via CAMOU_CONFIG"),
    );
    capabilities.push(
        CAP_FINGERPRINT_GRAPHICS,
        CapabilitySupport::Supported,
        Some("webGl:renderer / webGl:vendor via CAMOU_CONFIG"),
    );
    capabilities.push(
        CAP_FINGERPRINT_AUDIO,
        CapabilitySupport::Supported,
        Some("AudioContext spoofing at the C++ layer"),
    );
    capabilities.push(
        CAP_FINGERPRINT_MEDIA,
        CapabilitySupport::Supported,
        Some("mediaDevices count spoofing via CAMOU_CONFIG"),
    );
    capabilities.push(
        CAP_FINGERPRINT_BEHAVIOR,
        CapabilitySupport::Unsupported,
        Some("navigator.webdriver is always false; honest disclosure is not representable"),
    );
    capabilities
}

/// The compact runtime snapshot projected from the capability matrix.
pub fn camoufox_capabilities() -> RuntimeCapabilities {
    camoufox_capability_matrix().runtime_snapshot(CAMOUFOX_PROTOCOL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camoufox_reports_bidi_capabilities() {
        let caps = camoufox_capabilities();
        assert_eq!(caps.protocol, CAMOUFOX_PROTOCOL);
        assert!(caps.automation);
        assert!(caps.screenshots);
        assert!(caps.network_control);
    }

    #[test]
    fn camoufox_fingerprint_capabilities_are_honest() {
        let matrix = camoufox_capability_matrix();
        for key in [
            CAP_FINGERPRINT_BROWSER_IDENTITY,
            CAP_FINGERPRINT_LOCALE,
            CAP_FINGERPRINT_TIMEZONE,
            CAP_FINGERPRINT_DISPLAY,
            CAP_FINGERPRINT_CANVAS,
            CAP_FINGERPRINT_FONTS,
            CAP_FINGERPRINT_GRAPHICS,
            CAP_FINGERPRINT_AUDIO,
            CAP_FINGERPRINT_MEDIA,
        ] {
            assert_eq!(
                matrix.level(key),
                CapabilitySupport::Supported,
                "{key} should be supported by Camoufox"
            );
        }
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_BEHAVIOR),
            CapabilitySupport::Unsupported
        );
    }

    #[test]
    fn camoufox_matrix_is_honest_about_network_and_extensions() {
        let matrix = camoufox_capability_matrix();
        assert_eq!(matrix.level(CAP_EXTENSIONS), CapabilitySupport::Unsupported);
        assert_eq!(
            matrix.level(CAP_NETWORK_CONTROL),
            CapabilitySupport::Supported
        );
        for key in [
            CAP_NETWORK_PROXY_HTTP,
            CAP_NETWORK_PROXY_HTTPS,
            CAP_NETWORK_PROXY_SOCKS5,
        ] {
            assert_eq!(
                matrix.level(key),
                CapabilitySupport::Supported,
                "expected {key} to be supported by Camoufox"
            );
        }
        assert_eq!(
            matrix.level(CAP_NETWORK_PROXY_AUTH),
            CapabilitySupport::Supported
        );
    }
}
