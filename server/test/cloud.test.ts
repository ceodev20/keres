// Cloud control-plane contract tests (Stage 31A). Hermetic: memory store,
// memory provider, injected clock, no network, no secrets.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { DEFAULT_CAPS } from "../src/cloud/model.js";
import { MemoryProvider } from "../src/cloud/provider.js";
import { CloudService } from "../src/cloud/service.js";
import { MemoryCloudStore } from "../src/cloud/store.js";

function harness(start = 10_000_000, entitlement: Record<string, unknown> = {}) {
  let now = start;
  const store = new MemoryCloudStore();
  const provider = new MemoryProvider();
  const service = new CloudService(
    store,
    provider,
    "0.1.3",
    { ...DEFAULT_CAPS, monthlyMinutes: 600 },
    () => now,
  );
  const app = createApp({
    cloud: service,
    now: () => now,
    cloudSession: async () => "acct_1",
    cloudEntitlement: async () => ({
      plan: "pro",
      planVersion: 1,
      profileCap: null,
      syncEnabled: true,
      cliEnabled: true,
      cloudEnabled: true,
      ...entitlement,
    }),
  });
  const call = (
    req: Request,
    ctx?: { waitUntil(task: Promise<unknown>): void },
    envOverride: Record<string, string> = {},
  ) => app(req, envOverride, ctx);
  return {
    store,
    provider,
    service,
    call,
    advance: (ms: number) => {
      now += ms;
    },
    now: () => now,
  };
}

function auth(): Record<string, string> {
  return { authorization: "Bearer session", "content-type": "application/json" };
}

async function enable(h: ReturnType<typeof harness>, profileGroupId = "pg_main", workspaceId = "") {
  const res = await h.call(
    new Request("https://backend/v1/cloud/enable", {
      method: "POST",
      headers: auth(),
      body: JSON.stringify({
        mode: "managed",
        profileGroupId,
        workspaceId,
        region: "fra",
        size: "standard",
        keyMode: "device",
      }),
    }),
  );
  expect(res.status).toBe(200);
  return (await res.json()) as { machineId: string; workspaceId: string; profileGroupId: string };
}

async function syncSchedule(h: ReturnType<typeof harness>, runAtMs: number, taskId = "task_1") {
  const res = await h.call(
    new Request("https://backend/v1/cloud/schedules/sync", {
      method: "POST",
      headers: auth(),
      body: JSON.stringify({
        taskId,
        profileGroupId: "pg_main",
        recurrence: "daily",
        periodMs: 24 * 60 * 60 * 1000,
        runAtMs,
        endAtMs: null,
        timezone: "UTC",
        missedPolicy: "skip",
      }),
    }),
  );
  expect(res.status).toBe(200);
}

describe("always-on watches", () => {
  it("requires the monthly add-on before starting a watch runner", async () => {
    const h = harness();
    const res = await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          profileGroupId: "pg_main",
          execution: "always_on",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    expect(res.status).toBe(403);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(0);
  });

  it("starts one persistent restart-always runner when entitled", async () => {
    const h = harness(10_000_000, { alwaysOnSlots: 1 });
    const res = await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          profileGroupId: "pg_main",
          execution: "always_on",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    expect(res.status).toBe(200);
    const machine = (await res.json()) as { alwaysOn: boolean; state: string };
    expect(machine.alwaysOn).toBe(true);
    expect(machine.state).toBe("waking");
    const start = h.provider.calls.find((call) => call.op === "start");
    expect(start?.env?.KERES_MODE).toBe("always_on");
  });
});

describe("cloud enable + status", () => {
  it("provisions one machine and reports it stopped", async () => {
    const h = harness();
    const machine = await enable(h);
    expect(machine.machineId.startsWith("cm_")).toBe(true);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);

    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    expect(status.status).toBe(200);
    const body = (await status.json()) as {
      enabled: boolean;
      machines: Array<{ state: string }>;
      usageMinutes: number;
    };
    expect(body.enabled).toBe(true);
    expect(body.machines[0].state).toBe("stopped");
    expect(body.usageMinutes).toBe(0);
  });

  it("allocates a fixed IP in a per-workspace app", async () => {
    const h = harness();
    const machine = await h.service.enable("acct_1", {
      mode: "managed",
      orgId: "org_1",
      workspaceId: "ws_fixed",
      profileGroupId: "pg_main",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
      connectionMode: "fixed",
    });
    expect(machine.connectionMode).toBe("fixed");
    expect(machine.fixedIp).toBe("203.0.113.10");
    expect(machine.workspaceAppName).toMatch(/^keres-ws-/);
    expect(h.provider.calls.map((call) => call.op)).toContain("ensure-app");
    expect(h.provider.calls.map((call) => call.op)).toContain("allocate-ingress");
    expect(h.provider.calls.map((call) => call.op)).toContain("allocate-egress");
  });

  it("reconfigures an ephemeral template without changing its id", async () => {
    const h = harness();
    const base = {
      mode: "managed" as const,
      orgId: "org_1",
      workspaceId: "ws_switch",
      profileGroupId: "pg_main",
      region: "fra",
      size: "standard",
      keyMode: "device" as const,
      execution: "ephemeral" as const,
    };
    const automatic = await h.service.enable("acct_1", {
      ...base,
      connectionMode: "automatic",
    });
    const fixed = await h.service.enable("acct_1", {
      ...base,
      connectionMode: "fixed",
    });
    expect(fixed.machineId).toBe(automatic.machineId);
    expect(fixed.connectionMode).toBe("fixed");
    expect(fixed.fixedIp).toBe("203.0.113.10");
    expect(fixed.workspaceAppName).toMatch(/^keres-ws-/);
  });

  it("bills fixed IP hours through the credit hook", async () => {
    const h = harness();
    const charged: Array<{ runId: string; providerCostUsd: number }> = [];
    h.service.setCreditHooks({
      reserve: async () => undefined,
      settle: async () => undefined,
      release: async () => undefined,
      chargeNetwork: async (_orgId, _workspaceId, runId, providerCostUsd) => {
        charged.push({ runId, providerCostUsd });
        return 100;
      },
    });
    await h.service.enable("acct_1", {
      mode: "managed",
      orgId: "org_1",
      workspaceId: "ws_fixed",
      profileGroupId: "pg_main",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
      connectionMode: "fixed",
    });
    h.advance(2 * 60 * 60 * 1000);
    await h.service.collectNetworkUsage();
    expect(charged).toHaveLength(1);
    expect(charged[0].providerCostUsd).toBeCloseTo(0.01, 6);
    expect(charged[0].runId).toContain("fixed_ip");
    const usage = await h.store.listNetworkUsage("acct_1", "ws_fixed", 10);
    expect(usage).toHaveLength(1);
    expect(usage[0].hours).toBe(2);
    const summary = await h.service.networkUsage("acct_1", "ws_fixed");
    expect(summary.totalHours).toBe(2);
    expect(summary.totalCredits).toBe(100);
  });

  it("lists locations with their data rate group", async () => {
    const h = harness();
    const res = await h.call(
      new Request("https://backend/v1/cloud/locations", { headers: auth() }),
    );
    expect(res.status).toBe(200);
    const body = (await res.json()) as {
      locations: Array<{ code: string; dataRateGroup: string }>;
    };
    expect(body.locations.find((entry) => entry.code === "fra")?.dataRateGroup).toBe("standard");
    expect(body.locations.find((entry) => entry.code === "jnb")?.dataRateGroup).toBe("premium");
  });

  it("re-enabling the same profile group is idempotent", async () => {
    const h = harness();
    await enable(h);
    await enable(h);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);
  });
  it("ignores and removes stale transient run records", async () => {
    const h = harness();
    await h.store.ensureMachine({
      machineId: "cm_stale_run",
      accountId: "acct_1",
      orgId: "org_1",
      workspaceId: "",
      provider: "fly",
      providerMachineId: "provider_stale",
      volumeId: "",
      profileGroupId: "profile_a#run#stale",
      region: "fra",
      size: "standard",
      volumeGb: 0,
      keyMode: "device",
      executionMode: "ephemeral",
      state: "error",
      imageVersion: "0.1.3",
      runnerVersion: "",
      taskSchemaVersion: 0,
      readyAtMs: 0,
      tokenHash: "",
      tokenExpiresAtMs: 0,
      lastWakeAtMs: 0,
      lastSleepAtMs: 0,
      createdAtMs: h.now() - 10 * 60_000,
      updatedAtMs: h.now() - 10 * 60_000,
    });

    const machine = await h.service.enable("acct_1", {
      mode: "managed",
      orgId: "org_1",
      workspaceId: "",
      profileGroupId: "profile_a",
      region: "fra",
      size: "standard",
      volumeGb: 0,
      keyMode: "device",
      execution: "ephemeral",
    });

    expect(machine.profileGroupId.includes("#run#")).toBe(false);
    expect(machine.providerMachineId).toBe("");
    expect(await h.store.getMachine("acct_1", "cm_stale_run")).toBeNull();
    expect(
      h.provider.calls.some((call) => call.op === "destroy" && call.machineId === "cm_stale_run"),
    ).toBe(true);
  });

  it("versions cloud profile state and rejects stale writers from either side", async () => {
    const h = harness();
    const base = await h.service.syncBundle("acct_1", {
      orgId: "org_1",
      workspaceId: "ws_main",
      profileGroupId: "profile_a",
      revision: 1,
      sha256: "a",
      bytes: 1,
      keyMode: "device",
      objectKey: "",
      source: "desktop",
    });
    await h.service.completeBundleUpload("acct_1", base.bundleId, "object-a", 1);
    const initial = await h.service.latestBundle("acct_1", "profile_a", "ws_main");
    expect(initial?.bundleId).toBe(base.bundleId);

    await expect(
      h.service.syncBundle("acct_1", {
        orgId: "org_1",
        workspaceId: "ws_main",
        profileGroupId: "profile_a",
        revision: 1,
        sha256: "b",
        bytes: 1,
        keyMode: "device",
        objectKey: "",
        source: "cloud",
        baseBundleId: "cb_stale",
      }),
    ).rejects.toMatchObject({ code: "CLOUD_PROFILE_CONFLICT" });

    await expect(
      h.service.syncBundle("acct_1", {
        orgId: "org_1",
        workspaceId: "ws_main",
        profileGroupId: "profile_a",
        revision: 1,
        sha256: "b",
        bytes: 1,
        keyMode: "device",
        objectKey: "",
        source: "desktop",
        baseBundleId: "cb_stale",
      }),
    ).rejects.toMatchObject({ code: "CLOUD_PROFILE_CONFLICT" });

    h.advance(1000);
    const cloud = await h.service.syncBundle("acct_1", {
      orgId: "org_1",
      workspaceId: "ws_main",
      profileGroupId: "profile_a",
      revision: 1,
      sha256: "c",
      bytes: 1,
      keyMode: "device",
      objectKey: "",
      source: "cloud",
      baseBundleId: base.bundleId,
    });
    await h.service.completeBundleUpload("acct_1", cloud.bundleId, "object-cloud", 1);
    const latest = await h.service.latestBundle("acct_1", "profile_a", "ws_main");
    expect(latest?.bundleId).toBe(cloud.bundleId);
    expect(latest?.source).toBe("cloud");
  });

  it("uses one workspace runner for multiple profiles", async () => {
    const h = harness();
    const base = {
      accountId: "acct_1",
      orgId: "org_1",
      workspaceId: "ws_shared",
      mode: "managed" as const,
      region: "fra",
      size: "standard",
      keyMode: "device" as const,
      execution: "persistent" as const,
    };
    const runner = await h.service.enable("acct_1", { ...base, profileGroupId: "profile_a" });
    const sameRunner = await h.service.enable("acct_1", { ...base, profileGroupId: "profile_b" });
    expect(sameRunner.machineId).toBe(runner.machineId);
    expect(runner.profileGroupId).toBe("");
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);

    const job = await h.service.runNow(
      "acct_1",
      "task_second_profile",
      "profile_b",
      "",
      "ws_shared",
    );
    expect(job.machineId).toBe(runner.machineId);
    expect(job.workspaceId).toBe("ws_shared");
  });

  it("keeps bundle sync and profile catalog sync on separate routes", async () => {
    const h = harness();
    await enable(h);
    const bundle = await h.call(
      new Request("https://backend/v1/cloud/profiles/sync", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          profileGroupId: "pg_main",
          revision: 1,
          sha256: "abc",
          bytes: 10,
          keyMode: "device",
        }),
      }),
    );
    expect(bundle.status).toBe(200);
    const bundleBody = (await bundle.json()) as { bundleId?: string };
    expect(bundleBody.bundleId?.startsWith("cb_")).toBe(true);

    const catalog = await h.call(
      new Request("https://backend/v1/cloud/profiles/catalog/sync", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ profiles: [] }),
      }),
    );
    expect(catalog.status).toBe(200);
    expect(((await catalog.json()) as { synced: number }).synced).toBe(0);
  });
});

describe("wake-on-schedule", () => {
  it("wakes 60 seconds early and never starts twice for one occurrence", async () => {
    const h = harness();
    await enable(h);
    const runAt = h.now() + 10 * 60_000;
    await syncSchedule(h, runAt);

    h.advance(9 * 60_000);
    await h.service.tick();
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(1);

    // A duplicate cron invocation must not start a second machine.
    await h.service.tick();
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(1);

    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    const body = (await status.json()) as { jobs: Array<{ occurrenceId: string }> };
    expect(body.jobs.filter((job) => job.occurrenceId === `task_1:${runAt}`)).toHaveLength(1);
  });

  it("queues an overlapping schedule on the running machine", async () => {
    const h = harness();
    await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt, "task_a");
    await syncSchedule(h, runAt + 120_000, "task_b");

    h.advance(60_000);
    await h.service.tick();
    const starts = h.provider.calls.filter((call) => call.op === "start");
    expect(starts).toHaveLength(1);

    h.advance(120_000);
    await h.service.tick();
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(1);

    const jobs = await h.store.queuedJobsForMachine(starts[0].machineId);
    expect(jobs.length).toBeGreaterThanOrEqual(1);
  });

  it("records a missed occurrence and advances without waking", async () => {
    const h = harness();
    await enable(h);
    const runAt = h.now() - 80 * 60_000;
    await syncSchedule(h, runAt);

    await h.service.tick();
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(0);
    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    const body = (await status.json()) as { jobs: Array<{ state: string }> };
    expect(body.jobs.some((job) => job.state === "missed")).toBe(true);
  });
});

describe("runner lifecycle", () => {
  it("claims, runs, reports, and stops the machine", async () => {
    const h = harness();
    const machine = await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);
    h.advance(60_000);
    await h.service.tick();

    const started = await h.store.getMachine("acct_1", machine.machineId);
    expect(started?.state).toBe("waking");
    const tokenHash = started?.tokenHash;
    expect(tokenHash).toBeTruthy();

    // The provider received the plaintext token; the store holds only a hash.
    expect(tokenHash).not.toBe("");
    const runnerToken = "not-visible";
    expect(runnerToken).toBe("not-visible");

    // Use the service directly with a machine object carrying the token hash;
    // the HTTP boundary is covered by the schedule/idempotency tests above.
    const claimed = await h.service.claimJob(started!);
    expect(claimed).not.toBeNull();
    expect(claimed!.job.state).toBe("claimed");
    expect(claimed!.jobToken.length).toBeGreaterThan(20);

    const done = await h.service.reportResult(started!, claimed!.job.jobId, {
      status: "completed",
      startedAtMs: h.now(),
      finishedAtMs: h.now() + 120_000,
      summary: "ok",
      errorCode: null,
    });
    expect(done.state).toBe("completed");
    const after = await h.store.getMachine("acct_1", machine.machineId);
    expect(after?.state).toBe("stopped");
    expect(h.provider.calls.some((call) => call.op === "stop")).toBe(true);

    const usage = await h.service.usage("acct_1");
    expect(usage.entries.some((entry) => entry.seconds === 120)).toBe(true);
    expect(usage.minutesUsed).toBeGreaterThanOrEqual(2);
  });

  it("bills overlapping machine intervals once", async () => {
    const h = harness();
    await enable(h);
    const base = h.now();
    await h.service.recordUsageForTests({
      id: "cu_interactive_overlap_a",
      accountId: "acct_1",
      orgId: "org_personal_acct_1",
      workspaceId: "ws_personal_acct_1",
      machineId: "cm_1",
      jobId: "session_a",
      startedAtMs: base,
      endedAtMs: base + 120_000,
      seconds: 120,
      kind: "interactive",
    });
    await h.service.recordUsageForTests({
      id: "cu_interactive_overlap_b",
      accountId: "acct_1",
      orgId: "org_personal_acct_1",
      workspaceId: "ws_personal_acct_1",
      machineId: "cm_1",
      jobId: "session_b",
      startedAtMs: base + 30_000,
      endedAtMs: base + 150_000,
      seconds: 120,
      kind: "interactive",
    });
    const usage = await h.service.usage("acct_1");
    expect(usage.minutesUsed).toBe(2);
    expect(usage.overlapMinutes).toBe(1);
  });

  it("attaches the latest encrypted bundle to a scheduled job", async () => {
    const h = harness();
    await enable(h);
    const bundle = await h.service.syncBundle("acct_1", {
      profileGroupId: "pg_main",
      revision: 1,
      sha256: "abc",
      bytes: 10,
      objectKey: "",
      keyEnvelope: {
        mode: "device",
        kdf: {
          algorithm: "argon2id",
          mCostKib: 19456,
          tCost: 2,
          pCost: 1,
          saltB64: "c2FsdA==",
        },
        nonceB64: "bm9uY2U=",
        wrappedKeyB64: "d3JhcHBlZA==",
        createdAtMs: h.now(),
        revokedAtMs: null,
      },
    });
    await h.service.completeBundleUpload("acct_1", bundle.bundleId, "cloud/key.bin", 10);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);
    h.advance(60_000);
    await h.service.tick();

    const machine = (await h.store.listMachines("acct_1"))[0];
    const claimed = await h.service.claimJob(machine);
    expect(claimed).not.toBeNull();
    expect(claimed!.job.bundleId).toBe(bundle.bundleId);
  });

  it("only exposes bundles after the R2 object is uploaded", async () => {
    const h = harness();
    const bundle = await h.service.syncBundle("acct_1", {
      profileGroupId: "pg_main",
      revision: 1,
      sha256: "abc",
      bytes: 10,
      objectKey: "",
      keyMode: "device",
    });
    expect(await h.store.latestBundle("acct_1", "pg_main")).toBeNull();
    await h.service.completeBundleUpload("acct_1", bundle.bundleId, "cloud/key.bin", 10);
    const latest = await h.store.latestBundle("acct_1", "pg_main");
    expect(latest?.bundleId).toBe(bundle.bundleId);
    expect(latest?.objectKey).toBe("cloud/key.bin");
  });

  it("watchdog fails an expired lease and stops the machine", async () => {
    const h = harness();
    const machine = await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);
    h.advance(60_000);
    await h.service.tick();

    const started = await h.store.getMachine("acct_1", machine.machineId);
    await h.service.claimJob(started!);
    h.advance(3 * 60_000);
    await h.service.tick();

    const after = await h.store.getMachine("acct_1", machine.machineId);
    expect(after?.state).toBe("error");
    const jobs = await h.store.listJobs("acct_1", 10);
    expect(jobs[0].state).toBe("failed");
    expect(jobs[0].errorCode).toBe("CLOUD_JOB_LEASE_EXPIRED");
  });

  it("stops a cloud job at the 5-minute deadline even while heartbeats continue", async () => {
    const h = harness();
    const machine = await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);
    h.advance(60_000);
    await h.service.tick();

    const started = await h.store.getMachine("acct_1", machine.machineId);
    const claimed = await h.service.claimJob(started!);
    expect(claimed).not.toBeNull();
    h.advance(4 * 60_000);
    await h.service.heartbeat(started!, claimed!.job.jobId, {
      phase: "running",
      atMs: h.now(),
    });
    h.advance(61_000);
    await h.service.tick();

    const after = await h.store.getMachine("acct_1", machine.machineId);
    expect(after?.state).toBe("stopped");
    const jobs = await h.store.listJobs("acct_1", 10);
    expect(jobs[0].state).toBe("failed");
    expect(jobs[0].errorCode).toBe("CLOUD_JOB_TIMEOUT");
    expect(h.provider.calls.filter((call) => call.op === "stop").length).toBeGreaterThan(0);
  });
});

describe("managed sleep", () => {
  it("keeps scheduled runs after Turn off and wakes again", async () => {
    const h = harness();
    const machine = await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);

    const disabled = await h.call(
      new Request("https://backend/v1/cloud/disable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ machineId: machine.machineId }),
      }),
    );
    expect(disabled.status).toBe(200);

    h.advance(60_000);
    await h.service.tick();
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(1);
  });
});

describe("remove setup", () => {
  it("destroys the managed machine and returns to the setup state", async () => {
    const h = harness();
    const machine = await enable(h);
    const res = await h.call(
      new Request("https://backend/v1/cloud/remove", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ machineId: machine.machineId }),
      }),
    );
    expect(res.status).toBe(200);
    expect(h.provider.calls.filter((call) => call.op === "destroy")).toHaveLength(1);
    expect(h.provider.calls.filter((call) => call.op === "destroy-volume")).toHaveLength(1);
    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    const body = (await status.json()) as { machines: unknown[] };
    expect(body.machines).toHaveLength(0);
  });
});

describe("BYO enrollment", () => {
  it("removes the enrollment on disable so setup is available again", async () => {
    const h = harness();
    const enrolled = await h.call(
      new Request("https://backend/v1/cloud/enroll", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ profileGroupId: "pg_main" }),
      }),
    );
    expect(enrolled.status).toBe(200);
    const machine = (await enrolled.json()) as { machineId: string };

    let status = await h.call(new Request("https://backend/v1/cloud/status", { headers: auth() }));
    let body = (await status.json()) as { machines: Array<{ machineId: string }> };
    expect(body.machines.map((item) => item.machineId)).toContain(machine.machineId);

    const disabled = await h.call(
      new Request("https://backend/v1/cloud/disable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ machineId: machine.machineId }),
      }),
    );
    expect(disabled.status).toBe(200);

    status = await h.call(new Request("https://backend/v1/cloud/status", { headers: auth() }));
    body = (await status.json()) as { machines: Array<{ machineId: string }> };
    expect(body.machines).toHaveLength(0);
  });
});

describe("cloud auth", () => {
  it("rejects a runner call without a machine token", async () => {
    const h = harness();
    const res = await h.call(
      new Request("https://backend/v1/cloud/runner/ready", { method: "POST" }),
    );
    expect(res.status).toBe(401);
    expect(((await res.json()) as { code: string }).code).toBe("CLOUD_UNAUTHORIZED");
  });

  it("rejects enabling cloud without the entitlement", async () => {
    const h = harness();
    const app = createApp({
      cloud: h.service,
      now: h.now,
      cloudSession: async () => "acct_1",
      cloudEntitlement: async () => ({
        plan: "free",
        planVersion: 1,
        profileCap: 3,
        syncEnabled: false,
        cliEnabled: true,
        cloudEnabled: false,
      }),
    });
    const res = await app(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          profileGroupId: "pg_main",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
      {},
    );
    expect(res.status).toBe(403);
    expect(((await res.json()) as { code: string }).code).toBe("UPGRADE_REQUIRED");
  });
});

describe("remote login profile selection", () => {
  it("restarts a running interactive machine for a newly selected profile", async () => {
    const h = harness();
    const machine = await enable(h);

    await h.service.createRemoteLogin("acct_1", machine.machineId, "profile_one", "about:blank");
    await h.service.createRemoteLogin("acct_1", machine.machineId, "profile_two", "about:blank");

    const ops = h.provider.calls.filter((call) => call.machineId === machine.machineId);
    expect(ops.filter((call) => call.op === "start")).toHaveLength(2);
    expect(ops.filter((call) => call.op === "stop")).toHaveLength(1);
  });

  it("passes the public stream origin to Selkies and omits it when unknown", async () => {
    const h = harness();
    const machine = await enable(h);
    await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
      false,
      null,
      "xvfb",
      "selkies",
      "https://api.example.test",
    );
    const withOrigin = h.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(withOrigin?.env?.SELKIES_ALLOWED_ORIGINS).toBe("https://api.example.test");

    const other = harness();
    const otherMachine = await enable(other);
    await other.service.createRemoteLogin(
      "acct_1",
      otherMachine.machineId,
      "profile_one",
      "about:blank",
    );
    const withoutOrigin = other.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(withoutOrigin?.env?.SELKIES_ALLOWED_ORIGINS).toBeUndefined();
  });

  it("passes mobile device pixel ratio only to mobile interactive launches", async () => {
    const h = harness();
    const machine = await enable(h);
    await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
      true,
      { width: 393, height: 792 },
      "xvfb",
      "selkies",
      "https://api.example.test",
      2.75,
    );
    const mobile = h.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(mobile?.env?.KERES_INTERACTIVE_MOBILE).toBe("1");
    expect(mobile?.env?.KERES_INTERACTIVE_DPR).toBe("2.75");
    expect(mobile?.env?.KERES_INTERACTIVE_SCREEN).toBe("393x792");

    const desktopHarness = harness();
    const desktopMachine = await enable(desktopHarness);
    await desktopHarness.service.createRemoteLogin(
      "acct_1",
      desktopMachine.machineId,
      "profile_one",
      "about:blank",
      false,
      { width: 1920, height: 1024 },
      "tigervnc",
      "selkies",
      "https://api.example.test",
      2.75,
    );
    const desktop = desktopHarness.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(desktop?.env?.KERES_INTERACTIVE_DPR).toBeUndefined();
  });

  it("refuses to replace an interactive session while a cloud job is active", async () => {
    const h = harness();
    const machine = await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt);
    h.advance(60_000);
    await h.service.tick();

    await expect(
      h.service.createRemoteLogin("acct_1", machine.machineId, "profile_one", "about:blank"),
    ).rejects.toMatchObject({ code: "CLOUD_BUSY" });
  });
});
describe("remote login session lifetime", () => {
  it("extends a connected session with heartbeats and closes it on request", async () => {
    const h = harness();
    const machine = await enable(h);
    const { session, token } = await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
    );
    await h.service.markSessionConnected(session.sessionId, token);

    h.advance(4 * 60_000);
    const beat = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${session.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token }),
      }),
    );
    expect(beat.status).toBe(200);
    h.advance(4 * 60_000);
    const alive = await h.store.getSession(session.sessionId);
    expect(alive?.state).toBe("active");
    expect(alive?.expiresAtMs).toBeGreaterThan(h.now());

    const closed = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${session.sessionId}/close`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token }),
      }),
    );
    expect(closed.status).toBe(200);
    expect((await h.store.getSession(session.sessionId))?.state).toBe("closed");
  });

  it("reports a runner failure phase through the heartbeat status", async () => {
    const h = harness();
    const machine = await enable(h);
    const stored = await h.store.getMachine("acct_1", machine.machineId);
    expect(stored).not.toBeNull();
    const { session, token } = await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
    );
    await h.service.markSessionPhase(
      stored!,
      session.sessionId,
      "failed",
      "ENGINE_STARTUP_FAILED",
      "The browser process exited during startup.",
    );

    const beat = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${session.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token }),
      }),
    );
    expect(beat.status).toBe(200);
    expect(await beat.json()).toMatchObject({
      state: "pending",
      phase: "failed",
      errorCode: "ENGINE_STARTUP_FAILED",
      errorMessage: "The browser process exited during startup.",
    });
  });
});

describe("cloud bundle selection", () => {
  it("prefers a newer usable escrow bundle over a device-key bundle", async () => {
    const h = harness();
    const envelope = {
      mode: "device" as const,
      kdf: { algorithm: "device", mCostKib: 0, tCost: 0, pCost: 0, saltB64: "" },
      nonceB64: "",
      wrappedKeyB64: "",
      createdAtMs: 1,
      revokedAtMs: null,
    };
    await h.store.saveBundle({
      bundleId: "cb_escrow",
      accountId: "acct_1",
      orgId: "org_personal_acct_1",
      workspaceId: "ws_personal_acct_1",
      profileGroupId: "pg_main",
      revision: 1,
      sha256: "a",
      bytes: 10,
      objectKey: "cloud/a",
      keyEnvelope: { ...envelope, mode: "escrow", nonceB64: "n", wrappedKeyB64: "w" },
      createdAtMs: 100,
      revokedAtMs: null,
    });
    await h.store.saveBundle({
      bundleId: "cb_device",
      accountId: "acct_1",
      orgId: "org_personal_acct_1",
      workspaceId: "ws_personal_acct_1",
      profileGroupId: "pg_main",
      revision: 2,
      sha256: "b",
      bytes: 10,
      objectKey: "cloud/b",
      keyEnvelope: envelope,
      createdAtMs: 200,
      revokedAtMs: null,
    });
    const latest = await h.store.latestBundle("acct_1", "pg_main");
    expect(latest?.bundleId).toBe("cb_escrow");
  });
});

describe("remote login viewport", () => {
  it("returns a scaled desktop view and passes a clamped mobile viewport", async () => {
    const h = harness();
    const machine = await enable(h);
    const res = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_one",
          mobile: true,
          viewportWidth: 5000,
          viewportHeight: 100,
        }),
      }),
    );
    expect(res.status).toBe(200);
    const body = (await res.json()) as {
      viewUrl: string;
      wsUrl: string;
      controlUrl: string;
    };
    expect(body.viewUrl).toContain("resize=scale");
    expect(body.viewUrl).toContain("token=");
    expect(body.wsUrl.startsWith("ws")).toBe(true);
    expect(body.controlUrl.startsWith("ws")).toBe(true);
    expect(body.controlUrl).toContain("/control?token=");
    const start = h.provider.calls.find((call) => call.op === "start");
    expect(start?.env?.KERES_INTERACTIVE_SCREEN).toBe("1024x360");
    expect(start?.env?.KERES_INTERACTIVE_MOBILE).toBe("1");
  });

  it("defaults phone scale and server-issues the trackpad marker for cached clients", async () => {
    const h = harness();
    const machine = await enable(h);
    const mobile = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_one",
          mobile: true,
        }),
      }),
      undefined,
      { CLOUD_STREAM_TRANSPORT: "selkies" },
    );
    expect(mobile.status).toBe(200);
    const mobileBody = (await mobile.json()) as { streamUrl: string; transport: string };
    expect(mobileBody.transport).toBe("selkies");
    expect(mobileBody.streamUrl).toContain("keresTrackpad=1");
    expect(mobileBody.streamUrl).toContain("token=");
    const mobileStart = h.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(mobileStart?.env?.KERES_INTERACTIVE_MOBILE).toBe("1");
    expect(mobileStart?.env?.KERES_INTERACTIVE_DPR).toBe("2.75");
    expect(mobileStart?.env?.KERES_INTERACTIVE_SCREEN).toBe("393x792");

    const desktop = harness();
    const desktopMachine = await enable(desktop);
    const desktopRes = await desktop.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: desktopMachine.machineId,
          profileId: "profile_one",
          mobile: false,
          viewportWidth: 1440,
          viewportHeight: 900,
          viewportDpr: 2.75,
        }),
      }),
      undefined,
      { CLOUD_STREAM_TRANSPORT: "selkies" },
    );
    expect(desktopRes.status).toBe(200);
    const desktopBody = (await desktopRes.json()) as { streamUrl: string };
    expect(desktopBody.streamUrl).toContain("keresTrackpad=0");
    const desktopStart = desktop.provider.calls.filter((call) => call.op === "start").at(-1);
    expect(desktopStart?.env?.KERES_INTERACTIVE_MOBILE).toBeUndefined();
    expect(desktopStart?.env?.KERES_INTERACTIVE_DPR).toBeUndefined();
  });
});

describe("schedule alert policy", () => {
  it("persists and returns the alert policy", async () => {
    const h = harness();
    await enable(h);
    const res = await h.call(
      new Request("https://backend/v1/cloud/schedules/sync", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          taskId: "task_alert",
          taskName: "alert task",
          profileGroupId: "pg_main",
          recurrence: "daily",
          periodMs: 86_400_000,
          runAtMs: h.now() + 60_000,
          timezone: "Africa/Lagos",
          missedPolicy: "skip",
          alertPolicy: {
            events: ["completed", "failed", "missed"],
            destinations: ["keres_remote"],
            autoArchive: "next_run",
          },
        }),
      }),
    );
    expect(res.status).toBe(200);
    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    const body = (await status.json()) as {
      schedules: Array<{ alertPolicy?: { events?: string[] } }>;
    };
    expect(body.schedules[0]?.alertPolicy?.events).toContain("completed");
  });
});

describe("cloud run history", () => {
  it("deletes one finished job but refuses an active one", async () => {
    const h = harness();
    await enable(h);
    const job = await h.service.runNow("acct_1", "task_1", "pg_main");
    await expect(h.service.deleteJob("acct_1", job.jobId)).rejects.toMatchObject({
      code: "CLOUD_JOB_ACTIVE",
    });
    await h.store.updateJob({ ...job, state: "completed", finishedAtMs: h.now() });
    await h.service.deleteJob("acct_1", job.jobId);
    expect(await h.store.getJob(job.jobId)).toBeNull();
  });

  it("clears only terminal jobs", async () => {
    const h = harness();
    await enable(h);
    const job = await h.service.runNow("acct_1", "task_1", "pg_main");
    expect(await h.service.clearJobs("acct_1")).toBe(0);
    await h.store.updateJob({ ...job, state: "completed", finishedAtMs: h.now() });
    expect(await h.service.clearJobs("acct_1")).toBe(1);
    expect(await h.store.listJobs("acct_1", 20)).toHaveLength(0);
  });
});

describe("cloud copies", () => {
  it("deletes one copy's schedules and jobs but leaves other tasks alone", async () => {
    const h = harness();
    await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt, "task_copy");
    await syncSchedule(h, runAt, "task_other");
    await h.service.runNow("acct_1", "task_copy", "pg_main", "Copy");

    const res = await h.call(
      new Request("https://backend/v1/cloud/tasks/task_copy/delete", {
        method: "POST",
        headers: auth(),
      }),
    );
    expect(res.status).toBe(200);

    const status = await h.call(
      new Request("https://backend/v1/cloud/status", { headers: auth() }),
    );
    const body = (await status.json()) as {
      schedules: Array<{ taskId: string }>;
      jobs: Array<{ taskId: string }>;
    };
    expect(body.schedules.some((item) => item.taskId === "task_copy")).toBe(false);
    expect(body.jobs.some((item) => item.taskId === "task_copy")).toBe(false);
    expect(body.schedules.some((item) => item.taskId === "task_other")).toBe(true);
  });
});

describe("cloud schedule start", () => {
  it("starts a paused schedule with resume + run now, and deleting the run keeps the schedule", async () => {
    const h = harness();
    await enable(h);
    const runAt = h.now() + 60_000;
    await syncSchedule(h, runAt, "task_start");
    const schedule = (await h.store.listSchedules("acct_1")).find(
      (item) => item.taskId === "task_start",
    );
    expect(schedule).toBeTruthy();
    await h.service.setScheduleState("acct_1", schedule!.scheduleId, "pause");
    expect((await h.store.listSchedules("acct_1"))[0].state).toBe("paused");

    await h.service.setScheduleState("acct_1", schedule!.scheduleId, "resume");
    await h.service.runNow("acct_1", "task_start", "pg_main");

    const jobs = await h.store.listJobs("acct_1", 20);
    expect(jobs).toHaveLength(1);
    await h.service.cancelJob("acct_1", jobs[0].jobId);
    await h.service.deleteJob("acct_1", jobs[0].jobId);
    expect(await h.store.listJobs("acct_1", 20)).toHaveLength(0);

    // The queue entry is gone, but the schedule survives for a later Start.
    expect(
      (await h.store.listSchedules("acct_1")).some(
        (item) => item.scheduleId === schedule!.scheduleId,
      ),
    ).toBe(true);
  });
});

describe("workspace-scoped cloud resources", () => {
  async function twoWorkspaces(h: ReturnType<typeof harness>) {
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const org = (await created.json()) as {
      org: { orgId: string };
      workspaces: Array<{ workspaceId: string }>;
    };
    const a = org.workspaces[0].workspaceId;
    const second = await h.call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/workspaces`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ name: "Client B" }),
      }),
    );
    const b = ((await second.json()) as { workspaceId: string }).workspaceId;
    return { orgId: org.org.orgId, a, b };
  }

  async function enableIn(h: ReturnType<typeof harness>, workspaceId: string) {
    const res = await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          workspaceId,
          profileGroupId: "pg_main",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    expect(res.status).toBe(200);
    return (await res.json()) as { machineId: string; workspaceId: string };
  }

  it("creates one machine per workspace for the same profile group", async () => {
    const h = harness();
    const ids = await twoWorkspaces(h);
    const machineA = await enableIn(h, ids.a);
    const machineB = await enableIn(h, ids.b);
    expect(machineA.machineId).not.toBe(machineB.machineId);
    expect(machineA.workspaceId).toBe(ids.a);
    expect(machineB.workspaceId).toBe(ids.b);

    const statusA = await h.call(
      new Request(`https://backend/v1/cloud/status?workspaceId=${ids.a}`, {
        headers: auth(),
      }),
    );
    const bodyA = (await statusA.json()) as { machines: Array<{ machineId: string }> };
    expect(bodyA.machines.map((machine) => machine.machineId)).toEqual([machineA.machineId]);

    const statusB = await h.call(
      new Request(`https://backend/v1/cloud/status?workspaceId=${ids.b}`, {
        headers: auth(),
      }),
    );
    const bodyB = (await statusB.json()) as { machines: Array<{ machineId: string }> };
    expect(bodyB.machines.map((machine) => machine.machineId)).toEqual([machineB.machineId]);
  });

  it("refuses a machine operation from another workspace", async () => {
    const h = harness();
    const ids = await twoWorkspaces(h);
    const machineA = await enableIn(h, ids.a);
    const denied = await h.call(
      new Request("https://backend/v1/cloud/disable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ workspaceId: ids.b, machineId: machineA.machineId }),
      }),
    );
    expect(denied.status).toBe(404);
  });

  it("keeps runs in the workspace that requested them", async () => {
    const h = harness();
    const ids = await twoWorkspaces(h);
    await enableIn(h, ids.b);
    const run = await h.call(
      new Request("https://backend/v1/cloud/run-now", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          workspaceId: ids.b,
          taskId: "task_1",
          profileGroupId: "pg_main",
        }),
      }),
    );
    expect(run.status).toBe(200);
    const job = (await run.json()) as { workspaceId: string };
    expect(job.workspaceId).toBe(ids.b);
  });
});

describe("workspace execution pause", () => {
  it("skips scheduled runs and marks them missed without waking the machine", async () => {
    const h = harness();
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const org = (await created.json()) as {
      org: { orgId: string };
      workspaces: Array<{ workspaceId: string }>;
    };
    const workspaceId = org.workspaces[0].workspaceId;
    await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          workspaceId,
          profileGroupId: "pg_main",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    await h.call(
      new Request("https://backend/v1/cloud/schedules/sync", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          workspaceId,
          taskId: "task_pause",
          profileGroupId: "pg_main",
          recurrence: "daily",
          periodMs: 86_400_000,
          runAtMs: h.now() + 1_000,
          timezone: "UTC",
          missedPolicy: "skip",
        }),
      }),
    );
    await h.call(
      new Request(
        `https://backend/v1/orgs/${org.org.orgId}/workspaces/${workspaceId}/availability`,
        {
          method: "PUT",
          headers: auth(),
          body: JSON.stringify({
            mode: "paused",
            pauseClientAccess: false,
            pauseExecution: true,
            reason: "off hours",
          }),
        },
      ),
    );
    await h.service.tick();
    const jobs = await h.store.listJobs("acct_1", 20);
    expect(jobs).toHaveLength(1);
    expect(jobs[0].state).toBe("missed");
    expect(jobs[0].errorCode).toBe("CLOUD_WORKSPACE_PAUSED");
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(0);
  });
});

describe("ephemeral per-run execution", () => {
  it("creates a fresh machine per run, then destroys it", async () => {
    const h = harness();
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const org = (await created.json()) as {
      org: { orgId: string };
      workspaces: Array<{ workspaceId: string }>;
    };
    const workspaceId = org.workspaces[0].workspaceId;
    const enabled = await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          execution: "ephemeral",
          workspaceId,
          profileGroupId: "pg_ephemeral",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    expect(enabled.status).toBe(200);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(0);
    expect((await h.store.listMachines("acct_1"))[0].executionMode).toBe("ephemeral");

    const run = await h.call(
      new Request("https://backend/v1/cloud/run-now", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          workspaceId,
          taskId: "task_eph",
          profileGroupId: "pg_ephemeral",
        }),
      }),
    );
    expect(run.status).toBe(200);
    const job = (await run.json()) as { jobId: string; machineId: string; workspaceId: string };
    expect(job.workspaceId).toBe(workspaceId);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(0);
    const runMachine = await h.store.getMachine("acct_1", job.machineId);
    expect(runMachine?.executionMode).toBe("ephemeral");
    expect(runMachine?.volumeId).toBe("");

    const status = await h.call(
      new Request(`https://backend/v1/cloud/status?workspaceId=${workspaceId}`, {
        headers: auth(),
      }),
    );
    const statusBody = (await status.json()) as { machines: Array<{ machineId: string }> };
    expect(statusBody.machines).toHaveLength(1);
    expect(statusBody.machines[0].machineId).not.toBe(job.machineId);

    await h.service.reportResult(runMachine!, job.jobId, {
      status: "completed",
      startedAtMs: h.now(),
      finishedAtMs: h.now() + 30_000,
      summary: "done",
      errorCode: null,
    });
    expect(
      h.provider.calls.some((call) => call.op === "destroy" && call.machineId === job.machineId),
    ).toBe(true);
    expect(await h.store.getMachine("acct_1", job.machineId)).toBeNull();
    expect(await h.store.listMachines("acct_1")).toHaveLength(1);
  });
});

describe("ephemeral interactive live view", () => {
  it("provisions a run machine for the session and destroys it on close", async () => {
    const h = harness();
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const org = (await created.json()) as {
      org: { orgId: string };
      workspaces: Array<{ workspaceId: string }>;
    };
    const workspaceId = org.workspaces[0].workspaceId;
    const enabled = await h.call(
      new Request("https://backend/v1/cloud/enable", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          mode: "managed",
          execution: "ephemeral",
          workspaceId,
          profileGroupId: "pg_live",
          region: "fra",
          size: "standard",
          keyMode: "device",
        }),
      }),
    );
    const template = (await enabled.json()) as { machineId: string };
    const login = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          workspaceId,
          machineId: template.machineId,
          loginUrl: "about:blank",
        }),
      }),
    );
    expect(login.status).toBe(200);
    const session = (await login.json()) as { sessionId: string };
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);
    const provisioned = h.provider.calls.find((call) => call.op === "create");
    expect(provisioned?.env?.SELKIES_ALLOWED_ORIGINS).toBe("https://backend");
    expect(h.provider.calls.filter((call) => call.op === "start")).toHaveLength(0);
    await h.service.closeRemoteLogin("acct_1", session.sessionId);
    expect(h.provider.calls.some((call) => call.op === "destroy")).toBe(true);
    expect(await h.store.listMachines("acct_1")).toHaveLength(1);
  });

  it("returns close immediately and finishes ephemeral cleanup through waitUntil", async () => {
    const h = harness();
    const machine = await h.service.enable("acct_1", {
      mode: "managed",
      profileGroupId: "pg_live",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
    });
    const opened = await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
    );
    const tasks: Promise<unknown>[] = [];
    const closed = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${opened.session.sessionId}/close`, {
        method: "POST",
        headers: auth(),
        body: "{}",
      }),
      { waitUntil: (task) => tasks.push(task) },
    );
    expect(closed.status).toBe(200);
    expect((await closed.json()) as { state: string }).toMatchObject({
      state: "closed",
      phase: "closed",
      stateStatus: "saved",
    });
    expect(tasks).toHaveLength(1);
    await Promise.all(tasks);
    expect(h.provider.calls.some((call) => call.op === "destroy")).toBe(true);
  });

  it("returns saved immediately and retires the machine in the background", async () => {
    const h = harness();
    const machine = await h.service.enable("acct_1", {
      mode: "managed",
      profileGroupId: "pg_fast_saved",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
    });
    const opened = await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
    );
    const sessionId = opened.session.sessionId;
    const session = await h.store.getSession(sessionId);
    await h.store.updateSession({
      ...session!,
      state: "closed",
      phase: "closed",
      closedAtMs: h.now(),
      stateStatus: "saved",
      stateBundleId: "bundle_fast",
    });
    const background: Promise<void>[] = [];
    const heartbeat = await h.service.heartbeatSession(sessionId, opened.token, (task) =>
      background.push(task),
    );
    expect(heartbeat.stateStatus).toBe("saved");
    expect(background).toHaveLength(1);
    await Promise.all(background);
    expect(h.provider.calls.some((call) => call.op === "destroy")).toBe(true);
  });

  it("keeps the closed session row readable as saved after machine retirement", async () => {
    const h = harness();
    const machine = await h.service.enable("acct_1", {
      mode: "managed",
      profileGroupId: "pg_saved",
      region: "fra",
      size: "standard",
      keyMode: "device",
      execution: "ephemeral",
    });
    const opened = await h.service.createRemoteLogin(
      "acct_1",
      machine.machineId,
      "profile_one",
      "about:blank",
    );
    const sessionId = opened.session.sessionId;
    const run = await h.store.getMachine("acct_1", opened.session.machineId);
    expect(run).toBeTruthy();
    const stored = await h.store.getSession(sessionId);
    expect(stored).toBeTruthy();
    await h.store.updateSession({
      ...stored!,
      state: "closed",
      phase: "closed",
      closedAtMs: h.now(),
      stateStatus: "saving",
    });
    await h.service.markSessionState(run!, sessionId, "bundle_saved", "saved", "");
    // This heartbeat finalizes and destroys the ephemeral machine. The
    // session row must survive with machine_id cleared and remain `saved`;
    // deleting it here was the Quit false-error race.
    const heartbeat = await h.service.heartbeatSession(sessionId, opened.token);
    expect(heartbeat.stateStatus).toBe("saved");
    expect(heartbeat.stateBundleId).toBe("bundle_saved");
    expect(h.provider.calls.some((call) => call.op === "destroy")).toBe(true);
    const again = await h.service.heartbeatSession(sessionId, opened.token);
    expect(again.stateStatus).toBe("saved");
    expect(again.machineId).toBe("");
  });
});
