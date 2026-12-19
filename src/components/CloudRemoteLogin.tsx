import { useEffect, useRef, useState } from "react";
import { Loader2, LogOut, Monitor, RefreshCw } from "lucide-react";

import type { CloudRemoteLogin } from "../types";
import { closeCloudRemoteLogin, getCloudRemoteLoginStatus } from "../services/cloud";
import { Button } from "./ui";

type ConnectionState = "connecting" | "reconnecting" | "connected" | "error";

function canvasHasPainted(canvas: HTMLCanvasElement | null): boolean {
  if (!canvas || canvas.width <= 0 || canvas.height <= 0) return false;
  try {
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return false;
    let nonBlack = 0;
    let sum = 0;
    let sumSq = 0;
    let samples = 0;
    for (let gy = 0; gy < 12; gy += 1) {
      for (let gx = 0; gx < 12; gx += 1) {
        const x = Math.min(canvas.width - 1, Math.floor(((gx + 0.5) / 12) * canvas.width));
        const y = Math.min(canvas.height - 1, Math.floor(((gy + 0.5) / 12) * canvas.height));
        const pixel = ctx.getImageData(x, y, 1, 1).data;
        const value = (pixel[0] + pixel[1] + pixel[2]) / 3;
        if (value > 8) nonBlack += 1;
        sum += value;
        sumSq += value * value;
        samples += 1;
      }
    }
    const mean = sum / Math.max(1, samples);
    const stddev = Math.sqrt(Math.max(0, sumSq / Math.max(1, samples) - mean * mean));
    return nonBlack / Math.max(1, samples) > 0.01 || stddev > 0.01;
  } catch {
    return false;
  }
}

const CONNECT_TIMEOUT_MS = 15_000;
const MAX_AUTO_RETRIES = 8;
const PHASE_STEPS = [
  { keys: ["booting", "queued", "waking"], label: "Preparing your Cloud browser" },
  { keys: ["bundle_installed", "bundle_downloaded", "core_ready"], label: "Loading your saved profile" },
  { keys: ["browser_starting", "task_queued"], label: "Starting the browser" },
  { keys: ["browser_ready", "vnc_starting"], label: "Preparing the screen" },
  { keys: ["ready", "connected"], label: "Almost ready" },
] as const;

function phaseStep(phase: string, connected: boolean): number {
  if (connected) return PHASE_STEPS.length;
  const index = PHASE_STEPS.findIndex((step) =>
    (step.keys as readonly string[]).includes(phase),
  );
  return index < 0 ? 0 : index;
}

async function closeCloudRemoteLoginWithRetry(sessionId: string): Promise<void> {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      await closeCloudRemoteLogin(sessionId);
      return;
    } catch {
      if (attempt < 2) {
        await new Promise((resolve) => window.setTimeout(resolve, 400));
      }
    }
  }
}

export function CloudRemoteLoginModal({
  login,
  onClose,
  onClosed,
}: {
  login: CloudRemoteLogin;
  onClose: () => void;
  onClosed?: (login: CloudRemoteLogin) => void;
}) {
  const screenRef = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<ConnectionState>("connecting");
  const [phase, setPhase] = useState("");
  const [error, setError] = useState("");
  const [saveInProgress, setSaveInProgress] = useState(false);
  const [closingMessage, setClosingMessage] = useState("");
  const [attempt, setAttempt] = useState(0);
  const autoRetries = useRef(0);
  const closing = useRef(false);
  const activeMount = useRef(true);

  const handleClose = async () => {
    if (closing.current) return;
    closing.current = true;
    setSaveInProgress(true);
    setClosingMessage("Saving your browser profile...");
    setError("");
    try {
      await closeCloudRemoteLoginWithRetry(login.sessionId);
      let saved = false;
      let failure = "";
      for (let attempt = 0; attempt < 100; attempt += 1) {
        const status = await getCloudRemoteLoginStatus(login.sessionId, login.token).catch(
          () => null,
        );
        if (status?.stateStatus === "saved") {
          saved = true;
          break;
        }
        if (status?.stateStatus === "failed") {
          failure = status.stateError || "Cloud could not save your browser profile.";
          break;
        }
        await new Promise((resolve) => window.setTimeout(resolve, 250));
      }
      if (!saved) {
        closing.current = false;
        setSaveInProgress(false);
        setState("error");
        setError(
          failure ||
            "Cloud did not confirm that your profile was saved. Try Quit again without losing this session.",
        );
        return;
      }
      onClose();
      if (onClosed) {
        void Promise.resolve(onClosed(login)).catch(() => undefined);
      }
    } catch (cause) {
      closing.current = false;
      setSaveInProgress(false);
      setState("error");
      setError(cause instanceof Error ? cause.message : "Could not save and quit.");
    }
  };

  useEffect(() => {
    if (state === "connected") return;
    let cancelled = false;
    let timer = 0;
    const poll = async () => {
      try {
        const status = await getCloudRemoteLoginStatus(login.sessionId, login.token);
        if (cancelled) return;
        setPhase(status.phase || "");
        if (status.phase === "failed") {
          setState("error");
          const detail =
            status.errorMessage || "The cloud browser could not start. Quit and try again.";
          setError(status.errorCode ? `${status.errorCode}: ${detail}` : detail);
          return;
        }
        if (status.state === "closed") {
          setState("error");
          setError("This cloud browser session was closed.");
          return;
        }
      } catch {
        // Keep the connection attempt alive; transient status errors are normal while booting.
      }
      if (!cancelled) timer = window.setTimeout(() => void poll(), 1200);
    };
    void poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [login.sessionId, login.token, state]);

  useEffect(() => {
    // Defer unmount-close by a tick so React StrictMode's dev-only
    // setup/cleanup/setup cycle cannot pre-set `closing` and disable Quit.
    activeMount.current = true;
    const sessionId = login.sessionId;
    return () => {
      activeMount.current = false;
      window.setTimeout(() => {
        if (!activeMount.current && !closing.current) {
          closing.current = true;
          void closeCloudRemoteLoginWithRetry(sessionId);
        }
      }, 0);
    };
  }, [login.sessionId]);

  useEffect(() => {
    const target = screenRef.current;
    const socketUrl = login.wsUrl || login.websocketUrl || "";
    if (!target) return;
    if (!socketUrl) {
      setState("error");
      setError("The cloud browser did not provide a connection URL.");
      return;
    }
    let disposed = false;
    let connected = false;
    let retryScheduled = false;
    let attemptTimer = 0;
    let retryTimer = 0;
    let renderTimer = 0;
    let slowRenderTimer = 0;
    let rfb: import("@novnc/novnc").RFBInstance | null = null;
    target.innerHTML = "";
    setState("connecting");
    setError("");

    const scheduleRetry = (finalMessage: string) => {
      if (disposed || retryScheduled || connected) return;
      retryScheduled = true;
      window.clearTimeout(attemptTimer);
      window.clearTimeout(renderTimer);
      window.clearTimeout(slowRenderTimer);
      if (autoRetries.current < MAX_AUTO_RETRIES) {
        autoRetries.current += 1;
        setState("reconnecting");
        setError("");
        retryTimer = window.setTimeout(() => {
          if (!disposed) setAttempt((value) => value + 1);
        }, 1_500);
        return;
      }
      setState("error");
      setError(finalMessage);
      try {
        rfb?.disconnect();
      } catch {
        // The socket may already be closed.
      }
    };

    void (async () => {
      try {
        const module = await import("@novnc/novnc");
        if (disposed) return;
        const Rfb = module.default;
        rfb = new Rfb(target, socketUrl, { credentials: { password: "" } });
        // Remote resolution matches the measured stage; clipping gives exact
        // 1:1 pixels and avoids scale-induced pointer mapping errors.
        rfb.scaleViewport = false;
        rfb.clipViewport = true;
        rfb.resizeSession = false;
        rfb.dragViewport = false;
        rfb.focusOnClick = true;
        rfb.viewOnly = false;
        attemptTimer = window.setTimeout(() => {
          scheduleRetry("The remote screen did not respond in time. Reconnect to try again.");
        }, CONNECT_TIMEOUT_MS);
        rfb.addEventListener("connect", () => {
          if (disposed) return;
          window.clearTimeout(attemptTimer);
          attemptTimer = 0;
          retryScheduled = false;
          const paintStarted = Date.now();
          window.clearTimeout(slowRenderTimer);
          slowRenderTimer = window.setTimeout(() => {
            if (!disposed && !connected) setState("reconnecting");
          }, 1_500);
          const checkPaint = () => {
            if (disposed || connected) return;
            const canvas = target.querySelector("canvas") as HTMLCanvasElement | null;
            if (canvasHasPainted(canvas)) {
              window.clearTimeout(slowRenderTimer);
              connected = true;
              retryScheduled = false;
              autoRetries.current = 0;
              setState("connected");
              return;
            }
            if (Date.now() - paintStarted > 20_000) {
              scheduleRetry("The remote screen did not finish rendering. Reconnect to continue.");
              return;
            }
            renderTimer = window.setTimeout(checkPaint, 120);
          };
          checkPaint();
        });
        rfb.addEventListener("disconnect", () => {
          if (disposed) return;
          window.clearTimeout(renderTimer);
          window.clearTimeout(slowRenderTimer);
          connected = false;
          // The runner can accept the tunnel before its VNC server is ready
          // during a cold boot. Retry with a bounded timeout instead of a dead screen.
          scheduleRetry("The cloud browser disconnected. Reconnect to continue.");
        });
        rfb.addEventListener("securityfailure", () => {
          if (disposed) return;
          setState("error");
          setError("The cloud browser could not negotiate a secure session.");
        });
        rfb.addEventListener("credentialsrequired", () => {
          if (disposed) return;
          setState("error");
          setError("The cloud browser asked for credentials. Reconnect to continue.");
        });
      } catch (cause) {
        if (disposed) return;
        setState("error");
        setError(cause instanceof Error ? cause.message : "Could not open the cloud browser.");
      }
    })();

    return () => {
      disposed = true;
      window.clearTimeout(attemptTimer);
      window.clearTimeout(retryTimer);
      window.clearTimeout(renderTimer);
      window.clearTimeout(slowRenderTimer);
      try {
        rfb?.disconnect();
      } catch {
        // The socket may already be closed.
      }
      target.innerHTML = "";
    };
  }, [login.sessionId, login.wsUrl, login.websocketUrl, attempt]);

  return (
    <div className="fixed inset-0 z-[100] flex h-screen w-screen flex-col bg-black">
      <div className="relative z-10 flex h-14 shrink-0 items-center justify-between border-b border-line bg-surface px-4">
        <div className="flex items-center gap-2 text-sm font-medium text-text">
          <Monitor className="h-4 w-4" /> Cloud browser
          {state === "connected" ? (
            <span className="rounded-full bg-success/15 px-2 py-0.5 text-[11px] text-success">
              Connected
            </span>
          ) : null}
        </div>
        <Button
          variant="ghost"
          size="sm"
          onClick={() => void handleClose()}
          disabled={saveInProgress}
          aria-label="Quit cloud browser"
        >
          <LogOut className="h-4 w-4" /> {saveInProgress ? "Saving..." : "Quit"}
        </Button>
      </div>
      <div
        className="cloud-vnc-stage relative min-h-0 flex-1 overflow-hidden bg-black"
        data-testid="cloud-vnc-stage"
      >
        <div ref={screenRef} className="h-full w-full" />
        {saveInProgress ? (
          <div className="absolute inset-0 z-30 flex flex-col items-center justify-center gap-3 bg-black/90 px-6 text-center text-white">
            <Loader2 className="h-5 w-5 animate-spin" />
            <p className="text-sm font-medium">{closingMessage}</p>
            <p className="max-w-sm text-xs text-white/60">
              Keep this window open. Keres is saving this profile so the next Cloud browser uses
              your latest logins and cookies.
            </p>
          </div>
        ) : state !== "connected" ? (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-black/80 px-6 text-center">
            {state === "connecting" ? (
              <>
                <Loader2 className="h-5 w-5 animate-spin text-brand-400" />
                <p className="text-sm text-white/80">
                  {phaseStep(phase, false) >= PHASE_STEPS.length - 1
                    ? "Finishing the connection."
                    : PHASE_STEPS[phaseStep(phase, false)]?.label + "."}
                </p>
                <ol className="mt-1 space-y-1 text-left text-xs text-white/60">
                  {PHASE_STEPS.map((step, index) => {
                    const current = phaseStep(phase, false);
                    const done = index < current;
                    const active = index === current;
                    return (
                      <li
                        key={step.label}
                        className={done ? "text-emerald-300" : active ? "text-white" : ""}
                      >
                        {done ? "✓" : active ? "•" : "○"} {step.label}
                      </li>
                    );
                  })}
                </ol>
                <p className="text-[11px] text-white/45">
                  Attempt {Math.min(autoRetries.current + 1, MAX_AUTO_RETRIES + 1)} - Cloud compute
                  stops automatically when you quit.
                </p>
              </>
            ) : state === "reconnecting" ? (
              <>
                <Loader2 className="h-5 w-5 animate-spin text-brand-400" />
                <p className="text-sm text-white/80">Reconnecting to your Cloud browser...</p>
                <p className="max-w-md text-xs text-white/55">
                  Waiting for the browser screen to finish rendering.
                </p>
              </>
            ) : (
              <>
                <p className="max-w-md text-sm text-white/80">{error}</p>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => {
                    autoRetries.current = 0;
                    setAttempt((value) => value + 1);
                  }}
                >
                  <RefreshCw size={13} /> Reconnect
                </Button>
              </>
            )}
          </div>
        ) : null}
      </div>
    </div>
  );
}
