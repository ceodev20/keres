// End-to-end trust-flow tests (ADR-040 device trust, D8: approval retired).
// Hermetic: configured env with a stubbed Supabase (in-memory fake tables),
// injected clock, no network, no secrets. Email proof is the trust root:
// every completing device goes active immediately. Revocation stays an
// explicit owner action that cuts refresh, and one account can never touch
// another's devices.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { createMemoryLinkStore } from "../src/store.js";

const NOW = 1_000_000;
const ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_ANON_KEY: "anon",
  SUPABASE_SERVICE_ROLE_KEY: "svc",
};

type Row = Record<string, unknown>;

function testWorld() {
  const accounts: Row[] = [{ id: "user_1" }];
  // Pro account on purpose: the whole point is that a pending device on a
  // Pro account still gets a Free-shaped lease.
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
  const devices: Row[] = [];
  const audit: Row[] = [];

  const eq = (url: string, key: string): string | null => {
    const params = new URL(url).searchParams;
    const raw = params.get(key);
    if (!raw) return null;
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
      if (url.endsWith("/auth/v1/otp")) return new Response("{}", { status: 200 });
      if (url.endsWith("/auth/v1/verify")) {
        return Response.json({
          access_token: "at_1",
          refresh_token: "rt_1",
          expires_in: 3600,
          user: { id: "user_1", email: "owner@example.test" },
        });
      }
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
          return Response.json(accounts.filter((r) => !id || r.id === id));
        }
        const body = await readBody();
        if (!accounts.some((r) => r.id === body.id)) accounts.push(body);
        return new Response("[]", { status: 201 });
      }
      if (url.includes("/rest/v1/keres_entitlements")) {
        if (method === "GET") {
          const id = eq(url, "account_id");
          return Response.json(entitlements.filter((r) => !id || r.account_id === id));
        }
        entitlements.push(await readBody());
        return new Response("[]", { status: 201 });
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
        audit.push(await readBody());
        return new Response("[]", { status: 201 });
      }
      return new Response("{}", { status: 200 });
    }) as typeof fetch;
    return () => {
      globalThis.fetch = original;
    };
  })();

  const app = createApp({ links: createMemoryLinkStore(), now: () => NOW });
  const call = (req: Request) => app(req, ENV);
  const auth = { authorization: "Bearer at_1" };

  /** Full magic-link flow for one device; returns the poll payload. */
  async function signInDevice(deviceId: string, client = "desktop") {
    const signIn = await call(
      new Request("https://backend/v1/auth/sign-in", {
        method: "POST",
        body: JSON.stringify({
          deviceId,
          email: "owner@example.test",
          name: `Machine ${deviceId}`,
          platform: "windows/x86_64",
          client,
        }),
      }),
    );
    expect(signIn.status).toBe(201);
    const { linkId } = (await signIn.json()) as { linkId: string };
    const complete = await call(
      new Request("https://backend/v1/auth/complete", {
        method: "POST",
        body: JSON.stringify({ link_id: linkId, access_token: "at_1", refresh_token: "rt_1" }),
      }),
    );
    expect((await complete.json()) as { ok: boolean }).toEqual({ ok: true });
    const poll = await call(new Request(`https://backend/v1/auth/poll?link_id=${linkId}`));
    return (await poll.json()) as {
      status: string;
      accountId: string;
      deviceId: string;
      deviceStatus: string;
      approvalRequired: boolean;
      entitlement: { plan: string; profileCap: number | null };
    };
  }

  return { call, auth, signInDevice, devices, audit, restore };
}

describe("device trust over HTTP (ADR-040 D8)", () => {
  it("every email-proofed device is active with full value — no approval queue", async () => {
    const world = testWorld();
    try {
      const owner = await world.signInDevice("dev_owner");
      expect(owner.deviceStatus).toBe("active");
      expect(owner.approvalRequired).toBe(false);
      expect(owner.entitlement.plan).toBe("pro");

      const second = await world.signInDevice("dev_second", "cli");
      expect(second.deviceStatus).toBe("active");
      expect(second.approvalRequired).toBe(false);
      expect(second.entitlement.plan).toBe("pro");
    } finally {
      world.restore();
    }
  });

  it("deny still revokes; revocation cuts refresh; cross-account stays forbidden", async () => {
    const world = testWorld();
    try {
      await world.signInDevice("dev_owner");
      await world.signInDevice("dev_second");

      const cross = await world.call(
        new Request("https://backend/v1/devices/approve", {
          method: "POST",
          headers: world.auth, // token belongs to user_1, not user_2
          body: JSON.stringify({
            accountId: "user_2",
            targetDeviceId: "dev_x",
            callerDeviceId: "dev_owner",
            approved: true,
          }),
        }),
      );
      expect(cross.status).toBe(403);

      const denied = await world.call(
        new Request("https://backend/v1/devices/approve", {
          method: "POST",
          headers: world.auth,
          body: JSON.stringify({
            accountId: "user_1",
            targetDeviceId: "dev_second",
            callerDeviceId: "dev_owner",
            approved: false,
          }),
        }),
      );
      expect(denied.status).toBe(200);

      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_second",
          }),
        }),
      );
      expect(refresh.status).toBe(401);
      expect(((await refresh.json()) as { code: string }).code).toBe("DEVICE_REVOKED");
    } finally {
      world.restore();
    }
  });

  it("unknown refresh devices register active (owner sees them in Devices); device_id is required", async () => {
    const world = testWorld();
    try {
      // A lifted refresh token still rotates only on its own standing: an
      // unknown machine registers active by email-proof trust, and the
      // owner sees it in the device list.
      await world.signInDevice("dev_owner");
      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({
            refreshToken: "rt_1",
            accountId: "user_1",
            deviceId: "dev_stranger",
          }),
        }),
      );
      expect(refresh.status).toBe(200);

      const list = await world.call(
        new Request("https://backend/v1/devices?account_id=user_1&this_device_id=dev_owner", {
          headers: world.auth,
        }),
      );
      expect(list.status).toBe(200);
      const body = (await list.json()) as {
        devices: Array<{ deviceId: string; status: string }>;
        alerts: string[];
      };
      expect(body.devices.map((d) => [d.deviceId, d.status])).toContainEqual([
        "dev_stranger",
        "active",
      ]);
      expect(Array.isArray(body.alerts)).toBe(true);

      const noDevice = await world.call(
        new Request("https://backend/v1/entitlements?account_id=user_1", { headers: world.auth }),
      );
      // Legacy builds omit device_id: lease without a standing check (never
      // strand an old build on a 400).
      expect(noDevice.status).toBe(200);
    } finally {
      world.restore();
    }
  });

  it("legacy refresh without device ids still rotates (unbound, never stranded)", async () => {
    const world = testWorld();
    try {
      const refresh = await world.call(
        new Request("https://backend/v1/auth/refresh", {
          method: "POST",
          body: JSON.stringify({ refreshToken: "rt_1" }),
        }),
      );
      expect(refresh.status).toBe(200);
      expect(((await refresh.json()) as { accessToken: string }).accessToken).toBe("at_2");
    } finally {
      world.restore();
    }
  });

  it("device upsert backfills the registry: every device active, never escalating", async () => {
    const world = testWorld();
    try {
      const report = (deviceId: string, client = "desktop") =>
        world.call(
          new Request("https://backend/v1/devices", {
            method: "POST",
            headers: { ...world.auth, "content-type": "application/json" },
            body: JSON.stringify({ deviceId, name: "Machine", platform: "os", client }),
          }),
        );
      const first = await report("dev_owner");
      expect(first.status).toBe(200);
      expect(((await first.json()) as { deviceStatus: string }).deviceStatus).toBe("active");
      const second = await report("dev_second", "cli");
      expect(((await second.json()) as { deviceStatus: string }).deviceStatus).toBe("active");
      // Re-reporting refreshes descriptors but keeps standing.
      const again = await report("dev_second", "cli");
      expect(((await again.json()) as { deviceStatus: string }).deviceStatus).toBe("active");
      // No session, no report.
      const anon = await world.call(
        new Request("https://backend/v1/devices", {
          method: "POST",
          body: JSON.stringify({ deviceId: "dev_x" }),
        }),
      );
      expect(anon.status).toBe(401);
    } finally {
      world.restore();
    }
  });

  it("completed polls count sign-ins and stamp presence on the device", async () => {
    const world = testWorld();
    try {
      await world.signInDevice("dev_owner");
      const list = await world.call(
        new Request("https://backend/v1/devices?account_id=user_1&this_device_id=dev_owner", {
          headers: { authorization: "Bearer at_1" },
        }),
      );
      expect(list.status).toBe(200);
      const body = (await list.json()) as {
        devices: Array<{ deviceId: string; signInCount: number; lastSeenMs: number }>;
      };
      // The fake has no sign_in_count column on old rows: missing reads as 0,
      // then this poll counted exactly one.
      expect(body.devices).toHaveLength(1);
      expect(body.devices[0].signInCount).toBe(1);
      expect(body.devices[0].lastSeenMs).toBe(NOW);
    } finally {
      world.restore();
    }
  });
});
