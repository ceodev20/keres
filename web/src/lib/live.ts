import { useEffect, useRef } from "react";

/**
 * Refreshes PWA data when the tab becomes active and on a short background
 * interval. Server-backed cloud/schedule edits made on Desktop appear without
 * a manual reload, while hidden tabs do no work.
 */
export function useLiveRefresh(callback: () => void | Promise<void>, intervalMs = 15_000) {
  const latest = useRef(callback);
  latest.current = callback;

  useEffect(() => {
    let cancelled = false;
    const run = () => {
      if (cancelled || document.visibilityState === "hidden") return;
      void latest.current();
    };
    const timer = window.setInterval(run, intervalMs);
    const onVisible = () => {
      if (document.visibilityState === "visible") run();
    };
    window.addEventListener("focus", run);
    window.addEventListener("online", run);
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      window.removeEventListener("focus", run);
      window.removeEventListener("online", run);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [intervalMs]);
}
