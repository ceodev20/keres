//! Enterprise policy engine (Stage 18).
//!
//! Policies exist at the organization and workspace scopes. Lower scopes may
//! only ever be *more* restrictive than higher ones — a workspace can narrow
//! an organization's rules, never bypass them (stage18.md §18):
//!
//! ```text
//! Organization:  engines = {chromium, gecko}   maxRuntimes = 4
//! Workspace:     engines = {gecko}             maxRuntimes = None
//! Effective:     engines = {gecko}             maxRuntimes = 4
//! ```
//!
//! Enforced knobs this stage:
//! - `allowed_engines` — launch-time gate (resolved engine must be allowed)
//! - `max_concurrent_runtimes` — launch-time concurrency cap
//! - `pinned_settings` — managed settings that users cannot change
//!
//! Approval-required policies integrate with the human-in-the-loop
//! architecture (Stage 22) and are intentionally absent here.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;
use crate::runtime::model::Engine;

pub const POLICY_SCHEMA_VERSION: u32 = 1;

/// Policy values for one scope (organization or workspace). `None` always
/// means "not restricted at this scope" — restriction comes from `Some`.
/// An **empty** allow-list is legal and means "nothing is allowed": the most
/// restrictive choice available.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScopePolicy {
    /// When `Some`, only these engine variants may launch.
    pub allowed_engines: Option<Vec<Engine>>,
    /// When `Some`, at most this many browser runtimes may run at once.
    pub max_concurrent_runtimes: Option<u32>,
    /// Configuration paths (dot notation, e.g. `update.feedUrl`) that users
    /// may not change. Managed-settings pins.
    pub pinned_settings: Vec<String>,
}

/// The scope a policy applies to. Workspace policies must reference an
/// existing workspace id (validated by the manager).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicyLevel {
    Organization,
    Workspace,
}

/// The versioned policy document (`enterprise/policies.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PolicyDocument {
    pub schema_version: u32,
    pub organizations: std::collections::HashMap<String, ScopePolicy>,
    pub workspaces: std::collections::HashMap<String, ScopePolicy>,
}

impl Default for PolicyDocument {
    fn default() -> Self {
        Self::current()
    }
}

impl PolicyDocument {
    pub fn current() -> Self {
        Self {
            schema_version: POLICY_SCHEMA_VERSION,
            organizations: std::collections::HashMap::new(),
            workspaces: std::collections::HashMap::new(),
        }
    }

    pub fn organization_policy(&self, org_id: &str) -> ScopePolicy {
        self.organizations.get(org_id).cloned().unwrap_or_default()
    }

    pub fn workspace_policy(&self, workspace_id: &str) -> ScopePolicy {
        self.workspaces
            .get(workspace_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Merges the organization and workspace scopes into the effective
    /// policy using restrictive-wins semantics. The workspace scope may
    /// only tighten; it can never loosen the organization scope.
    pub fn effective(&self, org_id: &str, workspace_id: &str) -> EffectivePolicy {
        let org = self.organization_policy(org_id);
        let ws = self.workspace_policy(workspace_id);
        EffectivePolicy {
            allowed_engines: merge_allowed_engines(org.allowed_engines, ws.allowed_engines),
            max_concurrent_runtimes: match (org.max_concurrent_runtimes, ws.max_concurrent_runtimes)
            {
                (Some(a), Some(b)) => Some(a.min(b)),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            },
            pinned_settings: {
                let mut pins: BTreeSet<String> = BTreeSet::new();
                // Pins union across scopes: either scope may manage settings,
                // and removing a pin requires editing the scope that set it.
                pins.extend(org.pinned_settings);
                pins.extend(ws.pinned_settings);
                pins.into_iter().collect()
            },
        }
    }
}

fn merge_allowed_engines(org: Option<Vec<Engine>>, ws: Option<Vec<Engine>>) -> Option<Vec<Engine>> {
    // The engine universe is three variants; linear containment is clearer
    // than adding Ord to the shared Engine type.
    match (org, ws) {
        (None, None) => None,
        (Some(list), None) | (None, Some(list)) => Some(dedupe_engines(list)),
        (Some(org_list), Some(ws_list)) => {
            // Intersection: the workspace cannot re-enable what the
            // organization disabled (restrictive wins).
            Some(
                dedupe_engines(ws_list)
                    .into_iter()
                    .filter(|engine| org_list.contains(engine))
                    .collect(),
            )
        }
    }
}

/// Stable de-duplication so policy documents round-trip readably.
fn dedupe_engines(list: Vec<Engine>) -> Vec<Engine> {
    let mut seen: Vec<Engine> = Vec::with_capacity(list.len());
    for engine in list {
        if !seen.contains(&engine) {
            seen.push(engine);
        }
    }
    seen
}

/// The merged policy actually enforced for a resource in a workspace.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EffectivePolicy {
    /// `None` = every engine allowed. An empty vec = nothing is allowed.
    pub allowed_engines: Option<Vec<Engine>>,
    pub max_concurrent_runtimes: Option<u32>,
    pub pinned_settings: Vec<String>,
}

impl EffectivePolicy {
    pub fn engine_allowed(&self, engine: Engine) -> bool {
        match &self.allowed_engines {
            None => true,
            Some(list) => list.contains(&engine),
        }
    }

    /// Launch gate: the resolved engine must be allowed and the active
    /// runtime count must be under the cap. Produces structured, actionable
    /// errors — never infrastructure jargon (stage18.md §35).
    pub fn check_launch(&self, engine: Engine, active_runtimes: usize) -> Result<(), KeresError> {
        if !self.engine_allowed(engine) {
            return Err(KeresError::policy_violation(format!(
                "your organization's policy does not allow launching the {} browser",
                engine
            )));
        }
        if let Some(max) = self.max_concurrent_runtimes {
            if active_runtimes >= max as usize {
                return Err(KeresError::policy_violation(format!(
                    "you have reached your policy limit of {max} simultaneously running browsers"
                )));
            }
        }
        Ok(())
    }

    /// Whether changing a configuration path is blocked by a pin. A pin on
    /// a parent path (`update`) blocks every nested field
    /// (`update.feedUrl`); a pin on a leaf blocks exactly that leaf.
    pub fn pin_blocks(&self, config_path: &str) -> bool {
        self.pinned_settings
            .iter()
            .any(|pin| pin == config_path || config_path.starts_with(&format!("{pin}.")))
    }

    /// Lists every changed configuration leaf path between two serialized
    /// configs, flattened to dot notation. Used by the settings-pin check.
    pub fn changed_paths(old: &serde_json::Value, new: &serde_json::Value) -> Vec<String> {
        let mut changed = Vec::new();
        diff_leaves(old, new, &mut String::new(), &mut changed);
        changed.sort();
        changed.dedup();
        changed
    }
}

fn diff_leaves(
    old: &serde_json::Value,
    new: &serde_json::Value,
    prefix: &mut String,
    out: &mut Vec<String>,
) {
    match (old, new) {
        (serde_json::Value::Object(old_map), serde_json::Value::Object(new_map)) => {
            for (key, old_value) in old_map {
                let new_value = new_map.get(key);
                let saved_len = prefix.len();
                if !prefix.is_empty() {
                    prefix.push('.');
                }
                prefix.push_str(key);
                match new_value {
                    Some(new_value) => diff_leaves(old_value, new_value, prefix, out),
                    None => out.push(prefix.clone()),
                }
                prefix.truncate(saved_len);
            }
            for (key, new_value) in new_map {
                if !old_map.contains_key(key) {
                    let saved_len = prefix.len();
                    if !prefix.is_empty() {
                        prefix.push('.');
                    }
                    prefix.push_str(key);
                    diff_leaves(&serde_json::Value::Null, new_value, prefix, out);
                    prefix.truncate(saved_len);
                }
            }
        }
        _ => {
            if old != new {
                if prefix.is_empty() {
                    out.push("(root)".to_string());
                } else {
                    out.push(prefix.clone());
                }
            }
        }
    }
}

/// Validates user-supplied policy values before they are persisted.
pub fn validate_scope_policy(policy: &ScopePolicy) -> Result<(), KeresError> {
    if let Some(max) = policy.max_concurrent_runtimes {
        if max == 0 {
            return Err(KeresError::configuration(
                "maxConcurrentRuntimes must be at least 1",
            ));
        }
        if max > 10_000 {
            return Err(KeresError::configuration(
                "maxConcurrentRuntimes is unreasonably large (maximum 10000)",
            ));
        }
    }
    for pin in &policy.pinned_settings {
        validate_pin_path(pin)?;
    }
    Ok(())
}

fn validate_pin_path(pin: &str) -> Result<(), KeresError> {
    if pin.is_empty() {
        return Err(KeresError::configuration(
            "a settings pin must not be empty",
        ));
    }
    if pin.starts_with('.') || pin.ends_with('.') || pin.contains("..") {
        return Err(KeresError::configuration(format!(
            "invalid settings pin {pin:?}: empty path segments are not allowed"
        )));
    }
    if !pin
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        return Err(KeresError::configuration(format!(
            "invalid settings pin {pin:?}: use dot-separated field names"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::model::{PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID};
    use serde_json::json;

    fn doc(org: ScopePolicy, ws: ScopePolicy) -> PolicyDocument {
        let mut document = PolicyDocument::current();
        document
            .organizations
            .insert(PERSONAL_ORG_ID.to_string(), org);
        document
            .workspaces
            .insert(PERSONAL_WORKSPACE_ID.to_string(), ws);
        document
    }

    #[test]
    fn no_policies_mean_no_restrictions() {
        let effective = PolicyDocument::current().effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID);
        assert_eq!(effective, EffectivePolicy::default());
        assert!(effective.check_launch(Engine::Chromium, 0).is_ok());
        assert!(effective.check_launch(Engine::Camoufox, 99).is_ok());
        assert!(!effective.pin_blocks("anything.at.all"));
    }

    #[test]
    fn workspace_cannot_loosen_organization_engine_allowlist() {
        // stage18.md §18 worked example, expressed with engines.
        let document = doc(
            ScopePolicy {
                allowed_engines: Some(vec![Engine::Chromium]),
                ..Default::default()
            },
            ScopePolicy {
                allowed_engines: Some(vec![Engine::Chromium, Engine::Gecko]),
                ..Default::default()
            },
        );
        let effective = document.effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID);
        assert!(effective.engine_allowed(Engine::Chromium));
        // The workspace tried to enable Gecko; the organization said no.
        assert!(!effective.engine_allowed(Engine::Gecko));
        assert!(effective.check_launch(Engine::Gecko, 0).is_err());
    }

    #[test]
    fn workspace_can_narrow_but_not_raise_runtime_cap() {
        let document = doc(
            ScopePolicy {
                max_concurrent_runtimes: Some(2),
                ..Default::default()
            },
            ScopePolicy {
                max_concurrent_runtimes: Some(5),
                ..Default::default()
            },
        );
        let effective = document.effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID);
        assert_eq!(effective.max_concurrent_runtimes, Some(2));
    }

    #[test]
    fn workspace_only_scope_still_restricts() {
        let document = doc(
            ScopePolicy::default(),
            ScopePolicy {
                max_concurrent_runtimes: Some(1),
                ..Default::default()
            },
        );
        let effective = document.effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID);
        assert_eq!(effective.max_concurrent_runtimes, Some(1));
    }

    #[test]
    fn empty_allowlist_blocks_every_engine() {
        let effective = EffectivePolicy {
            allowed_engines: Some(Vec::new()),
            ..Default::default()
        };
        assert!(!effective.engine_allowed(Engine::Chromium));
        assert!(!effective.engine_allowed(Engine::Gecko));
        assert!(!effective.engine_allowed(Engine::Camoufox));
    }

    #[test]
    fn launch_gate_reports_concurrency_with_actionable_message() {
        let effective = EffectivePolicy {
            max_concurrent_runtimes: Some(1),
            ..Default::default()
        };
        assert!(effective.check_launch(Engine::Gecko, 0).is_ok());
        let error = effective.check_launch(Engine::Gecko, 1).unwrap_err();
        assert_eq!(error.code, "POLICY_VIOLATION");
        assert!(error.message.contains("policy limit of 1"));
    }

    #[test]
    fn launch_gate_names_the_disallowed_browser() {
        let effective = EffectivePolicy {
            allowed_engines: Some(vec![Engine::Chromium]),
            ..Default::default()
        };
        let error = effective.check_launch(Engine::Camoufox, 0).unwrap_err();
        assert_eq!(error.code, "POLICY_VIOLATION");
        assert!(error.message.contains("camoufox"));
    }

    #[test]
    fn parent_pin_blocks_nested_fields_and_leaf_pin_is_exact() {
        let effective = EffectivePolicy {
            pinned_settings: vec!["update".to_string(), "mcp.port".to_string()],
            ..Default::default()
        };
        assert!(effective.pin_blocks("update"));
        assert!(effective.pin_blocks("update.feedUrl"));
        assert!(effective.pin_blocks("mcp.port"));
        assert!(!effective.pin_blocks("mcp"));
        assert!(!effective.pin_blocks("mcp.defaultPreset"));
        assert!(!effective.pin_blocks("logging.level"));
    }

    #[test]
    fn changed_paths_detects_leaf_changes_removals_and_additions() {
        let old = json!({
            "application": { "theme": "system", "language": "en" },
            "update": { "feedUrl": "https://example.test/feed.json" },
            "mcp": { "port": 9378 }
        });
        let new = json!({
            "application": { "theme": "dark", "language": "en" },
            "update": {},
            "mcp": { "port": 9378, "enabled": false }
        });
        let changed = EffectivePolicy::changed_paths(&old, &new);
        assert_eq!(
            changed,
            vec![
                "application.theme".to_string(),
                "mcp.enabled".to_string(),
                "update.feedUrl".to_string(),
            ]
        );
    }

    #[test]
    fn identical_configs_produce_no_changed_paths() {
        let value = json!({ "a": { "b": 1 }, "c": [1, 2] });
        assert!(EffectivePolicy::changed_paths(&value, &value).is_empty());
    }

    #[test]
    fn array_values_compare_as_leaves() {
        let changed =
            EffectivePolicy::changed_paths(&json!({ "list": [1, 2] }), &json!({ "list": [1, 3] }));
        assert_eq!(changed, vec!["list".to_string()]);
    }

    #[test]
    fn scope_policy_validates_caps_and_pins() {
        assert!(validate_scope_policy(&ScopePolicy {
            max_concurrent_runtimes: Some(0),
            ..Default::default()
        })
        .is_err());
        assert!(validate_scope_policy(&ScopePolicy {
            max_concurrent_runtimes: Some(4),
            ..Default::default()
        })
        .is_ok());
        assert!(validate_scope_policy(&ScopePolicy {
            pinned_settings: vec!["update..feedUrl".to_string()],
            ..Default::default()
        })
        .is_err());
        assert!(validate_scope_policy(&ScopePolicy {
            pinned_settings: vec!["bad path!".to_string()],
            ..Default::default()
        })
        .is_err());
        assert!(validate_scope_policy(&ScopePolicy {
            pinned_settings: vec!["mcp.port".to_string()],
            ..Default::default()
        })
        .is_ok());
    }

    #[test]
    fn policy_document_serializes_with_camel_case_and_defaults_missing_fields() {
        let json = serde_json::json!({
            "schemaVersion": POLICY_SCHEMA_VERSION,
            "organizations": {
                "org_personal": { "allowedEngines": ["gecko"], "maxConcurrentRuntimes": 3 }
            },
            "workspaces": {}
        });
        let document: PolicyDocument = serde_json::from_value(json).unwrap();
        let org = document.organization_policy(PERSONAL_ORG_ID);
        assert_eq!(org.allowed_engines, Some(vec![Engine::Gecko]));
        assert_eq!(org.max_concurrent_runtimes, Some(3));
        assert!(org.pinned_settings.is_empty());
    }
}
