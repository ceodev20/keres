// Contract tests for the Stage 27 backend. Hermetic: in-memory link store,
// injected clock, no network, no secrets. Run from server/ only:
// `npm test`. These tests must never import desktop or Tauri sources.

import { describe, expect, it } from "vitest";
import { entitlementForPlan, parsePlan } from "../src/entitlements.js";
import { createApp } from "../src/index.js";
import { createMemoryLinkStore } from "../src/store.js";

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
    if (url.includes("/rest/v1/keres_accounts") && !url.includes("select=")) {
      return new Response("[]", { status: 201 });
    }
    if (url.includes("/rest/v1/keres_accounts")) return Response.json([]);
    if (url.includes("/rest/v1/keres_entitlements")) return Response.json([]);
    return new Response("{}", { status: 200 });
  });
}

describe("entitlement matrix (ADR-031 D4)", () => {
  it("free carries the 5-profile cap and no premium flags", () => {
    expect(entitlementForPlan("free")).toEqual({
      plan: "free",
      planVersion: 1,
      profileCap: 5,
      syncEnabled: false,
      cliEnabled: false,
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

      const pending = await call(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`));
      expect((await pending.json()) as { status: string }).toEqual({ status: "pending" });

      // Email click: Supabase redirects to the callback with token_hash.
      const callback = await call(
        new Request(`https://backend/v1/auth/callback?link_id=${link.linkId}&token_hash=th_1&type=magiclink`),
      );
      expect(callback.status).toBe(200);
      expect(await callback.text()).toContain("signed in");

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
      const poll = await expired(new Request(`https://backend/v1/auth/poll?link_id=${link.linkId}`), {});
      expect(poll.status).toBe(410);
      expect((await poll.json()) as { code: string }).toMatchObject({ code: "AUTH_SESSION_INVALID" });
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
    const signature = Array.from(new Uint8Array(mac), (b) => b.toString(16).padStart(2, "0")).join("");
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
    expect(await version.json()).toMatchObject({ api: "v1", maxDevices: 5 });
  });
});
