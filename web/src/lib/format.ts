export function ago(value: string | number | null | undefined): string {
  if (!value) return "";
  const ms = typeof value === "number" ? value : Date.parse(value);
  if (!Number.isFinite(ms)) return "";
  const seconds = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (seconds < 60) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

export function dateTime(value: string | number | null | undefined): string {
  if (!value) return "Not scheduled";
  const ms = typeof value === "number" ? value : Date.parse(value);
  if (!Number.isFinite(ms)) return "Not scheduled";
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function countdown(value: string | number | null | undefined): string {
  if (!value) return "";
  const ms = typeof value === "number" ? value : Date.parse(value);
  if (!Number.isFinite(ms)) return "";
  const delta = Math.max(0, ms - Date.now());
  const minutes = Math.ceil(delta / 60_000);
  if (minutes < 60) return `in ${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours < 48) return rest ? `in ${hours}h ${rest}m` : `in ${hours}h`;
  return `in ${Math.floor(hours / 24)}d`;
}

export function bytes(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0 B";
  if (value < 1024) return `${Math.round(value)} B`;
  const kb = value / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
  const gb = mb / 1024;
  return `${gb < 10 ? gb.toFixed(1) : Math.round(gb)} GB`;
}

export function minutes(value: number): string {
  const safe = Math.max(0, Math.round(value));
  if (safe < 60) return `${safe} min`;
  const hours = Math.floor(safe / 60);
  const rest = safe % 60;
  return rest ? `${hours}h ${rest}m` : `${hours}h`;
}

export function scheduleSummary(schedule: {
  scheduleLabel?: string;
  recurrence?: string;
  timezone?: string;
  runAtMs?: number;
}): string {
  return schedule.scheduleLabel || schedule.recurrence || "Custom schedule";
}

export function dayName(index: number): string {
  return ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][index] ?? "";
}
/** User-facing credit display. Usage is always shown in credits, never dollars. */
export function formatCredits(credits: number): string {
  return Math.max(0, Math.round(credits)).toLocaleString();
}

/** Legacy dollar-equivalent formatter retained for internal/admin displays only. */
export function creditMoney(credits: number): string {
  const cents = Math.max(0, credits) * 0.1;
  if (cents >= 100) return `$${(cents / 100).toFixed(2)}`;
  if (cents >= 10) return `${Math.round(cents)}c`;
  return `${cents.toFixed(1)}c`;
}
