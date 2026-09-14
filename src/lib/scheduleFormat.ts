import type { TaskDefinition } from "../types";

export type WhenPreset = "once" | "daily" | "weekdays" | "weekly" | "monthly" | "interval";

export const WHEN_PRESET_LABELS: Record<WhenPreset, string> = {
  once: "Once",
  daily: "Every day",
  weekdays: "Every weekday",
  weekly: "Every week",
  monthly: "Every month",
  interval: "Every few hours",
};

function toTimeInput(hour: number, minute: number): string {
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

export function formatRun(atMs: number): string {
  return new Date(atMs).toLocaleString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** One-line human summary of a task's schedule ("Every day at 09:00"). */
export function scheduleSummary(task: TaskDefinition): string | null {
  const schedule = task.schedule;
  if (!schedule) return null;
  const time =
    schedule.hour != null && schedule.minute != null
      ? ` at ${toTimeInput(schedule.hour, schedule.minute)}`
      : "";
  switch (schedule.kind) {
    case "once":
      return schedule.nextRunAtMs ? `Once · ${formatRun(schedule.nextRunAtMs)}` : "Once";
    case "daily":
      return `Every day${time}`;
    case "weekly":
      return schedule.daysOfWeek && schedule.daysOfWeek.length === 5
        ? `Every weekday${time}`
        : `Every week${time}`;
    case "monthly":
      return `Monthly on day ${schedule.dayOfMonth ?? "?"}${time}`;
    case "interval": {
      const hours = Math.round((schedule.intervalMs ?? 0) / 3_600_000);
      return `Every ${hours} hour${hours === 1 ? "" : "s"}`;
    }
    case "cron":
      return "Custom schedule";
  }
}
