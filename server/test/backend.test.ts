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
      planVersion: 2,
      profileCap: 3,
      syncEnabled: false,
      cliEnabled: true,
      cloudEnabled: false,
      alwaysOnIncluded: 0,
      addonAlwaysOnQuantity: 0,
      alwaysOnSlots: 0,
    });
  });

  it("pro is unlimited with all flags and one Always-On slot", () => {
    expect(entitlementForPlan("pro").profileCap).toBeNull();
    expect(entitlementForPlan("pro").syncEnabled).toBe(true);
    expect(entitlementForPlan("pro").cloudEnabled).toBe(true);
    expect(entitlementForPlan("pro").alwaysOnSlots).toBe(1);
  });

  it("plus is paid-cloud without an included Always-On slot", () => {
    expect(entitlementForPlan("plus").cloudEnabled).toBe(true);
    expect(entitlementForPlan("plus").alwaysOnSlots).toBe(0);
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

