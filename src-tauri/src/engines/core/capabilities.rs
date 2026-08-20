//! Normalized engine capability matrix (Stage 6).
//!
//! Capabilities describe what a provider *can* do once a runtime is running.
//! They are a promise, not proof. Keres never pretends that Chromium and Gecko
//! have identical capabilities: each engine reports its own matrix with an
//! explicit support level, and consumers must negotiate before relying on a
//! feature (see `architecture/ENGINE_ARCHITECTURE.md` §30-31).
//!
//! The runtime snapshot (`RuntimeCapabilities`) is derived from this matrix so
//! the Runtime layer and frontend keep a stable, minimal contract while the
//! engine layer carries the full capability model.

use serde::{Deserialize, Serialize};

use crate::runtime::model::RuntimeCapabilities;

/// Stable capability identifiers. These are the negotiation keys future
/// automation and session layers will use; they are documented in
/// `architecture/ENGINE_ARCHITECTURE.md` §30.
pub const CAP_NAVIGATION: &str = "navigation";
pub const CAP_TABS: &str = "tabs";
pub const CAP_WINDOWS: &str = "windows";
pub const CAP_INPUT: &str = "input";
pub const CAP_SCREENSHOTS: &str = "screenshots";
pub const CAP_SNAPSHOTS: &str = "snapshots";
pub const CAP_EVALUATION: &str = "evaluation";
pub const CAP_DOWNLOADS: &str = "downloads";
pub const CAP_COOKIES: &str = "cookies";
pub const CAP_STORAGE: &str = "storage";
pub const CAP_EXTENSIONS: &str = "extensions";
pub const CAP_HEADLESS: &str = "headless";
pub const CAP_NETWORK_CONTROL: &str = "network_control";

// Network capabilities (Stage 8). Granular per-protocol levels so consumers
// can negotiate what a profile may use without assuming every engine handles
// every proxy form identically. `network.proxy_auth` is the honest per-engine
// answer for username/password proxies.
pub const CAP_NETWORK_PROXY_HTTP: &str = "network.proxy_http";
pub const CAP_NETWORK_PROXY_HTTPS: &str = "network.proxy_https";
pub const CAP_NETWORK_PROXY_SOCKS5: &str = "network.proxy_socks5";
pub const CAP_NETWORK_PROXY_AUTH: &str = "network.proxy_auth";

// Fingerprint/environment capabilities (Stage 7). These describe what an
// engine can *honestly* represent from an `EnvironmentManifest` at launch:
// identity, locale, timezone, display, and the surfaces that need engine-level
// control (canvas, graphics, fonts, audio).
pub const CAP_FINGERPRINT_BROWSER_IDENTITY: &str = "fingerprint.browser_identity";
pub const CAP_FINGERPRINT_LOCALE: &str = "fingerprint.locale";
pub const CAP_FINGERPRINT_TIMEZONE: &str = "fingerprint.timezone";
pub const CAP_FINGERPRINT_DISPLAY: &str = "fingerprint.display";
pub const CAP_FINGERPRINT_GRAPHICS: &str = "fingerprint.graphics";
pub const CAP_FINGERPRINT_CANVAS: &str = "fingerprint.canvas";
pub const CAP_FINGERPRINT_FONTS: &str = "fingerprint.fonts";
pub const CAP_FINGERPRINT_AUDIO: &str = "fingerprint.audio";
pub const CAP_FINGERPRINT_MEDIA: &str = "fingerprint.media";
pub const CAP_FINGERPRINT_BEHAVIOR: &str = "fingerprint.behavior";

/// How a capability is provided by an engine. `Partial` and `VersionDependent`
/// are used only when the honest answer is not a clean yes/no.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CapabilitySupport {
    Supported,
    Unsupported,
    Partial,
    VersionDependent,
}

/// One entry in the capability matrix. `note` is a human-readable
/// qualification (e.g. "requires headless") when the level is not `Supported`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityReport {
    pub name: String,
    pub support: CapabilitySupport,
    pub note: Option<String>,
}

/// The full capability matrix for one engine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub capabilities: Vec<CapabilityReport>,
}

impl EngineCapabilities {
    #[allow(dead_code)] // convenience builder; matrices use `push`
    pub fn report(name: impl Into<String>, support: CapabilitySupport) -> Self {
        Self {
            capabilities: vec![CapabilityReport {
                name: name.into(),
                support,
                note: None,
            }],
        }
    }

    pub fn push(
        &mut self,
        name: impl Into<String>,
        support: CapabilitySupport,
        note: Option<&str>,
    ) {
        self.capabilities.push(CapabilityReport {
            name: name.into(),
            support,
            note: note.map(str::to_string),
        });
    }

    /// Support level for a capability; unknown capabilities are `Unsupported`.
    pub fn level(&self, name: &str) -> CapabilitySupport {
        self.capabilities
            .iter()
            .find(|capability| capability.name == name)
            .map(|capability| capability.support)
            .unwrap_or(CapabilitySupport::Unsupported)
    }

    /// Projects the matrix onto the compact runtime snapshot contract. The
    /// `protocol` string comes from the engine (e.g. `cdp`/`bidi`).
    pub fn runtime_snapshot(&self, protocol: &str) -> RuntimeCapabilities {
        RuntimeCapabilities {
            automation: self.level(CAP_NAVIGATION) != CapabilitySupport::Unsupported
                && self.level(CAP_EVALUATION) != CapabilitySupport::Unsupported,
            screenshots: self.level(CAP_SCREENSHOTS) == CapabilitySupport::Supported,
            snapshots: self.level(CAP_SNAPSHOTS) == CapabilitySupport::Supported,
            javascript: self.level(CAP_EVALUATION) != CapabilitySupport::Unsupported,
            downloads: self.level(CAP_DOWNLOADS) == CapabilitySupport::Supported,
            network_control: self.level(CAP_NETWORK_CONTROL) == CapabilitySupport::Supported,
            protocol: protocol.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix() -> EngineCapabilities {
        let mut capabilities = EngineCapabilities::default();
        capabilities.push(CAP_NAVIGATION, CapabilitySupport::Supported, None);
        capabilities.push(CAP_EVALUATION, CapabilitySupport::Supported, None);
        capabilities.push(CAP_SCREENSHOTS, CapabilitySupport::Supported, None);
        capabilities.push(
            CAP_NETWORK_CONTROL,
            CapabilitySupport::Unsupported,
            Some("arrives in Stage 8"),
        );
        capabilities
    }

    #[test]
    fn unknown_capability_is_unsupported() {
        let capabilities = EngineCapabilities::default();
        assert_eq!(
            capabilities.level("does-not-exist"),
            CapabilitySupport::Unsupported
        );
    }

    #[test]
    fn runtime_snapshot_projects_supported_flags() {
        let snapshot = matrix().runtime_snapshot("cdp");
        assert!(snapshot.automation);
        assert!(snapshot.screenshots);
        assert!(snapshot.javascript);
        assert!(!snapshot.network_control);
        assert_eq!(snapshot.protocol, "cdp");
    }

    #[test]
    fn runtime_snapshot_disables_automation_without_navigation() {
        let mut capabilities = EngineCapabilities::default();
        capabilities.push(CAP_NAVIGATION, CapabilitySupport::Unsupported, None);
        capabilities.push(CAP_EVALUATION, CapabilitySupport::Supported, None);
        let snapshot = capabilities.runtime_snapshot("bidi");
        assert!(!snapshot.automation);
    }

    #[test]
    fn serializes_with_expected_field_names() {
        let json = serde_json::to_value(matrix()).unwrap();
        assert_eq!(
            json["capabilities"][0]["name"],
            serde_json::Value::String(CAP_NAVIGATION.to_string())
        );
        assert_eq!(json["capabilities"][0]["support"], "supported");
        assert_eq!(json["capabilities"][3]["note"], "arrives in Stage 8");
    }

    #[test]
    fn capability_support_serializes_lowercase() {
        assert_eq!(
            serde_json::to_string(&CapabilitySupport::VersionDependent).unwrap(),
            "\"versiondependent\""
        );
    }
}
