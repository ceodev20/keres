import { createHmac } from "node:crypto";

import { describe, expect, it, vi } from "vitest";

import { handleAuthSendEmailHook, verifyStandardWebhook } from "../src/auth_email.js";
import { emailReplyTo, sendLeadAlert } from "../src/email.js";
import type { Env } from "../src/types.js";

const secret = `v1,whsec_${Buffer.from("keres-auth-hook-test-secret").toString("base64")}`;

function sign(id: string, timestamp: string, body: string): string {
  const raw = secret.slice("v1,whsec_".length);
  const digest = createHmac("sha256", Buffer.from(raw, "base64"))
    .update(`${id}.${timestamp}.${body}`)
    .digest("base64");
  return `v1,${digest}`;
}

function envWith(send: ReturnType<typeof vi.fn>): Env {
  return {
    SUPABASE_URL: "https://project.supabase.co",
    SEND_EMAIL_HOOK_SECRET: secret,
    AUTH_EMAIL_FROM: "notifications@keresruntime.com",
    EMAIL_REPLY_TO: "hello@keresruntime.com",
    AUTH_EMAIL: { send },
  } as unknown as Env;
}

describe("auth send-email hook", () => {
  it("verifies a Standard Webhooks signature and rejects a bad one", async () => {
    const now = 1_800_000_000_000;
    const timestamp = String(now / 1000);
    const body = JSON.stringify({ user: { email: "user@example.com" } });
    const headers = new Headers({
      "webhook-id": "msg_1",
      "webhook-timestamp": timestamp,
      "webhook-signature": sign("msg_1", timestamp, body),
    });
    expect(await verifyStandardWebhook(body, headers, secret, now)).toBe(true);
    expect(await verifyStandardWebhook(`${body} `, headers, secret, now)).toBe(false);
    expect(await verifyStandardWebhook(body, headers, secret, now + 301_000)).toBe(false);
  });

  it("sends auth email with Reply-To hello@ and a verification link", async () => {
    const send = vi.fn(async (_message: unknown) => undefined);
    const body = JSON.stringify({
      user: { email: "user@example.com" },
      email_data: {
        token_hash: "hash_123",
        email_action_type: "magiclink",
        redirect_to: "https://app.keresruntime.com/auth/callback",
      },
    });
    const timestamp = String(Math.floor(Date.now() / 1000));
    const req = new Request("https://keres-backend.workers.dev/v1/auth/send-email", {
      method: "POST",
      body,
      headers: {
        "content-type": "application/json",
        "webhook-id": "msg_2",
        "webhook-timestamp": timestamp,
        "webhook-signature": sign("msg_2", timestamp, body),
      },
    });
    const response = await handleAuthSendEmailHook(req, envWith(send));
    expect(response.status).toBe(200);
    expect(send).toHaveBeenCalledTimes(1);
    const message = send.mock.calls[0]?.[0] as Record<string, unknown>;
    expect(message.replyTo).toBe("hello@keresruntime.com");
    expect(message.to).toBe("user@example.com");
    expect(String(message.text)).toContain(
      "https://project.supabase.co/auth/v1/verify?token=hash_123&type=magiclink",
    );
  });

  it("never routes auth mail through the destination-restricted lead binding", async () => {
    const leadSend = vi.fn(async (_message: unknown) => undefined);
    const env = {
      SUPABASE_URL: "https://project.supabase.co",
      SEND_EMAIL_HOOK_SECRET: secret,
      AUTH_EMAIL_FROM: "notifications@keresruntime.com",
      EMAIL_REPLY_TO: "hello@keresruntime.com",
      LEAD_EMAIL: { send: leadSend },
    } as unknown as Env;
    const body = JSON.stringify({
      user: { email: "user@example.com" },
      email_data: { token_hash: "hash_2", email_action_type: "magiclink" },
    });
    const timestamp = String(Math.floor(Date.now() / 1000));
    const req = new Request("https://keres-backend.workers.dev/v1/auth/send-email", {
      method: "POST",
      body,
      headers: {
        "content-type": "application/json",
        "webhook-id": "msg_3",
        "webhook-timestamp": timestamp,
        "webhook-signature": sign("msg_3", timestamp, body),
      },
    });
    const response = await handleAuthSendEmailHook(req, env);
    expect(response.status).toBe(500);
    expect(leadSend).not.toHaveBeenCalled();
  });

  it("falls back to Brevo when the auth binding fails", async () => {
    const authSend = vi.fn(async () => {
      throw new Error("E_RECIPIENT_PLAN_RESTRICTED");
    });
    const fetchMock = vi.fn(async () => new Response("{}", { status: 201 }));
    vi.stubGlobal("fetch", fetchMock);
    try {
      const env = {
        ...envWith(authSend),
        BREVO_API_KEY: "xkeysib-test",
      } as unknown as Env;
      const body = JSON.stringify({
        user: { email: "user@example.com" },
        email_data: { token_hash: "hash_3", email_action_type: "magiclink" },
      });
      const timestamp = String(Math.floor(Date.now() / 1000));
      const req = new Request("https://keres-backend.workers.dev/v1/auth/send-email", {
        method: "POST",
        body,
        headers: {
          "content-type": "application/json",
          "webhook-id": "msg_4",
          "webhook-timestamp": timestamp,
          "webhook-signature": sign("msg_4", timestamp, body),
        },
      });
      const response = await handleAuthSendEmailHook(req, env);
      expect(response.status).toBe(200);
      expect(authSend).toHaveBeenCalledTimes(1);
      expect(fetchMock).toHaveBeenCalledTimes(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("rejects an unsigned hook request", async () => {
    const send = vi.fn(async (_message: unknown) => undefined);
    const req = new Request("https://keres-backend.workers.dev/v1/auth/send-email", {
      method: "POST",
      body: "{}",
    });
    const response = await handleAuthSendEmailHook(req, envWith(send));
    expect(response.status).toBe(401);
    expect(send).not.toHaveBeenCalled();
  });
});

describe("outbound email reply-to", () => {
  it("defaults Reply-To to hello@ and carries it on lead alerts", async () => {
    const leadSend = vi.fn(async (_message: unknown) => undefined);
    const env = { LEAD_EMAIL: { send: leadSend } } as unknown as Env;
    expect(emailReplyTo(env)).toBe("hello@keresruntime.com");
    const result = await sendLeadAlert(env, {
      requestId: "lead_1",
      task: "Collect invoices",
      site: "portal.example.com",
      frequency: "daily",
      email: "client@example.com",
      createdAtMs: 0,
    });
    expect(result.ok).toBe(true);
    const message = leadSend.mock.calls[0]?.[0] as Record<string, unknown>;
    expect(message.replyTo).toBe("hello@keresruntime.com");
    expect(message.to).toBe("hello@keresruntime.com");
  });
});
