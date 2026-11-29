//! Access presets (Stage 11).
//!
//! A preset is a *user choice* — made once in Settings — that Keres translates
//! into granular permissions («choose, don't configure», AGENTS.md §3.1).
//! Connecting clients cannot select their own preset: a client able to grant
//! itself privileges would defeat the boundary entirely.

use crate::config::McpAccessPreset;
use crate::session::model::SessionPermissions;

/// Tool exposure tiers (docs/protocols/MCP.md §23). Ordered by sensitivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    /// Observation only: list state, snapshot, screenshot, read page info.
    Safe,
    /// Browser interaction: navigate, click, fill, type, open/close sessions.
    Standard,
    /// Privileged browser data and code execution: evaluate, cookies, storage.
    Advanced,
    /// Profile lifecycle control: launch/stop browser processes directly.
    Privileged,
}

/// The highest tool tier a connection may invoke under `preset`.
pub fn max_tool_tier(preset: McpAccessPreset) -> ToolTier {
    match preset {
        McpAccessPreset::ObserveOnly => ToolTier::Safe,
        McpAccessPreset::BrowseAndInteract => ToolTier::Standard,
        McpAccessPreset::FullyAutomate => ToolTier::Privileged,
    }
}

/// Whether a tool of `tier` may be exposed to a connection with `preset`.
pub fn allows_tier(preset: McpAccessPreset, tier: ToolTier) -> bool {
    tier <= max_tool_tier(preset)
}

/// The session permissions granted to MCP-created sessions under `preset`.
///
/// These override the [`crate::session::model::SessionOwner::ApiClient`]
/// defaults (observation-only) because the user explicitly chose the preset.
/// Every escalation below is user-authorized policy, never silent
/// (AGENTS.md §19; recorded in ADR-011).
pub fn session_permissions(preset: McpAccessPreset) -> SessionPermissions {
    // Observation baseline shared by every preset: read session/page state,
    // capture snapshots and screenshots, and passively observe network
    // metadata. Everything beyond observation is granted per tier below.
    let mut permissions = SessionPermissions {
        session_read: true,
        session_control: false,
        page_list: true,
        page_create: false,
        page_close: false,
        automation_navigate: false,
        automation_input: false,
        automation_screenshot: true,
        automation_snapshot: true,
        automation_evaluate: false,
        automation_cookies: false,
        automation_storage: false,
        automation_downloads: false,
        automation_network_observe: true,
        automation_network_body: false,
        automation_file_upload: false,
        automation_network_intercept: false,
    };
    match preset {
        McpAccessPreset::ObserveOnly => {}
        McpAccessPreset::BrowseAndInteract => {
            permissions.session_control = true;
            permissions.page_create = true;
            permissions.page_close = true;
            permissions.automation_navigate = true;
            permissions.automation_input = true;
            permissions.automation_screenshot = true;
        }
        McpAccessPreset::FullyAutomate => {
            return SessionPermissions::full();
        }
    }
    permissions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::model::SessionPermission;

    #[test]
    fn observe_only_is_safe_tier_and_observation_permissions() {
        let preset = McpAccessPreset::ObserveOnly;
        assert!(allows_tier(preset, ToolTier::Safe));
        assert!(!allows_tier(preset, ToolTier::Standard));
        let permissions = session_permissions(preset);
        assert!(permissions.allows(SessionPermission::AutomationSnapshot));
        assert!(permissions.allows(SessionPermission::AutomationScreenshot));
        assert!(!permissions.allows(SessionPermission::AutomationNavigate));
        assert!(!permissions.allows(SessionPermission::AutomationEvaluate));
        assert!(!permissions.allows(SessionPermission::AutomationCookies));
    }

    #[test]
    fn browse_and_interact_adds_navigation_and_input_but_not_privileged_data() {
        let preset = McpAccessPreset::BrowseAndInteract;
        assert!(allows_tier(preset, ToolTier::Standard));
        assert!(!allows_tier(preset, ToolTier::Advanced));
        let permissions = session_permissions(preset);
        assert!(permissions.allows(SessionPermission::AutomationNavigate));
        assert!(permissions.allows(SessionPermission::AutomationInput));
        assert!(permissions.allows(SessionPermission::SessionControl));
        assert!(!permissions.allows(SessionPermission::AutomationEvaluate));
        assert!(!permissions.allows(SessionPermission::AutomationCookies));
    }

    #[test]
    fn fully_automate_grants_everything() {
        let preset = McpAccessPreset::FullyAutomate;
        assert!(allows_tier(preset, ToolTier::Privileged));
        let permissions = session_permissions(preset);
        for permission in [
            SessionPermission::AutomationEvaluate,
            SessionPermission::AutomationCookies,
            SessionPermission::AutomationStorage,
            SessionPermission::AutomationNavigate,
            SessionPermission::AutomationInput,
        ] {
            assert!(permissions.allows(permission));
        }
    }

    #[test]
    fn tier_ordering_matches_sensitivity_documentation() {
        assert!(ToolTier::Safe < ToolTier::Standard);
        assert!(ToolTier::Standard < ToolTier::Advanced);
        assert!(ToolTier::Advanced < ToolTier::Privileged);
    }
}
