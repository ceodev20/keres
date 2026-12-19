// Managed LLM routing tests (Stage 32F). Hermetic fetch, no network.

import { describe, expect, it } from "vitest";
import {
  LlmRouteError,
  chatCompletion,
  routeAttempts,
  usageFromResponse,
} from "../src/integrations/llm-router.js";
import type { Env } from "../src/types.js";

const ENV: Env = {
  DEEPSEEK_API_KEY: "ds-secret",
  DEEPSEEK_BASE_URL: "https://deepseek.test",
  OPENROUTER_API_KEY: "or-secret",
  OPENROUTER_BASE_URL: "https://openrouter.test/api/v1",
  KERES_LLM_MODEL: "deepseek-v4.1-flash",
};

function json(status: number, body: unknown): Response {
  return Response.json(body, { status });
}

describe("route selection", () => {
  it("prefers the official DeepSeek API and keeps OpenRouter as failover", () => {
    const attempts = routeAttempts(ENV, {
      mode: "managed",
      messages: [{ role: "user", content: "hi" }],
    });
    expect(attempts.map((attempt) => attempt.provider)).toEqual(["deepseek", "openrouter"]);
    expect(attempts[0].url).toBe("https://deepseek.test/chat/completions");
  });

  it("routes ZDR workspaces only through OpenRouter with collection denied", () => {
    const attempts = routeAttempts(ENV, {
      mode: "zdr",
      messages: [{ role: "user", content: "hi" }],
    });
    expect(attempts).toHaveLength(1);
    expect(attempts[0].provider).toBe("openrouter");
    expect(attempts[0].body.provider).toEqual({
      data_collection: "deny",
      allow_fallbacks: false,
    });
  });

  it("uses only the caller key for BYOK", () => {
    const attempts = routeAttempts(ENV, {
      mode: "byok",
      byok: { apiKey: "user-key", baseUrl: "https://custom.test/v1", model: "custom-model" },
      messages: [{ role: "user", content: "hi" }],
    });
    expect(attempts).toHaveLength(1);
    expect(attempts[0].provider).toBe("byok");
    expect(attempts[0].url).toBe("https://custom.test/v1/chat/completions");
    expect(attempts[0].headers.authorization).toBe("Bearer user-key");
    expect(attempts[0].body.model).toBe("custom-model");
  });

  it("requires a BYOK key and reports missing managed configuration", () => {
    expect(() =>
      routeAttempts(ENV, { mode: "byok", messages: [] }),
    ).toThrowError(LlmRouteError);
    expect(() =>
      routeAttempts({}, { mode: "managed", messages: [] }),
    ).toThrowError(/No managed LLM provider/);
  });
});

describe("chat completion failover", () => {
  it("falls back to OpenRouter on a retryable failure", async () => {
    const calls: string[] = [];
    const result = await chatCompletion(
      ENV,
      { mode: "managed", messages: [{ role: "user", content: "hello" }] },
      (async (url: string | URL | Request) => {
        calls.push(String(url));
        if (calls.length === 1) return json(503, { error: { message: "down" } });
        return json(200, { model: "fallback-model", usage: { prompt_tokens: 10, completion_tokens: 5 } });
      }) as typeof fetch,
    );
    expect(calls).toHaveLength(2);
    expect(result.provider).toBe("openrouter");
    expect((result.body as { model: string }).model).toBe("fallback-model");
  });

  it("does not retry an invalid request", async () => {
    let calls = 0;
    await expect(
      chatCompletion(
        ENV,
        { mode: "managed", messages: [] },
        (async () => {
          calls += 1;
          return json(400, { error: { message: "bad" } });
        }) as typeof fetch,
      ),
    ).rejects.toMatchObject({ code: "LLM_PROVIDER", status: 400 });
    expect(calls).toBe(1);
  });

  it("carries managed provider timeout configuration into attempts", () => {
    const attempts = routeAttempts(
      ENV,
      { mode: "managed", messages: [{ role: "user", content: "hi" }] },
      [
        {
          id: "custom",
          label: "Custom",
          baseUrl: "https://custom.test/v1",
          model: "custom-model",
          apiKey: "key",
          supportsZdr: true,
          timeoutMs: 120_000,
        },
      ],
    );
    expect(attempts).toHaveLength(1);
    expect(attempts[0].timeoutMs).toBe(120_000);
  });

  it("fails over on provider timeouts and returns a clean 504 when exhausted", async () => {
    let calls = 0;
    await expect(
      chatCompletion(
        ENV,
        { mode: "managed", messages: [{ role: "user", content: "hello" }] },
        (async () => {
          calls += 1;
          const error = new Error("timed out");
          error.name = "TimeoutError";
          throw error;
        }) as typeof fetch,
        undefined,
        { budgetMs: 60_000 },
      ),
    ).rejects.toMatchObject({ code: "LLM_TIMEOUT", status: 504 });
    expect(calls).toBe(2);
  });

  it("stops failover when the overall request budget is exhausted", async () => {
    let calls = 0;
    let now = 0;
    await expect(
      chatCompletion(
        ENV,
        { mode: "managed", messages: [{ role: "user", content: "hello" }] },
        (async () => {
          calls += 1;
          now += 80_000;
          const error = new Error("timed out");
          error.name = "TimeoutError";
          throw error;
        }) as typeof fetch,
        undefined,
        { budgetMs: 80_000, now: () => now },
      ),
    ).rejects.toMatchObject({ code: "LLM_TIMEOUT", status: 504 });
    expect(calls).toBe(1);
  });

  it("normalizes exhaustion without leaking keys", async () => {
    try {
      await chatCompletion(
        ENV,
        { mode: "managed", messages: [] },
        (async () => json(503, {})) as typeof fetch,
      );
      throw new Error("expected failure");
    } catch (error) {
      const route = error as LlmRouteError;
      expect(route.code).toBe("LLM_PROVIDER");
      expect(route.attempts).toBe(2);
      expect(route.message).not.toContain("ds-secret");
      expect(route.message).not.toContain("or-secret");
    }
  });
});

describe("usage receipts", () => {
  it("reads cached prompt tokens from either provider shape", () => {
    expect(
      usageFromResponse({
        usage: {
          prompt_tokens: 100,
          completion_tokens: 20,
          prompt_tokens_details: { cached_tokens: 80 },
        },
      }),
    ).toEqual({ input: 100, cached: 80, output: 20 });
    expect(
      usageFromResponse({
        usage: { prompt_tokens: 50, prompt_cache_hit_tokens: 40, completion_tokens: 10 },
      }),
    ).toEqual({ input: 50, cached: 40, output: 10 });
  });
});
