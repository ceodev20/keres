//! Chromium capability report.
//!
//! Capabilities are a promise, not proof: they describe what the provider *can*
//! do once a runtime is running. The matrix drives the compact runtime snapshot;
//! network control is `Supported` since Stage 8 (proxy applied via `--proxy-server=`).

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
        CapabilitySupport::Supported,
        Some("via --proxy-server when a proxy is configured"),
    );
    capabilities.push(CAP_NETWORK_PROXY_HTTP, CapabilitySupport::Supported, None);
    capabilities.push(CAP_NETWORK_PROXY_HTTPS, CapabilitySupport::Supported, None);
    capabilities.push(CAP_NETWORK_PROXY_SOCKS5, CapabilitySupport::Supported, None);
    capabilities.push(
        CAP_NETWORK_PROXY_AUTH,
        CapabilitySupport::Supported,
        Some("credentials embedded in --proxy-server"),
    );
    // Fingerprint capabilities (Stage 7): launch flags cover identity, locale,
    // timezone (POSIX), and window size; deeper surfaces need a patched runtime.
    capabilities.push(
        CAP_FINGERPRINT_BROWSER_IDENTITY,
        CapabilitySupport::Supported,
        Some("via --lang / --user-agent when declared"),
    );
    capabilities.push(
        CAP_FINGERPRINT_LOCALE,
        CapabilitySupport::Supported,
        Some("via --lang / --accept-lang"),
    );
    capabilities.push(
        CAP_FINGERPRINT_TIMEZONE,
        CapabilitySupport::Partial,
        Some("POSIX TZ env only; Windows reports the OS timezone"),
    );
    capabilities.push(
        CAP_FINGERPRINT_DISPLAY,
        CapabilitySupport::Partial,
        Some("window-size only; screen.* needs protocol/engine control"),
    );
    capabilities.push(
        CAP_FINGERPRINT_GRAPHICS,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level WebGL control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_CANVAS,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level canvas control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_FONTS,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level font enumeration control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_AUDIO,
        CapabilitySupport::Unsupported,
        Some("requires a patched runtime (engine-level audio control)"),
    );
    capabilities.push(
        CAP_FINGERPRINT_MEDIA,
        CapabilitySupport::Unsupported,
        Some("no launch-time control over navigator.mediaDevices"),
    );
    capabilities.push(
        CAP_FINGERPRINT_BEHAVIOR,
        CapabilitySupport::Unsupported,
        Some("automation disclosure retired (Stage 30): presenting navigator.webdriver=true needs --enable-automation, which forces a permanent testing infobar; stock Chromium presents false"),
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
        assert!(caps.network_control);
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
            CapabilitySupport::Supported
        );
        for key in [
            CAP_NETWORK_PROXY_HTTP,
            CAP_NETWORK_PROXY_HTTPS,
            CAP_NETWORK_PROXY_SOCKS5,
            CAP_NETWORK_PROXY_AUTH,
        ] {
            assert_eq!(
                matrix.level(key),
                CapabilitySupport::Supported,
                "expected {key} to be supported by Chromium"
            );
        }
    }

    #[test]
    fn chromium_fingerprint_capabilities_are_honest() {
        let matrix = chromium_capability_matrix();
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_BROWSER_IDENTITY),
            CapabilitySupport::Supported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_LOCALE),
            CapabilitySupport::Supported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_CANVAS),
            CapabilitySupport::Unsupported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_GRAPHICS),
            CapabilitySupport::Unsupported
        );
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_FONTS),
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
        // Stage 30: disclosure retired — no testing infobar may ever be
        // summoned, so behavior joins the unsupported surfaces.
        assert_eq!(
            matrix.level(CAP_FINGERPRINT_BEHAVIOR),
            CapabilitySupport::Unsupported
        );
    }
}
