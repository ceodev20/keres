//! Gecko automation capabilities.
//!
//! The Gecko provider exposes BiDi-based automation over a WebSocket endpoint.
//! The matrix is honest about what Gecko does *not* provide through the current
//! automation boundary (e.g. no extension control). Network control is
//! `Supported` since Stage 8 via `network.proxy.*` preferences; proxy
//! *authentication* is `Supported` for credentialed SOCKS5 since the bridge
//! (a local credential-free listener performs RFC 1929 upstream), while
//! authenticated HTTP/HTTPS proxies remain unsupported because stock Gecko has
//! no reliable pref-based credential path.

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
    // Fingerprint capabilities (Stage 7): locale via `intl.locale.requested`
    // and the coherent Resist Fingerprinting toggle; the rest needs a patched
    // runtime. Gecko has no launch-time window-size or timezone override.
    capabilities.push(
        CAP_FINGERPRINT_BROWSER_IDENTITY,
        CapabilitySupport::Supported,
        Some("via intl.locale.requested / general.useragent.override when declared"),
    );
    capabilities.push(
        CAP_FINGERPRINT_LOCALE,
        CapabilitySupport::Supported,
        Some("via intl.locale.requested"),
    );
    capabilities.push(
        CAP_FINGERPRINT_TIMEZONE,
        CapabilitySupport::Partial,
        Some("system timezone; no launch override exists"),
    );
    capabilities.push(
        CAP_FINGERPRINT_DISPLAY,
        CapabilitySupport::Partial,
        Some("no launch window override"),
    );
    capabilities.push(
        CAP_FINGERPRINT_CANVAS,
        CapabilitySupport::Partial,
        Some("privacy.resistFingerprinting + fingerprintingProtection round/normalize coherently (private preset, FF 120+)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_FONTS,
        CapabilitySupport::Partial,
        Some("privacy.resistFingerprinting limits font enumeration"),
    );
    capabilities.push(
        CAP_FINGERPRINT_GRAPHICS,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level WebGL control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_AUDIO,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level audio control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_MEDIA,
        CapabilitySupport::Unsupported,
        Some("RFP does not disable navigator.mediaDevices"),
    );
    capabilities.push(
        CAP_FINGERPRINT_BEHAVIOR,
        CapabilitySupport::Unsupported,
        Some("WebDriver BiDi forces navigator.webdriver=true; stock Firefox cannot mask it"),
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
        assert!(caps.network_control);
    }

    #[test]
    fn gecko_matrix_is_honest_about_extensions_and_network() {
        let matrix = gecko_capability_matrix();
        assert_eq!(matrix.level(CAP_NAVIGATION), CapabilitySupport::Supported);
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
                "expected {key} to be supported by Gecko"
            );
        }
        assert_eq!(
            matrix.level(CAP_NETWORK_PROXY_AUTH),
            CapabilitySupport::Supported
        );
    }

    #[test]
    fn gecko_fingerprint_capabilities_are_honest() {
        let matrix = gecko_capability_matrix();
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_LOCALE),
            CapabilitySupport::Supported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_CANVAS),
            CapabilitySupport::Partial
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_GRAPHICS),
            CapabilitySupport::Unsupported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_AUDIO),
            CapabilitySupport::Unsupported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_MEDIA),
            CapabilitySupport::Unsupported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_BEHAVIOR),
            CapabilitySupport::Unsupported
        );
    }
}
