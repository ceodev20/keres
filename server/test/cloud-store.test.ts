import { afterEach, describe, expect, it } from "vitest";
import { CloudStoreError, SupabaseCloudStore } from "../src/cloud/store.js";

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe("SupabaseCloudStore strict writes", () => {
  function storeWithFailure(status = 503, body = "storage unavailable") {
    globalThis.fetch = (async () =>
      new Response(body, { status })) as typeof fetch;
    return new SupabaseCloudStore({
      SUPABASE_URL: "https://example.supabase.co",
      SUPABASE_SERVICE_ROLE_KEY: "service-role",
    });
  }

  it("propagates insert failures instead of creating orphan control-plane rows", async () => {
    const store = storeWithFailure();
    await expect(
      store.ensureMachine({
        machineId: "cm_1",
        accountId: "acct_1",
        orgId: "org_1",
        workspaceId: "ws_1",
        provider: "byo",
        providerMachineId: "byo_1",
        volumeId: "",
        profileGroupId: "profile_1",
        region: "self",
        size: "custom",
        volumeGb: 0,
        keyMode: "device",
        executionMode: "persistent",
        state: "running",
        imageVersion: "byo",
        runnerVersion: "0.1.3",
        taskSchemaVersion: 5,
        readyAtMs: 1,
        tokenHash: "hash",
        tokenExpiresAtMs: 2,
        lastWakeAtMs: 0,
        lastSleepAtMs: 0,
        createdAtMs: 1,
        updatedAtMs: 1,
      }),
    ).rejects.toBeInstanceOf(CloudStoreError);
  });

  it("propagates patch and delete failures", async () => {
    const store = storeWithFailure(500);
    await expect(
      store.updateSession({
        sessionId: "csn_1",
        accountId: "acct_1",
        orgId: "org_1",
        workspaceId: "ws_1",
        machineId: "cm_1",
        tokenHash: "hash",
        purpose: "remote_login",
        state: "pending",
        connectedAtMs: 0,
        lastSeenAtMs: 0,
        expiresAtMs: 2,
        createdAtMs: 1,
      }),
    ).rejects.toBeInstanceOf(CloudStoreError);
    await expect(store.deleteMachine("acct_1", "cm_1")).rejects.toBeInstanceOf(
      CloudStoreError,
    );
  });

  it("propagates read failures so missing machines are not confused with outages", async () => {
    const store = storeWithFailure(502);
    await expect(store.getMachine("acct_1", "cm_1")).rejects.toBeInstanceOf(
      CloudStoreError,
    );
  });
});
