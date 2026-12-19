// Pricing v2: free-AI isolation, restricted lots, and ledger invariants.

import { describe, expect, it } from "vitest";
import { CreditService, MemoryCreditStore } from "../src/billing/credits.js";
import { claimFreeAiGrant, freeAiRemaining } from "../src/billing/free-ai.js";
import { entitlementForPlan, withAlwaysOnSlots } from "../src/entitlements.js";

function harness(nowMs = Date.UTC(2026, 11, 1, 12, 0, 0)) {
  let now = nowMs;
  const store = new MemoryCreditStore();
  const service = new CreditService(store, () => now, 3);
  return { store, service, now: () => now, advance: (ms: number) => (now += ms) };
}

describe("free AI allowance", () => {
  it("grants once per account + install + month", async () => {
    const h = harness();
    const first = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: h.now(),
    });
    expect(first.granted).toBe(true);
    expect(first.lot?.creditsTotal).toBe(2_000);
    expect(first.lot?.restrictedTo).toBe("ai");

    const sameAccount = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_2",
      nowMs: h.now(),
    });
    expect(sameAccount.granted).toBe(false);
    expect(sameAccount.reason).toBe("account_used");

    const sameInstall = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_2",
      installId: "install_1",
      nowMs: h.now(),
    });
    expect(sameInstall.granted).toBe(false);
    expect(sameInstall.reason).toBe("install_used");

    const invited = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_3",
      installId: "install_3",
      nowMs: h.now(),
    });
    expect(invited.granted).toBe(true);
  });

  it("is idempotent for the same account and install", async () => {
    const h = harness();
    await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: h.now(),
    });
    const replay = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: h.now(),
    });
    expect(replay.granted).toBe(false);
    expect(replay.reason).toBe("account_used");
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(2_000);
  });

  it("resets in a new month", async () => {
    const h = harness(Date.UTC(2026, 11, 1, 12));
    await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: h.now(),
    });
    const nextMonth = Date.UTC(2027, 0, 1, 12);
    const again = await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: nextMonth,
    });
    expect(again.granted).toBe(true);
    expect(again.month).toBe("2027-01");
  });
});

describe("restricted lots", () => {
  it("never spends free AI credits on compute, and spends them first on AI", async () => {
    const h = harness();
    await h.service.grant({
      orgId: "org_1",
      credits: 2_000,
      sourceKind: "free_ai",
      sourceRef: "free_ai:seed",
      restrictedTo: "ai",
      expiresAtMs: Date.UTC(2026, 11, 31, 23, 59, 59),
      idempotencyKey: "free_ai:seed",
    });
    await h.service.topUp("org_1", 1_000, "paid:seed");

    await h.service.chargeUsage("org_1", "ws_1", "compute:1", [
      { kind: "compute", quantity: 60 },
    ]);
    let lots = await h.service.listLots("org_1");
    expect(freeAiRemaining(lots, h.now())).toBe(2_000);
    expect(lots.find((lot) => lot.sourceKind === "admin")?.creditsRemaining).toBe(999);

    await h.service.chargeUsage("org_1", "ws_1", "ai:1", [
      { kind: "llm_input", quantity: 1_000_000 },
    ]);
    lots = await h.service.listLots("org_1");
    expect(freeAiRemaining(lots, h.now())).toBe(1_400);
    expect(lots.find((lot) => lot.sourceKind === "admin")?.creditsRemaining).toBe(999);
  });
});

describe("ledger invariants", () => {
  it("balances after grants, holds, settlement and release", async () => {
    const h = harness();
    await h.service.topUp("org_1", 500, "topup:1");
    const hold = await h.service.reserve({
      orgId: "org_1",
      workspaceId: "ws_1",
      runId: "run_1",
      credits: 100,
    });
    let inv = await h.service.checkInvariants("org_1");
    expect(inv.lotDrift).toBe(0);
    expect(inv.holdDrift).toBe(0);
    expect(inv.ledgerDrift).toBe(0);
    expect(inv.activeHoldCredits).toBe(100);

    await h.service.settle(hold.holdId, [{ kind: "compute", quantity: 600 }]);
    inv = await h.service.checkInvariants("org_1");
    expect(inv.lotDrift).toBe(0);
    expect(inv.holdDrift).toBe(0);
    expect(inv.ledgerDrift).toBe(0);
    expect(inv.activeHoldCredits).toBe(0);
    expect(inv.walletBalance).toBe(490);
  });

  it("keeps free AI and paid lots balanced together", async () => {
    const h = harness();
    await claimFreeAiGrant(h.service, {
      orgId: "org_1",
      accountId: "acct_1",
      installId: "install_1",
      nowMs: h.now(),
    });
    await h.service.topUp("org_1", 300, "paid:1");
    await h.service.chargeUsage("org_1", "ws_1", "ai:2", [
      { kind: "llm_output", quantity: 10_000 },
    ]);
    const inv = await h.service.checkInvariants("org_1");
    expect(inv.lotDrift).toBe(0);
    expect(inv.holdDrift).toBe(0);
    expect(inv.ledgerDrift).toBe(0);
  });
});

describe("always-on slots", () => {
  it("adds purchased slots to Pro's included slot", () => {
    const pro = entitlementForPlan("pro");
    expect(pro.alwaysOnIncluded).toBe(1);
    expect(pro.alwaysOnSlots).toBe(1);
    expect(withAlwaysOnSlots(pro, 2).alwaysOnSlots).toBe(3);

    const plus = entitlementForPlan("plus");
    expect(plus.cloudEnabled).toBe(true);
    expect(plus.alwaysOnSlots).toBe(0);
    expect(withAlwaysOnSlots(plus, 1).alwaysOnSlots).toBe(1);
  });
});
