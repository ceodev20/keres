import { describe, expect, it } from "vitest";

import type { CloudService } from "../src/cloud/service.js";
import { flattenPayload, randomToken, sha256Hex, type TaskTrigger } from "../src/triggers/model.js";
import { TriggerService } from "../src/triggers/service.js";
import { MemoryTriggerStore } from "../src/triggers/store.js";

const env = { PUBLIC_ORIGIN: "https://api.keresruntime.com" } as never;

function fakeCloud() {
  const calls: unknown[] = [];
  return {
    calls,
    cloud: {
      listJobs: async () => [],
      enqueueEventJob: async (input: unknown) => {
        calls.push(input);
        return {
          job: { jobId: "cj_event_1", state: "queued", triggerId: "trg_1" },
          skipped: "",
        };
      },
    } as unknown as CloudService,
  };
}

function customTrigger(overrides: Partial<TaskTrigger> = {}): TaskTrigger {
  return {
    triggerId: "trg_custom",
    accountId: "acct_1",
    orgId: "org_1",
    workspaceId: "ws_1",
    taskId: "task_1",
    taskName: "Inbox",
    profileGroupId: "profile_1",
    name: "Custom webhook",
    kind: "webhook",
    provider: "custom",
    enabled: false,
    state: "draft",
    providerTriggerId: "",
    providerSlug: "",
    providerEventName: "",
    connectedAccountId: "",
    config: {},
    publicId: "hk_test",
    publicTokenHash: "",
    signingSecretCipher: "",
    sampleFields: [],
    samplePayload: null,
    sampleAtMs: 0,
    overlapPolicy: "queue",
    cooldownSeconds: 0,
    maxPending: 10,
    lastEventAtMs: 0,
    lastError: "",
    createdAtMs: 1,
    updatedAtMs: 1,
    ...overrides,
  };
}

describe("trigger payload flattening", () => {
  it("creates deterministic trigger.* variables and bounded sample pills", () => {
    const result = flattenPayload({
      sender: { name: "Ada", email: "ada@example.com" },
      items: [{ id: "a1" }, { id: "a2" }],
    });
    expect(result.variables["trigger.sender.email"]).toBe("ada@example.com");
    expect(result.variables["trigger.items.0.id"]).toBe("a1");
    expect(result.fields.find((field) => field.path === "sender.email")?.token).toBe(
      "trigger.sender.email",
    );
    expect(result.fields.length).toBeLessThanOrEqual(120);
  });
});

describe("custom webhook trigger flow", () => {
  it("captures draft samples without running, then queues active events once", async () => {
    const store = new MemoryTriggerStore();
    const { cloud, calls } = fakeCloud();
    const token = randomToken(16);
    const trigger = customTrigger({ publicTokenHash: await sha256Hex(token) });
    await store.create(trigger);
    const service = new TriggerService(store, cloud, env, () => 1_800_000_000_000);

    const draft = await service.ingestCustom(
      token,
      JSON.stringify({ id: "evt-1", email: "a@b.c" }),
      new Headers(),
      "https://api.keresruntime.com",
    );
    expect(draft).toEqual({ ok: true, status: "sample" });
    expect(calls).toHaveLength(0);
    const saved = await store.getById(trigger.triggerId);
    expect(saved?.sampleFields.some((field) => field.token === "trigger.email")).toBe(true);

    await store.save({ ...saved!, enabled: true, state: "active" });
    const queued = await service.ingestCustom(
      token,
      JSON.stringify({ id: "evt-2", email: "x@y.z" }),
      new Headers(),
      "https://api.keresruntime.com",
    );
    expect(queued.status).toBe("queued");
    expect(calls).toHaveLength(1);
    const variables = (calls[0] as { variables: Record<string, string> }).variables;
    expect(variables["trigger.email"]).toBe("x@y.z");

    const duplicate = await service.ingestCustom(
      token,
      JSON.stringify({ id: "evt-2", email: "x@y.z" }),
      new Headers(),
      "https://api.keresruntime.com",
    );
    expect(duplicate.status).toBe("duplicate");
    expect(calls).toHaveLength(1);
  });

  it("captures draft samples even when Cloud is not configured", async () => {
    const store = new MemoryTriggerStore();
    const token = randomToken(16);
    await store.create(customTrigger({ publicTokenHash: await sha256Hex(token) }));
    const service = new TriggerService(store, null, env, () => 1_800_000_000_000);
    const result = await service.ingestCustom(
      token,
      JSON.stringify({ id: "evt-no-cloud", sender: { email: "ada@example.com" } }),
      new Headers(),
      "https://api.keresruntime.com",
    );
    expect(result).toEqual({ ok: true, status: "sample" });
    const sample = await service.sample("acct_1", "trg_custom");
    expect(sample.state).toBe("ready");
    expect(sample.fields.some((field) => field.token === "trigger.sender.email")).toBe(true);
    const saved = await store.getById("trg_custom");
    expect(saved?.lastEventAtMs).toBe(1_800_000_000_000);
    expect(saved?.samplePayload).toMatchObject({ sender: { email: "ada@example.com" } });
  });

  it("ignores paused webhooks", async () => {
    const store = new MemoryTriggerStore();
    const { cloud, calls } = fakeCloud();
    const token = randomToken(16);
    await store.create(
      customTrigger({
        publicTokenHash: await sha256Hex(token),
        enabled: false,
        state: "paused",
      }),
    );
    const service = new TriggerService(store, cloud, env, () => 1_800_000_000_000);
    const result = await service.ingestCustom(
      token,
      JSON.stringify({ id: "evt-3" }),
      new Headers(),
      "https://api.keresruntime.com",
    );
    expect(result.status).toBe("ignored");
    expect(calls).toHaveLength(0);
  });

  it("creates custom-only webhooks with a copyable hook URL", async () => {
    const store = new MemoryTriggerStore();
    const { cloud } = fakeCloud();
    const service = new TriggerService(store, cloud, env, () => 1_800_000_000_000);
    const created = await service.create(
      "acct_1",
      "org_1",
      "ws_1",
      { workspaceId: "ws_1", taskId: "task_1", taskName: "Inbox", name: "Stripe events" },
      "https://api.keresruntime.com",
    );
    expect(created.kind).toBe("webhook");
    expect(created.hookUrl).toMatch(/^https:\/\/api\.keresruntime\.com\/v1\/hooks\//);
  });
});
