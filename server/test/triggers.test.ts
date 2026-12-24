import { describe, expect, it } from "vitest";

import type { CloudService } from "../src/cloud/service.js";
import {
  flattenPayload,
  randomToken,
  sha256Hex,
  verifyComposioWebhook,
  type TaskTrigger,
} from "../src/triggers/model.js";
import { TriggerService } from "../src/triggers/service.js";
import { MemoryTriggerStore } from "../src/triggers/store.js";

const env = {
  COMPOSIO_WEBHOOK_SECRET: "composio-secret",
  COMPOSIO_API_KEY: "test-key",
  PUBLIC_ORIGIN: "https://api.keresruntime.com",
} as never;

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

describe("Composio webhook verification", () => {
  it("accepts the documented V3 HMAC and rejects tampering", async () => {
    const body = JSON.stringify({ id: "msg_1" });
    const id = "msg_1";
    const timestamp = "1800000000";
    const key = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode("composio-secret"),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const mac = await crypto.subtle.sign(
      "HMAC",
      key,
      new TextEncoder().encode(`${id}.${timestamp}.${body}`),
    );
    const signature = `v1,${Buffer.from(new Uint8Array(mac)).toString("base64")}`;
    const headers = new Headers({
      "webhook-id": id,
      "webhook-timestamp": timestamp,
      "webhook-signature": signature,
    });
    expect(
      await verifyComposioWebhook(body, headers, "composio-secret", 1_800_000_000_000),
    ).toBe(true);
    expect(
      await verifyComposioWebhook(`${body} `, headers, "composio-secret", 1_800_000_000_000),
    ).toBe(false);
    expect(
      await verifyComposioWebhook(body, headers, "composio-secret", 1_800_001_000_000),
    ).toBe(false);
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

    const draft = await service.ingestCustom(token, JSON.stringify({ id: "evt-1", email: "a@b.c" }), new Headers(), "https://api.keresruntime.com");
    expect(draft).toEqual({ ok: true, status: "sample" });
    expect(calls).toHaveLength(0);
    const saved = await store.getById(trigger.triggerId);
    expect(saved?.sampleFields.some((field) => field.token === "trigger.email")).toBe(true);

    await store.save({ ...saved!, enabled: true, state: "active" });
    const queued = await service.ingestCustom(token, JSON.stringify({ id: "evt-2", email: "x@y.z" }), new Headers(), "https://api.keresruntime.com");
    expect(queued.status).toBe("queued");
    expect(calls).toHaveLength(1);
    const variables = (calls[0] as { variables: Record<string, string> }).variables;
    expect(variables["trigger.email"]).toBe("x@y.z");

    const duplicate = await service.ingestCustom(token, JSON.stringify({ id: "evt-2", email: "x@y.z" }), new Headers(), "https://api.keresruntime.com");
    expect(duplicate.status).toBe("duplicate");
    expect(calls).toHaveLength(1);
  });

  it("ignores paused triggers", async () => {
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
    const result = await service.ingestCustom(token, JSON.stringify({ id: "evt-3" }), new Headers(), "https://api.keresruntime.com");
    expect(result.status).toBe("ignored");
    expect(calls).toHaveLength(0);
  });

  it("routes verified Composio events to the matching namespaced trigger", async () => {
    const store = new MemoryTriggerStore();
    const { cloud, calls } = fakeCloud();
    await store.create(
      customTrigger({
        triggerId: "trg_app",
        kind: "app_event",
        provider: "composio",
        providerSlug: "GMAIL_NEW_GMAIL_MESSAGE",
        providerEventName: "New Email Received",
        connectedAccountId: "ca_1",
        providerTriggerId: "ti_1",
        enabled: true,
        state: "active",
      }),
    );
    const service = new TriggerService(store, cloud, env, () => 1_800_000_000_000);
    const payload = JSON.stringify({
      id: "msg_1",
      type: "composio.trigger.message",
      metadata: {
        trigger_id: "ti_1",
        user_id: "keres-acct_1",
        connected_account_id: "ca_1",
        trigger_slug: "GMAIL_NEW_GMAIL_MESSAGE",
      },
      data: { sender: { email: "ada@example.com" }, subject: "Invoice 42" },
    });
    const key = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode("composio-secret"),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const timestamp = "1800000000";
    const mac = await crypto.subtle.sign(
      "HMAC",
      key,
      new TextEncoder().encode(`msg_1.${timestamp}.${payload}`),
    );
    const headers = new Headers({
      "webhook-id": "msg_1",
      "webhook-timestamp": timestamp,
      "webhook-signature": `v1,${Buffer.from(new Uint8Array(mac)).toString("base64")}`,
    });
    const result = await service.ingestComposio(payload, headers, "https://api.keresruntime.com");
    expect(result.status).toBe("queued");
    expect(calls).toHaveLength(1);
    const variables = (calls[0] as { variables: Record<string, string> }).variables;
    expect(variables["trigger.sender.email"]).toBe("ada@example.com");
    expect(variables["trigger.subject"]).toBe("Invoice 42");
  });
});
