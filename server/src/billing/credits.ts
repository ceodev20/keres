// Cost-anchored credit ledger (Stage 32E, ADR-081).
//
// Raw cost is measured in USD; credits are a display transform:
//   1 credit = $0.001 retail, credits = ceil(raw_usd * markup * 1000).
// Wallets belong to organizations. Holds reserve before a run and settle
// into an append-only ledger. Balances never go negative.

import type { Env } from "../types.js";
import {
  APP_ACTION_CREDITS,
  BOOT_ALLOWANCE_SECONDS,
  COMPUTE_CREDITS_PER_MINUTE,
  COMPUTE_MARKUP,
  COMPUTE_USD_PER_SECOND,
  CREDIT_USD,
  DEFAULT_HOLD_CREDITS,
  FREE_AI_MONTHLY_CREDITS,
  MINIMUM_RUN_CREDITS,
  PASS_THROUGH_MARKUP,
  SERVICE_MARKUP,
  computeHoldCredits,
  monthEndMs,
  monthKey,
  serviceMarkup,
} from "./rates.js";

export {
  APP_ACTION_CREDITS,
  BOOT_ALLOWANCE_SECONDS,
  COMPUTE_CREDITS_PER_MINUTE,
  COMPUTE_MARKUP,
  COMPUTE_USD_PER_SECOND,
  CREDIT_USD,
  DEFAULT_HOLD_CREDITS,
  FREE_AI_MONTHLY_CREDITS,
  MINIMUM_RUN_CREDITS,
  PASS_THROUGH_MARKUP,
  SERVICE_MARKUP,
  computeHoldCredits,
  monthEndMs,
  monthKey,
  serviceMarkup,
};

export type UsageKind = "compute" | "llm_input" | "llm_cached" | "llm_output" | "tool";
export type LedgerKind = "topup" | "hold" | "release" | "debit" | "adjust";
export type HoldStatus = "active" | "settled" | "released" | "expired";

export const DEFAULT_MARKUP = COMPUTE_MARKUP;

/** Approved COGS rates (USD per unit). */
export const UNIT_COSTS: Record<UsageKind, number> = {
  compute: COMPUTE_USD_PER_SECOND,
  llm_input: 0.3 / 1_000_000,
  llm_cached: 0.006 / 1_000_000,
  llm_output: 1.2 / 1_000_000,
  // Blended Composio managed-app cost; 5 credits at the 2x pass-through rate.
  tool: 0.0025,
};

/** Per-kind markup: compute 3x, pass-through services 2x. */
export function markupForKind(kind: UsageKind, baseMarkup: number): number {
  if (kind === "compute") return serviceMarkup("compute", baseMarkup);
  if (kind === "tool") return serviceMarkup("tool", baseMarkup);
  return serviceMarkup("llm", baseMarkup);
}

function allowedRestrictions(events: UsageEvent[]): string[] {
  return events.every((event) => event.kind.startsWith("llm_")) ? ["", "ai"] : [""];
}

export interface UsageEvent {
  kind: UsageKind;
  quantity: number;
  /**
   * Multiplier for units whose price depends on the machine (compute only):
   * 0.5 = Efficient, 1 = Balanced, 2 = Power. Defaults to 1.
   */
  weight?: number;
}

export interface Wallet {
  orgId: string;
  balanceCredits: number;
  reservedCredits: number;
  updatedAtMs: number;
  /** Optimistic concurrency version; bumped by every atomic commit. */
  version?: number;
}

export type LotSource = "plan" | "pack" | "trial" | "admin" | "refund" | "legacy" | "free_ai";

export interface CreditLot {
  lotId: string;
  orgId: string;
  sourceKind: LotSource;
  sourceRef: string;
  creditsTotal: number;
  creditsRemaining: number;
  expiresAtMs: number;
  createdAtMs: number;
  revokedAtMs: number;
  /** "" = any service; "ai" = Managed AI only (Free AI allowance). */
  restrictedTo?: string;
}

export interface CreditHold {
  holdId: string;
  orgId: string;
  workspaceId: string;
  runId: string;
  credits: number;
  status: HoldStatus;
  createdAtMs: number;
  expiresAtMs: number;
  closedAtMs: number;
}

export interface LedgerEntry {
  entryId: string;
  orgId: string;
  workspaceId: string;
  runId: string;
  kind: LedgerKind;
  credits: number;
  breakdown: Record<string, unknown>;
  idempotencyKey: string;
  createdAtMs: number;
  lotId?: string;
  providerRef?: string;
  balanceAfter?: number;
  actorType?: string;
  actorId?: string;
  reason?: string;
  holdId?: string;
  jobId?: string;
  sessionId?: string;
  provider?: string;
  providerModel?: string;
  providerCostMicros?: number;
  retailCostMicros?: number;
  pricingVersion?: string;
  requestId?: string;
  scope?: string;
  service?: string;
  unit?: string;
  quantity?: number;
  rate?: string;
  balanceBefore?: number;
  reservedBefore?: number;
  billingMode?: string;
}

export interface PlanLotReconciliation {
  orgId: string;
  walletBefore: Wallet;
  walletAfter: Wallet;
  keepLotId: string | null;
  keepSourceRef: string | null;
  revoke: Array<{
    lotId: string;
    sourceRef: string;
    creditsTotal: number;
    creditsRemaining: number;
    createdAtMs: number;
    expiresAtMs: number;
  }>;
  applied: boolean;
}

export interface CreditCommit {
  orgId: string;
  expectedVersion: number;
  wallet: Wallet;
  lots?: CreditLot[];
  hold?: CreditHold | null;
  ledger?: LedgerEntry | null;
}

export interface CreditCommitResult {
  ok: boolean;
  conflict?: boolean;
  already?: boolean;
  version: number;
  wallet: Wallet;
}

export interface CreditStore {
  getWallet(orgId: string): Promise<Wallet | null>;
  saveWallet(wallet: Wallet): Promise<void>;
  getHold(holdId: string): Promise<CreditHold | null>;
  findHoldByRun(orgId: string, runId: string): Promise<CreditHold | null>;
  saveHold(hold: CreditHold): Promise<void>;
  listHolds(orgId: string, status: HoldStatus): Promise<CreditHold[]>;
  appendLedger(entry: LedgerEntry): Promise<boolean>;
  ledgerByKey(key: string): Promise<LedgerEntry | null>;
  listLedger(orgId: string, limit: number): Promise<LedgerEntry[]>;
  listLedgerForWorkspace(orgId: string, workspaceId: string, limit: number): Promise<LedgerEntry[]>;
  /** Every ledger row for invariants and exact budget sums. */
  listAllLedger(orgId: string): Promise<LedgerEntry[]>;
  listOrgIds(): Promise<string[]>;

  getLot(lotId: string): Promise<CreditLot | null>;
  findLotBySource(sourceKind: string, sourceRef: string): Promise<CreditLot | null>;
  saveLot(lot: CreditLot): Promise<void>;
  listLots(orgId: string): Promise<CreditLot[]>;

  /** Global install+account+month gate for Free AI grants. */
  claimFreeAiGrant(input: {
    orgId: string;
    accountId: string;
    installId: string;
    month: string;
    limit: number;
    nowMs: number;
  }): Promise<{ allowed: boolean; reason: "granted" | "account_used" | "install_used" }>;

  /** One atomic wallet + lots + hold + ledger transaction. */
  commit(input: CreditCommit): Promise<CreditCommitResult>;
}

export class CreditError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

export interface CostResult {
  rawUsd: number;
  retailUsd: number;
  credits: number;
  breakdown: Record<
    string,
    { quantity: number; weight?: number; rawUsd: number; retailUsd: number; credits: number }
  >;
}

export function costOf(events: UsageEvent[], markup = DEFAULT_MARKUP): CostResult {
  const safeMarkup = Number.isFinite(markup) && markup > 0 ? markup : DEFAULT_MARKUP;
  const breakdown: CostResult["breakdown"] = {};
  let rawUsd = 0;
  let retailUsd = 0;
  for (const event of events) {
    const quantity = Number.isFinite(event.quantity) && event.quantity > 0 ? event.quantity : 0;
    if (quantity === 0) continue;
    const weight =
      Number.isFinite(event.weight) && (event.weight ?? 0) > 0 ? (event.weight as number) : 1;
    const raw = quantity * UNIT_COSTS[event.kind] * weight;
    const eventMarkup = markupForKind(event.kind, safeMarkup);
    const retail = raw * eventMarkup;
    rawUsd += raw;
    retailUsd += retail;
    const current = breakdown[event.kind] ?? {
      quantity: 0,
      weight,
      rawUsd: 0,
      retailUsd: 0,
      credits: 0,
    };
    current.quantity += quantity;
    current.rawUsd += raw;
    current.retailUsd += retail;
    current.credits = Math.ceil(current.retailUsd / CREDIT_USD);
    breakdown[event.kind] = current;
  }
  return {
    rawUsd,
    retailUsd,
    credits: rawUsd > 0 ? Math.max(1, Math.ceil(retailUsd / CREDIT_USD)) : 0,
    breakdown,
  };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function newId(prefix: string, nowMs: number): string {
  const bytes = new Uint8Array(8);
  crypto.getRandomValues(bytes);
  return (
    `${prefix}_${nowMs.toString(36)}_` +
    Array.from(bytes, (byte) =>
      "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".charAt(byte % 62),
    ).join("")
  );
}

export class MemoryCreditStore implements CreditStore {
  private wallets = new Map<string, Wallet>();
  private holds = new Map<string, CreditHold>();
  private ledger: LedgerEntry[] = [];
  private keys = new Map<string, LedgerEntry>();
  private lots = new Map<string, CreditLot>();
  private freeAiAccounts = new Map<string, string>();
  private freeAiInstalls = new Map<string, string>();

  async getWallet(orgId: string): Promise<Wallet | null> {
    const found = this.wallets.get(orgId);
    return found ? clone(found) : null;
  }
  async saveWallet(wallet: Wallet): Promise<void> {
    this.wallets.set(wallet.orgId, clone(wallet));
  }
  async getHold(holdId: string): Promise<CreditHold | null> {
    const found = this.holds.get(holdId);
    return found ? clone(found) : null;
  }
  async findHoldByRun(orgId: string, runId: string): Promise<CreditHold | null> {
    for (const hold of this.holds.values()) {
      if (hold.orgId === orgId && hold.runId === runId) return clone(hold);
    }
    return null;
  }
  async saveHold(hold: CreditHold): Promise<void> {
    this.holds.set(hold.holdId, clone(hold));
  }
  async listHolds(orgId: string, status: HoldStatus): Promise<CreditHold[]> {
    return [...this.holds.values()]
      .filter((hold) => hold.orgId === orgId && hold.status === status)
      .map(clone);
  }
  async appendLedger(entry: LedgerEntry): Promise<boolean> {
    if (this.keys.has(entry.idempotencyKey)) return false;
    this.keys.set(entry.idempotencyKey, clone(entry));
    this.ledger.unshift(clone(entry));
    return true;
  }
  async ledgerByKey(key: string): Promise<LedgerEntry | null> {
    const found = this.keys.get(key);
    return found ? clone(found) : null;
  }
  async listLedger(orgId: string, limit: number): Promise<LedgerEntry[]> {
    return this.ledger
      .filter((entry) => entry.orgId === orgId)
      .slice(0, Math.max(1, Math.min(limit, 200)))
      .map(clone);
  }
  async listLedgerForWorkspace(
    orgId: string,
    workspaceId: string,
    limit: number,
  ): Promise<LedgerEntry[]> {
    return this.ledger
      .filter((entry) => entry.orgId === orgId && entry.workspaceId === workspaceId)
      .slice(0, Math.max(1, Math.min(limit, 200)))
      .map(clone);
  }
  async listAllLedger(orgId: string): Promise<LedgerEntry[]> {
    return this.ledger.filter((entry) => entry.orgId === orgId).map(clone);
  }
  async listOrgIds(): Promise<string[]> {
    return [...this.wallets.keys()];
  }
  async getLot(lotId: string): Promise<CreditLot | null> {
    const found = this.lots.get(lotId);
    return found ? clone(found) : null;
  }
  async findLotBySource(sourceKind: string, sourceRef: string): Promise<CreditLot | null> {
    for (const lot of this.lots.values()) {
      if (lot.sourceKind === sourceKind && lot.sourceRef === sourceRef) return clone(lot);
    }
    return null;
  }
  async saveLot(lot: CreditLot): Promise<void> {
    this.lots.set(lot.lotId, clone(lot));
  }
  async listLots(orgId: string): Promise<CreditLot[]> {
    return [...this.lots.values()]
      .filter((lot) => lot.orgId === orgId)
      .sort((a, b) => a.createdAtMs - b.createdAtMs)
      .map(clone);
  }
  async claimFreeAiGrant(input: {
    orgId: string;
    accountId: string;
    installId: string;
    month: string;
    limit: number;
    nowMs: number;
  }): Promise<{ allowed: boolean; reason: "granted" | "account_used" | "install_used" }> {
    const accountKey = `${input.accountId}:${input.month}`;
    const installKey = `${input.installId}:${input.month}`;
    if (this.freeAiAccounts.has(accountKey)) {
      return { allowed: false, reason: "account_used" };
    }
    if (this.freeAiInstalls.has(installKey)) {
      return { allowed: false, reason: "install_used" };
    }
    this.freeAiAccounts.set(accountKey, input.orgId);
    this.freeAiInstalls.set(installKey, input.orgId);
    return { allowed: true, reason: "granted" };
  }
  async commit(input: CreditCommit): Promise<CreditCommitResult> {
    const current = this.wallets.get(input.orgId) ?? {
      orgId: input.orgId,
      balanceCredits: 0,
      reservedCredits: 0,
      updatedAtMs: input.wallet.updatedAtMs,
      version: 0,
    };
    if (input.ledger && this.keys.has(input.ledger.idempotencyKey)) {
      return {
        ok: true,
        already: true,
        version: current.version ?? 0,
        wallet: clone(current),
      };
    }
    if ((current.version ?? 0) !== input.expectedVersion) {
      return {
        ok: false,
        conflict: true,
        version: current.version ?? 0,
        wallet: clone(current),
      };
    }
    const next: Wallet = { ...input.wallet, version: (current.version ?? 0) + 1 };
    this.wallets.set(input.orgId, clone(next));
    for (const lot of input.lots ?? []) this.lots.set(lot.lotId, clone(lot));
    if (input.hold) this.holds.set(input.hold.holdId, clone(input.hold));
    if (input.ledger) {
      const entry = clone(input.ledger);
      this.keys.set(entry.idempotencyKey, entry);
      this.ledger.unshift(entry);
    }
    return { ok: true, version: next.version ?? 0, wallet: clone(next) };
  }
}

// --- Supabase (service role) -------------------------------------------------

interface WalletRow {
  org_id: string;
  balance_credits: number;
  reserved_credits: number;
  updated_at: string;
  version?: number;
}
interface HoldRow {
  hold_id: string;
  org_id: string;
  workspace_id: string;
  run_id: string;
  credits: number;
  status: string;
  created_at: string;
  expires_at: string;
  closed_at: string | null;
}
interface LotRow {
  lot_id: string;
  org_id: string;
  source_kind: string;
  source_ref: string;
  credits_total: number;
  credits_remaining: number;
  expires_at_ms: number;
  created_at_ms: number;
  revoked_at_ms: number;
  restricted_to?: string | null;
}
interface LedgerRow {
  entry_id: string;
  org_id: string;
  workspace_id: string;
  run_id: string;
  kind: string;
  credits: number;
  breakdown: Record<string, unknown>;
  idempotency_key: string;
  created_at: string;
  lot_id?: string | null;
  provider_ref?: string | null;
  balance_after?: number | null;
  actor_type?: string | null;
  actor_id?: string | null;
  reason?: string | null;
  hold_id?: string | null;
  job_id?: string | null;
  session_id?: string | null;
  provider?: string | null;
  provider_model?: string | null;
  provider_cost_micros?: number | null;
  retail_cost_micros?: number | null;
  pricing_version?: string | null;
  request_id?: string | null;
}

function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "return=minimal",
  };
}
function base(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}
function iso(ms: number): string {
  return new Date(ms).toISOString();
}
function ms(value: string | null): number {
  return value ? Date.parse(value) || 0 : 0;
}

export class SupabaseCreditStore implements CreditStore {
  constructor(private env: Env) {}
  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${base(this.env)}${path}`, {
      ...init,
      headers: { ...headers(this.env), ...(init.headers ?? {}) },
    });
  }
  private async rows<T>(path: string): Promise<T[]> {
    const res = await this.request(path);
    if (!res.ok) {
      await res.text();
      throw new CreditError(
        "CREDIT_STORE_READ_FAILED",
        `Credit store read failed (${res.status}).`,
        503,
      );
    }
    return (await res.json()) as T[];
  }
  private async upsert(
    table: string,
    row: Record<string, unknown>,
    conflict: string,
  ): Promise<void> {
    const res = await this.request(`/${table}?on_conflict=${conflict}`, {
      method: "POST",
      headers: { Prefer: "resolution=merge-duplicates,return=minimal" },
      body: JSON.stringify(row),
    });
    if (!res.ok) {
      const detail = (await res.text()).slice(0, 240);
      throw new CreditError(
        "CREDIT_STORE_WRITE_FAILED",
        `Credit store write failed (${res.status}): ${detail}`,
        503,
      );
    }
  }

  async getWallet(orgId: string): Promise<Wallet | null> {
    const rows = await this.rows<WalletRow>(
      `/keres_credit_wallets?org_id=eq.${encodeURIComponent(orgId)}&select=*&limit=1`,
    );
    const row = rows[0];
    return row
      ? {
          orgId: row.org_id,
          balanceCredits: Number(row.balance_credits) || 0,
          reservedCredits: Number(row.reserved_credits) || 0,
          updatedAtMs: ms(row.updated_at),
          version: Number(row.version) || 0,
        }
      : null;
  }
  async saveWallet(wallet: Wallet): Promise<void> {
    await this.upsert(
      "keres_credit_wallets",
      {
        org_id: wallet.orgId,
        balance_credits: wallet.balanceCredits,
        reserved_credits: wallet.reservedCredits,
        updated_at: iso(wallet.updatedAtMs),
        version: wallet.version ?? 0,
      },
      "org_id",
    );
  }
  async getHold(holdId: string): Promise<CreditHold | null> {
    const rows = await this.rows<HoldRow>(
      `/keres_credit_holds?hold_id=eq.${encodeURIComponent(holdId)}&select=*&limit=1`,
    );
    return rows[0] ? holdFromRow(rows[0]) : null;
  }
  async findHoldByRun(orgId: string, runId: string): Promise<CreditHold | null> {
    const rows = await this.rows<HoldRow>(
      `/keres_credit_holds?org_id=eq.${encodeURIComponent(orgId)}` +
        `&run_id=eq.${encodeURIComponent(runId)}&select=*&order=created_at.desc&limit=1`,
    );
    return rows[0] ? holdFromRow(rows[0]) : null;
  }
  async saveHold(hold: CreditHold): Promise<void> {
    await this.upsert(
      "keres_credit_holds",
      {
        hold_id: hold.holdId,
        org_id: hold.orgId,
        workspace_id: hold.workspaceId,
        run_id: hold.runId,
        credits: hold.credits,
        status: hold.status,
        created_at: iso(hold.createdAtMs),
        expires_at: iso(hold.expiresAtMs),
        closed_at: hold.closedAtMs ? iso(hold.closedAtMs) : null,
      },
      "hold_id",
    );
  }
  async listHolds(orgId: string, status: HoldStatus): Promise<CreditHold[]> {
    const rows = await this.rows<HoldRow>(
      `/keres_credit_holds?org_id=eq.${encodeURIComponent(orgId)}` +
        `&status=eq.${status}&select=*&order=created_at.desc`,
    );
    return rows.map(holdFromRow);
  }
  async appendLedger(entry: LedgerEntry): Promise<boolean> {
    const res = await this.request("/keres_credit_ledger", {
      method: "POST",
      headers: { Prefer: "return=minimal" },
      body: JSON.stringify(ledgerRow(entry)),
    });
    if (res.status === 409) return false;
    if (!res.ok) {
      const detail = (await res.text()).slice(0, 240);
      throw new CreditError(
        "CREDIT_LEDGER_WRITE_FAILED",
        `Ledger write failed (${res.status}): ${detail}`,
        503,
      );
    }
    return true;
  }
  async ledgerByKey(key: string): Promise<LedgerEntry | null> {
    const rows = await this.rows<LedgerRow>(
      `/keres_credit_ledger?idempotency_key=eq.${encodeURIComponent(key)}&select=*&limit=1`,
    );
    return rows[0] ? ledgerFromRow(rows[0]) : null;
  }
  async listLedger(orgId: string, limit: number): Promise<LedgerEntry[]> {
    const rows = await this.rows<LedgerRow>(
      `/keres_credit_ledger?org_id=eq.${encodeURIComponent(orgId)}` +
        `&select=*&order=created_at.desc&limit=${Math.max(1, Math.min(limit, 200))}`,
    );
    return rows.map(ledgerFromRow);
  }
  async listLedgerForWorkspace(
    orgId: string,
    workspaceId: string,
    limit: number,
  ): Promise<LedgerEntry[]> {
    const rows = await this.rows<LedgerRow>(
      `/keres_credit_ledger?org_id=eq.${encodeURIComponent(orgId)}` +
        `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&select=*&order=created_at.desc&limit=${Math.max(1, Math.min(limit, 200))}`,
    );
    return rows.map(ledgerFromRow);
  }
  async listAllLedger(orgId: string): Promise<LedgerEntry[]> {
    const out: LedgerEntry[] = [];
    const page = 1000;
    let offset = 0;
    for (;;) {
      const rows = await this.rows<LedgerRow>(
        `/keres_credit_ledger?org_id=eq.${encodeURIComponent(orgId)}` +
          `&select=*&order=created_at.asc&limit=${page}&offset=${offset}`,
      );
      out.push(...rows.map(ledgerFromRow));
      if (rows.length < page) break;
      offset += page;
    }
    return out;
  }
  async listOrgIds(): Promise<string[]> {
    const rows = await this.rows<{ org_id: string }>(
      "/keres_credit_wallets?select=org_id&limit=10000",
    );
    return rows.map((row) => row.org_id);
  }
  async getLot(lotId: string): Promise<CreditLot | null> {
    const rows = await this.rows<LotRow>(
      `/keres_credit_lots?lot_id=eq.${encodeURIComponent(lotId)}&select=*&limit=1`,
    );
    return rows[0] ? lotFromRow(rows[0]) : null;
  }
  async findLotBySource(sourceKind: string, sourceRef: string): Promise<CreditLot | null> {
    const rows = await this.rows<LotRow>(
      `/keres_credit_lots?source_kind=eq.${encodeURIComponent(sourceKind)}` +
        `&source_ref=eq.${encodeURIComponent(sourceRef)}&select=*&limit=1`,
    );
    return rows[0] ? lotFromRow(rows[0]) : null;
  }
  async saveLot(lot: CreditLot): Promise<void> {
    await this.upsert(
      "keres_credit_lots",
      {
        lot_id: lot.lotId,
        org_id: lot.orgId,
        source_kind: lot.sourceKind,
        source_ref: lot.sourceRef,
        credits_total: lot.creditsTotal,
        credits_remaining: lot.creditsRemaining,
        expires_at_ms: lot.expiresAtMs,
        created_at_ms: lot.createdAtMs,
        revoked_at_ms: lot.revokedAtMs,
        restricted_to: lot.restrictedTo ?? "",
      },
      "lot_id",
    );
  }
  async listLots(orgId: string): Promise<CreditLot[]> {
    const rows = await this.rows<LotRow>(
      `/keres_credit_lots?org_id=eq.${encodeURIComponent(orgId)}&select=*&order=created_at_ms.asc`,
    );
    return rows.map(lotFromRow);
  }
  async claimFreeAiGrant(input: {
    orgId: string;
    accountId: string;
    installId: string;
    month: string;
    limit: number;
    nowMs: number;
  }): Promise<{ allowed: boolean; reason: "granted" | "account_used" | "install_used" }> {
    const res = await this.request("/rpc/keres_free_ai_claim", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        p_grant_id: newId("fag", input.nowMs),
        p_org_id: input.orgId,
        p_account_id: input.accountId,
        p_install_id: input.installId,
        p_month: input.month,
        p_limit: input.limit,
        p_now_ms: input.nowMs,
      }),
    });
    if (!res.ok) {
      await res.text();
      throw new CreditError(
        "CREDIT_STORE_WRITE_FAILED",
        `Free-AI grant failed (${res.status}).`,
        503,
      );
    }
    const result = (await res.json()) as { allowed?: boolean; reason?: string };
    const reason =
      result.reason === "account_used" || result.reason === "install_used"
        ? result.reason
        : "granted";
    return { allowed: result.allowed === true, reason };
  }

  async commit(input: CreditCommit): Promise<CreditCommitResult> {
    const res = await this.request("/rpc/keres_credit_commit", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        p_org_id: input.orgId,
        p_expected_version: input.expectedVersion,
        p_wallet: input.wallet,
        p_lots: input.lots ?? [],
        p_hold: input.hold ?? null,
        p_ledger: input.ledger ?? null,
      }),
    });
    if (!res.ok) {
      const detail = (await res.text()).slice(0, 240);
      throw new CreditError(
        "CREDIT_LEDGER_WRITE_FAILED",
        `Credit commit failed (${res.status}): ${detail}`,
        503,
      );
    }
    const result = (await res.json()) as {
      ok?: boolean;
      conflict?: boolean;
      already?: boolean;
      version?: number;
      balanceCredits?: number;
      reservedCredits?: number;
    };
    const wallet = await this.getWallet(input.orgId);
    return {
      ok: result.ok === true,
      conflict: result.conflict === true,
      already: result.already === true,
      version: Number(result.version) || 0,
      wallet: wallet ?? {
        ...input.wallet,
        balanceCredits: Number(result.balanceCredits) || 0,
        reservedCredits: Number(result.reservedCredits) || 0,
        version: Number(result.version) || 0,
      },
    };
  }
}

function lotFromRow(row: LotRow): CreditLot {
  return {
    lotId: row.lot_id,
    orgId: row.org_id,
    sourceKind:
      row.source_kind === "plan" ||
      row.source_kind === "pack" ||
      row.source_kind === "trial" ||
      row.source_kind === "admin" ||
      row.source_kind === "refund"
        ? row.source_kind
        : "legacy",
    sourceRef: row.source_ref,
    creditsTotal: Number(row.credits_total) || 0,
    creditsRemaining: Number(row.credits_remaining) || 0,
    expiresAtMs: Number(row.expires_at_ms) || 0,
    createdAtMs: Number(row.created_at_ms) || 0,
    revokedAtMs: Number(row.revoked_at_ms) || 0,
    restrictedTo: row.restricted_to ?? "",
  };
}

function holdFromRow(row: HoldRow): CreditHold {
  return {
    holdId: row.hold_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    runId: row.run_id,
    credits: Number(row.credits) || 0,
    status:
      row.status === "settled" || row.status === "released" || row.status === "expired"
        ? row.status
        : "active",
    createdAtMs: ms(row.created_at),
    expiresAtMs: ms(row.expires_at),
    closedAtMs: ms(row.closed_at),
  };
}
function ledgerFromRow(row: LedgerRow): LedgerEntry {
  return {
    entryId: row.entry_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    runId: row.run_id,
    kind:
      row.kind === "topup" || row.kind === "hold" || row.kind === "release" || row.kind === "debit"
        ? row.kind
        : "adjust",
    credits: Number(row.credits) || 0,
    breakdown: row.breakdown ?? {},
    idempotencyKey: row.idempotency_key,
    createdAtMs: ms(row.created_at),
    lotId: row.lot_id ?? "",
    providerRef: row.provider_ref ?? "",
    balanceAfter: Number(row.balance_after) || 0,
    actorType: row.actor_type ?? "system",
    actorId: row.actor_id ?? "",
    reason: row.reason ?? "",
    holdId: row.hold_id ?? "",
    jobId: row.job_id ?? "",
    sessionId: row.session_id ?? "",
    provider: row.provider ?? "",
    providerModel: row.provider_model ?? "",
    providerCostMicros: Number(row.provider_cost_micros) || 0,
    retailCostMicros: Number(row.retail_cost_micros) || 0,
    pricingVersion: row.pricing_version ?? "",
    requestId: row.request_id ?? "",
  };
}
function ledgerRow(entry: LedgerEntry): Record<string, unknown> {
  return {
    entry_id: entry.entryId,
    org_id: entry.orgId,
    workspace_id: entry.workspaceId,
    run_id: entry.runId,
    kind: entry.kind,
    credits: entry.credits,
    breakdown: entry.breakdown,
    idempotency_key: entry.idempotencyKey,
    created_at: iso(entry.createdAtMs),
    lot_id: entry.lotId ?? "",
    provider_ref: entry.providerRef ?? "",
    balance_after: entry.balanceAfter ?? 0,
    actor_type: entry.actorType ?? "system",
    actor_id: entry.actorId ?? "",
    reason: entry.reason ?? "",
    hold_id: entry.holdId ?? "",
    job_id: entry.jobId ?? "",
    session_id: entry.sessionId ?? "",
    provider: entry.provider ?? "",
    provider_model: entry.providerModel ?? "",
    provider_cost_micros: entry.providerCostMicros ?? 0,
    retail_cost_micros: entry.retailCostMicros ?? 0,
    pricing_version: entry.pricingVersion ?? "",
    request_id: entry.requestId ?? "",
    scope: entry.scope ?? "paid",
    service: entry.service ?? "",
    unit: entry.unit ?? "",
    quantity: entry.quantity ?? 0,
    rate: entry.rate ?? "",
    balance_before: entry.balanceBefore ?? 0,
    reserved_before: entry.reservedBefore ?? 0,
    billing_mode: entry.billingMode ?? "managed",
  };
}

export class CreditService {
  constructor(
    private readonly store: CreditStore,
    private readonly now: () => number = Date.now,
    private readonly markup: number = DEFAULT_MARKUP,
  ) {}

  async wallet(orgId: string): Promise<Wallet> {
    return (
      (await this.store.getWallet(orgId)) ?? {
        orgId,
        balanceCredits: 0,
        reservedCredits: 0,
        updatedAtMs: this.now(),
        version: 0,
      }
    );
  }

  async grant(input: {
    orgId: string;
    credits: number;
    sourceKind: LotSource;
    sourceRef: string;
    expiresAtMs?: number;
    idempotencyKey: string;
    workspaceId?: string;
    runId?: string;
    restrictedTo?: string;
  }): Promise<Wallet> {
    const amount = Math.max(0, Math.floor(input.credits));
    if (amount === 0) throw new CreditError("CREDIT_INVALID", "Credits must be positive.", 400);
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const existing = await this.store.ledgerByKey(input.idempotencyKey);
      if (existing) return this.wallet(input.orgId);
      const existingLot = await this.store.findLotBySource(input.sourceKind, input.sourceRef);
      if (existingLot) return this.wallet(input.orgId);
      const now = this.now();
      const wallet = await this.wallet(input.orgId);
      const lot: CreditLot = {
        lotId: newId("lot", now),
        orgId: input.orgId,
        sourceKind: input.sourceKind,
        sourceRef: input.sourceRef,
        creditsTotal: amount,
        creditsRemaining: amount,
        expiresAtMs: Math.max(0, Math.floor(input.expiresAtMs ?? 0)),
        createdAtMs: now,
        revokedAtMs: 0,
        restrictedTo: input.restrictedTo ?? "",
      };
      const next: Wallet = {
        ...wallet,
        balanceCredits: wallet.balanceCredits + amount,
        updatedAtMs: now,
      };
      const committed = await this.store.commit({
        orgId: input.orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: next,
        lots: [lot],
        ledger: {
          entryId: newId("cle", now),
          orgId: input.orgId,
          workspaceId: input.workspaceId ?? "",
          runId: input.runId ?? "",
          kind: "topup",
          credits: amount,
          breakdown: {
            source: input.sourceKind,
            sourceRef: input.sourceRef,
            lotId: lot.lotId,
            expiresAtMs: lot.expiresAtMs,
          },
          idempotencyKey: input.idempotencyKey,
          createdAtMs: now,
          lotId: lot.lotId,
          providerRef: input.sourceRef,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: next.balanceCredits,
          actorType: input.sourceKind === "admin" ? "operator" : "system",
          reason: input.sourceKind,
          service: input.sourceKind,
          unit: "credit",
          quantity: amount,
          billingMode: "managed",
        },
      });
      if (committed.already) return this.wallet(input.orgId);
      if (committed.conflict) continue;
      return committed.wallet;
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  private async planConsumption(
    orgId: string,
    credits: number,
    allowed: string[] = [""],
  ): Promise<{ allocation: Record<string, number>; lots: CreditLot[] }> {
    if (credits <= 0) return { allocation: {}, lots: [] };
    const nowMs = this.now();
    const lots = (await this.store.listLots(orgId))
      .filter(
        (lot) =>
          !lot.revokedAtMs &&
          lot.creditsRemaining > 0 &&
          allowed.includes(lot.restrictedTo ?? "") &&
          (lot.expiresAtMs === 0 || lot.expiresAtMs > nowMs),
      )
      .sort((a, b) => {
        const aExpires = a.expiresAtMs > 0 ? a.expiresAtMs : Number.MAX_SAFE_INTEGER;
        const bExpires = b.expiresAtMs > 0 ? b.expiresAtMs : Number.MAX_SAFE_INTEGER;
        return aExpires - bExpires || a.createdAtMs - b.createdAtMs;
      });
    let left = credits;
    const allocation: Record<string, number> = {};
    const updated: CreditLot[] = [];
    for (const lot of lots) {
      if (left <= 0) break;
      const take = Math.min(lot.creditsRemaining, left);
      if (take <= 0) continue;
      updated.push({ ...lot, creditsRemaining: lot.creditsRemaining - take });
      allocation[lot.lotId] = take;
      left -= take;
    }
    return { allocation, lots: updated };
  }

  async expireLots(orgId: string, nowMs = this.now()): Promise<number> {
    let expired = 0;
    for (const lot of await this.store.listLots(orgId)) {
      if (lot.revokedAtMs || lot.creditsRemaining <= 0) continue;
      if (lot.expiresAtMs > 0 && lot.expiresAtMs <= nowMs) {
        if (await this.expireOne(orgId, lot.lotId, nowMs)) expired += 1;
      }
    }
    return expired;
  }

  private async expireOne(orgId: string, lotId: string, nowMs: number): Promise<boolean> {
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const key = `expire:${orgId}:${lotId}`;
      if (await this.store.ledgerByKey(key)) return false;
      const current = await this.store.getLot(lotId);
      if (!current || current.revokedAtMs || current.creditsRemaining <= 0) return false;
      const wallet = await this.wallet(orgId);
      const remaining = Math.max(0, current.creditsRemaining);
      const nextBalance = Math.max(0, wallet.balanceCredits - remaining);
      const next: Wallet = { ...wallet, balanceCredits: nextBalance, updatedAtMs: nowMs };
      const committed = await this.store.commit({
        orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: next,
        lots: [{ ...current, creditsRemaining: 0, revokedAtMs: nowMs }],
        ledger: {
          entryId: newId("cle", nowMs),
          orgId,
          workspaceId: "",
          runId: "",
          kind: "adjust",
          credits: -remaining,
          breakdown: { expiredLot: current.lotId, sourceKind: current.sourceKind },
          idempotencyKey: key,
          createdAtMs: nowMs,
          lotId: current.lotId,
          providerRef: current.sourceRef,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: nextBalance,
          reason: "lot expired",
          service: current.sourceKind,
          billingMode: "managed",
        },
      });
      if (committed.already) return false;
      if (committed.conflict) continue;
      return true;
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async topUp(
    orgId: string,
    credits: number,
    idempotencyKey: string,
    workspaceId = "",
    runId = "",
  ): Promise<Wallet> {
    return this.grant({
      orgId,
      credits,
      sourceKind: "admin",
      sourceRef: idempotencyKey,
      idempotencyKey,
      workspaceId,
      runId,
    });
  }

  /**
   * Replace the organization's plan allowance instead of stacking another
   * monthly grant on top of the previous one. Packs, admin bonuses, trial
   * credits, and all historical usage stay untouched.
   */
  async replacePlan(input: {
    orgId: string;
    credits: number;
    sourceRef: string;
    idempotencyKey: string;
    expiresAtMs?: number;
  }): Promise<{ wallet: Wallet; reconciliation: PlanLotReconciliation }> {
    const amount = Math.max(0, Math.floor(input.credits));
    if (amount <= 0) throw new CreditError("CREDIT_INVALID", "Credits must be positive.", 400);
    if (!(await this.store.ledgerByKey(input.idempotencyKey))) {
      await this.grant({
        orgId: input.orgId,
        credits: amount,
        sourceKind: "plan",
        sourceRef: input.sourceRef,
        idempotencyKey: input.idempotencyKey,
        expiresAtMs: input.expiresAtMs,
      });
    }
    // The new lot is the newest plan lot, so reconciliation keeps it and
    // revokes every older plan lot. Retrying the same grant is safe.
    const reconciliation = await this.reconcilePlanLots(input.orgId, true, input.sourceRef);
    return { wallet: reconciliation.walletAfter, reconciliation };
  }

  /**
   * Collapse duplicate plan lots to the newest one. This is intentionally
   * plan-only: purchased packs and manual bonuses are never revoked by a plan
   * reconciliation.
   */
  async reconcilePlanLots(
    orgId: string,
    apply = false,
    keepSourceRef = "",
  ): Promise<PlanLotReconciliation> {
    const walletBefore = await this.wallet(orgId);
    const planLots = (await this.store.listLots(orgId))
      .filter((lot) => lot.sourceKind === "plan" && !lot.revokedAtMs)
      .sort((a, b) => {
        return (
          b.createdAtMs - a.createdAtMs ||
          b.expiresAtMs - a.expiresAtMs ||
          b.sourceRef.localeCompare(a.sourceRef)
        );
      });
    const keep =
      (keepSourceRef ? planLots.find((lot) => lot.sourceRef === keepSourceRef) : undefined) ??
      planLots[0];
    const revoke = keep
      ? planLots
          .filter((lot) => lot.lotId !== keep.lotId)
          .map((lot) => ({
            lotId: lot.lotId,
            sourceRef: lot.sourceRef,
            creditsTotal: lot.creditsTotal,
            creditsRemaining: lot.creditsRemaining,
            createdAtMs: lot.createdAtMs,
            expiresAtMs: lot.expiresAtMs,
          }))
      : [];
    const revokedRemaining = revoke.reduce(
      (sum, lot) => sum + Math.max(0, lot.creditsRemaining),
      0,
    );
    const walletAfter: Wallet = {
      ...walletBefore,
      balanceCredits: Math.max(0, walletBefore.balanceCredits - revokedRemaining),
    };
    if (apply) {
      for (const lot of revoke) {
        await this.revokeLot(orgId, "plan", lot.sourceRef);
      }
      return {
        orgId,
        walletBefore,
        walletAfter: await this.wallet(orgId),
        keepLotId: keep?.lotId ?? null,
        keepSourceRef: keep?.sourceRef ?? null,
        revoke,
        applied: true,
      };
    }
    return {
      orgId,
      walletBefore,
      walletAfter,
      keepLotId: keep?.lotId ?? null,
      keepSourceRef: keep?.sourceRef ?? null,
      revoke,
      applied: false,
    };
  }

  /** Refund a failed run without turning it into a generic admin top-up. */
  async refundRun(
    orgId: string,
    runId: string,
    credits: number,
    reason: string,
  ): Promise<{ wallet: Wallet; refundedCredits: number; alreadyRefunded: boolean }> {
    const amount = Math.floor(credits);
    if (!Number.isFinite(amount) || amount <= 0) {
      throw new CreditError("CREDIT_INVALID", "Refund credits must be positive.", 400);
    }
    const key = `refund:${orgId}:${runId}`;
    const sourceRef = `org:${orgId}:run:${runId}`;
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const existingEntry = await this.store.ledgerByKey(key);
      if (existingEntry) {
        return {
          wallet: await this.wallet(orgId),
          refundedCredits: existingEntry.credits,
          alreadyRefunded: true,
        };
      }
      const existingLot = await this.store.findLotBySource("refund", sourceRef);
      if (existingLot) {
        return {
          wallet: await this.wallet(orgId),
          refundedCredits: existingLot.creditsTotal,
          alreadyRefunded: true,
        };
      }
      const now = this.now();
      const wallet = await this.wallet(orgId);
      const lot: CreditLot = {
        lotId: newId("lot", now),
        orgId,
        sourceKind: "refund",
        sourceRef,
        creditsTotal: amount,
        creditsRemaining: amount,
        expiresAtMs: 0,
        createdAtMs: now,
        revokedAtMs: 0,
        restrictedTo: "",
      };
      const next: Wallet = {
        ...wallet,
        balanceCredits: wallet.balanceCredits + amount,
        updatedAtMs: now,
      };
      const committed = await this.store.commit({
        orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: next,
        lots: [lot],
        ledger: {
          entryId: newId("cle", now),
          orgId,
          workspaceId: "",
          runId,
          kind: "adjust",
          credits: amount,
          breakdown: { reason, lotId: lot.lotId, source: "refund" },
          idempotencyKey: key,
          createdAtMs: now,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: next.balanceCredits,
          reason: "refund",
          service: "refund",
          billingMode: "managed",
        },
      });
      if (committed.already) {
        return {
          wallet: await this.wallet(orgId),
          refundedCredits: amount,
          alreadyRefunded: true,
        };
      }
      if (committed.conflict) continue;
      return { wallet: committed.wallet, refundedCredits: amount, alreadyRefunded: false };
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async workspaceSpent(orgId: string, workspaceId: string): Promise<number> {
    const entries = await this.store.listAllLedger(orgId);
    return entries
      .filter((entry) => entry.workspaceId === workspaceId && entry.kind === "debit")
      .reduce((sum, entry) => sum + entry.credits, 0);
  }

  async workspaceReserved(orgId: string, workspaceId: string): Promise<number> {
    const holds = await this.store.listHolds(orgId, "active");
    return holds
      .filter((hold) => hold.workspaceId === workspaceId)
      .reduce((sum, hold) => sum + hold.credits, 0);
  }

  private async assertBudget(
    orgId: string,
    workspaceId: string,
    budget: number,
    requested: number,
    includeReserved: boolean,
  ): Promise<void> {
    if (!Number.isFinite(budget) || budget <= 0) return;
    const spent = await this.workspaceSpent(orgId, workspaceId);
    const reserved = includeReserved ? await this.workspaceReserved(orgId, workspaceId) : 0;
    const exceeded =
      requested > 0 ? spent + reserved + requested > budget : spent + reserved >= budget;
    if (exceeded) {
      throw new CreditError(
        "CLOUD_CREDITS_EXHAUSTED",
        "This workspace has reached its credit budget.",
        402,
      );
    }
  }

  async ensureWorkspaceBudget(
    orgId: string,
    workspaceId: string,
    budget: number,
    requested = 0,
  ): Promise<void> {
    await this.assertBudget(orgId, workspaceId, budget, requested, false);
  }

  async reserve(input: {
    orgId: string;
    workspaceId: string;
    runId: string;
    credits?: number;
    ttlMs?: number;
    workspaceBudgetCredits?: number;
  }): Promise<CreditHold> {
    const credits = Math.max(
      MINIMUM_RUN_CREDITS,
      Math.floor(input.credits ?? DEFAULT_HOLD_CREDITS),
    );
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const existing = await this.store.findHoldByRun(input.orgId, input.runId);
      if (existing && existing.status === "active") return existing;
      await this.assertBudget(
        input.orgId,
        input.workspaceId,
        input.workspaceBudgetCredits ?? 0,
        credits,
        true,
      );
      const wallet = await this.wallet(input.orgId);
      const available = wallet.balanceCredits - wallet.reservedCredits;
      if (available < credits) {
        throw new CreditError(
          "CLOUD_CREDITS_EXHAUSTED",
          `At least ${credits} credits are required to start this run.`,
          402,
        );
      }
      const now = this.now();
      const hold: CreditHold = {
        holdId: newId("ch", now),
        orgId: input.orgId,
        workspaceId: input.workspaceId,
        runId: input.runId,
        credits,
        status: "active",
        createdAtMs: now,
        expiresAtMs: now + (input.ttlMs ?? 20 * 60_000),
        closedAtMs: 0,
      };
      const next: Wallet = {
        ...wallet,
        reservedCredits: wallet.reservedCredits + credits,
        updatedAtMs: now,
      };
      const committed = await this.store.commit({
        orgId: input.orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: next,
        hold,
        ledger: {
          entryId: newId("cle", now),
          orgId: hold.orgId,
          workspaceId: hold.workspaceId,
          runId: hold.runId,
          kind: "hold",
          credits,
          breakdown: { holdId: hold.holdId },
          idempotencyKey: `hold:${hold.orgId}:${hold.holdId}`,
          createdAtMs: now,
          holdId: hold.holdId,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: wallet.balanceCredits,
          reason: "reserve run",
          service: "hold",
          billingMode: "managed",
        },
      });
      if (committed.conflict) continue;
      return hold;
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async release(holdId: string, reason = "released"): Promise<Wallet> {
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const hold = await this.store.getHold(holdId);
      if (!hold) throw new CreditError("CREDIT_HOLD_NOT_FOUND", "Credit hold not found.", 404);
      if (hold.status !== "active") return this.wallet(hold.orgId);
      const wallet = await this.wallet(hold.orgId);
      const now = this.now();
      const next: Wallet = {
        ...wallet,
        reservedCredits: Math.max(0, wallet.reservedCredits - hold.credits),
        updatedAtMs: now,
      };
      const committed = await this.store.commit({
        orgId: hold.orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: next,
        hold: {
          ...hold,
          status: reason === "expired" ? "expired" : "released",
          closedAtMs: now,
        },
        ledger: {
          entryId: newId("cle", now),
          orgId: hold.orgId,
          workspaceId: hold.workspaceId,
          runId: hold.runId,
          kind: "release",
          credits: 0,
          breakdown: { holdId: hold.holdId, reason },
          idempotencyKey: `release:${hold.orgId}:${hold.holdId}`,
          createdAtMs: now,
          holdId: hold.holdId,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: wallet.balanceCredits,
          reason,
          service: "hold",
          billingMode: "managed",
        },
      });
      if (committed.already) return this.wallet(hold.orgId);
      if (committed.conflict) continue;
      return committed.wallet;
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  /** Settle a run's measured usage. Idempotent by run id. */
  async settle(
    holdId: string,
    events: UsageEvent[],
    meta: Record<string, unknown> = {},
  ): Promise<{
    wallet: Wallet;
    cost: CostResult;
    chargedCredits: number;
    alreadySettled: boolean;
  }> {
    const firstHold = await this.store.getHold(holdId);
    if (!firstHold) throw new CreditError("CREDIT_HOLD_NOT_FOUND", "Credit hold not found.", 404);
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const hold = await this.store.getHold(holdId);
      if (!hold) throw new CreditError("CREDIT_HOLD_NOT_FOUND", "Credit hold not found.", 404);
      const key = `settle:${hold.orgId}:${hold.runId}`;
      const existing =
        (await this.store.ledgerByKey(key)) ??
        (hold.status === "active" ? null : await this.store.ledgerByKey(`settle:${hold.runId}`));
      if (existing) {
        return {
          wallet: await this.wallet(hold.orgId),
          cost: costOf(events, this.markup),
          chargedCredits: existing.credits,
          alreadySettled: true,
        };
      }
      if (hold.status !== "active") {
        return {
          wallet: await this.wallet(hold.orgId),
          cost: costOf(events, this.markup),
          chargedCredits: 0,
          alreadySettled: true,
        };
      }
      const cost = costOf(events, this.markup);
      const wallet = await this.wallet(hold.orgId);
      const available = Math.max(
        0,
        wallet.balanceCredits - (wallet.reservedCredits - hold.credits),
      );
      const charged = Math.min(cost.credits, available);
      const planned = await this.planConsumption(hold.orgId, charged, allowedRestrictions(events));
      const now = this.now();
      const nextBalance = Math.max(0, wallet.balanceCredits - charged);
      const nextReserved = Math.max(0, wallet.reservedCredits - hold.credits);
      const committed = await this.store.commit({
        orgId: hold.orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: {
          ...wallet,
          balanceCredits: nextBalance,
          reservedCredits: nextReserved,
          updatedAtMs: now,
        },
        lots: planned.lots,
        hold: { ...hold, status: "settled", closedAtMs: now },
        ledger: {
          entryId: newId("cle", now),
          orgId: hold.orgId,
          workspaceId: hold.workspaceId,
          runId: hold.runId,
          kind: "debit",
          credits: charged,
          breakdown: {
            holdId: hold.holdId,
            rawUsd: cost.rawUsd,
            retailUsd: cost.retailUsd,
            requestedCredits: cost.credits,
            breakdown: cost.breakdown,
            lots: planned.allocation,
            ...meta,
          },
          idempotencyKey: key,
          createdAtMs: now,
          holdId: hold.holdId,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: nextBalance,
          providerCostMicros: Math.round(cost.rawUsd * 1_000_000),
          retailCostMicros: Math.round(cost.retailUsd * 1_000_000),
          pricingVersion: "pricing-v2",
          reason: "run settlement",
          service: "cloud",
          billingMode: "managed",
        },
      });
      if (committed.already) {
        const settled = (await this.store.ledgerByKey(key)) ?? existing;
        return {
          wallet: await this.wallet(hold.orgId),
          cost,
          chargedCredits: settled?.credits ?? 0,
          alreadySettled: true,
        };
      }
      if (committed.conflict) continue;
      return {
        wallet: committed.wallet,
        cost,
        chargedCredits: charged,
        alreadySettled: false,
      };
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async expire(orgId: string, nowMs = this.now()): Promise<number> {
    let expired = 0;
    for (const hold of await this.store.listHolds(orgId, "active")) {
      if (hold.expiresAtMs <= nowMs) {
        await this.release(hold.holdId, "expired");
        expired += 1;
      }
    }
    return expired;
  }

  async expireAll(nowMs = this.now()): Promise<{ holds: number; lots: number }> {
    let holds = 0;
    let lots = 0;
    for (const orgId of await this.store.listOrgIds()) {
      holds += await this.expire(orgId, nowMs);
      lots += await this.expireLots(orgId, nowMs);
    }
    return { holds, lots };
  }

  async settleRun(
    orgId: string,
    runId: string,
    events: UsageEvent[],
    meta: Record<string, unknown> = {},
  ): Promise<{
    wallet: Wallet;
    cost: CostResult;
    chargedCredits: number;
    alreadySettled: boolean;
  } | null> {
    const hold = await this.store.findHoldByRun(orgId, runId);
    if (!hold) return null;
    return this.settle(hold.holdId, events, meta);
  }

  async releaseRun(orgId: string, runId: string, reason = "cancelled"): Promise<boolean> {
    const hold = await this.store.findHoldByRun(orgId, runId);
    if (!hold || hold.status !== "active") return false;
    await this.release(hold.holdId, reason);
    return true;
  }

  /** Charge a metered usage interval that has no pre-run hold (e.g. LLM proxy). */
  async chargeUsage(
    orgId: string,
    workspaceId: string,
    runId: string,
    events: UsageEvent[],
    workspaceBudgetCredits = 0,
  ): Promise<{
    wallet: Wallet;
    cost: CostResult;
    chargedCredits: number;
    alreadyCharged: boolean;
  }> {
    const key = `usage:${orgId}:${runId}`;
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const existing = await this.store.ledgerByKey(key);
      const cost = costOf(events, this.markup);
      await this.assertBudget(orgId, workspaceId, workspaceBudgetCredits, cost.credits, false);
      if (existing) {
        return {
          wallet: await this.wallet(orgId),
          cost,
          chargedCredits: existing.credits,
          alreadyCharged: true,
        };
      }
      const wallet = await this.wallet(orgId);
      const charged = Math.min(cost.credits, Math.max(0, wallet.balanceCredits));
      const planned = await this.planConsumption(orgId, charged, allowedRestrictions(events));
      const now = this.now();
      const nextBalance = Math.max(0, wallet.balanceCredits - charged);
      const committed = await this.store.commit({
        orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: { ...wallet, balanceCredits: nextBalance, updatedAtMs: now },
        lots: planned.lots,
        ledger: {
          entryId: newId("cle", now),
          orgId,
          workspaceId,
          runId,
          kind: "debit",
          credits: charged,
          breakdown: {
            source: "usage",
            rawUsd: cost.rawUsd,
            retailUsd: cost.retailUsd,
            requestedCredits: cost.credits,
            breakdown: cost.breakdown,
            lots: planned.allocation,
          },
          idempotencyKey: key,
          createdAtMs: now,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: nextBalance,
          providerCostMicros: Math.round(cost.rawUsd * 1_000_000),
          retailCostMicros: Math.round(cost.retailUsd * 1_000_000),
          pricingVersion: "pricing-v2",
          service: events.some((event) => event.kind.startsWith("llm_")) ? "ai" : "tools",
          billingMode: "managed",
        },
      });
      if (committed.already) {
        const settled = await this.store.ledgerByKey(key);
        return {
          wallet: await this.wallet(orgId),
          cost,
          chargedCredits: settled?.credits ?? 0,
          alreadyCharged: true,
        };
      }
      if (committed.conflict) continue;
      return {
        wallet: committed.wallet,
        cost,
        chargedCredits: charged,
        alreadyCharged: false,
      };
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  /** Charges a provider cost that is already measured in USD (network/IP). */
  async chargeRawCost(input: {
    orgId: string;
    workspaceId: string;
    runId: string;
    idempotencyKey: string;
    providerCostUsd: number;
    breakdown?: Record<string, unknown>;
    /** Pass-through services default to 2x; omit to use the configured markup. */
    markup?: number;
  }): Promise<{
    wallet: Wallet;
    chargedCredits: number;
    requestedCredits: number;
    alreadyCharged: boolean;
  }> {
    const markup =
      Number.isFinite(input.markup) && (input.markup ?? 0) > 0
        ? (input.markup as number)
        : PASS_THROUGH_MARKUP;
    const requestedCredits = Math.max(
      0,
      Math.ceil(Math.max(0, input.providerCostUsd) * markup * 1000),
    );
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const existing = await this.store.ledgerByKey(input.idempotencyKey);
      if (existing) {
        return {
          wallet: await this.wallet(input.orgId),
          chargedCredits: existing.credits,
          requestedCredits,
          alreadyCharged: true,
        };
      }
      const wallet = await this.wallet(input.orgId);
      const charged = Math.min(requestedCredits, Math.max(0, wallet.balanceCredits));
      if (requestedCredits > 0 && charged < requestedCredits) {
        // Network charges are all-or-nothing: a partial debit would lose the
        // unpaid remainder and make the next retry look already settled.
        return {
          wallet,
          chargedCredits: 0,
          requestedCredits,
          alreadyCharged: false,
        };
      }
      const planned = await this.planConsumption(input.orgId, charged, [""]);
      const now = this.now();
      const nextBalance = Math.max(0, wallet.balanceCredits - charged);
      const committed = await this.store.commit({
        orgId: input.orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: { ...wallet, balanceCredits: nextBalance, updatedAtMs: now },
        lots: planned.lots,
        ledger: {
          entryId: newId("cle", now),
          orgId: input.orgId,
          workspaceId: input.workspaceId,
          runId: input.runId,
          kind: "debit",
          credits: charged,
          breakdown: {
            source: "network",
            rawUsd: Math.max(0, input.providerCostUsd),
            requestedCredits,
            lots: planned.allocation,
            ...(input.breakdown ?? {}),
          },
          idempotencyKey: input.idempotencyKey,
          createdAtMs: now,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: nextBalance,
          providerCostMicros: Math.round(Math.max(0, input.providerCostUsd) * 1_000_000),
          retailCostMicros: Math.round(Math.max(0, input.providerCostUsd) * markup * 1_000_000),
          pricingVersion: "network-v2",
          service: "network",
          unit: "credit",
          billingMode: "managed",
        },
      });
      if (committed.already) {
        const settled = await this.store.ledgerByKey(input.idempotencyKey);
        return {
          wallet: await this.wallet(input.orgId),
          chargedCredits: settled?.credits ?? 0,
          requestedCredits,
          alreadyCharged: true,
        };
      }
      if (committed.conflict) continue;
      return {
        wallet: committed.wallet,
        chargedCredits: charged,
        requestedCredits,
        alreadyCharged: false,
      };
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async revokeLot(orgId: string, sourceKind: string, sourceRef: string): Promise<boolean> {
    for (let attempt = 0; attempt < 8; attempt += 1) {
      const lot = await this.store.findLotBySource(sourceKind, sourceRef);
      if (!lot || lot.revokedAtMs) return false;
      const key = `revoke:${orgId}:${lot.lotId}`;
      if (await this.store.ledgerByKey(key)) return false;
      const current = await this.store.getLot(lot.lotId);
      if (!current || current.revokedAtMs || current.creditsRemaining <= 0) return false;
      const wallet = await this.wallet(orgId);
      const now = this.now();
      const remaining = Math.max(0, current.creditsRemaining);
      const nextBalance = Math.max(0, wallet.balanceCredits - remaining);
      const committed = await this.store.commit({
        orgId,
        expectedVersion: wallet.version ?? 0,
        wallet: { ...wallet, balanceCredits: nextBalance, updatedAtMs: now },
        lots: [{ ...current, creditsRemaining: 0, revokedAtMs: now }],
        ledger: {
          entryId: newId("cle", now),
          orgId,
          workspaceId: "",
          runId: "",
          kind: "adjust",
          credits: -remaining,
          breakdown: { revokedLot: current.lotId, sourceKind, sourceRef },
          idempotencyKey: key,
          createdAtMs: now,
          lotId: current.lotId,
          providerRef: sourceRef,
          balanceBefore: wallet.balanceCredits,
          reservedBefore: wallet.reservedCredits,
          balanceAfter: nextBalance,
          reason: "revoke lot",
          service: sourceKind,
          billingMode: "managed",
        },
      });
      if (committed.already) return false;
      if (committed.conflict) continue;
      return true;
    }
    throw new CreditError("CREDIT_CONFLICT", "Credit ledger is busy; try again.", 409);
  }

  async listLots(orgId: string): Promise<CreditLot[]> {
    return this.store.listLots(orgId);
  }

  async findLotBySource(sourceKind: string, sourceRef: string): Promise<CreditLot | null> {
    return this.store.findLotBySource(sourceKind, sourceRef);
  }

  async claimFreeAiGrant(input: {
    orgId: string;
    accountId: string;
    installId: string;
    month: string;
    limit: number;
    nowMs: number;
  }): Promise<{ allowed: boolean; reason: "granted" | "account_used" | "install_used" }> {
    return this.store.claimFreeAiGrant(input);
  }

  /**
   * The ledger's balance proof. Any non-zero drift is a bug and should alarm.
   *   wallet.balance == active lots
   *   wallet.reserved == active holds
   *   wallet.balance == signed ledger movements
   */
  async checkInvariants(
    orgId: string,
    nowMs = this.now(),
  ): Promise<{
    walletBalance: number;
    reservedCredits: number;
    activeLotCredits: number;
    activeHoldCredits: number;
    ledgerBalance: number;
    lotDrift: number;
    holdDrift: number;
    ledgerDrift: number;
  }> {
    const wallet = await this.wallet(orgId);
    const lots = await this.store.listLots(orgId);
    const holds = await this.store.listHolds(orgId, "active");
    const ledger = await this.store.listAllLedger(orgId);
    const activeLotCredits = lots
      .filter(
        (lot) =>
          !lot.revokedAtMs &&
          (lot.expiresAtMs === 0 || lot.expiresAtMs > nowMs) &&
          lot.creditsRemaining > 0,
      )
      .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
    const activeHoldCredits = holds.reduce((sum, hold) => sum + Math.max(0, hold.credits), 0);
    const ledgerBalance = ledger.reduce((sum, entry) => {
      if (entry.kind === "topup" || entry.kind === "adjust") return sum + entry.credits;
      if (entry.kind === "debit") return sum - entry.credits;
      return sum;
    }, 0);
    return {
      walletBalance: wallet.balanceCredits,
      reservedCredits: wallet.reservedCredits,
      activeLotCredits,
      activeHoldCredits,
      ledgerBalance,
      lotDrift: wallet.balanceCredits - activeLotCredits,
      holdDrift: wallet.reservedCredits - activeHoldCredits,
      ledgerDrift: wallet.balanceCredits - ledgerBalance,
    };
  }

  async summary(
    orgId: string,
    workspaceId = "",
    limit = 50,
  ): Promise<{
    wallet: Wallet;
    ledger: LedgerEntry[];
    lots: CreditLot[];
  }> {
    return {
      wallet: await this.wallet(orgId),
      lots: await this.store.listLots(orgId),
      ledger: workspaceId
        ? await this.store.listLedgerForWorkspace(orgId, workspaceId, limit)
        : await this.store.listLedger(orgId, limit),
    };
  }
}
