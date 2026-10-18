import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useNavigate } from "react-router-dom";
import { GripVertical, Maximize2, Minimize2, Move, Play, Video, X } from "lucide-react";

import { HumanRecorder } from "./HumanRecorder";
import { Button } from "./ui";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useProfileStore } from "../stores/profileStore";
import { useRuntimeStore } from "../stores/runtimeStore";

export function FloatingHumanRecorder() {
  const { open, profileId, minimized, position, close, toggleMinimize, setPosition } =
    useHumanRecorderOverlay();
  const [dragging, setDragging] = useState(false);
  const [dragOffset, setDragOffset] = useState({ x: 0, y: 0 });
  const ref = useRef<HTMLDivElement | null>(null);
  const profiles = useProfileStore((s) => s.profiles);
  const runtimes = useRuntimeStore((s) => s.runtimes);

  // Resolve current profile & runtimes for the recorder
  const activeProfileId =
    profileId ?? profiles.find((p) => p.status === "RUNNING")?.id ?? profiles[0]?.id ?? null;
  const activeRuntimes = activeProfileId
    ? runtimes.filter((r) => {
        const prof = profiles.find((p) => p.id === activeProfileId);
        return prof?.runtimeId ? r.runtimeId === prof.runtimeId : false;
      })
    : runtimes;

  // Drag handlers — position is left/top; ignore clicks on controls inside header
  const handlePointerDown = (e: React.PointerEvent) => {
    const target = e.target as HTMLElement | null;
    if (target?.closest("button")) return;
    setDragging(true);
    setDragOffset({ x: e.clientX - position.x, y: e.clientY - position.y });
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: PointerEvent) => {
      const nx = Math.max(8, Math.min(window.innerWidth - 360, e.clientX - dragOffset.x));
      const ny = Math.max(8, Math.min(window.innerHeight - 120, e.clientY - dragOffset.y));
      setPosition({ x: nx, y: ny });
    };
    const onUp = () => setDragging(false);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [dragging, dragOffset, setPosition]);

  if (!open) return null;
  if (typeof document === "undefined") return null;

  const style: React.CSSProperties = {
    position: "fixed",
    left: position.x,
    top: position.y,
    zIndex: 40,
    width: minimized ? 320 : 480,
    maxHeight: minimized ? undefined : "min(85vh, 720px)",
  };

  return createPortal(
    <div ref={ref} style={style} data-testid="floating-human-recorder" className="flex flex-col">
      <div className="overflow-hidden rounded-2xl border border-line bg-surface shadow-2xl backdrop-blur">
        {/* Header — drag handle */}
        <div
          onPointerDown={handlePointerDown}
          className={`flex cursor-grab items-center gap-2 border-b border-line bg-surface2/60 px-3 py-2 select-none ${dragging ? "cursor-grabbing bg-surface2" : ""}`}
        >
          <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-brand-gradient text-white">
            <Video size={14} />
          </span>
          <div className="min-w-0 flex-1">
            <p className="text-xs font-semibold text-text">Workflow Recorder</p>
            <p className="truncate text-[11px] text-faint">
              {minimized
                ? "Minimized — drag to move"
                : "Drag to move anywhere • Works while browsing"}
            </p>
          </div>
          <span className="hidden sm:flex items-center gap-1 rounded-full border border-line bg-surface px-2 py-1 text-[11px] text-faint">
            <Move size={10} /> Drag
          </span>
          <button
            type="button"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={(e) => {
              e.stopPropagation();
              toggleMinimize();
            }}
            className="rounded-lg p-1.5 text-faint hover:bg-surface hover:text-text"
            aria-label={minimized ? "Expand" : "Minimize"}
          >
            {minimized ? <Maximize2 size={14} /> : <Minimize2 size={14} />}
          </button>
          <button
            type="button"
            onPointerDown={(e) => e.stopPropagation()}
            onClick={(e) => {
              e.stopPropagation();
              close();
            }}
            className="rounded-lg p-1.5 text-faint hover:bg-surface hover:text-danger"
            aria-label="Close recorder"
          >
            <X size={14} />
          </button>
        </div>

        {/* keep recorder mounted so steps/draft survive minimize — give extra bottom room so last steps are visible */}
        <div
          className={minimized ? "hidden" : "flex max-h-[68vh] flex-col overflow-y-auto p-4 pb-6"}
        >
          <FloatingRecorderBody
            profileId={activeProfileId}
            runtimes={activeRuntimes}
            onClose={close}
          />
        </div>
        {minimized ? (
          <div className="flex items-center gap-2 px-3 py-2">
            <span className="h-2 w-2 animate-pulse rounded-full bg-danger" />
            <span className="text-xs text-muted">
              Recorder minimized — click expand to continue
            </span>
            <Button size="sm" variant="ghost" onClick={toggleMinimize} className="ml-auto">
              <GripVertical size={12} /> Expand
            </Button>
          </div>
        ) : null}
      </div>
      {minimized ? null : (
        <p className="mt-2 text-center text-[11px] text-faint">
          Tip: Keep Keres beside your browser (split window) — the recorder captures clicks in the
          live browser page.
        </p>
      )}
    </div>,
    document.body,
  );
}

function FloatingRecorderBody({
  profileId,
  runtimes,
  onClose,
}: {
  profileId: string | null;
  runtimes: import("../types").RuntimeDescriptor[];
  onClose: () => void;
}) {
  const profiles = useProfileStore((s) => s.profiles);
  const launchProfile = useProfileStore((s) => s.launch);
  const launchBusyId = useProfileStore((s) => s.busyId);
  const navigate = useNavigate();
  const [chosenProfileId, setChosenProfileId] = useState<string | null>(profileId);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [pageId, setPageId] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const chosenProfile = profiles.find((p) => p.id === chosenProfileId) ?? null;
  // The overlay usually opens without a profile (Workflows / header entry):
  // settle on the sensible default — running first, else first profile —
  // without ever overriding an explicit user pick afterwards. A new
  // profileId prop (reopened for another profile) always wins.
  const userPickedRef = useRef(false);
  useEffect(() => {
    if (!userPickedRef.current && !chosenProfileId && profileId) {
      setChosenProfileId(profileId);
    }
  }, [chosenProfileId, profileId]);
  const pick = (id: string | null) => {
    userPickedRef.current = true;
    setChosenProfileId(id);
  };

  const prevChosenRef = useRef<string | null>(null);
  // Clear session when the chosen profile actually changes (not on every runtime heartbeat)
  useEffect(() => {
    if (prevChosenRef.current !== chosenProfileId) {
      setSessionId(null);
      setPageId(null);
      prevChosenRef.current = chosenProfileId;
    }
  }, [chosenProfileId]);

  useEffect(() => {
    if (!chosenProfileId) return;
    // Once the session + page are established, we are done loading. This must
    // run on every effect pass so `loading` can never get stuck true — a
    // cancelled init (deps changed mid-await) skips its own finally reset, and
    // this early-return is what clears it.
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
        const prof = profiles.find((p) => p.id === chosenProfileId);
        const runtimeId = prof?.runtimeId ?? runtimes[0]?.runtimeId ?? null;
        if (!runtimeId) {
          setLoading(false);
          return;
        }
        const sessions = await listSessions();
        if (cancelled) return;
        let sid = sessions.find((s) => s.runtimeId === runtimeId)?.sessionId ?? null;
        if (!sid) {
          const desc = await createSession({ runtimeId, owner: { type: "user", id: null } });
          sid = desc.sessionId;
        }
        if (cancelled || !sid) {
          setLoading(false);
          return;
        }
        const pages = await listPages(sid);
        if (cancelled) return;
        setSessionId(sid);
        if (pages.length > 0) setPageId(pages[0].pageId);
        else {
          const p = await createPage(sid);
          if (cancelled) return;
          setPageId(p.pageId);
        }
      } catch {
        // Runtime still starting — keep polling
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    void init();
    const id = window.setInterval(() => {
      if (!cancelled) void init();
    }, 2000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [chosenProfileId, runtimes, profiles, sessionId, pageId]);

  const runningProfiles = profiles.filter((p) => p.status === "RUNNING");

  return (
    <div className="space-y-3">
      {profiles.length === 0 ? (
        <div
          className="rounded-xl border border-line bg-surface2 px-3 py-2"
          data-testid="recorder-no-profiles"
        >
          <p className="text-xs font-medium text-text">No profiles yet</p>
          <p className="mt-1 text-xs text-muted">
            Recording needs a browser profile to capture clicks in.
          </p>
          <Button
            size="sm"
            className="mt-2"
            onClick={() => {
              onClose();
              navigate("/profiles?new=1");
            }}
            data-testid="recorder-create-profile"
          >
            Create a profile
          </Button>
        </div>
      ) : null}

      {profiles.length > 0 && !chosenProfileId ? (
        <div className="rounded-xl border border-line bg-surface2 px-3 py-2">
          <p className="text-xs font-medium text-text">Choose a profile to record</p>
          <select
            value={""}
            onChange={(e) => pick(e.target.value || null)}
            className="mt-2 w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm"
            aria-label="Choose a profile to record"
          >
            <option value="">Select a profile…</option>
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} — {p.status.toLowerCase()} {p.status === "RUNNING" ? "●" : ""}
              </option>
            ))}
          </select>
          {runningProfiles.length === 0 ? (
            <p className="mt-2 text-xs text-amber-700 dark:text-amber-300">
              Launch a profile first — recording captures real clicks in the live browser page.
            </p>
          ) : null}
        </div>
      ) : null}

      {chosenProfileId ? (
        <div className="flex items-center gap-2 text-xs">
          <span className="text-faint">Recording for</span>
          <select
            value={chosenProfileId}
            onChange={(e) => pick(e.target.value || null)}
            className="rounded-lg border border-line bg-surface px-2 py-1 text-xs font-medium"
            aria-label="Recording profile"
          >
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={() => pick(null)}
            className="ml-auto text-faint hover:text-text"
          >
            Change
          </button>
        </div>
      ) : null}

      {chosenProfileId && !chosenProfile?.runtimeId ? (
        <div className="flex flex-wrap items-center gap-2 rounded-lg border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-900 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
          <p className="min-w-0 flex-1">
            This profile is not running. Launch it, then use the browser normally.
          </p>
          <Button
            size="sm"
            variant="secondary"
            disabled={launchBusyId === chosenProfileId}
            onClick={() => void launchProfile(chosenProfileId)}
            data-testid="recorder-launch-profile"
          >
            <Play size={12} aria-hidden="true" />
            {launchBusyId === chosenProfileId ? "Launching…" : "Launch"}
          </Button>
        </div>
      ) : null}

      {loading ? (
        <p className="text-sm text-muted">Preparing recorder…</p>
      ) : chosenProfileId ? (
        <HumanRecorder
          profileId={chosenProfileId}
          sessionId={sessionId}
          pageId={pageId}
          onSaved={() => {
            // Keep open so user can see saved or replay, but toast is enough
          }}
          onClose={onClose}
        />
      ) : null}
    </div>
  );
}
