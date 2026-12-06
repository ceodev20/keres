// Tenancy authorization and lifecycle (Stage 32A, ADR-079).
//
// One evaluator for every caller: account -> active membership -> workspace
// grant -> permission. Fail closed. The Worker is the only caller; client
// supplied organization/workspace ids are always re-resolved here.

import {
  availabilityOf,
  availabilityState,
  DEFAULT_AVAILABILITY,
  isOrgAdministrator,
  newOrgId,
  newWorkspaceId,
  personalOrgId,
  personalWorkspaceId,
  permissionsForRole,
  roleCan,
  type Membership,
  type Organization,
  type OrgRole,
  type Permission,
  type Workspace,
  type WorkspaceAvailability,
  type WorkspaceMember,
} from "./model.js";
import {
  sanitizeMetadata,
  type TenancyAuditEntry,
  type TenancyStore,
} from "./store.js";

export class TenancyError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

export interface OrgAccess {
  org: Organization;
  membership: Membership;
  role: OrgRole;
}

export interface WorkspaceAccess {
  org: Organization;
  workspace: Workspace;
  membership: Membership;
  role: OrgRole;
  workspaceMember: WorkspaceMember | null;
}

const ROLE_RANK: Record<OrgRole, number> = {
  viewer: 0,
  developer: 1,
  operator: 2,
  manager: 3,
  admin: 4,
  owner: 5,
};

function stricterRole(a: OrgRole, b: OrgRole): OrgRole {
  return ROLE_RANK[a] <= ROLE_RANK[b] ? a : b;
}

export async function authorizeOrg(
  store: TenancyStore,
  accountId: string,
  orgId: string,
  permission: Permission,
): Promise<OrgAccess> {
  const org = await store.getOrg(orgId);
  if (!org) throw new TenancyError("TENANCY_ORG_NOT_FOUND", "Organization not found.", 404);
  const membership = await store.getMembership(orgId, accountId);
  if (!membership || membership.status !== "active") {
    throw new TenancyError(
      "TENANCY_FORBIDDEN",
      "You do not have access to this organization.",
      403,
    );
  }
  if (!roleCan(membership.role, permission)) {
    throw new TenancyError("TENANCY_FORBIDDEN", "You do not have permission for this action.", 403);
  }
  return { org, membership, role: membership.role };
}

/**
 * Resolves a workspace and the caller's effective role. Owner/administrator
 * membership grants every workspace in the org; everyone else needs an
 * explicit workspace grant, and the effective role is never broader than the
 * organization role.
 */
export async function authorizeWorkspace(
  store: TenancyStore,
  accountId: string,
  workspaceId: string,
  permission: Permission,
): Promise<WorkspaceAccess> {
  const workspace = await store.getWorkspace(workspaceId);
  if (!workspace) {
    throw new TenancyError("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
  }
  if (workspace.status === "archived") {
    throw new TenancyError("TENANCY_WORKSPACE_ARCHIVED", "This workspace is archived.", 410);
  }
  const org = await store.getOrg(workspace.orgId);
  if (!org) throw new TenancyError("TENANCY_ORG_NOT_FOUND", "Organization not found.", 404);
  const membership = await store.getMembership(workspace.orgId, accountId);
  if (!membership || membership.status !== "active") {
    throw new TenancyError(
      "TENANCY_FORBIDDEN",
      "You do not have access to this workspace.",
      403,
    );
  }
  let effective: OrgRole;
  let workspaceMember: WorkspaceMember | null = null;
  if (isOrgAdministrator(membership.role)) {
    effective = membership.role;
  } else {
    workspaceMember = await store.getWorkspaceMember(workspaceId, accountId);
    if (!workspaceMember) {
      throw new TenancyError(
        "TENANCY_FORBIDDEN",
        "You do not have access to this workspace.",
        403,
      );
    }
    effective = stricterRole(membership.role, workspaceMember.role);
  }
  if (!roleCan(effective, permission)) {
    throw new TenancyError("TENANCY_FORBIDDEN", "You do not have permission for this action.", 403);
  }
  return { org, workspace, membership, role: effective, workspaceMember };
}

export interface TenancyView {
  org: Organization;
  role: OrgRole;
  workspaces: Array<{ workspace: Workspace; role: OrgRole }>;
}

export class TenancyService {
  constructor(
    private readonly store: TenancyStore,
    private readonly now: () => number = Date.now,
  ) {}

  private async audit(input: {
    orgId?: string;
    workspaceId?: string;
    actorId: string;
    action: string;
    resourceType: string;
    resourceId: string;
    result?: "allowed" | "denied" | "error";
    metadata?: Record<string, unknown>;
    requestId?: string | null;
  }): Promise<void> {
    const entry: TenancyAuditEntry = {
      eventId: `te_${this.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`,
      orgId: input.orgId ?? "",
      workspaceId: input.workspaceId ?? "",
      actorId: input.actorId,
      actorType: "account",
      action: input.action,
      resourceType: input.resourceType,
      resourceId: input.resourceId,
      result: input.result ?? "allowed",
      requestId: input.requestId ?? null,
      metadata: sanitizeMetadata(input.metadata ?? {}),
      createdAtMs: this.now(),
    };
    try {
      await this.store.appendAudit(entry);
    } catch {
      // Audit failure must never grant or block the operation; callers that
      // require an audit record check the store directly.
    }
  }

  /** Idempotent personal tenant for an account (new users, not backfilled). */
  async ensurePersonal(accountId: string): Promise<{ org: Organization; workspace: Workspace }> {
    const existing = await this.store.getOrg(personalOrgId(accountId));
    if (existing) {
      const workspaces = await this.store.listWorkspaces(existing.orgId);
      const personal =
        workspaces.find((workspace) => workspace.settings.personal === true) ?? workspaces[0];
      if (personal) return { org: existing, workspace: personal };
    }
    const now = this.now();
    const org: Organization = {
      orgId: personalOrgId(accountId),
      ownerAccountId: accountId,
      name: "Personal",
      plan: "free",
      createdAtMs: now,
      updatedAtMs: now,
    };
    const membership: Membership = {
      orgId: org.orgId,
      accountId,
      role: "owner",
      status: "active",
      createdAtMs: now,
      updatedAtMs: now,
    };
    const workspace: Workspace = {
      workspaceId: personalWorkspaceId(accountId),
      orgId: org.orgId,
      name: "Personal",
      createdBy: accountId,
      status: "active",
      settings: { personal: true },
      createdAtMs: now,
      updatedAtMs: now,
    };
    const member: WorkspaceMember = {
      workspaceId: workspace.workspaceId,
      accountId,
      role: "owner",
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.createOrg(org, membership);
    await this.store.createWorkspace(workspace, member);
    await this.audit({
      orgId: org.orgId,
      workspaceId: workspace.workspaceId,
      actorId: accountId,
      action: "tenancy.personal_created",
      resourceType: "organization",
      resourceId: org.orgId,
    });
    return { org, workspace };
  }

  async listOrgs(accountId: string): Promise<TenancyView[]> {
    const memberships = (await this.store.listMembershipsForAccount(accountId)).filter(
      (membership) => membership.status === "active",
    );
    if (memberships.length === 0) {
      await this.ensurePersonal(accountId);
      return this.listOrgs(accountId);
    }
    const views: TenancyView[] = [];
    for (const membership of memberships) {
      const org = await this.store.getOrg(membership.orgId);
      if (!org) continue;
      views.push(await this.viewFor(accountId, org, membership.role));
    }
    return views;
  }

  async orgView(accountId: string, orgId: string): Promise<TenancyView> {
    const access = await authorizeOrg(this.store, accountId, orgId, "organization.read");
    return this.viewFor(accountId, access.org, access.role);
  }

  private async viewFor(
    accountId: string,
    org: Organization,
    role: OrgRole,
  ): Promise<TenancyView> {
    const all = await this.store.listWorkspaces(org.orgId);
    const workspaces: Array<{ workspace: Workspace; role: OrgRole }> = [];
    for (const workspace of all) {
      if (workspace.status === "archived") continue;
      if (isOrgAdministrator(role)) {
        workspaces.push({ workspace, role });
        continue;
      }
      const member = await this.store.getWorkspaceMember(workspace.workspaceId, accountId);
      if (member) {
        workspaces.push({ workspace, role: stricterRole(role, member.role) });
      }
    }
    return { org, role, workspaces };
  }

  async createOrg(accountId: string, name: string): Promise<TenancyView> {
    const now = this.now();
    const org: Organization = {
      orgId: newOrgId(),
      ownerAccountId: accountId,
      name: name.trim().slice(0, 80) || "Organization",
      plan: "free",
      createdAtMs: now,
      updatedAtMs: now,
    };
    const membership: Membership = {
      orgId: org.orgId,
      accountId,
      role: "owner",
      status: "active",
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.createOrg(org, membership);
    await this.ensureDefaultWorkspace(org, accountId);
    await this.audit({
      orgId: org.orgId,
      actorId: accountId,
      action: "organization.created",
      resourceType: "organization",
      resourceId: org.orgId,
      metadata: { name: org.name },
    });
    return this.orgView(accountId, org.orgId);
  }

  async createWorkspace(
    accountId: string,
    orgId: string,
    name: string,
    requestId?: string | null,
  ): Promise<Workspace> {
    const access = await authorizeOrg(this.store, accountId, orgId, "workspace.manage");
    const now = this.now();
    const workspace: Workspace = {
      workspaceId: newWorkspaceId(),
      orgId,
      name: name.trim().slice(0, 80) || "Workspace",
      createdBy: accountId,
      status: "active",
      settings: {},
      createdAtMs: now,
      updatedAtMs: now,
    };
    const member: WorkspaceMember = {
      workspaceId: workspace.workspaceId,
      accountId,
      role: access.role,
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.createWorkspace(workspace, member);
    await this.audit({
      orgId,
      workspaceId: workspace.workspaceId,
      actorId: accountId,
      action: "workspace.created",
      resourceType: "workspace",
      resourceId: workspace.workspaceId,
      metadata: { name: workspace.name },
      requestId,
    });
    return workspace;
  }

  /** Keres Admin support action: create a workspace under an existing org. */
  async createWorkspaceAsAdmin(
    orgId: string,
    name: string,
    workspaceLimit: number,
  ): Promise<Workspace> {
    const org = await this.store.getOrg(orgId);
    if (!org) {
      throw new TenancyError("TENANCY_ORG_NOT_FOUND", "Organization not found.", 404);
    }
    const existing = (await this.store.listWorkspaces(orgId)).filter(
      (workspace) => workspace.status !== "archived",
    );
    if (existing.length >= workspaceLimit) {
      throw new TenancyError(
        "TENANCY_WORKSPACE_LIMIT",
        `This plan includes ${workspaceLimit} workspace${workspaceLimit === 1 ? "" : "s"}.`,
        409,
      );
    }
    const now = this.now();
    const workspace: Workspace = {
      workspaceId: newWorkspaceId(),
      orgId,
      name: name.trim().slice(0, 80) || "Workspace",
      createdBy: org.ownerAccountId,
      status: "active",
      settings: {},
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.createWorkspace(workspace, {
      workspaceId: workspace.workspaceId,
      accountId: org.ownerAccountId,
      role: "owner",
      createdAtMs: now,
      updatedAtMs: now,
    });
    await this.audit({
      orgId,
      workspaceId: workspace.workspaceId,
      actorId: org.ownerAccountId,
      action: "workspace.admin_created",
      resourceType: "workspace",
      resourceId: workspace.workspaceId,
      metadata: { name: workspace.name },
    });
    return workspace;
  }

  private async ensureDefaultWorkspace(org: Organization, accountId: string): Promise<Workspace> {
    const existing = await this.store.listWorkspaces(org.orgId);
    if (existing.length > 0) return existing[0];
    const now = this.now();
    const workspace: Workspace = {
      workspaceId: newWorkspaceId(),
      orgId: org.orgId,
      name: "Workspace",
      createdBy: accountId,
      status: "active",
      settings: {},
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.createWorkspace(workspace, {
      workspaceId: workspace.workspaceId,
      accountId,
      role: "owner",
      createdAtMs: now,
      updatedAtMs: now,
    });
    return workspace;
  }

  async updateWorkspace(
    accountId: string,
    workspaceId: string,
    input: { name?: string; status?: Workspace["status"]; settings?: Record<string, unknown> },
    requestId?: string | null,
  ): Promise<Workspace> {
    const access = await authorizeWorkspace(
      this.store,
      accountId,
      workspaceId,
      "workspace.manage",
    );
    const workspace: Workspace = {
      ...access.workspace,
      name:
        typeof input.name === "string"
          ? input.name.trim().slice(0, 80) || access.workspace.name
          : access.workspace.name,
      status: input.status ?? access.workspace.status,
      settings: input.settings
        ? { ...access.workspace.settings, ...input.settings }
        : access.workspace.settings,
      updatedAtMs: this.now(),
    };
    await this.store.updateWorkspace(workspace);
    await this.audit({
      orgId: workspace.orgId,
      workspaceId,
      actorId: accountId,
      action: "workspace.updated",
      resourceType: "workspace",
      resourceId: workspaceId,
      metadata: { name: workspace.name },
      requestId,
    });
    return workspace;
  }

  async setAvailability(
    accountId: string,
    workspaceId: string,
    patch: Partial<WorkspaceAvailability>,
    requestId?: string | null,
  ): Promise<Workspace> {
    const access = await authorizeWorkspace(
      this.store,
      accountId,
      workspaceId,
      "workspace.manage",
    );
    const current = availabilityOf(access.workspace);
    const next: WorkspaceAvailability = { ...DEFAULT_AVAILABILITY, ...current, ...patch };
    next.mode =
      next.mode === "scheduled" || next.mode === "paused" ? next.mode : "always";
    next.windows = Array.isArray(next.windows)
      ? next.windows
          .filter(
            (window) =>
              window &&
              Array.isArray(window.days) &&
              Number.isFinite(window.startMinute) &&
              Number.isFinite(window.endMinute),
          )
          .map((window) => ({
            days: window.days.filter((day) => Number.isInteger(day) && day >= 0 && day <= 6),
            startMinute: Math.max(0, Math.min(1439, Math.floor(window.startMinute))),
            endMinute: Math.max(0, Math.min(1439, Math.floor(window.endMinute))),
          }))
      : [];
    next.pausedUntilMs = Math.max(0, Math.floor(Number(next.pausedUntilMs) || 0));
    next.reason = String(next.reason ?? "").slice(0, 200);
    const workspace: Workspace = {
      ...access.workspace,
      status: next.mode === "paused" ? "paused" : "active",
      settings: { ...access.workspace.settings, availability: next },
      updatedAtMs: this.now(),
    };
    await this.store.updateWorkspace(workspace);
    const state = availabilityState(workspace, this.now());
    await this.audit({
      orgId: workspace.orgId,
      workspaceId,
      actorId: accountId,
      action: next.mode === "paused" ? "workspace.paused" : "workspace.availability_updated",
      resourceType: "workspace",
      resourceId: workspaceId,
      metadata: {
        mode: next.mode,
        clientBlocked: state.clientBlocked,
        executionBlocked: state.executionBlocked,
        reason: next.reason,
      },
      requestId,
    });
    return workspace;
  }

  async listMembers(accountId: string, orgId: string): Promise<Membership[]> {
    await authorizeOrg(this.store, accountId, orgId, "member.manage");
    return this.store.listOrgMembers(orgId);
  }

  async upsertMember(
    accountId: string,
    orgId: string,
    targetAccountId: string,
    role: OrgRole,
    requestId?: string | null,
  ): Promise<Membership> {
    const access = await authorizeOrg(this.store, accountId, orgId, "member.manage");
    if (role === "owner" && access.role !== "owner") {
      throw new TenancyError(
        "TENANCY_FORBIDDEN",
        "Only an owner can grant ownership.",
        403,
      );
    }
    const existing = await this.store.getMembership(orgId, targetAccountId);
    const now = this.now();
    const membership: Membership = {
      orgId,
      accountId: targetAccountId,
      role,
      status: "active",
      createdAtMs: existing?.createdAtMs ?? now,
      updatedAtMs: now,
    };
    await this.store.upsertMembership(membership);
    await this.audit({
      orgId,
      actorId: accountId,
      action: "membership.upserted",
      resourceType: "membership",
      resourceId: targetAccountId,
      metadata: { role },
      requestId,
    });
    return membership;
  }

  async removeMember(
    accountId: string,
    orgId: string,
    targetAccountId: string,
    requestId?: string | null,
  ): Promise<void> {
    const access = await authorizeOrg(this.store, accountId, orgId, "member.manage");
    const target = await this.store.getMembership(orgId, targetAccountId);
    if (!target) throw new TenancyError("TENANCY_NOT_FOUND", "Member not found.", 404);
    if (target.role === "owner" && access.role !== "owner") {
      throw new TenancyError("TENANCY_FORBIDDEN", "Only an owner can remove an owner.", 403);
    }
    if (target.role === "owner") {
      const owners = (await this.store.listOrgMembers(orgId)).filter(
        (member) => member.role === "owner" && member.status === "active",
      );
      if (owners.length <= 1) {
        throw new TenancyError(
          "TENANCY_LAST_OWNER",
          "An organization must keep at least one owner.",
          409,
        );
      }
    }
    await this.store.deleteMembership(orgId, targetAccountId);
    await this.audit({
      orgId,
      actorId: accountId,
      action: "membership.removed",
      resourceType: "membership",
      resourceId: targetAccountId,
      requestId,
    });
  }

  async addWorkspaceMember(
    accountId: string,
    workspaceId: string,
    targetAccountId: string,
    role: OrgRole,
    requestId?: string | null,
  ): Promise<WorkspaceMember> {
    const access = await authorizeWorkspace(
      this.store,
      accountId,
      workspaceId,
      "workspace.manage",
    );
    const orgMember = await this.store.getMembership(access.org.orgId, targetAccountId);
    if (!orgMember || orgMember.status !== "active") {
      throw new TenancyError(
        "TENANCY_MEMBERSHIP_REQUIRED",
        "Add this person to the organization first.",
        409,
      );
    }
    const now = this.now();
    const member: WorkspaceMember = {
      workspaceId,
      accountId: targetAccountId,
      role: stricterRole(orgMember.role, role),
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.upsertWorkspaceMember(member);
    await this.audit({
      orgId: access.org.orgId,
      workspaceId,
      actorId: accountId,
      action: "workspace_member.upserted",
      resourceType: "workspace_member",
      resourceId: targetAccountId,
      metadata: { role: member.role },
      requestId,
    });
    return member;
  }

  async removeWorkspaceMember(
    accountId: string,
    workspaceId: string,
    targetAccountId: string,
    requestId?: string | null,
  ): Promise<void> {
    const access = await authorizeWorkspace(
      this.store,
      accountId,
      workspaceId,
      "workspace.manage",
    );
    await this.store.deleteWorkspaceMember(workspaceId, targetAccountId);
    await this.audit({
      orgId: access.org.orgId,
      workspaceId,
      actorId: accountId,
      action: "workspace_member.removed",
      resourceType: "workspace_member",
      resourceId: targetAccountId,
      requestId,
    });
  }

  async listWorkspaceMembers(
    accountId: string,
    workspaceId: string,
  ): Promise<WorkspaceMember[]> {
    await authorizeWorkspace(this.store, accountId, workspaceId, "workspace.read");
    return this.store.listWorkspaceMembers(workspaceId);
  }

  async auditTail(accountId: string, orgId: string, limit: number): Promise<TenancyAuditEntry[]> {
    await authorizeOrg(this.store, accountId, orgId, "audit.read");
    return this.store.listAudit(orgId, limit);
  }

  /** Used by cloud/PWA routes to resolve the caller's workspace boundary. */
  async workspaceFor(
    accountId: string,
    workspaceId: string,
    permission: Permission = "workspace.read",
  ): Promise<WorkspaceAccess> {
    return authorizeWorkspace(this.store, accountId, workspaceId, permission);
  }

  /** The personal workspace is the compatibility boundary for legacy routes. */
  async personalWorkspace(accountId: string): Promise<Workspace> {
    const personal = await this.ensurePersonal(accountId);
    return personal.workspace;
  }

  /** Workspace lookup for client-seat sessions (no account membership). */
  async workspaceById(workspaceId: string): Promise<{ workspace: Workspace; org: Organization }> {
    const workspace = await this.store.getWorkspace(workspaceId);
    if (!workspace) {
      throw new TenancyError("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
    }
    if (workspace.status === "archived") {
      throw new TenancyError("TENANCY_WORKSPACE_ARCHIVED", "This workspace is archived.", 410);
    }
    const org = await this.store.getOrg(workspace.orgId);
    if (!org) throw new TenancyError("TENANCY_ORG_NOT_FOUND", "Organization not found.", 404);
    return { workspace, org };
  }

  permissionsFor(role: OrgRole): ReadonlySet<Permission> {
    return permissionsForRole(role);
  }
}
