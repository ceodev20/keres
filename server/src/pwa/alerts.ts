// Run-scoped operational alerts. A schedule's previous-run alerts are
// settled when the next run reaches a terminal state, so a recovery can be
// observed before the old failure is archived. History is preserved.

import type { Env } from "../types.js";
import { notifyAccount } from "./push.js";
import {
  archiveScheduleAlerts,
  createAlert,
  hasOpenScheduleAlerts,
  resolveScheduleAlerts,
  type AlertRow,
  type AlertSeverity,
} from "./store.js";

export type AlertEvent =
  "started" | "failed" | "missed" | "needs_login" | "needs_unlock" | "completed" | "recovered";

export type AlertDestination =
  "keres_remote" | "desktop" | "email" | "slack" | "discord" | "telegram" | "webhook";

export interface AlertPolicy {
  events: AlertEvent[];
  destinations: AlertDestination[];
  autoArchive: "next_run" | "until_resolved";
}

const DEFAULT_EVENTS: AlertEvent[] = ["failed", "missed", "needs_login", "recovered"];
const DEFAULT_DESTINATIONS: AlertDestination[] = ["keres_remote"];

const EVENT_NAMES = new Set<AlertEvent>([
  "started",
  "failed",
  "missed",
  "needs_login",
  "needs_unlock",
  "completed",
  "recovered",
]);
const DESTINATION_NAMES = new Set<AlertDestination>([
  "keres_remote",
  "desktop",
  "email",
  "slack",
  "discord",
  "telegram",
  "webhook",
]);

export function parseAlertPolicy(value: unknown): AlertPolicy {
  const raw = value && typeof value === "object" ? (value as Record<string, unknown>) : {};
  const events = Array.isArray(raw.events)
    ? raw.events.filter((event): event is AlertEvent => EVENT_NAMES.has(event as AlertEvent))
    : DEFAULT_EVENTS;
  const destinations = Array.isArray(raw.destinations)
    ? raw.destinations.filter((destination): destination is AlertDestination =>
        DESTINATION_NAMES.has(destination as AlertDestination),
      )
    : DEFAULT_DESTINATIONS;
  return {
    events: events.length > 0 ? [...new Set(events)] : DEFAULT_EVENTS,
    destinations: [...new Set(destinations)],
    autoArchive: raw.autoArchive === "until_resolved" ? "until_resolved" : "next_run",
  };
}

export interface RunEventInput {
  accountId: string;
  workspaceId?: string;
  scheduleId: string;
  taskId: string;
  taskName: string;
  runId: string;
  runNumber: number;
  summary?: string;
  policy?: unknown;
  deepLink?: string;
}

export interface RunTerminalInput extends RunEventInput {
  status: "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | "cancelled";
  errorCode?: string;
  summary?: string;
}

function policyFor(input: RunEventInput): AlertPolicy {
  return parseAlertPolicy(input.policy);
}

/**
 * Decides which alert (if any) a terminal run should produce. Recovery wins
 * over a plain success notification because it closes a previous failure.
 */
export function terminalAlertKind(
  status: RunTerminalInput["status"],
  policy: AlertPolicy,
  hadOpen: boolean,
): "recovered" | "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | null {
  if (status === "cancelled") return null;
  if (status === "completed") {
    if (hadOpen && policy.events.includes("recovered")) return "recovered";
    return policy.events.includes("completed") ? "completed" : null;
  }
  const event =
    status === "missed"
      ? "missed"
      : status === "needs_login"
        ? "needs_login"
        : status === "needs_unlock"
          ? "needs_unlock"
          : "failed";
  return policy.events.includes(event) ? event : null;
}

function remoteEnabled(policy: AlertPolicy): boolean {
  return policy.destinations.includes("keres_remote");
}

async function pushAlert(env: Env, accountId: string, alert: AlertRow): Promise<void> {
  await notifyAccount(env, accountId, {
    data: {
      type: "alert",
      id: alert.id,
      title: alert.title,
      body: alert.body,
      severity: alert.severity,
      url: alert.deepLink || "/mobile/alerts",
    },
    options: {
      ttl: 86_400,
      urgency: alert.severity === "critical" ? "high" : "normal",
      topic: `keres-${alert.scheduleId || alert.kind}`,
    },
  });
}

/** Archive the previous run and optionally announce the new run. */
export async function onRunStarted(env: Env, input: RunEventInput): Promise<void> {
  const policy = policyFor(input);
  // The previous run's alerts stay visible until this run has a terminal
  // result. Archiving at start made recovery alerts impossible.
  if (!policy.events.includes("started")) return;
  const alert = await createAlert(env, {
    accountId: input.accountId,
    workspaceId: input.workspaceId,
    kind: "run_started",
    severity: "info",
    scheduleId: input.scheduleId,
    taskId: input.taskId,
    taskName: input.taskName,
    runId: input.runId,
    runNumber: input.runNumber,
    title: `${input.taskName || "Scheduled task"} started`,
    body:
      (input.summary ?? "").trim().slice(0, 280) ||
      `Run #${input.runNumber} is running.`,
    deepLink:
      input.deepLink || `/mobile/schedules/${encodeURIComponent(input.scheduleId)}`,
    dedupeKey: `${input.scheduleId}:${input.runId}:started`,
  });
  if (alert && remoteEnabled(policy)) await pushAlert(env, input.accountId, alert);
}

export async function onRunTerminal(env: Env, input: RunTerminalInput): Promise<void> {
  const policy = policyFor(input);
  const archivePrevious = policy.autoArchive === "next_run";
  const hadOpen = await hasOpenScheduleAlerts(env, input.accountId, input.scheduleId);
  const base = {
    accountId: input.accountId,
    workspaceId: input.workspaceId,
    scheduleId: input.scheduleId,
    taskId: input.taskId,
    taskName: input.taskName,
    runId: input.runId,
    runNumber: input.runNumber,
  };
  const taskLabel = input.taskName || "Scheduled task";
  const runLabel = input.runNumber > 0 ? `run #${input.runNumber}` : "the latest run";

  if (input.status === "completed") {
    const kind = terminalAlertKind(input.status, policy, hadOpen);
    if (archivePrevious) await archiveScheduleAlerts(env, input.accountId, input.scheduleId);
    else await resolveScheduleAlerts(env, input.accountId, input.scheduleId);
    if (!kind) return;
    const wantsRecovery = kind === "recovered";
    const successSummary = (input.summary ?? "").trim();
    const alert = await createAlert(env, {
      ...base,
      kind: wantsRecovery ? "run_recovered" : "run_completed",
      severity: wantsRecovery ? "success" : "info",
      title: wantsRecovery ? `${taskLabel} recovered` : `${taskLabel} completed`,
      body: wantsRecovery
        ? `${taskLabel} recovered on ${runLabel}. The machine finished and is asleep.${successSummary ? ` ${successSummary}` : ""}`
        : `${taskLabel} completed successfully on ${runLabel}. The machine finished and is asleep.${successSummary ? ` ${successSummary}` : ""}`,
      deepLink:
        input.deepLink || `/mobile/schedules/${encodeURIComponent(input.scheduleId)}`,
      dedupeKey: `${input.scheduleId}:${input.runId}:${wantsRecovery ? "recovered" : "completed"}`,
    });
    if (alert && remoteEnabled(policy)) await pushAlert(env, input.accountId, alert);
    return;
  }

  if (input.status === "cancelled") return;
  if (archivePrevious) await archiveScheduleAlerts(env, input.accountId, input.scheduleId);
  if (!terminalAlertKind(input.status, policy, hadOpen)) return;

  const severity: AlertSeverity =
    input.status === "needs_login" || input.status === "needs_unlock"
      ? "warning"
      : input.status === "missed"
        ? "warning"
        : "error";
  const title =
    input.status === "missed"
      ? `${taskLabel} was missed`
      : input.status === "needs_login"
        ? `${taskLabel} needs a login`
        : input.status === "needs_unlock"
          ? `${taskLabel} needs the profile key`
          : `${taskLabel} failed`;
  const reason = (input.summary ?? "").trim();
  const preExecution = ["TASK_NOT_FOUND", "PROFILE_NOT_FOUND", "WORKFLOW_NOT_FOUND"].includes(
    input.errorCode ?? "",
  );
  const billingNote = preExecution
    ? ""
    : " Keres closed the machine for this task to stop billing. You can run it again from Keres Remote.";
  const body = (
    input.status === "missed"
      ? "The scheduled run was missed. Keres did not start the machine for this occurrence, so nothing is billing."
      : input.status === "needs_login"
        ? `This task needs your attention: the browser profile needs a login.${billingNote} Run it again from Keres Remote when you are ready.`
        : input.status === "needs_unlock"
          ? `This task needs your attention: the encrypted profile could not be unlocked.${billingNote} Run it again after unlocking the profile.`
          : `${reason || "The run did not finish successfully."}${billingNote}`
  ).slice(0, 900);

  const alert = await createAlert(env, {
    ...base,
    kind: `run_${input.status}`,
    severity,
    title,
    body,
    errorCode: input.errorCode ?? "",
    deepLink:
      input.deepLink || `/mobile/schedules/${encodeURIComponent(input.scheduleId)}`,
    dedupeKey: `${input.scheduleId}:${input.runId}:${input.status}`,
  });
  if (alert && remoteEnabled(policy)) await pushAlert(env, input.accountId, alert);
}
export async function clearRunAlerts(
  env: Env,
  accountId: string,
  scheduleId: string,
): Promise<void> {
  await archiveScheduleAlerts(env, accountId, scheduleId);
}
