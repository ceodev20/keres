import { useEffect } from "react";

import { useAppStore } from "../stores/appStore";
import { useAuthStore } from "../stores/authStore";

export function useAppBootstrap(): void {
  const load = useAppStore((state) => state.load);
  const appInfo = useAppStore((state) => state.appInfo);

  useEffect(() => {
    if (appInfo === null) {
      void load();
    }
  }, [appInfo, load]);
}

/**
 * Keeps a signed-in account alive without ever nagging the user.
 *
 * The old behaviour was a trap: a long-time user came back to a "your
 * session expired, sign in again" wall for something they never did
 * wrong. Now the app revalidates quietly in the background when it starts.
 * A successful revalidation rolls the session window forward (see
 * `AuthManager::extend_session`), so opening Keres regularly is enough to
 * never be asked to sign in again. An offline machine keeps its cached
 * entitlement and hears nothing about it.
 */
export function useAccountKeepAlive(): void {
  const status = useAuthStore((state) => state.status);
  const load = useAuthStore((state) => state.load);
  const refreshQuiet = useAuthStore((state) => state.refreshEntitlementsQuiet);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (!status?.signedIn) return;
    void refreshQuiet();
  }, [status?.signedIn, refreshQuiet]);
}
