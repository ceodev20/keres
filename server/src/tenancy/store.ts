// Tenancy persistence (Stage 32A). Memory for hermetic tests, Supabase REST
// for deployed environments. Service data only: identities, roles, workspace
// metadata, and audit. Never profile contents or credentials.

import type { Env } from "../types.js";
import type {
  Membership,
  MembershipStatus,
  Organization,
  OrgRole,
  Workspace,
  WorkspaceMember,
  WorkspaceStatus,
} from "./model.js";

export interface TenancyAuditEntry {
  eventId: string;
  orgId: string;
  workspaceId: string;
  actorId: string;
  actorType: "account" | "client_seat" | "system";
  action: string;
  resourceType: string;
  resourceId: string;
  result: "allowed" | "denied" | "error";
  requestId: string | null;
  metadata: Record<string, unknown>;
  createdAtMs: number;
}

export interface TenancyStore {
  getOrg(orgId: string): Promise<Organization | null>;
  listMembershipsForAccount(accountId: string): Promise<Membership[]>;
  getMembership(orgId: string, accountId: string): Promise<Membership | null>;
  createOrg(org: Organization, membership: Membership): Promise<void>;
  updateOrg(org: Organization): Promise<void>;
  listOrgMembers(orgId: string): Promise<Membership[]>;
  upsertMembership(membership: Membership): Promise<void>;
  deleteMembership(orgId: string, accountId: string): Promise<void>;

  createWorkspace(workspace: Workspace, member?: WorkspaceMember): Promise<void>;
  getWorkspace(workspaceId: string): Promise<Workspace | null>;
  listWorkspaces(orgId: string): Promise<Workspace[]>;
  updateWorkspace(workspace: Workspace): Promise<void>;
  listWorkspaceMembers(workspaceId: string): Promise<WorkspaceMember[]>;
  getWorkspaceMember(workspaceId: string, accountId: string): Promise<WorkspaceMember | null>;
  upsertWorkspaceMember(member: WorkspaceMember): Promise<void>;
  deleteWorkspaceMember(workspaceId: string, accountId: string): Promise<void>;

  appendAudit(entry: TenancyAuditEntry): Promise<void>;
  listAudit(orgId: string, limit: number): Promise<TenancyAuditEntry[]>;
}

const SENSITIVE_KEY = /token|secret|password|passkey|authorization|cookie|credential|key$/i;

/** Strip anything that looks like a secret before audit persistence. */
export function sanitizeMetadata(value: unknown, depth = 0): Record<string, unknown> {
  if (!value || typeof value !== "object" || Array.isArray(value) || depth > 4) return {};
  const out: Record<string, unknown> = {};
  for (const [key, entry] of Object.entries(value as Record<string, unknown>)) {
    if (SENSITIVE_KEY.test(key)) continue;
    if (entry && typeof entry === "object" && !Array.isArray(entry)) {
      out[key] = sanitizeMetadata(entry, depth + 1);
    } else if (
      typeof entry === "string" ||
      typeof entry === "number" ||
      typeof entry === "boolean" ||
      entry === null
    ) {
      out[key] = entry;
    }
  }
  return out;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class MemoryTenancyStore implements TenancyStore {
  private orgs = new Map<string, Organization>();
  private memberships = new Map<string, Membership>();
  private workspaces = new Map<string, Workspace>();
  private workspaceMembers = new Map<string, WorkspaceMember>();
  private audit: TenancyAuditEntry[] = [];

  private static membershipKey(orgId: string, accountId: string): string {
    return `${orgId}/${accountId}`;
  }

  private static workspaceMemberKey(workspaceId: string, accountId: string): string {
    return `${workspaceId}/${accountId}`;
  }

  async getOrg(orgId: string): Promise<Organization | null> {
    const found = this.orgs.get(orgId);
    return found ? clone(found) : null;
  }

  async listMembershipsForAccount(accountId: string): Promise<Membership[]> {
    return [...this.memberships.values()]
      .filter((membership) => membership.accountId === accountId)
      .map(clone);
  }

  async getMembership(orgId: string, accountId: string): Promise<Membership | null> {
    const found = this.memberships.get(MemoryTenancyStore.membershipKey(orgId, accountId));
    return found ? clone(found) : null;
  }

  async createOrg(org: Organization, membership: Membership): Promise<void> {
    this.orgs.set(org.orgId, clone(org));
    this.memberships.set(
      MemoryTenancyStore.membershipKey(membership.orgId, membership.accountId),
      clone(membership),
    );
  }

  async updateOrg(org: Organization): Promise<void> {
    this.orgs.set(org.orgId, clone(org));
  }

  async listOrgMembers(orgId: string): Promise<Membership[]> {
    return [...this.memberships.values()]
      .filter((membership) => membership.orgId === orgId)
      .sort((a, b) => a.createdAtMs - b.createdAtMs)
      .map(clone);
  }

  async upsertMembership(membership: Membership): Promise<void> {
    this.memberships.set(
      MemoryTenancyStore.membershipKey(membership.orgId, membership.accountId),
      clone(membership),
    );
  }

  async deleteMembership(orgId: string, accountId: string): Promise<void> {
    this.memberships.delete(MemoryTenancyStore.membershipKey(orgId, accountId));
    for (const [key, member] of this.workspaceMembers) {
      const workspace = this.workspaces.get(member.workspaceId);
      if (workspace?.orgId === orgId && member.accountId === accountId) {
        this.workspaceMembers.delete(key);
      }
    }
  }

  async createWorkspace(workspace: Workspace, member?: WorkspaceMember): Promise<void> {
    this.workspaces.set(workspace.workspaceId, clone(workspace));
    if (member) {
      this.workspaceMembers.set(
        MemoryTenancyStore.workspaceMemberKey(member.workspaceId, member.accountId),
        clone(member),
      );
    }
  }

  async getWorkspace(workspaceId: string): Promise<Workspace | null> {
    const found = this.workspaces.get(workspaceId);
    return found ? clone(found) : null;
  }

  async listWorkspaces(orgId: string): Promise<Workspace[]> {
    return [...this.workspaces.values()]
      .filter((workspace) => workspace.orgId === orgId)
      .sort((a, b) => a.createdAtMs - b.createdAtMs)
      .map(clone);
  }

  async updateWorkspace(workspace: Workspace): Promise<void> {
    this.workspaces.set(workspace.workspaceId, clone(workspace));
  }

  async listWorkspaceMembers(workspaceId: string): Promise<WorkspaceMember[]> {
    return [...this.workspaceMembers.values()]
      .filter((member) => member.workspaceId === workspaceId)
      .map(clone);
  }

  async getWorkspaceMember(
    workspaceId: string,
    accountId: string,
  ): Promise<WorkspaceMember | null> {
    const found = this.workspaceMembers.get(
      MemoryTenancyStore.workspaceMemberKey(workspaceId, accountId),
    );
    return found ? clone(found) : null;
  }

  async upsertWorkspaceMember(member: WorkspaceMember): Promise<void> {
    this.workspaceMembers.set(
      MemoryTenancyStore.workspaceMemberKey(member.workspaceId, member.accountId),
      clone(member),
    );
  }

  async deleteWorkspaceMember(workspaceId: string, accountId: string): Promise<void> {
    this.workspaceMembers.delete(MemoryTenancyStore.workspaceMemberKey(workspaceId, accountId));
  }

  async appendAudit(entry: TenancyAuditEntry): Promise<void> {
    this.audit.unshift(clone(entry));
    if (this.audit.length > 2000) this.audit.length = 2000;
  }

  async listAudit(orgId: string, limit: number): Promise<TenancyAuditEntry[]> {
    return this.audit
      .filter((entry) => entry.orgId === orgId)
      .slice(0, Math.max(1, Math.min(limit, 200)))
      .map(clone);
  }
}

// --- Supabase (service role) -------------------------------------------------

interface OrgRow {
  org_id: string;
  owner_account_id: string;
  name: string;
  plan: string;
  created_at: string;
  updated_at: string;
}
interface MembershipRow {
  org_id: string;
  account_id: string;
  role: string;
  status: string;
  created_at: string;
  updated_at: string;
}
interface WorkspaceRow {
  workspace_id: string;
  org_id: string;
  name: string;
  created_by: string | null;
  status: string;
  settings: Record<string, unknown>;
  created_at: string;
  updated_at: string;
}
interface WorkspaceMemberRow {
  workspace_id: string;
  account_id: string;
  role: string;
  created_at: string;
  updated_at: string;
}
interface AuditRow {
  event_id: string;
  org_id: string;
  workspace_id: string;
  actor_id: string;
  actor_type: string;
  action: string;
  resource_type: string;
  resource_id: string;
  result: string;
  request_id: string | null;
  metadata: Record<string, unknown>;
  created_at: string;
}

function serviceHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "return=minimal",
  };
}

function restBase(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

function iso(ms: number): string {
  return new Date(ms).toISOString();
}

function role(value: string): OrgRole {
  return (
    ["owner", "admin", "manager", "operator", "developer", "viewer"].includes(value)
      ? value
      : "viewer"
  ) as OrgRole;
}

export class SupabaseTenancyStore implements TenancyStore {
  constructor(private env: Env) {}

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${restBase(this.env)}${path}`, {
      ...init,
      headers: { ...serviceHeaders(this.env), ...(init.headers ?? {}) },
    });
  }

  private async rows<T>(path: string): Promise<T[]> {
    const res = await this.request(path);
    if (!res.ok) throw new Error(`TENANCY_STORE_${res.status}`);
    return (await res.json()) as T[];
  }

  private async insert(table: string, row: Record<string, unknown>): Promise<void> {
    const res = await this.request(`/${table}`, {
      method: "POST",
      body: JSON.stringify(row),
    });
    if (!res.ok && res.status !== 409) throw new Error(`TENANCY_STORE_${res.status}`);
  }

  private async upsert(
    table: string,
    row: Record<string, unknown>,
    onConflict: string,
  ): Promise<void> {
    const res = await this.request(`/${table}?on_conflict=${onConflict}`, {
      method: "POST",
      headers: { Prefer: "resolution=merge-duplicates,return=minimal" },
      body: JSON.stringify(row),
    });
    if (!res.ok) throw new Error(`TENANCY_STORE_${res.status}`);
  }

  private async patch(table: string, filter: string, row: Record<string, unknown>): Promise<void> {
    const res = await this.request(`/${table}?${filter}`, {
      method: "PATCH",
      body: JSON.stringify(row),
    });
    if (!res.ok) throw new Error(`TENANCY_STORE_${res.status}`);
  }

  private async remove(table: string, filter: string): Promise<void> {
    const res = await this.request(`/${table}?${filter}`, { method: "DELETE" });
    if (!res.ok) throw new Error(`TENANCY_STORE_${res.status}`);
  }

  async getOrg(orgId: string): Promise<Organization | null> {
    const rows = await this.rows<OrgRow>(
      `/keres_organizations?org_id=eq.${encodeURIComponent(orgId)}&select=*&limit=1`,
    );
    return rows[0] ? orgFromRow(rows[0]) : null;
  }

  async listMembershipsForAccount(accountId: string): Promise<Membership[]> {
    const rows = await this.rows<MembershipRow>(
      `/keres_memberships?account_id=eq.${encodeURIComponent(accountId)}&select=*`,
    );
    return rows.map(membershipFromRow);
  }

  async getMembership(orgId: string, accountId: string): Promise<Membership | null> {
    const rows = await this.rows<MembershipRow>(
      `/keres_memberships?org_id=eq.${encodeURIComponent(orgId)}` +
        `&account_id=eq.${encodeURIComponent(accountId)}&select=*&limit=1`,
    );
    return rows[0] ? membershipFromRow(rows[0]) : null;
  }

  async createOrg(org: Organization, membership: Membership): Promise<void> {
    await this.insert("keres_organizations", orgToRow(org));
    await this.upsert("keres_memberships", membershipToRow(membership), "org_id,account_id");
  }

  async updateOrg(org: Organization): Promise<void> {
    await this.patch("keres_organizations", `org_id=eq.${encodeURIComponent(org.orgId)}`, {
      name: org.name,
      plan: org.plan,
      updated_at: iso(org.updatedAtMs),
    });
  }

  async listOrgMembers(orgId: string): Promise<Membership[]> {
    const rows = await this.rows<MembershipRow>(
      `/keres_memberships?org_id=eq.${encodeURIComponent(orgId)}&select=*&order=created_at.asc`,
    );
    return rows.map(membershipFromRow);
  }

  async upsertMembership(membership: Membership): Promise<void> {
    await this.upsert("keres_memberships", membershipToRow(membership), "org_id,account_id");
  }

  async deleteMembership(orgId: string, accountId: string): Promise<void> {
    await this.remove(
      "keres_memberships",
      `org_id=eq.${encodeURIComponent(orgId)}&account_id=eq.${encodeURIComponent(accountId)}`,
    );
  }

  async createWorkspace(workspace: Workspace, member?: WorkspaceMember): Promise<void> {
    await this.insert("keres_workspaces", workspaceToRow(workspace));
    if (member)
      await this.upsert(
        "keres_workspace_members",
        workspaceMemberToRow(member),
        "workspace_id,account_id",
      );
  }

  async getWorkspace(workspaceId: string): Promise<Workspace | null> {
    const rows = await this.rows<WorkspaceRow>(
      `/keres_workspaces?workspace_id=eq.${encodeURIComponent(workspaceId)}&select=*&limit=1`,
    );
    return rows[0] ? workspaceFromRow(rows[0]) : null;
  }

  async listWorkspaces(orgId: string): Promise<Workspace[]> {
    const rows = await this.rows<WorkspaceRow>(
      `/keres_workspaces?org_id=eq.${encodeURIComponent(orgId)}&select=*&order=created_at.asc`,
    );
    return rows.map(workspaceFromRow);
  }

  async updateWorkspace(workspace: Workspace): Promise<void> {
    await this.patch(
      "keres_workspaces",
      `workspace_id=eq.${encodeURIComponent(workspace.workspaceId)}`,
      {
        name: workspace.name,
        status: workspace.status,
        settings: workspace.settings,
        updated_at: iso(workspace.updatedAtMs),
      },
    );
  }

  async listWorkspaceMembers(workspaceId: string): Promise<WorkspaceMember[]> {
    const rows = await this.rows<WorkspaceMemberRow>(
      `/keres_workspace_members?workspace_id=eq.${encodeURIComponent(workspaceId)}&select=*`,
    );
    return rows.map(workspaceMemberFromRow);
  }

  async getWorkspaceMember(
    workspaceId: string,
    accountId: string,
  ): Promise<WorkspaceMember | null> {
    const rows = await this.rows<WorkspaceMemberRow>(
      `/keres_workspace_members?workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&account_id=eq.${encodeURIComponent(accountId)}&select=*&limit=1`,
    );
    return rows[0] ? workspaceMemberFromRow(rows[0]) : null;
  }

  async upsertWorkspaceMember(member: WorkspaceMember): Promise<void> {
    await this.upsert(
      "keres_workspace_members",
      workspaceMemberToRow(member),
      "workspace_id,account_id",
    );
  }

  async deleteWorkspaceMember(workspaceId: string, accountId: string): Promise<void> {
    await this.remove(
      "keres_workspace_members",
      `workspace_id=eq.${encodeURIComponent(workspaceId)}&account_id=eq.${encodeURIComponent(accountId)}`,
    );
  }

  async appendAudit(entry: TenancyAuditEntry): Promise<void> {
    await this.insert("keres_tenancy_audit", {
      event_id: entry.eventId,
      org_id: entry.orgId,
      workspace_id: entry.workspaceId,
      actor_id: entry.actorId,
      actor_type: entry.actorType,
      action: entry.action,
      resource_type: entry.resourceType,
      resource_id: entry.resourceId,
      result: entry.result,
      request_id: entry.requestId,
      metadata: sanitizeMetadata(entry.metadata),
      created_at: iso(entry.createdAtMs),
    });
  }

  async listAudit(orgId: string, limit: number): Promise<TenancyAuditEntry[]> {
    const rows = await this.rows<AuditRow>(
      `/keres_tenancy_audit?org_id=eq.${encodeURIComponent(orgId)}` +
        `&select=*&order=created_at.desc&limit=${Math.max(1, Math.min(limit, 200))}`,
    );
    return rows.map(auditFromRow);
  }
}

function orgFromRow(row: OrgRow): Organization {
  return {
    orgId: row.org_id,
    ownerAccountId: row.owner_account_id,
    name: row.name,
    plan: row.plan === "pro" ? "pro" : "free",
    createdAtMs: Date.parse(row.created_at),
    updatedAtMs: Date.parse(row.updated_at),
  };
}
function orgToRow(org: Organization): Record<string, unknown> {
  return {
    org_id: org.orgId,
    owner_account_id: org.ownerAccountId,
    name: org.name,
    plan: org.plan,
    created_at: iso(org.createdAtMs),
    updated_at: iso(org.updatedAtMs),
  };
}
function membershipFromRow(row: MembershipRow): Membership {
  return {
    orgId: row.org_id,
    accountId: row.account_id,
    role: role(row.role),
    status: row.status === "invited" || row.status === "suspended" ? row.status : "active",
    createdAtMs: Date.parse(row.created_at),
    updatedAtMs: Date.parse(row.updated_at),
  };
}
function membershipToRow(membership: Membership): Record<string, unknown> {
  return {
    org_id: membership.orgId,
    account_id: membership.accountId,
    role: membership.role,
    status: membership.status,
    created_at: iso(membership.createdAtMs),
    updated_at: iso(membership.updatedAtMs),
  };
}
function workspaceFromRow(row: WorkspaceRow): Workspace {
  return {
    workspaceId: row.workspace_id,
    orgId: row.org_id,
    name: row.name,
    createdBy: row.created_by ?? "",
    status: (row.status === "paused" || row.status === "archived"
      ? row.status
      : "active") as WorkspaceStatus,
    settings: (row.settings ?? {}) as Workspace["settings"],
    createdAtMs: Date.parse(row.created_at),
    updatedAtMs: Date.parse(row.updated_at),
  };
}
function workspaceToRow(workspace: Workspace): Record<string, unknown> {
  return {
    workspace_id: workspace.workspaceId,
    org_id: workspace.orgId,
    name: workspace.name,
    created_by: workspace.createdBy || null,
    status: workspace.status,
    settings: workspace.settings,
    created_at: iso(workspace.createdAtMs),
    updated_at: iso(workspace.updatedAtMs),
  };
}
function workspaceMemberFromRow(row: WorkspaceMemberRow): WorkspaceMember {
  return {
    workspaceId: row.workspace_id,
    accountId: row.account_id,
    role: role(row.role),
    createdAtMs: Date.parse(row.created_at),
    updatedAtMs: Date.parse(row.updated_at),
  };
}
function workspaceMemberToRow(member: WorkspaceMember): Record<string, unknown> {
  return {
    workspace_id: member.workspaceId,
    account_id: member.accountId,
    role: member.role,
    created_at: iso(member.createdAtMs),
    updated_at: iso(member.updatedAtMs),
  };
}
function auditFromRow(row: AuditRow): TenancyAuditEntry {
  return {
    eventId: row.event_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    actorId: row.actor_id,
    actorType:
      row.actor_type === "client_seat" || row.actor_type === "system" ? row.actor_type : "account",
    action: row.action,
    resourceType: row.resource_type,
    resourceId: row.resource_id,
    result: row.result === "denied" || row.result === "error" ? row.result : "allowed",
    requestId: row.request_id,
    metadata: row.metadata ?? {},
    createdAtMs: Date.parse(row.created_at),
  };
}

/** Role/status unions kept here so callers never need raw SQL literals. */
export function isActiveMembership(membership: Membership): boolean {
  return membership.status === "active";
}

export function membershipStatus(value: string): MembershipStatus {
  return value === "invited" || value === "suspended" ? value : "active";
}
