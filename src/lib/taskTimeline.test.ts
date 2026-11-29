import { describe, expect, it } from "vitest";

import { actionGroupSummary, groupTimelineSteps, isTimelineAction } from "./taskTimeline";
import type { TimelineStep } from "./taskTimeline";

function step(seq: number, kind: TimelineStep["kind"]): TimelineStep {
  return { seq, kind };
}

describe("taskTimeline", () => {
  it("classifies native actions and leaves judgment steps standalone", () => {
    expect(isTimelineAction("click")).toBe(true);
    expect(isTimelineAction("extract")).toBe(false);
    expect(isTimelineAction("script")).toBe(false);
    expect(isTimelineAction("ai")).toBe(false);
    expect(isTimelineAction("if")).toBe(false);
  });

  it("groups consecutive actions and breaks on Smart/AI steps", () => {
    const items = groupTimelineSteps([
      step(1, "navigate"),
      step(2, "click"),
      step(3, "script"),
      step(4, "fill"),
      step(5, "ai"),
    ]);
    expect(items.map((item) => item.type)).toEqual(["actions", "step", "actions", "step"]);
    expect(items[0]?.type === "actions" && items[0].steps).toHaveLength(2);
    expect(items[2]?.type === "actions" && items[2].steps).toHaveLength(1);
  });

  it("summarizes a group with the first action and count", () => {
    expect(actionGroupSummary([step(1, "navigate")], (kind) => kind)).toBe("navigate");
    expect(actionGroupSummary([step(1, "navigate"), step(2, "click")], (kind) => kind)).toBe(
      "navigate and 1 more action",
    );
  });
});
