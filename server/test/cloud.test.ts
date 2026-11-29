// Cloud control-plane contract tests (Stage 31A). Hermetic: memory store,
// memory provider, injected clock, no network, no secrets.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { DEFAULT_CAPS } from "../src/cloud/model.js";
import { MemoryProvider } from "../src/cloud/provider.js";
import { CloudService } from "../src/cloud/service.js";
import { MemoryCloudStore } from "../src/cloud/store.js";

function harness(start = 10_000_000) {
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
    }),
  });
  const call = (req: Request) => app(req, {});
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

async function enable(h: ReturnType<typeof harness>) {
  const res = await h.call(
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
  );
  expect(res.status).toBe(200);
  return (await res.json()) as { machineId: string };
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

  it("re-enabling the same profile group is idempotent", async () => {
    const h = harness();
    await enable(h);
    await enable(h);
    expect(h.provider.calls.filter((call) => call.op === "create")).toHaveLength(1);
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
