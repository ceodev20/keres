//! Automation capability matrix (Stage 10).
//!
//! Like the engine capability matrix, these describe what the automation layer
//! can honestly do per engine over its protocol. They are a promise, not proof:
//! capabilities are only claimed when the implementation and (where applicable)
//! the live gate have exercised the path. Gecko and Camoufox share the BiDi
//! adapter (ADR-007) but keep their own rows because behavior can diverge.

use serde::{Deserialize, Serialize};

use crate::runtime::model::Engine;

/// Feature keys for automation capabilities. Consumers check these before
/// attempting advanced operations (network interception, downloads, ...).
pub const AUT_CAP_NAVIGATION: &str = "automation.navigation";
pub const AUT_CAP_LOCATORS: &str = "automation.locators";
pub const AUT_CAP_INPUT: &str = "automation.input";
pub const AUT_CAP_KEYBOARD: &str = "automation.keyboard";
pub const AUT_CAP_MOUSE: &str = "automation.mouse";
pub const AUT_CAP_WAITS: &str = "automation.waits";
pub const AUT_CAP_SNAPSHOTS: &str = "automation.snapshots";
pub const AUT_CAP_SCREENSHOTS: &str = "automation.screenshots";
pub const AUT_CAP_EVALUATION: &str = "automation.evaluation";
pub const AUT_CAP_COOKIES: &str = "automation.cookies";
pub const AUT_CAP_STORAGE: &str = "automation.storage";
pub const AUT_CAP_FRAMES: &str = "automation.frames";
pub const AUT_CAP_DIALOGS: &str = "automation.dialogs";
pub const AUT_CAP_DOWNLOADS: &str = "automation.downloads";
pub const AUT_CAP_NETWORK_OBSERVE: &str = "automation.network_observe";
pub const AUT_CAP_NETWORK_BODY: &str = "automation.network_body";
pub const AUT_CAP_NETWORK_INTERCEPT: &str = "automation.network_intercept";
pub const AUT_CAP_FILE_UPLOAD: &str = "automation.file_upload";
pub const AUT_CAP_BATCH: &str = "automation.batch";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AutomationSupport {
    Supported,
    Unsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationCapabilityReport {
    pub name: String,
    pub support: AutomationSupport,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationCapabilities {
    pub engine: Engine,
    pub protocol: String,
    pub capabilities: Vec<AutomationCapabilityReport>,
}

impl AutomationCapabilities {
    /// The honest per-engine automation matrix for Stage 10.
    ///
    /// Chromium implements everything through per-target CDP sessions.
    /// Gecko and Camoufox share the BiDi adapter; the rows claim only what the
    /// BiDi contract exercised by this adapter supports (network observation,
    /// interception, and download tracking stay `Unsupported` until a stable
    /// BiDi contract is validated — including against Camoufox, ADR-007).
    pub fn for_engine(engine: Engine) -> Self {
        let mut capabilities = Vec::new();
        macro_rules! claim {
            ($key:expr, $support:expr, $note:expr) => {
                capabilities.push(AutomationCapabilityReport {
                    name: $key.to_string(),
                    support: $support,
                    note: $note.map(str::to_string),
                });
            };
        }
        match engine {
            Engine::Chromium => {
                claim!(AUT_CAP_NAVIGATION, AutomationSupport::Supported, None);
                claim!(AUT_CAP_LOCATORS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_INPUT, AutomationSupport::Supported, None);
                claim!(AUT_CAP_KEYBOARD, AutomationSupport::Supported, None);
                claim!(AUT_CAP_MOUSE, AutomationSupport::Supported, None);
                claim!(AUT_CAP_WAITS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_SNAPSHOTS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_SCREENSHOTS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_EVALUATION, AutomationSupport::Supported, None);
                claim!(AUT_CAP_COOKIES, AutomationSupport::Supported, None);
                claim!(AUT_CAP_STORAGE, AutomationSupport::Supported, None);
                claim!(AUT_CAP_FRAMES, AutomationSupport::Supported, None);
                claim!(AUT_CAP_DIALOGS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_DOWNLOADS, AutomationSupport::Unsupported, Some("download tracking requires the browser-level Fetch/Browser domain; deferred to a later stage"));
                claim!(AUT_CAP_NETWORK_OBSERVE, AutomationSupport::Supported, None);
                claim!(
                    AUT_CAP_NETWORK_BODY,
                    AutomationSupport::Supported,
                    Some("opt-in response-body capture via Network.getResponseBody; never logged or persisted")
                );
                claim!(
                    AUT_CAP_NETWORK_INTERCEPT,
                    AutomationSupport::Supported,
                    Some("declarative routes (abort/fulfill) via the CDP Fetch domain; per-request callbacks are not part of the contract")
                );
                claim!(AUT_CAP_FILE_UPLOAD, AutomationSupport::Supported, None);
                claim!(AUT_CAP_BATCH, AutomationSupport::Supported, None);
            }
            Engine::Gecko | Engine::Camoufox => {
                claim!(AUT_CAP_NAVIGATION, AutomationSupport::Supported, None);
                claim!(AUT_CAP_LOCATORS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_INPUT, AutomationSupport::Supported, None);
                claim!(AUT_CAP_KEYBOARD, AutomationSupport::Supported, None);
                claim!(AUT_CAP_MOUSE, AutomationSupport::Supported, None);
                claim!(AUT_CAP_WAITS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_SNAPSHOTS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_SCREENSHOTS, AutomationSupport::Supported, None);
                claim!(AUT_CAP_EVALUATION, AutomationSupport::Supported, None);
                claim!(AUT_CAP_COOKIES, AutomationSupport::Supported, None);
                claim!(AUT_CAP_STORAGE, AutomationSupport::Supported, None);
                claim!(AUT_CAP_FRAMES, AutomationSupport::Supported, None);
                claim!(AUT_CAP_DIALOGS, AutomationSupport::Supported, None);
                claim!(
                    AUT_CAP_DOWNLOADS,
                    AutomationSupport::Unsupported,
                    Some("download tracking requires a stable BiDi download contract; deferred")
                );
                claim!(
                    AUT_CAP_NETWORK_OBSERVE,
                    AutomationSupport::Unsupported,
                    Some("BiDi network observation is not exercised by this stage's contract")
                );
                claim!(
                    AUT_CAP_NETWORK_BODY,
                    AutomationSupport::Unsupported,
                    Some("BiDi response-body capture is not validated yet")
                );
                claim!(
                    AUT_CAP_NETWORK_INTERCEPT,
                    AutomationSupport::Unsupported,
                    Some("BiDi network interception is implemented behind this gate and stays disabled until validated live against Gecko and Camoufox")
                );
                claim!(
                    AUT_CAP_FILE_UPLOAD,
                    AutomationSupport::Unsupported,
                    Some("BiDi input.setFiles is implemented behind this gate and stays disabled until validated live")
                );
                claim!(AUT_CAP_BATCH, AutomationSupport::Supported, None);
            }
        }
        let protocol = match engine {
            Engine::Chromium => "cdp",
            Engine::Gecko | Engine::Camoufox => "bidi",
        };
        Self {
            engine,
            protocol: protocol.to_string(),
            capabilities,
        }
    }

    pub fn supports(&self, key: &str) -> bool {
        self.capabilities
            .iter()
            .find(|capability| capability.name == key)
            .map(|capability| capability.support == AutomationSupport::Supported)
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_supports_core_and_network_observation() {
        let caps = AutomationCapabilities::for_engine(Engine::Chromium);
        assert!(caps.supports(AUT_CAP_NAVIGATION));
        assert!(caps.supports(AUT_CAP_EVALUATION));
        assert!(caps.supports(AUT_CAP_NETWORK_OBSERVE));
        // Stage 12B: declarative interception and file upload ship for Chromium.
        assert!(caps.supports(AUT_CAP_NETWORK_INTERCEPT));
        assert!(caps.supports(AUT_CAP_FILE_UPLOAD));
        assert_eq!(caps.protocol, "cdp");
    }

    #[test]
    fn gecko_and_camoufox_share_honest_bidi_matrix() {
        for engine in [Engine::Gecko, Engine::Camoufox] {
            let caps = AutomationCapabilities::for_engine(engine);
            assert!(caps.supports(AUT_CAP_NAVIGATION));
            assert!(caps.supports(AUT_CAP_INPUT));
            assert!(!caps.supports(AUT_CAP_NETWORK_OBSERVE));
            assert!(!caps.supports(AUT_CAP_NETWORK_INTERCEPT));
            assert_eq!(caps.protocol, "bidi");
        }
    }

    #[test]
    fn capabilities_serialize_with_engine() {
        let caps = AutomationCapabilities::for_engine(Engine::Camoufox);
        let json = serde_json::to_value(&caps).unwrap();
        assert_eq!(json["engine"], "camoufox");
        assert!(json["capabilities"].is_array());
    }
}
