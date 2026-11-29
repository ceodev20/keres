// Managed integrations proxy (ADR-072). Hermetic: fake Composio transport,
// injected entitlement, no network, no key material in responses.

import { describe, expect, it, vi } from "vitest";
import { createApp } from "../src/index.js";

function harness(opts?: { plan?: "free" | "pro"; accounts?: string[]; account?: string }) {
  const calls: Array<{ url: string; init?: RequestInit }> = [];
  const accounts = opts?.accounts ?? ["ca_owned"];
  const fetchImpl = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    calls.push({ url, init });
    if (url.includes("/auth_configs") && (!init || !init.method || init.method === "GET")) {
      return new Response(
        JSON.stringify({ items: [{ id: "ac_gmail", toolkit: { slug: "gmail" } }] }),
        {
          status: 200,
          headers: { "content-type": "application/json" },
        },
      );
    }
    if (url.includes("/connected_accounts?") && (!init || !init.method || init.method === "GET")) {
      return new Response(JSON.stringify({ items: accounts.map((id) => ({ id })) }), {
        status: 200,
        headers: { "content-type": "application/json" },
      });
    }
    return new Response(JSON.stringify({ ok: true }), {
      status: 200,
      headers: { "content-type": "application/json" },
    });
  });
  const app = createApp({
    cloudSession: async () => opts?.account ?? "acct_integration",
    cloudEntitlement: async () => ({
      plan: opts?.plan ?? "pro",
      planVersion: 1,
      profileCap: null,
      syncEnabled: true,
      cliEnabled: true,
      cloudEnabled: true,
    }),
    integrationsFetch: fetchImpl as unknown as typeof fetch,
  });
  const call = (req: Request) => app(req, { COMPOSIO_API_KEY: "ak_test_key" });
  return { calls, fetchImpl, call };
}

function auth(extra?: Record<string, string>): Record<string, string> {
  return {
    authorization: "Bearer session",
    "content-type": "application/json",
    ...(extra ?? {}),
  };
}

function proxy(method: string, path: string, body?: unknown): Request {
  return new Request("https://backend/v1/integrations/call", {
    method: "POST",
    headers: auth(),
    body: JSON.stringify({ method, path, body }),
  });
}

describe("managed integrations proxy", () => {
  it("reports managed status for a signed-in account", async () => {
    const h = harness();
    const res = await h.call(
      new Request("https://backend/v1/integrations/status", { headers: auth() }),
    );
    expect(res.status).toBe(200);
    const body = (await res.json()) as { configured: boolean; mode: string };
    expect(body.configured).toBe(true);
    expect(body.mode).toBe("managed");
  });

  it("forces the per-account namespace on account listing", async () => {
    const h = harness();
    const res = await h.call(proxy("GET", "/connected_accounts?user_ids=someone_else"));
    expect(res.status).toBe(200);
    const upstream = h.calls.at(-1);
    expect(upstream?.url).toContain("/connected_accounts?user_ids=keres-acct_integration");
    expect(upstream?.url).not.toContain("someone_else");
  });

  it("ignores a client-supplied user_id on executions", async () => {
    const h = harness();
    const res = await h.call(
      proxy("POST", "/tools/execute/SLACK_SEND_MESSAGE", {
        arguments: { channel: "#ops" },
        user_id: "another_user",
      }),
    );
    expect(res.status).toBe(200);
    const init = h.calls.at(-1)?.init;
    const sent = JSON.parse(String(init?.body)) as { user_id: string };
    expect(sent.user_id).toBe("keres-acct_integration");
  });

  it("rejects paths outside the allowlist", async () => {
    const h = harness();
    const res = await h.call(proxy("DELETE", "/auth_configs/all"));
    expect(res.status).toBe(403);
    expect(h.calls).toHaveLength(0);
  });

  it("refuses to touch a connection owned by another namespace", async () => {
    const h = harness({ accounts: ["ca_owned"] });
    const res = await h.call(proxy("DELETE", "/connected_accounts/ca_someone_else"));
    expect(res.status).toBe(404);
    const methods = h.calls.map((entry) => entry.init?.method ?? "GET");
    expect(methods.every((method) => method === "GET")).toBe(true);
  });

  it("meters Free executions and stops at the monthly allowance", async () => {
    const h = harness({ plan: "free", account: "acct_quota_test" });
    // The harness account id is fixed; use a probe to learn the quota path
    // and rely on the in-memory ledger shared by this isolate.
    for (let index = 0; index < 10; index += 1) {
      const res = await h.call(proxy("POST", "/tools/execute/TOOL_X", { arguments: {} }));
      expect(res.status).toBe(200);
    }
    const blocked = await h.call(proxy("POST", "/tools/execute/TOOL_X", { arguments: {} }));
    expect(blocked.status).toBe(402);
    const body = (await blocked.json()) as { code: string };
    expect(body.code).toBe("INTEGRATION_QUOTA_EXHAUSTED");
  });
});

describe("managed integration services", () => {
  it("forwards auth-config listing so platform services appear automatically", async () => {
    const h = harness();
    const res = await h.call(proxy("GET", "/auth_configs?limit=100"));
    expect(res.status).toBe(200);
    const body = (await res.json()) as { items?: unknown[] };
    expect(body.items).toHaveLength(1);
    expect(h.calls.at(-1)?.url).toContain("/auth_configs?limit=100");
  });
});
