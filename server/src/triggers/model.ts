// Event/webhook trigger domain model and pure helpers.
// Provider secrets never enter this module except through explicit
// encrypt/decrypt helpers; callers keep them server-side.

export type TriggerKind = "app_event" | "webhook";
export type TriggerProvider = "composio" | "custom";
export type TriggerState = "draft" | "active" | "paused" | "error";
export type TriggerEventStatus =
  | "sample"
  | "queued"
  | "duplicate"
  | "ignored"
  | "skipped"
  | "failed";

export interface TriggerSampleField {
  path: string;
  label: string;
  value: string;
  token: string;
}

export interface TaskTrigger {
  triggerId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  taskId: string;
  taskName: string;
  profileGroupId: string;
  name: string;
  kind: TriggerKind;
  provider: TriggerProvider;
  enabled: boolean;
  state: TriggerState;
  providerTriggerId: string;
  providerSlug: string;
  providerEventName: string;
  connectedAccountId: string;
  config: Record<string, unknown>;
  publicId: string;
  publicTokenHash: string;
  signingSecretCipher: string;
  sampleFields: TriggerSampleField[];
  samplePayload: unknown;
  sampleAtMs: number;
  overlapPolicy: "queue" | "skip";
  cooldownSeconds: number;
  maxPending: number;
  lastEventAtMs: number;
  lastError: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface TriggerEvent {
  eventId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  triggerId: string;
  provider: TriggerProvider;
  providerEventId: string;
  eventType: string;
  idempotencyKey: string;
  status: TriggerEventStatus;
  payload: unknown;
  variables: Record<string, string>;
  jobId: string;
  summary: string;
  receivedAtMs: number;
  createdAtMs: number;
}

export interface PublicTrigger {
  triggerId: string;
  workspaceId: string;
  taskId: string;
  taskName: string;
  profileGroupId: string;
  name: string;
  kind: TriggerKind;
  provider: TriggerProvider;
  enabled: boolean;
  state: TriggerState;
  providerSlug: string;
  providerEventName: string;
  connectedAccountId: string;
  providerTriggerId: string;
  publicId: string;
  sampleFields: TriggerSampleField[];
  sampleAtMs: number;
  overlapPolicy: "queue" | "skip";
  cooldownSeconds: number;
  maxPending: number;
  lastEventAtMs: number;
  lastError: string;
  createdAtMs: number;
  updatedAtMs: number;
}

export function publicTrigger(trigger: TaskTrigger, hookUrl = ""): PublicTrigger & { hookUrl?: string } {
  return {
    triggerId: trigger.triggerId,
    workspaceId: trigger.workspaceId,
    taskId: trigger.taskId,
    taskName: trigger.taskName,
    profileGroupId: trigger.profileGroupId,
    name: trigger.name,
    kind: trigger.kind,
    provider: trigger.provider,
    enabled: trigger.enabled,
    state: trigger.state,
    providerSlug: trigger.providerSlug,
    providerEventName: trigger.providerEventName,
    connectedAccountId: trigger.connectedAccountId,
    providerTriggerId: trigger.providerTriggerId,
    publicId: trigger.publicId,
    sampleFields: trigger.sampleFields,
    sampleAtMs: trigger.sampleAtMs,
    overlapPolicy: trigger.overlapPolicy,
    cooldownSeconds: trigger.cooldownSeconds,
    maxPending: trigger.maxPending,
    lastEventAtMs: trigger.lastEventAtMs,
    lastError: trigger.lastError,
    createdAtMs: trigger.createdAtMs,
    updatedAtMs: trigger.updatedAtMs,
    ...(hookUrl ? { hookUrl } : {}),
  };
}

export function newTriggerId(): string {
  return `trg_${randomToken(16)}`;
}

export function randomToken(bytes = 24): string {
  const data = new Uint8Array(bytes);
  crypto.getRandomValues(data);
  return Array.from(data, (byte) =>
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".charAt(byte % 64),
  ).join("");
}

export async function sha256Hex(value: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(value));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function base64Encode(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function base64Decode(value: string): Uint8Array {
  const binary = atob(value);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

async function secretKey(material: string): Promise<CryptoKey> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(material));
  return crypto.subtle.importKey("raw", digest, { name: "AES-GCM" }, false, [
    "encrypt",
    "decrypt",
  ]);
}

/** Encrypts a custom-hook signing secret with the deployment secret. */
export async function encryptTriggerSecret(secret: string, material: string): Promise<string> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const key = await secretKey(material);
  const cipher = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv },
    key,
    new TextEncoder().encode(secret),
  );
  return `v1:${base64Encode(iv)}:${base64Encode(new Uint8Array(cipher))}`;
}

export async function decryptTriggerSecret(cipherText: string, material: string): Promise<string> {
  const [version, ivB64, bodyB64] = cipherText.split(":");
  if (version !== "v1" || !ivB64 || !bodyB64) throw new Error("invalid secret envelope");
  const key = await secretKey(material);
  const plain = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: base64Decode(ivB64) },
    key,
    base64Decode(bodyB64),
  );
  return new TextDecoder().decode(plain);
}

function constantTimeEqual(left: string, right: string): boolean {
  if (left.length !== right.length) return false;
  let diff = 0;
  for (let index = 0; index < left.length; index += 1) {
    diff |= left.charCodeAt(index) ^ right.charCodeAt(index);
  }
  return diff === 0;
}

/**
 * Verifies Composio V3 webhook signatures:
 * HMAC-SHA256(secret, `${webhook-id}.${webhook-timestamp}.${rawBody}`), base64.
 * Headers use the standard webhook-* names.
 */
export async function verifyComposioWebhook(
  rawBody: string,
  headers: Headers,
  secret: string,
  nowMs: number,
): Promise<boolean> {
  if (!secret) return false;
  const id = headers.get("webhook-id") ?? "";
  const timestamp = headers.get("webhook-timestamp") ?? "";
  const signatureHeader = headers.get("webhook-signature") ?? "";
  if (!id || !timestamp || !signatureHeader) return false;
  const seconds = Number(timestamp);
  if (!Number.isFinite(seconds) || Math.abs(nowMs / 1000 - seconds) > 300) return false;
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign(
    "HMAC",
    key,
    new TextEncoder().encode(`${id}.${timestamp}.${rawBody}`),
  );
  const expected = base64Encode(new Uint8Array(mac));
  return signatureHeader
    .split(" ")
    .flatMap((part) => part.split(","))
    .some((part) => {
      const candidate = part.replace(/^v1=/, "");
      return candidate.length > 0 && constantTimeEqual(candidate, expected);
    });
}

/** Verifies optional custom-hook HMAC over `${timestamp}.${rawBody}`. */
export async function verifyCustomWebhook(
  rawBody: string,
  headers: Headers,
  secret: string,
  nowMs: number,
): Promise<boolean> {
  const timestamp = headers.get("x-keres-timestamp") ?? "";
  const signature = headers.get("x-keres-signature") ?? "";
  if (!timestamp || !signature) return false;
  const seconds = Number(timestamp);
  if (!Number.isFinite(seconds) || Math.abs(nowMs / 1000 - seconds) > 300) return false;
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign(
    "HMAC",
    key,
    new TextEncoder().encode(`${timestamp}.${rawBody}`),
  );
  const expected = base64Encode(new Uint8Array(mac));
  const candidate = signature.replace(/^v1[=,]/, "").trim();
  return candidate.length > 0 && constantTimeEqual(candidate, expected);
}

function keyPart(value: string): string {
  return value
    .trim()
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 64) || "value";
}

function labelFor(path: string): string {
  const last = path.split(".").pop() ?? path;
  return last
    .replace(/[_-]+/g, " ")
    .replace(/\b\w/g, (character) => character.toUpperCase());
}

const MAX_FIELDS = 120;
const MAX_DEPTH = 4;
const MAX_VALUE_CHARS = 2000;

/**
 * Flattens an event payload into deterministic `trigger.<path>` variables and
 * UI sample pills. Objects become dotted paths, arrays are indexed, and all
 * values are bounded so a hostile webhook cannot bloat a job or UI.
 */
export function flattenPayload(payload: unknown): {
  variables: Record<string, string>;
  fields: TriggerSampleField[];
} {
  const variables: Record<string, string> = {};
  const fields: TriggerSampleField[] = [];
  const seen = new Set<string>();
  const add = (rawPath: string, value: string) => {
    if (fields.length >= MAX_FIELDS) return;
    const path = rawPath
      .split(".")
      .map((part) => keyPart(part))
      .join(".");
    if (!path || seen.has(path)) return;
    seen.add(path);
    const bounded = value.length > MAX_VALUE_CHARS ? `${value.slice(0, MAX_VALUE_CHARS)}…` : value;
    const token = `trigger.${path}`;
    variables[token] = bounded;
    fields.push({
      path,
      label: labelFor(path),
      value: bounded.length > 280 ? `${bounded.slice(0, 280)}…` : bounded,
      token,
    });
  };
  const walk = (value: unknown, path: string, depth: number) => {
    if (fields.length >= MAX_FIELDS || value === null || value === undefined) return;
    if (depth > MAX_DEPTH) {
      if (path) add(path, typeof value === "object" ? "[object]" : String(value));
      return;
    }
    if (Array.isArray(value)) {
      value.slice(0, 20).forEach((item, index) => walk(item, `${path}.${index}`, depth + 1));
      return;
    }
    if (typeof value === "object") {
      for (const [key, child] of Object.entries(value as Record<string, unknown>)) {
        walk(child, path ? `${path}.${key}` : key, depth + 1);
      }
      return;
    }
    add(path, String(value));
  };
  walk(payload, "", 0);
  return { variables, fields };
}

export function normalizeBaseUrl(value: string): string {
  return value.trim().replace(/\/+$/, "");
}

export function boundedJson(value: unknown, maxChars = 32_000): unknown {
  try {
    const text = JSON.stringify(value);
    if (text.length <= maxChars) return value;
    return { truncated: true, preview: text.slice(0, maxChars) };
  } catch {
    return null;
  }
}

export function parseTriggerEventId(providerEventId: string, fallback: string): string {
  const trimmed = providerEventId.trim().slice(0, 180);
  return trimmed || fallback;
}
