// Server-side Composio trigger adapter. The platform key stays here; every
// trigger instance is namespaced to the Keres account by the server.

import type { Env } from "../types.js";

export interface ComposioTriggerType {
  slug: string;
  name: string;
  description: string;
  toolkit: string;
  toolkitName: string;
  mechanism: "webhook" | "poll" | "unknown";
  configSchema: Record<string, unknown>;
  samplePayload: unknown;
}

export class ComposioTriggerError extends Error {
  constructor(
    public code: string,
    message: string,
    public status = 502,
  ) {
    super(message);
  }
}

const BASE = "https://backend.composio.dev/api/v3.1";

export function accountNamespace(accountId: string): string {
  return `keres-${accountId}`;
}

async function call(
  env: Env,
  method: string,
  path: string,
  body?: unknown,
  fetchImpl: typeof fetch = fetch,
): Promise<Record<string, unknown>> {
  const key = env.COMPOSIO_API_KEY?.trim();
  if (!key) {
    throw new ComposioTriggerError(
      "TRIGGERS_NOT_CONFIGURED",
      "App event triggers are not configured on this deployment.",
      503,
    );
  }
  const init: RequestInit = {
    method,
    headers: { "x-api-key": key, accept: "application/json" },
  };
  if (body !== undefined) {
    init.headers = { ...init.headers, "content-type": "application/json" };
    init.body = JSON.stringify(body);
  }
  let response: Response;
  try {
    response = await fetchImpl(`${BASE}${path}`, init);
  } catch {
    throw new ComposioTriggerError(
      "TRIGGERS_PROVIDER_UNAVAILABLE",
      "The app event service is unreachable. Try again shortly.",
      502,
    );
  }
  if (!response.ok) {
    await response.text().catch(() => "");
    throw new ComposioTriggerError(
      response.status === 404 ? "TRIGGERS_NOT_FOUND" : "TRIGGERS_PROVIDER_ERROR",
      response.status === 404
        ? "That app event could not be found."
        : "The app event service rejected the request.",
      response.status === 404 ? 404 : 502,
    );
  }
  if (response.status === 204) return {};
  const text = await response.text();
  if (!text.trim()) return {};
  try {
    return JSON.parse(text) as Record<string, unknown>;
  } catch {
    return {};
  }
}

function arrayItems(body: Record<string, unknown>): Record<string, unknown>[] {
  for (const key of ["items", "data", "trigger_types", "triggerTypes"]) {
    if (Array.isArray(body[key])) return body[key] as Record<string, unknown>[];
  }
  if (Array.isArray(body)) return body as unknown as Record<string, unknown>[];
  return [];
}

function stringValue(item: Record<string, unknown>, keys: string[]): string {
  for (const key of keys) {
    const value = item[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

function objectValue(item: Record<string, unknown>, keys: string[]): Record<string, unknown> {
  for (const key of keys) {
    const value = item[key];
    if (value && typeof value === "object" && !Array.isArray(value)) {
      return value as Record<string, unknown>;
    }
  }
  return {};
}

function toolkitOf(item: Record<string, unknown>): { slug: string; name: string } {
  const toolkit = objectValue(item, ["toolkit"]);
  if (Object.keys(toolkit).length) {
    return {
      slug: stringValue(toolkit, ["slug", "name"]).toLowerCase(),
      name: stringValue(toolkit, ["name", "slug"]),
    };
  }
  const slug = stringValue(item, ["toolkit_slug", "toolkitSlug", "toolkit"]).toLowerCase();
  return { slug, name: slug };
}

export function parseTriggerType(item: Record<string, unknown>): ComposioTriggerType | null {
  const slug = stringValue(item, ["slug", "trigger_slug", "triggerSlug"]);
  if (!slug) return null;
  const toolkit = toolkitOf(item);
  if (!toolkit.slug) return null;
  const type = stringValue(item, ["type", "mechanism"]).toLowerCase();
  const types = Array.isArray(item.types) ? (item.types as unknown[]).map(String) : [];
  const mechanism = types.includes("webhook") || type === "webhook"
    ? "webhook"
    : types.includes("poll") || type === "poll"
      ? "poll"
      : "unknown";
  return {
    slug,
    name: stringValue(item, ["name", "display_name", "displayName"]) || slug,
    description: stringValue(item, ["description", "instructions"]),
    toolkit: toolkit.slug,
    toolkitName: toolkit.name || toolkit.slug,
    mechanism,
    configSchema: objectValue(item, ["config", "config_schema", "configSchema", "input_schema"]),
    samplePayload:
      item.sample_payload ?? item.samplePayload ?? item.payload ?? item.payload_schema ?? null,
  };
}

export interface ComposioToolkitSummary {
  slug: string;
  name: string;
}

const CACHE_TTL_MS = 5 * 60_000;
const toolkitCache = new Map<string, { at: number; items: ComposioToolkitSummary[] }>();
const triggerTypeCache = new Map<string, { at: number; items: ComposioTriggerType[] }>();

function cacheKey(env: Env): string {
  return `${env.KERES_ENVIRONMENT ?? "production"}:${(env.COMPOSIO_API_KEY ?? "").slice(-8)}`;
}

export async function listToolkits(
  env: Env,
  fetchImpl?: typeof fetch,
): Promise<ComposioToolkitSummary[]> {
  const key = cacheKey(env);
  const cached = toolkitCache.get(key);
  if (cached && Date.now() - cached.at < CACHE_TTL_MS) return cached.items;
  const body = await call(env, "GET", "/toolkits?limit=1000", undefined, fetchImpl);
  const items = arrayItems(body)
    .map((item) => {
      const slug = stringValue(item, ["slug", "name"]).toLowerCase();
      return {
        slug,
        name: stringValue(item, ["name", "slug"]) || slug,
      };
    })
    .filter((item) => item.slug);
  toolkitCache.set(key, { at: Date.now(), items });
  return items;
}

export async function listTriggerTypes(
  env: Env,
  options: { toolkit?: string; all?: boolean } = {},
  fetchImpl?: typeof fetch,
): Promise<ComposioTriggerType[]> {
  const key = `${cacheKey(env)}:${options.toolkit ?? (options.all ? "*" : "first")}`;
  const cached = triggerTypeCache.get(key);
  if (cached && Date.now() - cached.at < CACHE_TTL_MS) return cached.items;
  const out: ComposioTriggerType[] = [];
  let cursor = "";
  const maxPages = options.all || options.toolkit ? 20 : 1;
  for (let page = 0; page < maxPages; page += 1) {
    const params = ["limit=50"];
    if (options.toolkit) {
      params.push(`toolkit_slugs=${encodeURIComponent(options.toolkit)}`);
    }
    if (cursor) params.push(`cursor=${encodeURIComponent(cursor)}`);
    const body = await call(env, "GET", `/triggers_types?${params.join("&")}`, undefined, fetchImpl);
    out.push(
      ...arrayItems(body)
        .map(parseTriggerType)
        .filter((item): item is ComposioTriggerType => item !== null),
    );
    const next = stringValue(body, ["next_cursor", "nextCursor"]);
    if (!next || next === cursor) break;
    cursor = next;
  }
  triggerTypeCache.set(key, { at: Date.now(), items: out });
  return out;
}

export async function getTriggerType(
  env: Env,
  slug: string,
  fetchImpl?: typeof fetch,
): Promise<ComposioTriggerType> {
  const body = await call(env, "GET", `/triggers_types/${encodeURIComponent(slug)}`, undefined, fetchImpl);
  const item = body.item && typeof body.item === "object" ? (body.item as Record<string, unknown>) : body;
  const parsed = parseTriggerType(item);
  if (!parsed) throw new ComposioTriggerError("TRIGGERS_NOT_FOUND", "That app event was not found.", 404);
  return parsed;
}

export async function ownsConnectedAccount(
  env: Env,
  accountId: string,
  connectedAccountId: string,
  fetchImpl?: typeof fetch,
): Promise<boolean> {
  const namespace = accountNamespace(accountId);
  const body = await call(
    env,
    "GET",
    `/connected_accounts?user_ids=${encodeURIComponent(namespace)}&limit=100`,
    undefined,
    fetchImpl,
  );
  return arrayItems(body).some((item) => {
    const id = stringValue(item, ["id", "connected_account_id", "connectedAccountId"]);
    return id === connectedAccountId;
  });
}

export async function upsertTriggerInstance(
  env: Env,
  accountId: string,
  slug: string,
  triggerConfig: Record<string, unknown>,
  connectedAccountId: string,
  fetchImpl?: typeof fetch,
): Promise<{ triggerId: string; response: Record<string, unknown> }> {
  const body = await call(
    env,
    "POST",
    `/trigger_instances/${encodeURIComponent(slug)}/upsert`,
    {
      user_id: accountNamespace(accountId),
      trigger_config: triggerConfig,
      ...(connectedAccountId ? { connected_account_id: connectedAccountId } : {}),
    },
    fetchImpl,
  );
  const triggerId =
    stringValue(body, ["trigger_id", "triggerId", "id"]) ||
    stringValue(objectValue(body, ["trigger", "trigger_instance", "triggerInstance"]), [
      "trigger_id",
      "triggerId",
      "id",
    ]);
  if (!triggerId) {
    throw new ComposioTriggerError(
      "TRIGGERS_PROVIDER_ERROR",
      "Composio did not return a trigger instance id.",
      502,
    );
  }
  return { triggerId, response: body };
}

export async function deleteTriggerInstance(
  env: Env,
  triggerId: string,
  fetchImpl?: typeof fetch,
): Promise<void> {
  if (!triggerId) return;
  await call(
    env,
    "DELETE",
    `/trigger_instances/manage/${encodeURIComponent(triggerId)}`,
    undefined,
    fetchImpl,
  );
}
