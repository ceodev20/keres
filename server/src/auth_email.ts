// Supabase Auth Send Email Hook (magic-link / auth emails).
// SUPABASE_URL is only used to build the verification link that Supabase
// itself serves; the email itself is sent by our Worker through Cloudflare
// Email Sending with Reply-To: hello@keresruntime.com.

import { fail, json } from "./security.js";
import { emailReplyTo, sendEmail, senderAddress } from "./email.js";
import type { Env } from "./types.js";

const MAX_BODY = 128 * 1024;

export interface AuthEmailData {
  token?: string;
  token_hash?: string;
  redirect_to?: string;
  email_action_type?: string;
  site_url?: string;
  token_new?: string;
  token_hash_new?: string;
  old_email?: string;
}

export interface AuthHookPayload {
  user?: {
    email?: string;
    new_email?: string;
  };
  email_data?: AuthEmailData;
}

function b64Bytes(value: string): Uint8Array {
  const raw = atob(value);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) bytes[i] = raw.charCodeAt(i);
  return bytes;
}

function bytesB64(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) out += String.fromCharCode(byte);
  return btoa(out);
}

function timingSafeEqual(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

function hookSecretBytes(secret: string): Uint8Array {
  let value = secret.trim();
  if (value.startsWith("v1,")) value = value.slice(3);
  if (value.startsWith("whsec_")) value = value.slice(6);
  return b64Bytes(value);
}

/**
 * Verifies a Standard Webhooks signature (Supabase Auth Hooks format):
 * HMAC-SHA256 over `${id}.${timestamp}.${payload}`, header v1,<base64>.
 */
export async function verifyStandardWebhook(
  rawBody: string,
  headers: Headers,
  secret: string,
  nowMs = Date.now(),
): Promise<boolean> {
  const id = headers.get("webhook-id") ?? "";
  const timestamp = headers.get("webhook-timestamp") ?? "";
  const signatureHeader = headers.get("webhook-signature") ?? "";
  if (!id || !timestamp || !signatureHeader || !secret.trim()) return false;
  const seconds = Number(timestamp);
  if (!Number.isFinite(seconds) || Math.abs(nowMs / 1000 - seconds) > 300) return false;
  let key: Uint8Array;
  try {
    key = hookSecretBytes(secret);
    if (key.length === 0) return false;
  } catch {
    return false;
  }
  const cryptoKey = await crypto.subtle.importKey(
    "raw",
    key,
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signed = new TextEncoder().encode(`${id}.${timestamp}.${rawBody}`);
  const digest = await crypto.subtle.sign("HMAC", cryptoKey, signed);
  const expected = bytesB64(new Uint8Array(digest));
  return signatureHeader
    .split(/\s+/)
    .map((part) => part.trim())
    .filter(Boolean)
    .some((part) => {
      const value = part.startsWith("v1,") ? part.slice(3) : part;
      return timingSafeEqual(value, expected);
    });
}

function verificationUrl(env: Env, data: AuthEmailData): string {
  const base = (env.SUPABASE_URL ?? "").replace(/\/+$/, "");
  const tokenHash = data.token_hash || data.token_hash_new || data.token || "";
  const action = data.email_action_type || "magiclink";
  const params = new URLSearchParams({
    token: tokenHash,
    type: action,
  });
  if (data.redirect_to) params.set("redirect_to", data.redirect_to);
  return `${base}/auth/v1/verify?${params.toString()}`;
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function authEmailContent(
  env: Env,
  payload: AuthHookPayload,
): { to: string; subject: string; text: string; html: string } | null {
  const to = payload.user?.email ?? "";
  const data = payload.email_data ?? {};
  if (!to || !/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(to)) return null;
  const action = data.email_action_type || "magiclink";
  const link = verificationUrl(env, data);
  const subjects: Record<string, string> = {
    magiclink: "Your Keres sign-in link",
    signup: "Confirm your Keres email",
    invite: "You are invited to Keres",
    recovery: "Reset your Keres password",
    email_change: "Confirm your new Keres email",
    reauthentication: "Your Keres verification code",
    email: "Your Keres sign-in link",
  };
  const subject = subjects[action] ?? "Your Keres sign-in link";
  const isCode = action === "reauthentication";
  const intro = isCode
    ? `Use this code to verify your identity: ${data.token ?? ""}`
    : `Open this link to continue: ${link}`;
  const note =
    action === "magiclink" || action === "email"
      ? "This link expires shortly and can be used once."
      : "If you did not request this email, you can safely ignore it.";
  const text = `${intro}\n\n${note}\n\nQuestions? Reply to hello@keresruntime.com.`;
  const html = isCode
    ? `<h2>Your verification code</h2><p style="font-size:24px;letter-spacing:4px"><strong>${escapeHtml(data.token ?? "")}</strong></p><p>${escapeHtml(note)}</p>`
    : `<h2>${escapeHtml(subject)}</h2><p><a href="${escapeHtml(link)}">Continue to Keres</a></p><p>${escapeHtml(note)}</p>`;
  return { to, subject, text, html };
}

export async function handleAuthSendEmailHook(req: Request, env: Env): Promise<Response> {
  let raw = "";
  try {
    raw = await req.text();
  } catch {
    return fail("AUTH_HOOK_INVALID", "Could not read the hook payload.", 400);
  }
  if (raw.length > MAX_BODY) return fail("AUTH_HOOK_TOO_LARGE", "Hook payload too large.", 413);
  const secret = (env.SEND_EMAIL_HOOK_SECRET ?? "").trim();
  if (!secret) {
    return fail("AUTH_HOOK_NOT_CONFIGURED", "Send Email Hook secret is not configured.", 503);
  }
  const valid = await verifyStandardWebhook(raw, req.headers, secret);
  if (!valid) return fail("AUTH_HOOK_SIGNATURE", "Invalid hook signature.", 401);
  let payload: AuthHookPayload;
  try {
    payload = JSON.parse(raw) as AuthHookPayload;
  } catch {
    return fail("AUTH_HOOK_INVALID", "Hook payload is not valid JSON.", 400);
  }
  const content = authEmailContent(env, payload);
  if (!content) return fail("AUTH_HOOK_INVALID", "Hook payload has no recipient.", 400);
  const result = await sendEmail(
    env,
    {
      from: senderAddress(env),
      to: content.to,
      replyTo: emailReplyTo(env),
      subject: content.subject,
      text: content.text,
      html: content.html,
    },
    "auth",
  );
  if (!result.ok) {
    console.error("auth_send_email_failed", result.error);
    return json({ error: { http_code: 500, message: result.error } }, 500);
  }
  return json({}, 200);
}
