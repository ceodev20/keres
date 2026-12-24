// Admin-only provisioning for the single Composio project webhook subscription.
// Uses the platform Composio key from the vault/env and stores the returned
// signing secret back into the admin vault. Secrets never leave this module.

import type { Env } from "./types.js";
import { AdminConfigError, listVault, putVault } from "./admin-console.js";

const COMPOSIO_BASE = "https://backend.composio.dev/api/v3.1";

export class ComposioAdminError extends Error {
  constructor(
    public code: string,
    message: string,
    public status = 502,
  ) {
    super(message);
  }
}

function publicOrigin(env: Env): string {
  const configured = env.PUBLIC_ORIGIN?.trim().replace(/\/$/, "");
  if (configured && /^https:\/\//i.test(configured)) return configured;
  return env.KERES_ENVIRONMENT === "staging"
    ? "https://staging-api.keresruntime.com"
    : "https://api.keresruntime.com";
}

function items(body: unknown): Array<Record<string, unknown>> {
  if (Array.isArray(body)) return body as Array<Record<string, unknown>>;
  if (!body || typeof body !== "object") return [];
  const record = body as Record<string, unknown>;
  for (const key of ["items", "data", "subscriptions", "webhook_subscriptions"]) {
    if (Array.isArray(record[key])) return record[key] as Array<Record<string, unknown>>;
  }
  if (record.webhook_subscription && typeof record.webhook_subscription === "object") {
    return [record.webhook_subscription as Record<string, unknown>];
  }
  if (record.id) return [record];
  return [];
}

function str(item: Record<string, unknown>, keys: string[]): string {
  for (const key of keys) {
    if (typeof item[key] === "string" && item[key]) return String(item[key]);
  }
  return "";
}

function secretOf(body: unknown): string {
  if (!body || typeof body !== "object") return "";
  const record = body as Record<string, unknown>;
  const direct = str(record, ["secret", "signing_secret", "signingSecret", "webhook_secret"]);
  if (direct) return direct;
  for (const key of ["subscription", "webhook_subscription", "data"]) {
    const nested = record[key];
    if (nested && typeof nested === "object") {
      const found = secretOf(nested);
      if (found) return found;
    }
  }
  return "";
}

function randomKey(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

async function composio(
  env: Env,
  method: string,
  path: string,
  body: unknown | undefined,
  fetchImpl: typeof fetch,
): Promise<Record<string, unknown>> {
  const key = env.COMPOSIO_API_KEY?.trim();
  if (!key) {
    throw new ComposioAdminError(
      "COMPOSIO_NOT_CONFIGURED",
      "Set COMPOSIO_API_KEY in the admin vault before provisioning webhooks.",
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
    response = await fetchImpl(`${COMPOSIO_BASE}${path}`, init);
  } catch {
    throw new ComposioAdminError(
      "COMPOSIO_UNREACHABLE",
      "Composio could not be reached from this deployment.",
      502,
    );
  }
  const text = await response.text().catch(() => "");
  if (!response.ok) {
    if (response.status === 409) {
      return { conflict: true, status: 409 };
    }
    throw new ComposioAdminError(
      response.status === 401 || response.status === 403
        ? "COMPOSIO_KEY_INVALID"
        : "COMPOSIO_WEBHOOK_FAILED",
      response.status === 401 || response.status === 403
        ? "Composio rejected the stored platform key."
        : "Composio could not complete the webhook request.",
      response.status === 401 || response.status === 403 ? 502 : 502,
    );
  }
  if (!text.trim()) return {};
  try {
    const parsed = JSON.parse(text) as unknown;
    return parsed && typeof parsed === "object" ? (parsed as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

export async function ensureComposioWebhook(
  env: Env,
  options: { replace?: boolean } = {},
  fetchImpl: typeof fetch = fetch,
): Promise<Record<string, unknown>> {
  const origin = publicOrigin(env);
  const webhookUrl = `${origin}/v1/webhooks/composio`;
  const enabledEvents = ["composio.trigger.message"];

  const listed = await composio(env, "GET", "/webhook_subscriptions", undefined, fetchImpl);
  if ((listed as { conflict?: boolean }).conflict) {
    throw new ComposioAdminError("COMPOSIO_WEBHOOK_FAILED", "Could not list Composio webhooks.", 502);
  }
  const existing = items(listed)[0];
  if (existing) {
    const existingUrl = str(existing, ["webhook_url", "webhookUrl", "url"]);
    const existingId = str(existing, ["id", "subscription_id", "subscriptionId"]);
    if (existingUrl && existingUrl !== webhookUrl && !options.replace) {
      throw new ComposioAdminError(
        "COMPOSIO_WEBHOOK_CONFLICT",
        `This Composio project already sends events to ${existingUrl}. Use replace to move it to ${webhookUrl}, or use a separate Composio project for this environment.`,
        409,
      );
    }
    if (!existingId) {
      throw new ComposioAdminError(
        "COMPOSIO_WEBHOOK_FAILED",
        "Composio returned a webhook subscription without an id.",
        502,
      );
    }
    const updated = await composio(
      env,
      "PATCH",
      `/webhook_subscriptions/${encodeURIComponent(existingId)}`,
      { webhook_url: webhookUrl, enabled_events: enabledEvents, version: "V3" },
      fetchImpl,
    );
    let secret = secretOf(updated) || secretOf(existing);
    if (!secret) {
      const fetched = await composio(
        env,
        "GET",
        `/webhook_subscriptions/${encodeURIComponent(existingId)}`,
        undefined,
        fetchImpl,
      );
      secret = secretOf(fetched);
    }
    if (!secret) {
      const rotated = await composio(
        env,
        "POST",
        `/webhook_subscriptions/${encodeURIComponent(existingId)}/rotate_secret`,
        {},
        fetchImpl,
      );
      secret = secretOf(rotated);
    }
    if (!secret) {
      throw new ComposioAdminError(
        "COMPOSIO_WEBHOOK_SECRET_MISSING",
        "Composio updated the webhook but did not return a signing secret.",
        502,
      );
    }
    await storeSecrets(env, secret);
    return {
      ok: true,
      action: "updated",
      subscriptionId: existingId,
      webhookUrl,
      enabledEvents,
      version: "V3",
      signingSecretStored: true,
    };
  }

  const created = await composio(
    env,
    "POST",
    "/webhook_subscriptions",
    { webhook_url: webhookUrl, enabled_events: enabledEvents, version: "V3" },
    fetchImpl,
  );
  if ((created as { conflict?: boolean }).conflict) {
    const relisted = await composio(env, "GET", "/webhook_subscriptions", undefined, fetchImpl);
    const conflict = items(relisted)[0];
    const conflictId = conflict ? str(conflict, ["id", "subscription_id", "subscriptionId"]) : "";
    if (conflict && conflictId) {
      const updated = await composio(
        env,
        "PATCH",
        `/webhook_subscriptions/${encodeURIComponent(conflictId)}`,
        { webhook_url: webhookUrl, enabled_events: enabledEvents, version: "V3" },
        fetchImpl,
      );
      const secret = secretOf(updated) || secretOf(conflict);
      if (secret) {
        await storeSecrets(env, secret);
        return {
          ok: true,
          action: "updated",
          subscriptionId: conflictId,
          webhookUrl,
          enabledEvents,
          version: "V3",
          signingSecretStored: true,
        };
      }
    }
    throw new ComposioAdminError(
      "COMPOSIO_WEBHOOK_FAILED",
      "Composio already has a webhook subscription that could not be reused.",
      409,
    );
  }
  const subscription = items(created)[0] ?? created;
  const subscriptionId = str(subscription, ["id", "subscription_id", "subscriptionId"]);
  const secret = secretOf(created);
  if (!secret) {
    throw new ComposioAdminError(
      "COMPOSIO_WEBHOOK_SECRET_MISSING",
      "Composio created the webhook but did not return a signing secret.",
      502,
    );
  }
  await storeSecrets(env, secret);
  return {
    ok: true,
    action: "created",
    subscriptionId,
    webhookUrl,
    enabledEvents,
    version: "V3",
    signingSecretStored: true,
  };
}

async function storeSecrets(env: Env, signingSecret: string): Promise<void> {
  const environment = env.KERES_ENVIRONMENT === "staging" ? "staging" : "production";
  try {
    await putVault(env, "COMPOSIO_WEBHOOK_SECRET", {
      value: signingSecret,
      environment,
      provider: "composio",
      label: "Composio project webhook signing secret",
      actor: "admin:composio-webhook",
    });
  } catch (error) {
    if (error instanceof AdminConfigError) throw error;
    throw new ComposioAdminError(
      "COMPOSIO_WEBHOOK_SECRET_STORE_FAILED",
      "The webhook was configured but its signing secret could not be stored in the vault.",
      500,
    );
  }
  const existing = await listVault(env).catch(() => []);
  const hasTriggerSecret =
    existing.some((entry) => entry.keyId === "KERES_TRIGGER_SECRET" && entry.status === "active") ||
    Boolean(env.KERES_TRIGGER_SECRET);
  if (!hasTriggerSecret) {
    await putVault(env, "KERES_TRIGGER_SECRET", {
      value: randomKey(),
      environment,
      provider: "keres-triggers",
      label: "Event trigger secret encryption key",
      actor: "admin:composio-webhook",
    }).catch(() => undefined);
  }
}
