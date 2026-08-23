import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createCoalesced } from "./coalesce";

describe("createCoalesced", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("collapses a burst into one trailing call", () => {
    const fn = vi.fn();
    const coalesced = createCoalesced(fn, 100);

    coalesced();
    coalesced();
    coalesced();
    expect(fn).not.toHaveBeenCalled();

    vi.advanceTimersByTime(100);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("allows a new call after the window elapsed", () => {
    const fn = vi.fn();
    const coalesced = createCoalesced(fn, 100);

    coalesced();
    vi.advanceTimersByTime(100);
    expect(fn).toHaveBeenCalledTimes(1);

    coalesced();
    vi.advanceTimersByTime(100);
    expect(fn).toHaveBeenCalledTimes(2);
  });

  it("keeps the window open while a call is pending", () => {
    const fn = vi.fn();
    const coalesced = createCoalesced(fn, 100);

    coalesced();
    vi.advanceTimersByTime(50);
    coalesced(); // ignored: a call is already scheduled
    vi.advanceTimersByTime(50);
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("defaults to a 100ms window", () => {
    const fn = vi.fn();
    const coalesced = createCoalesced(fn);

    coalesced();
    vi.advanceTimersByTime(99);
    expect(fn).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fn).toHaveBeenCalledTimes(1);
  });
});
