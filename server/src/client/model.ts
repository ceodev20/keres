// Client access model (Stage 32G, ADR-082). One-time workspace invite ->
// device-bound client seat -> client-owned passkey -> scoped opaque session.
// No Keres account required.

import type { OrgRole } from "../tenancy/model.js";

export type ClientRole = "viewer" | "operator";
export type AccessKeyStatus = "active" | "consumed" | "revoked" | "expired";
export type SeatStatus = "setup" | "active" | "revoked";
export type MessagePriority = "low" | "normal" | "high";

export const CLIENT_KEY_TTL_DAYS = 14;
export const CLIENT_SESSION_TTL_MS = 30 * 86_400_000;
export const CLIENT_SESSION_ABSOLUTE_MS = 90 * 86_400_000;
export const CLIENT_SETUP_TTL_MS = 15 * 60_000;
export const CLIENT_MAX_FAILURES = 5;
export const CLIENT_LOCK_MS = 15 * 60_000;
export const CLIENT_KEY_RE = /^ck_(wk_[A-Za-z0-9_-]{8,64})\.([A-Za-z0-9_-]{16,128})$/;

export interface WorkspaceAccessKey {
  keyId: string;
  orgId: string;
  workspaceId: string;
  label: string;
  role: ClientRole;
  saltB64: string;
  hashB64: string;
  iterations: number;
  status: AccessKeyStatus;
  expiresAtMs: number;
  createdBy: string;
  createdAtMs: number;
  updatedAtMs: number;
  consumedAtMs: number;
  consumedDeviceId: string;
  lastUsedAtMs: number;
  revokedAtMs: number;
}

export interface ClientSeat {
  seatId: string;
  orgId: string;
  workspaceId: string;
  keyId: string;
  label: string;
  role: ClientRole;
  deviceId: string;
  deviceName: string;
  passkeySaltB64: string;
  passkeyHashB64: string;
  passkeyIterations: number;
  setupHashB64: string;
  setupExpiresAtMs: number;
  status: SeatStatus;
  failedAttempts: number;
  lockedUntilMs: number;
  createdAtMs: number;
  updatedAtMs: number;
  lastSeenAtMs: number;
  revokedAtMs: number;
}

export interface ClientSession {
  sessionId: string;
  sessionHash: string;
  seatId: string;
  orgId: string;
  workspaceId: string;
  deviceId: string;
  deviceName: string;
  createdAtMs: number;
  lastSeenAtMs: number;
  expiresAtMs: number;
  absoluteExpiresAtMs: number;
  revokedAtMs: number;
}

export interface AgencyMessage {
  messageId: string;
  orgId: string;
  workspaceId: string;
  seatId: string;
  title: string;
  body: string;
  priority: MessagePriority;
  link: string | null;
  createdBy: string;
  createdAtMs: number;
  expiresAtMs: number;
  archivedAtMs: number;
}

export interface ClientPushSubscription {
  id: string;
  seatId: string;
  endpoint: string;
  p256dh: string;
  auth: string;
  userAgent: string;
  createdAtMs: number;
  lastSeenAtMs: number;
  revokedAtMs: number;
}

export interface MessageReceipt {
  messageId: string;
  seatId: string;
  deliveredAtMs: number;
  readAtMs: number;
  acknowledgedAtMs: number;
}

export function parseClientRole(value: unknown): ClientRole | null {
  return value === "viewer" || value === "operator" ? value : null;
}

export function parsePriority(value: unknown): MessagePriority {
  return value === "low" || value === "high" ? value : "normal";
}

/** Client roles map to the same permission vocabulary used by org roles. */
export function clientRoleAsOrgRole(role: ClientRole): OrgRole {
  return role === "operator" ? "operator" : "viewer";
}

export function validLabel(value: unknown, max = 80): string {
  return typeof value === "string" ? value.trim().slice(0, max) : "";
}

export function validLink(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > 2048 || !/^https:\/\//i.test(trimmed)) return null;
  return trimmed;
}

export function parseClientKey(value: unknown): { keyId: string; secret: string } | null {
  if (typeof value !== "string") return null;
  const match = CLIENT_KEY_RE.exec(value.trim());
  return match ? { keyId: match[1], secret: match[2] } : null;
}

export function newKeyId(): string {
  return `wk_${randomId()}`;
}

export function newSeatId(): string {
  return `seat_${randomId()}`;
}

export function newMessageId(): string {
  return `msg_${randomId()}`;
}

function randomId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) =>
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".charAt(byte % 62),
  ).join("");
}
