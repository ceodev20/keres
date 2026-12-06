// Operator power tools (Stage 31): anomalies, timed Pro, deletes,
// account-targeted broadcasts. Supabase REST is stubbed with mutable fake
// tables; the clock is injected. No network, no secrets.

import { describe, expect, it, vi, afterEach } from "vitest";
import { accountAnomalies, isRoutineAuditEvent } from "../src/admin.js";
import { MemoryCreditStore } from "../src/billing/credits.js";
import { createApp } from "../src/index.js";
import { createMemoryBroadcastStore } from "../src/notifications.js";
import { createMemoryLinkStore } from "../src/store.js";
import { fetchEntitlement } from "../src/supabase.js";

const NOW = 1_700_000_000_000;
const ADMIN_KEY = "adm_test_key_0123456789abcdef";
const ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_ANON_KEY: "anon",
  SUPABASE_SERVICE_ROLE_KEY: "svc",
  ADMIN_API_KEY: ADMIN_KEY,
};
const DAY = 86_400_000;

type Row = Record<string, unknown>;

function device(overrides: Partial<Row> = {}): Row {
  return {
    device_id: "dev_1",
    account_id: "user_1",
    status: "active",
    revoked: false,
    registered_at_ms: NOW - 10 * DAY,
    last_seen_ms: NOW - 3_600_000,
    last_country: "US",
    ...overrides,
  };
}

describe("accountAnomalies", () => {
  const asAnomalyDevices = (rows: Row[]) =>
    rows.map((d) => ({
      status: String(d.status),
      revoked: d.revoked === true,
      registeredAtMs: Number(d.registered_at_ms) || 0,
      lastSeenMs: Number(d.last_seen_ms) || 0,
      lastCountry: String(d.last_country ?? ""),
    }));

  it("is quiet for an ordinary single-device account", () => {
    expect(accountAnomalies(asAnomalyDevices([device()]), "free", NOW)).toEqual([]);
  });

  it("flags a five-device fleet and a free-plan overage", () => {
    const rows = [1, 2, 3, 4, 5].map((n) => device({ device_id: `dev_${n}` }));
    const keys = accountAnomalies(asAnomalyDevices(rows), "free", NOW).map((a) => a.key);
    expect(keys).toContain("fleet-five");
    expect(keys).toContain("over-free-cap");
    // Pro still hears about the fleet, without the cap complaint.
    const proKeys = accountAnomalies(asAnomalyDevices(rows), "pro", NOW).map((a) => a.key);
    expect(proKeys).toContain("fleet-five");
    expect(proKeys).not.toContain("over-free-cap");
  });

  it("flags geo spread, bursts, and churn", () => {
    const spread = [
      device({ device_id: "a", last_country: "US" }),
      device({ device_id: "b", last_country: "NG" }),
    ];
    expect(accountAnomalies(asAnomalyDevices(spread), "pro", NOW).map((a) => a.key)).toContain(
      "geo-spread",
    );
    const burst = [1, 2, 3].map((n) =>
      device({ device_id: `n_${n}`, registered_at_ms: NOW - 3_600_000 }),
    );
    expect(accountAnomalies(asAnomalyDevices(burst), "pro", NOW).map((a) => a.key)).toContain(
      "device-burst",
    );
    const churn = [
      device({ device_id: "a" }),
      device({ device_id: "b", status: "revoked", revoked: true }),
      device({ device_id: "c", status: "revoked", revoked: true }),
    ];
    expect(accountAnomalies(asAnomalyDevices(churn), "pro", NOW).map((a) => a.key)).toContain(
      "revoke-churn",
    );
  });

  it("knows routine auto-approval is not an anomaly signal", () => {
    expect(isRoutineAuditEvent("device.auto_approved")).toBe(true);
    expect(isRoutineAuditEvent("device.auto_approved_purchase")).toBe(true);
    expect(isRoutineAuditEvent("device.revoked")).toBe(false);
    expect(isRoutineAuditEvent("admin.plan_grant")).toBe(false);
  });
});

function stubSupabase(world: {
  accounts: Row[];
  entitlements: Row[];
  devices: Row[];
  installs: Row[];
  audit: Row[];
}) {
  const original = globalThis.fetch;
  globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    const method = (init?.method ?? "GET").toUpperCase();
    const path = new URL(url).pathname;
    if (url.includes("/auth/v1/user")) return Response.json({ id: "user_1" });
    const table = (rows: Row[]) => {
      const params = new URL(url).searchParams;
      // Exact-match filters look like `col=eq.VALUE`; anything else (select,
      // order, limit) is not a filter. No filter params = whole table.
      const filters: Array<[string, string]> = [];
      params.forEach((value, key) => {
        if (value.startsWith("eq.")) filters.push([key, decodeURIComponent(value.slice(3))]);
      });
      const selected =
        filters.length === 0
          ? rows
          : rows.filter((r) => filters.every(([key, value]) => String(r[key]) === value));
      if (method === "GET") return Response.json(selected);
      if (method === "POST" && url.includes("on_conflict=account_id")) {
        const body = JSON.parse(String(init?.body ?? "{}")) as Row;
        const existing = rows.findIndex((r) => String(r.account_id) === String(body.account_id));
        if (existing >= 0) rows[existing] = { ...rows[existing], ...body };
        else rows.push({ ...body });
        return Response.json([body], { status: 201 });
      }
      if (method === "POST") {
        const body = JSON.parse(String(init?.body ?? "{}")) as Row;
        rows.push(body);
        return Response.json([body], { status: 201 });
      }
      if (method === "PATCH" || method === "DELETE") {
        const before = rows.length;
        const remaining =
          filters.length === 0
            ? rows
            : rows.filter((r) => !filters.every(([key, value]) => String(r[key]) === value));
        rows.length = 0;
        rows.push(...remaining);
        if (method === "DELETE") return Response.json(rows.length < before ? [{}] : []);
        return Response.json([{}]);
      }
      return Response.json([]);
    };
    if (path.includes("keres_accounts")) return table(world.accounts);
    if (path.includes("keres_entitlements")) return table(world.entitlements);
    if (path.includes("keres_devices")) return table(world.devices);
    if (path.includes("keres_installs")) return table(world.installs);
    if (path.includes("keres_security_audit")) return table(world.audit);
    if (path.includes("keres_subscriptions")) return table([]);
    return new Response("{}", { status: 200 });
  }) as typeof fetch;
  return () => {
    globalThis.fetch = original;
  };
}

function adminWorld() {
  const world = {
    accounts: [
      {
        id: "user_1",
        display_label: "Owner",
        created_at_ms: NOW - 30 * DAY,
        suspended: false,
        suspended_reason: "",
        suspended_message: "",
        suspended_at_ms: 0,
      },
    ],
    entitlements: [
      {
        account_id: "user_1",
        plan: "free",
        plan_version: 1,
        profile_cap: 3,
        sync_enabled: false,
        cli_enabled: true,
        cloud_enabled: false,
        pro_expires_at_ms: 0,
        updated_at_ms: NOW,
      },
    ],
    devices: [] as Row[],
    installs: [
      {
        install_id: "install_old",
        app_version: "0.1.1",
        platform: "windows/x86_64",
        client: "desktop",
        first_seen_ms: NOW - 9 * DAY,
        last_seen_ms: NOW - 8 * DAY,
        last_country: "US",
        account_id: null,
        suspended: false,
        suspended_reason: "",
        suspended_message: "",
        suspended_at_ms: 0,
      },
    ],
    audit: [] as Row[],
  };
  const broadcasts = createMemoryBroadcastStore();
  const app = createApp({
    links: createMemoryLinkStore(),
    now: () => NOW,
    broadcasts,
    credits: new MemoryCreditStore(),
  });
  const call = (req: Request) => app(req, { ...ENV });
  const admin = { "x-admin-key": ADMIN_KEY, "content-type": "application/json" };
  return { world, call, admin };
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("timed Pro grants", () => {
  it("validates plan and days", async () => {
    const { call, admin } = adminWorld();
    const restore = stubSupabase(adminWorld().world);
    for (const payload of [
      { plan: "team" },
      { plan: "pro", days: -1 },
      { plan: "pro", days: 3651 },
      {},
    ]) {
      const res = await call(
        new Request("https://test/v1/admin/accounts/user_1/plan", {
          method: "POST",
          headers: admin,
          body: JSON.stringify(payload),
        }),
      );
      expect(res.status).toBe(400);
    }
    const missing = await call(
      new Request("https://test/v1/admin/accounts/user_nope/plan", {
        method: "POST",
        headers: admin,
        body: JSON.stringify({ plan: "pro", days: 30 }),
      }),
    );
    expect(missing.status).toBe(404);
    restore();
  });

  it("grants Pro for 30 days and the lease reads Pro until expiry", async () => {
    const { world, admin } = adminWorld();
    // Expiry is evaluated against the wall clock (no injected clock in
    // fetchEntitlement â€” production reads are always real-time), so this
    // world runs on real time.
    const realNow = Date.now();
    const broadcasts = createMemoryBroadcastStore();
    const app = createApp({
      links: createMemoryLinkStore(),
      now: () => realNow,
      broadcasts,
      credits: new MemoryCreditStore(),
    });
    const call = (req: Request) => app(req, { ...ENV });
    const restore = stubSupabase(world);
    const grant = await call(
      new Request("https://test/v1/admin/accounts/user_1/plan", {
        method: "POST",
        headers: admin,
        body: JSON.stringify({ plan: "pro", days: 30 }),
      }),
    );
    expect(grant.status).toBe(200);
    const ent = await fetchEntitlement({ ...ENV }, "user_1");
    expect(ent?.plan).toBe("pro");
    expect(ent?.profileCap).toBeNull();
    expect(ent?.proExpiresAtMs).toBe(realNow + 30 * DAY);
    // The console sees the window too.
    const detail = await call(
      new Request("https://test/v1/admin/accounts/user_1", {
        headers: { "x-admin-key": ADMIN_KEY },
      }),
    );
    expect(
      ((await detail.json()) as { account: { proExpiresAtMs: number } }).account.proExpiresAtMs,
    ).toBe(realNow + 30 * DAY);
    restore();
  });

  it("an expired grant reads as Free without touching the row", async () => {
    const { world } = adminWorld();
    world.entitlements[0] = {
      ...world.entitlements[0],
      plan: "pro",
      profile_cap: null as unknown as number,
      pro_expires_at_ms: NOW - 1000,
    };
    const restore = stubSupabase(world);
    const ent = await fetchEntitlement({ ...ENV }, "user_1");
    expect(ent?.plan).toBe("free");
    expect(ent?.profileCap).toBe(3);
    restore();
  });

  it("dropping back to Free clears the window", async () => {
    const { world, call, admin } = adminWorld();
    world.entitlements[0] = {
      ...world.entitlements[0],
      plan: "pro",
      profile_cap: null as unknown as number,
      pro_expires_at_ms: NOW + 30 * DAY,
    };
    const restore = stubSupabase(world);
    const res = await call(
      new Request("https://test/v1/admin/accounts/user_1/plan", {
        method: "POST",
        headers: admin,
        body: JSON.stringify({ plan: "free" }),
      }),
    );
    expect(res.status).toBe(200);
    expect((await fetchEntitlement({ ...ENV }, "user_1"))?.plan).toBe("free");
    expect(Number(world.entitlements[0].pro_expires_at_ms)).toBe(0);
    restore();
  });
});

describe("operator deletes", () => {
  it("deletes an install and 404s unknown ones", async () => {
    const { world, call } = adminWorld();
    const restore = stubSupabase(world);
    const del = await call(
      new Request("https://test/v1/admin/installs/install_old", {
        method: "DELETE",
        headers: { "x-admin-key": ADMIN_KEY },
      }),
    );
    expect(del.status).toBe(200);
    expect(world.installs.length).toBe(0);
    const missing = await call(
      new Request("https://test/v1/admin/installs/install_nope", {
        method: "DELETE",
        headers: { "x-admin-key": ADMIN_KEY },
      }),
    );
    expect(missing.status).toBe(404);
    restore();
  });

  it("deletes an account with its devices and entitlements", async () => {
    const { world, call, admin } = adminWorld();
    world.devices.push(device({ account_id: "user_1" }));
    const restore = stubSupabase(world);
    const del = await call(
      new Request("https://test/v1/admin/accounts/user_1", {
        method: "DELETE",
        headers: admin,
      }),
    );
    expect(del.status).toBe(200);
    expect(world.accounts.length).toBe(0);
    expect(world.devices.length).toBe(0);
    expect(world.entitlements.length).toBe(0);
    const again = await call(
      new Request("https://test/v1/admin/accounts/user_1", {
        method: "DELETE",
        headers: admin,
      }),
    );
    expect(again.status).toBe(404);
    restore();
  });
});

describe("account-targeted broadcasts", () => {
  it("stays out of the public feed and lands in the owner's personal feed", async () => {
    const { call, admin } = adminWorld();
    const restore = stubSupabase(adminWorld().world);
    const created = await call(
      new Request("https://test/v1/admin/notifications", {
        method: "POST",
        headers: admin,
        body: JSON.stringify({
          title: "Sharing detected",
          body: "Your account signed in from 5 devices.",
          priority: "high",
          accountIds: ["user_1"],
        }),
      }),
    );
    expect(created.status).toBe(201);
    // Public feeds never carry targeted items â€” not even undeclared.
    for (const query of ["", "?audience=pro", "?audience=free"]) {
      const feed = await call(new Request(`https://test/v1/notifications${query}`));
      expect(((await feed.json()) as { notifications: unknown[] }).notifications).toEqual([]);
    }
    // The owner's personal feed (stubbed session = user_1) carries it.
    const mine = await call(
      new Request("https://test/v1/notifications/mine", {
        headers: { Authorization: "Bearer sess_1" },
      }),
    );
    expect(mine.status).toBe(200);
    const items = ((await mine.json()) as { notifications: Array<{ title: string }> })
      .notifications;
    expect(items.map((item) => item.title)).toEqual(["Sharing detected"]);
    // The operator console still lists everything.
    const console = await call(
      new Request("https://test/v1/admin/notifications", { headers: { "x-admin-key": ADMIN_KEY } }),
    );
    expect(((await console.json()) as { notifications: unknown[] }).notifications.length).toBe(1);
    restore();
  });

  it("requires a session for the personal feed", async () => {
    const { call } = adminWorld();
    const restore = stubSupabase(adminWorld().world);
    const anon = await call(new Request("https://test/v1/notifications/mine"));
    expect(anon.status).toBe(401);
    restore();
  });
});
