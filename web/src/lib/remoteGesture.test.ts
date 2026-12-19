import { describe, expect, it } from "vitest";
import { classifyTouch, takeWheelSteps, wheelDelta } from "./remoteGesture";

const at = (x: number, y: number, ms = 0) => ({ x, y, at: ms });

describe("remote gesture translation", () => {
  it("keeps a short stationary touch as a tap", () => {
    expect(classifyTouch(at(10, 10, 0), at(12, 11, 120))).toBe("tap");
  });

  it("treats movement as a swipe even when released slowly", () => {
    expect(classifyTouch(at(10, 10, 0), at(10, 30, 900))).toBe("swipe");
  });

  it("ignores a long stationary press", () => {
    expect(classifyTouch(at(10, 10, 0), at(10, 10, 900))).toBe("none");
  });

  it("scrolls down when the finger moves up", () => {
    expect(wheelDelta(at(20, 120), at(20, 80))).toEqual({ deltaX: 0, deltaY: 40 });
  });

  it("emits fixed wheel steps and keeps the remainder", () => {
    expect(takeWheelSteps(30)).toEqual({ steps: [12, 12], remainder: 6 });
    expect(takeWheelSteps(-30)).toEqual({ steps: [-12, -12], remainder: -6 });
  });
});
