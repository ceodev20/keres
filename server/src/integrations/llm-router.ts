// Managed LLM routing (Stage 32F, ADR-081/084 product boundary).
//
// Default: Official DeepSeek API. Automatic failover: OpenRouter. Workspaces
// that require US/EU zero-data-retention can select `zdr`, which routes only
// through OpenRouter with data collection denied. BYOK never uses a server
// key and is charged compute-only in the credit ledger.
//
// No secret is logged or returned. Provider errors are normalized.

import type { Env } from "../types.js";

export type LlmRouteMode = "managed" | "zdr" | "byok";
export type LlmProviderId = "deepseek" | "openrouter" | "byok" | "custom";

export interface LlmMessage {
  role: "system" | "user" | "assistant" | "tool";
  content: string;
  tool_call_id?: string;
}

export interface LlmTool {
  type: "function";
  function: {
    name: string;
    description?: string;
    parameters: Record<string, unknown>;
  };
}

export interface LlmChatRequest {
  mode: LlmRouteMode;
  messages: LlmMessage[];
  tools?: LlmTool[];
  temperature?: number;
  maxTokens?: number;
  /** Stream provider SSE chunks instead of buffering JSON. */
  stream?: boolean;
  /** BYOK credentials; never persisted by the control plane. */
  byok?: { apiKey: string; baseUrl?: string; model?: string };
  /** Stable id for usage reconciliation. */
  requestId?: string;
}

export interface LlmChatResult {
  provider: LlmProviderId;
  model: string;
  status: number;
  /** Raw provider JSON; callers read usage counts and content. */
  body: unknown;
}

export class LlmRouteError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
    readonly attempts: number,
  ) {
    super(message);
  }
}

interface ProviderAttempt {
  provider: LlmProviderId;
  url: string;
  headers: Record<string, string>;
  body: Record<string, unknown>;
}

const DEEPSEEK_BASE = "https://api.deepseek.com";
const OPENROUTER_BASE = "https://openrouter.ai/api/v1";
const DEFAULT_MODEL = "deepseek-v4.1-flash";

function trimBase(value: string): string {
  return value.trim().replace(/\/$/, "");
}

/**
 * Builds the ordered attempt list. `managed` prefers DeepSeek and fails over
 * to OpenRouter; `zdr` never uses DeepSeek; `byok` uses only the caller key.
 */
export interface ManagedProviderConfig {
  id: string;
  label: string;
  baseUrl: string;
  model: string;
  apiKey: string;
  supportsZdr: boolean;
  timeoutMs: number;
}

export function routeAttempts(
  env: Env,
  request: LlmChatRequest,
  managed?: ManagedProviderConfig[],
): ProviderAttempt[] {
  const model = env.KERES_LLM_MODEL?.trim() || DEFAULT_MODEL;
  const common = {
    model,
    messages: request.messages,
    ...(request.tools && request.tools.length > 0 ? { tools: request.tools } : {}),
    ...(Number.isFinite(request.temperature) ? { temperature: request.temperature } : {}),
    ...(Number.isFinite(request.maxTokens) ? { max_tokens: request.maxTokens } : {}),
    stream: request.stream === true,
    ...(request.stream ? { stream_options: { include_usage: true } } : {}),
  };
  if (request.mode !== "byok" && managed && managed.length > 0) {
    const attempts: ProviderAttempt[] = [];
    for (const provider of managed) {
      if (request.mode === "zdr" && !provider.supportsZdr) continue;
      attempts.push({
        provider: provider.id === "deepseek" || provider.id === "openrouter" ? provider.id : "custom",
        url: `${trimBase(provider.baseUrl)}/chat/completions`,
        headers: {
          authorization: `Bearer ${provider.apiKey}`,
          "content-type": "application/json",
          ...(provider.id === "openrouter"
            ? {
                "HTTP-Referer": env.KERES_PUBLIC_SITE ?? "https://keresruntime.com",
                "X-Title": "Keres",
              }
            : {}),
          ...(provider.baseUrl.includes("opencode.ai")
            ? { "x-opencode-session": request.requestId ?? `keres-${provider.id}` }
            : {}),
        },
        body: {
          ...common,
          model: provider.model?.trim() || common.model,
          ...(provider.id === "openrouter"
            ? {
                provider:
                  request.mode === "zdr"
                    ? { data_collection: "deny", allow_fallbacks: false }
                    : { data_collection: "deny" },
              }
            : {}),
        },
      });
    }
    if (attempts.length > 0) return attempts;
  }

  if (request.mode === "byok") {
    const key = request.byok?.apiKey?.trim() ?? "";
    if (!key) throw new LlmRouteError("LLM_BYOK_REQUIRED", "A provider key is required.", 400, 0);
    return [
      {
        provider: "byok",
        url: `${trimBase(request.byok?.baseUrl ?? DEEPSEEK_BASE)}/chat/completions`,
        headers: {
          authorization: `Bearer ${key}`,
          "content-type": "application/json",
        },
        body: { ...common, model: request.byok?.model?.trim() || model },
      },
    ];
  }

  const attempts: ProviderAttempt[] = [];
  const deepseekKey = env.DEEPSEEK_API_KEY?.trim() ?? "";
  if (request.mode === "managed" && deepseekKey) {
    attempts.push({
      provider: "deepseek",
      url: `${trimBase(env.DEEPSEEK_BASE_URL ?? DEEPSEEK_BASE)}/chat/completions`,
      headers: {
        authorization: `Bearer ${deepseekKey}`,
        "content-type": "application/json",
      },
      body: { ...common, model: env.DEEPSEEK_MODEL?.trim() || model },
    });
  }
  const openrouterKey = env.OPENROUTER_API_KEY?.trim() ?? "";
  if (openrouterKey) {
    attempts.push({
      provider: "openrouter",
      url: `${trimBase(env.OPENROUTER_BASE_URL ?? OPENROUTER_BASE)}/chat/completions`,
      headers: {
        authorization: `Bearer ${openrouterKey}`,
        "content-type": "application/json",
        "HTTP-Referer": env.KERES_PUBLIC_SITE ?? "https://keresruntime.com",
        "X-Title": "Keres",
      },
      body: {
        ...common,
        provider:
          request.mode === "zdr"
            ? { data_collection: "deny", allow_fallbacks: false }
            : { data_collection: "deny" },
      },
    });
  }
  if (attempts.length === 0) {
    throw new LlmRouteError(
      "LLM_NOT_CONFIGURED",
      "No managed LLM provider is configured.",
      503,
      0,
    );
  }
  return attempts;
}

const RETRYABLE = new Set([402, 403, 408, 425, 429, 500, 502, 503, 504]);

/**
 * Executes a chat completion with failover. Only provider status and a
 * normalized message leave this function; authorization headers never do.
 */
export async function chatCompletion(
  env: Env,
  request: LlmChatRequest,
  fetchImpl: typeof fetch = fetch,
  managed?: ManagedProviderConfig[],
): Promise<LlmChatResult> {
  const attempts = routeAttempts(env, request, managed);
  let lastStatus = 0;
  let lastCode = "LLM_UNAVAILABLE";
  for (const attempt of attempts) {
    let response: Response;
    try {
      response = await fetchImpl(attempt.url, {
        method: "POST",
        headers: attempt.headers,
        body: JSON.stringify(attempt.body),
      });
    } catch {
      lastStatus = 0;
      lastCode = "LLM_NETWORK";
      continue;
    }
    if (!response.ok) {
      lastStatus = response.status;
      lastCode = response.status === 401 || response.status === 403 ? "LLM_AUTH" : "LLM_PROVIDER";
      if (RETRYABLE.has(response.status) || response.status === 401 || response.status === 403) {
        continue;
      }
      throw new LlmRouteError(lastCode, "The model provider rejected the request.", response.status, 1);
    }
    let body: unknown = null;
    try {
      body = await response.json();
    } catch {
      body = null;
    }
    return {
      provider: attempt.provider,
      model: String((body as { model?: unknown } | null)?.model ?? attempt.body.model),
      status: response.status,
      body,
    };
  }
  throw new LlmRouteError(
    lastCode,
    lastStatus > 0 ? "The model provider is unavailable." : "Could not reach the model provider.",
    lastStatus || 503,
    attempts.length,
  );
}

/** Streams provider SSE. Failover happens before the first byte only. */
export async function streamCompletion(
  env: Env,
  request: LlmChatRequest,
  fetchImpl: typeof fetch = fetch,
  managed?: ManagedProviderConfig[],
): Promise<{ provider: LlmProviderId; model: string; response: Response }> {
  const attempts = routeAttempts(env, { ...request, stream: true }, managed);
  let lastStatus = 0;
  let lastCode = "LLM_UNAVAILABLE";
  for (const attempt of attempts) {
    let response: Response;
    try {
      response = await fetchImpl(attempt.url, {
        method: "POST",
        headers: { ...attempt.headers, accept: "text/event-stream" },
        body: JSON.stringify({ ...attempt.body, stream: true }),
      });
    } catch {
      lastStatus = 0;
      lastCode = "LLM_NETWORK";
      continue;
    }
    if (!response.ok || !response.body) {
      lastStatus = response.status;
      lastCode = response.status === 401 || response.status === 403 ? "LLM_AUTH" : "LLM_PROVIDER";
      continue;
    }
    return {
      provider: attempt.provider,
      model: String(attempt.body.model),
      response,
    };
  }
  throw new LlmRouteError(
    lastCode,
    lastStatus > 0 ? "The model provider is unavailable." : "Could not reach the model provider.",
    lastStatus || 503,
    attempts.length,
  );
}

/** Reads token usage from an OpenAI-compatible response for the ledger. */
export function usageFromResponse(body: unknown): {
  input: number;
  cached: number;
  output: number;
} {
  const usage = (body as { usage?: Record<string, unknown> } | null)?.usage ?? {};
  const details = (usage.prompt_tokens_details ?? {}) as Record<string, unknown>;
  const input = Number(usage.prompt_tokens) || 0;
  const cached = Number(details.cached_tokens) || Number(usage.prompt_cache_hit_tokens) || 0;
  const output = Number(usage.completion_tokens) || 0;
  return { input: Math.max(0, input), cached: Math.max(0, cached), output: Math.max(0, output) };
}
