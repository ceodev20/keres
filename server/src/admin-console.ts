// Operator-managed configuration: encrypted runtime secrets, AI providers, and
// org-level manual grants. This module is server-only and always gated by the
// operator key in index.ts. Values never reach logs or API responses.

import { configured } from "./supabase.js";
import { setAccountPlan } from "./admin.js";
import { productFor, type BillingSku } from "./billing/catalog.js";
import type { CreditService } from "./billing/credits.js";
import type { Env } from "./types.js";
import type { ManagedProviderConfig } from "./integrations/llm-router.js";

/** Normalize the OpenCode inference URL to the subscription endpoint. */
function normalizeAiBaseUrl(raw: string): string {
  const trimmed = raw.trim().replace(/\/$/, "");
  if (!trimmed) return trimmed;
  try {
    const parsed = new URL(trimmed);
    if (parsed.hostname.endsWith("opencode.ai")) {
      if (parsed.pathname.startsWith("/inference/openai")) {
        return "https://opencode.ai/zen/go/v1";
      }
      if (parsed.pathname.startsWith("/zen/go")) {
        return "https://opencode.ai/zen/go/v1";
      }
    }
  } catch {
    // The caller reports the invalid URL.
  }
  return trimmed;
}

const BOOTSTRAP_KEYS = new Set([
  "SUPABASE_URL",
  "SUPABASE_ANON_KEY",
  "SUPABASE_SERVICE_ROLE_KEY",
  "ADMIN_API_KEY",
  "KERES_VAULT_KEY",
  "PWA_SESSION_KEY",
  "CLOUD_ESCROW_KEY",
]);

const KEY_ID_RE = /^[A-Z][A-Z0-9_]{1,96}$/;

export class AdminConfigError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status = 400,
  ) {
    super(message);
  }
}

function rest(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
  };
}

async function rows<T>(env: Env, path: string): Promise<T[]> {
  if (!configured(env)) return [];
  const response = await fetch(`${rest(env)}${path}`, { headers: headers(env) });
  if (!response.ok) return [];
  try {
    const body = (await response.json()) as unknown;
    return Array.isArray(body) ? (body as T[]) : [];
  } catch {
    return [];
  }
}

async function write(
  env: Env,
  table: string,
  body: Record<string, unknown>,
  method: "POST" | "PATCH" | "DELETE" = "POST",
  filter = "",
): Promise<boolean> {
  if (!configured(env)) return false;
  const response = await fetch(`${rest(env)}/${table}${filter}`, {
    method,
    headers: { ...headers(env), Prefer: "resolution=merge-duplicates,return=minimal" },
    body: method === "DELETE" ? undefined : JSON.stringify(body),
  });
  return response.ok || response.status === 409;
}

function b64(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += String.fromCharCode(byte);
  return btoa(out);
}

function fromB64(value: string): Uint8Array {
  const raw = atob(value);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) bytes[i] = raw.charCodeAt(i);
  return bytes;
}

function utf8(value: string): Uint8Array {
  return new TextEncoder().encode(value);
}

async function cryptoKey(env: Env): Promise<CryptoKey> {
  const raw = env.KERES_VAULT_KEY?.trim();
  if (!raw) {
    throw new AdminConfigError(
      "VAULT_NOT_CONFIGURED",
      "KERES_VAULT_KEY is not set on this Worker.",
      503,
    );
  }
  let bytes: Uint8Array;
  try {
    bytes = fromB64(raw);
  } catch {
    throw new AdminConfigError("VAULT_KEY_INVALID", "KERES_VAULT_KEY is not valid base64.", 503);
  }
  if (bytes.length !== 32) {
    throw new AdminConfigError("VAULT_KEY_INVALID", "KERES_VAULT_KEY must be 32 bytes.", 503);
  }
  return crypto.subtle.importKey("raw", bytes, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
}

async function encrypt(env: Env, value: string, aad: string) {
  const key = await cryptoKey(env);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const cipher = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv, additionalData: utf8(aad) },
    key,
    utf8(value),
  );
  return {
    ciphertext: b64(new Uint8Array(cipher)),
    iv: b64(iv),
  };
}

async function decrypt(
  env: Env,
  row: { ciphertext: string; iv: string; environment: string; key_id: string; version: number },
): Promise<string> {
  const key = await cryptoKey(env);
  const plain = await crypto.subtle.decrypt(
    {
      name: "AES-GCM",
      iv: fromB64(row.iv),
      additionalData: utf8(`${row.environment}:${row.key_id}:${row.version}`),
    },
    key,
    fromB64(row.ciphertext),
  );
  return new TextDecoder().decode(plain);
}

interface VaultRow {
  key_id: string;
  environment: "staging" | "production";
  provider: string;
  label: string;
  ciphertext: string;
  iv: string;
  version: number;
  hint: string;
  status: "active" | "disabled";
  last_rotated_ms: number;
  last_tested_ms: number;
  last_test_status: string;
  expires_at_ms: number;
  updated_by: string;
}

export interface VaultView {
  keyId: string;
  environment: string;
  provider: string;
  label: string;
  hint: string;
  status: string;
  version: number;
  lastRotatedMs: number;
  lastTestedMs: number;
  lastTestStatus: string;
  expiresAtMs: number;
}

function vaultView(row: VaultRow): VaultView {
  return {
    keyId: row.key_id,
    environment: row.environment,
    provider: row.provider,
    label: row.label,
    hint: row.hint,
    status: row.status,
    version: row.version,
    lastRotatedMs: row.last_rotated_ms,
    lastTestedMs: row.last_tested_ms,
    lastTestStatus: row.last_test_status,
    expiresAtMs: row.expires_at_ms,
  };
}

export async function listVault(env: Env): Promise<VaultView[]> {
  const found = await rows<VaultRow>(
    env,
    "/keres_secret_vault?select=*&order=environment.asc,provider.asc,key_id.asc",
  );
  return found.map(vaultView);
}

export async function putVault(
  env: Env,
  keyId: string,
  input: {
    value: string;
    environment?: "staging" | "production";
    provider?: string;
    label?: string;
    expiresAtMs?: number;
    actor?: string;
  },
): Promise<VaultView> {
  if (!KEY_ID_RE.test(keyId)) {
    throw new AdminConfigError("VAULT_INVALID_KEY", "Secret key id is invalid.");
  }
  if (BOOTSTRAP_KEYS.has(keyId)) {
    throw new AdminConfigError(
      "VAULT_BOOTSTRAP_KEY",
      `${keyId} is a bootstrap key and must stay in Worker secrets.`,
    );
  }
  const value = input.value.trim();
  if (!value || value.length > 16_384) {
    throw new AdminConfigError("VAULT_INVALID_VALUE", "Secret value is empty or too large.");
  }
  const environment = input.environment === "staging" ? "staging" : "production";
  const current = (
    await rows<VaultRow>(
      env,
      `/keres_secret_vault?key_id=eq.${encodeURIComponent(keyId)}&select=*&limit=1`,
    )
  )[0];
  const version = (current?.version ?? 0) + 1;
  const envelope = await encrypt(env, value, `${environment}:${keyId}:${version}`);
  const now = Date.now();
  const row = {
    key_id: keyId,
    environment,
    provider: (input.provider ?? "").slice(0, 80),
    label: (input.label ?? "").slice(0, 120),
    ciphertext: envelope.ciphertext,
    iv: envelope.iv,
    tag: "",
    version,
    hint: `...${value.slice(-4)}`,
    status: "active",
    last_rotated_ms: now,
    expires_at_ms: Math.max(0, Math.floor(input.expiresAtMs ?? 0)),
    updated_by: (input.actor ?? "operator").slice(0, 80),
  };
  if (!(await write(env, "keres_secret_vault", row))) {
    throw new AdminConfigError("VAULT_WRITE_FAILED", "Could not save the secret.", 500);
  }
  invalidateVaultCache();
  await audit(env, {
    action: "vault.rotate",
    target: keyId,
    detail: { environment, version, provider: row.provider },
  });
  return vaultView({ ...(current ?? {}), ...row } as VaultRow);
}

export async function deleteVault(env: Env, keyId: string): Promise<void> {
  if (BOOTSTRAP_KEYS.has(keyId)) {
    throw new AdminConfigError("VAULT_BOOTSTRAP_KEY", `${keyId} cannot be removed.`);
  }
  const ok = await write(
    env,
    "keres_secret_vault",
    {},
    "DELETE",
    `?key_id=eq.${encodeURIComponent(keyId)}`,
  );
  if (!ok) throw new AdminConfigError("VAULT_DELETE_FAILED", "Could not remove the secret.", 500);
  invalidateVaultCache();
  await audit(env, { action: "vault.delete", target: keyId });
}

export async function testVault(
  env: Env,
  keyId: string,
): Promise<{ ok: boolean; message: string }> {
  const row = (
    await rows<VaultRow>(
      env,
      `/keres_secret_vault?key_id=eq.${encodeURIComponent(keyId)}&select=*&limit=1`,
    )
  )[0];
  if (!row) throw new AdminConfigError("VAULT_NOT_FOUND", "Secret not found.", 404);
  let ok = false;
  let message = "";
  try {
    const value = await decrypt(env, row);
    ok = value.length > 0;
    message = ok ? "Decrypts successfully." : "Secret is empty.";
  } catch {
    message = "Could not decrypt. Check KERES_VAULT_KEY or rotate this secret.";
  }
  await write(
    env,
    "keres_secret_vault",
    { last_tested_ms: Date.now(), last_test_status: message },
    "PATCH",
    `?key_id=eq.${encodeURIComponent(keyId)}`,
  );
  await audit(env, { action: "vault.test", target: keyId, detail: { ok } });
  return { ok, message };
}

export interface VaultCatalogEntry {
  keyId: string;
  group: string;
  label: string;
  provider: string;
  required: boolean;
}

export const VAULT_CATALOG: VaultCatalogEntry[] = [
  {
    keyId: "FREEMIUS_SECRET_KEY",
    group: "Billing",
    label: "Freemius product secret key",
    provider: "freemius",
    required: true,
  },
  {
    keyId: "FREEMIUS_PUBLIC_KEY",
    group: "Billing",
    label: "Freemius product public key",
    provider: "freemius",
    required: true,
  },
  {
    keyId: "FREEMIUS_DEVELOPER_ID",
    group: "Billing",
    label: "Freemius developer id",
    provider: "freemius",
    required: false,
  },
  {
    keyId: "DEEPSEEK_API_KEY",
    group: "AI",
    label: "Official DeepSeek API key",
    provider: "deepseek",
    required: false,
  },
  {
    keyId: "OPENROUTER_API_KEY",
    group: "AI",
    label: "OpenRouter API key",
    provider: "openrouter",
    required: false,
  },
  {
    keyId: "OPENCODE_GO_API_KEY",
    group: "AI",
    label: "OpenCode Go API key",
    provider: "opencode_go",
    required: false,
  },
  {
    keyId: "OPENCODE_ZEN_API_KEY",
    group: "AI",
    label: "OpenCode Zen API key",
    provider: "opencode_zen",
    required: false,
  },
  {
    keyId: "COMPOSIO_API_KEY",
    group: "Integrations",
    label: "Composio platform project key",
    provider: "composio",
    required: false,
  },
  {
    keyId: "KERES_TRIGGER_SECRET",
    group: "Integrations",
    label: "Event trigger secret encryption key",
    provider: "keres-triggers",
    required: false,
  },
  {
    keyId: "FLY_API_TOKEN",
    group: "Cloud",
    label: "Fly.io API token",
    provider: "fly",
    required: false,
  },
  {
    keyId: "VAPID_PRIVATE_KEY",
    group: "Push",
    label: "Web Push VAPID private key",
    provider: "web-push",
    required: false,
  },
  {
    keyId: "SMTP_HOST",
    group: "Email",
    label: "SMTP server host",
    provider: "smtp",
    required: false,
  },
  {
    keyId: "SMTP_PORT",
    group: "Email",
    label: "SMTP port (Brevo: 587)",
    provider: "smtp",
    required: false,
  },
  {
    keyId: "SMTP_USERNAME",
    group: "Email",
    label: "SMTP login",
    provider: "smtp",
    required: false,
  },
  {
    keyId: "SMTP_PASSWORD",
    group: "Email",
    label: "SMTP password / relay key",
    provider: "smtp",
    required: false,
  },
  {
    keyId: "SMTP_FROM",
    group: "Email",
    label: "Auth email sender (verify@mail.keresruntime.com)",
    provider: "smtp",
    required: false,
  },
  {
    keyId: "LEAD_FROM",
    group: "Email",
    label: "Lead alert sender (notifications@keresruntime.com)",
    provider: "email",
    required: false,
  },
  {
    keyId: "LEAD_NOTIFY_TO",
    group: "Email",
    label: "Lead alert recipient (hello@keresruntime.com)",
    provider: "email",
    required: false,
  },
  {
    keyId: "EMAIL_FROM",
    group: "Email",
    label: "Cloudflare email sender (notifications@keresruntime.com)",
    provider: "email",
    required: false,
  },
  {
    keyId: "AUTH_EMAIL_FROM",
    group: "Email",
    label: "Auth hook sender (notifications@keresruntime.com)",
    provider: "email",
    required: false,
  },
  {
    keyId: "EMAIL_REPLY_TO",
    group: "Email",
    label: "Reply-To header for all emails (hello@keresruntime.com)",
    provider: "email",
    required: false,
  },
  {
    keyId: "BREVO_API_KEY",
    group: "Email",
    label: "Brevo transactional API key (auth/email fallback)",
    provider: "brevo",
    required: false,
  },
  {
    keyId: "SEND_EMAIL_HOOK_SECRET",
    group: "Email",
    label: "Supabase Send Email Hook secret (v1,whsec_...)",
    provider: "supabase",
    required: false,
  },
  {
    keyId: "AUTH_HOOK_URI",
    group: "Email",
    label: "Supabase Send Email Hook URL override",
    provider: "supabase",
    required: false,
  },
  {
    keyId: "SUPABASE_MANAGEMENT_TOKEN",
    group: "Platform",
    label: "Supabase Management API token (SMTP apply)",
    provider: "supabase",
    required: false,
  },
];

export async function vaultCatalog(env: Env) {
  const secretRows = await listVault(env);
  const map = new Map(secretRows.map((row) => [row.keyId, row]));
  return VAULT_CATALOG.map((entry) => ({
    ...entry,
    environment: env.KERES_ENVIRONMENT ?? "production",
    configured:
      Boolean(map.get(entry.keyId)) ||
      Boolean((env as unknown as Record<string, unknown>)[entry.keyId]),
    status:
      map.get(entry.keyId)?.status ??
      ((env as unknown as Record<string, unknown>)[entry.keyId] ? "env" : "missing"),
    hint: map.get(entry.keyId)?.hint ?? "",
    lastRotatedMs: map.get(entry.keyId)?.lastRotatedMs ?? 0,
    lastTestStatus: map.get(entry.keyId)?.lastTestStatus ?? "",
  }));
}

export function providerIdFromLabel(label: string): string {
  const slug = label
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 32);
  return slug || `provider_${Date.now().toString(36)}`;
}

export function autoAiKeyId(providerId: string): string {
  return `AI_${providerId.toUpperCase().replace(/[^A-Z0-9]+/g, "_")}_API_KEY`.slice(0, 96);
}

let vaultCache: { at: number; values: Record<string, string> } | null = null;

export function invalidateVaultCache(): void {
  vaultCache = null;
}

/** Materializes active vault secrets onto the Env object for runtime use. */
export async function materializeVaultEnv(env: Env): Promise<Env> {
  if (!configured(env) || !env.KERES_VAULT_KEY) return env;
  if (vaultCache && Date.now() - vaultCache.at < 30_000) {
    return { ...env, ...vaultCache.values };
  }
  const found = await rows<VaultRow>(
    env,
    "/keres_secret_vault?status=eq.active&select=*&limit=500",
  );
  const values: Record<string, string> = {};
  for (const row of found) {
    try {
      values[row.key_id] = await decrypt(env, row);
    } catch {
      // A broken entry must not break the whole Worker.
    }
  }
  vaultCache = { at: Date.now(), values };
  return { ...env, ...values };
}

interface AiProviderRow {
  provider_id: string;
  label: string;
  kind: string;
  base_url: string;
  model: string;
  api_key_ref: string;
  enabled: boolean;
  priority: number;
  supports_zdr: boolean;
  timeout_ms: number;
  extra: Record<string, unknown>;
  last_test_ms: number;
  last_test_status: string;
  available_models: Array<{ id: string; label?: string }>;
  models_fetched_at: number;
  updated_at_ms: number;
}

export interface AiProviderView {
  providerId: string;
  label: string;
  kind: string;
  baseUrl: string;
  model: string;
  apiKeyRef: string;
  enabled: boolean;
  priority: number;
  supportsZdr: boolean;
  timeoutMs: number;
  lastTestMs: number;
  lastTestStatus: string;
  availableModels: Array<{ id: string; label?: string }>;
  modelsFetchedAt: number;
}

function providerView(row: AiProviderRow): AiProviderView {
  return {
    providerId: row.provider_id,
    label: row.label,
    kind: row.kind,
    baseUrl: row.base_url,
    model: row.model,
    apiKeyRef: row.api_key_ref,
    enabled: row.enabled,
    priority: row.priority,
    supportsZdr: row.supports_zdr,
    timeoutMs: row.timeout_ms,
    lastTestMs: row.last_test_ms,
    lastTestStatus: row.last_test_status,
    availableModels: Array.isArray(row.available_models) ? row.available_models : [],
    modelsFetchedAt: row.models_fetched_at,
  };
}

export async function getRuntimeSetting<T = Record<string, unknown>>(
  env: Env,
  key: string,
): Promise<T | null> {
  const found = await rows<{ value: T }>(
    env,
    `/keres_runtime_settings?setting_key=eq.${encodeURIComponent(key)}&select=value&limit=1`,
  );
  return found[0]?.value ?? null;
}

export async function setRuntimeSetting(
  env: Env,
  key: string,
  value: Record<string, unknown>,
  actor = "operator",
): Promise<void> {
  const ok = await write(env, "keres_runtime_settings", {
    setting_key: key,
    value,
    updated_at_ms: Date.now(),
    updated_by: actor,
  });
  if (!ok) throw new AdminConfigError("SETTING_WRITE_FAILED", "Could not save the setting.", 500);
  invalidateVaultCache();
  await audit(env, { action: "settings.update", target: key, detail: value });
}

export async function listAiProviders(env: Env): Promise<AiProviderView[]> {
  const found = await rows<AiProviderRow>(
    env,
    "/keres_ai_providers?select=*&order=priority.asc,label.asc",
  );
  return found.map(providerView);
}

export async function saveAiProvider(
  env: Env,
  providerId: string,
  input: Partial<AiProviderView> & { apiKey?: string },
): Promise<AiProviderView> {
  if (!/^[a-z0-9][a-z0-9_-]{1,40}$/.test(providerId)) {
    throw new AdminConfigError("AI_INVALID_PROVIDER", "Provider id is invalid.");
  }
  const current = (
    await rows<AiProviderRow>(
      env,
      `/keres_ai_providers?provider_id=eq.${encodeURIComponent(providerId)}&select=*&limit=1`,
    )
  )[0];
  const baseUrl = normalizeAiBaseUrl(input.baseUrl ?? current?.base_url ?? "");
  if (!baseUrl.startsWith("https://")) {
    throw new AdminConfigError("AI_INVALID_URL", "Provider base URL must use https://");
  }
  let apiKeyRef = (input.apiKeyRef ?? "").trim().slice(0, 96);
  if (input.apiKey && input.apiKey.trim()) {
    apiKeyRef = autoAiKeyId(providerId);
    await putVault(env, apiKeyRef, {
      value: input.apiKey,
      environment: env.KERES_ENVIRONMENT === "staging" ? "staging" : "production",
      provider: providerId,
      label: (input.label ?? providerId).slice(0, 80),
      actor: "operator",
    });
  }
  const row = {
    provider_id: providerId,
    label: (input.label ?? providerId).slice(0, 80),
    kind: (input.kind ?? "openai_compatible").slice(0, 40),
    base_url: baseUrl,
    model: (input.model ?? current?.model ?? "").slice(0, 120),
    api_key_ref: apiKeyRef || current?.api_key_ref || "",
    enabled: input.enabled !== false,
    priority: Math.max(1, Math.min(9999, Math.floor(input.priority ?? current?.priority ?? 100))),
    supports_zdr: input.supportsZdr === true,
    timeout_ms: Math.max(
      1000,
      Math.min(180_000, Math.floor(input.timeoutMs ?? current?.timeout_ms ?? 60_000)),
    ),
    available_models: current?.available_models ?? [],
    models_fetched_at: current?.models_fetched_at ?? 0,
    updated_at_ms: Date.now(),
  };
  if (!(await write(env, "keres_ai_providers", row))) {
    throw new AdminConfigError("AI_WRITE_FAILED", "Could not save the provider.", 500);
  }
  await audit(env, {
    action: "ai.provider.save",
    target: providerId,
    detail: { priority: row.priority },
  });
  return providerView(row as AiProviderRow);
}

export async function discoverAiModels(
  env: Env,
  providerId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<{ models: Array<{ id: string; label?: string }>; fetchedAtMs: number }> {
  const row = (
    await rows<AiProviderRow>(
      env,
      `/keres_ai_providers?provider_id=eq.${encodeURIComponent(providerId)}&select=*&limit=1`,
    )
  )[0];
  if (!row) throw new AdminConfigError("AI_NOT_FOUND", "Provider not found.", 404);
  const apiKey = await secretValue(env, row.api_key_ref);
  if (!apiKey) {
    throw new AdminConfigError(
      "AI_KEY_MISSING",
      "Save the provider API key before discovering models.",
      400,
    );
  }
  let response: Response;
  try {
    response = await fetchImpl(`${normalizeAiBaseUrl(row.base_url)}/models`, {
      headers: {
        authorization: `Bearer ${apiKey}`,
        accept: "application/json",
        ...(row.base_url.includes("opencode.ai")
          ? { "x-opencode-session": `keres-models-${providerId}`, "x-opencode-client": "keres" }
          : {}),
      },
    });
  } catch {
    throw new AdminConfigError(
      "AI_MODELS_UNREACHABLE",
      "Could not reach the provider model list.",
      502,
    );
  }
  if (!response.ok) {
    throw new AdminConfigError(
      "AI_MODELS_FAILED",
      `Provider model list returned ${response.status}.`,
      response.status === 401 || response.status === 403 ? 401 : 502,
    );
  }
  let body: unknown = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  const source = Array.isArray(body)
    ? body
    : Array.isArray((body as { data?: unknown })?.data)
      ? (body as { data: unknown[] }).data
      : Array.isArray((body as { models?: unknown })?.models)
        ? (body as { models: unknown[] }).models
        : [];
  const models = source
    .map((entry) => {
      if (typeof entry === "string") return { id: entry };
      if (!entry || typeof entry !== "object") return null;
      const record = entry as Record<string, unknown>;
      const id = String(record.id ?? record.name ?? record.model ?? "").trim();
      if (!id) return null;
      const label = String(record.name ?? record.label ?? record.id ?? id).trim();
      return { id, label };
    })
    .filter((entry): entry is { id: string; label: string } => entry !== null)
    .filter((entry, index, all) => all.findIndex((item) => item.id === entry.id) === index)
    .sort((a, b) => a.id.localeCompare(b.id));
  const fetchedAtMs = Date.now();
  await write(
    env,
    "keres_ai_providers",
    {
      available_models: models,
      models_fetched_at: fetchedAtMs,
      ...(!row.model && models[0] ? { model: models[0].id } : {}),
    },
    "PATCH",
    `?provider_id=eq.${encodeURIComponent(providerId)}`,
  );
  await audit(env, {
    action: "ai.provider.models",
    target: providerId,
    detail: { count: models.length },
  });
  return { models, fetchedAtMs };
}

export async function reorderAiProviders(env: Env, ids: string[]): Promise<void> {
  const clean = ids.filter((id) => /^[a-z0-9][a-z0-9_-]{1,40}$/.test(id)).slice(0, 100);
  await Promise.all(
    clean.map((id, index) =>
      write(
        env,
        "keres_ai_providers",
        { priority: (index + 1) * 10, updated_at_ms: Date.now() },
        "PATCH",
        `?provider_id=eq.${encodeURIComponent(id)}`,
      ),
    ),
  );
  await audit(env, { action: "ai.provider.reorder", target: "order", detail: { ids: clean } });
}

export async function deleteAiProvider(env: Env, providerId: string): Promise<void> {
  const ok = await write(
    env,
    "keres_ai_providers",
    {},
    "DELETE",
    `?provider_id=eq.${encodeURIComponent(providerId)}`,
  );
  if (!ok) throw new AdminConfigError("AI_DELETE_FAILED", "Could not remove the provider.", 500);
  await audit(env, { action: "ai.provider.delete", target: providerId });
}

async function secretValue(env: Env, ref: string): Promise<string> {
  const key = ref.trim();
  if (!key) return "";
  const row = (
    await rows<VaultRow>(
      env,
      `/keres_secret_vault?key_id=eq.${encodeURIComponent(key)}&status=eq.active&select=*&limit=1`,
    )
  )[0];
  if (row) {
    try {
      return await decrypt(env, row);
    } catch {
      return "";
    }
  }
  return String((env as unknown as Record<string, unknown>)[key] ?? "");
}

export interface AiRouteSetting {
  mode: "auto" | "pinned";
  providerId: string;
}

/**
 * Persists the operator's managed-AI route. A pin is only accepted when the
 * provider exists, is enabled, and has a readable secret; otherwise the next
 * request would fail with an opaque LLM_NOT_CONFIGURED at runtime.
 */
export async function setAiRoute(
  env: Env,
  input: { mode?: unknown; providerId?: unknown },
): Promise<AiRouteSetting> {
  const mode = input.mode === "pinned" ? "pinned" : "auto";
  if (mode === "auto") {
    const route: AiRouteSetting = { mode, providerId: "" };
    await setRuntimeSetting(env, "ai_route", { ...route });
    return route;
  }
  const providerId = typeof input.providerId === "string" ? input.providerId.trim() : "";
  if (!/^[a-z0-9][a-z0-9_-]{1,40}$/.test(providerId)) {
    throw new AdminConfigError(
      "AI_INVALID_PROVIDER",
      "Choose a provider before pinning managed AI.",
      400,
    );
  }
  const row = (
    await rows<AiProviderRow>(
      env,
      `/keres_ai_providers?provider_id=eq.${encodeURIComponent(providerId)}&select=*&limit=1`,
    )
  )[0];
  if (!row || !row.enabled) {
    throw new AdminConfigError(
      "AI_PROVIDER_UNAVAILABLE",
      "That provider is missing or disabled.",
      400,
    );
  }
  const apiKey = await secretValue(env, row.api_key_ref);
  if (!apiKey) {
    throw new AdminConfigError(
      "AI_PROVIDER_KEY_MISSING",
      "Save the provider API key before pinning managed AI.",
      400,
    );
  }
  const route: AiRouteSetting = { mode, providerId };
  await setRuntimeSetting(env, "ai_route", { ...route });
  return route;
}

export async function loadManagedProviders(env: Env): Promise<ManagedProviderConfig[]> {
  const [found, route] = await Promise.all([
    rows<AiProviderRow>(env, "/keres_ai_providers?enabled=eq.true&select=*&order=priority.asc"),
    getRuntimeSetting<{ mode?: string; providerId?: string }>(env, "ai_route"),
  ]);
  const pinned =
    route?.mode === "pinned" && route.providerId
      ? found.filter((row) => row.provider_id === route.providerId)
      : found;
  const out: ManagedProviderConfig[] = [];
  for (const row of pinned) {
    const apiKey = await secretValue(env, row.api_key_ref);
    if (!apiKey) continue;
    out.push({
      id: row.provider_id,
      label: row.label,
      baseUrl: normalizeAiBaseUrl(row.base_url),
      model: row.model,
      apiKey,
      supportsZdr: row.supports_zdr,
      timeoutMs: row.timeout_ms,
    });
  }
  return out;
}

export interface AiToolProbe {
  scenario: string;
  ok: boolean;
  status: number;
  message: string;
}

function redactProviderText(value: string): string {
  return value
    .replace(/\b(sk-[A-Za-z0-9_-]{8,}|AIza[0-9A-Za-z_-]{8,})\b/g, "[redacted]")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 240);
}

function targetSchema(withOneOf: boolean): Record<string, unknown> {
  if (!withOneOf) {
    return {
      type: "object",
      properties: { ref: { type: "string" }, selector: { type: "string" } },
    };
  }
  return {
    type: "object",
    oneOf: [
      { type: "object", properties: { ref: { type: "string" } }, required: ["ref"] },
      { type: "object", properties: { selector: { type: "string" } }, required: ["selector"] },
    ],
  };
}

/**
 * Diagnoses whether a managed provider accepts the exact tool shapes Keres
 * sends. Never returns the provider key; optional baseUrl lets the operator
 * compare the current and legacy endpoints without changing stored config.
 */
export async function testAiProviderTools(
  env: Env,
  providerId: string,
  options: { baseUrl?: string } = {},
  fetchImpl: typeof fetch = fetch,
): Promise<{ baseUrl: string; model: string; probes: AiToolProbe[] }> {
  const row = (
    await rows<AiProviderRow>(
      env,
      `/keres_ai_providers?provider_id=eq.${encodeURIComponent(providerId)}&select=*&limit=1`,
    )
  )[0];
  if (!row) throw new AdminConfigError("AI_NOT_FOUND", "Provider not found.", 404);
  const apiKey = await secretValue(env, row.api_key_ref);
  if (!apiKey) {
    throw new AdminConfigError(
      "AI_KEY_MISSING",
      "Save the provider API key before testing tools.",
      400,
    );
  }
  const baseUrl = normalizeAiBaseUrl(options.baseUrl?.trim() || row.base_url);
  if (!baseUrl.startsWith("https://")) {
    throw new AdminConfigError("AI_INVALID_URL", "Provider base URL must use https://");
  }
  const model =
    row.model ||
    (Array.isArray(row.available_models) ? String(row.available_models[0]?.id ?? "") : "");
  if (!model) {
    throw new AdminConfigError("AI_MODEL_MISSING", "Choose a provider model first.", 400);
  }
  const tool = (name: string, target: Record<string, unknown>, required = true) => ({
    type: "function",
    function: {
      name,
      description: "Keres tool-schema compatibility probe.",
      parameters: {
        type: "object",
        properties: { target },
        ...(required ? { required: ["target"] } : {}),
      },
    },
  });
  const scenarios: Array<{ name: string; tools: unknown[] }> = [
    {
      name: "simple",
      tools: [
        {
          type: "function",
          function: {
            name: "keres_probe",
            description: "Return ok.",
            parameters: {
              type: "object",
              properties: { ok: { type: "boolean" } },
              required: ["ok"],
            },
          },
        },
      ],
    },
    { name: "oneOf_target", tools: [tool("keres_target_probe", targetSchema(true))] },
    { name: "flat_target", tools: [tool("keres_target_probe", targetSchema(false))] },
    {
      name: "tool_count_45",
      tools: Array.from({ length: 45 }, (_, index) =>
        tool("keres_tool_" + String(index + 1), {
          type: "object",
          properties: { value: { type: "string" } },
        }),
      ),
    },
  ];
  const probes: AiToolProbe[] = [];
  for (const scenario of scenarios) {
    let status = 0;
    let message = "";
    try {
      const response = await fetchImpl(baseUrl.replace(/\/$/, "") + "/chat/completions", {
        method: "POST",
        headers: {
          authorization: "Bearer " + apiKey,
          "content-type": "application/json",
          ...(baseUrl.includes("opencode.ai")
            ? {
                "x-opencode-session": "keres-tool-probe-" + Date.now(),
                "x-opencode-client": "keres",
              }
            : {}),
        },
        body: JSON.stringify({
          model,
          messages: [
            {
              role: "user",
              content: "Call the available Keres probe tool exactly once and return its result.",
            },
          ],
          tools: scenario.tools,
          max_tokens: 2048,
          temperature: 0,
        }),
      });
      status = response.status;
      const body = await response.text();
      message = body ? redactProviderText(body) : response.ok ? "Provider answered." : "";
    } catch {
      message = "Could not reach the provider.";
    }
    probes.push({ scenario: scenario.name, ok: status >= 200 && status < 300, status, message });
  }
  return { baseUrl, model, probes };
}

export async function testAiProvider(
  env: Env,
  providerId: string,
  fetchImpl: typeof fetch = fetch,
): Promise<{ ok: boolean; status: number; latencyMs: number; message: string }> {
  const row = (
    await rows<AiProviderRow>(
      env,
      `/keres_ai_providers?provider_id=eq.${encodeURIComponent(providerId)}&select=*&limit=1`,
    )
  )[0];
  if (!row) throw new AdminConfigError("AI_NOT_FOUND", "Provider not found.", 404);
  const apiKey = await secretValue(env, row.api_key_ref);
  if (!apiKey) {
    const message = `No secret found for ${row.api_key_ref || "this provider"}.`;
    await write(
      env,
      "keres_ai_providers",
      { last_test_ms: Date.now(), last_test_status: message },
      "PATCH",
      `?provider_id=eq.${encodeURIComponent(providerId)}`,
    );
    return { ok: false, status: 0, latencyMs: 0, message };
  }
  const started = Date.now();
  try {
    const response = await fetchImpl(`${row.base_url.replace(/\/$/, "")}/chat/completions`, {
      method: "POST",
      headers: {
        authorization: `Bearer ${apiKey}`,
        "content-type": "application/json",
        ...(row.base_url.includes("opencode.ai")
          ? { "x-opencode-session": `keres-admin-test-${Date.now()}`, "x-opencode-client": "keres" }
          : {}),
      },
      body: JSON.stringify({
        model: row.model || row.available_models?.[0]?.id || "deepseek-chat",
        messages: [{ role: "user", content: "Reply with OK." }],
        max_tokens: 4,
      }),
    });
    const latencyMs = Date.now() - started;
    const ok = response.ok;
    const message = ok ? "Provider answered." : `Provider returned ${response.status}.`;
    await write(
      env,
      "keres_ai_providers",
      { last_test_ms: Date.now(), last_test_status: message },
      "PATCH",
      `?provider_id=eq.${encodeURIComponent(providerId)}`,
    );
    await audit(env, {
      action: "ai.provider.test",
      target: providerId,
      detail: { ok, status: response.status },
    });
    return { ok, status: response.status, latencyMs, message };
  } catch {
    const message = "Could not reach the provider.";
    await write(
      env,
      "keres_ai_providers",
      { last_test_ms: Date.now(), last_test_status: message },
      "PATCH",
      `?provider_id=eq.${encodeURIComponent(providerId)}`,
    );
    return { ok: false, status: 0, latencyMs: Date.now() - started, message };
  }
}

interface OrgRow {
  org_id: string;
  name: string;
  plan: string;
  owner_account_id: string;
  created_at: string;
}

interface BillingRow {
  org_id: string;
  plan_sku: string;
  provider: string;
  status: string;
  period_end_ms: number;
  workspace_limit: number;
}

export interface AdminOrgView {
  orgId: string;
  name: string;
  plan: string;
  ownerAccountId: string;
  createdAt: string;
  billing: {
    sku: string;
    provider: string;
    status: string;
    periodEndMs: number;
    workspaceLimit: number;
  };
  wallet: { balanceCredits: number; reservedCredits: number };
  memberCount: number;
  workspaces: Array<{ id: string; name: string; status: string; personal: boolean }>;
}

export async function listAdminOrgs(env: Env, search = "", limit = 100): Promise<AdminOrgView[]> {
  const term = search.trim().toLowerCase().slice(0, 80);
  const cap = Math.max(1, Math.min(500, Math.floor(limit)));
  const [orgs, billing, wallets, members, workspaces] = await Promise.all([
    rows<OrgRow>(env, `/keres_organizations?select=*&order=created_at.desc&limit=${cap}`),
    rows<BillingRow>(env, "/keres_org_billing?select=*&limit=2000"),
    rows<{ org_id: string; balance_credits: number; reserved_credits: number }>(
      env,
      "/keres_credit_wallets?select=*&limit=2000",
    ),
    rows<{ org_id: string }>(env, "/keres_memberships?select=org_id&status=eq.active&limit=5000"),
    rows<{
      workspace_id: string;
      org_id: string;
      name: string;
      status: string;
      settings: { personal?: boolean };
    }>(env, "/keres_workspaces?select=workspace_id,org_id,name,status,settings&limit=5000"),
  ]);
  const billingOf = new Map(billing.map((row) => [row.org_id, row]));
  const walletOf = new Map(wallets.map((row) => [row.org_id, row]));
  const membersOf = new Map<string, number>();
  for (const row of members) membersOf.set(row.org_id, (membersOf.get(row.org_id) ?? 0) + 1);
  return orgs
    .filter(
      (org) =>
        !term || org.name.toLowerCase().includes(term) || org.org_id.toLowerCase().includes(term),
    )
    .map((org) => {
      const bill = billingOf.get(org.org_id);
      const wallet = walletOf.get(org.org_id);
      return {
        orgId: org.org_id,
        name: org.name,
        plan: org.plan,
        ownerAccountId: org.owner_account_id,
        createdAt: org.created_at,
        billing: {
          sku: bill?.plan_sku ?? "plan_free",
          provider: bill?.provider ?? "",
          status: bill?.status ?? "inactive",
          periodEndMs: bill?.period_end_ms ?? 0,
          workspaceLimit: bill?.workspace_limit ?? 1,
        },
        wallet: {
          balanceCredits: wallet?.balance_credits ?? 0,
          reservedCredits: wallet?.reserved_credits ?? 0,
        },
        memberCount: membersOf.get(org.org_id) ?? 0,
        workspaces: workspaces
          .filter((workspace) => workspace.org_id === org.org_id)
          .map((workspace) => ({
            id: workspace.workspace_id,
            name: workspace.name,
            status: workspace.status,
            personal: workspace.settings?.personal === true,
          })),
      };
    });
}

export async function grantOrgPlan(
  env: Env,
  credits: CreditService,
  orgId: string,
  sku: BillingSku,
  days: number,
  nowMs: number,
): Promise<{ plan: string; creditsGranted: number; periodEndMs: number }> {
  if (sku !== "plan_plus" && sku !== "plan_pro") {
    throw new AdminConfigError("ORG_INVALID_PLAN", "Choose plan_plus or plan_pro.");
  }
  const plan = sku === "plan_pro" ? "pro" : "plus";
  const product = productFor(sku);
  const periodEndMs = days > 0 ? nowMs + days * 86_400_000 : 0;
  const ok = await write(env, "keres_org_billing", {
    org_id: orgId,
    plan_sku: sku,
    provider: "manual",
    external_customer_id: "",
    external_subscription_id: `admin:${nowMs}`,
    status: "active",
    period_start_ms: nowMs,
    period_end_ms: periodEndMs,
    workspace_limit: product.workspaceLimit,
    updated_at: new Date(nowMs).toISOString(),
  });
  if (!ok)
    throw new AdminConfigError("ORG_GRANT_FAILED", "Could not update organization billing.", 500);
  await write(
    env,
    "keres_organizations",
    { plan, updated_at: new Date(nowMs).toISOString() },
    "PATCH",
    `?org_id=eq.${encodeURIComponent(orgId)}`,
  );
  const members = await rows<{ account_id: string }>(
    env,
    `/keres_memberships?org_id=eq.${encodeURIComponent(orgId)}&status=eq.active&select=account_id`,
  );
  for (const member of members) {
    await setAccountPlan(env, member.account_id, plan, days, nowMs);
  }
  if (product.credits > 0) {
    await credits.replacePlan({
      orgId,
      credits: product.credits,
      sourceRef: `admin:${sku}:${nowMs}`,
      expiresAtMs: periodEndMs > 0 ? periodEndMs + 3 * 86_400_000 : 0,
      idempotencyKey: `admin:plan:${orgId}:${sku}:${nowMs}`,
    });
  }
  await audit(env, {
    action: "org.plan.grant",
    orgId,
    target: orgId,
    detail: { sku, days, credits: product.credits },
  });
  return { plan: sku, creditsGranted: product.credits, periodEndMs };
}

export async function revokeOrgPlan(
  env: Env,
  credits: CreditService,
  orgId: string,
  nowMs: number,
): Promise<void> {
  await write(env, "keres_org_billing", {
    org_id: orgId,
    plan_sku: "plan_free",
    provider: "manual",
    status: "inactive",
    period_start_ms: nowMs,
    period_end_ms: 0,
    workspace_limit: 1,
    updated_at: new Date(nowMs).toISOString(),
  });
  await write(
    env,
    "keres_organizations",
    { plan: "free", updated_at: new Date(nowMs).toISOString() },
    "PATCH",
    `?org_id=eq.${encodeURIComponent(orgId)}`,
  );
  const members = await rows<{ account_id: string }>(
    env,
    `/keres_memberships?org_id=eq.${encodeURIComponent(orgId)}&status=eq.active&select=account_id`,
  );
  for (const member of members) {
    await setAccountPlan(env, member.account_id, "free", 0, nowMs);
  }
  const summary = await credits.summary(orgId);
  for (const lot of summary.lots) {
    if (lot.sourceKind === "plan" && !lot.revokedAtMs && lot.creditsRemaining > 0) {
      await credits.revokeLot(orgId, "plan", lot.sourceRef);
    }
  }
  await audit(env, { action: "org.plan.revoke", orgId, target: orgId });
}

export async function addOrgCredits(
  env: Env,
  credits: CreditService,
  orgId: string,
  amount: number,
  reason: string,
  nowMs: number,
): Promise<number> {
  const safe = Math.floor(amount);
  if (!Number.isFinite(safe) || safe <= 0 || safe > 10_000_000) {
    throw new AdminConfigError("ORG_INVALID_CREDITS", "Credits must be between 1 and 10,000,000.");
  }
  const key = `admin:credits:${orgId}:${nowMs}`;
  const wallet = await credits.topUp(orgId, safe, key);
  await audit(env, {
    action: "org.credits.add",
    orgId,
    target: orgId,
    detail: { credits: safe, reason: reason.slice(0, 240), balance: wallet.balanceCredits },
  });
  return wallet.balanceCredits;
}

export interface AdminLedgerEntryView {
  entryId: string;
  orgId: string;
  workspaceId: string;
  runId: string;
  kind: string;
  credits: number;
  balanceAfter: number;
  idempotencyKey: string;
  createdAt: string;
  lotId: string;
  providerRef: string;
  actorType: string;
  actorId: string;
  reason: string;
  holdId: string;
  jobId: string;
  sessionId: string;
  provider: string;
  providerCostMicros: number;
  retailCostMicros: number;
  breakdown: Record<string, unknown>;
}

export interface AdminOrgLedgerView {
  orgId: string;
  wallet: { balanceCredits: number; reservedCredits: number; updatedAt: string };
  invariants: Record<string, unknown> | null;
  lots: Array<Record<string, unknown>>;
  holds: Array<Record<string, unknown>>;
  ledger: AdminLedgerEntryView[];
  jobs: Array<Record<string, unknown>>;
  sessions: Array<Record<string, unknown>>;
  usage: Array<Record<string, unknown>>;
}

export interface AdminLedgerOverview {
  totals: {
    organizations: number;
    balanceCredits: number;
    reservedCredits: number;
    activeLotCredits: number;
    activeHoldCredits: number;
    ledgerBalance: number;
    lotDriftOrgs: number;
    holdDriftOrgs: number;
    ledgerDriftOrgs: number;
  };
  organizations: Array<Record<string, unknown>>;
}

function adminLedgerEntry(row: Record<string, unknown>): AdminLedgerEntryView {
  return {
    entryId: String(row.entry_id ?? ""),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    runId: String(row.run_id ?? ""),
    kind: String(row.kind ?? ""),
    credits: Number(row.credits) || 0,
    balanceAfter: Number(row.balance_after) || 0,
    idempotencyKey: String(row.idempotency_key ?? ""),
    createdAt: String(row.created_at ?? ""),
    lotId: String(row.lot_id ?? ""),
    providerRef: String(row.provider_ref ?? ""),
    actorType: String(row.actor_type ?? "system"),
    actorId: String(row.actor_id ?? ""),
    reason: String(row.reason ?? ""),
    holdId: String(row.hold_id ?? ""),
    jobId: String(row.job_id ?? ""),
    sessionId: String(row.session_id ?? ""),
    provider: String(row.provider ?? ""),
    providerCostMicros: Number(row.provider_cost_micros) || 0,
    retailCostMicros: Number(row.retail_cost_micros) || 0,
    breakdown: (row.breakdown as Record<string, unknown>) ?? {},
  };
}

export async function getAdminOrgLedger(
  env: Env,
  orgId: string,
  limit = 250,
): Promise<AdminOrgLedgerView> {
  const cap = Math.max(1, Math.min(500, Math.floor(limit)));
  const encoded = encodeURIComponent(orgId);
  const [wallets, lots, holds, ledger, jobs, sessions, usage, invariants] = await Promise.all([
    rows<Record<string, unknown>>(
      env,
      `/keres_credit_wallets?org_id=eq.${encoded}&select=*&limit=1`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_credit_lots?org_id=eq.${encoded}&select=*&order=created_at_ms.asc`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_credit_holds?org_id=eq.${encoded}&select=*&order=created_at.desc&limit=${cap}`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_credit_ledger?org_id=eq.${encoded}&select=*&order=created_at.desc&limit=${cap}`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_cloud_jobs?org_id=eq.${encoded}&select=job_id,org_id,workspace_id,machine_id,task_id,occurrence_id,kind,state,created_at,started_at,finished_at,error_code,task_name,schedule_label&order=created_at.desc&limit=${cap}`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_cloud_sessions?org_id=eq.${encoded}&select=session_id,org_id,workspace_id,machine_id,state,connected_at,last_seen_at,expires_at,created_at&order=created_at.desc&limit=${cap}`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/keres_cloud_usage?org_id=eq.${encoded}&select=id,org_id,workspace_id,machine_id,job_id,kind,started_at,ended_at,seconds&order=started_at.desc&limit=${cap}`,
    ),
    rows<Record<string, unknown>>(
      env,
      `/v_org_credit_invariants?org_id=eq.${encoded}&select=*&limit=1`,
    ),
  ]);
  const wallet = wallets[0] ?? {};
  return {
    orgId,
    wallet: {
      balanceCredits: Number(wallet.balance_credits) || 0,
      reservedCredits: Number(wallet.reserved_credits) || 0,
      updatedAt: String(wallet.updated_at ?? ""),
    },
    invariants: invariants[0] ?? null,
    lots,
    holds,
    ledger: ledger.map(adminLedgerEntry),
    jobs,
    sessions,
    usage,
  };
}

export async function getAdminLedgerOverview(env: Env): Promise<AdminLedgerOverview> {
  const [invariants, wallets] = await Promise.all([
    rows<Record<string, unknown>>(env, "/v_org_credit_invariants?select=*&limit=5000"),
    rows<Record<string, unknown>>(env, "/keres_credit_wallets?select=org_id&limit=5000"),
  ]);
  let balanceCredits = 0;
  let reservedCredits = 0;
  let activeLotCredits = 0;
  let activeHoldCredits = 0;
  let ledgerBalance = 0;
  let lotDriftOrgs = 0;
  let holdDriftOrgs = 0;
  let ledgerDriftOrgs = 0;
  for (const row of invariants) {
    balanceCredits += Number(row.balance_credits) || 0;
    reservedCredits += Number(row.reserved_credits) || 0;
    activeLotCredits += Number(row.active_lot_credits) || 0;
    activeHoldCredits += Number(row.active_hold_credits) || 0;
    ledgerBalance += Number(row.ledger_balance) || 0;
    if ((Number(row.lot_drift) || 0) !== 0) lotDriftOrgs += 1;
    if ((Number(row.hold_drift) || 0) !== 0) holdDriftOrgs += 1;
    if ((Number(row.ledger_drift) || 0) !== 0) ledgerDriftOrgs += 1;
  }
  return {
    totals: {
      organizations: wallets.length,
      balanceCredits,
      reservedCredits,
      activeLotCredits,
      activeHoldCredits,
      ledgerBalance,
      lotDriftOrgs,
      holdDriftOrgs,
      ledgerDriftOrgs,
    },
    organizations: invariants,
  };
}

export async function getAdminLedgerEntry(
  env: Env,
  entryId: string,
): Promise<AdminLedgerEntryView | null> {
  const found = await rows<Record<string, unknown>>(
    env,
    `/keres_credit_ledger?entry_id=eq.${encodeURIComponent(entryId)}&select=*&limit=1`,
  );
  return found[0] ? adminLedgerEntry(found[0]) : null;
}
export interface AdminAuditEvent {
  eventId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  actor: string;
  action: string;
  target: string;
  detail: Record<string, unknown>;
  atMs: number;
}

export async function audit(
  env: Env,
  input: {
    action: string;
    target?: string;
    accountId?: string;
    orgId?: string;
    workspaceId?: string;
    actor?: string;
    detail?: Record<string, unknown>;
  },
): Promise<void> {
  const now = Date.now();
  const ok = await write(env, "keres_admin_audit", {
    event_id: `aa_${now}_${Math.random().toString(36).slice(2, 10)}`,
    account_id: input.accountId ?? "",
    org_id: input.orgId ?? "",
    workspace_id: input.workspaceId ?? "",
    actor: input.actor ?? "operator",
    action: input.action,
    target: input.target ?? "",
    detail: input.detail ?? {},
    at_ms: now,
  });
  if (!ok && configured(env)) {
    throw new AdminConfigError(
      "AUDIT_WRITE_FAILED",
      "The operator audit record could not be written; the action was not applied.",
      503,
    );
  }
}

export async function listAdminAudit(
  env: Env,
  filters: {
    action?: string;
    orgId?: string;
    accountId?: string;
    workspaceId?: string;
    actor?: string;
    fromMs?: number;
    toMs?: number;
    limit?: number;
  } = {},
): Promise<AdminAuditEvent[]> {
  const limit = Math.max(1, Math.min(500, Math.floor(filters.limit ?? 100)));
  const query: string[] = ["select=*", "order=at_ms.desc", `limit=${limit}`];
  if (filters.action) query.push(`action=eq.${encodeURIComponent(filters.action)}`);
  if (filters.orgId) query.push(`org_id=eq.${encodeURIComponent(filters.orgId)}`);
  if (filters.accountId) query.push(`account_id=eq.${encodeURIComponent(filters.accountId)}`);
  if (filters.workspaceId) query.push(`workspace_id=eq.${encodeURIComponent(filters.workspaceId)}`);
  if (filters.actor) query.push(`actor=eq.${encodeURIComponent(filters.actor)}`);
  if (filters.fromMs) query.push(`at_ms=gte.${Math.floor(filters.fromMs)}`);
  if (filters.toMs) query.push(`at_ms=lte.${Math.floor(filters.toMs)}`);
  const found = await rows<{
    event_id: string;
    account_id: string;
    org_id: string;
    workspace_id: string;
    actor: string;
    action: string;
    target: string;
    detail: Record<string, unknown>;
    at_ms: number;
  }>(env, `/keres_admin_audit?${query.join("&")}`);
  return found.map((row) => ({
    eventId: row.event_id,
    accountId: row.account_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    actor: row.actor,
    action: row.action,
    target: row.target,
    detail: row.detail ?? {},
    atMs: row.at_ms,
  }));
}

// --- Email/SMTP configuration (vault-backed) ------------------------------

const DEFAULT_SMTP_FROM = "verify@mail.keresruntime.com";
const DEFAULT_EMAIL_FROM = "notifications@keresruntime.com";
const DEFAULT_LEAD_TO = "hello@keresruntime.com";
const DEFAULT_REPLY_TO = "hello@keresruntime.com";

export interface SmtpStatusView {
  host: string;
  port: string;
  username: string;
  from: string;
  configured: boolean;
  passwordConfigured: boolean;
  managementTokenConfigured: boolean;
  leadSender: string;
  leadRecipient: string;
  leadTransportConfigured: boolean;
  replyTo: string;
  authFrom: string;
  hookConfigured: boolean;
}

export async function smtpStatus(env: Env): Promise<SmtpStatusView> {
  const host = (await secretValue(env, "SMTP_HOST")).trim();
  const port = (await secretValue(env, "SMTP_PORT")).trim() || "587";
  const username = (await secretValue(env, "SMTP_USERNAME")).trim();
  const password = (await secretValue(env, "SMTP_PASSWORD")).trim();
  const from = (await secretValue(env, "SMTP_FROM")).trim() || DEFAULT_SMTP_FROM;
  const leadSender =
    (await secretValue(env, "LEAD_FROM")).trim() ||
    (await secretValue(env, "EMAIL_FROM")).trim() ||
    DEFAULT_EMAIL_FROM;
  const authFrom =
    (await secretValue(env, "AUTH_EMAIL_FROM")).trim() ||
    (await secretValue(env, "EMAIL_FROM")).trim() ||
    leadSender;
  const replyTo = (await secretValue(env, "EMAIL_REPLY_TO")).trim() || DEFAULT_REPLY_TO;
  const leadRecipient = (await secretValue(env, "LEAD_NOTIFY_TO")).trim() || DEFAULT_LEAD_TO;
  const managementToken = (await secretValue(env, "SUPABASE_MANAGEMENT_TOKEN")).trim();
  const hookSecret = (await secretValue(env, "SEND_EMAIL_HOOK_SECRET")).trim();
  return {
    host,
    port,
    username,
    from,
    configured: Boolean(host && username && password),
    passwordConfigured: Boolean(password),
    managementTokenConfigured: Boolean(managementToken),
    leadSender,
    leadRecipient,
    leadTransportConfigured: Boolean(env.LEAD_EMAIL || env.BREVO_API_KEY),
    replyTo,
    authFrom,
    hookConfigured: Boolean(hookSecret),
  };
}

function supabaseProjectRef(env: Env): string {
  const explicit = (env.SUPABASE_PROJECT_REF ?? "").trim();
  if (/^[a-z0-9]{10,40}$/i.test(explicit)) return explicit;
  try {
    const host = new URL(env.SUPABASE_URL ?? "").hostname;
    const match = /^([a-z0-9-]+)\.supabase\.co$/i.exec(host);
    if (match) return match[1];
  } catch {
    // report below
  }
  return "";
}

/**
 * Applies the vault SMTP settings to Supabase Auth's custom SMTP mailer.
 * Supabase PATCH validates the full mailer block; partial patches wipe fields,
 * so preserve every smtp_* value currently configured and override it.
 */
export async function applySmtpToSupabaseAuth(
  env: Env,
  fetchImpl: typeof fetch = fetch,
): Promise<{ ok: boolean; message: string; status: SmtpStatusView }> {
  const status = await smtpStatus(env);
  const password = (await secretValue(env, "SMTP_PASSWORD")).trim();
  if (!status.host || !status.username || !password) {
    throw new AdminConfigError(
      "SMTP_NOT_CONFIGURED",
      "Save SMTP host, login, and password in the vault first.",
      400,
    );
  }
  const portNumber = Number(status.port);
  if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
    throw new AdminConfigError("SMTP_PORT_INVALID", "SMTP port must be a number from 1 to 65535.");
  }
  if (!/^[^\s@]{1,128}@[^\s@]{1,128}\.[^\s@]{2,}$/.test(status.from)) {
    throw new AdminConfigError("SMTP_FROM_INVALID", "SMTP sender must be a valid email address.");
  }
  const token = (await secretValue(env, "SUPABASE_MANAGEMENT_TOKEN")).trim();
  if (!token) {
    throw new AdminConfigError(
      "SUPABASE_MANAGEMENT_TOKEN_MISSING",
      "Save SUPABASE_MANAGEMENT_TOKEN in the vault to apply SMTP to sign-in mail.",
      400,
    );
  }
  const projectRef = supabaseProjectRef(env);
  if (!projectRef) {
    throw new AdminConfigError(
      "SUPABASE_PROJECT_REF_MISSING",
      "Could not determine the Supabase project ref from SUPABASE_URL.",
      400,
    );
  }
  const base = `https://api.supabase.com/v1/projects/${encodeURIComponent(projectRef)}/config/auth`;
  const authHeaders = {
    Authorization: `Bearer ${token}`,
    "Content-Type": "application/json",
  };
  let current: Record<string, unknown> = {};
  try {
    const res = await fetchImpl(base, { headers: authHeaders });
    if (!res.ok) {
      throw new AdminConfigError(
        "SUPABASE_AUTH_CONFIG_READ_FAILED",
        `Supabase rejected the management token (${res.status}).`,
        502,
      );
    }
    const body = (await res.json().catch(() => ({}))) as Record<string, unknown>;
    current = body && typeof body === "object" ? body : {};
  } catch (error) {
    if (error instanceof AdminConfigError) throw error;
    throw new AdminConfigError(
      "SUPABASE_UNREACHABLE",
      "Could not reach the Supabase Management API.",
      502,
    );
  }
  const hookSecret = (await secretValue(env, "SEND_EMAIL_HOOK_SECRET")).trim();
  const mailer: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(current)) {
    if (
      key.startsWith("smtp_") ||
      key === "rate_limit_email_sent" ||
      key.startsWith("hook_send_email_")
    ) {
      mailer[key] = value;
    }
  }
  mailer.smtp_host = status.host;
  mailer.smtp_port = String(portNumber);
  mailer.smtp_user = status.username;
  mailer.smtp_pass = password;
  mailer.smtp_admin_email = status.from;
  mailer.smtp_sender_name = "Keres";
  if (mailer.rate_limit_email_sent === undefined) mailer.rate_limit_email_sent = 30;
  if (hookSecret) {
    const hookUri =
      (await secretValue(env, "AUTH_HOOK_URI")).trim() ||
      (env.PUBLIC_ORIGIN?.trim().replace(/\/+$/, "") || "https://api.keresruntime.com") +
        "/v1/auth/send-email";
    mailer.hook_send_email_enabled = true;
    mailer.hook_send_email_uri = hookUri;
    mailer.hook_send_email_secrets = hookSecret;
  }
  let patch: Response;
  try {
    patch = await fetchImpl(base, {
      method: "PATCH",
      headers: authHeaders,
      body: JSON.stringify(mailer),
    });
  } catch {
    throw new AdminConfigError(
      "SUPABASE_UNREACHABLE",
      "Supabase did not answer the SMTP update.",
      502,
    );
  }
  if (!patch.ok) {
    throw new AdminConfigError(
      "SUPABASE_SMTP_UPDATE_FAILED",
      `Supabase rejected the SMTP settings (${patch.status}).`,
      502,
    );
  }
  // Confirm the non-secret fields after the one-minute propagation window
  // starts; the dashboard polls status again if it is still settling.
  let verified = true;
  try {
    const check = await fetchImpl(base, { headers: authHeaders });
    if (check.ok) {
      const body = (await check.json().catch(() => ({}))) as Record<string, unknown>;
      verified =
        String(body.smtp_host ?? "") === status.host &&
        String(body.smtp_port ?? "") === String(portNumber) &&
        String(body.smtp_user ?? "") === status.username &&
        String(body.smtp_admin_email ?? "") === status.from &&
        (!hookSecret || body.hook_send_email_enabled === true);
    }
  } catch {
    verified = false;
  }
  await audit(env, {
    action: "smtp.apply",
    target: "supabase-auth",
    detail: {
      host: status.host,
      port: String(portNumber),
      user: status.username,
      from: status.from,
      verified,
    },
  });
  invalidateVaultCache();
  return {
    ok: true,
    message: verified
      ? "Email settings applied to sign-in mail (SMTP + Reply-To Send Email Hook). Supabase may take about a minute to propagate."
      : "Email settings sent to Supabase, but the immediate readback did not match yet. Check again shortly.",
    status,
  };
}
