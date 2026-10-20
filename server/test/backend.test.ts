// Contract tests for the Stage 27 backend. Hermetic: in-memory link store,
// injected clock, no network, no secrets. Run from server/ only:
// `npm test`. These tests must never import desktop or Tauri sources.

import { describe, expect, it } from "vitest";
import { entitlementForPlan, parsePlan } from "../src/entitlements.js";
import { createApp } from "../src/index.js";
import { createMemoryLinkStore } from "../src/store.js";
import { isProGrant } from "../src/billing.js";
import { MemoryDeviceRegistry } from "../src/devices.js";

function testApp(nowValue = 1_000_000) {
  const links = createMemoryLinkStore();
  const app = createApp({ links, now: () => nowValue });
  const env = {};
  const call = (req: Request) => app(req, env);
  return { app, links, call };
}

const SUPA_ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_ANON_KEY: "anon",
  SUPABASE_SERVICE_ROLE_KEY: "svc",
};

/** Stubs outbound HTTPS (Supabase Auth/REST, Lemon Squeezy) per test. */
function stubFetch(handler: (url: string, init?: RequestInit) => Response | Promise<Response>) {
  const original = globalThis.fetch;
  globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    return handler(url, init);
  }) as typeof fetch;
  return () => {
    globalThis.fetch = original;
  };
}

function supaStub() {
  return stubFetch((url) => {
    if (url.endsWith("/auth/v1/otp")) return new Response("{}", { status: 200 });
    if (url.endsWith("/auth/v1/verify")) {
      return Response.json({
        access_token: "at_1",
        refresh_token: "rt_1",
        expires_in: 3600,
        user: { id: "user_1", email: "user@example.test" },
      });
    }
    if (url.endsWith("/auth/v1/user")) {
      return Response.json({ id: "user_1", email: "user@example.test" });
    }
    if (url.includes("/rest/v1/keres_accounts") && !url.includes("select=")) {
      return new Response("[]", { status: 201 });
    }
    if (url.includes("/rest/v1/keres_accounts")) return Response.json([]);
    if (url.includes("/rest/v1/keres_entitlements")) return Response.json([]);
    return new Response("{}", { status: 200 });
  });
}

describe("entitlement matrix (ADR-031 D4)", () => {
  it("free carries the 3-profile cap, CLI included, no other premium flags", () => {
    expect(entitlementForPlan("free")).toEqual({
      plan: "free",
      planVersion: 1,
      profileCap: 3,
      syncEnabled: false,
      cliEnabled: true,
      cloudEnabled: false,
    });
  });

  it("pro is unlimited with all flags", () => {
    expect(entitlementForPlan("pro").profileCap).toBeNull();
    expect(entitlementForPlan("pro").syncEnabled).toBe(true);
  });

  it("rejects unknown plans", () => {
    expect(parsePlan("team")).toBeNull();
    expect(parsePlan("free")).toBe("free");
  });
});

describe("sign-in + poll", () => {
  it("sends a magic link and reports pending, then completes on callback", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const call = (req: Request) => app(req, SUPA_ENV);
      const signIn = await call(
        new Request("https://backend/v1/auth/sign-in", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_1", email: "User@Example.test" }),
        }),
      );
      expect(signIn.status).toBe(201);
      const link = (await signIn.json()) as { linkId: string; url: string; expiresAtMs: number };
      expect(link.url).toContain("/signin?id=");

      const pending = await call(
        new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`),
      );
      expect((await pending.json()) as { status: string }).toEqual({ status: "pending" });

      // Email click lands on the callback PAGE (Supabase puts the session in
      // the URL fragment, which never reaches a server).
      const page = await call(new Request(`https://backend/v1/auth/callback/${link.linkId}`));
      expect(page.status).toBe(200);
      const pageText = await page.text();
      expect(pageText).toContain("/v1/auth/complete");
      expect(pageText).toContain(link.linkId);

      // The page posts the proof back; server verifies before completing.
      const posted = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({ link_id: link.linkId, token_hash: "th_1", type: "magiclink" }),
        }),
      );
      expect((await posted.json()) as { ok: boolean }).toEqual({ ok: true });

      const done = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
      const complete = (await done.json()) as {
        status: string;
        accountId: string;
        refreshToken: string;
        accessToken: string;
      };
      expect(complete.status).toBe("complete");
      expect(complete.accountId).toBe("user_1");
      expect(complete.refreshToken).toBe("rt_1");
      expect(complete.accessToken).toBe("at_1");

      // Single-use: second poll finds nothing.
      const gone = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
      expect(gone.status).toBe(404);
    } finally {
      restore();
    }
  });

  it("completes from fragment session tokens and serves a root landing page", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const call = (req: Request) => app(req, SUPA_ENV);
      const signIn = await call(
        new Request("https://backend/v1/auth/sign-in", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_1", email: "a@b.test" }),
        }),
      );
      const link = (await signIn.json()) as { linkId: string };
      // Live Supabase flow: #access_token=…&refresh_token=… posted by the page.
      const complete = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({
            link_id: link.linkId,
            access_token: "at_live",
            refresh_token: "rt_live",
          }),
        }),
      );
      expect((await complete.json()) as { ok: boolean }).toEqual({ ok: true });
      const done = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
      const completePoll = (await done.json()) as {
        status: string;
        accountId: string;
        refreshToken: string;
      };
      expect(completePoll.status).toBe("complete");
      expect(completePoll.accountId).toBe("user_1");
      expect(completePoll.refreshToken).toBe("rt_live");
      // Root never 404s: provider fallbacks land here, not on JSON.
      const root = await call(new Request("https://backend/"));
      expect(root.status).toBe(200);
      expect(root.headers.get("content-type")).toContain("text/html");
      expect(await root.text()).toContain("Keres sign-in");
    } finally {
      restore();
    }
  });

  it("completes fallback clicks by verified email with no link_id", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const call = (req: Request) => app(req, SUPA_ENV);
      // Two pending requests for the same address (e.g. double click).
      for (const device of ["dev_1", "dev_2"]) {
        await call(
          new Request("https://backend/v1/auth/sign-in", {
            method: "POST",
            body: JSON.stringify({ deviceId: device, email: "User@Example.test" }),
          }),
        );
      }
      // SITE_URL-fallback click: fragment proof, no link context.
      const complete = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({ access_token: "at_live", refresh_token: "rt_live" }),
        }),
      );
      expect((await complete.json()) as { ok: boolean }).toEqual({ ok: true });
      const pending = await links.findByEmail("user@example.test");
      expect(pending).toHaveLength(2);
      for (const link of pending) {
        const poll = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
        const done = (await poll.json()) as { status: string; accountId: string; deviceId: string };
        expect(done.status).toBe("complete");
        expect(done.accountId).toBe("user_1");
        expect(["dev_1", "dev_2"]).toContain(done.deviceId);
      }
    } finally {
      restore();
    }
  });

  it("falls back to email match when the link_id is stale", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const call = (req: Request) => app(req, SUPA_ENV);
      const signIn = await call(
        new Request("https://backend/v1/auth/sign-in", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_1", email: "user@example.test" }),
        }),
      );
      const link = (await signIn.json()) as { linkId: string };
      const complete = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({
            link_id: "link_stale000000000000000001",
            access_token: "at_live",
            refresh_token: "rt_live",
          }),
        }),
      );
      expect((await complete.json()) as { ok: boolean }).toEqual({ ok: true });
      const poll = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
      expect(((await poll.json()) as { status: string }).status).toBe("complete");
    } finally {
      restore();
    }
  });

  it("rejects completion without proof, for unknown links, and after expiry", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const call = (req: Request) => app(req, SUPA_ENV);
      const signIn = await call(
        new Request("https://backend/v1/auth/sign-in", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_1", email: "a@b.test" }),
        }),
      );
      const link = (await signIn.json()) as { linkId: string };
      const noProof = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({ link_id: link.linkId }),
        }),
      );
      expect(noProof.status).toBe(400);
      const unknown = await call(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({ link_id: "link_12345678901234567890ABCD", access_token: "at_x" }),
        }),
      );
      expect(unknown.status).toBe(404);
      const aged = createApp({ links, now: () => 1_000_000 + 11 * 60_000 });
      const expired = await aged(
        new Request("https://backend/v1/auth/complete", {
          method: "POST",
          body: JSON.stringify({ link_id: link.linkId, access_token: "at_x" }),
        }),
        SUPA_ENV,
      );
      expect(expired.status).toBe(404);
    } finally {
      restore();
    }
  });

  it("rejects bad emails and missing Supabase config honestly", async () => {
    const { call } = testApp();
    const badEmail = await call(
      new Request("https://backend/v1/auth/sign-in", {
        method: "POST",
        body: JSON.stringify({ deviceId: "dev_1", email: "not-an-email" }),
      }),
    );
    expect(badEmail.status).toBe(400);
    // Configured shape but no Supabase keys -> explicit 503, never fake mail.
    const unconfigured = await call(
      new Request("https://backend/v1/auth/sign-in", {
        method: "POST",
        body: JSON.stringify({ deviceId: "dev_1", email: "a@b.test" }),
      }),
    );
    expect(unconfigured.status).toBe(503);
  });

  it("rejects empty device ids and unknown links", async () => {
    const { call } = testApp();
    const bad = await call(
      new Request("https://backend/v1/auth/sign-in", {
        method: "POST",
        body: JSON.stringify({ deviceId: "  ", email: "a@b.test" }),
      }),
    );
    expect(bad.status).toBe(400);
    const unknown = await call(new Request("https://backend/v1/auth/poll?link_id=not_a_link!!"));
    expect(unknown.status).toBe(400);
  });

  it("expires links honestly", async () => {
    const restore = supaStub();
    try {
      const links = createMemoryLinkStore();
      const issued = createApp({ links, now: () => 1_000 });
      const signIn = await issued(
        new Request("https://backend/v1/auth/sign-in", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_1", email: "a@b.test" }),
        }),
        SUPA_ENV,
      );
      const link = (await signIn.json()) as { linkId: string };
      const expired = createApp({ links, now: () => 1_000 + 11 * 60 * 1000 });
      const poll = await expired(
        new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`),
        {},
      );
      expect(poll.status).toBe(410);
      expect((await poll.json()) as { code: string }).toMatchObject({
        code: "AUTH_SESSION_INVALID",
      });
    } finally {
      restore();
    }
  });
});

describe("auth boundaries", () => {
  it("requires a bearer token for entitlements and revoke", async () => {
    const { call } = testApp();
    const ent = await call(new Request("https://backend/v1/entitlements?account_id=a"));
    expect(ent.status).toBe(401);
    const revoke = await call(
      new Request("https://backend/v1/auth/revoke", {
        method: "POST",
        body: JSON.stringify({ accountId: "a", deviceId: "d" }),
      }),
    );
    expect(revoke.status).toBe(401);
  });

  it("fails closed without Supabase configuration (never fake success)", async () => {
    const { call } = testApp();
    const res = await call(
      new Request("https://backend/v1/entitlements?account_id=a", {
        headers: { authorization: "Bearer test" },
      }),
    );
    expect(res.status).toBe(503);
    expect((await res.json()) as { code: string }).toMatchObject({
      code: "BACKEND_NOT_CONFIGURED",
    });
  });

  it("rejects webhook calls with a bad signature, applies verified ones", async () => {
    const links = createMemoryLinkStore();
    const app = createApp({ links, now: () => 1_000_000 });
    const env = {
      ...SUPA_ENV,
      LEMON_SQUEEZY_WEBHOOK_SECRET: "whsec_test",
    };
    const call = (req: Request) => app(req, env);
    const payload = JSON.stringify({
      meta: { event_name: "subscription_created", custom_data: { account_id: "user_9" } },
      data: { id: "sub_1", attributes: { status: "active" } },
    });
    const forged = await call(
      new Request("https://backend/v1/webhooks/lemonsqueezy", {
        method: "POST",
        headers: { "X-Signature": "deadbeef" },
        body: payload,
      }),
    );
    expect(forged.status).toBe(403);

    // Sign the real payload the way Lemon Squeezy does.
    const key = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode("whsec_test"),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(payload));
    const signature = Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join(
      "",
    );
    // Unknown account: stored=false -> 500 (asks Lemon Squeezy to retry).
    const restore = stubFetch((url) => {
      if (url.includes("/rest/v1/keres_entitlements") && url.includes("select=")) {
        return Response.json([]);
      }
      return new Response("{}", { status: 200 });
    });
    try {
      const retry = await call(
        new Request("https://backend/v1/webhooks/lemonsqueezy", {
          method: "POST",
          headers: { "X-Signature": signature },
          body: payload,
        }),
      );
      expect(retry.status).toBe(500);
    } finally {
      restore();
    }
  });

  it("creates a checkout only when billing is configured", async () => {
    const { call } = testApp();
    const noAuth = await call(
      new Request("https://backend/v1/billing/checkout", {
        method: "POST",
        body: JSON.stringify({ accountId: "a" }),
      }),
    );
    expect(noAuth.status).toBe(401);
    const unconfigured = await call(
      new Request("https://backend/v1/billing/checkout", {
        method: "POST",
        headers: { authorization: "Bearer t" },
        body: JSON.stringify({ accountId: "a" }),
      }),
    );
    expect(unconfigured.status).toBe(503);

    const restore = stubFetch((url) => {
      if (url.includes("api.lemonsqueezy.com/v1/checkouts")) {
        return Response.json({ data: { attributes: { url: "https://checkout.test/abc" } } });
      }
      return new Response("{}", { status: 200 });
    });
    try {
      const links = createMemoryLinkStore();
      const app = createApp({ links, now: () => 1_000_000 });
      const env = {
        LEMON_SQUEEZY_API_KEY: "ls_test",
        LEMON_SQUEEZY_STORE_ID: "1",
        LEMON_SQUEEZY_VARIANT_ID: "2",
        LEMON_SQUEEZY_TEST_MODE: "true",
      };
      const res = await app(
        new Request("https://backend/v1/billing/checkout", {
          method: "POST",
          headers: { authorization: "Bearer t" },
          body: JSON.stringify({ accountId: "a", email: "a@b.test" }),
        }),
        env,
      );
      expect(res.status).toBe(200);
      expect(((await res.json()) as { url: string }).url).toBe("https://checkout.test/abc");
    } finally {
      restore();
    }
  });

  it("rejects refresh without a token, and fails closed unconfigured", async () => {
    const { call } = testApp();
    const missing = await call(
      new Request("https://backend/v1/auth/refresh", {
        method: "POST",
        body: JSON.stringify({}),
      }),
    );
    expect(missing.status).toBe(400);
    const unconfigured = await call(
      new Request("https://backend/v1/auth/refresh", {
        method: "POST",
        body: JSON.stringify({ refreshToken: "rt_test" }),
      }),
    );
    expect(unconfigured.status).toBe(503);
  });

  it("exposes health and version", async () => {
    const { call } = testApp();
    expect((await call(new Request("https://backend/health"))).status).toBe(200);
    const version = await call(new Request("https://backend/version"));
    expect(await version.json()).toMatchObject({
      api: "v1",
      freeProfileCap: 3,
      freeDeviceCap: 2,
      proDeviceCap: "unlimited",
    });
  });
});

describe("paid restore (purchase-bound activation + dead-end claim)", () => {
  type Row = Record<string, unknown>;

  /** In-memory Supabase fake: devices + entitlements + installs + audit. */
  function purchaseWorld(opts?: { plan?: string; devices?: Row[] }) {
    const devices: Row[] = (opts?.devices ?? []).map((d) => ({ ...d }));
    const entitlements: Row[] = [
      {
        account_id: "user_1",
        plan: opts?.plan ?? "pro",
        plan_version: 1,
        profile_cap: null,
        sync_enabled: true,
        cli_enabled: true,
        cloud_enabled: true,
      },
    ];
    const installs: Row[] = [];
    const audit: Row[] = [];
    const lsBodies: Row[] = [];

    const eq = (url: string, key: string): string | null => {
      const raw = new URL(url).searchParams.get(key);
      if (!raw || raw.startsWith("in.")) return null;
      return raw.startsWith("eq.") ? raw.slice(3) : raw;
    };
    const readBody = async (init?: RequestInit): Promise<Row> => {
      try {
        return JSON.parse((init?.body as string) ?? "{}") as Row;
      } catch {
        return {};
      }
    };

    const restore = (() => {
      const original = globalThis.fetch;
      globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
        const url =
          typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
        const method = (init?.method ?? "GET").toUpperCase();
        if (url.endsWith("/auth/v1/user")) {
          return Response.json({ id: "user_1", email: "buyer@example.test" });
        }
        if (url.includes("api.lemonsqueezy.com/v1/checkouts")) {
          lsBodies.push(await readBody(init));
          return Response.json({ data: { attributes: { url: "https://checkout.test/abc" } } });
        }
        if (url.includes("/rest/v1/keres_devices")) {
          if (method === "GET") {
            const account = eq(url, "account_id");
            const device = eq(url, "device_id");
            return Response.json(
              devices.filter(
                (r) =>
                  (!account || r.account_id === account) && (!device || r.device_id === device),
              ),
            );
          }
          if (method === "POST") {
            const body = await readBody(init);
            if (!devices.some((r) => r.device_id === body.device_id)) devices.push(body);
            return new Response("[]", { status: 201 });
          }
          const device = eq(url, "device_id");
          const body = await readBody(init);
          for (const r of devices) {
            if (!device || r.device_id === device) Object.assign(r, body);
          }
          return new Response("[]", { status: 200 });
        }
        if (url.includes("/rest/v1/keres_entitlements")) {
          if (method === "GET") {
            const account = eq(url, "account_id");
            return Response.json(entitlements.filter((r) => !account || r.account_id === account));
          }
          const body = await readBody(init);
          const existing = entitlements.find((r) => r.account_id === body.account_id);
          if (existing) Object.assign(existing, body);
          else entitlements.push(body);
          return new Response("[]", { status: 200 });
        }
        if (url.includes("/rest/v1/keres_subscriptions")) {
          return new Response("[]", { status: 200 });
        }
        if (url.includes("/rest/v1/keres_installs")) {
          if (method === "GET") {
            const id = eq(url, "install_id");
            return Response.json(installs.filter((r) => !id || r.install_id === id));
          }
          const id = eq(url, "install_id");
          const body = await readBody(init);
          for (const r of installs) {
            if (!id || r.install_id === id) Object.assign(r, body);
          }
          return new Response("[]", { status: 200 });
        }
        if (url.includes("/rest/v1/keres_security_audit")) {
          if (method === "POST") {
            audit.push(await readBody(init));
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

    const pendingDevice = (id: string): Row => ({
      device_id: id,
      account_id: "user_1",
      name: "Buyer PC",
      platform: "windows",
      registered_at_ms: 1_000_000,
      last_seen_ms: 1_000_000,
      revoked: false,
      status: "pending",
      approved_by_device: null,
      client: "desktop",
      last_country: "",
      app_version: "0.1.1",
      sign_in_count: 1,
    });

    const env = {
      ...SUPA_ENV,
      LEMON_SQUEEZY_WEBHOOK_SECRET: "whsec_test",
      LEMON_SQUEEZY_API_KEY: "ls_test",
      LEMON_SQUEEZY_STORE_ID: "1",
      LEMON_SQUEEZY_VARIANT_ID: "2",
      LEMON_SQUEEZY_TEST_MODE: "true",
    };
    const app = createApp({ links: createMemoryLinkStore(), now: () => 1_000_000 });
    const call = (req: Request) => app(req, env);
    return { call, restore, devices, entitlements, installs, audit, lsBodies, pendingDevice };
  }

  async function signedWebhook(
    call: (req: Request) => Promise<Response>,
    payload: unknown,
  ): Promise<Response> {
    const raw = JSON.stringify(payload);
    const key = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode("whsec_test"),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(raw));
    const signature = Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join(
      "",
    );
    return call(
      new Request("https://backend/v1/webhooks/lemonsqueezy", {
        method: "POST",
        headers: { "X-Signature": signature },
        body: raw,
      }),
    );
  }

  it("isProGrant mirrors the entitlement rule", () => {
    expect(isProGrant("subscription_created", { attributes: { status: "active" }, id: "1" })).toBe(
      true,
    );
    expect(isProGrant("order_created", { attributes: {}, id: "2" })).toBe(true);
    expect(
      isProGrant("subscription_cancelled", { attributes: { status: "cancelled" }, id: "3" }),
    ).toBe(false);
    expect(isProGrant("subscription_updated", { attributes: { status: "expired" }, id: "4" })).toBe(
      false,
    );
  });

  it("memory registry activates purchasers, never revoked or unknown", async () => {
    const registry = new MemoryDeviceRegistry();
    const first = await registry.register(
      "u",
      { deviceId: "d1", name: "", platform: "", client: "", appVersion: "", installId: "" },
      1,
    );
    expect(first.status).toBe("active");
    // D8: every registration is active — purchaser activation is an
    // idempotent no-op on an active row, kept for webhook retries.
    const second = await registry.register(
      "u",
      { deviceId: "d2", name: "", platform: "", client: "", appVersion: "", installId: "" },
      2,
    );
    expect(second.status).toBe("active");
    const activated = await registry.activatePurchaser("u", "d2", 3);
    expect(activated.ok).toBe(true);
    if (activated.ok) {
      expect(activated.device.status).toBe("active");
      expect(activated.device.approvedByDevice).toBe("d2");
    }
    // Unknown and revoked refuse.
    expect(await registry.activatePurchaser("u", "nope", 4)).toEqual({
      ok: false,
      reason: "unknown-device",
    });
    await registry.revoke("u", "d2", 5);
    expect(await registry.activatePurchaser("u", "d2", 6)).toEqual({
      ok: false,
      reason: "revoked",
    });
  });

  it("webhook with purchasing ids activates the buyer and claims the install", async () => {
    const world = purchaseWorld({ devices: [] });
    world.devices.push(world.pendingDevice("dev_buyer"));
    world.installs.push({ install_id: "install_buyer", account_id: null, suspended: false });
    try {
      const res = await signedWebhook(world.call, {
        meta: {
          event_name: "subscription_created",
          custom_data: {
            account_id: "user_1",
            purchasing_device_id: "dev_buyer",
            purchasing_install_id: "install_buyer",
          },
        },
        data: { id: "sub_9", attributes: { status: "active" } },
      });
      expect(res.status).toBe(200);
      const row = world.devices.find((r) => r.device_id === "dev_buyer");
      expect(row?.status).toBe("active");
      expect(row?.approved_by_device).toBe("dev_buyer");
      expect(world.installs[0].account_id).toBe("user_1");
      expect(world.audit.map((a) => a.event)).toContain("device.auto_approved_purchase");
      expect(world.entitlements[0].plan).toBe("pro");
    } finally {
      world.restore();
    }
  });

  it("webhook without purchasing ids flips the plan but leaves devices pending", async () => {
    const world = purchaseWorld({ devices: [] });
    world.devices.push(world.pendingDevice("dev_buyer"));
    try {
      const res = await signedWebhook(world.call, {
        meta: { event_name: "order_created", custom_data: { account_id: "user_1" } },
        data: { id: "ord_1", attributes: {} },
      });
      expect(res.status).toBe(200);
      expect(world.entitlements[0].plan).toBe("pro");
      expect(world.devices[0].status).toBe("pending");
    } finally {
      world.restore();
    }
  });

  it("claim heals the dead end: pro account, pending device, zero active", async () => {
    const world = purchaseWorld({ plan: "pro", devices: [] });
    world.devices.push(world.pendingDevice("dev_buyer"));
    try {
      const res = await world.call(
        new Request("https://backend/v1/billing/claim-purchase", {
          method: "POST",
          headers: { authorization: "Bearer sess_test" },
          body: JSON.stringify({ deviceId: "dev_buyer" }),
        }),
      );
      expect(res.status).toBe(200);
      expect(await res.json()).toEqual({ activated: true });
      expect(world.devices[0].status).toBe("active");
    } finally {
      world.restore();
    }
  });

  it("claim refuses every non-dead-end state with the right code", async () => {
    // Not pro: upgrade first.
    {
      const world = purchaseWorld({ plan: "free", devices: [] });
      world.devices.push(world.pendingDevice("dev_buyer"));
      try {
        const res = await world.call(
          new Request("https://backend/v1/billing/claim-purchase", {
            method: "POST",
            headers: { authorization: "Bearer sess_test" },
            body: JSON.stringify({ deviceId: "dev_buyer" }),
          }),
        );
        expect(res.status).toBe(403);
        expect(((await res.json()) as { code: string }).code).toBe("UPGRADE_REQUIRED");
      } finally {
        world.restore();
      }
    }
    // An active sibling exists: genuine sharing case, needs approval.
    {
      const world = purchaseWorld({ plan: "pro", devices: [] });
      const active = world.pendingDevice("dev_owner");
      active.status = "active";
      world.devices.push(active, world.pendingDevice("dev_buyer"));
      try {
        const res = await world.call(
          new Request("https://backend/v1/billing/claim-purchase", {
            method: "POST",
            headers: { authorization: "Bearer sess_test" },
            body: JSON.stringify({ deviceId: "dev_buyer" }),
          }),
        );
        expect(res.status).toBe(403);
        expect(((await res.json()) as { code: string }).code).toBe("NEEDS_APPROVAL");
        expect(world.devices[1].status).toBe("pending");
      } finally {
        world.restore();
      }
    }
    // Already active, unknown, and unsigned states.
    {
      const world = purchaseWorld({ plan: "pro", devices: [] });
      const active = world.pendingDevice("dev_owner");
      active.status = "active";
      world.devices.push(active);
      try {
        const done = await world.call(
          new Request("https://backend/v1/billing/claim-purchase", {
            method: "POST",
            headers: { authorization: "Bearer sess_test" },
            body: JSON.stringify({ deviceId: "dev_owner" }),
          }),
        );
        expect(done.status).toBe(200);
        expect(await done.json()).toEqual({ activated: false, reason: "already-active" });
        const ghost = await world.call(
          new Request("https://backend/v1/billing/claim-purchase", {
            method: "POST",
            headers: { authorization: "Bearer sess_test" },
            body: JSON.stringify({ deviceId: "dev_ghost" }),
          }),
        );
        expect(ghost.status).toBe(404);
        const naked = await world.call(
          new Request("https://backend/v1/billing/claim-purchase", {
            method: "POST",
            body: JSON.stringify({ deviceId: "dev_owner" }),
          }),
        );
        expect(naked.status).toBe(401);
      } finally {
        world.restore();
      }
    }
  });

  it("checkout carries the buying device into Lemon Squeezy custom data", async () => {
    const world = purchaseWorld({ devices: [] });
    try {
      const res = await world.call(
        new Request("https://backend/v1/billing/checkout", {
          method: "POST",
          headers: { authorization: "Bearer sess_test" },
          body: JSON.stringify({
            accountId: "user_1",
            email: "buyer@example.test",
            deviceId: "dev_buyer",
            installId: "install_buyer",
          }),
        }),
      );
      expect(res.status).toBe(200);
      const sent = world.lsBodies[0]?.data as Row | undefined;
      const attrs = sent?.attributes as Row | undefined;
      const data = attrs?.checkout_data as Row | undefined;
      const custom = data?.custom as Row | undefined;
      expect(custom?.account_id).toBe("user_1");
      expect(custom?.purchasing_device_id).toBe("dev_buyer");
      expect(custom?.purchasing_install_id).toBe("install_buyer");
    } finally {
      world.restore();
    }
  });
});
