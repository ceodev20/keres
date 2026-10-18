//! Enterprise manager (Stage 18).
//!
//! The single facade over the enterprise documents, the authorization
//! engine, the policy engine, and the audit log. IPC commands and the
//! launch-gate seam consume this type; nothing else touches the store
//! directly.
//!
//! Enforcement model:
//! - RBAC: [`EnterpriseManager::enforce`] evaluates the actor against the
//!   permission matrix (fail closed).
//! - Policy: launch-type operations additionally pass
//!   [`EnterpriseManager::check_launch`] (engine allow-list + concurrency),
//!   and settings changes pass [`EnterpriseManager::check_config_change`]
//!   (managed-settings pins). Restrictive-wins across scopes.
//! - Audit: [`EnterpriseManager::guarded`] wraps an operation, records the
//!   actual outcome (allowed/denied/failed), and never swallows the
//!   operation's own error.

use std::sync::{Arc, RwLock};

use serde::Serialize;

use crate::enterprise::audit::{AuditEvent, AuditPage, AuditQuery, AuditResult, AuditStore};
use crate::enterprise::authz::{Decision, DefaultAuthorizer, Permission};
use crate::enterprise::model::{
    Actor, EnterpriseState, Organization, OwnershipEntry, ResourceKind, ResourceRegistry, Role,
    Team, Workspace, LOCAL_USER_ID, PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID,
};
use crate::enterprise::policy::{
    validate_scope_policy, EffectivePolicy, PolicyDocument, PolicyLevel, ScopePolicy,
};
use crate::enterprise::store::EnterpriseStore;
use crate::errors::KeresError;
use crate::runtime::model::Engine;

/// Serializable status for the UI. Personal mode is the default state of a
/// Keres installation; `mode` flips to `organization` once a second org or
/// non-personal workspace exists.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnterpriseStatus {
    pub mode: String,
    pub organization_id: String,
    pub organization_name: String,
    pub workspace_count: usize,
    pub member_count: usize,
    pub team_count: usize,
    pub managed_resource_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    pub user_id: String,
    pub display_name: String,
    pub role: Role,
    pub organization_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolicyView {
    pub effective: EffectivePolicyDto,
    pub organization: ScopePolicy,
    pub workspaces: Vec<(String, ScopePolicy)>,
}

/// JSON-friendly mirror of [`EffectivePolicy`] for IPC.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectivePolicyDto {
    /// `None` = unrestricted; an empty array = nothing allowed.
    pub allowed_engines: Option<Vec<Engine>>,
    pub max_concurrent_runtimes: Option<u32>,
    pub pinned_settings: Vec<String>,
}

impl From<&EffectivePolicy> for EffectivePolicyDto {
    fn from(policy: &EffectivePolicy) -> Self {
        Self {
            allowed_engines: policy.allowed_engines.as_ref().map(|set| set.to_vec()),
            max_concurrent_runtimes: policy.max_concurrent_runtimes,
            pinned_settings: policy.pinned_settings.clone(),
        }
    }
}

pub struct EnterpriseManager {
    store: EnterpriseStore,
    audit_store: AuditStore,
    state: RwLock<EnterpriseState>,
    resources: RwLock<ResourceRegistry>,
    policies: RwLock<PolicyDocument>,
}

impl EnterpriseManager {
    /// Opens (or bootstraps) the enterprise layer under `<data_dir>`.
    /// The personal bootstrap is idempotent and runs on every startup so a
    /// fresh install is immediately usable with zero visible configuration.
    pub fn open(data_dir: &std::path::Path) -> Result<Arc<Self>, KeresError> {
        let store = EnterpriseStore::new(data_dir);
        let mut state = store.load_state()?;
        state.ensure_personal_bootstrap(crate::runtime::model::now_millis());
        store.save_state(&state)?;

        let resources = store.load_registry()?;
        let policies = store.load_policies()?;
        let audit_dir = data_dir
            .join("enterprise")
            .join(crate::enterprise::store::AUDIT_DIR_NAME);
        let manager = Arc::new(Self {
            audit_store: AuditStore::new(audit_dir),
            store,
            state: RwLock::new(state),
            resources: RwLock::new(resources),
            policies: RwLock::new(policies),
        });
        Ok(manager)
    }

    /// Test constructor over explicit documents (no disk state shared
    /// between instances: each gets its own throwaway audit directory).
    #[cfg(test)]
    pub(crate) fn in_memory(
        state: EnterpriseState,
        resources: ResourceRegistry,
        policies: PolicyDocument,
        store: EnterpriseStore,
    ) -> Self {
        static INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let instance = INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let audit_dir = std::env::temp_dir().join(format!("keres-audit-test-{instance}"));
        // The counter restarts each process; stale segments from a previous
        // run would pollute query results. Test-only dir — safe to wipe.
        let _ = std::fs::remove_dir_all(&audit_dir);
        Self {
            audit_store: AuditStore::new(audit_dir),
            store,
            state: RwLock::new(state),
            resources: RwLock::new(resources),
            policies: RwLock::new(policies),
        }
    }

    // ------------------------------------------------------------------
    // Status & queries
    // ------------------------------------------------------------------

    /// Forward contract for Stage 33 (multi-user): the UI status flips from
    /// "personal" to "organization" once a real second org/workspace exists.
    #[allow(dead_code)]
    pub fn is_personal_mode(&self) -> bool {
        let state = self.state.read().expect("enterprise state lock");
        state.organizations.len() == 1 && state.personal_organization().is_some()
    }

    pub fn status(&self) -> EnterpriseStatus {
        let state = self.state.read().expect("enterprise state lock");
        let registry = self.resources.read().expect("resource registry lock");
        let org = state
            .personal_organization()
            .cloned()
            .unwrap_or_else(fallback_org);
        let mode = if state.organizations.len() == 1 && state.personal_organization().is_some() {
            "personal"
        } else {
            "organization"
        };
        EnterpriseStatus {
            mode: mode.to_string(),
            organization_id: org.id.clone(),
            organization_name: org.name.clone(),
            workspace_count: state.workspaces.len(),
            member_count: state.memberships.len(),
            team_count: state.teams.len(),
            managed_resource_count: registry.resources.len(),
        }
    }

    pub fn organization(&self) -> Result<Organization, KeresError> {
        let state = self.state.read().expect("enterprise state lock");
        state
            .organizations
            .iter()
            .find(|org| org.id == PERSONAL_ORG_ID)
            .or_else(|| state.organizations.first())
            .cloned()
            .ok_or_else(|| KeresError::enterprise_not_found("organization", "(none)"))
    }

    pub fn workspaces(&self) -> Vec<Workspace> {
        self.state
            .read()
            .expect("enterprise state lock")
            .workspaces
            .clone()
    }

    pub fn members(&self) -> Vec<MemberView> {
        let state = self.state.read().expect("enterprise state lock");
        state
            .memberships
            .iter()
            .map(|membership| {
                let display_name = state
                    .users
                    .iter()
                    .find(|user| user.id == membership.user_id)
                    .map(|user| user.display_name.clone())
                    .unwrap_or_else(|| membership.user_id.clone());
                MemberView {
                    user_id: membership.user_id.clone(),
                    display_name,
                    role: membership.role,
                    organization_id: membership.organization_id.clone(),
                }
            })
            .collect()
    }

    pub fn teams(&self) -> Vec<Team> {
        self.state
            .read()
            .expect("enterprise state lock")
            .teams
            .clone()
    }

    // ------------------------------------------------------------------
    // Mutations (persisted)
    // ------------------------------------------------------------------

    /// Renames the personal organization.
    pub fn rename_organization(&self, name: &str) -> Result<Organization, KeresError> {
        let name = normalize_name(name)?;
        let mut state = self.state.write().expect("enterprise state lock");
        let org = state
            .organizations
            .iter_mut()
            .find(|org| org.id == PERSONAL_ORG_ID)
            .ok_or_else(|| KeresError::enterprise_not_found("organization", PERSONAL_ORG_ID))?;
        org.name = name;
        org.updated_at_ms = crate::runtime::model::now_millis();
        let snapshot = org.clone();
        self.store.save_state(&state)?;
        Ok(snapshot)
    }

    pub fn create_workspace(&self, name: &str) -> Result<Workspace, KeresError> {
        let name = normalize_name(name)?;
        let mut state = self.state.write().expect("enterprise state lock");
        let now = crate::runtime::model::now_millis();
        let workspace = Workspace {
            id: format!("ws_{now}_{}", state.workspaces.len() + 1),
            organization_id: PERSONAL_ORG_ID.to_string(),
            name,
            member_ids: vec![LOCAL_USER_ID.to_string()],
            personal: false,
            created_at_ms: now,
        };
        state.workspaces.push(workspace.clone());
        self.store.save_state(&state)?;
        Ok(workspace)
    }

    pub fn create_team(&self, name: &str) -> Result<Team, KeresError> {
        let name = normalize_name(name)?;
        let mut state = self.state.write().expect("enterprise state lock");
        let now = crate::runtime::model::now_millis();
        let team = Team {
            id: format!("team_{now}_{}", state.teams.len() + 1),
            organization_id: PERSONAL_ORG_ID.to_string(),
            name,
            member_ids: vec![LOCAL_USER_ID.to_string()],
            created_at_ms: now,
        };
        state.teams.push(team.clone());
        self.store.save_state(&state)?;
        Ok(team)
    }

    // ------------------------------------------------------------------
    // Policies
    // ------------------------------------------------------------------

    pub fn policy_view(&self) -> PolicyView {
        let policies = self.policies.read().expect("policy document lock");
        let org_policy = policies.organization_policy(PERSONAL_ORG_ID);
        let workspaces = policies
            .workspaces
            .iter()
            .map(|(id, policy)| (id.clone(), policy.clone()))
            .collect();
        let effective = policies.effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID);
        PolicyView {
            effective: EffectivePolicyDto::from(&effective),
            organization: org_policy,
            workspaces,
        }
    }

    /// Replaces one scope's policy after validation. Restrictive-wins
    /// merging happens at evaluation time, never by mutation.
    pub fn set_scope_policy(
        &self,
        level: PolicyLevel,
        scope_id: &str,
        policy: ScopePolicy,
    ) -> Result<(), KeresError> {
        validate_scope_policy(&policy)?;
        if matches!(level, PolicyLevel::Workspace)
            && self
                .state
                .read()
                .expect("enterprise state lock")
                .find_workspace(scope_id)
                .is_none()
        {
            return Err(KeresError::enterprise_not_found("workspace", scope_id));
        }
        let mut policies = self.policies.write().expect("policy document lock");
        match level {
            PolicyLevel::Organization => {
                policies.organizations.insert(scope_id.to_string(), policy);
            }
            PolicyLevel::Workspace => {
                policies.workspaces.insert(scope_id.to_string(), policy);
            }
        }
        policies.schema_version = crate::enterprise::policy::POLICY_SCHEMA_VERSION;
        self.store.save_policies(&policies)
    }

    /// The merged policy for the personal workspace — what actually governs
    /// local launches and settings today.
    pub fn effective_policy(&self) -> EffectivePolicy {
        self.policies
            .read()
            .expect("policy document lock")
            .effective(PERSONAL_ORG_ID, PERSONAL_WORKSPACE_ID)
    }

    /// Launch gate: engine allow-list + concurrent-runtime cap for the
    /// resolved engine. Called from the ProfileManager seam on every launch
    /// path, including MCP-driven ones.
    pub fn check_launch(&self, engine: Engine, active_runtimes: usize) -> Result<(), KeresError> {
        self.effective_policy()
            .check_launch(engine, active_runtimes)
    }

    /// Managed-settings pins: refuses a config update when any changed leaf
    /// path is pinned. `old`/`new` are the full serialized configs.
    pub fn check_config_change(
        &self,
        old: &serde_json::Value,
        new: &serde_json::Value,
    ) -> Result<(), KeresError> {
        let effective = self.effective_policy();
        for path in EffectivePolicy::changed_paths(old, new) {
            if effective.pin_blocks(&path) {
                return Err(KeresError::settings_pinned(path));
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Resource ownership registry
    // ------------------------------------------------------------------

    /// Registers (or re-homes) a resource in the personal workspace.
    /// Idempotent per resource id; existing entries are left untouched so a
    /// re-registration never silently changes someone's access boundary.
    pub fn register_resource(&self, kind: ResourceKind, id: &str) -> Result<(), KeresError> {
        let mut registry = self.resources.write().expect("resource registry lock");
        if registry.find(kind, id).is_some() {
            return Ok(());
        }
        registry.upsert(OwnershipEntry {
            resource_type: kind,
            resource_id: id.to_string(),
            organization_id: PERSONAL_ORG_ID.to_string(),
            workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
            owner_id: LOCAL_USER_ID.to_string(),
            visibility: Default::default(), // private
            created_at_ms: crate::runtime::model::now_millis(),
        });
        self.store.save_registry(&registry)
    }

    pub fn remove_resource(&self, kind: ResourceKind, id: &str) -> Result<(), KeresError> {
        let mut registry = self.resources.write().expect("resource registry lock");
        if registry.remove(kind, id) {
            self.store.save_registry(&registry)?;
        }
        Ok(())
    }

    /// Adopts pre-existing tasks into the personal workspace at startup
    /// (same compatibility role as [`Self::adopt_profiles`]). Missing
    /// entries are created; existing entries are untouched. This heals
    /// tasks that reached disk without registration — notably desktop
    /// duplicates created before `task_duplicate` registered its copy —
    /// which otherwise fail every guarded operation with a "does not
    /// exist" denial despite being listed. Fail-closed is preserved:
    /// adoption only grants the local owner what create-time registration
    /// would have granted; genuinely foreign ids still deny.
    pub fn adopt_tasks(&self, task_ids: &[String]) -> Result<(), KeresError> {
        let mut registry = self.resources.write().expect("resource registry lock");
        let mut changed = false;
        for task_id in task_ids {
            if registry.find(ResourceKind::Task, task_id).is_none() {
                registry.upsert(OwnershipEntry {
                    resource_type: ResourceKind::Task,
                    resource_id: task_id.clone(),
                    organization_id: PERSONAL_ORG_ID.to_string(),
                    workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
                    owner_id: LOCAL_USER_ID.to_string(),
                    visibility: Default::default(),
                    created_at_ms: crate::runtime::model::now_millis(),
                });
                changed = true;
            }
        }
        if changed {
            self.store.save_registry(&registry)?;
        }
        Ok(())
    }

    /// Adopts pre-existing profiles into the personal workspace at startup
    /// (compatibility adapter, stage18.md §45–46). Missing entries are
    /// created; existing entries are untouched.
    pub fn adopt_profiles(&self, profile_ids: &[String]) -> Result<(), KeresError> {
        let mut registry = self.resources.write().expect("resource registry lock");
        let mut changed = false;
        for profile_id in profile_ids {
            if registry.find(ResourceKind::Profile, profile_id).is_none() {
                registry.upsert(OwnershipEntry {
                    resource_type: ResourceKind::Profile,
                    resource_id: profile_id.clone(),
                    organization_id: PERSONAL_ORG_ID.to_string(),
                    workspace_id: PERSONAL_WORKSPACE_ID.to_string(),
                    owner_id: LOCAL_USER_ID.to_string(),
                    visibility: Default::default(),
                    created_at_ms: crate::runtime::model::now_millis(),
                });
                changed = true;
            }
        }
        if changed {
            self.store.save_registry(&registry)?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Authorization
    // ------------------------------------------------------------------

    /// Evaluates RBAC for the given actor. Fails closed on any unresolved
    /// context. Policy restrictions are separate (see `check_*` above).
    pub fn authorize(
        &self,
        actor: &Actor,
        permission: Permission,
        resource: Option<(&ResourceKind, &str)>,
    ) -> Decision {
        let state = self.state.read().expect("enterprise state lock");
        let registry = self.resources.read().expect("resource registry lock");
        let resolver = |kind: &ResourceKind, id: &str| registry.find(*kind, id).cloned();
        let authorizer = DefaultAuthorizer::new(&state, &resolver);
        authorizer.authorize(actor, permission, resource)
    }

    /// The implicit desktop actor (the local user). Real authenticated
    /// actors arrive with Stage 32; the parameter exists everywhere so the
    /// call sites do not change shape later.
    pub fn enforce_local(
        &self,
        permission: Permission,
        resource: Option<(&ResourceKind, &str)>,
    ) -> Result<(), KeresError> {
        match self.authorize(&Actor::LocalUser, permission, resource) {
            Decision::Allow => Ok(()),
            Decision::Deny(reason) => Err(reason.into_error()),
        }
    }

    /// Wraps one protected operation with enforcement + audit. Records the
    /// actual outcome and returns the operation's own result unchanged.
    pub fn guarded<T>(
        &self,
        action: &'static str,
        permission: Permission,
        resource_kind: Option<ResourceKind>,
        resource_id: Option<&str>,
        operation: impl FnOnce() -> Result<T, KeresError>,
    ) -> Result<T, KeresError> {
        let resource = match (resource_kind.as_ref(), resource_id) {
            (Some(kind), Some(id)) => Some((kind, id)),
            _ => None,
        };
        let enforcement = self.enforce_local(permission, resource);
        if let Err(error) = enforcement {
            self.record_event(
                action,
                resource_kind,
                resource_id,
                AuditResult::Denied,
                Some(error.message.clone()),
            );
            return Err(error);
        }
        match operation() {
            Ok(value) => {
                self.record_event(
                    action,
                    resource_kind,
                    resource_id,
                    AuditResult::Allowed,
                    None,
                );
                Ok(value)
            }
            Err(error) => {
                self.record_event(
                    action,
                    resource_kind,
                    resource_id,
                    AuditResult::Failed,
                    Some(error.message.clone()),
                );
                Err(error)
            }
        }
    }

    // ------------------------------------------------------------------
    // Audit
    // ------------------------------------------------------------------

    /// Records one audit event as the local actor. Audit failures are
    /// logged but never mask the underlying operation's result.
    pub fn record_event(
        &self,
        action: &str,
        resource_kind: Option<ResourceKind>,
        resource_id: Option<&str>,
        result: AuditResult,
        detail: Option<String>,
    ) {
        let mut metadata = serde_json::Map::new();
        if let Some(detail) = detail {
            metadata.insert("detail".to_string(), serde_json::Value::String(detail));
        }
        let event = AuditEvent::new(
            PERSONAL_ORG_ID,
            Some(PERSONAL_WORKSPACE_ID),
            LOCAL_USER_ID,
            resource_kind.map(|kind| kind.as_str()),
            resource_id,
            action,
            result,
            metadata,
        );
        if let Err(error) = self.audit_store.append(&event) {
            log::warn!("audit write failed for {action}: {error}");
        }
    }

    pub fn query_audit(&self, query: &AuditQuery) -> Result<AuditPage, KeresError> {
        self.audit_store.query(query)
    }
}

fn normalize_name(name: &str) -> Result<String, KeresError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_argument("a name must not be empty"));
    }
    if trimmed.len() > 100 {
        return Err(KeresError::invalid_argument(
            "a name must be 100 characters or fewer",
        ));
    }
    Ok(trimmed.to_string())
}

fn fallback_org() -> Organization {
    Organization {
        id: PERSONAL_ORG_ID.to_string(),
        name: "Personal".to_string(),
        slug: "personal".to_string(),
        status: crate::enterprise::model::OrgStatus::Active,
        personal: true,
        created_at_ms: 0,
        updated_at_ms: 0,
    }
}
