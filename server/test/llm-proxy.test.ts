// Authenticated LLM proxy tests (Stage 32F). Hermetic fetch + memory stores.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { MemoryTenancyStore } from "../src/tenancy/store.js";
import { MemoryCreditStore } from "../src/billing/credits.js";

const ENV = {
  DEEPSEEK_API_KEY: "ds-secret",
  DEEPSEEK_BASE_URL: "https://deepseek.test",
  OPENROUTER_API_KEY: "or-secret",
  OPENROUTER_BASE_URL: "https://openrouter.test/api/v1",
  CLOUD_CREDITS_ENFORCED: "1",
  ADMIN_API_KEY: "test-admin",
  KERES_LLM_MODEL: "deepseek-v4.1-flash",
};

function harness(fetchImpl: typeof fetch, plan: "free" | "plus" | "pro" = "pro") {
  const tenancy = new MemoryTenancyStore();
  const credits = new MemoryCreditStore();
  const app = createApp({
    tenancy,
    credits,
    tenancySession: async (req) => req.headers.get("x-account"),
    cloudSession: async (req) => req.headers.get("x-account"),
    cloudEntitlement: async () => ({
      plan,
      planVersion: 2,
      profileCap: plan === "free" ? 3 : null,
      syncEnabled: plan !== "free",
      cliEnabled: true,
      cloudEnabled: plan !== "free",
    }),
    llmFetch: fetchImpl,
    now: () => 2_000_000,
  });
  const call = (req: Request, env: Record<string, string> = ENV) => app(req, env);
  const as = (account: string) => ({ "x-account": account, "content-type": "application/json" });
  return { tenancy, credits, call, as };
}

async function seed(h: ReturnType<typeof harness>) {
  const created = await h.call(
    new Request("https://backend/v1/orgs", {
      method: "POST",
      headers: h.as("owner_1"),
      body: JSON.stringify({ name: "Agency" }),
    }),
  );
  const org = (await created.json()) as {
    org: { orgId: string };
    workspaces: Array<{ workspaceId: string }>;
  };
  return { orgId: org.org.orgId, workspaceId: org.workspaces[0].workspaceId };
}

async function topUp(h: ReturnType<typeof harness>, orgId: string, credits = 1_000) {
  const res = await h.call(
    new Request(`https://backend/v1/admin/orgs/${orgId}/credits/topup`, {
      method: "POST",
      headers: { ...h.as("owner_1"), "x-admin-key": "test-admin" },
      body: JSON.stringify({ credits, idempotencyKey: `pack:${orgId}` }),
    }),
  );
  expect(res.status).toBe(200);
}

function okResponse(model = "deepseek-v4.1-flash"): Response {
  return Response.json({
    model,
    choices: [{ message: { role: "assistant", content: "hello" } }],
    usage: {
      prompt_tokens: 100,
      completion_tokens: 20,
      prompt_tokens_details: { cached_tokens: 80 },
    },
  });
}

describe("managed LLM proxy", () => {
  it("uses DeepSeek by default and debits metered tokens", async () => {
    const calls: Array<{ url: string; auth: string }> = [];
    const h = harness((async (url: string | URL | Request, init?: RequestInit) => {
      calls.push({
        url: String(url),
        auth: String((init?.headers as Record<string, string> | undefined)?.authorization ?? ""),
      });
      return okResponse();
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId);

    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "hello" }],
          maxTokens: 100,
        }),
      }),
    );
    expect(res.status).toBe(200);
    const body = (await res.json()) as { provider: string; model: string };
    expect(body.provider).toBe("deepseek");
    expect(calls[0].url).toBe("https://deepseek.test/chat/completions");
    expect(calls[0].auth).toBe("Bearer ds-secret");

    const wallet = (await h.credits.getWallet(ids.orgId))!;
    expect(wallet.balanceCredits).toBeLessThan(1_000);
    expect(wallet.balanceCredits).toBeGreaterThan(0);
  });

  it("honors a ZDR workspace and never calls DeepSeek", async () => {
    const urls: string[] = [];
    let routedBody: Record<string, unknown> = {};
    const h = harness((async (url: string | URL | Request, init?: RequestInit) => {
      urls.push(String(url));
      routedBody = JSON.parse(String(init?.body ?? "{}")) as Record<string, unknown>;
      return okResponse("openrouter/model");
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId);
    const patch = await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}`, {
        method: "PATCH",
        headers: h.as("owner_1"),
        body: JSON.stringify({ settings: { llmRoutingMode: "zdr" } }),
      }),
    );
    expect(patch.status).toBe(200);

    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "hello" }],
        }),
      }),
    );
    expect(res.status).toBe(200);
    expect(urls).toHaveLength(1);
    expect(urls[0]).toContain("openrouter.test");
    expect(routedBody.provider).toEqual({ data_collection: "deny", allow_fallbacks: false });
  });

  it("uses the caller's BYOK key and does not debit tokens", async () => {
    let auth = "";
    const h = harness((async (_url: string | URL | Request, init?: RequestInit) => {
      auth = String((init?.headers as Record<string, string> | undefined)?.authorization ?? "");
      return okResponse("user-model");
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId, 100);

    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          mode: "byok",
          byok: { apiKey: "user-key", baseUrl: "https://user.test/v1", model: "user-model" },
          messages: [{ role: "user", content: "hello" }],
        }),
      }),
    );
    expect(res.status).toBe(200);
    expect(auth).toBe("Bearer user-key");
    expect((await h.credits.getWallet(ids.orgId))!.balanceCredits).toBe(100);
  });

  it("preserves assistant tool calls and tool results", async () => {
    let routedBody: Record<string, unknown> = {};
    const h = harness((async (_url: string | URL | Request, init?: RequestInit) => {
      routedBody = JSON.parse(String(init?.body ?? "{}")) as Record<string, unknown>;
      return okResponse();
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId);

    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [
            { role: "user", content: "check the site" },
            {
              role: "assistant",
              content: "",
              tool_calls: [
                {
                  id: "call_1",
                  type: "function",
                  function: { name: "navigate", arguments: '{"url":"https://example.com"}' },
                },
              ],
            },
            { role: "tool", tool_call_id: "call_1", content: '{"ok":true}' },
          ],
        }),
      }),
    );
    expect(res.status).toBe(200);
    const messages = routedBody.messages as Array<Record<string, unknown>>;
    expect(messages[1].tool_calls).toEqual([
      {
        id: "call_1",
        type: "function",
        function: { name: "navigate", arguments: '{"url":"https://example.com"}' },
      },
    ]);
    expect(messages[2].tool_call_id).toBe("call_1");
  });

  it("normalizes empty tool results and drops orphan tool messages", async () => {
    let routedBody: Record<string, unknown> = {};
    const h = harness((async (_url: string | URL | Request, init?: RequestInit) => {
      routedBody = JSON.parse(String(init?.body ?? "{}")) as Record<string, unknown>;
      return okResponse();
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId);
    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [
            { role: "user", content: "check the site" },
            {
              role: "assistant",
              content: "",
              tool_calls: [
                {
                  id: "call_1",
                  type: "function",
                  function: { name: "navigate", arguments: '{"url":"https://example.com"}' },
                },
              ],
            },
            { role: "tool", tool_call_id: "call_1", content: "" },
            { role: "tool", tool_call_id: "orphan", content: "ignored" },
          ],
        }),
      }),
    );
    expect(res.status).toBe(200);
    const messages = routedBody.messages as Array<Record<string, unknown>>;
    expect(messages).toHaveLength(3);
    expect(messages[2]).toMatchObject({
      role: "tool",
      tool_call_id: "call_1",
      content: "(no output)",
    });
  });

  it("denies a workspace the caller cannot access", async () => {
    const h = harness((async () => okResponse()) as typeof fetch);
    const ids = await seed(h);
    const denied = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("outsider"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "hello" }],
        }),
      }),
    );
    expect(denied.status).toBe(403);
  });
});

describe("LLM streaming and workspace budgets", () => {
  it("streams SSE and meters the final usage chunk", async () => {
    const encoder = new TextEncoder();
    const h = harness((async () => {
      const stream = new ReadableStream<Uint8Array>({
        start(controller) {
          controller.enqueue(
            encoder.encode(
              'data: {"choices":[{"delta":{"content":"hel"}}]}\n\n' +
                'data: {"choices":[],"usage":{"prompt_tokens":100,"completion_tokens":20,"prompt_tokens_details":{"cached_tokens":80}}}\n\n' +
                "data: [DONE]\n\n",
            ),
          );
          controller.close();
        },
      });
      return new Response(stream, {
        status: 200,
        headers: { "content-type": "text/event-stream" },
      });
    }) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId);
    const res = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "hello" }],
          stream: true,
        }),
      }),
    );
    expect(res.status).toBe(200);
    expect(res.headers.get("content-type")).toContain("text/event-stream");
    const text = await res.text();
    expect(text).toContain('"content":"hel"');
    const wallet = (await h.credits.getWallet(ids.orgId))!;
    expect(wallet.balanceCredits).toBeLessThan(1_000);
  });

  it("blocks a workspace that has reached its budget", async () => {
    const h = harness((async () => okResponse()) as typeof fetch);
    const ids = await seed(h);
    await topUp(h, ids.orgId, 100);
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceId}`, {
        method: "PATCH",
        headers: h.as("owner_1"),
        body: JSON.stringify({ settings: { creditBudget: 1 } }),
      }),
    );
    const first = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "hello" }],
        }),
      }),
    );
    expect(first.status).toBe(200);
    const second = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({
          workspaceId: ids.workspaceId,
          messages: [{ role: "user", content: "again" }],
        }),
      }),
    );
    expect(second.status).toBe(402);
  });

  it("gives a Free account 2,000 AI credits, install-bound", async () => {
    let providerCalls = 0;
    const h = harness(
      (async () => {
        providerCalls += 1;
        return okResponse();
      }) as typeof fetch,
      "free",
    );
    const ids = await seed(h);
    const body = (installId?: string) =>
      JSON.stringify({
        workspaceId: ids.workspaceId,
        ...(installId ? { installId } : {}),
        messages: [{ role: "user", content: "hello" }],
        maxTokens: 100,
      });

    const missingInstall = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: body(),
      }),
    );
    expect(missingInstall.status).toBe(402);
    expect(providerCalls).toBe(0);

    const first = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_1"),
        body: body("install_free_1"),
      }),
    );
    expect(first.status).toBe(200);
    expect(providerCalls).toBe(1);
    const lots = await h.credits.listLots(ids.orgId);
    const free = lots.find((lot) => lot.sourceKind === "free_ai");
    expect(free?.creditsTotal).toBe(2_000);
    expect(free?.restrictedTo).toBe("ai");
    expect(free?.creditsRemaining ?? 0).toBeLessThan(2_000);

    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: h.as("owner_2"),
        body: JSON.stringify({ name: "Second" }),
      }),
    );
    const secondOrg = (await created.json()) as {
      workspaces: Array<{ workspaceId: string }>;
    };
    const reusedInstall = await h.call(
      new Request("https://backend/v1/llm/chat", {
        method: "POST",
        headers: h.as("owner_2"),
        body: JSON.stringify({
          workspaceId: secondOrg.workspaces[0].workspaceId,
          installId: "install_free_1",
          messages: [{ role: "user", content: "hello" }],
          maxTokens: 100,
        }),
      }),
    );
    expect(reusedInstall.status).toBe(402);
    expect(providerCalls).toBe(1);
  });
});
