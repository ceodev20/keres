// Anonymous install telemetry (ADR-042).
//
// The account system cannot see Free users (no sign-in, by design), so the
// console would be blind to the entire local-only base. Each install holds
// a stable random id (`install_<32 hex>`, generated on first run) and
// reports descriptors + day-level presence — never identity, never content.
// Signing in later "claims" the row (account_id set at device registration),
// so the anonymous → account journey stays visible.
//
// Privacy contract (see docs/PRIVACY.md): random id, app version, OS/arch,
// interface, first/last seen (day granularity enforced by the desktop's
// once-daily gate), 2-letter country from the `cf-ipcountry` header (no IP
// ever stored). Opt-out is a local flag the desktop honors before sending.
//
// The heartbeat NEVER denies (always 200): it is a report channel, and a
// report must not strand old builds. Enforcement is local — the desktop
// saves the returned standing and its suspended mode does the rest. Only
// suspension reason/message travel back; nothing else is ever returned.

export interface InstallRow {
  installId: string;
  appVersion: string;
  platform: string;
  client: string;
  firstSeenMs: number;
  lastSeenMs: number;
  lastCountry: string;
  accountId: string | null;
  suspended: boolean;
  suspendedReason: string;
  suspendedMessage: string;
  suspendedAtMs: number;
}

export interface InstallInput {
  installId: string;
  appVersion: string;
  platform: string;
  client: string;
}

export interface InstallStanding {
  suspended: boolean;
  message: string;
}

export interface TelemetryStore {
  beat(input: InstallInput, country: string, nowMs: number): Promise<InstallStanding>;
  claim(installId: string, accountId: string, nowMs: number): Promise<void>;
  get(installId: string): Promise<InstallRow | null>;
  list(search: string, limit: number): Promise<InstallRow[]>;
  setSuspended(
    installId: string,
    suspended: boolean,
    reason: string,
    message: string,
    nowMs: number,
  ): Promise<boolean>;
}

const ID_RE = /^[A-Za-z0-9:_-]{1,128}$/;

export function validInstallId(value: unknown): value is string {
  return typeof value === "string" && ID_RE.test(value);
}

function blank(input: InstallInput, nowMs: number): InstallRow {
  return {
    installId: input.installId,
    appVersion: input.appVersion,
    platform: input.platform,
    client: input.client,
    firstSeenMs: nowMs,
    lastSeenMs: nowMs,
    lastCountry: "",
    accountId: null,
    suspended: false,
    suspendedReason: "",
    suspendedMessage: "",
    suspendedAtMs: 0,
  };
}

export class MemoryTelemetryStore implements TelemetryStore {
  private rows = new Map<string, InstallRow>();
  readonly audit: Array<{ installId: string; event: string; atMs: number }> = [];

  async beat(input: InstallInput, country: string, nowMs: number): Promise<InstallStanding> {
    let row = this.rows.get(input.installId);
    if (!row) {
      row = blank(input, nowMs);
      this.rows.set(input.installId, row);
    } else {
      // Descriptors refresh (upgrades, OS changes); identity never changes.
      if (input.appVersion) row.appVersion = input.appVersion;
      if (input.platform) row.platform = input.platform;
      if (input.client) row.client = input.client;
      row.lastSeenMs = nowMs;
      if (country) row.lastCountry = country;
    }
    return { suspended: row.suspended, message: row.suspendedMessage };
  }

  async claim(installId: string, accountId: string, _nowMs: number): Promise<void> {
    const row = this.rows.get(installId);
    if (row && !row.accountId) row.accountId = accountId;
  }

  async get(installId: string): Promise<InstallRow | null> {
    const row = this.rows.get(installId);
    return row ? { ...row } : null;
  }

  async list(search: string, limit: number): Promise<InstallRow[]> {
    const term = search.trim().toLowerCase().slice(0, 64);
    const cap = Math.min(Math.max(limit || 50, 1), 200);
    return [...this.rows.values()]
      .filter(
        (row) =>
          !term ||
          row.installId.toLowerCase().includes(term) ||
          row.appVersion.toLowerCase().includes(term),
      )
      .sort((a, b) => b.lastSeenMs - a.lastSeenMs)
      .slice(0, cap)
      .map((row) => ({ ...row }));
  }

  async setSuspended(
    installId: string,
    suspended: boolean,
    reason: string,
    message: string,
    nowMs: number,
  ): Promise<boolean> {
    const row = this.rows.get(installId);
    if (!row) return false;
    row.suspended = suspended;
    row.suspendedReason = suspended ? reason.slice(0, 280) : "";
    row.suspendedMessage = suspended ? message.slice(0, 500) : "";
    row.suspendedAtMs = suspended ? nowMs : 0;
    this.audit.push({
      installId,
      event: suspended ? "admin.install_suspend" : "admin.install_unsuspend",
      atMs: nowMs,
    });
    return true;
  }
}

import { configured } from "./supabase.js";
import type { Env } from "./types.js";

function serviceHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
  };
}

function restBase(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

type InstallDbRow = {
  install_id: string;
  app_version: string;
  platform: string;
  client: string;
  first_seen_ms: number;
  last_seen_ms: number;
  last_country: string;
  account_id: string | null;
  suspended: boolean;
  suspended_reason: string;
  suspended_message: string;
  suspended_at_ms: number;
};

function toRow(r: InstallDbRow): InstallRow {
  return {
    installId: r.install_id,
    appVersion: r.app_version ?? "",
    platform: r.platform ?? "",
    client: r.client ?? "",
    firstSeenMs: r.first_seen_ms ?? 0,
    lastSeenMs: r.last_seen_ms ?? 0,
    lastCountry: r.last_country ?? "",
    accountId: r.account_id,
    suspended: r.suspended === true,
    suspendedReason: r.suspended_reason ?? "",
    suspendedMessage: r.suspended_message ?? "",
    suspendedAtMs: r.suspended_at_ms ?? 0,
  };
}

/** Production telemetry store (Supabase REST, migration 0007). Mirrors the
 * memory semantics exactly; unconfigured envs must never reach it (the
 * heartbeat handler fails closed first). */
export class SupabaseTelemetryStore implements TelemetryStore {
  constructor(private env: Env) {}

  private async rows(installId?: string): Promise<InstallDbRow[]> {
    let url = `${restBase(this.env)}/keres_installs?select=install_id,app_version,platform,client,first_seen_ms,last_seen_ms,last_country,account_id,suspended,suspended_reason,suspended_message,suspended_at_ms`;
    if (installId) url += `&install_id=eq.${encodeURIComponent(installId)}`;
    else url += `&order=last_seen_ms.desc&limit=200`;
    const res = await fetch(url, { headers: serviceHeaders(this.env) });
    if (!res.ok) return [];
    try {
      const body = (await res.json()) as unknown;
      return Array.isArray(body) ? (body as InstallDbRow[]) : [];
    } catch {
      return [];
    }
  }

  async beat(input: InstallInput, country: string, nowMs: number): Promise<InstallStanding> {
    const found = await this.rows(input.installId);
    if (found.length === 0) {
      await fetch(`${restBase(this.env)}/keres_installs`, {
        method: "POST",
        headers: { ...serviceHeaders(this.env), Prefer: "resolution=ignore-duplicates" },
        body: JSON.stringify({
          install_id: input.installId,
          app_version: input.appVersion,
          platform: input.platform,
          client: input.client,
          first_seen_ms: nowMs,
          last_seen_ms: nowMs,
          last_country: country,
          suspended: false,
          suspended_reason: "",
          suspended_message: "",
          suspended_at_ms: 0,
        }),
      });
      return { suspended: false, message: "" };
    }
    const row = found[0];
    const body: Record<string, unknown> = { last_seen_ms: nowMs };
    if (input.appVersion) body.app_version = input.appVersion;
    if (input.platform) body.platform = input.platform;
    if (input.client) body.client = input.client;
    if (country) body.last_country = country;
    await fetch(
      `${restBase(this.env)}/keres_installs?install_id=eq.${encodeURIComponent(input.installId)}`,
      { method: "PATCH", headers: serviceHeaders(this.env), body: JSON.stringify(body) },
    );
    return { suspended: row.suspended === true, message: row.suspended_message ?? "" };
  }

  async claim(installId: string, accountId: string, _nowMs: number): Promise<void> {
    // First claim wins (the install's original home); re-sign-ins on the
    // same machine keep it. A machine that changes owners is an edge the
    // operator resolves by hand.
    const found = await this.rows(installId);
    if (found.length === 0 || found[0].account_id) return;
    await fetch(
      `${restBase(this.env)}/keres_installs?install_id=eq.${encodeURIComponent(installId)}`,
      {
        method: "PATCH",
        headers: serviceHeaders(this.env),
        body: JSON.stringify({ account_id: accountId }),
      },
    );
  }

  async get(installId: string): Promise<InstallRow | null> {
    const found = await this.rows(installId);
    return found.length > 0 ? toRow(found[0]) : null;
  }

  async list(search: string, limit: number): Promise<InstallRow[]> {
    const term = search.trim().toLowerCase().slice(0, 64);
    const cap = Math.min(Math.max(limit || 50, 1), 200);
    const found = await this.rows();
    return found
      .map(toRow)
      .filter(
        (row) =>
          !term ||
          row.installId.toLowerCase().includes(term) ||
          row.appVersion.toLowerCase().includes(term),
      )
      .slice(0, cap);
  }

  async setSuspended(
    installId: string,
    suspended: boolean,
    reason: string,
    message: string,
    nowMs: number,
  ): Promise<boolean> {
    const found = await this.rows(installId);
    if (found.length === 0) return false;
    await fetch(
      `${restBase(this.env)}/keres_installs?install_id=eq.${encodeURIComponent(installId)}`,
      {
        method: "PATCH",
        headers: serviceHeaders(this.env),
        body: JSON.stringify({
          suspended,
          suspended_reason: suspended ? reason.slice(0, 280) : "",
          suspended_message: suspended ? message.slice(0, 500) : "",
          suspended_at_ms: suspended ? nowMs : 0,
        }),
      },
    );
    try {
      await fetch(`${restBase(this.env)}/keres_security_audit`, {
        method: "POST",
        headers: serviceHeaders(this.env),
        body: JSON.stringify({
          account_id: found[0].account_id,
          event: suspended ? "admin.install_suspend" : "admin.install_unsuspend",
          device_id: installId,
          at_ms: nowMs,
        }),
      });
    } catch {
      // Audit is observability, not control flow.
    }
    return true;
  }
}

export function telemetryConfigured(env: Env): boolean {
  return configured(env);
}
