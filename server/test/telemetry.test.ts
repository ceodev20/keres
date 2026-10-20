// Anonymous install telemetry tests (ADR-042). Hermetic: memory store
// units plus HTTP heartbeat/admin flows against a stubbed Supabase fake.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { createMemoryLinkStore } from "../src/store.js";
import { MemoryTelemetryStore } from "../src/telemetry.js";

const NOW = 1_000_000;
const ADMIN_KEY = "adm_test_key_0123456789abcdef";
const ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_ANON_KEY: "anon",
  SUPABASE_SERVICE_ROLE_KEY: "svc",
  ADMIN_API_KEY: ADMIN_KEY,
};

type Row = Record<string, unknown>;

function beatInput(installId: string) {
  return { installId, appVersion: "0.1.1", platform: "windows/x86_64", client: "desktop" };
}

describe("MemoryTelemetryStore", () => {
  it("creates on first beat, refreshes descriptors, never invents standing", async () => {
    const store = new MemoryTelemetryStore();
    const first = await store.beat(beatInput("install_a"), "US", NOW);
    expect(first).toEqual({ suspended: false, message: "" });
    const row = (await store.get("install_a"))!;
    expect(row.firstSeenMs).toBe(NOW);
    expect(row.accountId).toBeNull();
    // Upgrade visible, standing untouched.
    await store.beat({ ...beatInput("install_a"), appVersion: "0.1.2" }, "DE", NOW + 1);
    const again = (await store.get("install_a"))!;
    expect(again.appVersion).toBe("0.1.2");
    expect(again.firstSeenMs).toBe(NOW);
    expect(again.lastSeenMs).toBe(NOW + 1);
    expect(again.lastCountry).toBe("DE");
  });

  it("first claim wins; suspension round-trips with audit", async () => {
    const store = new MemoryTelemetryStore();
    await store.beat(beatInput("install_a"), "", NOW);
    await store.claim("install_a", "user_1", NOW);
    await store.claim("install_a", "user_2", NOW);
    expect((await store.get("install_a"))!.accountId).toBe("user_1");
    expect(await store.setSuspended("install_a", true, "spam", "Upgrade to Pro.", NOW)).toBe(true);
    const standing = await store.beat(beatInput("install_a"), "", NOW + 1);
    expect(standing).toEqual({ suspended: true, message: "Upgrade to Pro." });
    expect(store.audit.map((e) => e.event)).toEqual(["admin.install_suspend"]);
    expect(await store.setSuspended("install_x", true, "spam", "", NOW)).toBe(false);
    await store.setSuspended("install_a", false, "", "", NOW + 2);
    expect((await store.beat(beatInput("install_a"), "", NOW + 3)).suspended).toBe(false);
  });

  it("lists with search, newest first", async () => {
    const store = new MemoryTelemetryStore();
    await store.beat(beatInput("install_a"), "", NOW);
    await store.beat({ ...beatInput("install_b"), appVersion: "0.2.0" }, "", NOW + 5);
    expect((await store.list("", 50)).map((r) => r.installId)).toEqual(["install_b", "install_a"]);
    expect((await store.list("0.2", 50)).map((r) => r.installId)).toEqual(["install_b"]);
  });
});

function httpWorld() {
  const installs: Row[] = [];
  const audit: Row[] = [];
  const entitlements: Row[] = [];

  const eq = (url: string, key: string): string | null => {
    const raw = new URL(url).searchParams.get(key);
    if (!raw) return null;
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
      if (url.includes("/rest/v1/keres_installs")) {
        if (method === "GET") {
          const id = eq(url, "install_id");
          return Response.json(installs.filter((r) => !id || r.install_id === id));
        }
        if (method === "POST") {
          const body = await readBody();
          if (!installs.some((r) => r.install_id === body.install_id)) installs.push(body);
          return new Response("[]", { status: 201 });
        }
        const id = eq(url, "install_id");
        const body = await readBody();
        for (const r of installs) {
          if (!id || r.install_id === id) Object.assign(r, body);
        }
        return new Response("[]", { status: 200 });
      }
      if (url.includes("/rest/v1/keres_entitlements")) {
        if (method === "GET") {
          const id = eq(url, "account_id");
          return Response.json(entitlements.filter((r) => !id || r.account_id === id));
        }
        return new Response("[]", { status: 200 });
      }
      if (url.includes("/rest/v1/keres_security_audit")) {
        if (method === "POST") {
          audit.push(await readBody());
          return new Response("[]", { status: 201 });
        }
        return Response.json(audit);
      }
      return new Response("{}", { status: 200 });
    }) as typeof fetch;
    return () => {
      globalThis.fetch = original;
    };
  })();

  const app = createApp({ links: createMemoryLinkStore(), now: () => NOW });
  const call = (req: Request, env: Record<string, string> = ENV) => app(req, env);
  return { call, audit, installs, entitlements, restore };
}

describe("telemetry heartbeat over HTTP (ADR-042)", () => {
  it("beats always succeed and echo standing; suspend/unsuspend flow", async () => {
    const world = httpWorld();
    const admin = { "x-admin-key": ADMIN_KEY };
    try {
      const beat = (body: unknown) =>
        world.call(
          new Request("https://backend/v1/telemetry/heartbeat", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify(body),
          }),
        );
      const first = await beat({
        installId: "install_a",
        appVersion: "0.1.1",
        platform: "w",
        client: "desktop",
      });
      expect(first.status).toBe(200);
      expect(await first.json()).toEqual({ suspended: false, message: "" });

      const bad = await beat({ installId: "  " });
      expect(bad.status).toBe(400);

      const suspend = await world.call(
        new Request("https://backend/v1/admin/installs/install_a/suspend", {
          method: "POST",
          headers: { ...admin, "content-type": "application/json" },
          body: JSON.stringify({ reason: "abuse", message: "Upgrade to Pro to keep using Keres." }),
        }),
      );
      expect(suspend.status).toBe(200);
      const denied = await beat({ installId: "install_a", appVersion: "0.1.1" });
      expect(await denied.json()).toEqual({
        suspended: true,
        message: "Upgrade to Pro to keep using Keres.",
      });

      const ghost = await world.call(
        new Request("https://backend/v1/admin/installs/install_z/suspend", {
          method: "POST",
          headers: { ...admin, "content-type": "application/json" },
          body: JSON.stringify({ reason: "abuse" }),
        }),
      );
      expect(ghost.status).toBe(404);

      await world.call(
        new Request("https://backend/v1/admin/installs/install_a/unsuspend", {
          method: "POST",
          headers: admin,
        }),
      );
      expect(await (await beat({ installId: "install_a" })).json()).toEqual({
        suspended: false,
        message: "",
      });

      const list = await world.call(
        new Request("https://backend/v1/admin/installs", { headers: admin }),
      );
      const body = (await list.json()) as {
        installs: Array<{ installId: string; appVersion: string }>;
      };
      expect(body.installs).toHaveLength(1);
      expect(body.installs[0].appVersion).toBe("0.1.1");
      expect(world.audit.map((e) => e.event)).toEqual(
        expect.arrayContaining(["admin.install_suspend", "admin.install_unsuspend"]),
      );
    } finally {
      world.restore();
    }
  });

  it("heartbeat fails closed unconfigured and refuses without a valid id", async () => {
    const world = httpWorld();
    try {
      const unconfigured = await world.call(
        new Request("https://backend/v1/telemetry/heartbeat", {
          method: "POST",
          body: JSON.stringify({ installId: "install_a" }),
        }),
        {},
      );
      expect(unconfigured.status).toBe(503);
    } finally {
      world.restore();
    }
  });

  it("paid restore (ADR-041 D2f): a banned install whose account went Pro beats clear", async () => {
    const world = httpWorld();
    try {
      const beat = (body: unknown) =>
        world.call(
          new Request("https://backend/v1/telemetry/heartbeat", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify(body),
          }),
        );
      // Claimed by a free account, then banned: the ban stands.
      world.installs.push({
        install_id: "install_paid",
        app_version: "0.1.1",
        account_id: "user_paid",
        suspended: true,
        suspended_reason: "abuse",
        suspended_message: "Upgrade to Pro to keep using Keres.",
      });
      world.entitlements.push({
        account_id: "user_paid",
        plan: "free",
        plan_version: 1,
        profile_cap: 3,
        sync_enabled: false,
        cli_enabled: true,
        cloud_enabled: false,
      });
      expect(await (await beat({ installId: "install_paid" })).json()).toEqual({
        suspended: true,
        message: "Upgrade to Pro to keep using Keres.",
      });
      // The linked account goes Pro (webhook path): next beat clears.
      world.entitlements[0].plan = "pro";
      expect(await (await beat({ installId: "install_paid" })).json()).toEqual({
        suspended: false,
        message: "",
      });
      expect(world.installs[0].suspended).toBe(false);
      // Clearing wipes reason/message (store semantics); the audit keeps
      // the trail.
      expect(world.installs[0].suspended_message).toBe("");
      expect(world.audit.map((e) => e.event)).toContain("admin.install_unsuspend");
      // Unclaimed installs never restore, even with Pro accounts around.
      world.installs.push({
        install_id: "install_ghost",
        suspended: true,
        suspended_message: "No.",
      });
      expect(await (await beat({ installId: "install_ghost" })).json()).toEqual({
        suspended: true,
        message: "No.",
      });
    } finally {
      world.restore();
    }
  });
});
