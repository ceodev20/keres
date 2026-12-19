export const TOUCH_SLOP = 8;
export const TAP_MAX_MS = 500;
export const WHEEL_STEP = 12;

export type TouchGesture = "tap" | "swipe" | "none";

export interface TouchPoint {
  x: number;
  y: number;
  at: number;
}

/// Classifies a completed one-finger gesture. Movement wins over duration:
/// a slow swipe is still a swipe, while a stationary short touch is a tap.
export function classifyTouch(start: TouchPoint, end: TouchPoint): TouchGesture {
  const distance = Math.hypot(end.x - start.x, end.y - start.y);
  if (distance >= TOUCH_SLOP) return "swipe";
  if (end.at - start.at <= TAP_MAX_MS) return "tap";
  return "none";
}

/// Translates a movement delta into natural wheel deltas: dragging content up
/// (negative screen delta) scrolls the page down (positive wheel delta).
export function wheelDelta(
  previous: TouchPoint,
  current: TouchPoint,
): {
  deltaX: number;
  deltaY: number;
} {
  return {
    deltaX: previous.x - current.x,
    deltaY: previous.y - current.y,
  };
}

/// Emits wheel deltas in fixed steps and returns the unsent remainder. This
/// keeps noVNC's own accumulator from carrying a few pixels into the next
/// gesture, which is what makes reversed swipes feel sticky.
export function takeWheelSteps(value: number): { steps: number[]; remainder: number } {
  const steps: number[] = [];
  let remaining = value;
  while (Math.abs(remaining) >= WHEEL_STEP) {
    const step = Math.sign(remaining) * WHEEL_STEP;
    steps.push(step);
    remaining -= step;
  }
  return { steps, remainder: remaining };
}
