import { describe, expect, it } from "vitest";

import { SupabaseDeviceRegistry } from "../src/supabase.js";
import type { Env } from "../src/types.js";

// One lifecycle event per device per account (operator requirement, Oct-12):
// the first registration audits `device.auto_approved` exactly once,
// re-reports stay silent, and a failed insert audits nothing (the logged
// error is the signal — a phantom row plus an audit used to masquerade as
// a healthy registration while no row persisted).

const NOW = 1_760_000_000_000;

type Row = Record<string, unknown>;

function env(): Env {
  return {
    SUPABASE_URL: "https://test.supabase.co",
    SUPABASE_SERVICE_ROLE_KEY: "service-key",
  } as Env;
}

function deviceRow(deviceId: string, registeredAtMs: number): Row {
  return {
    device_id: deviceId,
    account_id: "acct_1",
    name: "machine",
    platform: "windows",
    registered_at_ms: registeredAtMs,
    last_seen_ms: registeredAtMs,
    revoked: false,
    status: "active",
    approved_by_device: deviceId,
    client: "desktop",
    last_country: "",
    app_version: "1.0",
    sign_in_count: 0,
  };
}

/** Stateful PostgREST fake: devices table + audit capture + insert switch. */
function stubPostgrest(options: { insertOk: boolean }) {
  const devices: Row[] = [];
  const audits: Row[] = [];
  const original = globalThis.fetch;
  globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
    const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
    const method = (init?.method ?? "GET").toUpperCase();
    const path = new URL(url).pathname;
    if (path.includes("keres_security_audit") && method === "POST") {
      audits.push(JSON.parse(String(init?.body ?? "{}")) as Row);
      return Response.json([{}], { status: 201 });
    }
    if (path.includes("keres_devices")) {
      if (method === "GET") {
        const params = new URL(url).searchParams;
        const id = params.get("device_id");
        const idValue = id?.startsWith("eq.") ? decodeURIComponent(id.slice(3)) : null;
        return Response.json(
          devices.filter((row) => idValue === null || row.device_id === idValue),
        );
      }
      if (method === "POST") {
        if (!options.insertOk) return new Response("column missing", { status: 400 });
        const body = JSON.parse(String(init?.body ?? "{}")) as Row;
        if (!devices.some((row) => row.device_id === body.device_id)) devices.push(body);
        return Response.json([body], { status: 201 });
      }
      if (method === "PATCH") return Response.json([{}]);
    }
    return new Response("{}", { status: 200 });
  }) as typeof fetch;
  return {
    devices,
    audits,
    restore: () => {
      globalThis.fetch = original;
    },
  };
}

const input = {
  deviceId: "dev_1",
  name: "m",
  platform: "p",
  client: "desktop",
  appVersion: "1",
  installId: "",
};

describe("supabase device registration audit discipline", () => {
  it("audits exactly once across repeated registrations", async () => {
    const stub = stubPostgrest({ insertOk: true });
    try {
      const registry = new SupabaseDeviceRegistry(env());
      const first = await registry.register("acct_1", input, NOW);
      expect(first.status).toBe("active");
      expect(stub.audits.map((a) => a.event)).toEqual(["device.auto_approved"]);
      // Re-report seconds later (the heartbeat/sync cadence): silent.
      await registry.register("acct_1", input, NOW + 15_000);
      await registry.register("acct_1", input, NOW + 30_000);
      expect(stub.audits).toHaveLength(1);
      expect(stub.devices).toHaveLength(1);
    } finally {
      stub.restore();
    }
  });

  it("a stale re-registration after months stays silent", async () => {
    const stub = stubPostgrest({ insertOk: true });
    try {
      stub.devices.push(deviceRow("dev_1", NOW - 90 * 24 * 3600_000));
      const registry = new SupabaseDeviceRegistry(env());
      await registry.register("acct_1", input, NOW);
      expect(stub.audits).toHaveLength(0);
    } finally {
      stub.restore();
    }
  });

  it("a failed insert audits nothing and throws nothing", async () => {
    const stub = stubPostgrest({ insertOk: false });
    const errors: unknown[] = [];
    const originalError = console.error;
    console.error = (...args: unknown[]) => {
      errors.push(args);
    };
    try {
      const registry = new SupabaseDeviceRegistry(env());
      const row = await registry.register("acct_1", input, NOW);
      expect(row.deviceId).toBe("dev_1");
      expect(stub.audits).toHaveLength(0);
      expect(stub.devices).toHaveLength(0);
      expect(errors.length).toBeGreaterThan(0);
    } finally {
      console.error = originalError;
      stub.restore();
    }
  });
});
