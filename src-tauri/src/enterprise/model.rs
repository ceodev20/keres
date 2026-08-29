//! Enterprise data model (Stage 18 — Enterprise Foundation).
//!
//! Keres is local-first: this stage establishes the organizational,
//! ownership, and authorization *primitives* on the desktop so later
//! distributed stages (authentication, multi-user, server) can plug real
//! identities into the same contracts without re-architecture.
//!
//! Design rules (stage18.md):
//! - Personal by default: a single "Personal" organization + workspace is
//!   bootstrapped automatically; ordinary users never see it.
//! - Explicit ownership: every managed resource has an ownership entry in
//!   the centralized registry (never embedded in resource files).
//! - Model-only identity: exactly one provisioned local user exists until a
//!   real authentication layer arrives. No invitation flows, no fake members.
//! - Fail closed: missing context is always a denial.

use serde::{Deserialize, Serialize};

use crate::errors::KeresError;

pub const ENTERPRISE_SCHEMA_VERSION: u32 = 1;

/// Well-known bootstrap identities. Fixed ids keep the personal workspace
/// stable across restarts and make tests deterministic. Additional orgs,
/// workspaces, users, and teams created later use generated ids.
pub const PERSONAL_ORG_ID: &str = "org_personal";
pub const PERSONAL_WORKSPACE_ID: &str = "ws_personal";
pub const LOCAL_USER_ID: &str = "user_local";

/// The actor requesting an operation. Today only the implicit local user
/// exists; the `User` variant exists so authorization for other actors is
/// testable now and real after Stage 32 (authentication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    LocalUser,
    #[allow(dead_code)]
    User(String),
}

impl Actor {
    pub fn id(&self) -> &str {
        match self {
            Actor::LocalUser => LOCAL_USER_ID,
            Actor::User(id) => id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrgStatus {
    Active,
    /// Reserved for future lifecycle management; never produced yet.
    #[allow(dead_code)]
    Suspended,
}

/// The highest-level enterprise boundary. An organization owns users,
/// teams, workspaces, policies, and audit history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Organization {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub status: OrgStatus,
    pub personal: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// How an identity was established. Only `Local` exists today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserKind {
    Local,
}

/// A user represents an authenticated human identity. Identity is
/// intentionally independent of any particular desktop installation;
/// linking real identities is Stage 32's job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub display_name: String,
    pub kind: UserKind,
    pub created_at_ms: u64,
}

/// Role-based access control is the primary enterprise authorization model
/// (stage18.md §8). Roles describe responsibilities, not UI locations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Administrator,
    Manager,
    Member,
    Viewer,
}

impl Role {
    pub fn as_str(&self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Administrator => "administrator",
            Role::Manager => "manager",
            Role::Member => "member",
            Role::Viewer => "viewer",
        }
    }

    /// Parses the serialized form (`as_str`). Unknown values are rejected —
    /// roles are never silently downgraded or upgraded. Forward contract:
    /// consumed by member-management commands in Stage 33.
    #[allow(dead_code)]
    pub fn parse(value: &str) -> Result<Self, KeresError> {
        match value {
            "owner" => Ok(Role::Owner),
            "administrator" => Ok(Role::Administrator),
            "manager" => Ok(Role::Manager),
            "member" => Ok(Role::Member),
            "viewer" => Ok(Role::Viewer),
            other => Err(KeresError::configuration(format!("unknown role {other:?}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MembershipStatus {
    Active,
    /// Reserved for future invitation flows (Stage 32+); never produced yet.
    #[allow(dead_code)]
    Invited,
    /// Reserved for suspended members; membership evaluation treats it as a
    /// denial (fail closed).
    #[allow(dead_code)]
    Disabled,
}

/// Connects a user to an organization with a role. A user may have
/// different roles in different organizations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Membership {
    pub id: String,
    pub user_id: String,
    pub organization_id: String,
    pub role: Role,
    pub status: MembershipStatus,
    pub team_ids: Vec<String>,
    pub created_at_ms: u64,
}

/// Teams group users for convenient access management. Team-based permission
/// assignment is represented here but evaluated from Stage 33 onward; today
/// permissions come from the direct organizational membership role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Team {
    pub id: String,
    pub organization_id: String,
    pub name: String,
    pub member_ids: Vec<String>,
    pub created_at_ms: u64,
}

/// Workspace access must be explicit (stage18.md §27): belonging to an
/// organization does not imply access to every workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub organization_id: String,
    pub name: String,
    pub member_ids: Vec<String>,
    /// The bootstrap workspace of a single-user installation. It behaves
    /// like any other workspace but marks the personal mode surfaced in the
    /// status API.
    pub personal: bool,
    pub created_at_ms: u64,
}

/// Resource visibility levels (stage18.md §12). Default is private:
/// sharing wider is always an explicit choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    #[default]
    Private,
    Workspace,
    Organization,
}

/// The kinds of resources the enterprise registry tracks. Profiles exist
/// today; the remaining kinds are forward-compatible type foundations for
/// the agent platform (Stages 19+) and are never produced yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Profile,
    #[allow(dead_code)]
    Agent,
    #[allow(dead_code)]
    Task,
    #[allow(dead_code)]
    Schedule,
    #[allow(dead_code)]
    Connector,
    #[allow(dead_code)]
    Recording,
}

impl ResourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceKind::Profile => "profile",
            ResourceKind::Agent => "agent",
            ResourceKind::Task => "task",
            ResourceKind::Schedule => "schedule",
            ResourceKind::Connector => "connector",
            ResourceKind::Recording => "recording",
        }
    }

    /// Forward contract: consumed by audit filters and resource APIs in
    /// later stages.
    #[allow(dead_code)]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "profile" => Some(ResourceKind::Profile),
            "agent" => Some(ResourceKind::Agent),
            "task" => Some(ResourceKind::Task),
            "schedule" => Some(ResourceKind::Schedule),
            "connector" => Some(ResourceKind::Connector),
            "recording" => Some(ResourceKind::Recording),
            _ => None,
        }
    }
}

/// One authoritative ownership record for a managed resource. Ownership and
/// permission are separate concepts: a user may have access without owning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnershipEntry {
    pub resource_type: ResourceKind,
    pub resource_id: String,
    pub organization_id: String,
    pub workspace_id: String,
    pub owner_id: String,
    pub visibility: Visibility,
    pub created_at_ms: u64,
}

/// The versioned enterprise state document (`enterprise/org.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnterpriseState {
    pub schema_version: u32,
    pub organizations: Vec<Organization>,
    pub users: Vec<User>,
    pub teams: Vec<Team>,
    pub memberships: Vec<Membership>,
    pub workspaces: Vec<Workspace>,
}

impl Default for EnterpriseState {
    fn default() -> Self {
        Self {
            schema_version: ENTERPRISE_SCHEMA_VERSION,
            organizations: Vec::new(),
            users: Vec::new(),
            teams: Vec::new(),
            memberships: Vec::new(),
            workspaces: Vec::new(),
        }
    }
}

impl EnterpriseState {
    /// Bootstraps the implicit personal organization, its personal
    /// workspace, the local user, and the owner membership. Idempotent:
    /// existing records are left untouched, so calling it on every startup
    /// is safe.
    pub fn ensure_personal_bootstrap(&mut self, now_ms: u64) {
        if !self
            .organizations
            .iter()
            .any(|org| org.id == PERSONAL_ORG_ID)
        {
            self.organizations.push(Organization {
                id: PERSONAL_ORG_ID.to_string(),
                name: "Personal".to_string(),
                slug: "personal".to_string(),
                status: OrgStatus::Active,
                personal: true,
                created_at_ms: now_ms,
                updated_at_ms: now_ms,
            });
        }
        if !self.users.iter().any(|user| user.id == LOCAL_USER_ID) {
            self.users.push(User {
                id: LOCAL_USER_ID.to_string(),
                display_name: "Local User".to_string(),
                kind: UserKind::Local,
                created_at_ms: now_ms,
            });
        }
        if !self
            .workspaces
            .iter()
            .any(|workspace| workspace.id == PERSONAL_WORKSPACE_ID)
        {
            self.workspaces.push(Workspace {
                id: PERSONAL_WORKSPACE_ID.to_string(),
                organization_id: PERSONAL_ORG_ID.to_string(),
                name: "Personal".to_string(),
                member_ids: vec![LOCAL_USER_ID.to_string()],
                personal: true,
                created_at_ms: now_ms,
            });
        }
        if !self.memberships.iter().any(|membership| {
            membership.user_id == LOCAL_USER_ID && membership.organization_id == PERSONAL_ORG_ID
        }) {
            self.memberships.push(Membership {
                id: format!("mem_{now_ms}_local"),
                user_id: LOCAL_USER_ID.to_string(),
                organization_id: PERSONAL_ORG_ID.to_string(),
                role: Role::Owner,
                status: MembershipStatus::Active,
                team_ids: Vec::new(),
                created_at_ms: now_ms,
            });
        }
    }

    pub fn find_membership(&self, user_id: &str, organization_id: &str) -> Option<&Membership> {
        self.memberships.iter().find(|membership| {
            membership.user_id == user_id && membership.organization_id == organization_id
        })
    }

    pub fn find_workspace(&self, workspace_id: &str) -> Option<&Workspace> {
        self.workspaces
            .iter()
            .find(|workspace| workspace.id == workspace_id)
    }

    pub fn personal_organization(&self) -> Option<&Organization> {
        self.organizations
            .iter()
            .find(|organization| organization.personal)
    }
}

/// The versioned ownership registry document (`enterprise/resources.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceRegistry {
    pub schema_version: u32,
    pub resources: Vec<OwnershipEntry>,
}

impl Default for ResourceRegistry {
    fn default() -> Self {
        Self {
            schema_version: ENTERPRISE_SCHEMA_VERSION,
            resources: Vec::new(),
        }
    }
}

impl ResourceRegistry {
    pub fn find(&self, kind: ResourceKind, id: &str) -> Option<&OwnershipEntry> {
        self.resources
            .iter()
            .find(|entry| entry.resource_type == kind && entry.resource_id == id)
    }

    pub fn upsert(&mut self, entry: OwnershipEntry) {
        match self.resources.iter_mut().find(|existing| {
            existing.resource_type == entry.resource_type
                && existing.resource_id == entry.resource_id
        }) {
            Some(existing) => *existing = entry,
            None => self.resources.push(entry),
        }
    }

    pub fn remove(&mut self, kind: ResourceKind, id: &str) -> bool {
        let before = self.resources.len();
        self.resources
            .retain(|entry| !(entry.resource_type == kind && entry.resource_id == id));
        before != self.resources.len()
    }
}

/// Validates the schema version of an enterprise document. Unknown versions
/// are rejected instead of being silently rewritten (profile-data
/// convention); there is no migration path yet because v1 is the first.
pub fn migrate_state(state: EnterpriseState) -> Result<EnterpriseState, KeresError> {
    if state.schema_version == ENTERPRISE_SCHEMA_VERSION {
        Ok(state)
    } else {
        Err(KeresError::enterprise_data_corrupted(format!(
            "enterprise schema version {} is not supported (expected {ENTERPRISE_SCHEMA_VERSION})",
            state.schema_version
        )))
    }
}

/// Same contract as [`migrate_state`] for the ownership registry.
pub fn migrate_registry(registry: ResourceRegistry) -> Result<ResourceRegistry, KeresError> {
    if registry.schema_version == ENTERPRISE_SCHEMA_VERSION {
        Ok(registry)
    } else {
        Err(KeresError::enterprise_data_corrupted(format!(
            "resource registry schema version {} is not supported (expected {ENTERPRISE_SCHEMA_VERSION})",
            registry.schema_version
        )))
    }
}

/// Convenience constructor used by tests and store code.
#[allow(dead_code)]
pub(crate) fn sample_entry(kind: ResourceKind, id: &str, now_ms: u64) -> OwnershipEntry {
    OwnershipEntry {
        resource_type: kind,
        resource_id: id.to_string(),
        organization_id: PERSONAL_ORG_ID.to_string(),
        workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
        owner_id: LOCAL_USER_ID.to_string(),
        visibility: Visibility::Private,
        created_at_ms: now_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_bootstrap_is_complete_and_idempotent() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1000);
        assert_eq!(state.organizations.len(), 1);
        assert_eq!(state.users.len(), 1);
        assert_eq!(state.workspaces.len(), 1);
        assert_eq!(state.memberships.len(), 1);

        // Second run changes nothing.
        let snapshot = state.clone();
        state.ensure_personal_bootstrap(2000);
        assert_eq!(state, snapshot);
    }

    #[test]
    fn bootstrap_membership_is_owner_of_personal_org() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        let membership = state
            .find_membership(LOCAL_USER_ID, PERSONAL_ORG_ID)
            .unwrap();
        assert_eq!(membership.role, Role::Owner);
        assert_eq!(membership.status, MembershipStatus::Active);
    }

    #[test]
    fn personal_workspace_contains_local_user() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        let workspace = state.find_workspace(PERSONAL_WORKSPACE_ID).unwrap();
        assert!(workspace.personal);
        assert!(workspace.member_ids.contains(&LOCAL_USER_ID.to_string()));
        assert_eq!(workspace.organization_id, PERSONAL_ORG_ID);
    }

    #[test]
    fn state_serializes_with_camel_case_fields() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(42);
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["schemaVersion"], ENTERPRISE_SCHEMA_VERSION);
        assert_eq!(json["organizations"][0]["id"], PERSONAL_ORG_ID);
        assert_eq!(json["organizations"][0]["createdAtMs"], 42);
        assert_eq!(json["memberships"][0]["userId"], LOCAL_USER_ID);
        assert_eq!(json["memberships"][0]["role"], "owner");
    }

    #[test]
    fn registry_upsert_replaces_existing_entry() {
        let mut registry = ResourceRegistry::default();
        registry.upsert(sample_entry(ResourceKind::Profile, "profile_1", 1));
        let mut replaced = sample_entry(ResourceKind::Profile, "profile_1", 2);
        replaced.visibility = Visibility::Organization;
        registry.upsert(replaced.clone());
        assert_eq!(registry.resources.len(), 1);
        assert_eq!(
            registry.find(ResourceKind::Profile, "profile_1"),
            Some(&replaced)
        );
    }

    #[test]
    fn registry_remove_reports_whether_something_was_removed() {
        let mut registry = ResourceRegistry::default();
        registry.upsert(sample_entry(ResourceKind::Profile, "profile_1", 1));
        assert!(registry.remove(ResourceKind::Profile, "profile_1"));
        assert!(!registry.remove(ResourceKind::Profile, "profile_1"));
        assert!(!registry.remove(ResourceKind::Agent, "agent_1"));
    }

    #[test]
    fn migrate_accepts_current_version_only() {
        let mut state = EnterpriseState::default();
        state.ensure_personal_bootstrap(1);
        assert!(migrate_state(state).is_ok());

        let newer = EnterpriseState {
            schema_version: ENTERPRISE_SCHEMA_VERSION + 1,
            ..EnterpriseState::default()
        };
        assert!(migrate_state(newer).is_err());

        let older = EnterpriseState {
            schema_version: 0,
            ..EnterpriseState::default()
        };
        assert!(migrate_state(older).is_err());
    }

    #[test]
    fn role_parse_round_trips_every_variant() {
        for role in [
            Role::Owner,
            Role::Administrator,
            Role::Manager,
            Role::Member,
            Role::Viewer,
        ] {
            assert!(matches!(Role::parse(role.as_str()), Ok(parsed) if parsed == role));
        }
        assert!(Role::parse("superadmin").is_err());
    }

    #[test]
    fn resource_kind_round_trips() {
        for kind in [
            ResourceKind::Profile,
            ResourceKind::Agent,
            ResourceKind::Task,
            ResourceKind::Schedule,
            ResourceKind::Connector,
        ] {
            assert_eq!(ResourceKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ResourceKind::parse("widget"), None);
    }
}
