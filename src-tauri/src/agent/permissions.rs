//! Agent permission presets (Stage 19).
//!
//! Agents inherit exactly the access-preset vocabulary users already chose
//! for MCP (ADR-019 D3): Observe only / Browse & interact / Fully automate.
//! The mapping below deliberately DELEGATES to [`crate::mcp::preset::
//! session_permissions`] instead of maintaining its own matrix — there is
//! one permission vocabulary in Keres, not two. A pinned test keeps the two
//! surfaces honest if either ever changes.

use crate::config::McpAccessPreset;
use crate::session::model::SessionPermissions;

/// Session permissions for an agent-owned session under `preset`.
///
/// This override exists because `SessionOwner::Agent` defaults to
/// observation-only; the user's preset choice is explicit authorization
/// (AGENTS.md §19), identical to how MCP connections escalate.
pub fn session_permissions(preset: McpAccessPreset) -> SessionPermissions {
    crate::mcp::preset::session_permissions(preset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::model::SessionPermission;

    #[test]
    fn observe_only_agents_cannot_act() {
        let permissions = session_permissions(McpAccessPreset::ObserveOnly);
        assert!(permissions.allows(SessionPermission::AutomationSnapshot));
        assert!(!permissions.allows(SessionPermission::AutomationNavigate));
        assert!(!permissions.allows(SessionPermission::AutomationInput));
        assert!(!permissions.allows(SessionPermission::SessionControl));
    }

    #[test]
    fn browse_and_interact_agents_can_navigate_and_type_but_not_evaluate() {
        let permissions = session_permissions(McpAccessPreset::BrowseAndInteract);
        assert!(permissions.allows(SessionPermission::AutomationNavigate));
        assert!(permissions.allows(SessionPermission::AutomationInput));
        assert!(permissions.allows(SessionPermission::PageCreate));
        assert!(!permissions.allows(SessionPermission::AutomationEvaluate));
        assert!(!permissions.allows(SessionPermission::AutomationCookies));
    }

    #[test]
    fn fully_automate_grants_the_whole_surface() {
        let permissions = session_permissions(McpAccessPreset::FullyAutomate);
        for permission in [
            SessionPermission::SessionControl,
            SessionPermission::AutomationEvaluate,
            SessionPermission::AutomationCookies,
            SessionPermission::AutomationStorage,
        ] {
            assert!(permissions.allows(permission), "{permission:?} missing");
        }
    }
}
