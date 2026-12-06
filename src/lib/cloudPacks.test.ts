import { describe, expect, it } from "vitest";

import {
  CLOUD_PACKS,
  PLAN_CREDITS,
  creditsPerHourForSize,
  hoursForCredits,
  packForSize,
} from "./cloudPacks";

describe("cloud pack credit display", () => {
  it("uses the 0.5x / 1x / 2x machine weights", () => {
    expect(CLOUD_PACKS.map((pack) => pack.creditWeight)).toEqual([0.5, 1, 2]);
    expect(CLOUD_PACKS.map((pack) => pack.creditsPerHour)).toEqual([1350, 2700, 5400]);
  });

  it("maps server machine sizes to the right burn rate", () => {
    expect(packForSize("light").key).toBe("efficient");
    expect(packForSize("standard").key).toBe("balanced");
    expect(packForSize("heavy").key).toBe("power");
    expect(creditsPerHourForSize("heavy")).toBe(5400);
  });

  it("estimates runtime from plan credits without inventing a quota", () => {
    expect(PLAN_CREDITS.plan_pro).toBe(10_000);
    expect(PLAN_CREDITS.plan_agency).toBe(50_000);
    expect(hoursForCredits(10_000, 2700)).toBeCloseTo(3.7, 1);
    expect(hoursForCredits(10_000, 1350)).toBeCloseTo(7.4, 1);
  });
});
