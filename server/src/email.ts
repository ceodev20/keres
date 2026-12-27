// Outbound operator/auth email. Cloudflare Email Sending is the primary
// transport; Brevo's HTTP API is an optional fallback. Every message carries
// Reply-To: hello@keresruntime.com from the encrypted vault config.

import type { Env } from "./types.js";

export interface LeadEmailRecord {
  requestId: string;
  task: string;
  site: string;
  frequency: string;
  email: string;
  createdAtMs: number;
}

export interface EmailResult {
  ok: boolean;
  error: string;
}

const DEFAULT_AUTH_FROM = "notifications@keresruntime.com";
const DEFAULT_LEAD_FROM = DEFAULT_AUTH_FROM;
const DEFAULT_TO = "hello@keresruntime.com";
const DEFAULT_REPLY_TO = "hello@keresruntime.com";

export interface OutboundEmail {
  from: string;
  to: string;
  subject: string;
  text: string;
  html: string;
  replyTo?: string;
}

function cleanAddress(value: string | undefined, fallback: string): string {
  const trimmed = (value ?? "").trim();
  return /^[^\s@]{1,128}@[^\s@]{1,128}\.[^\s@]{2,}$/.test(trimmed) ? trimmed : fallback;
}

export function emailReplyTo(env: Env): string {
  return cleanAddress(env.EMAIL_REPLY_TO, DEFAULT_REPLY_TO);
}

export function senderAddress(env: Env): string {
  return cleanAddress(env.AUTH_EMAIL_FROM || env.EMAIL_FROM, DEFAULT_AUTH_FROM);
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export async function sendEmail(env: Env, message: OutboundEmail): Promise<EmailResult> {
  const from = cleanAddress(message.from, DEFAULT_AUTH_FROM);
  const to = cleanAddress(message.to, DEFAULT_TO);
  const replyTo = cleanAddress(message.replyTo || emailReplyTo(env), DEFAULT_REPLY_TO);

  if (env.LEAD_EMAIL) {
    try {
      await env.LEAD_EMAIL.send({
        from: { name: "Keres", email: from },
        to,
        replyTo,
        subject: message.subject,
        text: message.text,
        html: message.html,
      });
      return { ok: true, error: "" };
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      return { ok: false, error: detail.slice(0, 240) || "Email send failed." };
    }
  }

  const apiKey = (env.BREVO_API_KEY ?? "").trim();
  if (!apiKey) {
    return {
      ok: false,
      error: "No email sender is configured (add the LEAD_EMAIL binding or BREVO_API_KEY).",
    };
  }
  try {
    const response = await fetch("https://api.brevo.com/v3/smtp/email", {
      method: "POST",
      headers: {
        "api-key": apiKey,
        "content-type": "application/json",
        accept: "application/json",
      },
      body: JSON.stringify({
        sender: { name: "Keres", email: from },
        to: [{ email: to }],
        replyTo: { email: replyTo },
        subject: message.subject,
        textContent: message.text,
        htmlContent: message.html,
      }),
    });
    if (!response.ok) {
      return { ok: false, error: `Brevo email send failed (${response.status}).` };
    }
    return { ok: true, error: "" };
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    return { ok: false, error: detail.slice(0, 240) || "Brevo email send failed." };
  }
}

export function leadAlertMessage(lead: LeadEmailRecord): {
  from: string;
  to: string;
  subject: string;
  text: string;
  html: string;
} {
  const from = DEFAULT_LEAD_FROM;
  const to = DEFAULT_TO;
  const subject = `New Keres build request from ${lead.email}`;
  const lines = [
    "New build-it-for-you request from keresruntime.com",
    "",
    `Task: ${lead.task}`,
    `Website / portal: ${lead.site || "(not provided)"}`,
    `Frequency: ${lead.frequency}`,
    `Reply to: ${lead.email}`,
    `Request id: ${lead.requestId}`,
    `Received: ${new Date(lead.createdAtMs).toISOString()}`,
    "",
    "Reply to the customer at the address above. The request is also in the Keres Admin dashboard.",
  ];
  const text = lines.join("\n");
  const html =
    `<h2>New build-it-for-you request</h2>` +
    `<p><strong>Task:</strong><br>${escapeHtml(lead.task).replace(/\n/g, "<br>")}</p>` +
    `<p><strong>Website / portal:</strong> ${escapeHtml(lead.site || "(not provided)")}</p>` +
    `<p><strong>Frequency:</strong> ${escapeHtml(lead.frequency)}</p>` +
    `<p><strong>Reply to:</strong> <a href="mailto:${escapeHtml(lead.email)}">${escapeHtml(lead.email)}</a></p>` +
    `<p style="color:#6f6472">Request ${escapeHtml(lead.requestId)} - ${escapeHtml(new Date(lead.createdAtMs).toISOString())}</p>`;
  return { from, to, subject, text, html };
}

export async function sendLeadAlert(env: Env, lead: LeadEmailRecord): Promise<EmailResult> {
  const message = leadAlertMessage(lead);
  const from = cleanAddress(env.LEAD_FROM || env.EMAIL_FROM, message.from);
  const to = cleanAddress(env.LEAD_NOTIFY_TO, message.to);
  return sendEmail(env, { ...message, from, to, replyTo: emailReplyTo(env) });
}

export async function sendTestLeadAlert(env: Env): Promise<EmailResult> {
  return sendLeadAlert(env, {
    requestId: "lead_test_alert",
    task: "This is a test alert from the Keres Admin dashboard. Confirm delivery to hello@keresruntime.com.",
    site: "keresruntime.com",
    frequency: "test",
    email: "hello@keresruntime.com",
    createdAtMs: Date.now(),
  });
}
