// Managed integration usage ledger (ADR-072). Free accounts get a monthly
// execution allowance; Pro is unlimited. Execution runs are counted here so
// the shared platform Composio key cannot be abused. Reads are never metered.
//
// Supabase is authoritative in production. Hermetic tests and unconfigured
// deployments fall back to a per-isolate map (never used for billing).

import type { Env } from "../types.js";
import { configured } from "../supabase.js";

export interface IntegrationUsage {
  used: number;
  /** null = unlimited. */
  quota: number | null;
  month: string;
}

const memory = new Map<string, number>();

/** UTC calendar month bucket, e.g. "2026-11". */
export function usageMonth(now: number): string {
  return new Date(now).toISOString().slice(0, 7);
}

export function monthlyQuota(plan: string | null | undefined): number | null {
  return plan === "plus" || plan === "pro" ? null : 10;
}

function serviceHeaders(env: Env): Record<string, string> {
  const key = env.SUPABASE_SERVICE_ROLE_KEY ?? "";
  return { apikey: key, authorization: `Bearer ${key}`, "content-type": "application/json" };
}

function usable(env: Env): boolean {
  return configured(env) && Boolean(env.SUPABASE_URL && env.SUPABASE_SERVICE_ROLE_KEY);
}

function memoryKey(accountId: string, month: string): string {
  return `${accountId}:${month}`;
}

export async function readUsage(env: Env, accountId: string, month: string): Promise<number> {
  if (!usable(env)) return memory.get(memoryKey(accountId, month)) ?? 0;
  const url =
    `${env.SUPABASE_URL}/rest/v1/keres_integration_usage` +
    `?account_id=eq.${encodeURIComponent(accountId)}&month=eq.${encodeURIComponent(month)}` +
    `&select=runs&limit=1`;
  try {
    const res = await fetch(url, { headers: serviceHeaders(env) });
    if (!res.ok) return memory.get(memoryKey(accountId, month)) ?? 0;
    const rows = (await res.json()) as Array<{ runs?: number }>;
    return Math.max(0, Number(rows[0]?.runs ?? 0));
  } catch {
    return memory.get(memoryKey(accountId, month)) ?? 0;
  }
}

async function writeUsage(env: Env, accountId: string, month: string, runs: number): Promise<void> {
  if (!usable(env)) {
    memory.set(memoryKey(accountId, month), runs);
    return;
  }
  const url = `${env.SUPABASE_URL}/rest/v1/keres_integration_usage?on_conflict=account_id,month`;
  try {
    await fetch(url, {
      method: "POST",
      headers: {
        ...serviceHeaders(env),
        prefer: "resolution=merge-duplicates,return=minimal",
      },
      body: JSON.stringify([
        { account_id: accountId, month, runs, updated_at: new Date().toISOString() },
      ]),
    });
  } catch {
    // Best effort: the execution itself already happened; the next call
    // re-reads the durable row.
  }
}

export async function usageFor(
  env: Env,
  accountId: string,
  plan: string | null | undefined,
  now: number,
): Promise<IntegrationUsage> {
  const month = usageMonth(now);
  return { used: await readUsage(env, accountId, month), quota: monthlyQuota(plan), month };
}

/** Increment after a successful execution. */
export async function noteExecution(env: Env, accountId: string, now: number): Promise<void> {
  const month = usageMonth(now);
  const used = await readUsage(env, accountId, month);
  await writeUsage(env, accountId, month, used + 1);
}
