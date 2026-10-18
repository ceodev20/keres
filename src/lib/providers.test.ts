import { describe, expect, it } from "vitest";

import { isProviderLive, preferredProvider } from "./providers";
import type { AdapterStatus } from "../types";

function status(overrides: Partial<AdapterStatus> = {}): AdapterStatus {
  return {
    providerId: "ollama_local",
    displayName: "Ollama",
    streaming: false,
    configured: false,
    models: [],
    selectedModel: null,
    error: null,
    ...overrides,
  };
}

describe("isProviderLive", () => {
  it("is live only when saved AND the last probe succeeded", () => {
    expect(isProviderLive(status({ configured: true }))).toBe(true);
  });

  it("is not live when a saved provider's probe failed (Ollama not running)", () => {
    expect(
      isProviderLive(status({ configured: true, error: "connection refused by localhost:11434" })),
    ).toBe(false);
  });

  it("is not live when nothing is saved", () => {
    expect(isProviderLive(status())).toBe(false);
    expect(isProviderLive(undefined)).toBe(false);
    expect(isProviderLive(null)).toBe(false);
  });
});

describe("preferredProvider", () => {
  it("picks a live provider over a saved-but-unreachable one", () => {
    const dead = status({ providerId: "ollama_local", configured: true, error: "refused" });
    const live = status({ providerId: "openai", configured: true });
    expect(preferredProvider([dead, live])).toBe(live);
  });

  it("falls back to a saved provider when nothing is live", () => {
    const dead = status({ configured: true, error: "refused" });
    expect(preferredProvider([dead])).toBe(dead);
  });

  it("returns null when nothing is saved", () => {
    expect(preferredProvider([status()])).toBeNull();
    expect(preferredProvider([])).toBeNull();
  });
});
