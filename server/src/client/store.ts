// Client access persistence (Stage 32G). Memory for tests, Supabase REST for
// deployments. Stores only verifiers and metadata, never client passkeys,
// invite codes, cookies, or workspace contents.

import type { Env } from "../types.js";
import type {
  AccessKeyStatus,
  AgencyMessage,
  ClientRole,
  ClientSeat,
  ClientSession,
  MessagePriority,
  MessageReceipt,
  SeatStatus,
} from "./model.js";

export interface ClientAccessStore {
  createAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void>;
  getAccessKey(keyId: string): Promise<import("./model.js").WorkspaceAccessKey | null>;
  listAccessKeys(workspaceId: string): Promise<import("./model.js").WorkspaceAccessKey[]>;
  updateAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void>;

  /** Atomically consume an active key exactly once. */
  consumeAccessKey(keyId: string, nowMs: number, deviceId: string): Promise<boolean>;

  createSeat(seat: ClientSeat): Promise<void>;
  getSeat(seatId: string): Promise<ClientSeat | null>;
  listSeats(workspaceId: string): Promise<ClientSeat[]>;
  updateSeat(seat: ClientSeat): Promise<void>;

  createSession(session: ClientSession): Promise<void>;
  getSessionByHash(hash: string): Promise<ClientSession | null>;
  updateSession(session: ClientSession): Promise<void>;
  revokeSessionsForSeat(seatId: string, nowMs: number): Promise<void>;

  createMessage(message: AgencyMessage): Promise<void>;
  getMessage(messageId: string): Promise<AgencyMessage | null>;
  listMessages(workspaceId: string): Promise<AgencyMessage[]>;
  updateMessage(message: AgencyMessage): Promise<void>;

  upsertReceipt(receipt: MessageReceipt): Promise<void>;
  getReceipt(messageId: string, seatId: string): Promise<MessageReceipt | null>;
  listReceipts(messageId: string): Promise<MessageReceipt[]>;
  listReceiptsForSeat(seatId: string): Promise<MessageReceipt[]>;

  saveClientPush(row: import("./model.js").ClientPushSubscription): Promise<void>;
  listClientPushForSeat(seatId: string): Promise<import("./model.js").ClientPushSubscription[]>;
  listAllClientPush(): Promise<import("./model.js").ClientPushSubscription[]>;
  revokeClientPushByEndpoint(seatId: string, endpoint: string, nowMs: number): Promise<void>;
  revokeClientPushForSeat(seatId: string, nowMs: number): Promise<void>;
  markClientPushDead(id: string, nowMs: number): Promise<void>;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class MemoryClientAccessStore implements ClientAccessStore {
  private keys = new Map<string, import("./model.js").WorkspaceAccessKey>();
  private seats = new Map<string, ClientSeat>();
  private sessions = new Map<string, ClientSession>();
  private messages = new Map<string, AgencyMessage>();
  private receipts = new Map<string, MessageReceipt>();
  private push = new Map<string, import("./model.js").ClientPushSubscription>();

  private static receiptKey(messageId: string, seatId: string): string {
    return `${messageId}/${seatId}`;
  }

  async createAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void> {
    this.keys.set(key.keyId, clone(key));
  }
  async getAccessKey(keyId: string): Promise<import("./model.js").WorkspaceAccessKey | null> {
    const found = this.keys.get(keyId);
    return found ? clone(found) : null;
  }
  async listAccessKeys(workspaceId: string): Promise<import("./model.js").WorkspaceAccessKey[]> {
    return [...this.keys.values()]
      .filter((key) => key.workspaceId === workspaceId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .map(clone);
  }
  async updateAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void> {
    this.keys.set(key.keyId, clone(key));
  }
  async consumeAccessKey(keyId: string, nowMs: number, deviceId: string): Promise<boolean> {
    const key = this.keys.get(keyId);
    if (!key || key.status !== "active" || key.expiresAtMs <= nowMs) return false;
    this.keys.set(keyId, {
      ...key,
      status: "consumed",
      consumedAtMs: nowMs,
      consumedDeviceId: deviceId,
      lastUsedAtMs: nowMs,
      updatedAtMs: nowMs,
    });
    return true;
  }

  async createSeat(seat: ClientSeat): Promise<void> {
    this.seats.set(seat.seatId, clone(seat));
  }
  async getSeat(seatId: string): Promise<ClientSeat | null> {
    const found = this.seats.get(seatId);
    return found ? clone(found) : null;
  }
  async listSeats(workspaceId: string): Promise<ClientSeat[]> {
    return [...this.seats.values()]
      .filter((seat) => seat.workspaceId === workspaceId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .map(clone);
  }
  async updateSeat(seat: ClientSeat): Promise<void> {
    this.seats.set(seat.seatId, clone(seat));
  }

  async createSession(session: ClientSession): Promise<void> {
    this.sessions.set(session.sessionId, clone(session));
  }
  async getSessionByHash(hash: string): Promise<ClientSession | null> {
    for (const session of this.sessions.values()) {
      if (session.sessionHash === hash) return clone(session);
    }
    return null;
  }
  async updateSession(session: ClientSession): Promise<void> {
    this.sessions.set(session.sessionId, clone(session));
  }
  async revokeSessionsForSeat(seatId: string, nowMs: number): Promise<void> {
    for (const [id, session] of this.sessions) {
      if (session.seatId === seatId && !session.revokedAtMs) {
        this.sessions.set(id, { ...session, revokedAtMs: nowMs });
      }
    }
  }

  async createMessage(message: AgencyMessage): Promise<void> {
    this.messages.set(message.messageId, clone(message));
  }
  async getMessage(messageId: string): Promise<AgencyMessage | null> {
    const found = this.messages.get(messageId);
    return found ? clone(found) : null;
  }
  async listMessages(workspaceId: string): Promise<AgencyMessage[]> {
    return [...this.messages.values()]
      .filter((message) => message.workspaceId === workspaceId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .map(clone);
  }
  async updateMessage(message: AgencyMessage): Promise<void> {
    this.messages.set(message.messageId, clone(message));
  }

  async upsertReceipt(receipt: MessageReceipt): Promise<void> {
    this.receipts.set(
      MemoryClientAccessStore.receiptKey(receipt.messageId, receipt.seatId),
      clone(receipt),
    );
  }
  async getReceipt(messageId: string, seatId: string): Promise<MessageReceipt | null> {
    const found = this.receipts.get(MemoryClientAccessStore.receiptKey(messageId, seatId));
    return found ? clone(found) : null;
  }
  async listReceipts(messageId: string): Promise<MessageReceipt[]> {
    return [...this.receipts.values()]
      .filter((receipt) => receipt.messageId === messageId)
      .map(clone);
  }
  async listReceiptsForSeat(seatId: string): Promise<MessageReceipt[]> {
    return [...this.receipts.values()]
      .filter((receipt) => receipt.seatId === seatId)
      .map(clone);
  }

  async saveClientPush(row: import("./model.js").ClientPushSubscription): Promise<void> {
    this.push.set(row.id, clone(row));
  }
  async listClientPushForSeat(
    seatId: string,
  ): Promise<import("./model.js").ClientPushSubscription[]> {
    return [...this.push.values()]
      .filter((row) => row.seatId === seatId && !row.revokedAtMs)
      .map(clone);
  }
  async listAllClientPush(): Promise<import("./model.js").ClientPushSubscription[]> {
    return [...this.push.values()].filter((row) => !row.revokedAtMs).map(clone);
  }
  async revokeClientPushByEndpoint(seatId: string, endpoint: string, nowMs: number): Promise<void> {
    for (const [id, row] of this.push) {
      if (row.seatId === seatId && row.endpoint === endpoint) {
        this.push.set(id, { ...row, revokedAtMs: nowMs });
      }
    }
  }
  async revokeClientPushForSeat(seatId: string, nowMs: number): Promise<void> {
    for (const [id, row] of this.push) {
      if (row.seatId === seatId) this.push.set(id, { ...row, revokedAtMs: nowMs });
    }
  }
  async markClientPushDead(id: string, nowMs: number): Promise<void> {
    const row = this.push.get(id);
    if (row) this.push.set(id, { ...row, revokedAtMs: nowMs });
  }
}

// --- Supabase (service role) -------------------------------------------------

interface KeyRow {
  key_id: string;
  org_id: string;
  workspace_id: string;
  label: string;
  role: string;
  salt_b64: string;
  hash_b64: string;
  iterations: number;
  status: string;
  expires_at: string;
  created_by: string;
  created_at: string;
  updated_at: string;
  consumed_at: string | null;
  consumed_device_id: string;
  last_used_at: string | null;
  revoked_at: string | null;
}
interface SeatRow {
  seat_id: string;
  org_id: string;
  workspace_id: string;
  key_id: string;
  label: string;
  role: string;
  device_id: string;
  device_name: string;
  passkey_salt_b64: string;
  passkey_hash_b64: string;
  passkey_iterations: number;
  setup_hash_b64: string;
  setup_expires_at: string | null;
  status: string;
  failed_attempts: number;
  locked_until: string | null;
  created_at: string;
  updated_at: string;
  last_seen_at: string | null;
  revoked_at: string | null;
}
interface SessionRow {
  session_id: string;
  session_hash: string;
  seat_id: string;
  org_id: string;
  workspace_id: string;
  device_id: string;
  device_name: string;
  created_at: string;
  last_seen_at: string;
  expires_at: string;
  absolute_expires_at: string;
  revoked_at: string | null;
}
interface MessageRow {
  message_id: string;
  org_id: string;
  workspace_id: string;
  seat_id: string;
  title: string;
  body: string;
  priority: string;
  link: string | null;
  created_by: string;
  created_at: string;
  expires_at: string;
  archived_at: string | null;
}
interface ClientPushRow {
  id: string;
  seat_id: string;
  endpoint: string;
  p256dh: string;
  auth: string;
  user_agent: string;
  created_at: string;
  last_seen_at: string;
  revoked_at: string | null;
}

interface ReceiptRow {
  message_id: string;
  seat_id: string;
  delivered_at: string;
  read_at: string | null;
  acknowledged_at: string | null;
}

function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "return=minimal",
  };
}
function base(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}
function iso(ms: number): string {
  return new Date(ms).toISOString();
}
function ms(value: string | null): number {
  return value ? Date.parse(value) || 0 : 0;
}

export class SupabaseClientAccessStore implements ClientAccessStore {
  constructor(private env: Env) {}

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${base(this.env)}${path}`, {
      ...init,
      headers: { ...headers(this.env), ...(init.headers ?? {}) },
    });
  }
  private async rows<T>(path: string): Promise<T[]> {
    const res = await this.request(path);
    if (!res.ok) throw new Error(`CLIENT_STORE_${res.status}`);
    return (await res.json()) as T[];
  }
  private async insert(table: string, row: Record<string, unknown>): Promise<void> {
    const res = await this.request(`/${table}`, { method: "POST", body: JSON.stringify(row) });
    if (!res.ok && res.status !== 409) throw new Error(`CLIENT_STORE_${res.status}`);
  }
  private async upsert(table: string, row: Record<string, unknown>, conflict: string): Promise<void> {
    const res = await this.request(`/${table}?on_conflict=${conflict}`, {
      method: "POST",
      headers: { Prefer: "resolution=merge-duplicates,return=minimal" },
      body: JSON.stringify(row),
    });
    if (!res.ok) throw new Error(`CLIENT_STORE_${res.status}`);
  }
  private async patch(table: string, filter: string, row: Record<string, unknown>): Promise<void> {
    const res = await this.request(`/${table}?${filter}`, {
      method: "PATCH",
      body: JSON.stringify(row),
    });
    if (!res.ok) throw new Error(`CLIENT_STORE_${res.status}`);
  }

  async createAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void> {
    await this.insert("keres_workspace_access_keys", keyToRow(key));
  }
  async getAccessKey(keyId: string): Promise<import("./model.js").WorkspaceAccessKey | null> {
    const rows = await this.rows<KeyRow>(
      `/keres_workspace_access_keys?key_id=eq.${encodeURIComponent(keyId)}&select=*&limit=1`,
    );
    return rows[0] ? keyFromRow(rows[0]) : null;
  }
  async listAccessKeys(workspaceId: string): Promise<import("./model.js").WorkspaceAccessKey[]> {
    const rows = await this.rows<KeyRow>(
      `/keres_workspace_access_keys?workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&select=*&order=created_at.desc`,
    );
    return rows.map(keyFromRow);
  }
  async updateAccessKey(key: import("./model.js").WorkspaceAccessKey): Promise<void> {
    await this.patch("keres_workspace_access_keys", `key_id=eq.${encodeURIComponent(key.keyId)}`, {
      status: key.status,
      consumed_at: key.consumedAtMs ? iso(key.consumedAtMs) : null,
      consumed_device_id: key.consumedDeviceId,
      last_used_at: key.lastUsedAtMs ? iso(key.lastUsedAtMs) : null,
      revoked_at: key.revokedAtMs ? iso(key.revokedAtMs) : null,
      updated_at: iso(key.updatedAtMs),
    });
  }
  async consumeAccessKey(keyId: string, nowMs: number, deviceId: string): Promise<boolean> {
    const res = await this.request(
      `/keres_workspace_access_keys?key_id=eq.${encodeURIComponent(keyId)}&status=eq.active`,
      {
        method: "PATCH",
        headers: {
          Prefer: "return=representation",
        },
        body: JSON.stringify({
          status: "consumed",
          consumed_at: iso(nowMs),
          consumed_device_id: deviceId,
          last_used_at: iso(nowMs),
          updated_at: iso(nowMs),
        }),
      },
    );
    if (!res.ok) return false;
    const rows = (await res.json()) as Array<{ key_id: string }>;
    return rows.length === 1;
  }

  async createSeat(seat: ClientSeat): Promise<void> {
    await this.insert("keres_client_seats", seatToRow(seat));
  }
  async getSeat(seatId: string): Promise<ClientSeat | null> {
    const rows = await this.rows<SeatRow>(
      `/keres_client_seats?seat_id=eq.${encodeURIComponent(seatId)}&select=*&limit=1`,
    );
    return rows[0] ? seatFromRow(rows[0]) : null;
  }
  async listSeats(workspaceId: string): Promise<ClientSeat[]> {
    const rows = await this.rows<SeatRow>(
      `/keres_client_seats?workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&select=*&order=created_at.desc`,
    );
    return rows.map(seatFromRow);
  }
  async updateSeat(seat: ClientSeat): Promise<void> {
    await this.patch("keres_client_seats", `seat_id=eq.${encodeURIComponent(seat.seatId)}`, {
      device_id: seat.deviceId,
      device_name: seat.deviceName,
      passkey_salt_b64: seat.passkeySaltB64,
      passkey_hash_b64: seat.passkeyHashB64,
      passkey_iterations: seat.passkeyIterations,
      setup_hash_b64: seat.setupHashB64,
      setup_expires_at: seat.setupExpiresAtMs ? iso(seat.setupExpiresAtMs) : null,
      status: seat.status,
      failed_attempts: seat.failedAttempts,
      locked_until: seat.lockedUntilMs ? iso(seat.lockedUntilMs) : null,
      last_seen_at: seat.lastSeenAtMs ? iso(seat.lastSeenAtMs) : null,
      revoked_at: seat.revokedAtMs ? iso(seat.revokedAtMs) : null,
      updated_at: iso(seat.updatedAtMs),
    });
  }

  async createSession(session: ClientSession): Promise<void> {
    await this.insert("keres_client_sessions", sessionToRow(session));
  }
  async getSessionByHash(hash: string): Promise<ClientSession | null> {
    const rows = await this.rows<SessionRow>(
      `/keres_client_sessions?session_hash=eq.${encodeURIComponent(hash)}&select=*&limit=1`,
    );
    return rows[0] ? sessionFromRow(rows[0]) : null;
  }
  async updateSession(session: ClientSession): Promise<void> {
    await this.patch(
      "keres_client_sessions",
      `session_id=eq.${encodeURIComponent(session.sessionId)}`,
      {
        last_seen_at: iso(session.lastSeenAtMs),
        expires_at: iso(session.expiresAtMs),
        revoked_at: session.revokedAtMs ? iso(session.revokedAtMs) : null,
      },
    );
  }
  async revokeSessionsForSeat(seatId: string, nowMs: number): Promise<void> {
    await this.patch("keres_client_sessions", `seat_id=eq.${encodeURIComponent(seatId)}`, {
      revoked_at: iso(nowMs),
    });
  }

  async createMessage(message: AgencyMessage): Promise<void> {
    await this.insert("keres_agency_messages", messageToRow(message));
  }
  async getMessage(messageId: string): Promise<AgencyMessage | null> {
    const rows = await this.rows<MessageRow>(
      `/keres_agency_messages?message_id=eq.${encodeURIComponent(messageId)}&select=*&limit=1`,
    );
    return rows[0] ? messageFromRow(rows[0]) : null;
  }
  async listMessages(workspaceId: string): Promise<AgencyMessage[]> {
    const rows = await this.rows<MessageRow>(
      `/keres_agency_messages?workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&select=*&order=created_at.desc`,
    );
    return rows.map(messageFromRow);
  }
  async updateMessage(message: AgencyMessage): Promise<void> {
    await this.patch(
      "keres_agency_messages",
      `message_id=eq.${encodeURIComponent(message.messageId)}`,
      { archived_at: message.archivedAtMs ? iso(message.archivedAtMs) : null },
    );
  }

  async upsertReceipt(receipt: MessageReceipt): Promise<void> {
    await this.upsert(
      "keres_message_receipts",
      {
        message_id: receipt.messageId,
        seat_id: receipt.seatId,
        delivered_at: iso(receipt.deliveredAtMs || Date.now()),
        read_at: receipt.readAtMs ? iso(receipt.readAtMs) : null,
        acknowledged_at: receipt.acknowledgedAtMs ? iso(receipt.acknowledgedAtMs) : null,
      },
      "message_id,seat_id",
    );
  }
  async getReceipt(messageId: string, seatId: string): Promise<MessageReceipt | null> {
    const rows = await this.rows<ReceiptRow>(
      `/keres_message_receipts?message_id=eq.${encodeURIComponent(messageId)}` +
        `&seat_id=eq.${encodeURIComponent(seatId)}&select=*&limit=1`,
    );
    return rows[0] ? receiptFromRow(rows[0]) : null;
  }
  async listReceipts(messageId: string): Promise<MessageReceipt[]> {
    const rows = await this.rows<ReceiptRow>(
      `/keres_message_receipts?message_id=eq.${encodeURIComponent(messageId)}&select=*`,
    );
    return rows.map(receiptFromRow);
  }
  async listReceiptsForSeat(seatId: string): Promise<MessageReceipt[]> {
    const rows = await this.rows<ReceiptRow>(
      `/keres_message_receipts?seat_id=eq.${encodeURIComponent(seatId)}&select=*`,
    );
    return rows.map(receiptFromRow);
  }

  async saveClientPush(row: import("./model.js").ClientPushSubscription): Promise<void> {
    await this.upsert(
      "keres_client_push_subscriptions",
      {
        id: row.id,
        seat_id: row.seatId,
        endpoint: row.endpoint,
        p256dh: row.p256dh,
        auth: row.auth,
        user_agent: row.userAgent,
        created_at: iso(row.createdAtMs),
        last_seen_at: iso(row.lastSeenAtMs),
        revoked_at: row.revokedAtMs ? iso(row.revokedAtMs) : null,
      },
      "endpoint",
    );
  }

  async listClientPushForSeat(
    seatId: string,
  ): Promise<import("./model.js").ClientPushSubscription[]> {
    const rows = await this.rows<ClientPushRow>(
      `/keres_client_push_subscriptions?seat_id=eq.${encodeURIComponent(seatId)}` +
        `&revoked_at=is.null&select=*`,
    );
    return rows.map(clientPushFromRow);
  }

  async listAllClientPush(): Promise<import("./model.js").ClientPushSubscription[]> {
    const rows = await this.rows<ClientPushRow>(
      `/keres_client_push_subscriptions?revoked_at=is.null&select=*&limit=10000`,
    );
    return rows.map(clientPushFromRow);
  }

  async revokeClientPushByEndpoint(
    seatId: string,
    endpoint: string,
    nowMs: number,
  ): Promise<void> {
    await this.patch(
      "keres_client_push_subscriptions",
      `seat_id=eq.${encodeURIComponent(seatId)}&endpoint=eq.${encodeURIComponent(endpoint)}`,
      { revoked_at: iso(nowMs) },
    );
  }

  async revokeClientPushForSeat(seatId: string, nowMs: number): Promise<void> {
    await this.patch(
      "keres_client_push_subscriptions",
      `seat_id=eq.${encodeURIComponent(seatId)}&revoked_at=is.null`,
      { revoked_at: iso(nowMs) },
    );
  }

  async markClientPushDead(id: string, nowMs: number): Promise<void> {
    await this.patch(
      "keres_client_push_subscriptions",
      `id=eq.${encodeURIComponent(id)}`,
      { revoked_at: iso(nowMs) },
    );
  }
}

function clientPushFromRow(
  row: ClientPushRow,
): import("./model.js").ClientPushSubscription {
  return {
    id: row.id,
    seatId: row.seat_id,
    endpoint: row.endpoint,
    p256dh: row.p256dh,
    auth: row.auth,
    userAgent: row.user_agent,
    createdAtMs: ms(row.created_at),
    lastSeenAtMs: ms(row.last_seen_at),
    revokedAtMs: ms(row.revoked_at),
  };
}

function keyFromRow(row: KeyRow): import("./model.js").WorkspaceAccessKey {
  return {
    keyId: row.key_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    label: row.label,
    role: row.role === "operator" ? "operator" : "viewer",
    saltB64: row.salt_b64,
    hashB64: row.hash_b64,
    iterations: row.iterations,
    status: (["active", "consumed", "revoked", "expired"].includes(row.status)
      ? row.status
      : "active") as AccessKeyStatus,
    expiresAtMs: ms(row.expires_at),
    createdBy: row.created_by,
    createdAtMs: ms(row.created_at),
    updatedAtMs: ms(row.updated_at),
    consumedAtMs: ms(row.consumed_at),
    consumedDeviceId: row.consumed_device_id,
    lastUsedAtMs: ms(row.last_used_at),
    revokedAtMs: ms(row.revoked_at),
  };
}
function keyToRow(key: import("./model.js").WorkspaceAccessKey): Record<string, unknown> {
  return {
    key_id: key.keyId,
    org_id: key.orgId,
    workspace_id: key.workspaceId,
    label: key.label,
    role: key.role,
    salt_b64: key.saltB64,
    hash_b64: key.hashB64,
    iterations: key.iterations,
    status: key.status,
    expires_at: iso(key.expiresAtMs),
    created_by: key.createdBy,
    created_at: iso(key.createdAtMs),
    updated_at: iso(key.updatedAtMs),
  };
}
function seatFromRow(row: SeatRow): ClientSeat {
  return {
    seatId: row.seat_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    keyId: row.key_id,
    label: row.label,
    role: row.role === "operator" ? "operator" : "viewer",
    deviceId: row.device_id,
    deviceName: row.device_name,
    passkeySaltB64: row.passkey_salt_b64,
    passkeyHashB64: row.passkey_hash_b64,
    passkeyIterations: row.passkey_iterations,
    setupHashB64: row.setup_hash_b64,
    setupExpiresAtMs: ms(row.setup_expires_at),
    status: (row.status === "active" || row.status === "revoked" ? row.status : "setup") as SeatStatus,
    failedAttempts: row.failed_attempts,
    lockedUntilMs: ms(row.locked_until),
    createdAtMs: ms(row.created_at),
    updatedAtMs: ms(row.updated_at),
    lastSeenAtMs: ms(row.last_seen_at),
    revokedAtMs: ms(row.revoked_at),
  };
}
function seatToRow(seat: ClientSeat): Record<string, unknown> {
  return {
    seat_id: seat.seatId,
    org_id: seat.orgId,
    workspace_id: seat.workspaceId,
    key_id: seat.keyId,
    label: seat.label,
    role: seat.role,
    device_id: seat.deviceId,
    device_name: seat.deviceName,
    passkey_salt_b64: seat.passkeySaltB64,
    passkey_hash_b64: seat.passkeyHashB64,
    passkey_iterations: seat.passkeyIterations,
    setup_hash_b64: seat.setupHashB64,
    setup_expires_at: seat.setupExpiresAtMs ? iso(seat.setupExpiresAtMs) : null,
    status: seat.status,
    failed_attempts: seat.failedAttempts,
    locked_until: seat.lockedUntilMs ? iso(seat.lockedUntilMs) : null,
    created_at: iso(seat.createdAtMs),
    updated_at: iso(seat.updatedAtMs),
    last_seen_at: seat.lastSeenAtMs ? iso(seat.lastSeenAtMs) : null,
    revoked_at: seat.revokedAtMs ? iso(seat.revokedAtMs) : null,
  };
}
function sessionFromRow(row: SessionRow): ClientSession {
  return {
    sessionId: row.session_id,
    sessionHash: row.session_hash,
    seatId: row.seat_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    deviceId: row.device_id,
    deviceName: row.device_name,
    createdAtMs: ms(row.created_at),
    lastSeenAtMs: ms(row.last_seen_at),
    expiresAtMs: ms(row.expires_at),
    absoluteExpiresAtMs: ms(row.absolute_expires_at),
    revokedAtMs: ms(row.revoked_at),
  };
}
function sessionToRow(session: ClientSession): Record<string, unknown> {
  return {
    session_id: session.sessionId,
    session_hash: session.sessionHash,
    seat_id: session.seatId,
    org_id: session.orgId,
    workspace_id: session.workspaceId,
    device_id: session.deviceId,
    device_name: session.deviceName,
    created_at: iso(session.createdAtMs),
    last_seen_at: iso(session.lastSeenAtMs),
    expires_at: iso(session.expiresAtMs),
    absolute_expires_at: iso(session.absoluteExpiresAtMs),
  };
}
function messageFromRow(row: MessageRow): AgencyMessage {
  return {
    messageId: row.message_id,
    orgId: row.org_id,
    workspaceId: row.workspace_id,
    seatId: row.seat_id,
    title: row.title,
    body: row.body,
    priority: (row.priority === "low" || row.priority === "high"
      ? row.priority
      : "normal") as MessagePriority,
    link: row.link,
    createdBy: row.created_by,
    createdAtMs: ms(row.created_at),
    expiresAtMs: ms(row.expires_at),
    archivedAtMs: ms(row.archived_at),
  };
}
function messageToRow(message: AgencyMessage): Record<string, unknown> {
  return {
    message_id: message.messageId,
    org_id: message.orgId,
    workspace_id: message.workspaceId,
    seat_id: message.seatId,
    title: message.title,
    body: message.body,
    priority: message.priority,
    link: message.link,
    created_by: message.createdBy,
    created_at: iso(message.createdAtMs),
    expires_at: iso(message.expiresAtMs),
  };
}
function receiptFromRow(row: ReceiptRow): MessageReceipt {
  return {
    messageId: row.message_id,
    seatId: row.seat_id,
    deliveredAtMs: ms(row.delivered_at),
    readAtMs: ms(row.read_at),
    acknowledgedAtMs: ms(row.acknowledged_at),
  };
}

/** Re-exported so stores can stay type-safe without importing model twice. */
export type { ClientRole };
