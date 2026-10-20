//! Enterprise Foundation (Stage 18) — the organizational, ownership,
//! authorization, policy, and audit primitives underneath Keres.
//!
//! «Enterprise-grade underneath, simple on top.»
//!
//! Layering rules:
//! - This module sits beside the profile/session layers and is consumed by
//!   IPC commands and a narrow launch-gate seam; lower layers never depend
//!   on it.
//! - Personal by default: a fresh installation bootstraps an implicit
//!   personal organization + workspace, and ordinary users never see any
//!   enterprise surface.
//! - Fail closed: unresolved authorization or policy context denies.
//! - Model-only identity: one provisioned local user until Stage 32
//!   (authentication) plugs real identities into these same contracts.
//!
//! Documents live under `<data_dir>/enterprise/` (`org.json`,
//! `resources.json`, `policies.json`, `audit/*.jsonl`) — see `store.rs`.

pub mod audit;
pub mod authz;
pub mod manager;
pub mod model;
pub mod policy;
pub mod store;

pub use audit::{AuditPage, AuditQuery, AuditResult};
pub use authz::{Decision, Permission};
pub use manager::EnterpriseManager;
pub use model::{Actor, ResourceKind};

use std::sync::Arc;

use crate::errors::KeresError;

/// The launch-policy seam implemented by the enterprise layer and consumed
/// by the profile layer. Defined here so the profile module depends on a
/// tiny trait rather than on the enterprise stack (layering: lower layers
/// must not import higher ones).
pub trait LaunchPolicy: Send + Sync {
    /// Called before a runtime is created for a resolved engine. A refusal
    /// must be a structured policy error — launches are never silently
    /// rerouted or silently allowed.
    fn check_launch(
        &self,
        profile_id: &str,
        engine: crate::runtime::model::Engine,
    ) -> Result<(), KeresError>;
}

/// Production adapter: evaluates the effective organization/workspace
/// policy and the concurrent-runtime cap. Holds the runtime manager only to
/// count active runtimes.
pub struct EnterpriseLaunchGate {
    pub(crate) enterprise: Arc<EnterpriseManager>,
    pub(crate) active_runtimes: Arc<dyn Fn() -> usize + Send + Sync>,
}

impl LaunchPolicy for EnterpriseLaunchGate {
    fn check_launch(
        &self,
        _profile_id: &str,
        engine: crate::runtime::model::Engine,
    ) -> Result<(), KeresError> {
        self.enterprise
            .check_launch(engine, (self.active_runtimes)())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::model::{
        EnterpriseState, ResourceRegistry, PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID,
    };
    use crate::enterprise::policy::{PolicyDocument, PolicyLevel, ScopePolicy};
    use crate::enterprise::store::EnterpriseStore;
    use crate::runtime::model::Engine;

    fn personal_manager() -> EnterpriseManager {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        EnterpriseManager::in_memory(
            state,
            ResourceRegistry::default(),
            PolicyDocument::current(),
            test_store(),
        )
    }

    fn test_store() -> EnterpriseStore {
        let dir = tempfile::tempdir().unwrap();
        // Leak the tempdir for the process lifetime: in-memory managers only
        // write on mutation, and tests below avoid mutations that persist.
        let path = dir.path().to_path_buf();
        std::mem::forget(dir);
        EnterpriseStore::new(&path)
    }

    #[test]
    fn local_user_is_owner_in_personal_mode() {
        let manager = personal_manager();
        assert!(manager.is_personal_mode());
        assert!(manager
            .enforce_local(Permission::OrganizationManage, None)
            .is_ok());
        assert!(
            manager
                .enforce_local(
                    Permission::ProfileDelete,
                    Some((&ResourceKind::Profile, "p1"))
                )
                .is_err(),
            "unregistered resources fail closed even for the owner"
        );
    }

    #[test]
    fn registering_a_resource_lets_the_owner_act_on_it() {
        let manager = personal_manager();
        manager
            .register_resource(ResourceKind::Profile, "profile_x")
            .unwrap();
        assert!(manager
            .enforce_local(
                Permission::ProfileLaunch,
                Some((&ResourceKind::Profile, "profile_x"))
            )
            .is_ok());
        manager
            .remove_resource(ResourceKind::Profile, "profile_x")
            .unwrap();
        assert!(manager
            .enforce_local(
                Permission::ProfileLaunch,
                Some((&ResourceKind::Profile, "profile_x"))
            )
            .is_err());
    }

    #[test]
    fn adopt_tasks_heals_unregistered_tasks_without_touching_existing_ones() {
        let manager = personal_manager();
        // A ghost: on disk (listed) but unknown to the guard — every
        // guarded operation denies with "does not exist".
        assert!(manager
            .enforce_local(
                Permission::TaskDelete,
                Some((&ResourceKind::Task, "ghost_1"))
            )
            .is_err());
        manager
            .adopt_tasks(&["ghost_1".to_string(), "ghost_2".to_string()])
            .unwrap();
        assert!(manager
            .enforce_local(
                Permission::TaskDelete,
                Some((&ResourceKind::Task, "ghost_1"))
            )
            .is_ok());
        assert!(manager
            .enforce_local(
                Permission::TaskUpdate,
                Some((&ResourceKind::Task, "ghost_2"))
            )
            .is_ok());
        // Second adoption is a no-op, and genuinely foreign ids still deny.
        manager.adopt_tasks(&["ghost_1".to_string()]).unwrap();
        assert!(manager
            .enforce_local(
                Permission::TaskDelete,
                Some((&ResourceKind::Task, "stranger"))
            )
            .is_err());
    }

    #[test]
    fn guarded_records_denied_failed_and_allowed_outcomes() {
        let manager = personal_manager();
        // Denied before the operation runs.
        let outcome = manager.guarded(
            "test.action",
            Permission::ProfileDelete,
            Some(ResourceKind::Profile),
            Some("ghost"),
            || Ok::<_, KeresError>(()),
        );
        assert!(outcome.is_err());

        manager
            .register_resource(ResourceKind::Profile, "profile_ok")
            .unwrap();
        // Failed operation records Failed.
        let outcome: Result<i32, KeresError> = manager.guarded(
            "test.action",
            Permission::ProfileUpdate,
            Some(ResourceKind::Profile),
            Some("profile_ok"),
            || Err(KeresError::configuration("boom")),
        );
        assert!(outcome.is_err());
        // Allowed operation passes through.
        let outcome: Result<i32, KeresError> = manager.guarded(
            "test.action",
            Permission::ProfileUpdate,
            Some(ResourceKind::Profile),
            Some("profile_ok"),
            || Ok(42),
        );
        assert_eq!(outcome.unwrap(), 42);

        let page = manager.query_audit(&AuditQuery::default()).unwrap();
        let results: Vec<AuditResult> = page.events.iter().map(|event| event.result).collect();
        assert_eq!(
            results,
            vec![
                AuditResult::Allowed,
                AuditResult::Failed,
                AuditResult::Denied
            ]
        );
    }

    #[test]
    fn launch_gate_blocks_disallowed_engines_and_caps_concurrency() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        let mut policies = PolicyDocument::current();
        policies.organizations.insert(
            PERSONAL_ORG_ID.to_string(),
            ScopePolicy {
                allowed_engines: Some(vec![Engine::Chromium]),
                max_concurrent_runtimes: Some(1),
                ..Default::default()
            },
        );
        let manager = EnterpriseManager::in_memory(
            state,
            ResourceRegistry::default(),
            policies,
            test_store(),
        );

        let gate = EnterpriseLaunchGate {
            enterprise: Arc::new(EnterpriseManager::in_memory(
                {
                    let mut s = EnterpriseState::default();
                    s.ensure_personal_bootstrap(1);
                    s
                },
                ResourceRegistry::default(),
                {
                    let mut p = PolicyDocument::current();
                    p.organizations.insert(
                        PERSONAL_ORG_ID.to_string(),
                        ScopePolicy {
                            allowed_engines: Some(vec![Engine::Chromium]),
                            max_concurrent_runtimes: Some(1),
                            ..Default::default()
                        },
                    );
                    p
                },
                test_store(),
            )),
            active_runtimes: Arc::new(|| 0),
        };
        assert!(gate.check_launch("p1", Engine::Chromium).is_ok());
        assert!(gate.check_launch("p1", Engine::Gecko).is_err());

        let busy_gate = EnterpriseLaunchGate {
            enterprise: Arc::new(manager),
            active_runtimes: Arc::new(|| 1),
        };
        let error = busy_gate.check_launch("p1", Engine::Chromium).unwrap_err();
        assert_eq!(error.code, "POLICY_VIOLATION");
    }

    #[test]
    fn settings_pins_refuse_changed_paths_only() {
        let manager = personal_manager();
        manager
            .set_scope_policy(
                PolicyLevel::Organization,
                PERSONAL_ORG_ID,
                ScopePolicy {
                    pinned_settings: vec!["mcp.port".to_string()],
                    ..Default::default()
                },
            )
            .unwrap();

        let old = serde_json::json!({ "mcp": { "port": 9378, "enabled": true } });
        // Unrelated change → fine.
        manager
            .check_config_change(
                &old,
                &serde_json::json!({ "mcp": { "port": 9378, "enabled": false } }),
            )
            .unwrap();
        // Pinned change → refused.
        let error = manager
            .check_config_change(
                &old,
                &serde_json::json!({ "mcp": { "port": 100, "enabled": true } }),
            )
            .unwrap_err();
        assert_eq!(error.code, "SETTINGS_PINNED");
    }

    #[test]
    fn workspace_policies_cannot_exceed_organization_restrictions_here() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        let mut policies = PolicyDocument::current();
        policies.organizations.insert(
            PERSONAL_ORG_ID.to_string(),
            ScopePolicy {
                max_concurrent_runtimes: Some(2),
                ..Default::default()
            },
        );
        policies.workspaces.insert(
            PERSONAL_WORKSPACE_ID.to_string(),
            ScopePolicy {
                max_concurrent_runtimes: Some(9),
                ..Default::default()
            },
        );
        let manager = EnterpriseManager::in_memory(
            state,
            ResourceRegistry::default(),
            policies,
            test_store(),
        );
        assert_eq!(manager.effective_policy().max_concurrent_runtimes, Some(2));
    }
}
