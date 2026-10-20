// Operator console tests (ADR-041). Hermetic: configured env with a stubbed
// Supabase (in-memory fake tables incl. suspension columns), injected clock,
// no network, no secrets.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { createMemoryLinkStore } from "../src/store.js";

const NOW = 1_000_000;
const ADMIN_KEY = "adm_test_key_0123456789abcdef";
const ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_ANON_KEY: "anon",
  SUPABASE_SERVICE_ROLE_KEY: "svc",
  ADMIN_API_KEY: ADMIN_KEY,
};

type Row = Record<string, unknown>;

function testWorld() {
  const accounts: Row[] = [
    {
      id: "user_1",
      display_label: "owner@example.test",
      suspended: false,
      suspended_reason: "",
      suspended_at_ms: 0,
    },
  ];
  const entitlements: Row[] = [
    {
      account_id: "user_1",
      plan: "pro",
      plan_version: 1,
      profile_cap: null,
      sync_enabled: true,
      cli_enabled: true,
      cloud_enabled: true,
    },
  ];
  const subscriptions: Row[] = [{ account_id: "user_1", status: "active" }];
  const devices: Row[] = [
    {
      device_id: "dev_owner",
      account_id: "user_1",
      name: "Laptop",
      platform: "windows/x86_64",
      registered_at_ms: NOW,
      last_seen_ms: NOW,
      revoked: false,
      status: "active",
      approved_by_device: "dev_owner",
      client: "desktop",
      last_country: "US",
    },
  ];
  const audit: Row[] = [];

  const eq = (url: string, key: string): string | null => {
    const raw = new URL(url).searchParams.get(key);
    if (!raw) return null;
    // Bulk `in.(...)` filters match everything in the fake (single-tenant
    // fixture); exact `eq.` filters match precisely.
    if (raw.startsWith("in.")) return null;
    return raw.startsWith("eq.") ? raw.slice(3) : raw;
  };

  const restore = (() => {
    const original = globalThis.fetch;
    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      const method = (init?.method ?? "GET").toUpperCase();
      const readBody = async (): Promise<Row> => {
        try {
          return JSON.parse((init?.body as string) ?? "{}") as Row;
        } catch {
          return {};
        }
      };
      if (url.endsWith("/auth/v1/user")) {
        return Response.json({ id: "user_1", email: "owner@example.test" });
      }
      if (url.includes("/auth/v1/token")) {
        return Response.json({
          access_token: "at_2",
          expires_in: 3600,
          refresh_token: "rt_2",
          user: { id: "user_1" },
        });
      }
      if (url.includes("/rest/v1/keres_accounts")) {
        if (method === "GET") {
          const id = eq(url, "id");
          let rows = accounts.filter((r) => !id || r.id === id);
          const orRaw = new URL(url).searchParams.get("or");
          if (orRaw) {
            const term = (orRaw.match(/\*([^*]+)\*/) ?? [])[1] ?? "";
            rows = accounts.filter(
              (r) =>
                String(r.id).toLowerCase().includes(term.toLowerCase()) ||
                String(r.display_label).toLowerCase().includes(term.toLowerCase()),
            );
          }
          return Response.json(rows);
        }
        const body = await readBody();
        const id = eq(url, "id");
        for (const r of accounts) {
          if (!id || r.id === id) Object.assign(r, body);
        }
        return new Response("[]", { status: 200 });
      }
      if (url.includes("/rest/v1/keres_entitlements")) {
        const id = eq(url, "account_id");
        if (method === "GET") {
          return Response.json(entitlements.filter((r) => !id || r.account_id === id));
        }
        entitlements.push(await readBody());
        return new Response("[]", { status: 201 });
      }
      if (url.includes("/rest/v1/keres_subscriptions")) {
        return Response.json(subscriptions);
      }
      if (url.includes("/rest/v1/keres_devices")) {
        if (method === "GET") {
          const accountId = eq(url, "account_id");
          const deviceId = eq(url, "device_id");
          return Response.json(
            devices.filter(
              (r) =>
                (!accountId || r.account_id === accountId) &&
                (!deviceId || r.device_id === deviceId),
            ),
          );
        }
        if (method === "POST") {
          const body = await readBody();
          if (!devices.some((r) => r.device_id === body.device_id)) devices.push(body);
          return new Response("[]", { status: 201 });
        }
        const accountId = eq(url, "account_id");
        const deviceId = eq(url, "device_id");
        const body = await readBody();
        for (const r of devices) {
          if (
            (!accountId || r.account_id === accountId) &&
            (!deviceId || r.device_id === deviceId)
          ) {
            Object.assign(r, body);
          }
        }
        return new Response("[]", { status: 200 });
      }
      if (url.includes("/rest/v1/keres_security_audit")) {
        if (method === "POST") {
          audit.push(await readBody());
          return new Response("[]", { status: 201 });
        }
        const id = eq(url, "account_id");
        return Response.json(audit.filter((r) => !id || r.account_id === id));
      }
      return new Response("{}", { status: 200 });
    }) as typeof fetch;
    return () => {
      globalThis.fetch = original;
    };
  })();

  const app = createApp({ links: createMemoryLinkStore(), now: () => NOW });
  const call = (req: Request, env: Record<string, string> = ENV) => app(req, env);
  const admin = { "x-admin-key": ADMIN_KEY };
  const user = { authorization: "Bearer at_1" };
  return { call, admin, user, audit, restore };
}

describe("operator console (ADR-041)", () => {
  it("refuses without the key, with a wrong key, and when disabled", async () => {
    const world = testWorld();
    try {
      const noKey = await world.call(new Request("https://backend/v1/admin/accounts"));
      expect(noKey.status).toBe(403);
      const wrongKey = await world.call(
        new Request("https://backend/v1/admin/accounts", {
          headers: { "x-admin-key": "nope" },
        }),
      );
      expect(wrongKey.status).toBe(403);
      const userToken = await world.call(
        new Request("https://backend/v1/admin/accounts", { headers: world.user }),
      );
      expect(userToken.status).toBe(403);
      // Key configured but backend unconfigured: admin stays disabled, never open.
      const disabled = await world.call(
        new Request("https://backend/v1/admin/accounts", { headers: world.admin }),
        { ADMIN_API_KEY: ADMIN_KEY },
      );
      expect(disabled.status).toBe(503);
    } finally {
      world.restore();
    }
  });

  it("lists, searches, and inspects an account", async () => {
    const world = testWorld();
    try {
      const list = await world.call(
        new Request("https://backend/v1/admin/accounts", { headers: world.admin }),
      );
      expect(list.status).toBe(200);
      const body = (await list.json()) as {
        accounts: Array<{
          id: string;
          plan: string;
          deviceActive: number;
          subscriptionStatus: string;
        }>;
      };
      expect(body.accounts).toHaveLength(1);
      expect(body.accounts[0]).toMatchObject({
        id: "user_1",
        plan: "pro",
        deviceActive: 1,
        subscriptionStatus: "active",
      });
      const search = await world.call(
        new Request("https://backend/v1/admin/accounts?search=owner", { headers: world.admin }),
      );
      expect(((await search.json()) as { accounts: unknown[] }).accounts).toHaveLength(1);
      const miss = await world.call(
        new Request("https://backend/v1/admin/accounts?search=nobody", { headers: world.admin }),
      );
      expect(((await miss.json()) as { accounts: unknown[] }).accounts).toHaveLength(0);

      const detail = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1", { headers: world.admin }),
      );
      expect(detail.status).toBe(200);
      const full = (await detail.json()) as {
        devices: Array<{ deviceId: string; status: string }>;
        alerts: string[];
        audit: unknown[];
      };
      expect(full.devices).toHaveLength(1);
      expect(full.devices[0].status).toBe("active");
      expect(Array.isArray(full.alerts)).toBe(true);
    } finally {
      world.restore();
    }
  });

  it("suspend cuts all Pro value; unsuspend restores; reason required; unknown 404s", async () => {
    const world = testWorld();
    try {
      const noReason = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1/suspend", {
          method: "POST",
          headers: { ...world.admin, "content-type": "application/json" },
          body: JSON.stringify({}),
        }),
      );
      expect(noReason.status).toBe(400);

      const ghost = await world.call(
        new Request("https://backend/v1/admin/accounts/user_9/suspend", {
          method: "POST",
          headers: { ...world.admin, "content-type": "application/json" },
          body: JSON.stringify({ reason: "spam" }),
        }),
      );
      expect(ghost.status).toBe(404);

      const suspend = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1/suspend", {
          method: "POST",
          headers: { ...world.admin, "content-type": "application/json" },
          body: JSON.stringify({ reason: "resale" }),
        }),
      );
      expect(suspend.status).toBe(200);

      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_owner",
          }),
        }),
      );
      expect(refresh.status).toBe(403);
      expect(((await refresh.json()) as { code: string }).code).toBe("ACCOUNT_SUSPENDED");

      const ent = await world.call(
        new Request("https://backend/v1/entitlements?account_id=user_1&device_id=dev_owner", {
          headers: world.user,
        }),
      );
      expect(ent.status).toBe(403);

      const unsuspend = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1/unsuspend", {
          method: "POST",
          headers: world.admin,
        }),
      );
      expect(unsuspend.status).toBe(200);
      const refreshOk = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_owner",
          }),
        }),
      );
      expect(refreshOk.status).toBe(200);
      expect(world.audit.map((e) => e.event)).toEqual(
        expect.arrayContaining(["admin.suspend", "admin.unsuspend"]),
      );
    } finally {
      world.restore();
    }
  });

  it("operator can revoke a device with the key alone", async () => {
    const world = testWorld();
    try {
      const revoke = await world.call(
        new Request("https://backend/v1/devices?account_id=user_1&device_id=dev_owner", {
          method: "DELETE",
          headers: world.admin,
        }),
      );
      expect(revoke.status).toBe(204);
      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_owner",
          }),
        }),
      );
      expect(refresh.status).toBe(401);
    } finally {
      world.restore();
    }
  });

  it("suspension message reaches the user verbatim in denials and polls", async () => {
    const world = testWorld();
    const notice = "Upgrade to Pro to keep using Keres.";
    try {
      const suspend = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1/suspend", {
          method: "POST",
          headers: { ...world.admin, "content-type": "application/json" },
          body: JSON.stringify({ reason: "free-leverage", message: notice }),
        }),
      );
      expect(suspend.status).toBe(200);
      // The denial carries the operator's own words (capped at write time).
      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_owner",
          }),
        }),
      );
      expect(refresh.status).toBe(403);
      expect(((await refresh.json()) as { code: string; message: string }).message).toBe(notice);
      // Detail surfaces the stored message for the operator's records.
      const detail = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1", { headers: world.admin }),
      );
      expect(
        ((await detail.json()) as { account: { suspendedMessage: string } }).account
          .suspendedMessage,
      ).toBe(notice);
      // Unsuspend clears both reason and message.
      await world.call(
        new Request("https://backend/v1/admin/accounts/user_1/unsuspend", {
          method: "POST",
          headers: world.admin,
        }),
      );
      const cleared = await world.call(
        new Request("https://backend/v1/admin/accounts/user_1", { headers: world.admin }),
      );
      const after = (await cleared.json()) as {
        account: { suspended: boolean; suspendedMessage: string };
      };
      expect(after.account.suspended).toBe(false);
      expect(after.account.suspendedMessage).toBe("");
    } finally {
      world.restore();
    }
  });
});
