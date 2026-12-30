// Supabase REST persistence for PWA approval relay. Service-role only.
import type { Env } from "../types.js";
import { randomToken } from "./auth.js";

export interface ApprovalRow {
  id: string;
  accountId: string;
  workspaceId: string;
  executionId: string;
  agentId: string;
  tool: string;
  risk: string;
  reason: string;
  preview: string;
  state: "pending" | "approved" | "denied" | "cancelled" | "expired";
  decision: string;
  createdAt: string;
  expiresAt: string;
  decidedAt: string | null;
  decidedBy: string;
}

export interface CreateApprovalInput {
  accountId: string;
  workspaceId?: string;
  executionId: string;
  agentId?: string;
  tool: string;
  risk?: string;
  reason?: string;
  preview?: string;
  ttlMs?: number;
}

function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
  };
}

function restBase(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1/keres_pwa_approvals`;
}

function fromRow(raw: Record<string, unknown>): ApprovalRow {
  return {
    id: String(raw.id ?? ""),
    accountId: String(raw.account_id ?? ""),
    workspaceId: String(raw.workspace_id ?? ""),
    executionId: String(raw.execution_id ?? ""),
    agentId: String(raw.agent_id ?? ""),
    tool: String(raw.tool ?? ""),
    risk: String(raw.risk ?? "normal"),
    reason: String(raw.reason ?? ""),
    preview: String(raw.preview ?? ""),
    state: (raw.state as ApprovalRow["state"]) ?? "pending",
    decision: String(raw.decision ?? ""),
    createdAt: String(raw.created_at ?? ""),
    expiresAt: String(raw.expires_at ?? ""),
    decidedAt: raw.decided_at ? String(raw.decided_at) : null,
    decidedBy: String(raw.decided_by ?? ""),
  };
}

export async function createApproval(
  env: Env,
  input: CreateApprovalInput,
): Promise<ApprovalRow | null> {
  const id = `apr_${randomToken(12)}`;
  const now = Date.now();
  const ttl = Math.min(Math.max(input.ttlMs ?? 300_000, 30_000), 900_000);
  const row = {
    id,
    account_id: input.accountId,
    workspace_id: input.workspaceId ?? "",
    execution_id: input.executionId,
    agent_id: input.agentId ?? "",
    tool: input.tool,
    risk: input.risk ?? "normal",
    reason: (input.reason ?? "").slice(0, 500),
    preview: (input.preview ?? "").slice(0, 2000),
    state: "pending",
    decision: "",
    created_at: new Date(now).toISOString(),
    expires_at: new Date(now + ttl).toISOString(),
  };
  const res = await fetch(restBase(env), {
    method: "POST",
    headers: { ...headers(env), Prefer: "return=representation" },
    body: JSON.stringify(row),
  });
  if (!res.ok) return null;
  const rows = (await res.json()) as Record<string, unknown>[];
  return rows[0] ? fromRow(rows[0]) : null;
}

export async function listApprovals(
  env: Env,
  accountId: string,
  workspaceId: string,
  view = "pending",
): Promise<ApprovalRow[]> {
  const params = new URLSearchParams();
  params.set("select", "*");
  params.set("account_id", `eq.${accountId}`);
  if (workspaceId) params.set("workspace_id", `eq.${workspaceId}`);
  if (view !== "all") {
    params.set("state", "eq.pending");
    params.set("expires_at", `gt.${new Date().toISOString()}`);
  }
  params.set("order", "created_at.desc");
  params.set("limit", "100");
  const res = await fetch(`${restBase(env)}?${params.toString()}`, { headers: headers(env) });
  if (!res.ok) return [];
  const rows = (await res.json()) as Record<string, unknown>[];
  return rows.map(fromRow);
}

export async function getApproval(
  env: Env,
  accountId: string,
  workspaceId: string,
  id: string,
): Promise<ApprovalRow | null> {
  const params = new URLSearchParams();
  params.set("select", "*");
  params.set("id", `eq.${id}`);
  params.set("account_id", `eq.${accountId}`);
  if (workspaceId) params.set("workspace_id", `eq.${workspaceId}`);
  const res = await fetch(`${restBase(env)}?${params.toString()}`, { headers: headers(env) });
  if (!res.ok) return null;
  const rows = (await res.json()) as Record<string, unknown>[];
  return rows[0] ? fromRow(rows[0]) : null;
}

export async function decideApproval(
  env: Env,
  accountId: string,
  workspaceId: string,
  id: string,
  decision: "approved" | "denied",
  decidedBy: string,
): Promise<ApprovalRow | null> {
  const params = new URLSearchParams();
  params.set("id", `eq.${id}`);
  params.set("account_id", `eq.${accountId}`);
  if (workspaceId) params.set("workspace_id", `eq.${workspaceId}`);
  params.set("state", "eq.pending");
  params.set("expires_at", `gt.${new Date().toISOString()}`);
  const patch = {
    state: decision,
    decision,
    decided_at: new Date().toISOString(),
    decided_by: decidedBy,
    preview: "",
  };
  const res = await fetch(`${restBase(env)}?${params.toString()}`, {
    method: "PATCH",
    headers: { ...headers(env), Prefer: "return=representation" },
    body: JSON.stringify(patch),
  });
  if (!res.ok) return null;
  const rows = (await res.json()) as Record<string, unknown>[];
  return rows[0] ? fromRow(rows[0]) : null;
}

export async function cancelApproval(
  env: Env,
  accountId: string,
  workspaceId: string,
  id: string,
): Promise<ApprovalRow | null> {
  const params = new URLSearchParams();
  params.set("id", `eq.${id}`);
  params.set("account_id", `eq.${accountId}`);
  params.set("workspace_id", `eq.${workspaceId}`);
  params.set("state", "eq.pending");
  const res = await fetch(`${restBase(env)}?${params.toString()}`, {
    method: "PATCH",
    headers: { ...headers(env), Prefer: "return=representation" },
    body: JSON.stringify({
      state: "cancelled",
      decision: "cancelled",
      decided_at: new Date().toISOString(),
      preview: "",
    }),
  });
  if (!res.ok) return null;
  const rows = (await res.json()) as Record<string, unknown>[];
  return rows[0] ? fromRow(rows[0]) : null;
}
