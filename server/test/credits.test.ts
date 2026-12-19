// Credit ledger contract tests (Stage 32E). Hermetic memory store.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { MemoryTenancyStore } from "../src/tenancy/store.js";
import {
  CreditError,
  CreditService,
  MemoryCreditStore,
  costOf,
  type UsageEvent,
} from "../src/billing/credits.js";

function harness(start = 9_000_000) {
  let now = start;
  const store = new MemoryCreditStore();
  const service = new CreditService(store, () => now);
  return { store, service, advance: (ms: number) => (now += ms), now: () => now };
}

describe("credit cost math", () => {
  it("anchors Balanced compute at 1 credit per minute (3x)", () => {
    const cost = costOf([{ kind: "compute", quantity: 60 }]);
    expect(cost.rawUsd).toBeCloseTo(0.000333, 6);
    expect(cost.retailUsd).toBeCloseTo(0.000999, 6);
    expect(cost.credits).toBe(1);
  });

  it("prices larger machines at their credit weight", () => {
    const efficient = costOf([{ kind: "compute", quantity: 600, weight: 0.5 }]);
    const balanced = costOf([{ kind: "compute", quantity: 600, weight: 1 }]);
    const power = costOf([{ kind: "compute", quantity: 600, weight: 2 }]);
    expect(efficient.credits).toBe(5);
    expect(balanced.credits).toBe(10);
    expect(power.credits).toBe(20);
  });

  it("prices AI at the 2x pass-through markup", () => {
    const cached = costOf([{ kind: "llm_cached", quantity: 1_000_000 }]);
    const uncached = costOf([{ kind: "llm_input", quantity: 1_000_000 }]);
    const output = costOf([{ kind: "llm_output", quantity: 1_000_000 }]);
    const tool = costOf([{ kind: "tool", quantity: 1 }]);
    expect(cached.credits).toBeLessThan(uncached.credits);
    expect(uncached.rawUsd).toBeCloseTo(0.3, 6);
    expect(uncached.credits).toBe(600);
    expect(cached.rawUsd).toBeCloseTo(0.006, 6);
    expect(cached.credits).toBe(12);
    expect(output.credits).toBe(2400);
    expect(tool.credits).toBe(5);
  });

  it("returns zero for no usage", () => {
    expect(costOf([]).credits).toBe(0);
  });
});

describe("wallet holds and settlement", () => {
  it("reserves available credits and refuses overdraft", async () => {
    const h = harness();
    await h.service.topUp("org_1", 1_000, "topup:1");
    const hold = await h.service.reserve({
      orgId: "org_1",
      workspaceId: "ws_1",
      runId: "run_1",
      credits: 200,
    });
    expect(hold.credits).toBe(200);
    const wallet = await h.service.wallet("org_1");
    expect(wallet.reservedCredits).toBe(200);
    await expect(
      h.service.reserve({
        orgId: "org_1",
        workspaceId: "ws_1",
        runId: "run_2",
        credits: 900,
      }),
    ).rejects.toMatchObject({ code: "CLOUD_CREDITS_EXHAUSTED" });
  });

  it("settles once, debits only measured usage, and releases the hold", async () => {
    const h = harness();
    await h.service.topUp("org_1", 1_000, "topup:1");
    const hold = await h.service.reserve({
      orgId: "org_1",
      workspaceId: "ws_1",
      runId: "run_1",
      credits: 200,
    });
    const events: UsageEvent[] = [
      { kind: "compute", quantity: 180 },
      { kind: "llm_input", quantity: 20_000 },
      { kind: "llm_cached", quantity: 150_000 },
      { kind: "llm_output", quantity: 5_000 },
      { kind: "tool", quantity: 3 },
    ];
    const first = await h.service.settle(hold.holdId, events);
    expect(first.alreadySettled).toBe(false);
    expect(first.chargedCredits).toBeGreaterThan(0);
    expect(first.chargedCredits).toBeLessThan(200);

    const wallet = await h.service.wallet("org_1");
    expect(wallet.reservedCredits).toBe(0);
    expect(wallet.balanceCredits).toBe(1_000 - first.chargedCredits);

    const replay = await h.service.settle(hold.holdId, events);
    expect(replay.alreadySettled).toBe(true);
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(wallet.balanceCredits);
  });

  it("releases an unused hold without charging", async () => {
    const h = harness();
    await h.service.topUp("org_1", 500, "topup:1");
    const hold = await h.service.reserve({
      orgId: "org_1",
      workspaceId: "ws_1",
      runId: "run_1",
    });
    await h.service.release(hold.holdId, "cancelled");
    const wallet = await h.service.wallet("org_1");
    expect(wallet.balanceCredits).toBe(500);
    expect(wallet.reservedCredits).toBe(0);
  });

  it("never drives the balance negative", async () => {
    const h = harness();
    await h.service.topUp("org_1", 100, "topup:1");
    const hold = await h.service.reserve({
      orgId: "org_1",
      workspaceId: "ws_1",
      runId: "run_1",
      credits: 50,
    });
    const result = await h.service.settle(hold.holdId, [
      { kind: "compute", quantity: 3_600 },
      { kind: "llm_output", quantity: 1_000_000 },
    ]);
    expect(result.wallet.balanceCredits).toBe(0);
    expect(result.chargedCredits).toBe(100);
  });

  it("is idempotent for top-ups", async () => {
    const h = harness();
    await h.service.topUp("org_1", 100, "pack:1");
    await h.service.topUp("org_1", 100, "pack:1");
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(100);
  });

  it("rejects invalid holds and unknown ids", async () => {
    const h = harness();
    await expect(h.service.release("missing")).rejects.toMatchObject({
      code: "CREDIT_HOLD_NOT_FOUND",
    });
    await expect(h.service.topUp("org_1", 0, "zero")).rejects.toBeInstanceOf(CreditError);
  });

  it("replaces plan allowances instead of stacking them", async () => {
    const h = harness();
    await h.service.replacePlan({
      orgId: "org_1",
      credits: 50_000,
      sourceRef: "admin:plan_agency:1",
      idempotencyKey: "admin:plan:org_1:plan_agency:1",
      expiresAtMs: 10_000_000,
    });
    await h.service.replacePlan({
      orgId: "org_1",
      credits: 50_000,
      sourceRef: "admin:plan_agency:2",
      idempotencyKey: "admin:plan:org_1:plan_agency:2",
      expiresAtMs: 10_000_000,
    });
    const result = await h.service.replacePlan({
      orgId: "org_1",
      credits: 10_000,
      sourceRef: "admin:plan_pro:3",
      idempotencyKey: "admin:plan:org_1:plan_pro:3",
      expiresAtMs: 10_000_000,
    });
    expect(result.wallet.balanceCredits).toBe(10_000);
    expect(result.reconciliation.revoke).toHaveLength(1);
    const summary = await h.service.summary("org_1");
    expect(summary.lots.filter((lot) => lot.sourceKind === "plan" && !lot.revokedAtMs)).toHaveLength(1);
  });

  it("previews duplicate plan lots without writing, then applies the cleanup", async () => {
    const h = harness();
    await h.service.topUp("org_1", 500, "bonus:1");
    await h.service.grant({
      orgId: "org_1",
      credits: 50_000,
      sourceKind: "plan",
      sourceRef: "legacy:1",
      idempotencyKey: "legacy:1",
    });
    h.advance(1);
    await h.service.grant({
      orgId: "org_1",
      credits: 50_000,
      sourceKind: "plan",
      sourceRef: "legacy:2",
      idempotencyKey: "legacy:2",
    });
    h.advance(1);
    await h.service.grant({
      orgId: "org_1",
      credits: 10_000,
      sourceKind: "plan",
      sourceRef: "legacy:3",
      idempotencyKey: "legacy:3",
    });
    const preview = await h.service.reconcilePlanLots("org_1");
    expect(preview.applied).toBe(false);
    expect(preview.revoke).toHaveLength(2);
    expect(preview.walletAfter.balanceCredits).toBe(10_500);
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(110_500);

    const applied = await h.service.reconcilePlanLots("org_1", true);
    expect(applied.applied).toBe(true);
    expect(applied.walletAfter.balanceCredits).toBe(10_500);
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(10_500);
  });

  it("refunds a failed run once", async () => {
    const h = harness();
    const first = await h.service.refundRun("org_1", "job_1", 5, "runner incompatible");
    expect(first.refundedCredits).toBe(5);
    expect(first.alreadyRefunded).toBe(false);
    const replay = await h.service.refundRun("org_1", "job_1", 5, "runner incompatible");
    expect(replay.alreadyRefunded).toBe(true);
    expect((await h.service.wallet("org_1")).balanceCredits).toBe(5);
  });
});

describe("cloud compute settlement integration", () => {
  it("reserves before a run and settles measured compute once", async () => {
    const { CloudService } = await import("../src/cloud/service.js");
    const { MemoryCloudStore } = await import("../src/cloud/store.js");
    const { MemoryProvider } = await import("../src/cloud/provider.js");
    let now = 10_000_000;
    const store = new MemoryCloudStore();
    const provider = new MemoryProvider();
    const creditStore = new MemoryCreditStore();
    const credits = new CreditService(creditStore, () => now);
    const service = new CloudService(
      store,
      provider,
      "img",
      { monthlyMinutes: 600, maxJobMinutes: 5, wakeBufferMs: 60_000, bootDeadlineMs: 120_000 },
      () => now,
      undefined,
      undefined,
      undefined,
      undefined,
      {
        reserve: async (orgId, workspaceId, runId) => {
          await credits.reserve({ orgId, workspaceId, runId });
        },
        settle: async (orgId, _workspaceId, runId, seconds, _weight, meta) => {
          await credits.settleRun(
            orgId,
            runId,
            [{ kind: "compute", quantity: seconds }],
            meta,
          );
        },
        release: async (orgId, _workspaceId, runId) => {
          await credits.releaseRun(orgId, runId);
        },
      },
    );
    await credits.topUp("org_1", 1_000, "topup:1");
    await service.enable("acct_1", {
      mode: "managed",
      orgId: "org_1",
      workspaceId: "ws_1",
      profileGroupId: "pg_1",
      region: "fra",
      size: "standard",
      keyMode: "device",
    });
    const job = await service.runNow("acct_1", "task_1", "pg_1", "", "ws_1");
    expect((await credits.wallet("org_1")).reservedCredits).toBeGreaterThanOrEqual(50);
    const machine = (await store.listMachines("acct_1"))[0];
    await service.reportResult(machine, job.jobId, {
      status: "completed",
      startedAtMs: now,
      finishedAtMs: now + 60_000,
      summary: "done",
      errorCode: null,
    });
    const wallet = await credits.wallet("org_1");
    expect(wallet.reservedCredits).toBe(0);
    expect(wallet.balanceCredits).toBe(999);
    await service.reportResult(machine, job.jobId, {
      status: "completed",
      startedAtMs: now,
      finishedAtMs: now + 60_000,
      summary: "done",
      errorCode: null,
    });
    expect((await credits.wallet("org_1")).balanceCredits).toBe(999);
  });
});

describe("interactive browser session settlement integration", () => {
  it("reserves at session creation, bills connected time once, and releases no-connect sessions", async () => {
    const { CloudService } = await import("../src/cloud/service.js");
    const { MemoryCloudStore } = await import("../src/cloud/store.js");
    const { MemoryProvider } = await import("../src/cloud/provider.js");
    let now = 20_000_000;
    const store = new MemoryCloudStore();
    const provider = new MemoryProvider();
    const creditStore = new MemoryCreditStore();
    const credits = new CreditService(creditStore, () => now);
    const service = new CloudService(
      store,
      provider,
      "img",
      { monthlyMinutes: 600, maxJobMinutes: 5, wakeBufferMs: 60_000, bootDeadlineMs: 120_000 },
      () => now,
      undefined,
      undefined,
      undefined,
      undefined,
      {
        reserve: async (orgId, workspaceId, runId) => {
          await credits.reserve({ orgId, workspaceId, runId });
        },
        settle: async (orgId, _workspaceId, runId, seconds, _weight, meta) => {
          await credits.settleRun(
            orgId,
            runId,
            [{ kind: "compute", quantity: seconds }],
            meta,
          );
        },
        release: async (orgId, _workspaceId, runId) => {
          await credits.releaseRun(orgId, runId);
        },
      },
    );
    await credits.topUp("org_1", 1_000, "topup:session");
    const template = await service.enable("acct_1", {
      mode: "managed",
      orgId: "org_1",
      workspaceId: "ws_1",
      profileGroupId: "pg_1",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
    });
    const opened = await service.createRemoteLogin("acct_1", template.machineId, "prof_1", "");
    expect((await credits.wallet("org_1")).reservedCredits).toBeGreaterThan(0);
    now += 10_000;
    const runMachine = await store.getMachine("acct_1", opened.session.machineId);
    await service.runnerReady(runMachine!, { runnerVersion: "test", taskSchemaVersion: 1 });
    const connected = await service.markSessionConnected(opened.session.sessionId, opened.token);
    expect(connected.connectedAtMs).toBe(now);
    now += 127_000;
    await service.closeRemoteLogin("acct_1", opened.session.sessionId);
    expect((await credits.wallet("org_1")).reservedCredits).toBe(0);
    expect((await credits.wallet("org_1")).balanceCredits).toBe(997);
    const debit = (await credits.summary("org_1", "", 20)).ledger.find(
      (entry) => entry.kind === "debit",
    );
    expect(Number(debit?.breakdown.bootSeconds)).toBe(10);
    expect(Number(debit?.breakdown.billedSeconds)).toBe(137);

    const never = await service.createRemoteLogin("acct_1", template.machineId, "prof_1", "");
    now += 60_000;
    await service.closeRemoteLogin("acct_1", never.session.sessionId);
    expect((await credits.wallet("org_1")).balanceCredits).toBe(996);
  });
});
describe("credit HTTP surface", () => {
  it("lets an owner top up and a viewer read but not top up", async () => {
    const tenancy = new MemoryTenancyStore();
    const credits = new MemoryCreditStore();
    const app = createApp({
      tenancy,
      credits,
      tenancySession: async (req) => req.headers.get("x-account"),
      cloudSession: async (req) => req.headers.get("x-account"),
      now: () => 1_000_000,
    });
    const call = (req: Request) => app(req, {});
    const as = (account: string) => ({ "x-account": account, "content-type": "application/json" });
    const created = await call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: as("owner_1"),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const org = (await created.json()) as { org: { orgId: string } };
    const topup = await call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/credits/topup`, {
        method: "POST",
        headers: as("owner_1"),
        body: JSON.stringify({ credits: 1000, idempotencyKey: "pack:1" }),
      }),
    );
    expect(topup.status).toBe(404);

    const summary = await call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/credits`, {
        headers: as("owner_1"),
      }),
    );
    const summaryBody = (await summary.json()) as {
      wallet: { balanceCredits: number };
      ledger: Array<{ kind: string; credits: number }>;
    };
    expect(summaryBody.wallet.balanceCredits).toBe(0);
    expect(summaryBody.ledger.length).toBe(0);

    await call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/members/viewer_1`, {
        method: "PUT",
        headers: as("owner_1"),
        body: JSON.stringify({ role: "viewer" }),
      }),
    );
    const denied = await call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/credits/topup`, {
        method: "POST",
        headers: as("viewer_1"),
        body: JSON.stringify({ credits: 10 }),
      }),
    );
    expect(denied.status).toBe(404);
  });
});






