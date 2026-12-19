import { useEffect, useMemo, useRef, useState } from "react";

import { useTaskStore } from "../stores/taskStore";
import { formatRun, WHEN_PRESET_LABELS, type WhenPreset } from "../lib/scheduleFormat";
import type { ScheduleRequest } from "../types";
import { Field, Input, Select } from "./ui";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

function deviceTimezone(): { timezone: string; utcOffsetMinutes: number } {
  try {
    const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    return { timezone, utcOffsetMinutes: offsetMinutesForZone(timezone) };
  } catch {
    return { timezone: "UTC", utcOffsetMinutes: 0 };
  }
}

/** UTC offset (minutes east of UTC) for a named IANA zone at an instant. */
function offsetMinutesForZone(timezone: string, at: Date = new Date()): number {
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hourCycle: "h23",
    }).formatToParts(at);
    const value = (type: string) => Number(parts.find((part) => part.type === type)?.value);
    const asUtc = Date.UTC(
      value("year"),
      value("month") - 1,
      value("day"),
      value("hour") === 24 ? 0 : value("hour"),
      value("minute"),
      value("second"),
    );
    return Math.round((asUtc - at.getTime()) / 60_000);
  } catch {
    return -new Date().getTimezoneOffset();
  }
}

/** Interprets a datetime-local wall clock in the selected IANA zone. */
function wallClockToUtc(value: string, timezone: string): number {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(value);
  if (!match) return Number.NaN;
  const [, year, month, day, hour, minute] = match.map(Number);
  const nominal = Date.UTC(year, month - 1, day, hour, minute);
  const offset = offsetMinutesForZone(timezone, new Date(nominal));
  return nominal - offset * 60_000;
}

function parseTimeInput(value: string): { hour: number; minute: number } | null {
  const match = /^(\d{1,2}):(\d{2})/.exec(value);
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (hour > 23 || minute > 59) return null;
  return { hour, minute };
}

function toDateTimeLocal(atMs: number): string {
  const date = new Date(atMs);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** Seed picker state from a persisted schedule (for "Change"). */
function inferPreset(schedule: ScheduleRequest): {
  preset: WhenPreset;
  time: string;
  onceAt: string;
  days: number[];
  dayOfMonth: string;
  everyHours: string;
  timezone: string;
  missed: "skip" | "run_on_recovery";
} {
  const device = deviceTimezone();
  const time =
    schedule.hour != null && schedule.minute != null
      ? `${String(schedule.hour).padStart(2, "0")}:${String(schedule.minute).padStart(2, "0")}`
      : "09:00";
  const missed = schedule.missedPolicy === "run_on_recovery" ? "run_on_recovery" : "skip";
  const timezone = schedule.timezone || device.timezone;
  switch (schedule.kind) {
    case "once":
      return {
        preset: "once",
        time,
        onceAt: schedule.runAtMs ? toDateTimeLocal(schedule.runAtMs) : "",
        days: [0, 1, 2, 3, 4],
        dayOfMonth: "1",
        everyHours: "2",
        timezone,
        missed,
      };
    case "daily":
      return {
        preset: "daily",
        time,
        onceAt: "",
        days: [0, 1, 2, 3, 4],
        dayOfMonth: "1",
        everyHours: "2",
        timezone,
        missed,
      };
    case "weekly": {
      const days = (schedule.daysOfWeek ?? []).filter((d) => d >= 0 && d <= 6);
      const isWeekdays = days.length === 5 && [0, 1, 2, 3, 4].every((d) => days.includes(d));
      return {
        preset: isWeekdays ? "weekdays" : "weekly",
        time,
        onceAt: "",
        days: days.length > 0 ? [...days].sort((a, b) => a - b) : [0],
        dayOfMonth: "1",
        everyHours: "2",
        timezone,
        missed,
      };
    }
    case "monthly":
      return {
        preset: "monthly",
        time,
        onceAt: "",
        days: [0, 1, 2, 3, 4],
        dayOfMonth: String(schedule.dayOfMonth ?? 1),
        everyHours: "2",
        timezone,
        missed,
      };
    case "interval":
      return {
        preset: "interval",
        time,
        onceAt: "",
        days: [0, 1, 2, 3, 4],
        dayOfMonth: "1",
        everyHours: String(Math.max(1, Math.round((schedule.intervalMs ?? 7_200_000) / 3_600_000))),
        timezone,
        missed,
      };
    case "cron":
      return {
        preset: "daily",
        time,
        onceAt: "",
        days: [0, 1, 2, 3, 4],
        dayOfMonth: "1",
        everyHours: "2",
        timezone,
        missed,
      };
  }
}

/**
 * Human-friendly schedule builder: presets over cron expressions, with the
 * next runs previewed by the same engine the scanner uses. Controlled: the
 * parent receives the built request (or null while incomplete) and owns
 * saving. Used by the task row editor, the agent wizard, and the
 * schedule-replay dialog — one "When" everywhere.
 */
export function WhenPicker({
  initial,
  onChange,
  testIdPrefix = "when",
}: {
  initial?: ScheduleRequest | null;
  onChange: (request: ScheduleRequest | null) => void;
  testIdPrefix?: string;
}) {
  const device = useMemo(deviceTimezone, []);
  const seed = useMemo(() => (initial ? inferPreset(initial) : null), [initial]);
  const [preset, setPreset] = useState<WhenPreset>(seed?.preset ?? "daily");
  const [time, setTime] = useState(seed?.time ?? "09:00");
  const [onceAt, setOnceAt] = useState(seed?.onceAt ?? "");
  const [days, setDays] = useState<number[]>(seed?.days ?? [0, 1, 2, 3, 4]);
  const [dayOfMonth, setDayOfMonth] = useState(seed?.dayOfMonth ?? "1");
  const [everyHours, setEveryHours] = useState(seed?.everyHours ?? "2");
  const [timezone, setTimezone] = useState(seed?.timezone ?? device.timezone);
  const [missed, setMissed] = useState<"skip" | "run_on_recovery">(seed?.missed ?? "skip");
  const [preview, setPreview] = useState<number[] | null>(null);

  const request: ScheduleRequest | null = useMemo(() => {
    const zone = timezone.trim() || device.timezone;
    const base = {
      timezone: zone,
      utcOffsetMinutes: offsetMinutesForZone(zone),
      missedPolicy: missed,
    };
    switch (preset) {
      case "once": {
        const at = wallClockToUtc(onceAt, zone);
        if (Number.isNaN(at) || at <= Date.now()) return null;
        return { ...base, kind: "once", runAtMs: at };
      }
      case "daily":
      case "weekdays": {
        const parsed = parseTimeInput(time);
        if (!parsed) return null;
        return {
          ...base,
          kind: preset === "daily" ? "daily" : "weekly",
          hour: parsed.hour,
          minute: parsed.minute,
          daysOfWeek: preset === "daily" ? [] : [0, 1, 2, 3, 4],
        };
      }
      case "weekly": {
        const parsed = parseTimeInput(time);
        if (!parsed || days.length === 0) return null;
        return {
          ...base,
          kind: "weekly",
          hour: parsed.hour,
          minute: parsed.minute,
          daysOfWeek: [...days].sort((a, b) => a - b),
        };
      }
      case "monthly": {
        const parsed = parseTimeInput(time);
        const day = Number(dayOfMonth);
        if (!parsed || !Number.isInteger(day) || day < 1 || day > 31) return null;
        return {
          ...base,
          kind: "monthly",
          hour: parsed.hour,
          minute: parsed.minute,
          dayOfMonth: day,
        };
      }
      case "interval": {
        const hours = Number(everyHours);
        if (!Number.isFinite(hours) || hours < 1 || hours > 24) return null;
        return { ...base, kind: "interval", intervalMs: Math.round(hours * 3_600_000) };
      }
    }
  }, [preset, time, onceAt, days, dayOfMonth, everyHours, timezone, missed, device]);

  const hint = useMemo(() => {
    if (request) return null;
    const zone = timezone.trim() || device.timezone;
    switch (preset) {
      case "once": {
        if (!onceAt) return "Pick a date and time.";
        const at = wallClockToUtc(onceAt, zone);
        if (Number.isNaN(at)) return "Pick a valid date and time.";
        return "Pick a time in the future.";
      }
      case "daily":
      case "weekdays":
        return "Enter a valid time.";
      case "weekly":
        return days.length === 0 ? "Pick at least one day." : "Enter a valid time.";
      case "monthly": {
        const day = Number(dayOfMonth);
        if (!Number.isInteger(day) || day < 1 || day > 31) return "Pick a day from 1 to 31.";
        return "Enter a valid time.";
      }
      case "interval": {
        const hours = Number(everyHours);
        if (!Number.isFinite(hours) || hours < 1 || hours > 24)
          return "Choose between 1 and 24 hours.";
        return "Choose a valid interval.";
      }
    }
  }, [request, preset, onceAt, timezone, device.timezone, days, dayOfMonth, everyHours]);

  // Emit only when the built request actually changes, so parents passing
  // inline callbacks never enter a render loop.
  const lastEmitted = useRef<ScheduleRequest | null | undefined>(undefined);
  useEffect(() => {
    if (lastEmitted.current !== request) {
      lastEmitted.current = request;
      onChange(request);
    }
  });

  // Preview the next runs with the shared engine. Older test mocks may not
  // provide the action — skip silently there.
  useEffect(() => {
    if (!request) {
      setPreview(null);
      return;
    }
    const action = useTaskStore.getState().previewSchedule;
    if (typeof action !== "function") return;
    let cancelled = false;
    void action(request, 4).then((runs) => {
      if (!cancelled) setPreview(runs);
    });
    return () => {
      cancelled = true;
    };
  }, [request]);

  const toggleDay = (day: number) =>
    setDays((current) =>
      current.includes(day) ? current.filter((d) => d !== day) : [...current, day],
    );

  return (
    <div data-testid={`${testIdPrefix}-picker`}>
      <div className="grid grid-cols-2 gap-2">
        <Field label="Run">
          <Select value={preset} onChange={(event) => setPreset(event.target.value as WhenPreset)}>
            {(Object.keys(WHEN_PRESET_LABELS) as WhenPreset[]).map((key) => (
              <option key={key} value={key}>
                {WHEN_PRESET_LABELS[key]}
              </option>
            ))}
          </Select>
        </Field>
        {preset === "once" ? (
          <Field label="At">
            <Input
              type="datetime-local"
              min={toDateTimeLocal(Date.now())}
              value={onceAt}
              onChange={(event) => setOnceAt(event.target.value)}
            />
          </Field>
        ) : preset === "interval" ? (
          <Field label="Every (hours)">
            <Input
              type="number"
              min={1}
              max={24}
              value={everyHours}
              onChange={(event) => setEveryHours(event.target.value)}
            />
          </Field>
        ) : (
          <Field label="At">
            <Input type="time" value={time} onChange={(event) => setTime(event.target.value)} />
          </Field>
        )}
      </div>

      {preset === "weekly" ? (
        <div className="mt-2 flex flex-wrap gap-1">
          {WEEKDAYS.map((label, day) => (
            <button
              key={label}
              type="button"
              aria-pressed={days.includes(day)}
              onClick={() => toggleDay(day)}
              className={`rounded-md px-2 py-1 text-xs ${
                days.includes(day) ? "bg-brand-500 text-white" : "bg-surface text-muted"
              }`}
            >
              {label}
            </button>
          ))}
        </div>
      ) : null}

      {preset === "monthly" ? (
        <div className="mt-2">
          <Field label="Day of month">
            <Input
              type="number"
              min={1}
              max={31}
              value={dayOfMonth}
              onChange={(event) => setDayOfMonth(event.target.value)}
            />
          </Field>
        </div>
      ) : null}

      {hint ? (
        <p
          className="mt-2 text-xs text-warning"
          role="alert"
          data-testid={`${testIdPrefix}-hint`}
        >
          {hint}
        </p>
      ) : null}

      <details className="mt-2 text-xs">
        <summary className="cursor-pointer text-muted">Advanced</summary>
        <div className="mt-2 grid grid-cols-2 gap-2">
          <Field label="Timezone">
            <Input
              value={timezone}
              onChange={(event) => setTimezone(event.target.value)}
              placeholder={device.timezone}
            />
          </Field>
          <Field label="If a run is missed">
            <Select
              value={missed}
              onChange={(event) => setMissed(event.target.value as typeof missed)}
            >
              <option value="skip">Skip it</option>
              <option value="run_on_recovery">Run when back</option>
            </Select>
          </Field>
        </div>
      </details>

      {preview && preview.length > 0 ? (
        <ul className="mt-2 space-y-0.5 text-xs text-muted" data-testid={`${testIdPrefix}-preview`}>
          {preview.map((atMs) => (
            <li key={atMs}>Next: {formatRun(atMs)}</li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
