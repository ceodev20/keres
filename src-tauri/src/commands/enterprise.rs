//! Enterprise IPC surface (Stage 18).
//!
//! The UI consumes these commands; it never implements authorization logic
//! itself (stage18.md §39). Mutating operations are wrapped by
//! [`EnterpriseManager::guarded`] so every change carries enforcement and
//! an audit event; read-only queries are permission-checked but not audited
//! (auditing reads would flood the log without adding accountability).

use serde::Deserialize;
use tauri::State;

use crate::enterprise::manager::{EnterpriseStatus, MemberView, PolicyView};
use crate::enterprise::model::{Organization, Team, Workspace};
use crate::enterprise::policy::{PolicyLevel, ScopePolicy};
use crate::enterprise::{AuditPage, AuditQuery, Decision, Permission};
use crate::errors::KeresErrorDto;
use crate::state::AppState;

fn deny_to_dto(decision: Decision) -> KeresErrorDto {
    match decision {
        Decision::Allow => unreachable!("deny helper called with an allow"),
        Decision::Deny(reason) => KeresErrorDto::from(reason.into_error()),
    }
}

/// Permission-checks a read-only query without writing an audit event.
fn enforce_read(
    enterprise: &crate::enterprise::EnterpriseManager,
    permission: Permission,
) -> Result<(), KeresErrorDto> {
    match enterprise.authorize(&crate::enterprise::Actor::LocalUser, permission, None) {
        Decision::Allow => Ok(()),
        deny => Err(deny_to_dto(deny)),
    }
}

#[tauri::command]
pub fn enterprise_status(state: State<AppState>) -> Result<EnterpriseStatus, KeresErrorDto> {
    Ok(state.workspace().enterprise.status())
}

#[tauri::command]
pub fn enterprise_org_get(state: State<AppState>) -> Result<Organization, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::OrganizationRead)?;
    // Every member may see the organization record; the permission check is
    // what gates future non-member actors (fail closed today).
    state
        .workspace()
        .enterprise
        .organization()
        .map_err(Into::into)
}

#[tauri::command]
pub fn enterprise_org_rename(
    state: State<AppState>,
    name: String,
) -> Result<Organization, KeresErrorDto> {
    state
        .workspace()
        .enterprise
        .guarded(
            "organization.rename",
            Permission::OrganizationManage,
            None,
            None,
            || state.workspace().enterprise.rename_organization(&name),
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn enterprise_workspace_list(state: State<AppState>) -> Result<Vec<Workspace>, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::WorkspaceManage)?;
    Ok(state.workspace().enterprise.workspaces())
}

#[tauri::command]
pub fn enterprise_workspace_create(
    state: State<AppState>,
    name: String,
) -> Result<Workspace, KeresErrorDto> {
    state
        .workspace()
        .enterprise
        .guarded(
            "workspace.create",
            Permission::OrganizationManage,
            None,
            None,
            || state.workspace().enterprise.create_workspace(&name),
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn enterprise_member_list(state: State<AppState>) -> Result<Vec<MemberView>, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::WorkspaceManage)?;
    Ok(state.workspace().enterprise.members())
}

#[tauri::command]
pub fn enterprise_team_list(state: State<AppState>) -> Result<Vec<Team>, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::WorkspaceManage)?;
    Ok(state.workspace().enterprise.teams())
}

#[tauri::command]
pub fn enterprise_team_create(state: State<AppState>, name: String) -> Result<Team, KeresErrorDto> {
    state
        .workspace()
        .enterprise
        .guarded(
            "team.create",
            Permission::WorkspaceManage,
            None,
            None,
            || state.workspace().enterprise.create_team(&name),
        )
        .map_err(Into::into)
}

#[tauri::command]
pub fn enterprise_policy_get(state: State<AppState>) -> Result<PolicyView, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::SettingsManage)?;
    Ok(state.workspace().enterprise.policy_view())
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPolicyRequest {
    pub level: PolicyLevel,
    /// Required when `level` is workspace; ignored for organization scope.
    #[serde(default)]
    pub scope_id: String,
    pub policy: ScopePolicy,
}

#[tauri::command]
pub fn enterprise_policy_set(
    state: State<AppState>,
    request: SetPolicyRequest,
) -> Result<(), KeresErrorDto> {
    let scope_id = match request.level {
        PolicyLevel::Organization => state.workspace().enterprise.status().organization_id,
        PolicyLevel::Workspace => request.scope_id.clone(),
    };
    state
        .workspace()
        .enterprise
        .guarded("policy.set", Permission::PolicyManage, None, None, || {
            state.workspace().enterprise.set_scope_policy(
                request.level,
                &scope_id,
                request.policy.clone(),
            )
        })
        .map_err(Into::into)
}

#[tauri::command]
pub fn enterprise_audit_query(
    state: State<AppState>,
    query: Option<AuditQuery>,
) -> Result<AuditPage, KeresErrorDto> {
    enforce_read(&state.workspace().enterprise, Permission::AuditRead)?;
    state
        .workspace()
        .enterprise
        .query_audit(&query.unwrap_or_default())
        .map_err(Into::into)
}
