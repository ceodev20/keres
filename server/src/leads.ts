// Lead capture for the website "We will build it for you" form.
// Public endpoint: validated, rate-limited, saved before any email attempt.

import { configured } from "./supabase.js";
import { fail, json } from "./security.js";
import { validEmail } from "./supabase-auth.js";
import { sendLeadAlert, type EmailResult } from "./email.js";
import type { Env } from "./types.js";

export type LeadStatus = "new" | "contacted" | "closed";
export type LeadEmailStatus = "pending" | "sent" | "failed" | "skipped";

export const LEAD_FREQUENCIES = ["once", "daily", "hourly", "live"] as const;
export type LeadFrequency = (typeof LEAD_FREQUENCIES)[number];

export interface LeadView {
  requestId: string;
  createdAtMs: number;
  task: string;
  site: string;
  frequency: string;
  email: string;
  status: LeadStatus;
  source: string;
  emailAlertStatus: LeadEmailStatus;
  emailAlertError: string;
  updatedAtMs: number;
  updatedBy: string;
}

export interface LeadInput {
  task: string;
  site: string;
  frequency: LeadFrequency;
  email: string;
  source?: string;
}

export interface LeadStore {
  create(lead: LeadView): Promise<void>;
  list(options: { search?: string; status?: string; limit?: number }): Promise<LeadView[]>;
  update(
    requestId: string,
    patch: { status?: LeadStatus; emailAlertStatus?: LeadEmailStatus; emailAlertError?: string },
  ): Promise<boolean>;
}

export class LeadValidationError extends Error {
  constructor(
    public code: string,
    message: string,
    public status = 400,
  ) {
    super(message);
  }
}

export function validateLeadInput(input: {
  task?: unknown;
  site?: unknown;
  freq?: unknown;
  frequency?: unknown;
  email?: unknown;
  source?: unknown;
}): LeadInput {
  const task = typeof input.task === "string" ? input.task.trim() : "";
  if (task.length < 4) {
    throw new LeadValidationError("LEAD_INVALID_TASK", "Tell us a little about the task.");
  }
  if (task.length > 4000) {
    throw new LeadValidationError("LEAD_INVALID_TASK", "The task description is too long.");
  }
  const site = typeof input.site === "string" ? input.site.trim().slice(0, 240) : "";
  const rawFreq = typeof input.freq === "string" ? input.freq : input.frequency;
  const frequency = LEAD_FREQUENCIES.includes(rawFreq as LeadFrequency)
    ? (rawFreq as LeadFrequency)
    : "daily";
  if (!validEmail(input.email)) {
    throw new LeadValidationError("LEAD_INVALID_EMAIL", "Enter a valid email address.");
  }
  const email = input.email.trim().toLowerCase();
  const source = typeof input.source === "string" ? input.source.trim().slice(0, 40) : "website";
  return { task, site, frequency, email, source: source || "website" };
}

function newRequestId(nowMs: number): string {
  const bytes = new Uint8Array(6);
  crypto.getRandomValues(bytes);
  const suffix = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `lead_${nowMs}_${suffix}`;
}

function rowToLead(row: Record<string, unknown>): LeadView {
  return {
    requestId: String(row.request_id ?? ""),
    createdAtMs: Number(row.created_at_ms) || 0,
    task: String(row.task ?? ""),
    site: String(row.site ?? ""),
    frequency: String(row.frequency ?? "daily"),
    email: String(row.email ?? ""),
    status: (["new", "contacted", "closed"].includes(String(row.status))
      ? String(row.status)
      : "new") as LeadStatus,
    source: String(row.source ?? "website"),
    emailAlertStatus: (["pending", "sent", "failed", "skipped"].includes(
      String(row.email_alert_status),
    )
      ? String(row.email_alert_status)
      : "pending") as LeadEmailStatus,
    emailAlertError: String(row.email_alert_error ?? ""),
    updatedAtMs: Number(row.updated_at_ms) || 0,
    updatedBy: String(row.updated_by ?? "system"),
  };
}

function leadRow(lead: LeadView): Record<string, unknown> {
  return {
    request_id: lead.requestId,
    created_at_ms: lead.createdAtMs,
    task: lead.task,
    site: lead.site,
    frequency: lead.frequency,
    email: lead.email,
    status: lead.status,
    source: lead.source,
    email_alert_status: lead.emailAlertStatus,
    email_alert_error: lead.emailAlertError,
    updated_at_ms: lead.updatedAtMs,
    updated_by: lead.updatedBy,
  };
}

export class SupabaseLeadStore implements LeadStore {
  constructor(private readonly env: Env) {}

  private headers(extra?: Record<string, string>): Record<string, string> {
    return {
      apikey: this.env.SUPABASE_SERVICE_ROLE_KEY ?? "",
      Authorization: `Bearer ${this.env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
      "Content-Type": "application/json",
      ...extra,
    };
  }

  private rest(): string {
    return `${this.env.SUPABASE_URL ?? ""}/rest/v1`;
  }

  async create(lead: LeadView): Promise<void> {
    const response = await fetch(`${this.rest()}/keres_build_requests`, {
      method: "POST",
      headers: this.headers({ Prefer: "return=minimal" }),
      body: JSON.stringify(leadRow(lead)),
    });
    if (!response.ok) throw new Error(`lead_store_failed ${response.status}`);
  }

  async list(options: { search?: string; status?: string; limit?: number }): Promise<LeadView[]> {
    const limit = Math.max(1, Math.min(200, Math.floor(options.limit ?? 100)));
    const params = new URLSearchParams({
      select: "*",
      order: "created_at_ms.desc",
      limit: String(limit),
    });
    if (options.status && ["new", "contacted", "closed"].includes(options.status)) {
      params.set("status", `eq.${options.status}`);
    }
    const response = await fetch(`${this.rest()}/keres_build_requests?${params.toString()}`, {
      headers: this.headers(),
    });
    if (!response.ok) return [];
    const body = (await response.json()) as unknown;
    const rows = Array.isArray(body) ? (body as Array<Record<string, unknown>>) : [];
    const search = (options.search ?? "").trim().toLowerCase();
    const leads = rows.map(rowToLead);
    if (!search) return leads;
    return leads.filter((lead) =>
      [lead.email, lead.task, lead.site, lead.requestId, lead.frequency].some((value) =>
        value.toLowerCase().includes(search),
      ),
    );
  }

  async update(
    requestId: string,
    patch: { status?: LeadStatus; emailAlertStatus?: LeadEmailStatus; emailAlertError?: string },
  ): Promise<boolean> {
    const row: Record<string, unknown> = { updated_at_ms: Date.now(), updated_by: "operator" };
    if (patch.status) row.status = patch.status;
    if (patch.emailAlertStatus) row.email_alert_status = patch.emailAlertStatus;
    if (patch.emailAlertError !== undefined) {
      row.email_alert_error = patch.emailAlertError.slice(0, 300);
    }
    const response = await fetch(
      `${this.rest()}/keres_build_requests?request_id=eq.${encodeURIComponent(requestId)}`,
      {
        method: "PATCH",
        headers: this.headers({ Prefer: "return=minimal" }),
        body: JSON.stringify(row),
      },
    );
    return response.ok;
  }
}

export class MemoryLeadStore implements LeadStore {
  private readonly leads = new Map<string, LeadView>();

  async create(lead: LeadView): Promise<void> {
    this.leads.set(lead.requestId, { ...lead });
  }

  async list(options: { search?: string; status?: string; limit?: number }): Promise<LeadView[]> {
    const limit = Math.max(1, Math.min(200, Math.floor(options.limit ?? 100)));
    const search = (options.search ?? "").trim().toLowerCase();
    return [...this.leads.values()]
      .filter((lead) => !options.status || lead.status === options.status)
      .filter(
        (lead) =>
          !search ||
          [lead.email, lead.task, lead.site, lead.requestId].some((value) =>
            value.toLowerCase().includes(search),
          ),
      )
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .slice(0, limit)
      .map((lead) => ({ ...lead }));
  }

  async update(
    requestId: string,
    patch: { status?: LeadStatus; emailAlertStatus?: LeadEmailStatus; emailAlertError?: string },
  ): Promise<boolean> {
    const current = this.leads.get(requestId);
    if (!current) return false;
    this.leads.set(requestId, {
      ...current,
      ...(patch.status ? { status: patch.status } : {}),
      ...(patch.emailAlertStatus ? { emailAlertStatus: patch.emailAlertStatus } : {}),
      ...(patch.emailAlertError !== undefined
        ? { emailAlertError: patch.emailAlertError.slice(0, 300) }
        : {}),
      updatedAtMs: Date.now(),
      updatedBy: "operator",
    });
    return true;
  }
}

export function leadStoreFor(env: Env, memory: MemoryLeadStore): LeadStore {
  return configured(env) ? new SupabaseLeadStore(env) : memory;
}

export async function handleLeadCreate(
  req: Request,
  env: Env,
  store: LeadStore,
  now: () => number = Date.now,
  sendAlert: (env: Env, lead: LeadView) => Promise<EmailResult> = sendLeadAlert,
): Promise<Response> {
  let raw = "";
  try {
    raw = await req.text();
  } catch {
    return fail("LEAD_INVALID", "Could not read the request.", 400);
  }
  if (raw.length > 32_768) {
    return fail("LEAD_TOO_LARGE", "The request is too large.", 413);
  }
  let body: Record<string, unknown>;
  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) throw new Error("object");
    body = parsed as Record<string, unknown>;
  } catch {
    return fail("LEAD_INVALID", "The request body is not valid JSON.", 400);
  }
  // Honeypot: silently accept bot submissions without storing anything.
  if (typeof body.website === "string" && body.website.trim()) {
    return json({ ok: true, requestId: "" }, 201);
  }
  let input: LeadInput;
  try {
    input = validateLeadInput(body);
  } catch (error) {
    if (error instanceof LeadValidationError) return fail(error.code, error.message, error.status);
    return fail("LEAD_INVALID", "Check the form and try again.", 400);
  }
  const timestamp = now();
  const lead: LeadView = {
    requestId: newRequestId(timestamp),
    createdAtMs: timestamp,
    task: input.task,
    site: input.site,
    frequency: input.frequency,
    email: input.email,
    status: "new",
    source: input.source ?? "website",
    emailAlertStatus: "pending",
    emailAlertError: "",
    updatedAtMs: timestamp,
    updatedBy: "system",
  };
  try {
    await store.create(lead);
  } catch {
    return fail("LEAD_SAVE_FAILED", "Could not save the request. Try again shortly.", 500);
  }
  const alert = await sendAlert(env, lead).catch((error: unknown) => ({
    ok: false,
    error: error instanceof Error ? error.message.slice(0, 240) : "Email alert failed.",
  }));
  const emailAlertStatus: LeadEmailStatus = alert.ok ? "sent" : "failed";
  const saved = await store
    .update(lead.requestId, {
      emailAlertStatus,
      emailAlertError: alert.ok ? "" : alert.error,
    })
    .catch(() => false);
  return json(
    {
      ok: true,
      requestId: lead.requestId,
      emailAlertStatus: saved ? emailAlertStatus : "pending",
    },
    201,
  );
}
