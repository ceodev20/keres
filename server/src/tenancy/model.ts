// Tenancy model (Stage 32A, ADR-079).
//
// Organization = tenant (agency). Workspace = primary isolation boundary
// (client). Accounts are authentication/billing identities and may belong to
// many organizations. Authorization is fail-closed:
//   account -> active org membership -> workspace grant -> permission.

export type OrgRole = "owner" | "admin" | "manager" | "operator" | "developer" | "viewer";

export const ORG_ROLES: OrgRole[] = [
  "owner",
  "admin",
  "manager",
  "operator",
  "developer",
  "viewer",
];

export type MembershipStatus = "active" | "invited" | "suspended";
export type WorkspaceStatus = "active" | "paused" | "archived";

export type Permission =
  | "organization.read"
  | "organization.manage"
  | "organization.billing"
  | "member.manage"
  | "workspace.read"
  | "workspace.manage"
  | "profile.read"
  | "profile.write"
  | "profile.launch"
  | "agent.execute"
  | "task.read"
  | "task.manage"
  | "schedule.manage"
  | "cloud.read"
  | "cloud.manage"
  | "cloud.run"
  | "files.read"
  | "files.write"
  | "message.read"
  | "message.send"
  | "client_key.manage"
  | "audit.read"
  | "settings.manage";

const READ_ONLY: Permission[] = [
  "organization.read",
  "workspace.read",
  "profile.read",
  "task.read",
  "cloud.read",
  "files.read",
  "message.read",
  "audit.read",
];

const OPERATOR: Permission[] = [
  ...READ_ONLY,
  "profile.launch",
  "agent.execute",
  "task.manage",
  "schedule.manage",
  "cloud.run",
  "files.write",
];

const MANAGER: Permission[] = [
  ...OPERATOR,
  "workspace.manage",
  "profile.write",
  "cloud.manage",
  "message.send",
  "client_key.manage",
];

const DEVELOPER: Permission[] = [
  ...READ_ONLY,
  "task.manage",
  "cloud.manage",
  "files.write",
  "message.send",
];

const ADMIN: Permission[] = [...MANAGER, "organization.manage", "member.manage", "settings.manage"];

const OWNER: Permission[] = [...ADMIN, "organization.billing"];

const ROLE_PERMISSIONS: Record<OrgRole, ReadonlySet<Permission>> = {
  owner: new Set(OWNER),
  admin: new Set(ADMIN),
  manager: new Set(MANAGER),
  operator: new Set(OPERATOR),
  developer: new Set(DEVELOPER),
  viewer: new Set(READ_ONLY),
};

export function parseOrgRole(value: unknown): OrgRole | null {
  return typeof value === "string" && (ORG_ROLES as string[]).includes(value)
    ? (value as OrgRole)
    : null;
}

export function parseMembershipStatus(value: unknown): MembershipStatus | null {
  return value === "active" || value === "invited" || value === "suspended" ? value : null;
}

export function parseWorkspaceStatus(value: unknown): WorkspaceStatus | null {
  return value === "active" || value === "paused" || value === "archived" ? value : null;
}

export function permissionsForRole(role: OrgRole): ReadonlySet<Permission> {
  return ROLE_PERMISSIONS[role];
}

export function roleCan(role: OrgRole, permission: Permission): boolean {
  return ROLE_PERMISSIONS[role].has(permission);
}

export function isOrgAdministrator(role: OrgRole): boolean {
  return role === "owner" || role === "admin";
}

export interface Organization {
  orgId: string;
  ownerAccountId: string;
  name: string;
  plan: "free" | "pro";
  createdAtMs: number;
  updatedAtMs: number;
}

export interface Membership {
  orgId: string;
  accountId: string;
  role: OrgRole;
  status: MembershipStatus;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface Workspace {
  workspaceId: string;
  orgId: string;
  name: string;
  createdBy: string;
  status: WorkspaceStatus;
  settings: WorkspaceSettings;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface WorkspaceMember {
  workspaceId: string;
  accountId: string;
  role: OrgRole;
  createdAtMs: number;
  updatedAtMs: number;
}

/** Client-facing availability windows. All fields are optional. */
export interface WorkspaceAvailability {
  mode: "always" | "scheduled" | "paused";
  timezone: string;
  windows: Array<{ days: number[]; startMinute: number; endMinute: number }>;
  pauseClientAccess: boolean;
  pauseExecution: boolean;
  pausedUntilMs: number;
  reason: string;
}

export interface WorkspaceSettings {
  personal?: boolean;
  availability?: WorkspaceAvailability;
  [key: string]: unknown;
}

export const DEFAULT_AVAILABILITY: WorkspaceAvailability = {
  mode: "always",
  timezone: "UTC",
  windows: [],
  pauseClientAccess: false,
  pauseExecution: false,
  pausedUntilMs: 0,
  reason: "",
};

export function availabilityOf(workspace: Workspace): WorkspaceAvailability {
  return { ...DEFAULT_AVAILABILITY, ...(workspace.settings.availability ?? {}) };
}

/**
 * True when the workspace currently blocks clients and/or execution. A
 * scheduled window counts as paused inside the window; a manual pause counts
 * until `pausedUntilMs` (0 = until explicitly resumed).
 */
export function availabilityState(
  workspace: Workspace,
  nowMs: number,
): { clientBlocked: boolean; executionBlocked: boolean; untilMs: number } {
  const availability = availabilityOf(workspace);
  const manual = availability.mode === "paused";
  const manualActive =
    manual && (availability.pausedUntilMs === 0 || nowMs < availability.pausedUntilMs);
  let inWindow = false;
  let untilMs = 0;
  if (availability.mode === "scheduled" && availability.windows.length > 0) {
    const local = new Date(nowMs + offsetFor(availability.timezone, nowMs));
    const day = local.getUTCDay();
    const minute = local.getUTCHours() * 60 + local.getUTCMinutes();
    for (const window of availability.windows) {
      if (!window.days.includes(day)) continue;
      const wraps = window.endMinute <= window.startMinute;
      const inside = wraps
        ? minute >= window.startMinute || minute < window.endMinute
        : minute >= window.startMinute && minute < window.endMinute;
      if (inside) {
        inWindow = true;
        const endMinute = wraps ? window.endMinute : window.endMinute;
        untilMs = nowMs + ((endMinute - minute + 1440) % 1440) * 60_000;
        break;
      }
    }
  }
  return {
    clientBlocked: availability.pauseClientAccess && (manualActive || inWindow),
    executionBlocked: availability.pauseExecution && (manualActive || inWindow),
    untilMs: manualActive ? availability.pausedUntilMs : untilMs,
  };
}

function offsetFor(timezone: string, nowMs: number): number {
  try {
    const formatter = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      timeZoneName: "shortOffset",
      hour12: false,
    });
    const part = formatter
      .formatToParts(new Date(nowMs))
      .find((entry) => entry.type === "timeZoneName");
    const match = /^GMT([+-])(\d{1,2})(?::(\d{2}))?$/.exec(part?.value ?? "");
    if (!match) return 0;
    const sign = match[1] === "-" ? -1 : 1;
    return sign * (Number(match[2]) * 60 + Number(match[3] ?? 0)) * 60_000;
  } catch {
    return 0;
  }
}

export const ORG_ID_RE = /^[A-Za-z0-9:._-]{1,128}$/;

export function validOrgId(value: unknown): value is string {
  return typeof value === "string" && ORG_ID_RE.test(value);
}

export function validWorkspaceId(value: unknown): value is string {
  return typeof value === "string" && ORG_ID_RE.test(value);
}

export function newOrgId(): string {
  return `org_${randomId()}`;
}

export function newWorkspaceId(): string {
  return `ws_${randomId()}`;
}

export function personalOrgId(accountId: string): string {
  return `org_personal_${accountId.replace(/-/g, "")}`;
}

export function personalWorkspaceId(accountId: string): string {
  return `ws_personal_${accountId.replace(/-/g, "")}`;
}

function randomId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) =>
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".charAt(byte % 62),
  ).join("");
}
