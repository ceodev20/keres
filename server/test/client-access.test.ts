// Client access contract tests (Stage 32G). Hermetic: memory stores,
// injected clock, no network. Proves one-time invites, mandatory passkey
// setup, device binding, scoped sessions, revoke, pause, and messages.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { MemoryTenancyStore } from "../src/tenancy/store.js";
import { MemoryClientAccessStore } from "../src/client/store.js";

function harness(start = 5_000_000) {
  let now = start;
  const tenancy = new MemoryTenancyStore();
  const clientAccess = new MemoryClientAccessStore();
  const app = createApp({
    tenancy,
    clientAccess,
    tenancySession: async (req) => req.headers.get("x-account"),
    cloudSession: async (req) => req.headers.get("x-account"),
    now: () => now,
  });
  const call = (req: Request, env: Record<string, string> = {}) => app(req, env);
  const as = (accountId: string) => ({
    "x-account": accountId,
    "content-type": "application/json",
  });
  return {
    tenancy,
    clientAccess,
    call,
    as,
    advance: (ms: number) => {
      now += ms;
    },
    now: () => now,
  };
}

async function body<T>(res: Response): Promise<T> {
  return (await res.json()) as T;
}

function cookieOf(res: Response): string {
  const raw = res.headers.get("set-cookie") ?? "";
  const match = /keres_client=([^;]+)/.exec(raw);
  return match ? `keres_client=${match[1]}` : "";
}

async function seed(h: ReturnType<typeof harness>, account = "owner_1") {
  const created = await h.call(
    new Request("https://backend/v1/orgs", {
      method: "POST",
      headers: h.as(account),
      body: JSON.stringify({ name: "Acme Agency" }),
    }),
  );
  const org = await body<{ org: { orgId: string }; workspaces: Array<{ workspaceId: string }> }>(
    created,
  );
  const workspace = await h.call(
    new Request(`https://backend/v1/orgs/${org.org.orgId}/workspaces`, {
      method: "POST",
      headers: h.as(account),
      body: JSON.stringify({ name: "Client A" }),
    }),
  );
  const ws = await body<{ workspaceId: string }>(workspace);
  return { orgId: org.org.orgId, workspaceId: ws.workspaceId };
}

async function createKey(
  h: ReturnType<typeof harness>,
  ids: { orgId: string; workspaceId: string },
  role: "viewer" | "operator" = "viewer",
  account = "owner_1",
) {
  const res = await h.call(
    new Request(
      `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/access-keys`,
      {
        method: "POST",
        headers: h.as(account),
        body: JSON.stringify({ label: "Client A ops", role }),
      },
    ),
  );
  expect(res.status).toBe(201);
  return body<{ keyId: string; code: string }>(res);
}

async function exchange(
  h: ReturnType<typeof harness>,
  code: string,
  deviceId = "device_1",
) {
  return h.call(
    new Request("https://backend/v1/client/auth/key", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ key: code, deviceId, deviceName: "Client phone" }),
    }),
  );
}

async function sendMessage(
  h: ReturnType<typeof harness>,
  ids: { orgId: string; workspaceId: string },
  title = "Welcome",
) {
  return h.call(
    new Request(
      `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/messages`,
      {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ title, body: "Your workspace is ready." }),
      },
    ),
  );
}

describe("client access keys", () => {
  it("creates a one-time key and never returns the secret again", async () => {
    const h = harness();
    const ids = await seed(h);
    const created = await createKey(h, ids);
    expect(created.code.startsWith(`ck_${created.keyId}.`)).toBe(true);

    const list = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/access-keys`,
        { headers: h.as("owner_1") },
      ),
    );
    const listed = await body<{ keys: Array<Record<string, unknown>> }>(list);
    expect(listed.keys).toHaveLength(1);
    expect(JSON.stringify(listed.keys)).not.toContain(created.code.split(".")[1]);
    expect(listed.keys[0].status).toBe("active");
  });

  it("denies key management to a member without the permission", async () => {
    const h = harness();
    const ids = await seed(h);
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/members/helper`, {
        method: "PUT",
        headers: h.as("owner_1"),
        body: JSON.stringify({ role: "viewer" }),
      }),
    );
    await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/members/helper`,
        {
          method: "PUT",
          headers: h.as("owner_1"),
          body: JSON.stringify({ role: "viewer" }),
        },
      ),
    );
    const res = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/access-keys`,
        {
          method: "POST",
          headers: h.as("helper"),
          body: JSON.stringify({ role: "viewer" }),
        },
      ),
    );
    expect(res.status).toBe(403);
  });

  it("expires unused invites", async () => {
    const h = harness();
    const ids = await seed(h);
    const created = await createKey(h, ids);
    h.advance(15 * 86_400_000);
    const res = await exchange(h, created.code);
    expect(res.status).toBe(403);
  });
});

describe("client seat setup and sessions", () => {
  async function setup(h: ReturnType<typeof harness>, ids: { orgId: string; workspaceId: string }) {
    const key = await createKey(h, ids);
    const exchanged = await exchange(h, key.code);
    expect(exchanged.status).toBe(201);
    const data = await body<{ seatId: string; setupToken: string; role: string }>(exchanged);
    const activated = await h.call(
      new Request("https://backend/v1/client/seat/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: data.seatId,
          setupToken: data.setupToken,
          passkey: "long-enough-passkey",
        }),
      }),
    );
    expect(activated.status).toBe(200);
    return { ...data, cookie: cookieOf(activated) };
  }

  it("requires the client passkey before any workspace data", async () => {
    const h = harness();
    const ids = await seed(h);
    const key = await createKey(h, ids);
    const exchanged = await exchange(h, key.code);
    const data = await body<{ seatId: string; setupToken: string }>(exchanged);

    const beforeSetup = await h.call(
      new Request("https://backend/v1/client/messages", {
        headers: { cookie: "" },
      }),
    );
    expect(beforeSetup.status).toBe(401);

    const wrong = await h.call(
      new Request("https://backend/v1/client/seat/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ seatId: data.seatId, setupToken: "nope", passkey: "long-enough-passkey" }),
      }),
    );
    expect(wrong.status).toBe(403);

    const ok = await h.call(
      new Request("https://backend/v1/client/seat/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: data.seatId,
          setupToken: data.setupToken,
          passkey: "long-enough-passkey",
        }),
      }),
    );
    expect(ok.status).toBe(200);
    const cookie = cookieOf(ok);
    expect(cookie).toContain("keres_client=");
  });

  it("consumes the invite exactly once", async () => {
    const h = harness();
    const ids = await seed(h);
    const key = await createKey(h, ids);
    expect((await exchange(h, key.code, "device_1")).status).toBe(201);
    expect((await exchange(h, key.code, "device_2")).status).toBe(403);
  });

  it("binds sign-in to the original device and exposes a scoped console", async () => {
    const h = harness();
    const ids = await seed(h);
    const seat = await setup(h, ids);

    const me = await h.call(
      new Request("https://backend/v1/client/me", { headers: { cookie: seat.cookie } }),
    );
    expect(me.status).toBe(200);
    const meBody = await body<{
      workspaceId: string;
      role: string;
      capabilities: string[];
    }>(me);
    expect(meBody.workspaceId).toBe(ids.workspaceId);
    expect(meBody.role).toBe("viewer");
    expect(meBody.capabilities).toContain("browser.view");

    const otherDevice = await h.call(
      new Request("https://backend/v1/client/auth/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: seat.seatId,
          passkey: "long-enough-passkey",
          deviceId: "device_2",
        }),
      }),
    );
    expect(otherDevice.status).toBe(403);

    const sameDevice = await h.call(
      new Request("https://backend/v1/client/auth/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: seat.seatId,
          passkey: "long-enough-passkey",
          deviceId: "device_1",
        }),
      }),
    );
    expect(sameDevice.status).toBe(200);
  });

  it("locks after repeated wrong passkeys", async () => {
    const h = harness();
    const ids = await seed(h);
    const seat = await setup(h, ids);
    for (let attempt = 0; attempt < 5; attempt += 1) {
      await h.call(
        new Request("https://backend/v1/client/auth/passkey", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            seatId: seat.seatId,
            passkey: "wrong-but-long",
            deviceId: "device_1",
          }),
        }),
      );
    }
    const locked = await h.call(
      new Request("https://backend/v1/client/auth/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: seat.seatId,
          passkey: "long-enough-passkey",
          deviceId: "device_1",
        }),
      }),
    );
    expect(locked.status).toBe(429);
  });

  it("revoking a seat kills its sessions", async () => {
    const h = harness();
    const ids = await seed(h);
    const seat = await setup(h, ids);
    const revoked = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/seats/${seat.seatId}`,
        { method: "DELETE", headers: h.as("owner_1") },
      ),
    );
    expect(revoked.status).toBe(200);
    const me = await h.call(
      new Request("https://backend/v1/client/me", { headers: { cookie: seat.cookie } }),
    );
    expect(me.status).toBe(401);
  });
});

describe("agency messages and workspace pause", () => {
  async function activeSeat(h: ReturnType<typeof harness>, ids: { orgId: string; workspaceId: string }) {
    const key = await createKey(h, ids);
    const exchanged = await exchange(h, key.code);
    const data = await body<{ seatId: string; setupToken: string }>(exchanged);
    const activated = await h.call(
      new Request("https://backend/v1/client/seat/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: data.seatId,
          setupToken: data.setupToken,
          passkey: "long-enough-passkey",
        }),
      }),
    );
    return { seatId: data.seatId, cookie: cookieOf(activated) };
  }

  it("delivers agency messages with read receipts", async () => {
    const h = harness();
    const ids = await seed(h);
    const seat = await activeSeat(h, ids);
    expect((await sendMessage(h, ids, "Welcome")).status).toBe(201);

    const inbox = await h.call(
      new Request("https://backend/v1/client/messages", { headers: { cookie: seat.cookie } }),
    );
    const inboxBody = await body<{
      messages: Array<{ messageId: string; title: string; read: boolean }>;
    }>(inbox);
    expect(inboxBody.messages).toHaveLength(1);
    expect(inboxBody.messages[0].title).toBe("Welcome");
    expect(inboxBody.messages[0].read).toBe(false);

    const read = await h.call(
      new Request(
        `https://backend/v1/client/messages/${inboxBody.messages[0].messageId}/read`,
        { method: "POST", headers: { cookie: seat.cookie } },
      ),
    );
    expect(read.status).toBe(200);

    const ownerView = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/messages`,
        { headers: h.as("owner_1") },
      ),
    );
    const ownerBody = await body<{ messages: Array<{ read: number; delivered: number }> }>(
      ownerView,
    );
    expect(ownerBody.messages[0].delivered).toBe(1);
    expect(ownerBody.messages[0].read).toBe(1);
  });

  it("blocks client data routes while the workspace is paused but still reports status", async () => {
    const h = harness();
    const ids = await seed(h);
    const seat = await activeSeat(h, ids);
    const pause = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/availability`,
        {
          method: "PUT",
          headers: h.as("owner_1"),
          body: JSON.stringify({
            mode: "paused",
            pauseClientAccess: true,
            pauseExecution: true,
            reason: "billing",
          }),
        },
      ),
    );
    expect(pause.status).toBe(200);

    const messages = await h.call(
      new Request("https://backend/v1/client/messages", { headers: { cookie: seat.cookie } }),
    );
    expect(messages.status).toBe(423);

    const me = await h.call(
      new Request("https://backend/v1/client/me", { headers: { cookie: seat.cookie } }),
    );
    expect(me.status).toBe(200);
    const meBody = await body<{ workspaceId: string }>(me);
    expect(meBody.workspaceId).toBe(ids.workspaceId);
  });

  it("does not expose one workspace's messages to another workspace's seat", async () => {
    const h = harness();
    const ids = await seed(h);
    const seatA = await activeSeat(h, ids);
    const workspaceB = await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/workspaces`, {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Client B" }),
      }),
    );
    const wsB = await body<{ workspaceId: string }>(workspaceB);
    await sendMessage(h, { orgId: ids.orgId, workspaceId: wsB.workspaceId }, "For B only");

    const inbox = await h.call(
      new Request("https://backend/v1/client/messages", { headers: { cookie: seatA.cookie } }),
    );
    const bodyA = await body<{ messages: Array<{ title: string }> }>(inbox);
    expect(bodyA.messages.map((message) => message.title)).not.toContain("For B only");
  });
});

describe("client-seat push subscriptions", () => {
  async function seat(h: ReturnType<typeof harness>, ids: { orgId: string; workspaceId: string }) {
    const key = await createKey(h, ids);
    const exchanged = await body<{ seatId: string; setupToken: string }>(
      await exchange(h, key.code),
    );
    const activated = await h.call(
      new Request("https://backend/v1/client/seat/passkey", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          seatId: exchanged.seatId,
          setupToken: exchanged.setupToken,
          passkey: "long-enough-passkey",
        }),
      }),
    );
    return { seatId: exchanged.seatId, cookie: cookieOf(activated) };
  }

  it("stores and revokes a seat-scoped subscription", async () => {
    const h = harness();
    const ids = await seed(h);
    const seatInfo = await seat(h, ids);
    const subscribed = await h.call(
      new Request("https://backend/v1/client/push/subscribe", {
        method: "POST",
        headers: { cookie: seatInfo.cookie, "content-type": "application/json" },
        body: JSON.stringify({
          endpoint: "https://fcm.googleapis.com/send/client-a",
          keys: { p256dh: "p256dh-key", auth: "auth-key" },
        }),
      }),
    );
    expect(subscribed.status).toBe(201);
    expect(await h.clientAccess.listClientPushForSeat(seatInfo.seatId)).toHaveLength(1);

    const removed = await h.call(
      new Request("https://backend/v1/client/push/subscribe", {
        method: "DELETE",
        headers: { cookie: seatInfo.cookie, "content-type": "application/json" },
        body: JSON.stringify({ endpoint: "https://fcm.googleapis.com/send/client-a" }),
      }),
    );
    expect(removed.status).toBe(200);
    expect(await h.clientAccess.listClientPushForSeat(seatInfo.seatId)).toHaveLength(0);
  });

  it("revokes push when the seat is revoked", async () => {
    const h = harness();
    const ids = await seed(h);
    const seatInfo = await seat(h, ids);
    await h.call(
      new Request("https://backend/v1/client/push/subscribe", {
        method: "POST",
        headers: { cookie: seatInfo.cookie, "content-type": "application/json" },
        body: JSON.stringify({
          endpoint: "https://fcm.googleapis.com/send/client-b",
          keys: { p256dh: "p256dh-key", auth: "auth-key" },
        }),
      }),
    );
    await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}/seats/${seatInfo.seatId}`,
        { method: "DELETE", headers: h.as("owner_1") },
      ),
    );
    expect(await h.clientAccess.listClientPushForSeat(seatInfo.seatId)).toHaveLength(0);
  });
});
