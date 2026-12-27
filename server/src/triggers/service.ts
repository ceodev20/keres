// Custom webhook trigger service. Execution is delegated to CloudService;
// this module never touches browser runtimes or task internals directly.

import type { Env } from "../types.js";
import type { CloudService } from "../cloud/service.js";
import {
  boundedJson,
  decryptTriggerSecret,
  encryptTriggerSecret,
  flattenPayload,
  newTriggerId,
  normalizeBaseUrl,
  publicTrigger,
  randomToken,
  sha256Hex,
  verifyCustomWebhook,
  type TaskTrigger,
  type TriggerEvent,
  type TriggerSampleField,
} from "./model.js";
import type { TriggerStore } from "./store.js";

export class TriggerError extends Error {
  constructor(
    public code: string,
    message: string,
    public status = 400,
  ) {
    super(message);
  }
}

export interface CreateTriggerInput {
  workspaceId: string;
  taskId: string;
  taskName?: string;
  profileGroupId?: string;
  name?: string;
  overlapPolicy?: "queue" | "skip";
  cooldownSeconds?: number;
  maxPending?: number;
  signing?: boolean;
}

function secretMaterial(env: Env): string {
  return (
    env.KERES_TRIGGER_SECRET?.trim() ||
    env.PWA_SESSION_KEY?.trim() ||
    env.CLOUD_ESCROW_KEY?.trim() ||
    ""
  );
}

function clampNumber(value: unknown, min: number, max: number, fallback: number): number {
  const number = Number(value);
  return Number.isFinite(number) ? Math.max(min, Math.min(max, Math.round(number))) : fallback;
}

function eventIdFromBody(payload: unknown): string {
  if (!payload || typeof payload !== "object") return "";
  const record = payload as Record<string, unknown>;
  for (const key of ["event_id", "eventId", "id"]) {
    const value = record[key];
    if (typeof value === "string" && value.trim()) return value.trim().slice(0, 180);
  }
  return "";
}

export class TriggerService {
  constructor(
    private store: TriggerStore,
    private cloud: CloudService | null,
    private env: Env,
    private now: () => number,
  ) {}

  private async origin(apiOrigin: string): Promise<string> {
    const configured = this.env.PUBLIC_ORIGIN?.trim();
    return normalizeBaseUrl(configured && /^https:\/\//i.test(configured) ? configured : apiOrigin);
  }

  async list(accountId: string, filters: { workspaceId?: string; taskId?: string } = {}) {
    const triggers = await this.store.list(accountId, filters);
    return triggers
      .filter((trigger) => trigger.provider === "custom" && trigger.kind === "webhook")
      .map((trigger) => publicTrigger(trigger));
  }

  async get(accountId: string, triggerId: string) {
    const trigger = await this.store.get(accountId, triggerId);
    if (!trigger || trigger.provider !== "custom") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    return publicTrigger(trigger);
  }

  async status(accountId: string, workspaceId: string) {
    const triggers = (await this.store.list(accountId, { workspaceId })).filter(
      (trigger) => trigger.provider === "custom" && trigger.kind === "webhook",
    );
    return {
      activeTriggers: triggers.filter((trigger) => trigger.enabled && trigger.state === "active")
        .length,
      customWebhooks: triggers.length,
      totalTriggers: triggers.length,
      lastEventAtMs: triggers.reduce(
        (latest, trigger) => Math.max(latest, trigger.lastEventAtMs),
        0,
      ),
      lastError: triggers.find((trigger) => trigger.lastError)?.lastError ?? "",
    };
  }

  async events(accountId: string, triggerId: string, limit = 30) {
    const trigger = await this.store.get(accountId, triggerId);
    if (!trigger || trigger.provider !== "custom") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    return this.store.listEvents(triggerId, limit);
  }

  async create(
    accountId: string,
    orgId: string,
    workspaceId: string,
    input: CreateTriggerInput,
    apiOrigin: string,
  ): Promise<ReturnType<typeof publicTrigger> & { hookUrl?: string; signingSecret?: string }> {
    const now = this.now();
    const taskId = input.taskId.trim();
    if (!taskId) throw new TriggerError("TRIGGER_INVALID", "Choose a task first.");
    const token = randomToken(32);
    const signingSecret = input.signing ? `whsec_${randomToken(24)}` : "";
    if (input.signing && !secretMaterial(this.env)) {
      throw new TriggerError(
        "TRIGGER_SIGNING_UNAVAILABLE",
        "Webhook signing is not configured on this deployment.",
        503,
      );
    }
    const base: TaskTrigger = {
      triggerId: newTriggerId(),
      accountId,
      orgId,
      workspaceId,
      taskId,
      taskName: (input.taskName ?? "").trim().slice(0, 120),
      profileGroupId: (input.profileGroupId ?? "").trim().slice(0, 160),
      name: (input.name ?? "").trim().slice(0, 120) || "Custom webhook",
      kind: "webhook",
      provider: "custom",
      enabled: false,
      state: "draft",
      providerTriggerId: "",
      providerSlug: "",
      providerEventName: "",
      connectedAccountId: "",
      config: {},
      publicId: `hk_${token.slice(0, 10)}`,
      publicTokenHash: await sha256Hex(token),
      signingSecretCipher: signingSecret
        ? await encryptTriggerSecret(signingSecret, secretMaterial(this.env))
        : "",
      sampleFields: [],
      samplePayload: null,
      sampleAtMs: 0,
      overlapPolicy: input.overlapPolicy === "skip" ? "skip" : "queue",
      cooldownSeconds: clampNumber(input.cooldownSeconds, 0, 86_400, 0),
      maxPending: clampNumber(input.maxPending, 1, 100, 10),
      lastEventAtMs: 0,
      lastError: "",
      createdAtMs: now,
      updatedAtMs: now,
    };
    const saved = await this.store.create(base);
    const hookUrl = `${await this.origin(apiOrigin)}/v1/hooks/${token}`;
    return {
      ...publicTrigger(saved, hookUrl),
      hookUrl,
      ...(signingSecret ? { signingSecret } : {}),
    };
  }

  async update(
    accountId: string,
    triggerId: string,
    patch: {
      name?: string;
      enabled?: boolean;
      overlapPolicy?: "queue" | "skip";
      cooldownSeconds?: number;
      maxPending?: number;
    },
  ): Promise<ReturnType<typeof publicTrigger>> {
    const trigger = await this.store.get(accountId, triggerId);
    if (!trigger || trigger.provider !== "custom") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    const now = this.now();
    let next = { ...trigger, updatedAtMs: now };
    if (typeof patch.name === "string" && patch.name.trim())
      next.name = patch.name.trim().slice(0, 120);
    if (patch.overlapPolicy === "queue" || patch.overlapPolicy === "skip") {
      next.overlapPolicy = patch.overlapPolicy;
    }
    if (patch.cooldownSeconds !== undefined) {
      next.cooldownSeconds = clampNumber(patch.cooldownSeconds, 0, 86_400, trigger.cooldownSeconds);
    }
    if (patch.maxPending !== undefined) {
      next.maxPending = clampNumber(patch.maxPending, 1, 100, trigger.maxPending);
    }
    if (patch.enabled !== undefined) {
      next.enabled = patch.enabled;
      next.state = patch.enabled ? "active" : "paused";
      next.lastError = "";
    }
    const saved = await this.store.save(next);
    return publicTrigger(saved);
  }

  async remove(accountId: string, triggerId: string): Promise<void> {
    const trigger = await this.store.get(accountId, triggerId);
    if (!trigger || trigger.provider !== "custom") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    await this.store.remove(triggerId);
  }

  async sample(accountId: string, triggerId: string) {
    const trigger = await this.store.get(accountId, triggerId);
    if (!trigger || trigger.provider !== "custom") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    if (trigger.sampleFields.length > 0 && trigger.sampleAtMs > 0) {
      return {
        state: "ready" as const,
        fields: trigger.sampleFields,
        sampleAtMs: trigger.sampleAtMs,
      };
    }
    return { state: "waiting" as const, fields: [], sampleAtMs: 0 };
  }

  async ingestCustom(
    token: string,
    rawBody: string,
    headers: Headers,
    apiOrigin: string,
  ): Promise<{ ok: true; status: TriggerEvent["status"]; jobId?: string }> {
    if (!token || token.length > 200) {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    const trigger = await this.store.getByPublicTokenHash(await sha256Hex(token));
    if (!trigger || trigger.provider !== "custom" || trigger.kind !== "webhook") {
      throw new TriggerError("TRIGGER_NOT_FOUND", "Webhook not found.", 404);
    }
    if (trigger.signingSecretCipher) {
      const material = secretMaterial(this.env);
      let secret = "";
      try {
        secret = material ? await decryptTriggerSecret(trigger.signingSecretCipher, material) : "";
      } catch {
        secret = "";
      }
      if (!(await verifyCustomWebhook(rawBody, headers, secret, this.now()))) {
        throw new TriggerError("TRIGGER_SIGNATURE", "Invalid webhook signature.", 401);
      }
    }
    let payload: unknown;
    try {
      payload = JSON.parse(rawBody);
    } catch {
      throw new TriggerError("TRIGGER_PAYLOAD", "Invalid webhook payload.", 400);
    }
    const headerId = headers.get("x-keres-event-id")?.trim() ?? "";
    const providerEventId = (headerId || eventIdFromBody(payload) || randomToken(18)).slice(0, 180);
    return this.admit(trigger, {
      providerEventId,
      idempotencyKey: providerEventId,
      eventType: "custom.webhook",
      payload,
      apiOrigin,
    });
  }

  private async admit(
    trigger: TaskTrigger,
    input: {
      providerEventId: string;
      idempotencyKey: string;
      eventType: string;
      payload: unknown;
      apiOrigin: string;
    },
  ): Promise<{ ok: true; status: TriggerEvent["status"]; jobId?: string }> {
    const now = this.now();
    const flattened = flattenPayload(input.payload);
    const fields: TriggerSampleField[] = flattened.fields;
    const variables: Record<string, string> = {
      ...flattened.variables,
      "trigger.event_id": input.providerEventId,
      "trigger.event_type": input.eventType,
      "trigger.trigger_name": trigger.name,
      "trigger.received_at": new Date(now).toISOString(),
      "trigger.raw_json": JSON.stringify(boundedJson(input.payload, 16_000)),
    };
    const eventId = `evt_${randomToken(16)}`;
    let event: TriggerEvent = {
      eventId,
      accountId: trigger.accountId,
      orgId: trigger.orgId,
      workspaceId: trigger.workspaceId,
      triggerId: trigger.triggerId,
      provider: "custom",
      providerEventId: input.providerEventId,
      eventType: input.eventType,
      idempotencyKey: input.idempotencyKey,
      status: "sample",
      payload: boundedJson(input.payload),
      variables,
      jobId: "",
      summary: "",
      receivedAtMs: now,
      createdAtMs: now,
    };

    // Every valid delivery teaches the builder its field shape. Draft setup
    // requires this to succeed; for live events it is best-effort so a sample
    // write cannot block a queued run.
    if (fields.length > 0) {
      const sampleWrite = this.store
        .updateSample(trigger.triggerId, fields, boundedJson(input.payload), now)
        .catch(() => undefined);
      if (trigger.state === "draft") await sampleWrite;
      else void sampleWrite;
    } else if (trigger.state === "draft") {
      await this.store.updateSample(trigger.triggerId, fields, boundedJson(input.payload), now);
    }

    if (trigger.state === "draft") {
      const inserted = await this.store.recordEvent({
        ...event,
        eventId: `evt_${randomToken(16)}`,
        status: "sample",
        summary: "Sample captured while the webhook is in setup.",
      });
      if (!inserted) return { ok: true, status: "duplicate" };
      await this.store.updateStatus(trigger.triggerId, {
        lastError: "",
        lastEventAtMs: now,
        updatedAtMs: now,
      });
      return { ok: true, status: "sample" };
    }

    if (!trigger.enabled || trigger.state !== "active") {
      const inserted = await this.store.recordEvent({
        ...event,
        status: "ignored",
        summary: "Webhook is paused or disabled.",
      });
      return { ok: true, status: inserted ? "ignored" : "duplicate" };
    }

    if (
      trigger.cooldownSeconds > 0 &&
      trigger.lastEventAtMs > 0 &&
      now - trigger.lastEventAtMs < trigger.cooldownSeconds * 1000
    ) {
      const inserted = await this.store.recordEvent({
        ...event,
        status: "skipped",
        summary: "Skipped by webhook cooldown.",
      });
      return { ok: true, status: inserted ? "skipped" : "duplicate" };
    }

    const inserted = await this.store.recordEvent(event);
    if (!inserted) return { ok: true, status: "duplicate" };

    if (trigger.overlapPolicy === "skip" && this.cloud) {
      const active = (await this.cloud.listJobs(trigger.accountId, 100)).some(
        (job) =>
          job.triggerId === trigger.triggerId &&
          (job.state === "queued" || job.state === "claimed" || job.state === "running"),
      );
      if (active) {
        event = { ...event, status: "skipped", summary: "A previous webhook run is still active." };
        await this.store.updateEvent(event);
        await this.store.updateStatus(trigger.triggerId, { lastEventAtMs: now, updatedAtMs: now });
        return { ok: true, status: "skipped" };
      }
    }

    if (!this.cloud) {
      event = { ...event, status: "failed", summary: "Cloud execution is not configured." };
      await this.store.updateEvent(event);
      await this.store.updateStatus(trigger.triggerId, {
        lastEventAtMs: now,
        lastError: "Cloud execution is not configured.",
        updatedAtMs: now,
      });
      return { ok: true, status: "failed" };
    }

    try {
      const pending = (await this.cloud.listJobs(trigger.accountId, 100)).filter(
        (job) =>
          job.triggerId === trigger.triggerId &&
          (job.state === "queued" || job.state === "claimed" || job.state === "running"),
      ).length;
      if (pending >= trigger.maxPending) {
        event = { ...event, status: "skipped", summary: "Webhook pending-run cap reached." };
        await this.store.updateEvent(event);
        await this.store.updateStatus(trigger.triggerId, { lastEventAtMs: now, updatedAtMs: now });
        return { ok: true, status: "skipped" };
      }
      const queued = await this.cloud.enqueueEventJob({
        accountId: trigger.accountId,
        orgId: trigger.orgId,
        workspaceId: trigger.workspaceId,
        taskId: trigger.taskId,
        taskName: trigger.taskName,
        profileGroupId: trigger.profileGroupId,
        triggerId: trigger.triggerId,
        triggerName: trigger.name,
        eventId,
        variables,
      });
      if (queued.job) {
        event = { ...event, status: "queued", jobId: queued.job.jobId, summary: "Queued." };
        await this.store.updateEvent(event);
        await this.store.updateStatus(trigger.triggerId, {
          lastEventAtMs: now,
          lastError: "",
          updatedAtMs: now,
        });
        return { ok: true, status: "queued", jobId: queued.job.jobId };
      }
      event = {
        ...event,
        status: "failed",
        summary: queued.skipped || "The event could not be queued.",
      };
      await this.store.updateEvent(event);
      await this.store.updateStatus(trigger.triggerId, {
        lastEventAtMs: now,
        lastError: event.summary,
        updatedAtMs: now,
      });
      return { ok: true, status: "failed" };
    } catch (error) {
      const message = error instanceof Error ? error.message : "Event admission failed.";
      event = { ...event, status: "failed", summary: message.slice(0, 300) };
      await this.store.updateEvent(event).catch(() => undefined);
      await this.store
        .updateStatus(trigger.triggerId, {
          lastEventAtMs: now,
          lastError: message.slice(0, 300),
          updatedAtMs: now,
        })
        .catch(() => undefined);
      return { ok: true, status: "failed" };
    }
  }
}
