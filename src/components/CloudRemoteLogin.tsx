import { useEffect, useRef, useState } from "react";
import { Loader2, LogOut, Monitor, RefreshCw } from "lucide-react";

import type { CloudRemoteLogin } from "../types";
import {
  closeCloudRemoteLogin,
  getCloudRemoteLoginStatus,
  retryCloudRemoteLogin,
} from "../services/cloud";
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
const SAVE_CONFIRM_TIMEOUT_MS = 330_000;
const SAVE_CONFIRM_POLL_MS = 400;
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

async function closeCloudRemoteLoginWithRetry(sessionId: string, skipSave = false): Promise<void> {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      await closeCloudRemoteLogin(sessionId, skipSave);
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
  onStartNewSession,
}: {
  login: CloudRemoteLogin;
  onClose: () => void;
  onClosed?: (login: CloudRemoteLogin) => void;
  onStartNewSession?: (login: CloudRemoteLogin) => Promise<void> | void;
}) {
  const screenRef = useRef<HTMLDivElement>(null);
  const [state, setState] = useState<ConnectionState>("connecting");
  const [phase, setPhase] = useState("");
  const [selkiesReady, setSelkiesReady] = useState(false);
  const [selkiesFrameLoaded, setSelkiesFrameLoaded] = useState(false);
  const [error, setError] = useState("");
  const useSelkies = login.transport === "selkies";
  const [saveInProgress, setSaveInProgress] = useState(false);
  const [saveFailed, setSaveFailed] = useState(false);
  const [saveError, setSaveError] = useState("");
  const [saveRetryAvailable, setSaveRetryAvailable] = useState(true);
  const [saveProgress, setSaveProgress] = useState("");
  const [closingMessage, setClosingMessage] = useState("");
  const [attempt, setAttempt] = useState(0);
  const autoRetries = useRef(0);
  const closing = useRef(false);
  const activeMount = useRef(true);
  const browserDirtyRef = useRef(false);
  const browserHookReadyRef = useRef(false);

  useEffect(() => {
    browserDirtyRef.current = false;
    browserHookReadyRef.current = false;
    const onMessage = (event: MessageEvent) => {
      if (event.data?.type === "keres-browser-hook-ready") browserHookReadyRef.current = true;
      if (event.data?.type === "keres-browser-dirty") browserDirtyRef.current = true;
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, [login.sessionId]);

  const handleClose = async (retry = false) => {
    if (closing.current) return;
    closing.current = true;
    setSaveInProgress(true);
    setSaveFailed(false);
    setSaveError("");
    setSaveProgress("");
    setClosingMessage("Saving your browser profile...");
    setError("");
    try {
      if (retry) {
        await retryCloudRemoteLogin(login.sessionId, login.token);
      } else {
        await closeCloudRemoteLoginWithRetry(
          login.sessionId,
          !(browserHookReadyRef.current && browserDirtyRef.current),
        );
      }
      let saved = false;
      let failure = "";
      let retryAvailable = true;
      let lastProgress = "";
      const deadline = Date.now() + SAVE_CONFIRM_TIMEOUT_MS;
      while (Date.now() < deadline) {
        const status = await getCloudRemoteLoginStatus(login.sessionId, login.token).catch(
          () => null,
        );
        if (status?.saveProgress && status.saveProgress !== lastProgress) {
          lastProgress = status.saveProgress;
          setSaveProgress(status.saveProgress.replace(/_/g, " "));
        }
        if (status?.stateStatus === "saved") {
          saved = true;
          break;
        }
        if (status?.stateStatus === "failed") {
          failure = status.stateError || "Cloud could not save your browser profile.";
          retryAvailable = status.saveRetryAvailable !== false;
          break;
        }
        await new Promise((resolve) => window.setTimeout(resolve, SAVE_CONFIRM_POLL_MS));
      }
      if (!saved) {
        closing.current = false;
        const message =
          failure ||
          "Cloud did not confirm that your profile was saved. Try saving again.";
        setSaveRetryAvailable(retryAvailable);
        setSaveFailed(true);
        setSaveError(message);
        setError(message);
        return;
      }
      onClose();
      if (onClosed) {
        void Promise.resolve(onClosed(login)).catch(() => undefined);
      }
    } catch (cause) {
      closing.current = false;
      const code = (cause as { code?: string } | null)?.code;
      if (code === "CLOUD_SESSION_CLOSED" || code === "CLOUD_SESSION_EXPIRED") {
        onClose();
        return;
      }
      const message = cause instanceof Error ? cause.message : "Could not save and quit.";
      setSaveRetryAvailable(code !== "CLOUD_SESSION_SAVE_UNAVAILABLE");
      setSaveFailed(true);
      setSaveError(message);
      setError(message);
    }
  };

  useEffect(() => {
    setPhase("");
    setSelkiesReady(false);
    setSelkiesFrameLoaded(false);
    setSaveInProgress(false);
    setSaveFailed(false);
    setSaveError("");
    setSaveRetryAvailable(true);
    setSaveProgress("");
    setError("");
    setState("connecting");
  }, [login.sessionId]);

  useEffect(() => {
    if (useSelkies && selkiesFrameLoaded && phase === "connected") {
      setState("connected");
    }
  }, [phase, selkiesFrameLoaded, useSelkies]);

  useEffect(() => {
    if (
      !useSelkies ||
      !selkiesReady ||
      !selkiesFrameLoaded ||
      state === "connected" ||
      state === "error"
    ) {
      return;
    }
    const timer = window.setTimeout(() => {
      setError("The cloud browser stream did not connect. Start a new session.");
      setState("error");
    }, 20_000);
    return () => window.clearTimeout(timer);
  }, [selkiesFrameLoaded, selkiesReady, state, useSelkies]);

  useEffect(() => {
    if (state === "connected") return;
    let cancelled = false;
    let timer = 0;
    const poll = async () => {
      try {
        const status = await getCloudRemoteLoginStatus(login.sessionId, login.token);
        if (cancelled || closing.current) return;
        setPhase(status.phase || "");
        if (status.phase === "failed") {
          setState("error");
          const detail =
            status.errorMessage || "The cloud browser could not start. Quit and try again.";
          setError(status.errorCode ? `${status.errorCode}: ${detail}` : detail);
          return;
        }
        if (status.state === "closed" || status.state === "expired") {
          setState("error");
          setError(
            status.state === "expired"
              ? "This cloud browser session expired. Start a new session."
              : "This cloud browser session was closed.",
          );
          return;
        }
        if (status.streamAvailable === false) {
          setState("error");
          setError(status.streamErrorMessage || "The remote browser is not available.");
          return;
        }
        if (useSelkies && (status.phase === "ready" || status.phase === "connected")) {
          setSelkiesReady(true);
        }
        if (useSelkies && selkiesFrameLoaded && status.phase === "connected") {
          setState("connected");
        }
      } catch (cause) {
        const code = (cause as { code?: string } | null)?.code;
        if (code === "CLOUD_SESSION_EXPIRED") {
          setState("error");
          setError("This cloud browser session expired. Start a new session.");
          return;
        }
        // Keep the connection attempt alive; transient status errors are normal while booting.
      }
      if (!cancelled) timer = window.setTimeout(() => void poll(), 350);
    };
    void poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [login.sessionId, login.token, selkiesFrameLoaded, state, useSelkies]);

  useEffect(() => {
    if (state !== "connecting") return;
    const timer = window.setTimeout(() => {
      setState("error");
      setError("The cloud browser did not finish starting in time. Start a new session.");
    }, 250_000);
    return () => window.clearTimeout(timer);
  }, [state, login.sessionId]);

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
    if (useSelkies) return;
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
  }, [login.sessionId, login.wsUrl, login.websocketUrl, attempt, useSelkies]);

  return (
    <div className="fixed inset-0 z-[100] flex h-screen w-screen flex-col bg-black">
      <div className="relative z-10 flex h-14 shrink-0 items-center justify-between border-b border-line bg-surface px-4">
        <div className="flex items-center gap-2 text-sm font-medium text-text">
          <Monitor className="h-4 w-4" /> Cloud browser
          {!useSelkies && state === "connected" ? (
            <span className="rounded-full bg-success/15 px-2 py-0.5 text-[11px] text-success">
              Connected
            </span>
          ) : null}
        </div>
        <Button
          variant="ghost"
          size="sm"
          onClick={() => void handleClose(false)}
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
        {useSelkies ? (
          selkiesReady && !saveInProgress && !saveFailed ? (
            <iframe
              key={`${login.sessionId}:${attempt}`}
              title="Cloud browser"
              src={login.streamUrl || login.viewUrl}
              className="absolute inset-0 block h-full w-full border-0 bg-black"
              allow="clipboard-read; clipboard-write; fullscreen; autoplay; pointer-lock"
              onLoad={() => setSelkiesFrameLoaded(true)}
              onError={() => {
                setState("error");
                setError("The cloud browser stream could not be loaded. Start a new session.");
              }}
            />
          ) : null
        ) : (
          <div ref={screenRef} className="h-full w-full" />
        )}
        {saveInProgress || saveFailed ? (
          <div className="absolute inset-0 z-30 flex flex-col items-center justify-center gap-3 bg-black px-6 text-center text-white">
            {saveFailed ? (
              <>
                <p className="max-w-md text-sm text-white/85">{saveError || error}</p>
                {saveRetryAvailable ? (
                  <Button variant="secondary" size="sm" onClick={() => void handleClose(true)}>
                    <RefreshCw size={13} /> Try saving again
                  </Button>
                ) : (
                  <Button variant="secondary" size="sm" onClick={onClose}>
                    Close
                  </Button>
                )}
              </>
            ) : (
              <>
                <Loader2 className="h-5 w-5 animate-spin" />
                <p className="text-sm font-medium">{closingMessage}</p>
                {saveProgress ? (
                  <p className="text-xs text-white/60">Step: {saveProgress}</p>
                ) : null}
                <p className="max-w-sm text-xs text-white/60">
                  Keep this window open. Keres is saving this profile so the next Cloud browser uses
                  your latest logins and cookies.
                </p>
              </>
            )}
          </div>
        ) : state !== "connected" ? (
          <div className="pointer-events-auto absolute inset-0 flex flex-col items-center justify-center gap-3 bg-black/80 px-6 text-center">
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
                <div className="flex items-center gap-2">
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => {
                      autoRetries.current = 0;
                      if (onStartNewSession) {
                        void onStartNewSession(login);
                        return;
                      }
                      if (useSelkies) {
                        setError("");
                        setSelkiesFrameLoaded(false);
                        setSelkiesReady(false);
                        setState("connecting");
                      }
                      setAttempt((value) => value + 1);
                    }}
                  >
                    <RefreshCw size={13} /> Start new session
                  </Button>
                </div>
              </>
            )}
          </div>
        ) : null}
      </div>
    </div>
  );
}
