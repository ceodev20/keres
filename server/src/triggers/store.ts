// Trigger persistence: Supabase in deployed environments, memory for tests.

import type { Env } from "../types.js";
import type { TaskTrigger, TriggerEvent, TriggerEventStatus, TriggerSampleField } from "./model.js";

type Row = Record<string, unknown>;

export interface TriggerStore {
  list(
    accountId: string,
    filters?: { workspaceId?: string; taskId?: string },
  ): Promise<TaskTrigger[]>;
  get(accountId: string, triggerId: string): Promise<TaskTrigger | null>;
  getById(triggerId: string): Promise<TaskTrigger | null>;
  getByProviderTriggerId(provider: string, providerTriggerId: string): Promise<TaskTrigger | null>;
  getByPublicTokenHash(hash: string): Promise<TaskTrigger | null>;
  save(trigger: TaskTrigger): Promise<TaskTrigger>;
  create(trigger: TaskTrigger): Promise<TaskTrigger>;
  remove(triggerId: string): Promise<void>;
  recordEvent(event: TriggerEvent): Promise<boolean>;
  updateEvent(event: TriggerEvent): Promise<void>;
  listEvents(triggerId: string, limit: number): Promise<TriggerEvent[]>;
  updateSample(
    triggerId: string,
    fields: TriggerSampleField[],
    payload: unknown,
    atMs: number,
  ): Promise<void>;
  updateStatus(
    triggerId: string,
    patch: Partial<
      Pick<TaskTrigger, "state" | "enabled" | "lastEventAtMs" | "lastError" | "updatedAtMs">
    >,
  ): Promise<void>;
}

function triggerFromRow(row: Row): TaskTrigger {
  return {
    triggerId: String(row.trigger_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    taskId: String(row.task_id),
    taskName: String(row.task_name ?? ""),
    profileGroupId: String(row.profile_group_id ?? ""),
    name: String(row.name ?? ""),
    kind: String(row.kind) as TaskTrigger["kind"],
    provider: String(row.provider) as TaskTrigger["provider"],
    enabled: Boolean(row.enabled),
    state: String(row.state) as TaskTrigger["state"],
    providerTriggerId: String(row.provider_trigger_id ?? ""),
    providerSlug: String(row.provider_slug ?? ""),
    providerEventName: String(row.provider_event_name ?? ""),
    connectedAccountId: String(row.connected_account_id ?? ""),
    config:
      row.config && typeof row.config === "object" ? (row.config as Record<string, unknown>) : {},
    publicId: String(row.public_id ?? ""),
    publicTokenHash: String(row.public_token_hash ?? ""),
    signingSecretCipher: String(row.signing_secret_cipher ?? ""),
    sampleFields: Array.isArray(row.sample_fields)
      ? (row.sample_fields as TriggerSampleField[])
      : [],
    samplePayload: row.sample_payload ?? null,
    sampleAtMs: Number(row.sample_at_ms) || 0,
    overlapPolicy: row.overlap_policy === "skip" ? "skip" : "queue",
    cooldownSeconds: Number(row.cooldown_seconds) || 0,
    maxPending: Number(row.max_pending) || 10,
    lastEventAtMs: Number(row.last_event_at_ms) || 0,
    lastError: String(row.last_error ?? ""),
    createdAtMs: Number(row.created_at_ms) || 0,
    updatedAtMs: Number(row.updated_at_ms) || 0,
  };
}

function triggerRow(trigger: TaskTrigger): Row {
  return {
    trigger_id: trigger.triggerId,
    account_id: trigger.accountId,
    org_id: trigger.orgId,
    workspace_id: trigger.workspaceId,
    task_id: trigger.taskId,
    task_name: trigger.taskName,
    profile_group_id: trigger.profileGroupId,
    name: trigger.name,
    kind: trigger.kind,
    provider: trigger.provider,
    enabled: trigger.enabled,
    state: trigger.state,
    provider_trigger_id: trigger.providerTriggerId,
    provider_slug: trigger.providerSlug,
    provider_event_name: trigger.providerEventName,
    connected_account_id: trigger.connectedAccountId,
    config: trigger.config,
    public_id: trigger.publicId,
    public_token_hash: trigger.publicTokenHash,
    signing_secret_cipher: trigger.signingSecretCipher,
    sample_fields: trigger.sampleFields,
    sample_payload: trigger.samplePayload,
    sample_at_ms: trigger.sampleAtMs,
    overlap_policy: trigger.overlapPolicy,
    cooldown_seconds: trigger.cooldownSeconds,
    max_pending: trigger.maxPending,
    last_event_at_ms: trigger.lastEventAtMs,
    last_error: trigger.lastError,
    created_at_ms: trigger.createdAtMs,
    updated_at_ms: trigger.updatedAtMs,
  };
}

function eventFromRow(row: Row): TriggerEvent {
  return {
    eventId: String(row.event_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    triggerId: String(row.trigger_id),
    provider: String(row.provider) as TriggerEvent["provider"],
    providerEventId: String(row.provider_event_id ?? ""),
    eventType: String(row.event_type ?? ""),
    idempotencyKey: String(row.idempotency_key ?? ""),
    status: String(row.status) as TriggerEventStatus,
    payload: row.payload ?? null,
    variables:
      row.variables && typeof row.variables === "object"
        ? (row.variables as Record<string, string>)
        : {},
    jobId: String(row.job_id ?? ""),
    summary: String(row.summary ?? ""),
    receivedAtMs: Number(row.received_at_ms) || 0,
    createdAtMs: Number(row.created_at_ms) || 0,
  };
}

function eventRow(event: TriggerEvent): Row {
  return {
    event_id: event.eventId,
    account_id: event.accountId,
    org_id: event.orgId,
    workspace_id: event.workspaceId,
    trigger_id: event.triggerId,
    provider: event.provider,
    provider_event_id: event.providerEventId,
    event_type: event.eventType,
    idempotency_key: event.idempotencyKey,
    status: event.status,
    payload: event.payload,
    variables: event.variables,
    job_id: event.jobId,
    summary: event.summary,
    received_at_ms: event.receivedAtMs,
    created_at_ms: event.createdAtMs,
  };
}

export class MemoryTriggerStore implements TriggerStore {
  private triggers = new Map<string, TaskTrigger>();
  private events = new Map<string, TriggerEvent>();
  async list(accountId: string, filters: { workspaceId?: string; taskId?: string } = {}) {
    return [...this.triggers.values()]
      .filter(
        (trigger) =>
          trigger.accountId === accountId &&
          (!filters.workspaceId || trigger.workspaceId === filters.workspaceId) &&
          (!filters.taskId || trigger.taskId === filters.taskId),
      )
      .sort((a, b) => b.updatedAtMs - a.updatedAtMs);
  }
  async get(accountId: string, triggerId: string) {
    const trigger = this.triggers.get(triggerId);
    return trigger && trigger.accountId === accountId ? trigger : null;
  }
  async getById(triggerId: string) {
    return this.triggers.get(triggerId) ?? null;
  }
  async getByProviderTriggerId(provider: string, providerTriggerId: string) {
    return (
      [...this.triggers.values()].find(
        (trigger) =>
          trigger.provider === provider && trigger.providerTriggerId === providerTriggerId,
      ) ?? null
    );
  }
  async getByPublicTokenHash(hash: string) {
    return (
      [...this.triggers.values()].find(
        (trigger) => trigger.publicTokenHash && trigger.publicTokenHash === hash,
      ) ?? null
    );
  }
  async save(trigger: TaskTrigger) {
    this.triggers.set(trigger.triggerId, { ...trigger });
    return trigger;
  }
  async create(trigger: TaskTrigger) {
    this.triggers.set(trigger.triggerId, { ...trigger });
    return trigger;
  }
  async remove(triggerId: string) {
    this.triggers.delete(triggerId);
  }
  async recordEvent(event: TriggerEvent): Promise<boolean> {
    for (const existing of this.events.values()) {
      if (!existing.triggerId) continue;
      if (
        event.providerEventId &&
        existing.provider === event.provider &&
        existing.providerEventId === event.providerEventId
      ) {
        return false;
      }
      if (
        event.idempotencyKey &&
        existing.triggerId === event.triggerId &&
        existing.idempotencyKey === event.idempotencyKey
      ) {
        return false;
      }
    }
    this.events.set(event.eventId, { ...event });
    return true;
  }
  async updateEvent(event: TriggerEvent) {
    this.events.set(event.eventId, { ...event });
  }
  async listEvents(triggerId: string, limit: number) {
    return [...this.events.values()]
      .filter((event) => event.triggerId === triggerId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .slice(0, limit);
  }
  async updateSample(
    triggerId: string,
    fields: TriggerSampleField[],
    payload: unknown,
    atMs: number,
  ) {
    const trigger = this.triggers.get(triggerId);
    if (!trigger) return;
    this.triggers.set(triggerId, {
      ...trigger,
      sampleFields: fields,
      samplePayload: payload,
      sampleAtMs: atMs,
    });
  }
  async updateStatus(triggerId: string, patch: Partial<TaskTrigger>) {
    const trigger = this.triggers.get(triggerId);
    if (!trigger) return;
    this.triggers.set(triggerId, { ...trigger, ...patch });
  }
}

export class SupabaseTriggerStore implements TriggerStore {
  constructor(private env: Env) {}

  private base(): string {
    const url = this.env.SUPABASE_URL?.trim().replace(/\/$/, "");
    if (!url) throw new Error("SUPABASE_URL is not configured");
    return `${url}/rest/v1`;
  }

  private headers(extra: Record<string, string> = {}): Record<string, string> {
    const key = this.env.SUPABASE_SERVICE_ROLE_KEY ?? "";
    return {
      apikey: key,
      authorization: `Bearer ${key}`,
      "content-type": "application/json",
      ...extra,
    };
  }

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${this.base()}${path}`, {
      ...init,
      headers: { ...this.headers(), ...(init.headers ?? {}) },
    });
  }

  private async rows(path: string): Promise<Row[]> {
    const res = await this.request(path);
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
    return (await res.json()) as Row[];
  }

  async list(accountId: string, filters: { workspaceId?: string; taskId?: string } = {}) {
    const params = [
      `account_id=eq.${encodeURIComponent(accountId)}`,
      "order=updated_at_ms.desc",
      "limit=200",
    ];
    if (filters.workspaceId)
      params.push(`workspace_id=eq.${encodeURIComponent(filters.workspaceId)}`);
    if (filters.taskId) params.push(`task_id=eq.${encodeURIComponent(filters.taskId)}`);
    return (await this.rows(`/keres_task_triggers?${params.join("&")}`)).map(triggerFromRow);
  }

  async get(accountId: string, triggerId: string) {
    const rows = await this.rows(
      `/keres_task_triggers?account_id=eq.${encodeURIComponent(accountId)}&trigger_id=eq.${encodeURIComponent(triggerId)}&limit=1`,
    );
    return rows[0] ? triggerFromRow(rows[0]) : null;
  }

  async getById(triggerId: string) {
    const rows = await this.rows(
      `/keres_task_triggers?trigger_id=eq.${encodeURIComponent(triggerId)}&limit=1`,
    );
    return rows[0] ? triggerFromRow(rows[0]) : null;
  }

  async getByProviderTriggerId(provider: string, providerTriggerId: string) {
    const rows = await this.rows(
      `/keres_task_triggers?provider=eq.${encodeURIComponent(provider)}&provider_trigger_id=eq.${encodeURIComponent(providerTriggerId)}&limit=1`,
    );
    return rows[0] ? triggerFromRow(rows[0]) : null;
  }

  async getByPublicTokenHash(hash: string) {
    const rows = await this.rows(
      `/keres_task_triggers?public_token_hash=eq.${encodeURIComponent(hash)}&limit=1`,
    );
    return rows[0] ? triggerFromRow(rows[0]) : null;
  }

  async save(trigger: TaskTrigger) {
    const res = await this.request(
      `/keres_task_triggers?trigger_id=eq.${encodeURIComponent(trigger.triggerId)}`,
      {
        method: "PATCH",
        headers: { prefer: "return=representation" },
        body: JSON.stringify(triggerRow(trigger)),
      },
    );
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
    const rows = (await res.json()) as Row[];
    return rows[0] ? triggerFromRow(rows[0]) : trigger;
  }

  async create(trigger: TaskTrigger) {
    const res = await this.request("/keres_task_triggers", {
      method: "POST",
      headers: { prefer: "return=representation" },
      body: JSON.stringify(triggerRow(trigger)),
    });
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
    const rows = (await res.json()) as Row[];
    return rows[0] ? triggerFromRow(rows[0]) : trigger;
  }

  async remove(triggerId: string) {
    const res = await this.request(
      `/keres_task_triggers?trigger_id=eq.${encodeURIComponent(triggerId)}`,
      { method: "DELETE" },
    );
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
  }

  async recordEvent(event: TriggerEvent): Promise<boolean> {
    const res = await this.request("/keres_trigger_events", {
      method: "POST",
      headers: { prefer: "return=minimal" },
      body: JSON.stringify(eventRow(event)),
    });
    if (res.status === 409) return false;
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
    return true;
  }

  async updateEvent(event: TriggerEvent) {
    const res = await this.request(
      `/keres_trigger_events?event_id=eq.${encodeURIComponent(event.eventId)}`,
      {
        method: "PATCH",
        headers: { prefer: "return=minimal" },
        body: JSON.stringify(eventRow(event)),
      },
    );
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
  }

  async listEvents(triggerId: string, limit: number) {
    const rows = await this.rows(
      `/keres_trigger_events?trigger_id=eq.${encodeURIComponent(triggerId)}&order=created_at_ms.desc&limit=${Math.max(1, Math.min(limit, 100))}`,
    );
    return rows.map(eventFromRow);
  }

  async updateSample(
    triggerId: string,
    fields: TriggerSampleField[],
    payload: unknown,
    atMs: number,
  ) {
    const res = await this.request(
      `/keres_task_triggers?trigger_id=eq.${encodeURIComponent(triggerId)}`,
      {
        method: "PATCH",
        headers: { prefer: "return=minimal" },
        body: JSON.stringify({
          sample_fields: fields,
          sample_payload: payload,
          sample_at_ms: atMs,
        }),
      },
    );
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
  }

  async updateStatus(triggerId: string, patch: Partial<TaskTrigger>) {
    const row: Row = {};
    if (patch.state !== undefined) row.state = patch.state;
    if (patch.enabled !== undefined) row.enabled = patch.enabled;
    if (patch.lastEventAtMs !== undefined) row.last_event_at_ms = patch.lastEventAtMs;
    if (patch.lastError !== undefined) row.last_error = patch.lastError;
    if (patch.updatedAtMs !== undefined) row.updated_at_ms = patch.updatedAtMs;
    if (!Object.keys(row).length) return;
    const res = await this.request(
      `/keres_task_triggers?trigger_id=eq.${encodeURIComponent(triggerId)}`,
      {
        method: "PATCH",
        headers: { prefer: "return=minimal" },
        body: JSON.stringify(row),
      },
    );
    if (!res.ok) throw new Error(`trigger_store_failed ${res.status}`);
  }
}
