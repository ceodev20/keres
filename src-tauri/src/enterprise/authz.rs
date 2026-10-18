//! Centralized authorization (Stage 18).
//!
//! Authorization must never be implemented independently by every feature
//! (stage18.md §2.5). This module owns the single evaluation contract:
//!
//! ```text
//! Request
//!    ↓
//! Resolve Actor            (Actor — local user today; real identities later)
//!    ↓
//! Resolve Organization     (from the resource's ownership entry)
//!    ↓
//! Resolve Workspace        (explicit membership or administrative role)
//!    ↓
//! Resolve Role             (active organizational membership)
//!    ↓
//! Evaluate Permission      (role → permission matrix below)
//!    ↓
//! Allow / Deny             (RequireApproval arrives with Stage 22 HITL)
//! ```
//!
//! The result is deterministic and **fails closed**: if the actor, the
//! organization context, workspace access, or the resource's ownership
//! entry cannot be resolved, the decision is Deny (stage18.md §41).

use serde::{Deserialize, Serialize};

use crate::enterprise::model::{
    Actor, EnterpriseState, MembershipStatus, OwnershipEntry, ResourceKind, Role, Visibility,
    LOCAL_USER_ID,
};
use crate::errors::KeresError;

/// Capabilities describe what may be done, never where in the UI it lives
/// (stage18.md §9). The serialized form doubles as the audit action name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    ProfileRead,
    ProfileCreate,
    ProfileUpdate,
    ProfileDelete,
    ProfileLaunch,
    ProfileCredentials,
    AgentRead,
    #[allow(dead_code)]
    AgentCreate,
    #[allow(dead_code)]
    AgentUpdate,
    #[allow(dead_code)]
    AgentDelete,
    AgentExecute,
    TaskRead,
    #[allow(dead_code)]
    TaskCreate,
    #[allow(dead_code)]
    TaskUpdate,
    #[allow(dead_code)]
    TaskCancel,
    TaskDelete,
    ConnectorRead,
    #[allow(dead_code)]
    ConnectorCreate,
    #[allow(dead_code)]
    ConnectorUpdate,
    #[allow(dead_code)]
    ConnectorDelete,
    /// Install/update/rollback browser engine runtimes.
    EngineManage,
    /// Configure AI-access surfaces (MCP/Gateway) and rotate/reveal tokens.
    SecurityManage,
    /// Change general application settings (subject to policy pins).
    SettingsManage,
    /// Manage teams and workspaces inside an organization.
    WorkspaceManage,
    /// View the organization record. Every active member holds this.
    OrganizationRead,
    /// Manage the organization record itself (name, members' roles).
    OrganizationManage,
    /// Define organization and workspace policies (managed settings).
    PolicyManage,
    AuditRead,
}

impl Permission {
    pub fn as_str(&self) -> &'static str {
        match self {
            Permission::ProfileRead => "profile.read",
            Permission::ProfileCreate => "profile.create",
            Permission::ProfileUpdate => "profile.update",
            Permission::ProfileDelete => "profile.delete",
            Permission::ProfileLaunch => "profile.launch",
            Permission::ProfileCredentials => "profile.credentials",
            Permission::AgentRead => "agent.read",
            Permission::AgentCreate => "agent.create",
            Permission::AgentUpdate => "agent.update",
            Permission::AgentDelete => "agent.delete",
            Permission::AgentExecute => "agent.execute",
            Permission::TaskRead => "task.read",
            Permission::TaskCreate => "task.create",
            Permission::TaskUpdate => "task.update",
            Permission::TaskCancel => "task.cancel",
            Permission::TaskDelete => "task.delete",
            Permission::ConnectorRead => "connector.read",
            Permission::ConnectorCreate => "connector.create",
            Permission::ConnectorUpdate => "connector.update",
            Permission::ConnectorDelete => "connector.delete",
            Permission::EngineManage => "engine.manage",
            Permission::SecurityManage => "security.manage",
            Permission::SettingsManage => "settings.manage",
            Permission::WorkspaceManage => "workspace.manage",
            Permission::OrganizationRead => "organization.read",
            Permission::OrganizationManage => "organization.manage",
            Permission::PolicyManage => "policy.manage",
            Permission::AuditRead => "audit.read",
        }
    }

    /// Read-only capabilities. They interact with visibility sharing:
    /// resources shared to the whole organization grant every member read
    /// access without granting anything else.
    pub fn is_read(&self) -> bool {
        matches!(
            self,
            Permission::ProfileRead
                | Permission::AgentRead
                | Permission::TaskRead
                | Permission::ConnectorRead
                | Permission::OrganizationRead
                | Permission::AuditRead
        )
    }
}

/// The role → permission matrix. This table is the single source of truth;
/// the pinning test below fails if anyone edits it silently.
///
/// - **Owner** — full organization control.
/// - **Administrator** — organization administration without ownership
///   transfer; everything except nothing today (transfer is not modeled).
/// - **Manager** — manages assigned workspaces and their resources.
/// - **Member** — uses assigned resources: launch profiles, run agents,
///   create/cancel tasks.
/// - **Viewer** — read-only.
pub fn role_allows(role: Role, permission: Permission) -> bool {
    use Permission::*;
    match role {
        Role::Owner | Role::Administrator => true,
        Role::Manager => !matches!(
            permission,
            EngineManage | SecurityManage | SettingsManage | OrganizationManage | PolicyManage
        ),
        Role::Member => matches!(
            permission,
            ProfileRead
                | ProfileLaunch
                | AgentRead
                | AgentExecute
                | TaskRead
                | TaskCreate
                | TaskCancel
                | ConnectorRead
                | OrganizationRead
        ),
        Role::Viewer => permission.is_read(),
    }
}

/// The outcome of one authorization evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny(DenyReason),
}

/// Why an evaluation denied. Structured so callers produce understandable
/// errors without leaking internal detail (stage18.md §27).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenyReason {
    NotAMember { organization_id: String },
    NoWorkspaceAccess { workspace_id: String },
    RoleForbids { role: Role, permission: String },
    UnknownResource { kind: String, id: String },
    UnresolvedContext { detail: String },
}

impl DenyReason {
    pub fn into_error(self) -> KeresError {
        match self {
            DenyReason::NotAMember { organization_id } => KeresError::enterprise_permission_denied(
                format!("you are not a member of organization {organization_id}"),
            ),
            DenyReason::NoWorkspaceAccess { workspace_id } => {
                KeresError::enterprise_permission_denied(format!(
                    "you do not have access to workspace {workspace_id}"
                ))
            }
            DenyReason::RoleForbids { role, permission } => {
                KeresError::enterprise_permission_denied(format!(
                    "the {} role does not allow {}",
                    role.as_str(),
                    permission
                ))
            }
            DenyReason::UnknownResource { kind, id } => KeresError::enterprise_not_found(kind, id),
            DenyReason::UnresolvedContext { detail } => {
                // Fail closed: an unresolvable context can never become an
                // implicit allow (stage18.md §41).
                KeresError::enterprise_permission_denied(detail)
            }
        }
    }
}

/// The single authorization seam. Implementations evaluate against the
/// enterprise state; tests inject alternative states/actors freely.
/// Forward contract: Stage 32 (authentication) swaps the production
/// authorizer for one backed by real identities — call sites keep using
/// this trait object.
#[allow(dead_code)]
pub trait Authorizer: Send + Sync {
    fn authorize(
        &self,
        actor: &Actor,
        permission: Permission,
        resource: Option<(&ResourceKind, &str)>,
    ) -> Decision;
}

/// Evaluates RBAC against an [`EnterpriseState`] plus an ownership lookup
/// function. Policy restrictions are applied by the caller (the manager)
/// on top of an Allow — this type answers only "may this actor do this?".
pub struct DefaultAuthorizer<'a> {
    state: &'a EnterpriseState,
    /// Resolves a resource id to its ownership entry. Injected rather than
    /// borrowed from the registry so callers can compose lookups.
    resolve_resource: &'a dyn Fn(&ResourceKind, &str) -> Option<OwnershipEntry>,
}

impl<'a> DefaultAuthorizer<'a> {
    pub fn new(
        state: &'a EnterpriseState,
        resolve_resource: &'a dyn Fn(&ResourceKind, &str) -> Option<OwnershipEntry>,
    ) -> Self {
        Self {
            state,
            resolve_resource,
        }
    }

    pub fn authorize(
        &self,
        actor: &Actor,
        permission: Permission,
        resource: Option<(&ResourceKind, &str)>,
    ) -> Decision {
        let actor_id = actor.id();

        // 1. Resolve the scope (organization + optional workspace).
        let (organization_id, workspace_id) = match resource {
            Some((kind, id)) => match (self.resolve_resource)(kind, id) {
                Some(entry) => (entry.organization_id, entry.workspace_id),
                None => {
                    return Decision::Deny(DenyReason::UnknownResource {
                        kind: kind.as_str().to_string(),
                        id: id.to_string(),
                    });
                }
            },
            // Organization-level action: evaluated against the actor's own
            // memberships. With multiple memberships this stage requires an
            // explicit organization context (only the personal org exists);
            // ambiguity denies rather than guesses.
            None => match active_memberships(self.state, actor_id).as_slice() {
                [membership] => (membership.organization_id.clone(), String::new()),
                [] => {
                    return Decision::Deny(DenyReason::NotAMember {
                        organization_id: "(none)".to_string(),
                    });
                }
                _ => {
                    return Decision::Deny(DenyReason::UnresolvedContext {
                        detail: "actor belongs to multiple organizations; specify one".to_string(),
                    });
                }
            },
        };

        // 2. Active membership in the owning organization is mandatory.
        let membership = match self.state.find_membership(actor_id, &organization_id) {
            Some(membership) if membership.status == MembershipStatus::Active => membership,
            _ => {
                return Decision::Deny(DenyReason::NotAMember { organization_id });
            }
        };

        // 3. Workspace access must be explicit (stage18.md §27). Owners and
        // administrators administer every workspace of their organization;
        // everyone else needs membership or an organization-wide read share.
        if !workspace_id.is_empty() {
            let Some(workspace) = self.state.find_workspace(&workspace_id) else {
                return Decision::Deny(DenyReason::UnresolvedContext {
                    detail: format!("workspace {workspace_id} does not exist"),
                });
            };
            let is_admin = matches!(membership.role, Role::Owner | Role::Administrator);
            let is_member = workspace.member_ids.iter().any(|id| id == actor_id);
            let org_wide_read = permission.is_read();
            if !is_admin && !is_member && !(org_wide_read) {
                return Decision::Deny(DenyReason::NoWorkspaceAccess { workspace_id });
            }
            if !is_admin && !is_member && org_wide_read {
                // Organization-visibility reads are honored by the ownership
                // entry check below; workspace-private resources stay closed.
                let visible = match resource {
                    Some((kind, id)) => match (self.resolve_resource)(kind, id) {
                        Some(entry) => entry.visibility == Visibility::Organization,
                        None => false,
                    },
                    None => false,
                };
                if !visible {
                    return Decision::Deny(DenyReason::NoWorkspaceAccess { workspace_id });
                }
            }
        }

        // 4. Role → permission.
        if role_allows(membership.role, permission) {
            Decision::Allow
        } else {
            Decision::Deny(DenyReason::RoleForbids {
                role: membership.role,
                permission: permission.as_str().to_string(),
            })
        }
    }
}

fn active_memberships<'a>(
    state: &'a EnterpriseState,
    user_id: &str,
) -> Vec<&'a crate::enterprise::model::Membership> {
    state
        .memberships
        .iter()
        .filter(|membership| {
            membership.user_id == user_id && membership.status == MembershipStatus::Active
        })
        .collect()
}

/// Convenience: the well-known local actor id.
#[allow(dead_code)]
pub fn local_actor_id() -> &'static str {
    LOCAL_USER_ID
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::model::{
        Membership, MembershipStatus, OrgStatus, Organization, OwnershipEntry, User, UserKind,
        Visibility, Workspace, PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID,
    };

    fn base_state() -> EnterpriseState {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1000);
        state
    }

    fn org(id: &str) -> Organization {
        Organization {
            id: id.to_string(),
            name: id.to_string(),
            slug: id.to_string(),
            status: OrgStatus::Active,
            personal: false,
            created_at_ms: 1,
            updated_at_ms: 1,
        }
    }

    fn user(id: &str) -> User {
        User {
            id: id.to_string(),
            display_name: id.to_string(),
            kind: UserKind::Local,
            created_at_ms: 1,
        }
    }

    fn membership(user_id: &str, org_id: &str, role: Role) -> Membership {
        Membership {
            id: format!("mem_{user_id}_{org_id}"),
            user_id: user_id.to_string(),
            organization_id: org_id.to_string(),
            role,
            status: MembershipStatus::Active,
            team_ids: Vec::new(),
            created_at_ms: 1,
        }
    }

    fn workspace(id: &str, org_id: &str, members: &[&str]) -> Workspace {
        Workspace {
            id: id.to_string(),
            organization_id: org_id.to_string(),
            name: id.to_string(),
            member_ids: members.iter().map(|m| m.to_string()).collect(),
            personal: false,
            created_at_ms: 1,
        }
    }

    fn entry(
        kind: ResourceKind,
        id: &str,
        org: &str,
        ws: &str,
        visibility: Visibility,
    ) -> OwnershipEntry {
        OwnershipEntry {
            resource_type: kind,
            resource_id: id.to_string(),
            organization_id: org.to_string(),
            workspace_id: ws.to_string(),
            owner_id: LOCAL_USER_ID.to_string(),
            visibility,
            created_at_ms: 1,
        }
    }

    fn registry(
        entries: Vec<OwnershipEntry>,
    ) -> impl Fn(&ResourceKind, &str) -> Option<OwnershipEntry> + 'static {
        move |kind, id| {
            entries
                .iter()
                .find(|entry| entry.resource_type == *kind && entry.resource_id == id)
                .cloned()
        }
    }

    fn decide(
        state: &EnterpriseState,
        entries: Vec<OwnershipEntry>,
        actor: &Actor,
        permission: Permission,
        resource: Option<(&ResourceKind, &str)>,
    ) -> Decision {
        let resolver = registry(entries);
        let authorizer = DefaultAuthorizer::new(state, &resolver);
        authorizer.authorize(actor, permission, resource)
    }

    const PROFILE: ResourceKind = ResourceKind::Profile;

    #[test]
    fn owner_can_do_everything_on_their_own_profile() {
        let state = base_state();
        let entries = vec![entry(
            PROFILE,
            "p1",
            PERSONAL_ORG_ID,
            PERSONAL_WORKSPACE_ID,
            Visibility::Private,
        )];
        let decision = decide(
            &state,
            entries,
            &Actor::LocalUser,
            Permission::ProfileDelete,
            Some((&PROFILE, "p1")),
        );
        assert_eq!(decision, Decision::Allow);
    }

    #[test]
    fn unknown_actor_is_denied_even_for_reads() {
        let state = base_state();
        let entries = vec![entry(
            PROFILE,
            "p1",
            PERSONAL_ORG_ID,
            PERSONAL_WORKSPACE_ID,
            Visibility::Private,
        )];
        let decision = decide(
            &state,
            entries,
            &Actor::User("intruder".to_string()),
            Permission::ProfileRead,
            Some((&PROFILE, "p1")),
        );
        assert_eq!(
            decision,
            Decision::Deny(DenyReason::NotAMember {
                organization_id: PERSONAL_ORG_ID.to_string()
            })
        );
    }

    #[test]
    fn unknown_resource_fails_closed() {
        let state = base_state();
        let decision = decide(
            &state,
            vec![],
            &Actor::LocalUser,
            Permission::ProfileDelete,
            Some((&PROFILE, "ghost")),
        );
        assert_eq!(
            decision,
            Decision::Deny(DenyReason::UnknownResource {
                kind: "profile".to_string(),
                id: "ghost".to_string()
            })
        );
    }

    #[test]
    fn viewer_role_is_read_only_across_the_matrix() {
        let mut state = base_state();
        state.memberships.clear();
        state
            .memberships
            .push(membership(LOCAL_USER_ID, PERSONAL_ORG_ID, Role::Viewer));
        for permission in [
            Permission::ProfileRead,
            Permission::AgentRead,
            Permission::TaskRead,
            Permission::AuditRead,
        ] {
            assert!(role_allows(Role::Viewer, permission));
        }
        for permission in [
            Permission::ProfileCreate,
            Permission::ProfileDelete,
            Permission::ProfileLaunch,
            Permission::EngineManage,
            Permission::OrganizationManage,
        ] {
            assert!(!role_allows(Role::Viewer, permission));
        }
    }

    #[test]
    fn member_launches_but_cannot_delete_or_manage() {
        assert!(role_allows(Role::Member, Permission::ProfileLaunch));
        assert!(role_allows(Role::Member, Permission::TaskCreate));
        assert!(role_allows(Role::Member, Permission::OrganizationRead));
        assert!(!role_allows(Role::Member, Permission::ProfileDelete));
        assert!(!role_allows(Role::Member, Permission::TaskDelete));
        assert!(!role_allows(Role::Member, Permission::ProfileUpdate));
        assert!(!role_allows(Role::Member, Permission::SecurityManage));
        assert!(!role_allows(Role::Member, Permission::PolicyManage));
    }

    #[test]
    fn manager_manages_resources_but_not_the_organization() {
        for permission in [
            Permission::ProfileCreate,
            Permission::ProfileUpdate,
            Permission::ProfileDelete,
            Permission::ProfileCredentials,
            Permission::WorkspaceManage,
        ] {
            assert!(role_allows(Role::Manager, permission));
        }
        for permission in [
            Permission::EngineManage,
            Permission::SecurityManage,
            Permission::SettingsManage,
            Permission::OrganizationManage,
            Permission::PolicyManage,
        ] {
            assert!(!role_allows(Role::Manager, permission));
        }
    }

    #[test]
    fn administrator_and_owner_share_full_matrix_this_stage() {
        for permission in [
            Permission::EngineManage,
            Permission::SecurityManage,
            Permission::SettingsManage,
            Permission::OrganizationManage,
            Permission::PolicyManage,
            Permission::AuditRead,
        ] {
            assert!(role_allows(Role::Administrator, permission));
            assert!(role_allows(Role::Owner, permission));
        }
    }

    #[test]
    fn non_member_of_workspace_is_denied_write_but_org_shared_read_passes() {
        let mut state = base_state();
        // Alice belongs to the org but NOT to the "seo" workspace.
        state.users.push(user("alice"));
        state
            .memberships
            .push(membership("alice", PERSONAL_ORG_ID, Role::Member));
        state
            .workspaces
            .push(workspace("ws_seo", PERSONAL_ORG_ID, &["someone_else"]));

        let private_entry = entry(
            PROFILE,
            "p_private",
            PERSONAL_ORG_ID,
            "ws_seo",
            Visibility::Private,
        );
        let shared_entry = entry(
            PROFILE,
            "p_shared",
            PERSONAL_ORG_ID,
            "ws_seo",
            Visibility::Organization,
        );

        // Write to either → no workspace access.
        assert_eq!(
            decide(
                &state,
                vec![private_entry.clone(), shared_entry.clone()],
                &Actor::User("alice".to_string()),
                Permission::ProfileLaunch,
                Some((&PROFILE, "p_shared")),
            ),
            Decision::Deny(DenyReason::NoWorkspaceAccess {
                workspace_id: "ws_seo".to_string()
            })
        );
        // Read of the org-shared profile → allowed via visibility.
        assert_eq!(
            decide(
                &state,
                vec![private_entry, shared_entry],
                &Actor::User("alice".to_string()),
                Permission::ProfileRead,
                Some((&PROFILE, "p_shared")),
            ),
            Decision::Allow
        );
    }

    #[test]
    fn disabled_membership_is_a_denial() {
        let mut state = base_state();
        if let Some(m) = state.memberships.first_mut() {
            m.status = MembershipStatus::Disabled;
        }
        let decision = decide(
            &state,
            vec![entry(
                PROFILE,
                "p1",
                PERSONAL_ORG_ID,
                PERSONAL_WORKSPACE_ID,
                Visibility::Private,
            )],
            &Actor::LocalUser,
            Permission::ProfileRead,
            Some((&PROFILE, "p1")),
        );
        assert!(matches!(
            decision,
            Decision::Deny(DenyReason::NotAMember { .. })
        ));
    }

    #[test]
    fn organization_level_action_uses_single_membership_and_owner_passes() {
        let state = base_state();
        let decision = decide(
            &state,
            vec![],
            &Actor::LocalUser,
            Permission::OrganizationManage,
            None,
        );
        assert_eq!(decision, Decision::Allow);
    }

    #[test]
    fn organization_level_action_without_membership_denies() {
        let state = EnterpriseState::default();
        let decision = decide(
            &state,
            vec![],
            &Actor::LocalUser,
            Permission::OrganizationManage,
            None,
        );
        assert!(matches!(
            decision,
            Decision::Deny(DenyReason::NotAMember { .. })
        ));
    }

    #[test]
    fn multi_organization_actor_must_specify_context() {
        let mut state = base_state();
        state.organizations.push(org("org_second"));
        state.users.push(user("alice"));
        state
            .memberships
            .push(membership("alice", PERSONAL_ORG_ID, Role::Member));
        state
            .memberships
            .push(membership("alice", "org_second", Role::Owner));
        let decision = decide(
            &state,
            vec![],
            &Actor::User("alice".to_string()),
            Permission::OrganizationManage,
            None,
        );
        assert!(matches!(
            decision,
            Decision::Deny(DenyReason::UnresolvedContext { .. })
        ));
    }

    #[test]
    fn deny_reasons_convert_to_structured_errors() {
        let error = DenyReason::RoleForbids {
            role: Role::Viewer,
            permission: "profile.delete".to_string(),
        }
        .into_error();
        assert_eq!(error.code, "PERMISSION_DENIED");
        assert_eq!(error.category, crate::errors::ErrorCategory::Enterprise);

        let error = DenyReason::UnknownResource {
            kind: "profile".to_string(),
            id: "ghost".to_string(),
        }
        .into_error();
        assert_eq!(error.code, "RESOURCE_NOT_FOUND");

        let error = DenyReason::UnresolvedContext {
            detail: "missing context".to_string(),
        }
        .into_error();
        // Fail-closed denials are permission errors, not internal ones.
        assert_eq!(error.code, "PERMISSION_DENIED");
    }
}
