import { useCallback, useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import { Outlet, useNavigate } from "react-router-dom";
import { MobileLayout } from "../../components/MobileLayout";
import { ApiError, api, clearApiCache, readCache } from "../../lib/api";
import { ensurePushRegistration } from "../../lib/push";
import { SessionContext } from "../../lib/session";
import { WorkspaceProvider, useWorkspace } from "../../lib/workspace";
import type { SessionResponse } from "../../lib/types";

export function MobileShell() {
  const navigate = useNavigate();
  const cachedSession = readCache<SessionResponse>("/v1/pwa/session");
  const [session, setSession] = useState<SessionResponse | null>(cachedSession);
  const [loading, setLoading] = useState(!cachedSession);

  const refresh = useCallback(async () => {
    try {
      const next = await api.session();
      setSession(next);
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        clearApiCache();
        setSession(null);
        navigate("/mobile/signin", { replace: true });
      } else {
        const fallback = readCache<SessionResponse>("/v1/pwa/session");
        if (fallback) setSession(fallback);
      }
    }
  }, [navigate]);

  useEffect(() => {
    if (!session) return;
    void ensurePushRegistration();
  }, [session]);

  useEffect(() => {
    if (!("serviceWorker" in navigator)) return;
    const onMessage = (event: MessageEvent) => {
      if (event.data?.type === "PUSH_SUBSCRIPTION_CHANGED") void ensurePushRegistration();
    };
    navigator.serviceWorker.addEventListener("message", onMessage);
    return () => navigator.serviceWorker.removeEventListener("message", onMessage);
  }, []);

  useEffect(() => {
    void refresh().finally(() => setLoading(false));
    const online = () => void refresh();
    const visible = () => {
      if (document.visibilityState === "visible") void refresh();
    };
    window.addEventListener("online", online);
    window.addEventListener("focus", online);
    window.addEventListener("pageshow", online);
    document.addEventListener("visibilitychange", visible);
    return () => {
      window.removeEventListener("online", online);
      window.removeEventListener("focus", online);
      window.removeEventListener("pageshow", online);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [refresh]);

  if (loading) {
    return (
      <div className="mobile-root">
        <div style={{ display: "grid", placeItems: "center", minHeight: "100dvh" }}>
          <Loader2 className="spin" size={26} color="var(--brand)" />
        </div>
      </div>
    );
  }
  if (!session) {
    return (
      <div className="mobile-root">
        <div
          style={{
            display: "grid",
            placeItems: "center",
            minHeight: "100dvh",
            padding: 24,
            textAlign: "center",
          }}
        >
          <div>
            <p style={{ fontWeight: 700 }}>Sign in to Keres Remote</p>
            <button
              className="btn primary"
              style={{ marginTop: 12 }}
              onClick={() => navigate("/mobile/signin")}
            >
              Continue
            </button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <SessionContext.Provider
      value={{
        session,
        refresh,
        clear: () => {
          clearApiCache();
          setSession(null);
          navigate("/mobile/signin", { replace: true });
        },
      }}
    >
      <WorkspaceProvider>
        <MobileLayout>
          <WorkspaceOutlet />
        </MobileLayout>
      </WorkspaceProvider>
    </SessionContext.Provider>
  );
}

function WorkspaceOutlet() {
  const { current, loading } = useWorkspace();
  if (loading && !current) {
    return (
      <div className="list">
        <div className="skeleton" style={{ height: 150 }} />
      </div>
    );
  }
  return (
    <div key={current?.workspaceId ?? "none"}>
      <Outlet />
    </div>
  );
}
