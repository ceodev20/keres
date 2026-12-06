import { describe, expect, it, vi } from "vitest";
import {
  discoverAiModels,
  providerIdFromLabel,
  autoAiKeyId,
  vaultCatalog,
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

  it("reports the vault catalog from env without exposing values", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => Response.json([])));
    const catalog = await vaultCatalog(ENV);
    const deepseek = catalog.find((entry) => entry.keyId === "DEEPSEEK_API_KEY");
    expect(deepseek?.configured).toBe(true);
    expect(deepseek && "value" in deepseek).toBe(false);
    vi.unstubAllGlobals();
  });
});
