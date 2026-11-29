// IANA-timezone schedule resolution for the cloud control plane.
//
// The desktop authors schedules as wall-clock choices in a named zone. The
// control plane is the authority for WHEN a cloud run happens: it resolves the
// next occurrence in that zone (including DST) instead of trusting a UTC
// instant computed on the device. Cloud machine region is irrelevant.
//
// No new dependency: Intl.DateTimeFormat is available in Workers and Node.

import type { CloudScheduleDefinition } from "./model.js";

const MINUTE_MS = 60_000;
const DAY_MS = 86_400_000;
const CRON_SEARCH_MINUTES = 366 * 24 * 60;

export interface ZonedParts {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
  /** Monday = 0 ... Sunday = 6. */
  weekday: number;
}

const formatterCache = new Map<string, Intl.DateTimeFormat>();

function formatterFor(timeZone: string): Intl.DateTimeFormat {
  const cached = formatterCache.get(timeZone);
  if (cached) return cached;
  const formatter = new Intl.DateTimeFormat("en-US", {
    timeZone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hourCycle: "h23",
  });
  formatterCache.set(timeZone, formatter);
  return formatter;
}

export function isValidTimeZone(timeZone: string): boolean {
  if (!timeZone || timeZone.length > 80) return false;
  try {
    formatterFor(timeZone).format(new Date());
    return true;
  } catch {
    return false;
  }
}

export function zonedParts(utcMs: number, timeZone: string): ZonedParts {
  const parts = formatterFor(timeZone).formatToParts(new Date(utcMs));
  let year = 1970;
  let month = 1;
  let day = 1;
  let hour = 0;
  let minute = 0;
  let second = 0;
  for (const part of parts) {
    const value = Number(part.value);
    switch (part.type) {
      case "year":
        year = value;
        break;
      case "month":
        month = value;
        break;
      case "day":
        day = value;
        break;
      case "hour":
        // Intl may emit 24 for midnight in some environments.
        hour = value === 24 ? 0 : value;
        break;
      case "minute":
        minute = value;
        break;
      case "second":
        second = value;
        break;
      default:
        break;
    }
  }
  return {
    year,
    month,
    day,
    hour,
    minute,
    second,
    weekday: weekdayMon0(year, month, day),
  };
}

export function zoneOffsetMs(utcMs: number, timeZone: string): number {
  const parts = zonedParts(utcMs, timeZone);
  const asUtc = Date.UTC(
    parts.year,
    parts.month - 1,
    parts.day,
    parts.hour,
    parts.minute,
    parts.second,
  );
  return asUtc - utcMs;
}

/**
 * Converts a wall-clock time in `timeZone` to a UTC instant. Iterates the
 * offset because the offset itself depends on the candidate instant (DST).
 * For a nonexistent wall-clock time (spring forward), returns the instant the
 * clock lands on after the gap rather than a time in the previous hour.
 */
export function zonedLocalToUtc(
  year: number,
  month: number,
  day: number,
  hour: number,
  minute: number,
  timeZone: string,
): number {
  const nominal = Date.UTC(year, month - 1, day, hour, minute, 0);
  let candidate = nominal;
  for (let attempt = 0; attempt < 4; attempt += 1) {
    const offset = zoneOffsetMs(candidate, timeZone);
    const next = nominal - offset;
    if (next === candidate) return next;
    candidate = next;
  }
  return candidate;
}

function weekdayMon0(year: number, month: number, day: number): number {
  const sunday0 = new Date(Date.UTC(year, month - 1, day)).getUTCDay();
  return (sunday0 + 6) % 7;
}

export function daysInMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

function addDays(
  year: number,
  month: number,
  day: number,
  delta: number,
): [number, number, number] {
  const date = new Date(Date.UTC(year, month - 1, day + delta));
  return [date.getUTCFullYear(), date.getUTCMonth() + 1, date.getUTCDate()];
}

function addMonths(year: number, month: number, delta: number): [number, number] {
  const index = year * 12 + (month - 1) + delta;
  return [Math.floor(index / 12), (index % 12) + 1];
}

function timeOfDay(definition: CloudScheduleDefinition): [number, number] | null {
  const hour = definition.hour;
  const minute = definition.minute;
  if (typeof hour !== "number" || typeof minute !== "number") return null;
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null;
  return [hour, minute];
}

function bounded(definition: CloudScheduleDefinition, candidate: number | null): number | null {
  if (candidate === null) return null;
  if (definition.startAtMs != null && candidate < definition.startAtMs) {
    return nextOccurrence({ ...definition, startAtMs: null }, definition.startAtMs - 1);
  }
  if (definition.endAtMs != null && candidate > definition.endAtMs) return null;
  return candidate;
}

/** Next occurrence strictly after `afterMs`, honoring the schedule window. */
export function nextOccurrence(
  definition: CloudScheduleDefinition,
  afterMs: number,
): number | null {
  const timeZone = isValidTimeZone(definition.timezone) ? definition.timezone : "UTC";
  let candidate: number | null = null;

  switch (definition.kind) {
    case "once": {
      const runAt = definition.runAtMs;
      candidate = typeof runAt === "number" && runAt > afterMs ? runAt : null;
      break;
    }
    case "daily": {
      const time = timeOfDay(definition);
      if (!time) return null;
      const local = zonedParts(afterMs, timeZone);
      for (let delta = 0; delta <= 2; delta += 1) {
        const [year, month, day] = addDays(local.year, local.month, local.day, delta);
        const instant = zonedLocalToUtc(year, month, day, time[0], time[1], timeZone);
        if (instant > afterMs) {
          candidate = instant;
          break;
        }
      }
      break;
    }
    case "weekly": {
      const time = timeOfDay(definition);
      const days = definition.daysOfWeek ?? [];
      if (!time || days.length === 0) return null;
      const wanted = new Set(days);
      const local = zonedParts(afterMs, timeZone);
      for (let delta = 0; delta <= 8; delta += 1) {
        const [year, month, day] = addDays(local.year, local.month, local.day, delta);
        if (!wanted.has(weekdayMon0(year, month, day))) continue;
        const instant = zonedLocalToUtc(year, month, day, time[0], time[1], timeZone);
        if (instant > afterMs) {
          candidate = instant;
          break;
        }
      }
      break;
    }
    case "monthly": {
      const time = timeOfDay(definition);
      const wantedDay = definition.dayOfMonth;
      if (!time || typeof wantedDay !== "number" || wantedDay < 1 || wantedDay > 31) {
        return null;
      }
      const local = zonedParts(afterMs, timeZone);
      for (let delta = 0; delta <= 36; delta += 1) {
        const [year, month] = addMonths(local.year, local.month, delta);
        const dim = daysInMonth(year, month);
        let day = wantedDay;
        if (day > dim) {
          if (definition.monthPolicy === "run_last_day") day = dim;
          else continue;
        }
        const instant = zonedLocalToUtc(year, month, day, time[0], time[1], timeZone);
        if (instant > afterMs) {
          candidate = instant;
          break;
        }
      }
      break;
    }
    case "interval": {
      const interval = definition.intervalMs;
      if (typeof interval !== "number" || interval <= 0) return null;
      const anchor = definition.anchorMs ?? 0;
      candidate =
        afterMs < anchor
          ? anchor
          : anchor + (Math.floor((afterMs - anchor) / interval) + 1) * interval;
      break;
    }
    case "cron": {
      const expr = definition.cronExpr ?? "";
      candidate = nextCronOccurrence(expr, afterMs, timeZone);
      break;
    }
    default:
      return null;
  }

  return bounded(definition, candidate);
}

/** First `count` occurrences after `fromMs` (UI previews, diagnostics). */
export function previewOccurrences(
  definition: CloudScheduleDefinition,
  fromMs: number,
  count: number,
): number[] {
  const out: number[] = [];
  let cursor = fromMs;
  for (let index = 0; index < Math.min(count, 20); index += 1) {
    const next = nextOccurrence(definition, cursor);
    if (next === null) break;
    out.push(next);
    cursor = next;
  }
  return out;
}

// --- minimal five-field cron -------------------------------------------------

interface CronSchedule {
  minutes: Set<number>;
  hours: Set<number>;
  daysOfMonth: Set<number>;
  months: Set<number>;
  daysOfWeek: Set<number>; // internal Monday = 0 ... Sunday = 6
  domRestricted: boolean;
  dowRestricted: boolean;
}

function parseCronField(
  field: string,
  min: number,
  max: number,
  weekday: boolean,
): { values: Set<number>; restricted: boolean } {
  const values = new Set<number>();
  for (const part of field.split(",")) {
    const [rangeText, stepText] = part.split("/");
    const step = stepText ? Number(stepText) : 1;
    if (!Number.isInteger(step) || step <= 0) throw new Error("invalid cron step");
    let lo = min;
    let hi = max;
    if (rangeText && rangeText !== "*") {
      const [a, b] = rangeText.split("-");
      lo = Number(a);
      hi = b === undefined ? lo : Number(b);
    }
    if (!Number.isInteger(lo) || !Number.isInteger(hi) || lo > hi) {
      throw new Error("invalid cron range");
    }
    const effectiveMax = weekday && (lo === 0 || hi === 7) ? 7 : max;
    if (lo < min || hi > effectiveMax) throw new Error("cron value out of range");
    for (let value = lo; value <= hi; value += step) {
      const mapped = weekday && value === 7 ? 0 : value;
      const internal = weekday ? (mapped + 6) % 7 : mapped;
      values.add(internal);
    }
  }
  const fullSize = weekday ? 7 : max - min + 1;
  return { values, restricted: !(rangeTextIsFull(field) && fullSize === values.size) };
}

function rangeTextIsFull(field: string): boolean {
  return field.trim() === "*" || field.trim() === "";
}

function parseCron(expr: string): CronSchedule {
  const fields = expr.trim().split(/\s+/);
  if (fields.length !== 5) throw new Error("cron needs five fields");
  const minutes = parseCronField(fields[0], 0, 59, false);
  const hours = parseCronField(fields[1], 0, 23, false);
  const daysOfMonth = parseCronField(fields[2], 1, 31, false);
  const months = parseCronField(fields[3], 1, 12, false);
  const daysOfWeek = parseCronField(fields[4], 0, 7, true);
  return {
    minutes: minutes.values,
    hours: hours.values,
    daysOfMonth: daysOfMonth.values,
    months: months.values,
    daysOfWeek: daysOfWeek.values,
    domRestricted: daysOfMonth.restricted,
    dowRestricted: daysOfWeek.restricted,
  };
}

function cronMatches(cron: CronSchedule, parts: ZonedParts): boolean {
  if (!cron.minutes.has(parts.minute) || !cron.hours.has(parts.hour)) return false;
  if (!cron.months.has(parts.month)) return false;
  const domMatch = cron.daysOfMonth.has(parts.day);
  const dowMatch = cron.daysOfWeek.has(parts.weekday);
  if (cron.domRestricted && cron.dowRestricted) return domMatch || dowMatch;
  if (cron.domRestricted) return domMatch;
  if (cron.dowRestricted) return dowMatch;
  return true;
}

function nextCronOccurrence(expr: string, afterMs: number, timeZone: string): number | null {
  let cron: CronSchedule;
  try {
    cron = parseCron(expr);
  } catch {
    return null;
  }
  let candidate = (Math.floor(afterMs / MINUTE_MS) + 1) * MINUTE_MS;
  const horizon = candidate + CRON_SEARCH_MINUTES * MINUTE_MS;
  while (candidate <= horizon) {
    if (cronMatches(cron, zonedParts(candidate, timeZone))) return candidate;
    candidate += MINUTE_MS;
  }
  return null;
}

export function isPlausibleScheduleDefinition(value: unknown): value is CloudScheduleDefinition {
  if (!value || typeof value !== "object") return false;
  const candidate = value as Partial<CloudScheduleDefinition>;
  return (
    typeof candidate.kind === "string" &&
    ["once", "daily", "weekly", "monthly", "interval", "cron"].includes(candidate.kind) &&
    typeof candidate.timezone === "string"
  );
}

export const TIMEZONE_CALCULATION_DAY_MS = DAY_MS;
