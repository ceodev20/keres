// Device trust registry (ADR-040 anti-resale, D8: approval retired).
//
// Every device on an account is active or revoked. Email proof (the magic
// link) is the trust root — the device completing sign-in becomes active
// immediately, first or tenth. Device caps (Free 2 / Pro unlimited) bound
// sharing instead of an approval queue; revocation stays an explicit owner
// action that always wins. Pro value flows to active devices; revoked
// devices get structured denials.
//
// Privacy: heartbeats record only a 2-letter country (from the
// `cf-ipcountry` header Cloudflare sets — no IP is ever stored) plus a
// timestamp. That is enough for impossible-travel alerts and nothing more.
//
// Two implementations share this interface: an in-memory registry (local
// dev + hermetic tests, selected when Supabase is unconfigured) and the
// Supabase REST registry (production path, migration 0003 columns).

export type DeviceStatus = "active" | "pending" | "revoked";

export interface RegistryDevice {
  accountId: string;
  deviceId: string;
  name: string;
  platform: string;
  client: string;
  status: DeviceStatus;
  approvedByDevice: string | null;
  registeredAtMs: number;
  lastSeenMs: number;
  lastCountry: string;
  revoked: boolean;
  /** App version last reported by the machine (upgrade adoption signal). */
  appVersion: string;
  /** Completed sign-ins counted server-side (engagement signal). */
  signInCount: number;
}

export interface DeviceInput {
  deviceId: string;
  name: string;
  platform: string;
  client: string;
  appVersion: string;
  /** Anonymous install the report came from ("": pre-telemetry build). */
  installId: string;
}

export type ApproveOutcome =
  | { ok: true; device: RegistryDevice }
  | { ok: false; reason: "unknown-device" | "caller-not-active" };

/**
 * Payment-attested activation (paid restore). A completed Pro purchase names
 * the buying device; the webhook (or the dead-end claim) flips that device
 * from pending to active. This is NOT self-approval: the trust event is the
 * payment processor's verified event, not the device's own word — a resold
 * credential's device cannot activate this way without paying. Revoked
 * devices stay revoked (an explicit owner action always wins); already-active
 * is an idempotent no-op for webhook retries.
 */
export type ActivateOutcome =
  | { ok: true; device: RegistryDevice }
  | { ok: false; reason: "unknown-device" | "already-active" | "revoked" };

export interface DeviceRegistry {
  register(accountId: string, input: DeviceInput, nowMs: number): Promise<RegistryDevice>;
  get(accountId: string, deviceId: string): Promise<RegistryDevice | null>;
  list(accountId: string): Promise<RegistryDevice[]>;
  approve(
    accountId: string,
    targetDeviceId: string,
    approverDeviceId: string,
    approved: boolean,
    nowMs: number,
  ): Promise<ApproveOutcome>;
  revoke(accountId: string, deviceId: string, nowMs: number): Promise<boolean>;
  activatePurchaser(accountId: string, deviceId: string, nowMs: number): Promise<ActivateOutcome>;
  heartbeat(accountId: string, deviceId: string, country: string, nowMs: number): Promise<void>;
  /**
   * A completed sign-in on the device: presence now + one more sign-in
   * counted. Separate from heartbeat so sign-ins are counted exactly once
   * (poll time) while heartbeats stay cheap and frequent.
   */
  noteSignIn(accountId: string, deviceId: string, country: string, nowMs: number): Promise<void>;
}

function blank(accountId: string, input: DeviceInput, nowMs: number): RegistryDevice {
  return {
    accountId,
    deviceId: input.deviceId,
    name: input.name,
    platform: input.platform,
    client: input.client,
    status: "pending",
    approvedByDevice: null,
    registeredAtMs: nowMs,
    lastSeenMs: nowMs,
    lastCountry: "",
    revoked: false,
    appVersion: input.appVersion,
    signInCount: 0,
  };
}

export class MemoryDeviceRegistry implements DeviceRegistry {
  private rows = new Map<string, RegistryDevice>();
  /** IDs-only audit trail (accountId, event, deviceId, timestamp). Test-visible. */
  readonly audit: Array<{ accountId: string; event: string; deviceId: string; atMs: number }> = [];

  private key(accountId: string, deviceId: string): string {
    return `${accountId}\n${deviceId}`;
  }

  auditEvent(accountId: string, event: string, deviceId: string, atMs: number): void {
    this.audit.push({ accountId, event, deviceId, atMs });
  }

  async register(accountId: string, input: DeviceInput, nowMs: number): Promise<RegistryDevice> {
    const existing = this.rows.get(this.key(accountId, input.deviceId));
    if (existing) {
      // Re-registration never escalates: a revoked device stays revoked.
      // Names/platforms refresh (reinstalls); standing does not.
      existing.name = input.name || existing.name;
      existing.platform = input.platform || existing.platform;
      if (input.client) existing.client = input.client;
      if (input.appVersion) existing.appVersion = input.appVersion;
      return { ...existing };
    }
    // Email proof bootstraps trust (ADR-040 D8): every completing device is
    // the owner. No approval queue — caps and revocation bound sharing.
    const row = blank(accountId, input, nowMs);
    row.status = "active";
    row.approvedByDevice = row.deviceId;
    this.auditEvent(accountId, "device.auto_approved", row.deviceId, nowMs);
    this.rows.set(this.key(accountId, input.deviceId), row);
    return { ...row };
  }

  async get(accountId: string, deviceId: string): Promise<RegistryDevice | null> {
    const row = this.rows.get(this.key(accountId, deviceId));
    return row ? { ...row } : null;
  }

  async list(accountId: string): Promise<RegistryDevice[]> {
    return [...this.rows.values()]
      .filter((row) => row.accountId === accountId)
      .sort((a, b) => b.lastSeenMs - a.lastSeenMs)
      .map((row) => ({ ...row }));
  }

  async approve(
    accountId: string,
    targetDeviceId: string,
    approverDeviceId: string,
    approved: boolean,
    nowMs: number,
  ): Promise<ApproveOutcome> {
    const approver = this.rows.get(this.key(accountId, approverDeviceId));
    if (!approver || approver.status !== "active") {
      return { ok: false, reason: "caller-not-active" };
    }
    const target = this.rows.get(this.key(accountId, targetDeviceId));
    if (!target) return { ok: false, reason: "unknown-device" };
    // Self-approval changes nothing (an active device approving itself is a
    // no-op, a pending device cannot approve — caught above).
    if (target.deviceId !== approverDeviceId) {
      target.status = approved ? "active" : "revoked";
      target.revoked = !approved;
      target.approvedByDevice = approved ? approverDeviceId : target.approvedByDevice;
      target.lastSeenMs = nowMs;
      this.auditEvent(
        accountId,
        approved ? "device.approved" : "device.denied",
        targetDeviceId,
        nowMs,
      );
    }
    return { ok: true, device: { ...target } };
  }

  async revoke(accountId: string, deviceId: string, nowMs: number): Promise<boolean> {
    const row = this.rows.get(this.key(accountId, deviceId));
    if (!row) return false;
    row.status = "revoked";
    row.revoked = true;
    row.lastSeenMs = nowMs;
    this.auditEvent(accountId, "device.revoked", deviceId, nowMs);
    return true;
  }

  async activatePurchaser(
    accountId: string,
    deviceId: string,
    nowMs: number,
  ): Promise<ActivateOutcome> {
    const row = this.rows.get(this.key(accountId, deviceId));
    if (!row) return { ok: false, reason: "unknown-device" };
    if (row.status === "revoked" || row.revoked) return { ok: false, reason: "revoked" };
    if (row.status === "active") return { ok: true, device: { ...row } };
    row.status = "active";
    row.approvedByDevice = row.deviceId;
    row.lastSeenMs = nowMs;
    this.auditEvent(accountId, "device.auto_approved_purchase", deviceId, nowMs);
    return { ok: true, device: { ...row } };
  }

  async heartbeat(
    accountId: string,
    deviceId: string,
    country: string,
    nowMs: number,
  ): Promise<void> {
    const row = this.rows.get(this.key(accountId, deviceId));
    if (!row) return;
    row.lastSeenMs = nowMs;
    if (country) row.lastCountry = country;
  }

  async noteSignIn(
    accountId: string,
    deviceId: string,
    country: string,
    nowMs: number,
  ): Promise<void> {
    const row = this.rows.get(this.key(accountId, deviceId));
    if (!row) return;
    row.lastSeenMs = nowMs;
    if (country) row.lastCountry = country;
    row.signInCount += 1;
  }
}

/**
 * Account-level suspicion signals, computed on list. Advisory only — the
 * backend never auto-bans (a family on holiday looks like sharing to naive
 * heuristics). The desktop shows these and suggests a review; the owner
 * decides. Possible values: "geo-spread" (active devices across 3+
 * countries in 7 days).
 */
export function deviceAlerts(devices: RegistryDevice[], nowMs: number): string[] {
  const week = 7 * 24 * 60 * 60 * 1000;
  const active = devices.filter((d) => d.status === "active" && nowMs - d.lastSeenMs < week);
  const countries = new Set(active.map((d) => d.lastCountry).filter(Boolean));
  const alerts: string[] = [];
  if (countries.size >= 3) alerts.push("geo-spread");
  return alerts;
}
