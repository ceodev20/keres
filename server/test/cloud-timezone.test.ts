import { describe, expect, it } from "vitest";

import { nextOccurrence, previewOccurrences } from "../src/cloud/timezone.js";

const HOUR = 3_600_000;

describe("cloud timezone engine", () => {
  it("resolves a daily wall-clock time in the schedule's zone, not the server zone", () => {
    const definition = {
      kind: "daily" as const,
      timezone: "America/New_York",
      hour: 9,
      minute: 0,
    };
    // 2026-01-15T00:00:00Z = Jan 14 19:00 in New York.
    const after = Date.UTC(2026, 0, 15, 0, 0);
    const next = nextOccurrence(definition, after);
    expect(next).toBe(Date.UTC(2026, 0, 15, 14, 0)); // 09:00 EST = 14:00Z
  });

  it("accounts for DST instead of keeping a fixed offset", () => {
    const definition = {
      kind: "daily" as const,
      timezone: "America/New_York",
      hour: 9,
      minute: 0,
    };
    const beforeDst = nextOccurrence(definition, Date.UTC(2026, 2, 7, 0, 0));
    const afterDst = nextOccurrence(definition, Date.UTC(2026, 2, 9, 0, 0));
    expect(beforeDst).toBe(Date.UTC(2026, 2, 7, 14, 0)); // EST
    expect(afterDst).toBe(Date.UTC(2026, 2, 9, 13, 0)); // EDT
  });

  it("keeps weekly and monthly cadence in the named zone", () => {
    const weekly = {
      kind: "weekly" as const,
      timezone: "Europe/Paris",
      hour: 8,
      minute: 30,
      daysOfWeek: [0], // Monday
    };
    // Sunday 2026-01-18 23:00Z = Monday 00:00 Paris.
    const next = nextOccurrence(weekly, Date.UTC(2026, 0, 18, 23, 0));
    expect(next).toBe(Date.UTC(2026, 0, 19, 7, 30));

    const monthly = {
      kind: "monthly" as const,
      timezone: "Europe/Paris",
      hour: 8,
      minute: 0,
      dayOfMonth: 31,
      monthPolicy: "skip" as const,
    };
    const after = Date.UTC(2026, 1, 1, 0, 0); // February: no 31st
    expect(nextOccurrence(monthly, after)).toBe(Date.UTC(2026, 2, 31, 6, 0));
  });

  it("previews ordered future occurrences", () => {
    const definition = {
      kind: "daily" as const,
      timezone: "UTC",
      hour: 9,
      minute: 0,
    };
    const runs = previewOccurrences(definition, Date.UTC(2026, 0, 1, 0, 0), 3);
    expect(runs).toEqual([
      Date.UTC(2026, 0, 1, 9, 0),
      Date.UTC(2026, 0, 2, 9, 0),
      Date.UTC(2026, 0, 3, 9, 0),
    ]);
    expect(runs[1] - runs[0]).toBe(24 * HOUR);
  });
});
