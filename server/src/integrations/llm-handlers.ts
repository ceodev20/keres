// Authenticated managed LLM proxy (Stage 32F). Workspace-scoped; server keys
// never reach the caller. BYOK bypasses server keys and ledger token charges.

import {
  chatCompletion,
  streamCompletion,
  usageFromResponse,
  type ManagedProviderConfig,
  type LlmMessage,
  type LlmRouteMode,
  type LlmTool,
} from "./llm-router.js";
import { CreditService } from "../billing/credits.js";
import { fail, json } from "../security.js";
import type { Env } from "../types.js";
import { TenancyError, TenancyService } from "../tenancy/service.js";
import type { TenancyStore } from "../tenancy/store.js";

export interface LlmGatewayDeps {
  tenancyFor: (env: Env) => TenancyStore;
  creditServiceFor: (env: Env) => CreditService;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  fetchImpl?: typeof fetch;
  managedProviders?: (env: Env) => Promise<ManagedProviderConfig[]>;
  now?: () => number;
}

async function readJson(req: Request): Promise<Record<string, unknown>> {
  try {
    return (await req.json()) as Record<string, unknown>;
  } catch {
    return {};
  }
}

function messagesOf(value: unknown): LlmMessage[] | null {
  if (!Array.isArray(value) || value.length === 0 || value.length > 100) return null;
  const messages: LlmMessage[] = [];
  for (const entry of value) {
    if (!entry || typeof entry !== "object") return null;
    const record = entry as Record<string, unknown>;
    const role = record.role;
    if (role !== "system" && role !== "user" && role !== "assistant" && role !== "tool") {
      return null;
    }
    const content = typeof record.content === "string" ? record.content : "";
    if (!content || content.length > 100_000) return null;
    messages.push({ role, content });
  }
  return messages;
}

function toolsOf(value: unknown): LlmTool[] | undefined {
  if (value === undefined) return undefined;
  if (!Array.isArray(value) || value.length > 64) throw new Error("invalid tools");
  return value as LlmTool[];
}

function modeOf(value: unknown, fallback: LlmRouteMode): LlmRouteMode {
  return value === "managed" || value === "zdr" || value === "byok" ? value : fallback;
}

function usageFromSseLine(line: string): { input: number; cached: number; output: number } | null {
  const trimmed = line.trim();
  if (!trimmed.startsWith("data:")) return null;
  const data = trimmed.slice(5).trim();
  if (!data || data === "[DONE]") return null;
  try {
    const parsed = JSON.parse(data) as { usage?: unknown };
    if (!parsed.usage) return null;
    const usage = usageFromResponse(parsed);
    return usage.input + usage.output > 0 ? usage : null;
  } catch {
    return null;
  }
}

function meterStream(
  body: ReadableStream<Uint8Array>,
  onUsage: (usage: { input: number; cached: number; output: number }) => Promise<void>,
): ReadableStream<Uint8Array> {
  const decoder = new TextDecoder();
  let buffer = "";
  let usage: { input: number; cached: number; output: number } | null = null;
  const consume = (text: string) => {
    buffer += text;
    const lines = buffer.split("\n");
    buffer = lines.pop() ?? "";
    for (const line of lines) {
      const found = usageFromSseLine(line);
      if (found) usage = found;
    }
  };
  return body.pipeThrough(
    new TransformStream<Uint8Array, Uint8Array>({
      transform(chunk, controller) {
        controller.enqueue(chunk);
        try {
          consume(decoder.decode(chunk, { stream: true }));
        } catch {
          // Malformed provider chunk: pass through without metering.
        }
      },
      async flush() {
        try {
          consume(`${decoder.decode()}${buffer ? `\n${buffer}` : ""}`);
        } catch {
          // Ignore.
        }
        if (usage) await onUsage(usage);
      },
    }),
  );
}

export function createLlmGateway(deps: LlmGatewayDeps) {
  const nowMs = () => (deps.now ?? Date.now)();

  return async function llm(
    req: Request,
    env: Env,
    path: string,
    _url: URL,
  ): Promise<Response | null> {
    if (path !== "/v1/llm/chat") return null;
    if (req.method !== "POST") return fail("NOT_FOUND", "Unknown endpoint.", 404);
    const accountId = await deps.verifySession(req, env);
    if (!accountId) return fail("AUTH_REQUIRED", "Sign in to use the model.", 401);
    const body = await readJson(req);
    const messages = messagesOf(body.messages);
    if (!messages) return fail("LLM_INVALID_REQUEST", "A valid messages list is required.", 400);
    let tools: LlmTool[] | undefined;
    try {
      tools = toolsOf(body.tools);
    } catch {
      return fail("LLM_INVALID_REQUEST", "Too many tools.", 400);
    }
    const tenancy = new TenancyService(deps.tenancyFor(env), deps.now ?? Date.now);
    let access;
    try {
      const requested =
        typeof body.workspaceId === "string" && body.workspaceId
          ? body.workspaceId
          : (await tenancy.ensurePersonal(accountId)).workspace.workspaceId;
      access = await tenancy.workspaceFor(accountId, requested, "agent.execute");
    } catch (error) {
      if (error instanceof TenancyError) return fail(error.code, error.message, error.status);
      return fail("TENANCY_ERROR", "Workspace not available.", 500);
    }
    const workspaceMode = access.workspace.settings.llmRoutingMode;
    const defaultMode: LlmRouteMode =
      workspaceMode === "zdr" || workspaceMode === "byok" || workspaceMode === "managed"
        ? workspaceMode
        : "managed";
    const mode = modeOf(body.mode, defaultMode);
    const byok =
      mode === "byok" && body.byok && typeof body.byok === "object"
        ? (body.byok as { apiKey?: unknown; baseUrl?: unknown; model?: unknown })
        : undefined;
    const byokInput =
      byok && typeof byok.apiKey === "string"
        ? {
            apiKey: byok.apiKey,
            ...(typeof byok.baseUrl === "string" ? { baseUrl: byok.baseUrl } : {}),
            ...(typeof byok.model === "string" ? { model: byok.model } : {}),
          }
        : undefined;
    const maxTokens = Math.max(1, Math.min(8192, Number(body.maxTokens) || 1024));
    const temperature = Number.isFinite(Number(body.temperature))
      ? Math.max(0, Math.min(2, Number(body.temperature)))
      : undefined;
    const requestId =
      typeof body.requestId === "string" && body.requestId
        ? body.requestId.slice(0, 160)
        : `llm:${accountId}:${nowMs()}:${Math.random().toString(36).slice(2, 8)}`;

    const workspaceBudgetCredits = Math.max(
      0,
      Math.floor(Number(access.workspace.settings.creditBudget) || 0),
    );
    if (env.CLOUD_CREDITS_ENFORCED === "1" && mode !== "byok" && workspaceBudgetCredits > 0) {
      try {
        await deps
          .creditServiceFor(env)
          .ensureWorkspaceBudget(access.org.orgId, access.workspace.workspaceId, workspaceBudgetCredits);
      } catch (error) {
        const budgetError = error as { code?: string; message?: string; status?: number };
        return fail(
          budgetError.code ?? "CLOUD_CREDITS_EXHAUSTED",
          budgetError.message ?? "This workspace has reached its credit budget.",
          budgetError.status ?? 402,
        );
      }
    }
    const llmRequest = {
      mode,
      messages,
      tools,
      temperature,
      maxTokens,
      byok: byokInput,
      requestId,
    } as const;
    try {
      const managed = deps.managedProviders ? await deps.managedProviders(env) : undefined;
      if (body.stream === true) {
        const streamed = await streamCompletion(
          env,
          { ...llmRequest, stream: true },
          deps.fetchImpl ?? fetch,
          managed,
        );
        if (!streamed.response.body) {
          return fail("LLM_UNAVAILABLE", "The model provider returned no stream.", 503);
        }
        const metered =
          env.CLOUD_CREDITS_ENFORCED === "1" && mode !== "byok"
            ? meterStream(streamed.response.body, async (usage) => {
                try {
                  await deps.creditServiceFor(env).chargeUsage(
                    access.org.orgId,
                    access.workspace.workspaceId,
                    requestId,
                    [
                      { kind: "llm_input", quantity: usage.input },
                      { kind: "llm_cached", quantity: usage.cached },
                      { kind: "llm_output", quantity: usage.output },
                    ],
                    workspaceBudgetCredits,
                  );
                } catch {
                  // A post-stream metering failure must not break the stream.
                }
              })
            : streamed.response.body;
        return new Response(metered, {
          status: 200,
          headers: {
            "content-type": "text/event-stream; charset=utf-8",
            "cache-control": "no-store",
            "x-keres-provider": streamed.provider,
            "x-keres-model": streamed.model,
            "x-keres-request-id": requestId,
          },
        });
      }
      const result = await chatCompletion(
        env,
        llmRequest,
        deps.fetchImpl ?? fetch,
        managed,
      );
      if (env.CLOUD_CREDITS_ENFORCED === "1" && mode !== "byok") {
        const usage = usageFromResponse(result.body);
        try {
          await deps.creditServiceFor(env).chargeUsage(
            access.org.orgId,
            access.workspace.workspaceId,
            requestId,
            [
              { kind: "llm_input", quantity: usage.input },
              { kind: "llm_cached", quantity: usage.cached },
              { kind: "llm_output", quantity: usage.output },
            ],
            workspaceBudgetCredits,
          );
        } catch {
          // A metering failure must not discard a completed model response.
        }
      }
      return json({
        provider: result.provider,
        model: result.model,
        requestId,
        result: result.body,
      });
    } catch (error) {
      const route = error as { code?: string; status?: number; message?: string };
      return fail(
        route.code ?? "LLM_UNAVAILABLE",
        route.message ?? "The model provider is unavailable.",
        route.status ?? 503,
      );
    }
  };
}
