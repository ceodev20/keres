import { describe, expect, it, vi } from "vitest";
import {
  discoverAiModels,
  providerIdFromLabel,
  autoAiKeyId,
  vaultCatalog,
  setAiRoute,
  testAiProviderTools,
} from "../src/admin-console.js";
import type { Env } from "../src/types.js";

const ENV = {
  SUPABASE_URL: "https://test.supabase.co",
  SUPABASE_SERVICE_ROLE_KEY: "service",
  DEEPSEEK_API_KEY: "sk-test",
} as Env;

describe("admin AI configuration", () => {
  it("generates stable provider ids and vault key ids from labels", () => {
    expect(providerIdFromLabel("OpenCode Go")).toBe("opencode_go");
    expect(autoAiKeyId("opencode_go")).toBe("AI_OPENCODE_GO_API_KEY");
  });

  it("discovers and normalizes OpenAI-compatible model lists", async () => {
    const provider = {
      provider_id: "test",
      label: "Test",
      kind: "openai_compatible",
      base_url: "https://provider.test/v1",
      model: "",
      api_key_ref: "DEEPSEEK_API_KEY",
      enabled: true,
      priority: 10,
      supports_zdr: false,
      timeout_ms: 1000,
      extra: {},
      last_test_ms: 0,
      last_test_status: "",
      available_models: [],
      models_fetched_at: 0,
      updated_at_ms: 0,
    };
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
        const url = String(input);
        if (url.includes("/keres_ai_providers?")) {
          return Response.json([provider]);
        }
        if (url.includes("/keres_secret_vault?")) {
          return Response.json([]);
        }
        if (init?.method === "PATCH") {
          return new Response(null, { status: 204 });
        }
        return Response.json([]);
      }),
    );
    const modelFetch = vi.fn(async () =>
      Response.json({ data: [{ id: "b-model" }, { id: "a-model" }, { id: "a-model" }] }),
    );
    const result = await discoverAiModels(ENV, "test", modelFetch as unknown as typeof fetch);
    expect(result.models.map((model) => model.id)).toEqual(["a-model", "b-model"]);
    vi.unstubAllGlobals();
  });

  it("rejects a pin when the provider key is missing", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
        const url = String(input);
        if (url.includes("/keres_ai_providers?")) {
          return Response.json([
            {
              provider_id: "pinned",
              label: "Pinned",
              kind: "openai_compatible",
              base_url: "https://provider.test/v1",
              model: "model",
              api_key_ref: "AI_PINNED_MISSING_KEY",
              enabled: true,
              priority: 10,
              supports_zdr: false,
              timeout_ms: 1000,
            },
          ]);
        }
        if (url.includes("/keres_secret_vault?")) return Response.json([]);
        if (init?.method === "PATCH" || init?.method === "POST") {
          return new Response(null, { status: 201 });
        }
        return Response.json([]);
      }),
    );
    await expect(setAiRoute(ENV, { mode: "pinned", providerId: "pinned" })).rejects.toThrow(
      /Save the provider API key/,
    );
    vi.unstubAllGlobals();
  });

  it("probes the managed provider's tool schemas without returning the key", async () => {
    const toolRequests: Array<{ tools?: unknown[] }> = [];
    vi.stubGlobal(
      "fetch",
      vi.fn(async (input: string | URL | Request, init?: RequestInit) => {
        const url = String(input);
        if (url.includes("/keres_ai_providers?")) {
          return Response.json([
            {
              provider_id: "probe",
              label: "Probe",
              kind: "openai_compatible",
              base_url: "https://probe.test/v1",
              model: "probe-model",
              api_key_ref: "DEEPSEEK_API_KEY",
              enabled: true,
              priority: 10,
              supports_zdr: false,
              timeout_ms: 1000,
              available_models: [],
            },
          ]);
        }
        if (url.includes("/keres_secret_vault?")) return Response.json([]);
        if (url.endsWith("/chat/completions")) {
          toolRequests.push(JSON.parse(String(init?.body ?? "{}")) as { tools?: unknown[] });
          return Response.json({ choices: [{ message: { content: "ok" } }] });
        }
        return Response.json([]);
      }),
    );
    const result = await testAiProviderTools(
      ENV,
      "probe",
      { baseUrl: "https://probe.test/v1" },
      vi.mocked(fetch),
    );
    expect(result.probes.map((probe) => probe.scenario)).toEqual([
      "simple",
      "oneOf_target",
      "flat_target",
      "tool_count_45",
    ]);
    expect(result.probes.every((probe) => probe.ok)).toBe(true);
    expect(toolRequests[3].tools).toHaveLength(45);
    expect(JSON.stringify(result)).not.toContain("sk-test");
    vi.unstubAllGlobals();
  });

  it("routes SMTP and lead sender settings through the admin catalog", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => Response.json([])),
    );
    const catalog = await vaultCatalog(ENV);
    for (const keyId of ["SMTP_HOST", "SMTP_PORT", "SMTP_USERNAME", "SMTP_PASSWORD", "SMTP_FROM"]) {
      const entry = catalog.find((item) => item.keyId === keyId);
      expect(entry?.group).toBe("Email");
    }
    vi.unstubAllGlobals();
  });

  it("reports the vault catalog from env without exposing values", async () => {
    vi.stubGlobal(
      "fetch",
      vi.fn(async () => Response.json([])),
    );
    const catalog = await vaultCatalog(ENV);
    const deepseek = catalog.find((entry) => entry.keyId === "DEEPSEEK_API_KEY");
    expect(deepseek?.configured).toBe(true);
    expect(deepseek && "value" in deepseek).toBe(false);
    vi.unstubAllGlobals();
  });
});
