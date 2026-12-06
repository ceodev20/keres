// Platform announcement contract tests (Stage 32I). Hermetic memory stores.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { MemoryTenancyStore } from "../src/tenancy/store.js";
import { MemoryClientAccessStore } from "../src/client/store.js";
import { MemoryAnnouncementStore } from "../src/announcements.js";

const ADMIN_ENV = { ADMIN_API_KEY: "admin-secret" };

function harness(start = 8_000_000) {
  let now = start;
  const app = createApp({
    tenancy: new MemoryTenancyStore(),
    clientAccess: new MemoryClientAccessStore(),
    announcements: new MemoryAnnouncementStore(),
    tenancySession: async (req) => req.headers.get("x-account"),
    cloudSession: async (req) => req.headers.get("x-account"),
    now: () => now,
  });
  const call = (req: Request, env: Record<string, string> = ADMIN_ENV) => app(req, env);
  const as = (accountId: string) => ({
    "x-account": accountId,
    "content-type": "application/json",
  });
  return { call, as, advance: (ms: number) => (now += ms) };
}

async function body<T>(res: Response): Promise<T> {
  return (await res.json()) as T;
}

async function adminPost(
  h: ReturnType<typeof harness>,
  payload: Record<string, unknown>,
  operator = "op_1",
) {
  return h.call(
    new Request("https://backend/v1/admin/announcements", {
      method: "POST",
      headers: {
        "x-admin-key": "admin-secret",
        "x-operator-id": operator,
        "content-type": "application/json",
      },
      body: JSON.stringify(payload),
    }),
  );
}

async function seed(h: ReturnType<typeof harness>, account = "owner_1") {
  const created = await h.call(
    new Request("https://backend/v1/orgs", {
      method: "POST",
      headers: h.as(account),
      body: JSON.stringify({ name: "Agency" }),
    }),
  );
  const org = await body<{ org: { orgId: string }; workspaces: Array<{ workspaceId: string }> }>(
    created,
  );
  const second = await h.call(
    new Request(`https://backend/v1/orgs/${org.org.orgId}/workspaces`, {
      method: "POST",
      headers: h.as(account),
      body: JSON.stringify({ name: "Client B" }),
    }),
  );
  return {
    orgId: org.org.orgId,
    a: org.workspaces[0].workspaceId,
    b: (await body<{ workspaceId: string }>(second)).workspaceId,
  };
}

describe("platform announcements", () => {
  it("requires operator authorization and broad-audience confirmation", async () => {
    const h = harness();
    const unauthorized = await h.call(
      new Request("https://backend/v1/admin/announcements", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ title: "x", body: "y", confirmBroadAudience: true }),
      }),
    );
    expect(unauthorized.status).toBe(401);

    const unconfirmed = await adminPost(h, {
      title: "Maintenance",
      body: "Tonight",
      audienceKind: "all",
    });
    expect(unconfirmed.status).toBe(400);
    const parsed = await body<{ code: string }>(unconfirmed);
    expect(parsed.code).toBe("ANNOUNCEMENT_CONFIRMATION_REQUIRED");

    const created = await adminPost(h, {
      title: "Maintenance",
      body: "Tonight at 22:00 UTC.",
      audienceKind: "all",
      confirmBroadAudience: true,
    });
    expect(created.status).toBe(201);
    const item = await body<{ announcement: { createdBy: string } }>(created);
    expect(item.announcement.createdBy).toBe("op_1");
  });

  it("targets one organization without leaking to another", async () => {
    const h = harness();
    const acme = await seed(h, "owner_a");
    await seed(h, "owner_b");
    const created = await adminPost(h, {
      title: "Acme migration",
      body: "Your workspace moved.",
      audienceKind: "orgs",
      audienceIds: [acme.orgId],
    });
    expect(created.status).toBe(201);

    const a = await h.call(
      new Request("https://backend/v1/announcements", { headers: h.as("owner_a") }),
    );
    const aBody = await body<{ announcements: Array<{ title: string; read: boolean }> }>(a);
    expect(aBody.announcements.map((entry) => entry.title)).toContain("Acme migration");
    expect(aBody.announcements[0].read).toBe(false);

    const b = await h.call(
      new Request("https://backend/v1/announcements", { headers: h.as("owner_b") }),
    );
    const bBody = await body<{ announcements: Array<{ title: string }> }>(b);
    expect(bBody.announcements.map((entry) => entry.title)).not.toContain("Acme migration");
  });

  it("respects workspace membership and marks reads", async () => {
    const h = harness();
    const ids = await seed(h);
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/members/viewer_1`, {
        method: "PUT",
        headers: h.as("owner_1"),
        body: JSON.stringify({ role: "viewer" }),
      }),
    );
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.b}/members/viewer_1`, {
        method: "PUT",
        headers: h.as("owner_1"),
        body: JSON.stringify({ role: "viewer" }),
      }),
    );
    const created = await adminPost(h, {
      title: "Client A only",
      body: "For workspace A.",
      audienceKind: "workspaces",
      audienceIds: [ids.a],
    });
    expect(created.status).toBe(201);

    const viewer = await h.call(
      new Request("https://backend/v1/announcements", { headers: h.as("viewer_1") }),
    );
    const viewerBody = await body<{ announcements: Array<{ title: string }> }>(viewer);
    expect(viewerBody.announcements.map((entry) => entry.title)).not.toContain("Client A only");

    const owner = await h.call(
      new Request("https://backend/v1/announcements", { headers: h.as("owner_1") }),
    );
    const ownerBody = await body<{
      announcements: Array<{ announcementId: string; title: string }>;
    }>(owner);
    const target = ownerBody.announcements.find((entry) => entry.title === "Client A only")!;
    const read = await h.call(
      new Request(`https://backend/v1/announcements/${target.announcementId}/read`, {
        method: "POST",
        headers: h.as("owner_1"),
      }),
    );
    expect(read.status).toBe(200);
    const after = await body<{ announcements: Array<{ announcementId: string; read: boolean }> }>(
      await h.call(
        new Request("https://backend/v1/announcements", { headers: h.as("owner_1") }),
      ),
    );
    expect(after.announcements.find((entry) => entry.announcementId === target.announcementId)?.read).toBe(
      true,
    );
  });

  it("delivers client-seat and workspace announcements to a seat", async () => {
    const h = harness();
    const ids = await seed(h);
    const key = await body<{ code: string }>(
      await h.call(
        new Request(
          `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.a}/access-keys`,
          {
            method: "POST",
            headers: h.as("owner_1"),
            body: JSON.stringify({ role: "viewer" }),
          },
        ),
      ),
    );
    const exchanged = await body<{ seatId: string; setupToken: string }>(
      await h.call(
        new Request("https://backend/v1/client/auth/key", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ key: key.code, deviceId: "device_1" }),
        }),
      ),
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
    const cookie = /keres_client=([^;]+)/.exec(activated.headers.get("set-cookie") ?? "");
    const clientHeader = { cookie: `keres_client=${cookie?.[1] ?? ""}` };

    await adminPost(h, {
      title: "For all clients",
      body: "Platform notice",
      audienceKind: "client_seats",
      confirmBroadAudience: true,
    });
    await adminPost(h, {
      title: "For seat",
      body: "Only this seat",
      audienceKind: "seats",
      audienceIds: [exchanged.seatId],
    });
    await adminPost(h, {
      title: "Agency only",
      body: "Not for clients",
      audienceKind: "agencies",
      confirmBroadAudience: true,
    });

    const feed = await h.call(
      new Request("https://backend/v1/client/announcements", { headers: clientHeader }),
    );
    const list = await body<{ announcements: Array<{ title: string }> }>(feed);
    const titles = list.announcements.map((entry) => entry.title);
    expect(titles).toContain("For all clients");
    expect(titles).toContain("For seat");
    expect(titles).not.toContain("Agency only");
  });
});

describe("announcement push recipients", () => {
  it("resolves org and workspace members without scanning unrelated tenants", async () => {
    const { resolveAnnouncementAccountIds } = await import("../src/announcements-handlers.js");
    const store = new MemoryTenancyStore();
    await store.createOrg(
      {
        orgId: "org_a",
        ownerAccountId: "owner",
        name: "A",
        plan: "free",
        createdAtMs: 0,
        updatedAtMs: 0,
      },
      {
        orgId: "org_a",
        accountId: "owner",
        role: "owner",
        status: "active",
        createdAtMs: 0,
        updatedAtMs: 0,
      },
    );
    await store.createWorkspace(
      {
        workspaceId: "ws_a",
        orgId: "org_a",
        name: "Client A",
        createdBy: "owner",
        status: "active",
        settings: {},
        createdAtMs: 0,
        updatedAtMs: 0,
      },
      {
        workspaceId: "ws_a",
        accountId: "operator",
        role: "operator",
        createdAtMs: 0,
        updatedAtMs: 0,
      },
    );
    await store.upsertMembership({
      orgId: "org_a",
      accountId: "operator",
      role: "operator",
      status: "active",
      createdAtMs: 0,
      updatedAtMs: 0,
    });

    const base = {
      announcementId: "ann_1",
      title: "t",
      body: "b",
      priority: "normal" as const,
      link: null,
      createdBy: "op",
      createdAtMs: 0,
      expiresAtMs: 1,
      archivedAtMs: 0,
    };
    const orgIds = await resolveAnnouncementAccountIds(store, {
      ...base,
      audienceKind: "orgs",
      audienceIds: ["org_a"],
    });
    expect(new Set(orgIds)).toEqual(new Set(["owner", "operator"]));
    const workspaceIds = await resolveAnnouncementAccountIds(store, {
      ...base,
      audienceKind: "workspaces",
      audienceIds: ["ws_a"],
    });
    expect(workspaceIds).toEqual(["operator"]);
    expect(
      await resolveAnnouncementAccountIds(store, {
        ...base,
        audienceKind: "all",
        audienceIds: [],
      }),
    ).toEqual([]);
  });
});
