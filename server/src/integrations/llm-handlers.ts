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
import {
  CREDIT_USD,
  CreditService,
  UNIT_COSTS,
  markupForKind,
} from "../billing/credits.js";
import { claimFreeAiGrant, freeAiRemaining } from "../billing/free-ai.js";
import { fail, json } from "../security.js";
import type { BackendEntitlement, Env } from "../types.js";
import { TenancyError, TenancyService } from "../tenancy/service.js";
import type { TenancyStore } from "../tenancy/store.js";

export interface LlmGatewayDeps {
  tenancyFor: (env: Env) => TenancyStore;
  creditServiceFor: (env: Env) => CreditService;
  verifySession: (req: Request, env: Env) => Promise<string | null>;
  entitlement?: (env: Env, accountId: string) => Promise<BackendEntitlement | null>;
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
  const callIds = new Set<string>();
  for (const entry of value) {
    if (!entry || typeof entry !== "object") return null;
    const record = entry as Record<string, unknown>;
    const role = record.role;
    if (role !== "system" && role !== "user" && role !== "assistant" && role !== "tool") {
      return null;
    }
    let content = typeof record.content === "string" ? record.content : "";
    if (content.length > 100_000) {
      content = content.slice(0, 100_000) + "\n[truncated by Keres]";
    }
    const toolCalls: NonNullable<LlmMessage["tool_calls"]> = [];
    if (record.tool_calls !== undefined) {
      if (!Array.isArray(record.tool_calls) || record.tool_calls.length > 64) return null;
      for (const call of record.tool_calls) {
        if (!call || typeof call !== "object") return null;
        const item = call as Record<string, unknown>;
        const fn = item.function;
        if (!fn || typeof fn !== "object") return null;
        const fnRecord = fn as Record<string, unknown>;
        if (
          typeof item.id !== "string" ||
          !item.id ||
          item.id.length > 160 ||
          typeof fnRecord.name !== "string" ||
          !fnRecord.name ||
          fnRecord.name.length > 160 ||
          typeof fnRecord.arguments !== "string" ||
          fnRecord.arguments.length > 100_000
        ) {
          return null;
        }
        toolCalls.push({
          id: item.id,
          type: "function",
          function: { name: fnRecord.name, arguments: fnRecord.arguments },
        });
        callIds.add(item.id);
      }
    }
    const toolCallId =
      typeof record.tool_call_id === "string" ? record.tool_call_id.slice(0, 160) : undefined;
    if (role === "tool") {
      if (!toolCallId || !callIds.has(toolCallId)) continue;
      messages.push({ role, content: content || "(no output)", tool_call_id: toolCallId });
      continue;
    }
    if (!content) {
      if (role === "assistant") content = toolCalls.length > 0 ? "(tool call)" : "(no text)";
      else return null;
    }
    messages.push({
      role,
      content,
      ...(toolCalls.length > 0 ? { tool_calls: toolCalls } : {}),
    });
  }
  return messages.length > 0 ? messages : null;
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
    let maxTokens = Math.max(1, Math.min(32_768, Number(body.maxTokens) || 1024));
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
          .ensureWorkspaceBudget(
            access.org.orgId,
            access.workspace.workspaceId,
            workspaceBudgetCredits,
          );
      } catch (error) {
        const budgetError = error as { code?: string; message?: string; status?: number };
        return fail(
          budgetError.code ?? "CLOUD_CREDITS_EXHAUSTED",
          budgetError.message ?? "This workspace has reached its credit budget.",
          budgetError.status ?? 402,
        );
      }
    }
    const plan = (await deps.entitlement?.(env, accountId))?.plan ?? "free";
    if (env.CLOUD_CREDITS_ENFORCED === "1" && mode !== "byok") {
      const credits = deps.creditServiceFor(env);
      if (plan === "free") {
        const installId = typeof body.installId === "string" ? body.installId : "";
        try {
          await claimFreeAiGrant(credits, {
            orgId: access.org.orgId,
            accountId,
            installId,
            nowMs: nowMs(),
          });
        } catch {
          // A grant-store failure must not grant free model calls.
        }
        const lots = await credits.listLots(access.org.orgId);
        if (freeAiRemaining(lots, nowMs()) <= 0) {
          return fail(
            "ENTITLEMENT_REQUIRED",
            "Your free AI credits are used up. Upgrade to Plus or use your own key.",
            402,
          );
        }
      }
      const wallet = await credits.wallet(access.org.orgId);
      const available = Math.max(0, wallet.balanceCredits - wallet.reservedCredits);
      if (available <= 0) {
        return fail(
          plan === "free" ? "ENTITLEMENT_REQUIRED" : "CLOUD_CREDITS_EXHAUSTED",
          plan === "free"
            ? "Your free AI credits are used up. Upgrade to Plus or use your own key."
            : "AI credits are used up. Add credits or use your own key.",
          402,
        );
      }
      const creditsPerOutputToken =
        (UNIT_COSTS.llm_output * markupForKind("llm_output", 3)) / CREDIT_USD;
      const affordable = Math.floor((available * 0.8) / creditsPerOutputToken);
      if (affordable < 16) {
        return fail(
          "ENTITLEMENT_REQUIRED",
          "Not enough AI credits for a response. Upgrade or use your own key.",
          402,
        );
      }
      maxTokens = Math.min(maxTokens, affordable);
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
      const result = await chatCompletion(env, llmRequest, deps.fetchImpl ?? fetch, managed);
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
