// Service rate card (pricing v2).
//
// One credit is always $0.001 retail. Infrastructure carries a 3x markup;
// pass-through services (AI tokens, app actions, network) carry 2x. This file
// is the single source of truth for the ledger and the public rate card.

export type ServiceKind = "compute" | "llm" | "tool" | "network";

export const CREDIT_USD = 0.001;

/** Infrastructure markup (Fly compute, orchestration, storage, idle risk). */
export const COMPUTE_MARKUP = 3;
/** Pass-through markup (AI tokens, Composio actions, network egress). */
export const PASS_THROUGH_MARKUP = 2;

export const SERVICE_MARKUP: Record<ServiceKind, number> = {
  compute: COMPUTE_MARKUP,
  llm: PASS_THROUGH_MARKUP,
  tool: PASS_THROUGH_MARKUP,
  network: PASS_THROUGH_MARKUP,
};

/**
 * Real Fly `fra` balanced (2 GB) cost is ~$14.65/month:
 *   $14.65 / 730 h / 60 min = $0.000334/min raw.
 * At 3x that is ~1 credit/min, which is the published Balanced rate.
 * The per-second raw anchor below is that cost before markup.
 */
export const COMPUTE_USD_PER_SECOND = 0.00000555;

/** Published compute rates: Efficient 1 GB, Balanced 2 GB, Power 4 GB. */
export const COMPUTE_CREDITS_PER_MINUTE = {
  efficient: 0.5,
  balanced: 1,
  power: 2,
} as const;

/** A tiny run still costs something; keep it fair and cheap. */
export const MINIMUM_RUN_CREDITS = 2;
export const DEFAULT_HOLD_CREDITS = 60;
export const BOOT_ALLOWANCE_SECONDS = 120;

/** Managed Composio action: 5 credits = 0.5c retail. */
export const APP_ACTION_CREDITS = 5;

/** Free account AI allowance (restricted lot, monthly, no rollover). */
export const FREE_AI_MONTHLY_CREDITS = 2_000;

/** Network: first 10 GB/month included; egress after that at 2x. */
export const NETWORK_INCLUDED_GB = 10;
export const EGRESS_CREDITS_PER_GB = 40;

/** Hold needed for a run, using the published Balanced rate. */
export function computeHoldCredits(maxJobMinutes: number, weight = 1): number {
  const minutes = Math.max(0, Number(maxJobMinutes) || 0);
  const job = Math.ceil(COMPUTE_CREDITS_PER_MINUTE.balanced * minutes * weight);
  const boot = Math.ceil(
    (COMPUTE_CREDITS_PER_MINUTE.balanced * BOOT_ALLOWANCE_SECONDS * weight) / 60,
  );
  return Math.max(MINIMUM_RUN_CREDITS, job + boot + MINIMUM_RUN_CREDITS);
}

/** UTC calendar month bucket, e.g. "2026-12". */
export function monthKey(nowMs: number): string {
  return new Date(nowMs).toISOString().slice(0, 7);
}

/** First instant of the next UTC month. */
export function monthEndMs(nowMs: number): number {
  const date = new Date(nowMs);
  return Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 1);
}

export function serviceMarkup(service: ServiceKind, baseMarkup: number): number {
  // The env override may only lower a markup, never raise a pass-through one.
  const configured = Number.isFinite(baseMarkup) && baseMarkup > 0 ? baseMarkup : COMPUTE_MARKUP;
  return Math.min(configured, SERVICE_MARKUP[service]);
}
