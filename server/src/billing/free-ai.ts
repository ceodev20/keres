// Free AI allowance (pricing v2).
//
// Free accounts get a monthly, AI-only lot. The grant is per install AND per
// account for the month, so a new email on an existing machine gets nothing,
// and an existing account on a new machine gets nothing. This is friction,
// not proof: a determined user can still reset the install id.
//
// The lot lives in the same wallet as paid credits but is restricted to AI
// usage, so the ledger has one balance and one set of invariants.

import {
  CreditService,
  type CreditLot,
  monthEndMs,
  monthKey,
  FREE_AI_MONTHLY_CREDITS,
} from "./credits.js";

export interface FreeAiClaimInput {
  orgId: string;
  accountId: string;
  installId: string;
  nowMs: number;
}

export interface FreeAiClaimResult {
  granted: boolean;
  reason: "granted" | "account_used" | "install_used" | "invalid";
  lot: CreditLot | null;
  month: string;
}

function safeId(value: string): boolean {
  return /^[A-Za-z0-9:_-]{1,128}$/.test(value);
}

/** Free AI lots use `free_ai:<account>:<install>:<month>`. */
export function freeAiSourceRef(accountId: string, installId: string, month: string): string {
  return `free_ai:${accountId}:${installId}:${month}`;
}

export function freeAiRemaining(lots: CreditLot[], nowMs: number): number {
  return lots
    .filter(
      (lot) =>
        lot.sourceKind === "free_ai" &&
        !lot.revokedAtMs &&
        (lot.expiresAtMs === 0 || lot.expiresAtMs > nowMs),
    )
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
}

/**
 * Claim the monthly Free AI lot. Idempotent: a second call in the same
 * account/install/month returns the existing grant.
 */
export async function claimFreeAiGrant(
  credits: CreditService,
  input: FreeAiClaimInput,
): Promise<FreeAiClaimResult> {
  const month = monthKey(input.nowMs);
  if (!safeId(input.accountId) || !safeId(input.installId)) {
    return { granted: false, reason: "invalid", lot: null, month };
  }

  const gate = await credits.claimFreeAiGrant({
    orgId: input.orgId,
    accountId: input.accountId,
    installId: input.installId,
    month,
    limit: FREE_AI_MONTHLY_CREDITS,
    nowMs: input.nowMs,
  });
  if (!gate.allowed) {
    const own =
      (await credits.findLotBySource(
        "free_ai",
        freeAiSourceRef(input.accountId, input.installId, month),
      )) ?? null;
    return { granted: false, reason: gate.reason, lot: own, month };
  }

  const sourceRef = freeAiSourceRef(input.accountId, input.installId, month);
  await credits.grant({
    orgId: input.orgId,
    credits: FREE_AI_MONTHLY_CREDITS,
    sourceKind: "free_ai",
    sourceRef,
    restrictedTo: "ai",
    expiresAtMs: monthEndMs(input.nowMs),
    idempotencyKey: `free_ai:${input.orgId}:${sourceRef}`,
    runId: "",
  });
  const lot = await credits.findLotBySource("free_ai", sourceRef);
  return { granted: true, reason: "granted", lot, month };
}
