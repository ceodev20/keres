import { useEffect, useState } from "react";

import { useProfileStore } from "../stores/profileStore";

/**
 * Resolves a live session + page for one profile. Shared by Task Studio capture
 * and the floating recorder so both use the same session lifecycle. Polls
 * while a runtime is still starting; never creates a second session for an
 * already-open runtime.
 */
export function useRecorderSession(profileId: string | null) {
  const profiles = useProfileStore((state) => state.profiles);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [pageId, setPageId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    setSessionId(null);
    setPageId(null);
  }, [profileId]);

  useEffect(() => {
    if (!profileId) return;
    if (sessionId && pageId) {
      setLoading(false);
      return;
    }
    let cancelled = false;
    async function init() {
      if (cancelled || (sessionId && pageId)) return;
      setLoading(true);
      try {
        const { listSessions, createSession, listPages, createPage } =
          await import("../services/session");
        if (cancelled) return;
        const prof = useProfileStore.getState().profiles.find((p) => p.id === profileId);
        const runtimeId = prof?.runtimeId ?? null;
        if (!runtimeId) return;
        const sessions = await listSessions();
        if (cancelled) return;
        let sid = sessions.find((session) => session.runtimeId === runtimeId)?.sessionId ?? null;
        if (!sid) {
          const created = await createSession({
            runtimeId,
            owner: { type: "user", id: null },
          });
          sid = created.sessionId;
        }
        if (!sid || cancelled) return;
        const pages = await listPages(sid);
        if (cancelled) return;
        setSessionId(sid);
        const visible =
          pages.find((page) => page.state === "ACTIVE") ??
          pages.find((page) => page.state === "READY") ??
          pages[0];
        if (visible) setPageId(visible.pageId);
        else {
          const page = await createPage(sid);
          if (!cancelled) setPageId(page.pageId);
        }
      } catch {
        // Runtime still starting - the interval retries.
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    void init();
    const timer = window.setInterval(() => {
      if (!cancelled) void init();
    }, 2000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [profileId, sessionId, pageId, profiles]);

  return { sessionId, pageId, loading };
}
