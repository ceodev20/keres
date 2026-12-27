// Client access service (Stage 32G, ADR-082). Owner-side key/seat/message
// management and client-side invite exchange, passkey setup, session login,
// and workspace message delivery.

import type { Env } from "../types.js";
import {
  derivePasskey,
  hashSessionToken,
  PASSKEY_ITERATIONS,
  PASSKEY_MAX_LENGTH,
  PASSKEY_MIN_LENGTH,
  passkeySalt,
  randomToken,
  safeEqual,
  validPasskey,
} from "../pwa/auth.js";
import { availabilityState, type Organization, type Workspace } from "../tenancy/model.js";
import { TenancyError, TenancyService } from "../tenancy/service.js";
import {
  CLIENT_KEY_TTL_DAYS,
  CLIENT_LOCK_MS,
  CLIENT_MAX_FAILURES,
  CLIENT_SESSION_ABSOLUTE_MS,
  CLIENT_SESSION_TTL_MS,
  CLIENT_SETUP_TTL_MS,
  clientRoleAsOrgRole,
  newKeyId,
  newMessageId,
  newSeatId,
  parseClientKey,
  parseClientRole,
  parsePriority,
  validLabel,
  validLink,
  type AgencyMessage,
  type ClientRole,
  type ClientSeat,
  type ClientSession,
  type MessagePriority,
  type MessageReceipt,
  type WorkspaceAccessKey,
} from "./model.js";
import type { ClientAccessStore } from "./store.js";
import type { PushMessage } from "@block65/webcrypto-web-push";
import { notifyAllClientSeats, notifyClientSeats } from "./push.js";

export class ClientAccessError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

export interface ClientContext {
  session: ClientSession;
  seat: ClientSeat;
  workspace: Workspace;
  org: Organization;
  pausedUntilMs: number;
}

export interface CreateKeyInput {
  label?: unknown;
  role?: unknown;
  expiresInDays?: unknown;
}

export class ClientAccessService {
  constructor(
    private readonly store: ClientAccessStore,
    private readonly tenancy: TenancyService,
    private readonly now: () => number = Date.now,
  ) {}

  private async ownerWorkspace(
    accountId: string,
    workspaceId: string,
    permission: "client_key.manage" | "message.send" | "message.read" | "workspace.read",
  ): Promise<{ workspace: Workspace; org: Organization }> {
    try {
      const access = await this.tenancy.workspaceFor(accountId, workspaceId, permission);
      return { workspace: access.workspace, org: access.org };
    } catch (error) {
      if (error instanceof TenancyError) {
        throw new ClientAccessError(error.code, error.message, error.status);
      }
      throw error;
    }
  }

  async createKey(
    accountId: string,
    workspaceId: string,
    input: CreateKeyInput,
  ): Promise<{ key: WorkspaceAccessKey; code: string }> {
    const { workspace, org } = await this.ownerWorkspace(
      accountId,
      workspaceId,
      "client_key.manage",
    );
    const role = parseClientRole(input.role) ?? "viewer";
    const days = Math.max(
      1,
      Math.min(
        30,
        Number.isFinite(Number(input.expiresInDays))
          ? Math.floor(Number(input.expiresInDays))
          : CLIENT_KEY_TTL_DAYS,
      ),
    );
    const keyId = newKeyId();
    const secret = randomToken(24);
    const saltB64 = passkeySalt();
    const now = this.now();
    const key: WorkspaceAccessKey = {
      keyId,
      orgId: org.orgId,
      workspaceId: workspace.workspaceId,
      label: validLabel(input.label) || "Client access",
      role,
      saltB64,
      hashB64: await derivePasskey(secret, saltB64, PASSKEY_ITERATIONS),
      iterations: PASSKEY_ITERATIONS,
      status: "active",
      expiresAtMs: now + days * 86_400_000,
      createdBy: accountId,
      createdAtMs: now,
      updatedAtMs: now,
      consumedAtMs: 0,
      consumedDeviceId: "",
      lastUsedAtMs: 0,
      revokedAtMs: 0,
    };
    await this.store.createAccessKey(key);
    // The only time the plaintext code exists outside the owner's clipboard.
    return { key, code: `ck_${keyId}.${secret}` };
  }

  async listKeys(accountId: string, workspaceId: string): Promise<WorkspaceAccessKey[]> {
    await this.ownerWorkspace(accountId, workspaceId, "workspace.read");
    return this.store.listAccessKeys(workspaceId);
  }

  async revokeKey(accountId: string, workspaceId: string, keyId: string): Promise<void> {
    await this.ownerWorkspace(accountId, workspaceId, "client_key.manage");
    const key = await this.store.getAccessKey(keyId);
    if (!key || key.workspaceId !== workspaceId) {
      throw new ClientAccessError("CLIENT_KEY_NOT_FOUND", "Access key not found.", 404);
    }
    const now = this.now();
    await this.store.updateAccessKey({
      ...key,
      status: "revoked",
      revokedAtMs: now,
      updatedAtMs: now,
    });
    for (const seat of await this.store.listSeats(workspaceId)) {
      if (seat.keyId !== keyId || seat.status === "revoked") continue;
      await this.store.updateSeat({
        ...seat,
        status: "revoked",
        revokedAtMs: now,
        updatedAtMs: now,
      });
      await this.store.revokeSessionsForSeat(seat.seatId, now);
      await this.store.revokeClientPushForSeat(seat.seatId, now);
    }
  }

  async listSeats(accountId: string, workspaceId: string): Promise<ClientSeat[]> {
    await this.ownerWorkspace(accountId, workspaceId, "workspace.read");
    return this.store.listSeats(workspaceId);
  }

  async revokeSeat(accountId: string, workspaceId: string, seatId: string): Promise<void> {
    await this.ownerWorkspace(accountId, workspaceId, "client_key.manage");
    const seat = await this.store.getSeat(seatId);
    if (!seat || seat.workspaceId !== workspaceId) {
      throw new ClientAccessError("CLIENT_SEAT_NOT_FOUND", "Client seat not found.", 404);
    }
    const now = this.now();
    await this.store.updateSeat({ ...seat, status: "revoked", revokedAtMs: now, updatedAtMs: now });
    await this.store.revokeSessionsForSeat(seatId, now);
    await this.store.revokeClientPushForSeat(seatId, now);
  }

  /** Exchange a one-time invite for a setup-only seat. No data is returned. */
  async exchangeKey(
    env: Env,
    input: { key?: unknown; deviceId?: unknown; deviceName?: unknown },
  ): Promise<{
    seatId: string;
    setupToken: string;
    setupExpiresAtMs: number;
    workspaceId: string;
    orgId: string;
    role: ClientRole;
    label: string;
  }> {
    const parsed = parseClientKey(input.key);
    if (!parsed) {
      throw new ClientAccessError("CLIENT_KEY_INVALID", "That access key is not valid.", 403);
    }
    const key = await this.store.getAccessKey(parsed.keyId);
    const now = this.now();
    if (!key || key.status !== "active" || key.expiresAtMs <= now) {
      throw new ClientAccessError("CLIENT_KEY_INVALID", "That access key is not valid.", 403);
    }
    const candidate = await derivePasskey(parsed.secret, key.saltB64, key.iterations);
    if (!safeEqual(candidate, key.hashB64)) {
      throw new ClientAccessError("CLIENT_KEY_INVALID", "That access key is not valid.", 403);
    }
    const { workspace, org } = await this.tenancy.workspaceById(key.workspaceId);
    if (workspace.orgId !== key.orgId) {
      throw new ClientAccessError("CLIENT_KEY_INVALID", "That access key is not valid.", 403);
    }
    const availability = availabilityState(workspace, now);
    if (availability.clientBlocked) {
      throw new ClientAccessError(
        "CLIENT_WORKSPACE_PAUSED",
        "This workspace is temporarily paused.",
        423,
      );
    }
    const deviceId = validLabel(input.deviceId, 128) || `client_${randomToken(9)}`;
    const deviceName = validLabel(input.deviceName, 120) || "Keres Remote";
    const consumed = await this.store.consumeAccessKey(key.keyId, now, deviceId);
    if (!consumed) {
      throw new ClientAccessError("CLIENT_KEY_INVALID", "That access key is not valid.", 403);
    }
    const setupToken = randomToken(32);
    const seat: ClientSeat = {
      seatId: newSeatId(),
      orgId: org.orgId,
      workspaceId: workspace.workspaceId,
      keyId: key.keyId,
      label: key.label,
      role: key.role,
      deviceId,
      deviceName,
      passkeySaltB64: "",
      passkeyHashB64: "",
      passkeyIterations: PASSKEY_ITERATIONS,
      setupHashB64: await hashSessionToken(env, setupToken),
      setupExpiresAtMs: now + CLIENT_SETUP_TTL_MS,
      status: "setup",
      failedAttempts: 0,
      lockedUntilMs: 0,
      createdAtMs: now,
      updatedAtMs: now,
      lastSeenAtMs: 0,
      revokedAtMs: 0,
    };
    await this.store.createSeat(seat);
    return {
      seatId: seat.seatId,
      setupToken,
      setupExpiresAtMs: seat.setupExpiresAtMs,
      workspaceId: seat.workspaceId,
      orgId: seat.orgId,
      role: seat.role,
      label: seat.label,
    };
  }

  /** Mandatory client passkey setup. Returns an opaque session token. */
  async setSeatPasskey(
    env: Env,
    input: { seatId?: unknown; setupToken?: unknown; passkey?: unknown },
  ): Promise<{ token: string; session: ClientSession; seat: ClientSeat }> {
    const seatId = String(input.seatId ?? "");
    const seat = await this.store.getSeat(seatId);
    const now = this.now();
    if (!seat || seat.status !== "setup") {
      throw new ClientAccessError(
        "CLIENT_SEAT_INVALID",
        "This setup link is no longer valid.",
        403,
      );
    }
    if (!seat.setupHashB64 || seat.setupExpiresAtMs <= now) {
      throw new ClientAccessError("CLIENT_SETUP_EXPIRED", "This setup link has expired.", 410);
    }
    const candidate = await hashSessionToken(env, String(input.setupToken ?? ""));
    if (!safeEqual(candidate, seat.setupHashB64)) {
      throw new ClientAccessError(
        "CLIENT_SEAT_INVALID",
        "This setup link is no longer valid.",
        403,
      );
    }
    const passkey = typeof input.passkey === "string" ? input.passkey : "";
    if (!validPasskey(passkey)) {
      throw new ClientAccessError(
        "CLIENT_PASSKEY_INVALID",
        `Choose a passkey between ${PASSKEY_MIN_LENGTH} and ${PASSKEY_MAX_LENGTH} characters.`,
        400,
      );
    }
    const salt = passkeySalt();
    const activated: ClientSeat = {
      ...seat,
      passkeySaltB64: salt,
      passkeyHashB64: await derivePasskey(passkey, salt, PASSKEY_ITERATIONS),
      passkeyIterations: PASSKEY_ITERATIONS,
      setupHashB64: "",
      setupExpiresAtMs: 0,
      status: "active",
      failedAttempts: 0,
      lockedUntilMs: 0,
      updatedAtMs: now,
      lastSeenAtMs: now,
    };
    await this.store.updateSeat(activated);
    const session = await this.newSession(env, activated);
    return { token: session.token, session: session.session, seat: activated };
  }

  /** Client sign-in with the passkey they set. Bound to the same device. */
  async loginSeat(
    env: Env,
    input: { seatId?: unknown; passkey?: unknown; deviceId?: unknown },
  ): Promise<{ token: string; session: ClientSession; seat: ClientSeat }> {
    const seat = await this.store.getSeat(String(input.seatId ?? ""));
    const now = this.now();
    if (!seat || seat.status !== "active" || seat.revokedAtMs) {
      throw new ClientAccessError("CLIENT_SEAT_INVALID", "This client seat is not active.", 403);
    }
    if (seat.lockedUntilMs > now) {
      throw new ClientAccessError(
        "CLIENT_RATE_LIMITED",
        "Too many attempts. Try again shortly.",
        429,
      );
    }
    const deviceId = validLabel(input.deviceId, 128) || "";
    if (seat.deviceId && deviceId && seat.deviceId !== deviceId) {
      throw new ClientAccessError(
        "CLIENT_SEAT_BOUND",
        "This client seat is connected to another device. Ask your agency to reset it.",
        403,
      );
    }
    const candidate = await derivePasskey(
      typeof input.passkey === "string" ? input.passkey : "",
      seat.passkeySaltB64,
      seat.passkeyIterations,
    );
    if (!safeEqual(candidate, seat.passkeyHashB64)) {
      const failures = seat.failedAttempts + 1;
      await this.store.updateSeat({
        ...seat,
        failedAttempts: failures,
        lockedUntilMs: failures >= CLIENT_MAX_FAILURES ? now + CLIENT_LOCK_MS : 0,
        updatedAtMs: now,
      });
      throw new ClientAccessError(
        failures >= CLIENT_MAX_FAILURES ? "CLIENT_RATE_LIMITED" : "CLIENT_PASSKEY_INVALID",
        failures >= CLIENT_MAX_FAILURES
          ? "Too many attempts. Try again shortly."
          : "That passkey is not valid.",
        failures >= CLIENT_MAX_FAILURES ? 429 : 403,
      );
    }
    const { workspace } = await this.tenancy.workspaceById(seat.workspaceId);
    if (availabilityState(workspace, now).clientBlocked) {
      throw new ClientAccessError(
        "CLIENT_WORKSPACE_PAUSED",
        "This workspace is temporarily paused.",
        423,
      );
    }
    const updated: ClientSeat = {
      ...seat,
      failedAttempts: 0,
      lockedUntilMs: 0,
      lastSeenAtMs: now,
      updatedAtMs: now,
    };
    await this.store.updateSeat(updated);
    const session = await this.newSession(env, updated, deviceId || seat.deviceId);
    return { token: session.token, session: session.session, seat: updated };
  }

  private async newSession(
    env: Env,
    seat: ClientSeat,
    deviceId = seat.deviceId,
  ): Promise<{ token: string; session: ClientSession }> {
    const token = randomToken(32);
    const now = this.now();
    const session: ClientSession = {
      sessionId: `cs_${randomToken(12)}`,
      sessionHash: await hashSessionToken(env, token),
      seatId: seat.seatId,
      orgId: seat.orgId,
      workspaceId: seat.workspaceId,
      deviceId,
      deviceName: seat.deviceName,
      createdAtMs: now,
      lastSeenAtMs: now,
      expiresAtMs: now + CLIENT_SESSION_TTL_MS,
      absoluteExpiresAtMs: now + CLIENT_SESSION_ABSOLUTE_MS,
      revokedAtMs: 0,
    };
    await this.store.createSession(session);
    return { token, session };
  }

  async resolveSession(
    env: Env,
    token: string,
    options: { allowPaused?: boolean } = {},
  ): Promise<ClientContext> {
    if (!token) throw new ClientAccessError("AUTH_REQUIRED", "Sign in to continue.", 401);
    const hash = await hashSessionToken(env, token);
    const session = await this.store.getSessionByHash(hash);
    const now = this.now();
    if (
      !session ||
      session.revokedAtMs ||
      session.expiresAtMs <= now ||
      session.absoluteExpiresAtMs <= now
    ) {
      throw new ClientAccessError("AUTH_REQUIRED", "Sign in to continue.", 401);
    }
    const seat = await this.store.getSeat(session.seatId);
    if (!seat || seat.status !== "active" || seat.revokedAtMs) {
      throw new ClientAccessError("AUTH_REQUIRED", "Sign in to continue.", 401);
    }
    const { workspace, org } = await this.tenancy.workspaceById(seat.workspaceId);
    const availability = availabilityState(workspace, now);
    if (availability.clientBlocked && !options.allowPaused) {
      throw new ClientAccessError(
        "CLIENT_WORKSPACE_PAUSED",
        "This workspace is temporarily paused.",
        423,
      );
    }
    if (now - session.lastSeenAtMs > 5 * 60_000) {
      await this.store.updateSession({
        ...session,
        lastSeenAtMs: now,
        expiresAtMs: Math.min(session.absoluteExpiresAtMs, now + CLIENT_SESSION_TTL_MS),
      });
    }
    return { session, seat, workspace, org, pausedUntilMs: availability.untilMs };
  }

  async savePush(
    seatId: string,
    input: { endpoint: string; p256dh: string; auth: string; userAgent: string },
  ): Promise<void> {
    const now = this.now();
    await this.store.saveClientPush({
      id: `cp_${randomToken(10)}`,
      seatId,
      endpoint: input.endpoint,
      p256dh: input.p256dh,
      auth: input.auth,
      userAgent: input.userAgent.slice(0, 300),
      createdAtMs: now,
      lastSeenAtMs: now,
      revokedAtMs: 0,
    });
  }

  async revokePush(seatId: string, endpoint: string): Promise<void> {
    await this.store.revokeClientPushByEndpoint(seatId, endpoint, this.now());
  }

  async ownerAccountForWorkspace(workspaceId: string): Promise<string> {
    const { org } = await this.tenancy.workspaceById(workspaceId);
    return org.ownerAccountId;
  }

  async logout(env: Env, token: string): Promise<void> {
    if (!token) return;
    const hash = await hashSessionToken(env, token);
    const session = await this.store.getSessionByHash(hash);
    if (session) {
      await this.store.updateSession({ ...session, revokedAtMs: this.now() });
    }
  }

  async sendMessage(
    accountId: string,
    workspaceId: string,
    input: {
      title?: unknown;
      body?: unknown;
      priority?: unknown;
      link?: unknown;
      seatId?: unknown;
      expiresInDays?: unknown;
    },
  ): Promise<AgencyMessage> {
    const { org } = await this.ownerWorkspace(accountId, workspaceId, "message.send");
    const title = validLabel(input.title, 120);
    const body = typeof input.body === "string" ? input.body.trim().slice(0, 1000) : "";
    if (!title) throw new ClientAccessError("CLIENT_MESSAGE_INVALID", "A title is required.", 400);
    if (!body)
      throw new ClientAccessError("CLIENT_MESSAGE_INVALID", "A message body is required.", 400);
    const seatId = typeof input.seatId === "string" ? input.seatId : "";
    if (seatId) {
      const seat = await this.store.getSeat(seatId);
      if (!seat || seat.workspaceId !== workspaceId) {
        throw new ClientAccessError("CLIENT_SEAT_NOT_FOUND", "Client seat not found.", 404);
      }
    }
    const days = Math.max(
      1,
      Math.min(
        90,
        Number.isFinite(Number(input.expiresInDays)) ? Math.floor(Number(input.expiresInDays)) : 30,
      ),
    );
    const now = this.now();
    const message: AgencyMessage = {
      messageId: newMessageId(),
      orgId: org.orgId,
      workspaceId,
      seatId,
      title,
      body,
      priority: parsePriority(input.priority) as MessagePriority,
      link: validLink(input.link),
      createdBy: accountId,
      createdAtMs: now,
      expiresAtMs: now + days * 86_400_000,
      archivedAtMs: 0,
    };
    await this.store.createMessage(message);
    return message;
  }

  async listOwnerMessages(accountId: string, workspaceId: string): Promise<AgencyMessage[]> {
    await this.ownerWorkspace(accountId, workspaceId, "message.read");
    const now = this.now();
    return (await this.store.listMessages(workspaceId)).filter(
      (message) => !message.archivedAtMs && message.expiresAtMs > now,
    );
  }

  async archiveMessage(accountId: string, workspaceId: string, messageId: string): Promise<void> {
    await this.ownerWorkspace(accountId, workspaceId, "message.send");
    const message = await this.store.getMessage(messageId);
    if (!message || message.workspaceId !== workspaceId) {
      throw new ClientAccessError("CLIENT_MESSAGE_NOT_FOUND", "Message not found.", 404);
    }
    await this.store.updateMessage({ ...message, archivedAtMs: this.now() });
  }

  async messageReceipts(
    accountId: string,
    workspaceId: string,
    messageId: string,
  ): Promise<MessageReceipt[]> {
    await this.ownerWorkspace(accountId, workspaceId, "message.read");
    const message = await this.store.getMessage(messageId);
    if (!message || message.workspaceId !== workspaceId) {
      throw new ClientAccessError("CLIENT_MESSAGE_NOT_FOUND", "Message not found.", 404);
    }
    return this.store.listReceipts(messageId);
  }

  /** Messages visible to a client seat, with lazy delivered receipts. */
  async clientMessages(
    context: ClientContext,
  ): Promise<Array<AgencyMessage & { read: boolean; acknowledged: boolean }>> {
    const now = this.now();
    const messages = (await this.store.listMessages(context.workspace.workspaceId)).filter(
      (message) =>
        !message.archivedAtMs &&
        message.expiresAtMs > now &&
        (!message.seatId || message.seatId === context.seat.seatId),
    );
    const out: Array<AgencyMessage & { read: boolean; acknowledged: boolean }> = [];
    for (const message of messages) {
      let receipt = await this.store.getReceipt(message.messageId, context.seat.seatId);
      if (!receipt) {
        receipt = {
          messageId: message.messageId,
          seatId: context.seat.seatId,
          deliveredAtMs: now,
          readAtMs: 0,
          acknowledgedAtMs: 0,
        };
        await this.store.upsertReceipt(receipt);
      }
      out.push({
        ...message,
        read: receipt.readAtMs > 0,
        acknowledged: receipt.acknowledgedAtMs > 0,
      });
    }
    return out;
  }

  async markMessage(
    context: ClientContext,
    messageId: string,
    action: "read" | "acknowledge",
  ): Promise<MessageReceipt> {
    const message = await this.store.getMessage(messageId);
    if (
      !message ||
      message.workspaceId !== context.workspace.workspaceId ||
      (message.seatId && message.seatId !== context.seat.seatId)
    ) {
      throw new ClientAccessError("CLIENT_MESSAGE_NOT_FOUND", "Message not found.", 404);
    }
    const now = this.now();
    const current = (await this.store.getReceipt(messageId, context.seat.seatId)) ?? {
      messageId,
      seatId: context.seat.seatId,
      deliveredAtMs: now,
      readAtMs: 0,
      acknowledgedAtMs: 0,
    };
    const next: MessageReceipt = {
      ...current,
      readAtMs: action === "read" ? now : current.readAtMs || now,
      acknowledgedAtMs: action === "acknowledge" ? now : current.acknowledgedAtMs,
    };
    await this.store.upsertReceipt(next);
    return next;
  }

  /** Client console summary: identity, role, workspace availability. */
  clientMe(context: ClientContext) {
    return {
      seatId: context.seat.seatId,
      label: context.seat.label,
      role: context.seat.role,
      orgId: context.org.orgId,
      workspaceId: context.workspace.workspaceId,
      workspaceName: context.workspace.name,
      pausedUntilMs: context.pausedUntilMs,
      capabilities:
        context.seat.role === "operator"
          ? [
              "workspace.read",
              "messages.read",
              "runs.read",
              "files.read",
              "browser.view",
              "handoff",
            ]
          : ["workspace.read", "messages.read", "files.read", "browser.view", "handoff"],
    };
  }

  /** Kept for future run/file routes: the same role-to-permission mapping. */
  clientOrgRole(role: ClientRole) {
    return clientRoleAsOrgRole(role);
  }

  /** Pushes a new agency message to the target seats (best effort). */
  async notifyMessage(env: Env, message: AgencyMessage): Promise<void> {
    const seats = message.seatId
      ? [message.seatId]
      : (await this.store.listSeats(message.workspaceId))
          .filter((seat) => seat.status === "active")
          .map((seat) => seat.seatId);
    const payload: PushMessage = {
      data: {
        type: "agency_message",
        title: message.title,
        body: message.body,
        priority: message.priority,
        url: "/client",
      },
      options: {
        ttl: 86_400,
        urgency: message.priority === "high" ? "high" : "normal",
        topic: "keres-agency",
      },
    };
    await notifyClientSeats(env, this.store, seats, payload);
  }

  /** Pushes a platform announcement to matching client seats (best effort). */
  async notifyAnnouncement(
    env: Env,
    item: {
      audienceKind: string;
      audienceIds: string[];
      title: string;
      body: string;
      priority: string;
      link: string | null;
    },
  ): Promise<void> {
    const message: PushMessage = {
      data: {
        type: "announcement",
        title: item.title,
        body: item.body,
        priority: item.priority,
        url: "/client",
      },
      options: {
        ttl: 86_400,
        urgency: item.priority === "high" ? "high" : "normal",
        topic: "keres-announcement",
      },
    };
    if (item.audienceKind === "client_seats") {
      await notifyAllClientSeats(env, this.store, message);
      return;
    }
    if (item.audienceKind === "workspaces") {
      const seats: string[] = [];
      for (const workspaceId of item.audienceIds.slice(0, 50)) {
        for (const seat of await this.store.listSeats(workspaceId)) {
          if (seat.status === "active") seats.push(seat.seatId);
        }
      }
      await notifyClientSeats(env, this.store, seats, message);
      return;
    }
    if (item.audienceKind === "seats") {
      await notifyClientSeats(env, this.store, item.audienceIds, message);
    }
  }

  /** Owner route guard that also proves the workspace belongs to the URL org. */
  async ownerWorkspaceInOrg(
    accountId: string,
    orgId: string,
    workspaceId: string,
    permission: "client_key.manage" | "message.send" | "message.read" | "workspace.read",
  ): Promise<{ workspace: Workspace; org: Organization }> {
    const result = await this.ownerWorkspace(accountId, workspaceId, permission);
    if (result.org.orgId !== orgId) {
      throw new ClientAccessError("TENANCY_WORKSPACE_NOT_FOUND", "Workspace not found.", 404);
    }
    return result;
  }
}
