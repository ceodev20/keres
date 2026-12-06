import { useEffect } from "react";

const EVENT = "keres:settings-refresh";

/** Ask every mounted Settings card to reload account/billing/workspace state. */
export function requestSettingsRefresh(): void {
  window.dispatchEvent(new Event(EVENT));
}

/**
 * Reloads a Settings card after sign-in, checkout return, or a manual plan
 * change. Focus/visibility are included because checkout happens in the
 * system browser and there is no in-app callback.
 */
export function useSettingsRefresh(handler: () => void): void {
  useEffect(() => {
    const onRefresh = () => handler();
    const onVisibility = () => {
      if (document.visibilityState === "visible") handler();
    };
    window.addEventListener(EVENT, onRefresh);
    window.addEventListener("focus", onRefresh);
    window.addEventListener("pageshow", onRefresh);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener(EVENT, onRefresh);
      window.removeEventListener("focus", onRefresh);
      window.removeEventListener("pageshow", onRefresh);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [handler]);
}
