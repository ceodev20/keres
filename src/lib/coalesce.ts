/**
 * Trailing-window event coalescing (Stage 15).
 *
 * A single Keres action (e.g. one profile launch) emits a burst of backend
 * events; each store previously refetched its full list for every event.
 * `createCoalesced` collapses a burst into one trailing invocation per window,
 * keeping UI updates fresh while cutting redundant IPC refetches.
 */

export type CoalescedFn = () => void;

export function createCoalesced(fn: CoalescedFn, windowMs = 100): CoalescedFn {
  let timer: ReturnType<typeof setTimeout> | null = null;
  return () => {
    if (timer !== null) return;
    timer = setTimeout(() => {
      timer = null;
      fn();
    }, windowMs);
  };
}
