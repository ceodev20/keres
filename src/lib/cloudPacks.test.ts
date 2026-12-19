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
    expect(CLOUD_PACKS.map((pack) => pack.creditsPerHour)).toEqual([30, 60, 120]);
  });

  it("maps server machine sizes to the right burn rate", () => {
    expect(packForSize("light").key).toBe("efficient");
    expect(packForSize("standard").key).toBe("balanced");
    expect(packForSize("heavy").key).toBe("power");
    expect(creditsPerHourForSize("heavy")).toBe(120);
  });

  it("estimates runtime from plan credits without inventing a quota", () => {
    expect(PLAN_CREDITS.plan_plus).toBe(10_000);
    expect(PLAN_CREDITS.plan_pro).toBe(50_000);
    expect(hoursForCredits(10_000, 60)).toBeCloseTo(166.7, 1);
    expect(hoursForCredits(10_000, 30)).toBeCloseTo(333.3, 1);
  });
});
