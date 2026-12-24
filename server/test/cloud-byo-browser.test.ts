// Self-hosted (BYO) cloud browser contract tests. Hermetic memory store,
// memory provider, escrow key, injected clock, and stubbed fetch where needed.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { DEFAULT_CAPS } from "../src/cloud/model.js";
import { MemoryProvider } from "../src/cloud/provider.js";
import { CloudService, normalizePublicBaseUrl } from "../src/cloud/service.js";
import { MemoryCloudStore } from "../src/cloud/store.js";

const ESCROW_KEY = Buffer.alloc(32, 9).toString("base64");
const DATA_KEY = Buffer.alloc(32, 3).toString("base64");

function auth(): Record<string, string> {
  return { authorization: "Bearer session", "content-type": "application/json" };
}

function harness() {
  let now = 1_800_000_000_000;
  const store = new MemoryCloudStore();
  const provider = new MemoryProvider();
  const service = new CloudService(
    store,
    provider,
    "0.1.3",
    { ...DEFAULT_CAPS, monthlyMinutes: 600 },
    () => now,
    ESCROW_KEY,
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
  const call = (
    req: Request,
    env: Record<string, string> = {},
    ctx?: { waitUntil(task: Promise<unknown>): void },
  ) => app(req, env, ctx);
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

async function setupByo(
  h: ReturnType<typeof harness>,
  options: { publicBaseUrl?: string; workspaceId?: string } = {},
) {
  const enroll = await h.call(
    new Request("https://backend/v1/cloud/enroll", {
      method: "POST",
      headers: auth(),
      body: JSON.stringify({ profileGroupId: "profile_1" }),
    }),
  );
  expect(enroll.status).toBe(200);
  const enrolled = (await enroll.json()) as { machineId: string; token: string };
  const machine = await h.store.getMachine("acct_1", enrolled.machineId);
  expect(machine).not.toBeNull();
  const ready = await h.call(
    new Request("https://backend/v1/cloud/runner/ready", {
      method: "POST",
      headers: {
        authorization: `Bearer ${enrolled.token}`,
        "content-type": "application/json",
      },
      body: JSON.stringify({
        runnerVersion: "0.1.3",
        imageVersion: "v0.1.81",
        taskSchemaVersion: 5,
        ...(options.publicBaseUrl === undefined
          ? { publicBaseUrl: "https://browser.example.test" }
          : { publicBaseUrl: options.publicBaseUrl }),
      }),
    }),
  );
  expect(ready.status).toBe(200);
  const bundle = await h.service.syncBundle("acct_1", {
    orgId: machine!.orgId,
    workspaceId: options.workspaceId ?? machine!.workspaceId,
    profileGroupId: "profile_1",
    revision: 1,
    sha256: "sha",
    bytes: 10,
    keyMode: "escrow",
    dataKeyB64: DATA_KEY,
    objectKey: "",
    source: "desktop",
  });
  await h.service.completeBundleUpload("acct_1", bundle.bundleId, "cloud/key.bin", 10);
  return { machine: machine!, token: enrolled.token, bundle };
}

describe("BYO interactive cloud browser", () => {
  it("claims, reports, closes, saves without touching a provider API", async () => {
    const h = harness();
    const { machine, token, bundle } = await setupByo(h);

    const login = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "https://example.com/login",
          mobile: true,
          viewportWidth: 393,
          viewportHeight: 792,
          viewportDpr: 2.75,
        }),
      }),
      { CLOUD_STREAM_TRANSPORT: "selkies" },
    );
    expect(login.status).toBe(200);
    const created = (await login.json()) as {
      sessionId: string;
      token: string;
      transport: string;
      streamUrl: string;
    };
    expect(created.transport).toBe("selkies");
    expect(created.streamUrl).toContain(`/v1/cloud/sessions/${created.sessionId}/stream/`);

    const heartbeat = await h.call(
      new Request(
        `https://backend/v1/cloud/remote-login/${created.sessionId}/heartbeat`,
        {
          method: "POST",
          headers: auth(),
          body: JSON.stringify({ token: created.token }),
        },
      ),
    );
    expect(heartbeat.status).toBe(200);
    const heartbeatBody = (await heartbeat.json()) as {
      streamAvailable: boolean;
      streamErrorCode: string;
    };
    expect(heartbeatBody.streamAvailable).toBe(true);
    expect(heartbeatBody.streamErrorCode).toBe("");

    const machineHeaders = {
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
    };
    const claim = await h.call(
      new Request("https://backend/v1/cloud/runner/interactive/claim", {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({}),
      }),
    );
    expect(claim.status).toBe(200);
    const claimed = (await claim.json()) as {
      session: {
        sessionId: string;
        profileId: string;
        loginUrl: string;
        mobile: boolean;
        viewportWidth: number;
        viewportHeight: number;
        viewportDpr: number;
        x11Mode: string;
        transport: string;
        streamOrigin: string;
        bundleId: string;
        bundleDownloadPath: string;
        bundleKey: string;
        workspaceId: string;
      } | null;
    };
    expect(claimed.session?.sessionId).toBe(created.sessionId);
    expect(claimed.session?.profileId).toBe("profile_1");
    expect(claimed.session?.loginUrl).toBe("https://example.com/login");
    expect(claimed.session?.mobile).toBe(true);
    expect(claimed.session?.viewportWidth).toBe(393);
    expect(claimed.session?.viewportDpr).toBe(2.75);
    expect(claimed.session?.transport).toBe("selkies");
    expect(claimed.session?.streamOrigin).toBe("https://backend");
    expect(claimed.session?.bundleId).toBe(bundle.bundleId);
    expect(claimed.session?.bundleKey).toBe(DATA_KEY);

    const secondClaim = await h.call(
      new Request("https://backend/v1/cloud/runner/interactive/claim", {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({}),
      }),
    );
    expect(((await secondClaim.json()) as { session: unknown }).session).toBeNull();

    const phase = await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${created.sessionId}/phase`, {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({ phase: "ready" }),
      }),
    );
    expect(phase.status).toBe(200);
    await h.service.markSessionConnected(created.sessionId, created.token);
    await h.advance(60_000);

    const close = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${created.sessionId}/close`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({}),
      }),
    );
    expect(close.status).toBe(200);
    const closed = (await close.json()) as {
      state: string;
      stateStatus: string;
      streamAvailable: boolean;
      streamErrorCode: string;
    };
    expect(closed.state).toBe("closed");
    expect(closed.stateStatus).toBe("saving");
    expect(closed.streamAvailable).toBe(false);
    expect(closed.streamErrorCode).toBe("CLOUD_SESSION_CLOSED");

    const status = await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${created.sessionId}/status`, {
        method: "GET",
        headers: machineHeaders,
      }),
    );
    expect(status.status).toBe(200);
    const statusBody = (await status.json()) as { state: string; stateStatus: string };
    expect(statusBody.state).toBe("closed");
    expect(statusBody.stateStatus).toBe("saving");

    // A late stream request for a closed session is a clean 410, never a raw
    // "Remote browser is not available" configuration error.
    const lateStream = await h.call(
      new Request(
        `https://backend/v1/cloud/sessions/${created.sessionId}/stream/?token=${encodeURIComponent(created.token)}`,
      ),
    );
    expect(lateStream.status).toBe(410);
    expect(((await lateStream.json()) as { code: string }).code).toBe("CLOUD_SESSION_CLOSED");

    await h.service.markSessionState(machine, created.sessionId, "bundle_saved", "saved", "");
    const saved = await h.call(
      new Request(
        `https://backend/v1/cloud/remote-login/${created.sessionId}/heartbeat`,
        {
          method: "POST",
          headers: auth(),
          body: JSON.stringify({ token: created.token }),
        },
      ),
    );
    const savedBody = (await saved.json()) as { stateStatus: string };
    expect(savedBody.stateStatus).toBe("saved");

    const storedMachine = await h.store.getMachine("acct_1", machine.machineId);
    expect(storedMachine?.state).toBe("running");
    expect(h.provider.calls).toHaveLength(0);

    // Closing the browser does not remove the self-hosted server; it can open
    // a fresh session immediately.
    const reopen = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "about:blank",
        }),
      }),
    );
    expect(reopen.status).toBe(200);
  });

  it("keeps interactive profile saves separate from workspace job bundles", async () => {
    const h = harness();
    const { machine, bundle } = await setupByo(h);
    h.advance(1_000);
    const profileSave = await h.service.syncBundle("acct_1", {
      orgId: machine.orgId,
      workspaceId: machine.workspaceId,
      profileGroupId: "profile_1",
      revision: 1,
      sha256: "profile",
      bytes: 20,
      keyMode: "escrow",
      dataKeyB64: DATA_KEY,
      objectKey: "",
      source: "cloud",
      baseBundleId: bundle.bundleId,
    });
    await h.service.completeBundleUpload(
      "acct_1",
      profileSave.bundleId,
      "cloud/profile.bin",
      20,
    );
    expect(profileSave.bundleScope).toBe("profile");
    expect(bundle.bundleScope).toBe("workspace");

    const job = await h.service.runNow("acct_1", "task_1", "profile_1", "Task", machine.workspaceId);
    const current = (await h.store.getMachine("acct_1", machine.machineId))!;
    const claimed = await h.service.claimJob(current);
    expect(claimed).not.toBeNull();
    expect(claimed!.job.bundleId).toBe(bundle.bundleId);
    expect(claimed!.profileBundleId).toBe(profileSave.bundleId);
    expect(claimed!.job.jobId).toBe(job.jobId);
  });

  it("tracks save progress and re-arms a failed save for retry", async () => {
    const h = harness();
    const { machine, token } = await setupByo(h);
    const machineHeaders = {
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
    };
    const loginRes = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "about:blank",
        }),
      }),
      { CLOUD_STREAM_TRANSPORT: "selkies" },
    );
    const login = (await loginRes.json()) as { sessionId: string; token: string };
    await h.service.markSessionConnected(login.sessionId, login.token);
    await h.advance(1_000);
    await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/close`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({}),
      }),
    );
    const progressRes = await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${login.sessionId}/state`, {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({ status: "saving", progress: "uploading" }),
      }),
    );
    expect(progressRes.status).toBe(200);
    const heartbeat = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: login.token }),
      }),
    );
    const progressBody = (await heartbeat.json()) as {
      stateStatus: string;
      saveProgress: string;
    };
    expect(progressBody.stateStatus).toBe("saving");
    expect(progressBody.saveProgress).toBe("uploading");

    await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${login.sessionId}/state`, {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({ status: "failed", errorMessage: "upload failed" }),
      }),
    );
    const failedHeartbeat = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: login.token }),
      }),
    );
    const failedBody = (await failedHeartbeat.json()) as {
      stateStatus: string;
      stateError: string;
      saveRetryAvailable: boolean;
    };
    expect(failedBody.stateStatus).toBe("failed");
    expect(failedBody.stateError).toBe("upload failed");
    expect(failedBody.saveRetryAvailable).toBe(true);

    const retry = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/retry-save`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: login.token }),
      }),
    );
    expect(retry.status).toBe(200);
    const retried = (await retry.json()) as { stateStatus: string; saveProgress: string };
    expect(retried.stateStatus).toBe("saving");
    expect(retried.saveProgress).toBe("retrying");

    const runnerStatus = await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${login.sessionId}/status`, {
        method: "GET",
        headers: machineHeaders,
      }),
    );
    const statusBody = (await runnerStatus.json()) as {
      saveRetryRequestedAtMs: number;
      latestBundleId: string;
    };
    expect(statusBody.saveRetryRequestedAtMs).toBeGreaterThan(0);
    expect(statusBody.latestBundleId).not.toBe("");

    // Failed -> saved ack is allowed after a retry upload completes.
    await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${login.sessionId}/state`, {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({ status: "failed", errorMessage: "upload failed" }),
      }),
    );
    await h.service.markSessionState(machine, login.sessionId, "bundle_retry", "saved", "");
    const saved = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: login.token }),
      }),
    );
    expect(((await saved.json()) as { stateStatus: string }).stateStatus).toBe("saved");

    // A late runner failure must never overwrite a durable save.
    await h.service.markSessionState(machine, login.sessionId, "", "failed", "late failure");
    const stillSaved = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${login.sessionId}/heartbeat`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: login.token }),
      }),
    );
    expect(((await stillSaved.json()) as { stateStatus: string }).stateStatus).toBe("saved");

    // A closed failed session past the retry grace cannot be re-armed.
    await h.service.closeRemoteLogin("acct_1", login.sessionId);
    const another = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "about:blank",
        }),
      }),
      { CLOUD_STREAM_TRANSPORT: "selkies" },
    );
    const second = (await another.json()) as { sessionId: string; token: string };
    await h.service.markSessionConnected(second.sessionId, second.token);
    await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${second.sessionId}/close`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({}),
      }),
    );
    await h.call(
      new Request(`https://backend/v1/cloud/runner/sessions/${second.sessionId}/state`, {
        method: "POST",
        headers: machineHeaders,
        body: JSON.stringify({ status: "failed", errorMessage: "gave up" }),
      }),
    );
    h.advance(200_000);
    const expiredRetry = await h.call(
      new Request(`https://backend/v1/cloud/remote-login/${second.sessionId}/retry-save`, {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({ token: second.token }),
      }),
    );
    expect(expiredRetry.status).toBe(409);
    expect(((await expiredRetry.json()) as { code: string }).code).toBe(
      "CLOUD_SESSION_SAVE_UNAVAILABLE",
    );
  });

  it("rejects opening a browser when no public HTTPS endpoint is registered", async () => {
    const h = harness();
    const { machine } = await setupByo(h, { publicBaseUrl: "" });
    const res = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "about:blank",
        }),
      }),
    );
    expect(res.status).toBe(409);
    expect(((await res.json()) as { code: string }).code).toBe(
      "CLOUD_BROWSER_ENDPOINT_REQUIRED",
    );
  });

  it("rejects a browser session while a cloud task is queued or running", async () => {
    const h = harness();
    const { machine } = await setupByo(h);
    await h.service.runNow("acct_1", "task_1", "profile_1", "Task", machine.workspaceId);
    const res = await h.call(
      new Request("https://backend/v1/cloud/remote-login", {
        method: "POST",
        headers: auth(),
        body: JSON.stringify({
          machineId: machine.machineId,
          profileId: "profile_1",
          loginUrl: "about:blank",
        }),
      }),
    );
    expect(res.status).toBe(409);
    expect(((await res.json()) as { code: string }).code).toBe("CLOUD_BUSY");
  });

  it("serves the BYO install script with public-url and stream port support", async () => {
    const h = harness();
    const res = await h.call(
      new Request("https://backend/v1/cloud/install"),
      { KERES_BYO_IMAGE: "ghcr.io/example/keres-runner@sha256:abc" },
    );
    expect(res.status).toBe(200);
    const script = await res.text();
    expect(script).toContain("ghcr.io/example/keres-runner@sha256:abc");
    expect(script).toContain("--public-url");
    expect(script).toContain("127.0.0.1:${STREAM_PORT}:6080");
    expect(script).toContain("KERES_PUBLIC_URL");
  });

  it("validates public runner URLs strictly", () => {
    expect(normalizePublicBaseUrl("https://browser.example.com/")).toBe(
      "https://browser.example.com",
    );
    expect(normalizePublicBaseUrl("https://browser.example.com:8443")).toBe(
      "https://browser.example.com:8443",
    );
    for (const bad of [
      "http://browser.example.com",
      "https://localhost",
      "https://127.0.0.1",
      "https://10.0.0.5",
      "https://169.254.169.254",
      "https://[::1]",
      "https://user:pass@browser.example.com",
      "https://browser.example.com/path",
      "https://browser.example.com/?x=1",
      "",
    ]) {
      expect(() => normalizePublicBaseUrl(bad)).toThrow();
    }
  });
});
