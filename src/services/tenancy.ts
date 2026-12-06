import { invoke } from "@tauri-apps/api/core";

export interface WorkspaceAvailability {
  mode: "always" | "scheduled" | "paused";
  timezone: string;
  windows: Array<{ days: number[]; startMinute: number; endMinute: number }>;
  pauseClientAccess: boolean;
  pauseExecution: boolean;
  pausedUntilMs: number;
  reason: string;
}

export interface TenancyWorkspace {
  workspaceId: string;
  orgId: string;
  name: string;
  status: string;
  personal: boolean;
  availability: WorkspaceAvailability | null;
  llmRoutingMode?: string;
  creditBudget?: number;
  role: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface TenancyOrg {
  org: { orgId: string; name: string; plan: string };
  role: string;
  workspaces: TenancyWorkspace[];
}

export interface ClientAccessKey {
  keyId: string;
  orgId: string;
  workspaceId: string;
  label: string;
  role: "viewer" | "operator";
  status: "active" | "consumed" | "revoked" | "expired";
  expiresAtMs: number;
  createdAtMs: number;
  consumedAtMs: number | null;
  lastUsedAtMs: number | null;
  revokedAtMs: number | null;
  code?: string;
}

export interface ClientSeat {
  seatId: string;
  label: string;
  role: "viewer" | "operator";
  status: "setup" | "active" | "revoked";
  deviceName: string;
  createdAtMs: number;
  lastSeenAtMs: number | null;
  revokedAtMs: number | null;
}

export interface CreditSummary {
  wallet: { orgId: string; balanceCredits: number; reservedCredits: number; updatedAtMs: number };
  lots?: Array<{
    lotId: string;
    sourceKind: string;
    sourceRef?: string;
    creditsTotal?: number;
    creditsRemaining: number;
    expiresAtMs?: number;
    createdAtMs?: number;
    revokedAtMs?: number;
  }>;
  ledger: Array<{
    entryId: string;
    kind: string;
    credits: number;
    workspaceId: string;
    runId: string;
    createdAtMs: number;
  }>;
}

interface TenancyResponse {
  organizations: TenancyOrg[];
}

export async function listTenancy(): Promise<TenancyOrg[]> {
  const response = await invoke<TenancyResponse>("tenancy_list");
  return response.organizations ?? [];
}

export async function updateWorkspaceSettings(
  orgId: string,
  workspaceId: string,
  settings: Record<string, unknown>,
): Promise<void> {
  await invoke("tenancy_update_workspace", { orgId, workspaceId, settings });
}

export async function createWorkspace(orgId: string, name: string): Promise<TenancyWorkspace> {
  return invoke<TenancyWorkspace>("tenancy_create_workspace", { orgId, name });
}

export async function updateWorkspaceInfo(
  orgId: string,
  workspaceId: string,
  input: { name?: string; status?: string },
): Promise<void> {
  await invoke("tenancy_update_workspace_info", {
    orgId,
    workspaceId,
    name: input.name ?? null,
    status: input.status ?? null,
  });
}

export async function listClientKeys(
  orgId: string,
  workspaceId: string,
): Promise<ClientAccessKey[]> {
  const result = await invoke<{ keys: ClientAccessKey[] }>("tenancy_client_keys_list", {
    orgId,
    workspaceId,
  });
  return result.keys ?? [];
}

export async function createClientKey(
  orgId: string,
  workspaceId: string,
  input: { label: string; role: "viewer" | "operator"; expiresInDays: number },
): Promise<ClientAccessKey> {
  return invoke<ClientAccessKey>("tenancy_client_key_create", {
    orgId,
    workspaceId,
    label: input.label,
    role: input.role,
    expiresInDays: input.expiresInDays,
  });
}

export async function revokeClientKey(
  orgId: string,
  workspaceId: string,
  keyId: string,
): Promise<void> {
  await invoke("tenancy_client_key_revoke", { orgId, workspaceId, keyId });
}

export async function listClientSeats(
  orgId: string,
  workspaceId: string,
): Promise<ClientSeat[]> {
  const result = await invoke<{ seats: ClientSeat[] }>("tenancy_client_seats_list", {
    orgId,
    workspaceId,
  });
  return result.seats ?? [];
}

export async function revokeClientSeat(
  orgId: string,
  workspaceId: string,
  seatId: string,
): Promise<void> {
  await invoke("tenancy_client_seat_revoke", { orgId, workspaceId, seatId });
}

export async function setWorkspaceAvailability(
  orgId: string,
  workspaceId: string,
  availability: Partial<WorkspaceAvailability>,
): Promise<void> {
  await invoke("tenancy_set_availability", { orgId, workspaceId, availability });
}

export async function getCredits(orgId: string): Promise<CreditSummary> {
  return invoke<CreditSummary>("tenancy_credits", { orgId });
}
