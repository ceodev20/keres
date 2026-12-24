import { useCallback, useEffect, useRef, useState } from "react";
import type { CSSProperties, PointerEvent as ReactPointerEvent } from "react";
import { Power, RefreshCw } from "lucide-react";
import { useSearchParams } from "react-router-dom";
import {
  CloudBrowserBar,
  type CloudKey,
  type CloudMacro,
  type CloudModifier,
} from "../../components/CloudBrowserBar";
import { api } from "../../lib/api";
import { classifyTouch, takeWheelSteps } from "../../lib/remoteGesture";
import type { RemoteLogin } from "../../lib/types";

type State = "starting" | "connecting" | "connected" | "reconnecting" | "error";
type KeyboardSource = "manual" | "auto" | "chrome";
type FocusViewport = { width: number; height: number };
type EditableRegion = { x: number; y: number; width: number; height: number };
type ControlResponse = {
  ok?: boolean;
  type?: string;
  requestId?: string;
  editable?: boolean;
  regions?: EditableRegion[];
  viewport?: FocusViewport;
  offsetX?: number;
  offsetY?: number;
  scrollX?: number;
  scrollY?: number;
  scrollWidth?: number;
  scrollHeight?: number;
  activeRegion?: EditableRegion | null;
  length?: number;
  collapsed?: boolean;
  url?: string;
  error?: string;
};
type PendingControl = {
  resolve: (value: ControlResponse) => void;
  timer: number;
};

const MAX_CLIPBOARD = 64_000;
const SESSION_KEY = "keres.cloud.remote.session";
const SELKIES_VIEWPORT =
  "width=device-width, initial-scale=1, viewport-fit=cover, interactive-widget=overlays-content";
const MOBILE_BROWSER_CHROME_HEIGHT = 48;
const CLOUD_START_PAGE = "http://127.0.0.1:6080/__keres/start";

function pwaSelkiesStreamUrl(url: string): string {
  try {
    const next = new URL(url);
    next.searchParams.set("keresTrackpad", "1");
    return next.toString();
  } catch {
    return url;
  }
}

function cloudBootTitle(phase: string): string {
  if (phase === "previous_save") return "Finishing previous save";
  if (phase === "browser_starting") return "Starting the browser";
  if (phase === "browser_ready" || phase === "vnc_starting") return "Preparing the screen";
  return "Preparing your Cloud browser";
}

function cloudBootNote(phase: string): string {
  if (phase === "previous_save") return "Your previous browser is still saving. Opening as soon as it finishes.";
  if (phase === "browser_starting") return "Opening your saved profile in the browser.";
  if (phase === "bundle_installed" || phase === "bundle_downloaded" || phase === "core_ready") {
    return "Loading your saved profile and sign-ins.";
  }
  return "Getting your saved profile ready.";
}
const IS_IOS =
  /iPad|iPhone|iPod/.test(navigator.userAgent) ||
  (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);

const KEY_SPEC: Record<CloudKey, { keysym: number; code: string }> = {
  Escape: { keysym: 0xff1b, code: "Escape" },
  Tab: { keysym: 0xff09, code: "Tab" },
  Enter: { keysym: 0xff0d, code: "Enter" },
  Backspace: { keysym: 0xff08, code: "Backspace" },
  ArrowLeft: { keysym: 0xff51, code: "ArrowLeft" },
  ArrowUp: { keysym: 0xff52, code: "ArrowUp" },
  ArrowDown: { keysym: 0xff53, code: "ArrowDown" },
  ArrowRight: { keysym: 0xff54, code: "ArrowRight" },
};

const MODIFIER_SPEC: Record<CloudModifier, { keysym: number; code: string }> = {
  ctrl: { keysym: 0xffe3, code: "ControlLeft" },
  shift: { keysym: 0xffe1, code: "ShiftLeft" },
  alt: { keysym: 0xffe9, code: "AltLeft" },
};

const MACROS: Record<CloudMacro, { keysym: number; code: string; mods: CloudModifier[] }> = {
  selectAll: { keysym: 0x61, code: "KeyA", mods: ["ctrl"] },
  cut: { keysym: 0x78, code: "KeyX", mods: ["ctrl"] },
  undo: { keysym: 0x7a, code: "KeyZ", mods: ["ctrl"] },
  find: { keysym: 0x66, code: "KeyF", mods: ["ctrl"] },
  reload: { keysym: 0x72, code: "KeyR", mods: ["ctrl"] },
  back: { keysym: 0xff51, code: "ArrowLeft", mods: ["alt"] },
  forward: { keysym: 0xff53, code: "ArrowRight", mods: ["alt"] },
};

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

const EMPTY_MODIFIERS: Record<CloudModifier, boolean> = {
  ctrl: false,
  shift: false,
  alt: false,
};

export function BrowserSession() {
  const [params] = useSearchParams();
  const machine = params.get("machine") ?? "";
  const profile = params.get("profile") ?? "";
  const initialUrl = params.get("url")?.trim() || "about:blank";
  const recoveryStartUrl = params.get("start")?.trim() || initialUrl;
  const pageOnly = params.get("mode") === "page";
  const rootRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const screenRef = useRef<HTMLDivElement>(null);
  const keyboardWantedRef = useRef(false);
  const keyboardSourceRef = useRef<KeyboardSource | null>(null);
  const controlSeqRef = useRef(0);
  const controlPendingRef = useRef(new Map<string, PendingControl>());
  const focusRegionsRef = useRef<EditableRegion[]>([]);
  const focusViewportRef = useRef<FocusViewport | null>(null);
  const focusOffsetRef = useRef({ x: 0, y: 0 });
  const scrollInfoRef = useRef({ x: 0, y: 0, width: 0, height: 0, viewWidth: 0, viewHeight: 0 });
  const sendWheelRef = useRef<(dx: number, dy: number, x: number, y: number) => void>(() => {});
  const lastPointerPointRef = useRef({ x: 0, y: 0 });
  const clipboardWaitersRef = useRef<Array<(text: string) => void>>([]);
  const railDragRef = useRef<{ axis: "x" | "y"; last: number; pointerId: number } | null>(null);
  const selectionDragRef = useRef<"start" | "end" | null>(null);
  const keyboardInputRef = useRef<HTMLTextAreaElement>(null);
  const controlRef = useRef<WebSocket | null>(null);
  const controlReadyRef = useRef(false);
  const rfbRef = useRef<import("@novnc/novnc").RFBInstance | null>(null);
  const loginRef = useRef<RemoteLogin | null>(null);
  const modifierRef = useRef<Record<CloudModifier, boolean>>({ ...EMPTY_MODIFIERS });
  const lastDesktopRef = useRef<{ width: number; height: number } | null>(null);
  const toastTimerRef = useRef(0);
  const pendingTextRef = useRef<string[]>([]);
  const flushPromiseRef = useRef<Promise<void> | null>(null);
  const lastKeyAtRef = useRef(0);
  const chromeTextRef = useRef("");
  const [login, setLogin] = useState<RemoteLogin | null>(null);
  const closingRef = useRef(false);
  const createSessionRef = useRef<Promise<RemoteLogin> | null>(null);
  const effectRunRef = useRef(0);
  const staleCloseRef = useRef<Promise<void>>(Promise.resolve());
  const [state, setState] = useState<State>("starting");
  const [phase, setPhase] = useState("");
  const [selkiesStreamUrl, setSelkiesStreamUrl] = useState("");
  const [selkiesReady, setSelkiesReady] = useState(false);
  const [selkiesFrameLoaded, setSelkiesFrameLoaded] = useState(false);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [closing, setClosing] = useState(false);
  const [closeFailed, setCloseFailed] = useState(false);
  const [closeError, setCloseError] = useState("");
  const [closeRetryAvailable, setCloseRetryAvailable] = useState(true);
  const [saveProgress, setSaveProgress] = useState("");
  const [closingMessage, setClosingMessage] = useState("");
  const [keyboardInset, setKeyboardInset] = useState(0);
  const [keyboardOpen, setKeyboardOpen] = useState(false);
  const [modifiers, setModifiers] = useState({ ...EMPTY_MODIFIERS });
  const [controlReady, setControlReady] = useState(false);
  const [online, setOnline] = useState(() => navigator.onLine);
  const [scrollInfo, setScrollInfo] = useState({
    x: 0,
    y: 0,
    width: 0,
    height: 0,
    viewWidth: 0,
    viewHeight: 0,
  });
  const [guideOpen, setGuideOpen] = useState(
    () => localStorage.getItem("keres.cloud.guide.v1") !== "1",
  );
  const [dontShowGuide, setDontShowGuide] = useState(false);
  const selectionBoxRef = useRef<{
    from: { x: number; y: number };
    to: { x: number; y: number };
  } | null>(null);
  const [selectionBox, setSelectionBoxState] = useState<{
    from: { x: number; y: number };
    to: { x: number; y: number };
  } | null>(null);
  const setSelectionBox = useCallback(
    (
      value: {
        from: { x: number; y: number };
        to: { x: number; y: number };
      } | null,
    ) => {
      selectionBoxRef.current = value;
      setSelectionBoxState(value);
    },
    [],
  );
  const remoteClipboardRef = useRef("");
  const [remoteClipboard, setRemoteClipboard] = useState("");
  const [clipboardOpen, setClipboardOpen] = useState(false);
  const [clipboardText, setClipboardText] = useState("");
  const [toast, setToast] = useState("");
  const browserDirtyRef = useRef(false);
  const browserHookReadyRef = useRef(false);

  useEffect(() => {
    const onMessage = (event: MessageEvent) => {
      if (event.data?.type === "keres-browser-hook-ready") browserHookReadyRef.current = true;
      if (event.data?.type === "keres-browser-dirty") browserDirtyRef.current = true;
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  }, []);

  useEffect(() => {
    browserDirtyRef.current = false;
    browserHookReadyRef.current = false;
  }, [login?.sessionId]);

  const showToast = useCallback((message: string) => {
    window.clearTimeout(toastTimerRef.current);
    setToast(message);
    toastTimerRef.current = window.setTimeout(() => setToast(""), 2200);
  }, []);

  useEffect(() => {
    if (selkiesStreamUrl && selkiesFrameLoaded && phase === "connected") {
      setState("connected");
    }
  }, [phase, selkiesFrameLoaded, selkiesStreamUrl]);

  useEffect(() => {
    if (
      !selkiesStreamUrl ||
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
  }, [selkiesFrameLoaded, selkiesReady, selkiesStreamUrl, state]);

  useEffect(() => {
    if (!selkiesStreamUrl) return;
    const meta = document.querySelector<HTMLMetaElement>('meta[name="viewport"]');
    const previousViewport = meta?.getAttribute("content") ?? null;
    meta?.setAttribute("content", SELKIES_VIEWPORT);
    const virtualKeyboard = (
      navigator as Navigator & {
        virtualKeyboard?: { overlaysContent?: boolean };
      }
    ).virtualKeyboard;
    const previousOverlays = virtualKeyboard?.overlaysContent;
    if (virtualKeyboard) virtualKeyboard.overlaysContent = true;
    return () => {
      if (meta && previousViewport !== null) meta.setAttribute("content", previousViewport);
      if (virtualKeyboard && previousOverlays !== undefined) {
        virtualKeyboard.overlaysContent = previousOverlays;
      }
    };
  }, [selkiesStreamUrl]);

  useEffect(() => {
    const viewport = window.visualViewport;
    let frame = 0;
    const update = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const height = viewport?.height ?? window.innerHeight;
        const top = viewport?.offsetTop ?? 0;
        const inset = Math.max(0, window.innerHeight - height - top);
        setKeyboardInset(inset);
        const root = rootRef.current;
        if (root) {
          root.style.setProperty("--vv-height", `${Math.round(height)}px`);
          root.style.setProperty("--vv-top", `${Math.round(top)}px`);
          root.style.setProperty("--keyboard-inset", `${Math.round(inset)}px`);
        }
        if (document.activeElement === keyboardInputRef.current) {
          setKeyboardOpen(true);
        }
      });
    };
    update();
    viewport?.addEventListener("resize", update);
    viewport?.addEventListener("scroll", update);
    window.addEventListener("resize", update);
    window.addEventListener("orientationchange", update);
    return () => {
      cancelAnimationFrame(frame);
      viewport?.removeEventListener("resize", update);
      viewport?.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
      window.removeEventListener("orientationchange", update);
    };
  }, []);

  useEffect(() => {
    const update = () => setOnline(navigator.onLine);
    window.addEventListener("online", update);
    window.addEventListener("offline", update);
    return () => {
      window.removeEventListener("online", update);
      window.removeEventListener("offline", update);
    };
  }, []);

  useEffect(() => {
    const stale = localStorage.getItem(SESSION_KEY);
    if (stale) {
      staleCloseRef.current = api
        .closeRemoteLogin(stale)
        .then(() => undefined)
        .catch(() => undefined);
      localStorage.removeItem(SESSION_KEY);
    }
    const closeOnPageHide = () => {
      const current = loginRef.current;
      if (!current) return;
      // Keep the id: if this best-effort beacon is lost, the next app open
      // closes the stale session before creating a new run.
      const body = new Blob([JSON.stringify({ token: current.token })], {
        type: "application/json",
      });
      const url = `/api/v1/cloud/remote-login/${encodeURIComponent(current.sessionId)}/close`;
      if (navigator.sendBeacon) {
        navigator.sendBeacon(url, body);
      } else {
        void fetch(url, { method: "POST", credentials: "same-origin", keepalive: true });
      }
    };
    window.addEventListener("pagehide", closeOnPageHide);
    window.addEventListener("beforeunload", closeOnPageHide);
    return () => {
      window.removeEventListener("pagehide", closeOnPageHide);
      window.removeEventListener("beforeunload", closeOnPageHide);
    };
  }, []);

  useEffect(() => {
    if (!login || state === "connected" || state === "error") return;
    let cancelled = false;
    let timer = 0;
    const poll = async () => {
      try {
        const status = await api.heartbeatRemoteLogin(login.sessionId, login.token);
        if (cancelled || closingRef.current) return;
        setPhase(status.phase ?? "");
        if (status.phase === "failed") {
          const detail =
            status.errorMessage || "The cloud browser could not start. Quit and try again.";
          setError(status.errorCode ? `${status.errorCode}: ${detail}` : detail);
          setState("error");
          return;
        }
        if (status.state === "closed" || status.state === "expired") {
          setError(
            status.state === "expired"
              ? "This cloud browser session expired. Start a new session."
              : "This cloud browser session was closed.",
          );
          setState("error");
          return;
        }
        if (status.streamAvailable === false) {
          setError(
            status.streamErrorMessage || "The remote browser is not available. Start a new session.",
          );
          setState("error");
          return;
        }
        if (
          selkiesStreamUrl &&
          (status.phase === "ready" || status.phase === "connected")
        ) {
          setSelkiesReady(true);
        }
      } catch (cause) {
        const code = (cause as { code?: string } | null)?.code;
        if (code === "CLOUD_SESSION_EXPIRED") {
          setError("This cloud browser session expired. Start a new session.");
          setState("error");
          return;
        }
        // Keep retrying transient status errors while booting.
      }
      if (!cancelled) timer = window.setTimeout(() => void poll(), 350);
    };
    void poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [login, selkiesStreamUrl, state]);

  useEffect(() => {
    if (!login || state === "connected" || state === "error") return;
    const timer = window.setTimeout(() => {
      setError(
        "The cloud browser did not finish starting in time. Start a new session.",
      );
      setState("error");
    }, 250_000);
    return () => window.clearTimeout(timer);
  }, [login, state]);

  useEffect(() => {
    if (!login) return;
    localStorage.setItem(SESSION_KEY, login.sessionId);
    const beat = () => {
      void api.heartbeatRemoteLogin(login.sessionId, login.token).catch(() => undefined);
    };
    beat();
    const timer = window.setInterval(beat, 25_000);
    const visibility = () => {
      if (document.visibilityState === "visible") beat();
    };
    const online = () => beat();
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("online", online);
    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("online", online);
    };
  }, [login]);

  useEffect(() => {
    return () => window.clearTimeout(toastTimerRef.current);
  }, []);

  const releaseModifiers = useCallback(() => {
    const rfb = rfbRef.current;
    const active = modifierRef.current;
    if (rfb) {
      for (const name of ["ctrl", "shift", "alt"] as CloudModifier[]) {
        if (!active[name]) continue;
        const spec = MODIFIER_SPEC[name];
        rfb.sendKey(spec.keysym, spec.code, false);
      }
    }
    modifierRef.current = { ...EMPTY_MODIFIERS };
    setModifiers({ ...EMPTY_MODIFIERS });
  }, []);

  useEffect(() => {
    if (!modifiers.ctrl && !modifiers.shift && !modifiers.alt) return;
    const watchdog = window.setTimeout(releaseModifiers, 4_000);
    return () => window.clearTimeout(watchdog);
  }, [modifiers, releaseModifiers]);

  useEffect(() => {
    if (!modifiers.ctrl && !modifiers.shift && !modifiers.alt) return;
    let timer = 0;
    const onKeyDown = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(releaseModifiers, 1_200);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [modifiers, releaseModifiers]);

  const toggleModifier = (name: CloudModifier) => {
    if (state !== "connected") return;
    const rfb = rfbRef.current;
    if (!rfb) return;
    const next = !modifierRef.current[name];
    const spec = MODIFIER_SPEC[name];
    rfb.sendKey(spec.keysym, spec.code, next);
    const updated = { ...modifierRef.current, [name]: next };
    modifierRef.current = updated;
    setModifiers(updated);
  };

  const sendKey = useCallback(
    (key: CloudKey) => {
      if (state !== "connected") return;
      const rfb = rfbRef.current;
      if (!rfb) return;
      const spec = KEY_SPEC[key];
      rfb.sendKey(spec.keysym, spec.code, true);
      rfb.sendKey(spec.keysym, spec.code, false);
      releaseModifiers();
    },
    [releaseModifiers, state],
  );
  const sendChord = useCallback(
    (keysym: number, code: string, mods: CloudModifier[]) => {
      if (state !== "connected") return;
      const rfb = rfbRef.current;
      if (!rfb) return;
      releaseModifiers();
      const ordered = (["ctrl", "shift", "alt"] as CloudModifier[]).filter((name) =>
        mods.includes(name),
      );
      for (const name of ordered) {
        const spec = MODIFIER_SPEC[name];
        rfb.sendKey(spec.keysym, spec.code, true);
      }
      rfb.sendKey(keysym, code, true);
      rfb.sendKey(keysym, code, false);
      for (const name of ordered.slice().reverse()) {
        const spec = MODIFIER_SPEC[name];
        rfb.sendKey(spec.keysym, spec.code, false);
      }
    },
    [releaseModifiers, state],
  );

  const applyDesktopScale = useCallback(() => {
    const rfb = rfbRef.current;
    const stage = stageRef.current;
    const canvas = screenRef.current?.querySelector("canvas");
    if (!rfb || !stage || !canvas || canvas.width <= 0 || canvas.height <= 0) return;
    lastDesktopRef.current = { width: canvas.width, height: canvas.height };
    rfb.scaleViewport =
      canvas.width > stage.clientWidth + 1 || canvas.height > stage.clientHeight + 1;
  }, []);

  const controlRequest = useCallback(
    (type: string, timeoutMs = 1_400, data: Record<string, unknown> = {}) => {
      const socket = controlRef.current;
      if (!controlReadyRef.current || !socket || socket.readyState !== WebSocket.OPEN) {
        return Promise.resolve(null);
      }
      const requestId = `req_${Date.now()}_${++controlSeqRef.current}`;
      return new Promise<ControlResponse | null>((resolve) => {
        const timer = window.setTimeout(() => {
          controlPendingRef.current.delete(requestId);
          resolve(null);
        }, timeoutMs);
        controlPendingRef.current.set(requestId, {
          resolve: (value) => {
            window.clearTimeout(timer);
            resolve(value);
          },
          timer,
        });
        try {
          socket.send(JSON.stringify({ type, requestId, ...data }));
        } catch {
          window.clearTimeout(timer);
          controlPendingRef.current.delete(requestId);
          resolve(null);
        }
      });
    },
    [],
  );

  const openKeyboardInput = useCallback((source: KeyboardSource) => {
    const input = keyboardInputRef.current;
    keyboardWantedRef.current = true;
    keyboardSourceRef.current = source;
    if (source === "chrome") chromeTextRef.current = "";
    input?.focus({ preventScroll: true });
    setKeyboardOpen(true);
  }, []);

  const closeKeyboardInput = useCallback(() => {
    keyboardWantedRef.current = false;
    keyboardSourceRef.current = null;
    chromeTextRef.current = "";
    keyboardInputRef.current?.blur();
    setKeyboardOpen(false);
  }, []);

  const normalizeTypedUrl = (raw: string) => {
    const value = raw.trim();
    if (!value || /\s/.test(value) || value.includes("://") || value.startsWith("#")) return null;
    if (/^(localhost|127\.0\.0\.1|\[::1\]|::1)/i.test(value)) return null;
    if (!/^[a-z0-9-]+(?:\.[a-z0-9-]+)+(?::\d+)?(?:\/.*)?$/i.test(value)) return null;
    return `https://${value}`;
  };

  const editableAt = useCallback((clientX: number, clientY: number) => {
    const target = screenRef.current?.querySelector("canvas");
    const regions = focusRegionsRef.current;
    if (!target || regions.length === 0) return false;
    const rect = target.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return false;
    const frameX = ((clientX - rect.left) * target.width) / rect.width;
    const frameY = ((clientY - rect.top) * target.height) / rect.height;
    const x = frameX - focusOffsetRef.current.x;
    const y = frameY - focusOffsetRef.current.y;
    return regions.some(
      (region) =>
        x >= region.x - 6 &&
        x <= region.x + region.width + 6 &&
        y >= region.y - 6 &&
        y <= region.y + region.height + 6,
    );
  }, []);

  const chromeAddressAt = useCallback((clientX: number, clientY: number) => {
    const target = screenRef.current?.querySelector("canvas");
    if (!target) return false;
    const rect = target.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return false;
    const offsetY = focusOffsetRef.current.y;
    const chromeLimit = offsetY >= 20 ? offsetY : target.height * 0.11;
    const frameY = ((clientY - rect.top) * target.height) / rect.height;
    if (frameY < chromeLimit * 0.25 || frameY > chromeLimit) return false;
    const frameX = ((clientX - rect.left) * target.width) / rect.width;
    return frameX > target.width * 0.08 && frameX < target.width * 0.94;
  }, []);

  const alignActiveField = useCallback((region: EditableRegion | null) => {
    if (!region || keyboardSourceRef.current !== "auto" || !keyboardWantedRef.current) return;
    const target = screenRef.current?.querySelector("canvas");
    if (!target) return;
    const rect = target.getBoundingClientRect();
    const bar = rootRef.current?.querySelector(".cloud-bar");
    if (!bar) return;
    const barTop = bar.getBoundingClientRect().top;
    const scaleY = rect.height / Math.max(1, target.height);
    const fieldTop = rect.top + (focusOffsetRef.current.y + region.y) * scaleY;
    const fieldBottom = fieldTop + region.height * scaleY;
    const visibleBottom = barTop - 14;
    let delta = 0;
    if (fieldBottom > visibleBottom) {
      delta = fieldBottom - visibleBottom + 22;
    } else if (fieldTop < focusOffsetRef.current.y + 8) {
      delta = -(focusOffsetRef.current.y + 8 - fieldTop);
    }
    if (Math.abs(delta) > 4) {
      sendWheelRef.current(0, delta, rect.left + rect.width / 2, rect.top + rect.height / 2);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    let timer = 0;
    let generation = 0;
    const deadline = Date.now() + 90_000;
    let Rfb: typeof import("@novnc/novnc").default | null = null;
    let urls: string[] = [];
    let resizeObserver: ResizeObserver | null = null;
    let controlTimer = 0;
    let renderTimer = 0;
    let slowRenderTimer = 0;
    let controlSocket: WebSocket | null = null;
    let hadConnected = false;
    let connected = false;
    let retryCount = 0;
    let failedConnects = 0;
    const runId = ++effectRunRef.current;
    const createSharedSession = () => {
      if (!createSessionRef.current) {
        const promise = api.remoteLogin(machine, profile, initialUrl, true, viewport());
        createSessionRef.current = promise;
        void promise.then(
          () => {
            if (createSessionRef.current === promise) createSessionRef.current = null;
          },
          () => {
            if (createSessionRef.current === promise) createSessionRef.current = null;
          },
        );
      }
      return createSessionRef.current;
    };
    const createSessionWithRetry = async () => {
      for (;;) {
        try {
          return await createSharedSession();
        } catch (err) {
          if ((err as { code?: string } | null)?.code !== "CLOUD_SAVE_IN_PROGRESS") throw err;
          setPhase("previous_save");
          createSessionRef.current = null;
          await new Promise((resolve) => window.setTimeout(resolve, 1000));
        }
      }
    };
    let needsRefresh = false;
    let refreshing = false;
    let offlineSince = 0;
    const pendingControls = controlPendingRef.current;

    const fail = (message: string) => {
      if (cancelled) return;
      setError(message);
      setState("error");
    };

    const openControl = (info: RemoteLogin) => {
      if (cancelled || !info.controlUrl) return;
      window.clearTimeout(controlTimer);
      controlSocket?.close();
      const socket = new WebSocket(info.controlUrl);
      controlSocket = socket;
      controlRef.current = socket;
      socket.addEventListener("open", () => {
        if (cancelled) {
          socket.close();
          return;
        }
        socket.send(
          JSON.stringify({
            type: "auth",
            sessionId: info.sessionId,
            token: info.token,
          }),
        );
      });
      socket.addEventListener("message", (event) => {
        if (cancelled || controlRef.current !== socket) return;
        let message: ControlResponse;
        try {
          message = JSON.parse(String(event.data)) as ControlResponse;
        } catch {
          return;
        }
        if (message.type === "auth") {
          if (message.ok) {
            controlReadyRef.current = true;
            setControlReady(true);
          }
          return;
        }
        if (!message.requestId) return;
        const pending = controlPendingRef.current.get(message.requestId);
        if (!pending) return;
        controlPendingRef.current.delete(message.requestId);
        pending.resolve(message);
      });
      socket.addEventListener("close", () => {
        controlReadyRef.current = false;
        setControlReady(false);
        for (const pending of controlPendingRef.current.values()) {
          window.clearTimeout(pending.timer);
        }
        controlPendingRef.current.clear();
        if (controlRef.current === socket) controlRef.current = null;
        if (!cancelled && !closingRef.current) {
          controlTimer = window.setTimeout(() => openControl(info), 400);
        }
      });
      socket.addEventListener("error", () => socket.close());
    };
    const viewport = () => {
      const dpr = Number.isFinite(window.devicePixelRatio) ? window.devicePixelRatio : 2.75;
      return {
        width: Math.max(
          320,
          Math.round(window.innerWidth || document.documentElement.clientWidth || 393),
        ),
        height: Math.max(
          360,
          Math.round(
            (window.innerHeight || document.documentElement.clientHeight || 840) -
              MOBILE_BROWSER_CHROME_HEIGHT,
          ),
        ),
        dpr: Math.max(1, Math.min(4, dpr)),
      };
    };

    const scheduleReconnect = () => {
      if (cancelled) return;
      window.clearTimeout(timer);
      if (!navigator.onLine) {
        setState("reconnecting");
        return;
      }
      retryCount += 1;
      failedConnects += 1;
      if (failedConnects >= 3 || (offlineSince > 0 && Date.now() - offlineSince > 240_000)) {
        needsRefresh = true;
      }
      const delay = Math.min(8_000, 800 * 2 ** Math.min(retryCount, 4));
      timer = window.setTimeout(() => connect("reconnect"), delay);
    };

    const connect = (mode: "initial" | "reconnect") => {
      if (needsRefresh) {
        void refreshSessionAndConnect(mode);
        return;
      }
      const myGeneration = ++generation;
      if (cancelled || !screenRef.current || !Rfb || urls.length === 0) return;
      if (mode === "initial" && Date.now() > deadline) {
        fail("The cloud browser did not become reachable. Try again.");
        return;
      }
      rfbRef.current?.disconnect();
      screenRef.current.innerHTML = "";
      const rfb = new Rfb(screenRef.current, urls[myGeneration % urls.length], {
        credentials: { password: "" },
      });
      rfb.scaleViewport = false;
      rfb.clipViewport = false;
      rfb.resizeSession = false;
      rfb.dragViewport = false;
      rfb.focusOnClick = false;
      rfb.viewOnly = false;
      rfbRef.current = rfb;
      let attemptTimer = 0;
      const retryAttempt = () => {
        window.clearTimeout(attemptTimer);
        attemptTimer = 0;
        if (cancelled || myGeneration !== generation || connected) return;
        timer = window.setTimeout(() => connect(hadConnected ? "reconnect" : "initial"), 1_200);
      };
      attemptTimer = window.setTimeout(() => {
        if (cancelled || myGeneration !== generation || connected) return;
        rfb.disconnect();
        retryAttempt();
      }, 12_000);
      setState(hadConnected ? "reconnecting" : "connecting");
      const onClipboard = (event: Event) => {
        if (cancelled || myGeneration !== generation) return;
        const text = (event as CustomEvent<{ text?: string }>).detail?.text ?? "";
        const value = text.slice(0, MAX_CLIPBOARD);
        remoteClipboardRef.current = value;
        setRemoteClipboard(value);
        const waiters = clipboardWaitersRef.current;
        clipboardWaitersRef.current = [];
        for (const waiter of waiters) waiter(value);
      };
      const onDesktopSize = (event: Event) => {
        if (cancelled || myGeneration !== generation) return;
        const detail = (event as CustomEvent<{ width?: number; height?: number }>).detail;
        const width = Number(detail?.width);
        const height = Number(detail?.height);
        if (width > 0 && height > 0) {
          lastDesktopRef.current = { width, height };
          applyDesktopScale();
        }
      };
      rfb.addEventListener("clipboard", onClipboard);
      rfb.addEventListener("desktopsize", onDesktopSize);
      if (stageRef.current) {
        resizeObserver?.disconnect();
        resizeObserver = new ResizeObserver(applyDesktopScale);
        resizeObserver.observe(stageRef.current);
      }
      rfb.addEventListener("connect", () => {
        if (cancelled || myGeneration !== generation) return;
        window.clearTimeout(attemptTimer);
        attemptTimer = 0;
        const paintStarted = Date.now();
        window.clearTimeout(slowRenderTimer);
        slowRenderTimer = window.setTimeout(() => {
          if (!cancelled && myGeneration === generation && !connected) {
            setState("reconnecting");
          }
        }, 1_500);
        const finishConnected = () => {
          window.clearTimeout(slowRenderTimer);
          connected = true;
          hadConnected = true;
          retryCount = 0;
          failedConnects = 0;
          needsRefresh = false;
          offlineSince = 0;
          setState("connected");
          applyDesktopScale();
          const keyboard = (
            rfb as unknown as {
              _keyboard?: {
                _target: EventTarget | null;
                ungrab: () => void;
                grab: () => void;
              };
            }
          )._keyboard;
          const input = keyboardInputRef.current;
          if (keyboard && input) {
            keyboard.ungrab();
            keyboard._target = input;
            keyboard.grab();
          }
        };
        const checkPaint = () => {
          if (cancelled || myGeneration !== generation || connected) return;
          const canvas = screenRef.current?.querySelector("canvas") as HTMLCanvasElement | null;
          if (canvasHasPainted(canvas)) {
            finishConnected();
            return;
          }
          if (Date.now() - paintStarted > 20_000) {
            window.clearTimeout(slowRenderTimer);
            try {
              rfb.disconnect();
            } catch {
              // Already disconnected.
            }
            return;
          }
          renderTimer = window.setTimeout(checkPaint, 120);
        };
        checkPaint();
      });
      rfb.addEventListener("disconnect", () => {
        if (cancelled || myGeneration !== generation) return;
        window.clearTimeout(attemptTimer);
        window.clearTimeout(renderTimer);
        window.clearTimeout(slowRenderTimer);
        attemptTimer = 0;
        connected = false;
        releaseModifiers();
        closeKeyboardInput();
        remoteClipboardRef.current = "";
        setRemoteClipboard("");
        if (hadConnected) {
          setState("reconnecting");
          scheduleReconnect();
          return;
        }
        if (Date.now() < deadline) {
          setState("connecting");
          timer = window.setTimeout(() => connect("initial"), 1_200);
        } else {
          fail("The cloud browser did not become reachable. Try again.");
        }
      });
      rfb.addEventListener("securityfailure", () => {
        if (cancelled || myGeneration !== generation) return;
        if (hadConnected) {
          setState("reconnecting");
          scheduleReconnect();
        } else {
          timer = window.setTimeout(() => connect("initial"), 1_200);
        }
      });
    };

    const refreshSessionAndConnect = async (mode: "initial" | "reconnect") => {
      if (cancelled || refreshing) return;
      refreshing = true;
      const previous = loginRef.current;
      try {
        if (previous) {
          loginRef.current = null;
          await api.closeRemoteLogin(previous.sessionId).catch(() => undefined);
        }
        const created = await createSessionWithRetry();
        if (cancelled) {
          if (effectRunRef.current === runId) {
            await api.closeRemoteLogin(created.sessionId).catch(() => undefined);
          }
          return;
        }
        loginRef.current = created;
        setLogin(created);
        openControl(created);
        const direct = created.wsUrl || created.websocketUrl || "";
        urls = [direct].filter(Boolean);
        if (urls.length === 0) throw new Error("The cloud browser did not provide a socket URL.");
        needsRefresh = false;
        failedConnects = 0;
        offlineSince = 0;
        connect(mode);
      } catch {
        if (!cancelled) scheduleReconnect();
      } finally {
        refreshing = false;
      }
    };
    const onOnline = () => {
      if (cancelled || connected || !hadConnected) return;
      window.clearTimeout(timer);
      if (offlineSince > 0 && Date.now() - offlineSince > 240_000) needsRefresh = true;
      retryCount = 0;
      connect("reconnect");
    };
    const onOffline = () => {
      if (cancelled) return;
      window.clearTimeout(timer);
      if (offlineSince === 0) offlineSince = Date.now();
      setState("reconnecting");
      rfbRef.current?.disconnect();
    };
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    const start = async () => {
      setState("starting");
      setPhase("");
      setSelkiesStreamUrl("");
      setSelkiesReady(false);
      setSelkiesFrameLoaded(false);
      setClosing(false);
      setCloseFailed(false);
      setCloseError("");
      setCloseRetryAvailable(true);
      setSaveProgress("");
      setError("");
      setLogin(null);
      remoteClipboardRef.current = "";
      setRemoteClipboard("");
      try {
        if (!machine || !profile) throw new Error("Choose a cloud browser first.");
        await staleCloseRef.current;
        const created = await createSessionWithRetry();
        if (cancelled) {
          if (effectRunRef.current === runId) {
            await api.closeRemoteLogin(created.sessionId).catch(() => undefined);
          }
          return;
        }
        loginRef.current = created;
        setLogin(created);
        openControl(created);
        if (created.transport === "selkies" && (created.streamUrl || created.viewUrl)) {
          setSelkiesStreamUrl(pwaSelkiesStreamUrl(created.streamUrl || created.viewUrl));
          setSelkiesReady(false);
          setSelkiesFrameLoaded(false);
          setState("connecting");
          return;
        }
        const module = await import("@novnc/novnc");
        Rfb = module.default;
        const direct = created.wsUrl || created.websocketUrl || "";
        urls = [direct].filter(Boolean);
        if (urls.length === 0) throw new Error("The cloud browser did not provide a socket URL.");
        connect("initial");
      } catch (err) {
        fail(err instanceof Error ? err.message : "Could not open the cloud browser.");
      }
    };

    void start();
    return () => {
      cancelled = true;
      generation += 1;
      window.clearTimeout(timer);
      window.clearTimeout(controlTimer);
      window.clearTimeout(renderTimer);
      window.clearTimeout(slowRenderTimer);
      window.removeEventListener("online", onOnline);
      window.removeEventListener("offline", onOffline);
      controlReadyRef.current = false;
      setControlReady(false);
      for (const pending of pendingControls.values()) {
        window.clearTimeout(pending.timer);
      }
      pendingControls.clear();
      controlSocket?.close();
      closeKeyboardInput();
      controlRef.current = null;
      resizeObserver?.disconnect();
      rfbRef.current?.disconnect();
      rfbRef.current = null;
      modifierRef.current = { ...EMPTY_MODIFIERS };
      const current = loginRef.current;
      loginRef.current = null;
      if (current) {
        void api
          .closeRemoteLogin(current.sessionId)
          .then(() => localStorage.removeItem(SESSION_KEY))
          .catch(() => undefined);
      }
    };
  }, [machine, profile, initialUrl, attempt, applyDesktopScale, releaseModifiers, closeKeyboardInput]);

  useEffect(() => {
    if (state !== "connected" || !controlReady) return;
    let cancelled = false;
    let running = false;
    const poll = async () => {
      if (running) return;
      running = true;
      const response = await controlRequest("regions").finally(() => {
        running = false;
      });
      if (cancelled || !response?.ok) return;
      if (Array.isArray(response.regions) && response.viewport) {
        focusRegionsRef.current = response.regions;
        focusViewportRef.current = response.viewport;
        focusOffsetRef.current = {
          x: Number(response.offsetX) || 0,
          y: Number(response.offsetY) || 0,
        };
        const next = {
          x: Number(response.scrollX) || 0,
          y: Number(response.scrollY) || 0,
          width: Number(response.scrollWidth) || 0,
          height: Number(response.scrollHeight) || 0,
          viewWidth: Number(response.viewport.width) || 0,
          viewHeight: Number(response.viewport.height) || 0,
        };
        scrollInfoRef.current = next;
        setScrollInfo(next);

      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 750);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [state, controlReady, controlRequest, closeKeyboardInput]);

  useEffect(() => {
    if (state !== "connected" || !keyboardOpen || keyboardSourceRef.current !== "auto") return;
    let cancelled = false;
    const align = async () => {
      const response = await controlRequest("focus", 1_400);
      if (cancelled || !response?.ok) return;
      if (response.activeRegion) alignActiveField(response.activeRegion);
    };
    const timers = [
      window.setTimeout(align, 180),
      window.setTimeout(align, 650),
      window.setTimeout(align, 1300),
    ];
    return () => {
      cancelled = true;
      for (const timer of timers) window.clearTimeout(timer);
    };
  }, [state, keyboardOpen, keyboardInset, controlReady, controlRequest, alignActiveField]);

  useEffect(() => {
    if (state !== "connected") return;
    const layer = stageRef.current;
    if (!layer) return;
    let active = false;
    let pointerId = -1;
    let start: { x: number; y: number; at: number } | null = null;
    let previous: { x: number; y: number; at: number } | null = null;
    let axis: "x" | "y" | null = null;
    let selecting = false;
    let wheelX = 0;
    let wheelY = 0;
    let pendingX = 0;
    let pendingY = 0;
    let frame = 0;
    let velocity = 0;
    let momentumFrame = 0;
    let momentumPoint = { x: 0, y: 0 };
    let holdTimer = 0;
    let remoteSelectionDown = false;
    const SCROLL_GAIN = 1.05;
    const AXIS_LOCK = 8;
    const HOLD_MS = 520;

    const canvas = () => screenRef.current?.querySelector("canvas");

    const localPoint = (x: number, y: number) => {
      const target = canvas();
      if (!target) return null;
      const rect = target.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return null;
      return {
        x: Math.max(0, Math.min(rect.width, x - rect.left)),
        y: Math.max(0, Math.min(rect.height, y - rect.top)),
      };
    };

    const sendWheel = (deltaX: number, deltaY: number, x: number, y: number) => {
      const target = canvas();
      if (!target) return;
      const stepsX = takeWheelSteps(deltaX + wheelX);
      const stepsY = takeWheelSteps(deltaY + wheelY);
      wheelX = stepsX.remainder;
      wheelY = stepsY.remainder;
      const count = Math.max(stepsX.steps.length, stepsY.steps.length);
      if (count === 0) return;
      const rect = target.getBoundingClientRect();
      const rfb = rfbRef.current as unknown as {
        _handleMouseButton?: (x: number, y: number, mask: number) => void;
      } | null;
      if (rfb?._handleMouseButton && rect.width > 0 && rect.height > 0) {
        const localX = Math.max(0, Math.min(rect.width, x - rect.left));
        const localY = Math.max(0, Math.min(rect.height, y - rect.top));
        for (let index = 0; index < count; index += 1) {
          const vertical = stepsY.steps[index] ?? 0;
          const horizontal = stepsX.steps[index] ?? 0;
          if (vertical !== 0) {
            const mask = vertical < 0 ? 1 << 3 : 1 << 4;
            rfb._handleMouseButton(localX, localY, mask);
            rfb._handleMouseButton(localX, localY, 0);
          }
          if (horizontal !== 0) {
            const mask = horizontal < 0 ? 1 << 5 : 1 << 6;
            rfb._handleMouseButton(localX, localY, mask);
            rfb._handleMouseButton(localX, localY, 0);
          }
        }
        return;
      }
      for (let index = 0; index < count; index += 1) {
        target.dispatchEvent(
          new WheelEvent("wheel", {
            bubbles: true,
            cancelable: true,
            clientX: x,
            clientY: y,
            deltaMode: 0,
            deltaX: stepsX.steps[index] ?? 0,
            deltaY: stepsY.steps[index] ?? 0,
          }),
        );
      }
    };
    sendWheelRef.current = sendWheel;

    const stopMomentum = () => {
      if (momentumFrame) cancelAnimationFrame(momentumFrame);
      momentumFrame = 0;
    };

    const startMomentum = () => {
      if (Math.abs(velocity) < 0.08) return;
      stopMomentum();
      let last = performance.now();
      const direction = axis;
      const tick = (now: number) => {
        const elapsed = Math.min(40, Math.max(1, now - last));
        last = now;
        velocity *= Math.pow(0.92, elapsed / 16);
        if (Math.abs(velocity) < 0.02) {
          momentumFrame = 0;
          return;
        }
        const delta = velocity * elapsed;
        sendWheel(
          direction === "x" ? delta : 0,
          direction === "y" ? delta : 0,
          momentumPoint.x,
          momentumPoint.y,
        );
        momentumFrame = requestAnimationFrame(tick);
      };
      momentumFrame = requestAnimationFrame(tick);
    };

    const tap = (x: number, y: number) => {
      const local = localPoint(x, y);
      const rfb = rfbRef.current as unknown as {
        _handleMouseButton?: (x: number, y: number, mask: number) => void;
      } | null;
      if (local && rfb?._handleMouseButton) {
        rfb._handleMouseButton(local.x, local.y, 1);
        rfb._handleMouseButton(local.x, local.y, 0);
        return;
      }
      const target = canvas();
      if (!target) return;
      target.dispatchEvent(
        new MouseEvent("mousemove", { bubbles: true, cancelable: true, clientX: x, clientY: y }),
      );
      target.dispatchEvent(
        new MouseEvent("mousedown", {
          bubbles: true,
          cancelable: true,
          clientX: x,
          clientY: y,
          button: 0,
          buttons: 1,
        }),
      );
      target.dispatchEvent(
        new MouseEvent("mouseup", {
          bubbles: true,
          cancelable: true,
          clientX: x,
          clientY: y,
          button: 0,
          buttons: 0,
        }),
      );
    };

    const flushScroll = () => {
      frame = 0;
      if (pendingX === 0 && pendingY === 0) return;
      sendWheel(pendingX, pendingY, momentumPoint.x, momentumPoint.y);
      pendingX = 0;
      pendingY = 0;
    };

    const queueScroll = (deltaX: number, deltaY: number) => {
      pendingX += deltaX;
      pendingY += deltaY;
      if (!frame) frame = requestAnimationFrame(flushScroll);
    };

    const selectionButton = (x: number, y: number, down: boolean) => {
      const local = localPoint(x, y);
      const rfb = rfbRef.current as unknown as {
        _handleMouseButton?: (x: number, y: number, mask: number) => void;
      } | null;
      if (local && rfb?._handleMouseButton) {
        rfb._handleMouseButton(local.x, local.y, down ? 1 : 0);
        remoteSelectionDown = down;
      }
    };

    const releaseSelectionButton = (x: number, y: number) => {
      if (!remoteSelectionDown) return;
      selectionButton(x, y, false);
      remoteSelectionDown = false;
    };

    const selectionMove = (x: number, y: number) => {
      const local = localPoint(x, y);
      const rfb = rfbRef.current as unknown as {
        _handleMouseMove?: (x: number, y: number) => void;
      } | null;
      if (local && rfb?._handleMouseMove) rfb._handleMouseMove(local.x, local.y);
    };

    const clearHold = () => {
      if (holdTimer) window.clearTimeout(holdTimer);
      holdTimer = 0;
    };

    const onDown = (event: PointerEvent) => {
      if (
        (event.target as Element | null)?.closest(
          ".session-scroll-rail, .selection-handle, .selection-menu",
        )
      ) {
        return;
      }
      if (!event.isPrimary || (event.pointerType === "mouse" && event.button !== 0)) return;
      event.preventDefault();
      stopMomentum();
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
      pendingX = 0;
      pendingY = 0;
      wheelX = 0;
      wheelY = 0;
      releaseSelectionButton(event.clientX, event.clientY);
      active = true;
      pointerId = event.pointerId;
      setSelectionBox(null);
      selecting = false;
      axis = null;
      velocity = 0;
      start = { x: event.clientX, y: event.clientY, at: Date.now() };
      previous = start;
      lastPointerPointRef.current = { x: event.clientX, y: event.clientY };
      momentumPoint = { x: event.clientX, y: event.clientY };
      try {
        layer.setPointerCapture(event.pointerId);
      } catch {
        // Pointer capture is best-effort on older mobile browsers.
      }
      clearHold();
      holdTimer = window.setTimeout(() => {
        if (!active || axis || !start) return;
        selecting = true;
        selectionButton(start.x, start.y, true);
      }, HOLD_MS);
    };

    const onMove = (event: PointerEvent) => {
      if (!active || event.pointerId !== pointerId || !start || !previous) return;
      event.preventDefault();
      const next = { x: event.clientX, y: event.clientY, at: Date.now() };
      if (selecting) {
        selectionMove(next.x, next.y);
        previous = next;
        return;
      }
      const dxTotal = next.x - start.x;
      const dyTotal = next.y - start.y;
      const distance = Math.hypot(dxTotal, dyTotal);
      if (distance > 3) clearHold();
      if (!axis) {
        if (distance < AXIS_LOCK) return;
        axis = Math.abs(dxTotal) >= Math.abs(dyTotal) ? "x" : "y";
        setSelectionBox(null);
        void controlRequest("clearSelection", 800);
      }
      const dt = Math.max(8, next.at - previous.at);
      const dx = previous.x - next.x;
      const dy = previous.y - next.y;
      const raw = axis === "x" ? dx : dy;
      velocity = velocity * 0.65 + (raw / dt) * 0.35;
      momentumPoint = next;
      previous = next;
      queueScroll(axis === "x" ? dx * SCROLL_GAIN : 0, axis === "y" ? dy * SCROLL_GAIN : 0);
    };

    const onUp = (event: PointerEvent) => {
      if (!active || event.pointerId !== pointerId) return;
      event.preventDefault();
      active = false;
      clearHold();
      try {
        layer.releasePointerCapture(event.pointerId);
      } catch {
        // The pointer may already have been released by the browser.
      }
      if (selecting) {
        releaseSelectionButton(event.clientX, event.clientY);
        selecting = false;
        setSelectionBox({
          from: start ? { x: start.x, y: start.y } : { x: event.clientX, y: event.clientY },
          to: { x: event.clientX, y: event.clientY },
        });
        start = null;
        previous = null;
        return;
      }
      if (start && !axis) {
        const end = { x: event.clientX, y: event.clientY, at: Date.now() };
        if (classifyTouch(start, end) === "tap") {
          setSelectionBox(null);
          const chrome = chromeAddressAt(end.x, end.y);
          const editable = !chrome && editableAt(end.x, end.y);
          const alreadyWanted = keyboardWantedRef.current && keyboardSourceRef.current !== null;
          tap(end.x, end.y);
          if (chrome) {
            openKeyboardInput("chrome");
            void controlRequest("key", 1_600, { key: "ctrl+l" });
          } else if (editable) {
            // Focus synchronously inside the touch/pointer gesture so mobile
            // browsers keep the virtual keyboard open without flicker.
            openKeyboardInput("auto");
          } else if (!alreadyWanted && !IS_IOS) {
            // If focus metadata was stale (for example just after a page
            // navigation), open once the remote focus confirms an editable.
            window.setTimeout(async () => {
              const focus = await controlRequest("focus");
              if (focus?.ok && focus.editable && !keyboardWantedRef.current) {
                openKeyboardInput("auto");
              }
            }, 180);
          }
        }
      } else {
        startMomentum();
      }
      start = null;
      previous = null;
      axis = null;
      wheelX = 0;
      wheelY = 0;
    };

    const onCancel = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      releaseSelectionButton(event.clientX, event.clientY);
      selecting = false;
      active = false;
      clearHold();
      stopMomentum();
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
      pendingX = 0;
      pendingY = 0;
      start = null;
      previous = null;
      axis = null;
    };

    const onLostPointerCapture = (event: PointerEvent) => {
      if (event.pointerId !== pointerId) return;
      releaseSelectionButton(event.clientX, event.clientY);
      active = false;
      clearHold();
    };

    const onContextMenu = (event: MouseEvent) => {
      event.preventDefault();
    };
    const onDragStart = (event: DragEvent) => event.preventDefault();
    layer.addEventListener("pointerdown", onDown);
    layer.addEventListener("pointermove", onMove);
    layer.addEventListener("pointerup", onUp);
    layer.addEventListener("pointercancel", onCancel);
    layer.addEventListener("lostpointercapture", onLostPointerCapture);
    layer.addEventListener("contextmenu", onContextMenu);
    layer.addEventListener("dragstart", onDragStart);
    
    
    
    
    return () => {
      layer.removeEventListener("pointerdown", onDown);
      layer.removeEventListener("pointermove", onMove);
      layer.removeEventListener("pointerup", onUp);
      layer.removeEventListener("pointercancel", onCancel);
      layer.removeEventListener("lostpointercapture", onLostPointerCapture);
      layer.removeEventListener("contextmenu", onContextMenu);
      layer.removeEventListener("dragstart", onDragStart);
      clearHold();
      releaseSelectionButton(lastPointerPointRef.current.x, lastPointerPointRef.current.y);
      stopMomentum();
      if (frame) cancelAnimationFrame(frame);
    };
  }, [
    state,
    controlRequest,
    editableAt,
    chromeAddressAt,
    openKeyboardInput,
    closeKeyboardInput,
    setSelectionBox,
  ]);
  const pushClipboard = useCallback(
    (text: string, paste: boolean) => {
      if (state !== "connected") return;
      const rfb = rfbRef.current;
      if (!rfb) return;
      const value = text.slice(0, MAX_CLIPBOARD);
      rfb.clipboardPasteFrom(value);
      if (paste) {
        window.setTimeout(() => sendChord(0x76, "KeyV", ["ctrl"]), 220);
      }
    },
    [sendChord, state],
  );

  const pasteFromPhone = async () => {
    if (state !== "connected") return;
    try {
      const text = await navigator.clipboard.readText();
      if (!text) {
        showToast("Your clipboard is empty.");
        return;
      }
      setClipboardText(text.slice(0, MAX_CLIPBOARD));
      pushClipboard(text, true);
      showToast("Pasted into the cloud browser.");
    } catch {
      setClipboardText(remoteClipboard);
      setClipboardOpen(true);
    }
  };

  const writeToPhone = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      showToast("Copied to your phone.");
    } catch {
      setClipboardText(text);
      setClipboardOpen(true);
      showToast("Copy it manually from this sheet.");
    }
  };

  const waitForRemoteClipboard = (timeoutMs = 1_600) =>
    new Promise<string>((resolve) => {
      if (remoteClipboardRef.current) {
        resolve(remoteClipboardRef.current);
        return;
      }
      const timer = window.setTimeout(() => resolve(remoteClipboardRef.current), timeoutMs);
      clipboardWaitersRef.current.push((text) => {
        window.clearTimeout(timer);
        resolve(text);
      });
    });

  const copyFromBrowser = async () => {
    if (state !== "connected") return;
    const response = await controlRequest("key", 1_600, { key: "ctrl+c" });
    if (!response?.ok) sendChord(0x63, "KeyC", ["ctrl"]);
    const text = await waitForRemoteClipboard();
    if (!text) {
      showToast("Select text in the page, then tap Copy.");
      return;
    }
    await writeToPhone(text);
  };

  const flushQueue = useCallback(() => {
    if (flushPromiseRef.current) return flushPromiseRef.current;
    const task = (async () => {
      const rfb = rfbRef.current;
      while (pendingTextRef.current.length > 0 && rfb) {
        const text = pendingTextRef.current.join("");
        pendingTextRef.current = [];
        if (!text) continue;
        rfb.clipboardPasteFrom(text);
        await new Promise((resolve) => window.setTimeout(resolve, 90));
        sendChord(0x76, "KeyV", ["ctrl"]);
        await new Promise((resolve) => window.setTimeout(resolve, 90));
      }
    })();
    flushPromiseRef.current = task.finally(() => {
      flushPromiseRef.current = null;
    });
    return flushPromiseRef.current;
  }, [sendChord]);

  const sendUnicode = useCallback(
    (text: string) => {
      if (state !== "connected") return;
      if (keyboardSourceRef.current === "chrome") chromeTextRef.current += text;
      pendingTextRef.current.push(text);
      void flushQueue();
    },
    [flushQueue, state],
  );

  const flushThenKey = useCallback(
    (key: "Backspace" | "Enter") => {
      void flushQueue().then(() => sendKey(key));
    },
    [flushQueue, sendKey],
  );

  const submitChromeEnter = () => {
    const normalized = normalizeTypedUrl(chromeTextRef.current);
    chromeTextRef.current = "";
    if (!normalized) {
      flushThenKey("Enter");
      return;
    }
    void flushQueue().then(() => {
      pushClipboard(normalized, false);
      window.setTimeout(() => sendChord(0x76, "KeyV", ["ctrl"]), 80);
      window.setTimeout(() => sendKey("Enter"), 220);
    });
  };

  const toggleKeyboard = () => {
    if (state !== "connected") return;
    if (keyboardOpen) closeKeyboardInput();
    else openKeyboardInput("manual");
  };

  const runMacro = (macro: CloudMacro) => {
    if (state !== "connected") return;
    const run = async () => {
      if (macro === "selectAll") {
        const response = await controlRequest("selectAll", 2_500);
        if (response?.ok && Number(response.length) > 0) {
          setSelectionBox(null);
          return;
        }
      }
      const spec = MACROS[macro];
      const chord: Record<CloudMacro, string> = {
        selectAll: "ctrl+a",
        cut: "ctrl+x",
        undo: "ctrl+z",
        find: "ctrl+f",
        reload: "ctrl+r",
        back: "alt+Left",
        forward: "alt+Right",
      };
      const response = await controlRequest("key", 1_600, { key: chord[macro] });
      if (!response?.ok) sendChord(spec.keysym, spec.code, spec.mods);
    };
    void run();
  };

  const sendToolbarKey = (key: CloudKey) => {
    if (state !== "connected") return;
    const run = async () => {
      const response = await controlRequest("key", 1_600, { key });
      if (!response?.ok) sendKey(key);
    };
    void run();
  };

  const scrollRailStart = (axis: "x" | "y") => (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    railDragRef.current = {
      axis,
      last: axis === "x" ? event.clientX : event.clientY,
      pointerId: event.pointerId,
    };
  };

  const scrollRailMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = railDragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    event.preventDefault();
    const current = drag.axis === "x" ? event.clientX : event.clientY;
    const delta = current - drag.last;
    drag.last = current;
    const target = screenRef.current?.querySelector("canvas");
    if (!target || delta === 0) return;
    const rect = target.getBoundingClientRect();
    sendWheelRef.current(
      drag.axis === "x" ? delta * 1.8 : 0,
      drag.axis === "y" ? delta * 1.8 : 0,
      rect.left + rect.width / 2,
      rect.top + rect.height / 2,
    );
    setScrollInfo((current) => {
      if (drag.axis === "y") {
        const max = Math.max(0, current.height - current.viewHeight);
        return { ...current, y: Math.max(0, Math.min(max, current.y + delta * 2)) };
      }
      const max = Math.max(0, current.width - current.viewWidth);
      return { ...current, x: Math.max(0, Math.min(max, current.x + delta * 2)) };
    });
  };

  const scrollRailEnd = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (railDragRef.current?.pointerId === event.pointerId) {
      try {
        event.currentTarget.releasePointerCapture(event.pointerId);
      } catch {
        // The browser may already have released capture.
      }
      railDragRef.current = null;
    }
  };

  const canvasLocal = (x: number, y: number) => {
    const target = screenRef.current?.querySelector("canvas");
    if (!target) return null;
    const rect = target.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return null;
    return {
      x: Math.max(0, Math.min(rect.width, x - rect.left)),
      y: Math.max(0, Math.min(rect.height, y - rect.top)),
    };
  };

  const selectBetween = (from: { x: number; y: number }, to: { x: number; y: number }) => {
    const start = canvasLocal(from.x, from.y);
    const end = canvasLocal(to.x, to.y);
    const rfb = rfbRef.current as unknown as {
      _handleMouseButton?: (x: number, y: number, mask: number) => void;
      _handleMouseMove?: (x: number, y: number) => void;
    } | null;
    if (!start || !end || !rfb?._handleMouseButton) return;
    rfb._handleMouseButton(start.x, start.y, 1);
    if (rfb._handleMouseMove) {
      for (let index = 1; index <= 8; index += 1) {
        const ratio = index / 8;
        rfb._handleMouseMove(
          start.x + (end.x - start.x) * ratio,
          start.y + (end.y - start.y) * ratio,
        );
      }
    }
    rfb._handleMouseButton(end.x, end.y, 0);
  };

  const startSelectionHandle =
    (which: "start" | "end") => (event: ReactPointerEvent<HTMLDivElement>) => {
      event.preventDefault();
      event.stopPropagation();
      selectionDragRef.current = which;
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        // Pointer capture is best-effort.
      }
    };

  const moveSelectionHandle = (event: ReactPointerEvent<HTMLDivElement>) => {
    const which = selectionDragRef.current;
    if (!which) return;
    event.preventDefault();
    event.stopPropagation();
    const next = { x: event.clientX, y: event.clientY };
    const current = selectionBoxRef.current;
    if (current) setSelectionBox({ ...current, [which]: next });
  };

  const endSelectionHandle = (event: ReactPointerEvent<HTMLDivElement>) => {
    const which = selectionDragRef.current;
    if (!which) return;
    event.preventDefault();
    event.stopPropagation();
    selectionDragRef.current = null;
    const box = selectionBox;
    if (!box) return;
    const anchor = which === "start" ? box.to : box.from;
    const point = { x: event.clientX, y: event.clientY };
    selectBetween(anchor, point);
  };

  const dismissGuide = () => {
    if (dontShowGuide) localStorage.setItem("keres.cloud.guide.v1", "1");
    setGuideOpen(false);
  };

  const close = async (retry = false) => {
    if (closingRef.current) return;
    closingRef.current = true;
    const current = loginRef.current;
    if (!current) {
      localStorage.removeItem(SESSION_KEY);
      window.location.replace("/mobile/cloud");
      return;
    }
    const skipSave = !(browserHookReadyRef.current && browserDirtyRef.current);
    setClosing(true);
    setCloseFailed(false);
    setCloseError("");
    setClosingMessage("Saving your browser profile...");
    setError("");
    controlRef.current?.close();
    controlRef.current = null;
    const leaveClosedSession = () => {
      loginRef.current = null;
      localStorage.removeItem(SESSION_KEY);
      window.location.replace("/mobile/cloud");
    };
    try {
      if (retry) {
        await api.retryRemoteLoginSave(current.sessionId, current.token);
      } else {
        await api.closeRemoteLogin(current.sessionId, skipSave);
      }
      let saved = false;
      let failure = "";
      let retryAvailable = true;
      let lastProgress = "";
      const deadline = Date.now() + 330_000;
      while (Date.now() < deadline) {
        const status = await api
          .heartbeatRemoteLogin(current.sessionId, current.token)
          .catch(() => null);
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
        await new Promise((resolve) => window.setTimeout(resolve, 400));
      }
      if (!saved) {
        closingRef.current = false;
        const message =
          failure ||
          "Cloud did not confirm that your profile was saved. Try saving again.";
        setCloseRetryAvailable(retryAvailable);
        setCloseFailed(true);
        setCloseError(message);
        setError(message);
        return;
      }
      leaveClosedSession();
    } catch (cause) {
      closingRef.current = false;
      const code = (cause as { code?: string } | null)?.code;
      if (code === "CLOUD_SESSION_CLOSED" || code === "CLOUD_SESSION_EXPIRED") {
        leaveClosedSession();
        return;
      }
      const message = cause instanceof Error ? cause.message : "Could not save and quit.";
      const unavailable = code === "CLOUD_SESSION_SAVE_UNAVAILABLE";
      setCloseRetryAvailable(!unavailable);
      setCloseFailed(true);
      setCloseError(message);
      setError(message);
    }
  };

  const openCloudStartPage = async () => {
    if (!controlReady) return;
    const target = /^https?:\/\//i.test(recoveryStartUrl.trim())
      ? recoveryStartUrl.trim()
      : CLOUD_START_PAGE;
    const response = await controlRequest("navigate", 3_500, { url: target });
    if (!response?.ok) {
      showToast(response?.error || "Could not open the start page.");
    }
  };

  const screenStyle = { "--keyboard-inset": `${keyboardInset}px` } as CSSProperties;
  const verticalScrollable = scrollInfo.height > scrollInfo.viewHeight + 2;
  const horizontalScrollable = scrollInfo.width > scrollInfo.viewWidth + 2;
  const verticalThumbHeight = verticalScrollable
    ? Math.max(8, (scrollInfo.viewHeight / scrollInfo.height) * 100)
    : 100;
  const horizontalThumbWidth = horizontalScrollable
    ? Math.max(8, (scrollInfo.viewWidth / scrollInfo.width) * 100)
    : 100;
  const verticalThumbTop = verticalScrollable
    ? (scrollInfo.y / Math.max(1, scrollInfo.height - scrollInfo.viewHeight)) *
      (100 - verticalThumbHeight)
    : 0;
  const horizontalThumbLeft = horizontalScrollable
    ? (scrollInfo.x / Math.max(1, scrollInfo.width - scrollInfo.viewWidth)) *
      (100 - horizontalThumbWidth)
    : 0;

  if (selkiesStreamUrl) {
    return (
      <div className="session-screen selkies-session">
        <header className="selkies-chrome selkies-page-chrome">
          {pageOnly ? (
            <>
              <button
                type="button"
                className="selkies-page-btn"
                disabled={!controlReady || state !== "connected"}
                onClick={() => void openCloudStartPage()}
              >
                Start page
              </button>
              <span className="selkies-page-title">Fix this page</span>
            </>
          ) : (
            <span className="selkies-page-title">Cloud browser</span>
          )}
          <button
            type="button"
            className="selkies-page-btn primary"
            disabled={closing}
            onClick={() => void close()}
          >
            {closing ? "Closing..." : "Save & close"}
          </button>
        </header>
        <div className="selkies-stage">
          {selkiesReady && state !== "error" && !closing ? (
            <iframe
              src={selkiesStreamUrl}
              title="Cloud browser"
              className="selkies-frame"
              allow="clipboard-read; clipboard-write; fullscreen; autoplay"
              onLoad={() => setSelkiesFrameLoaded(true)}
              onError={() => {
                setError("The cloud browser stream could not be loaded. Start a new session.");
                setState("error");
              }}
            />
          ) : closing ? null : state === "error" ? (
            <div className="session-overlay" role="alert">
              <div>
                <p style={{ fontWeight: 700 }}>Could not connect</p>
                <p style={{ marginTop: 6, color: "rgba(255,255,255,.7)", fontSize: 12 }}>{error}</p>
                <div className="inline" style={{ justifyContent: "center", marginTop: 14 }}>
                  <button className="btn ghost sm" onClick={() => setAttempt((value) => value + 1)}>
                    <RefreshCw size={13} /> Start new session
                  </button>
                  <button className="btn ghost sm" onClick={() => void close()}>
                    <Power size={13} /> Quit
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <div className="session-overlay" role="status" aria-live="polite">
              <div>
                <div className="spinner" />
                <p style={{ fontWeight: 700 }}>{cloudBootTitle(phase)}</p>
                <p style={{ marginTop: 6, color: "rgba(255,255,255,.7)", fontSize: 12 }}>
                  {cloudBootNote(phase)}
                </p>
              </div>
            </div>
          )}
        </div>
        {closing ? (
          <div className="session-saving-overlay" role="status" aria-live="polite">
            {closeFailed ? (
              <>
                <p role="alert">{closeError}</p>
                <div className="inline" style={{ justifyContent: "center", marginTop: 8 }}>
                  {closeRetryAvailable ? (
                    <button className="btn ghost sm" onClick={() => void close(true)}>
                      <RefreshCw size={13} /> Try saving again
                    </button>
                  ) : (
                    <button
                      className="btn ghost sm"
                      onClick={() => {
                        setClosing(false);
                        setCloseFailed(false);
                        setSaveProgress("");
                        setAttempt((value) => value + 1);
                      }}
                    >
                      <RefreshCw size={13} /> Start new session
                    </button>
                  )}
                </div>
              </>
            ) : (
              <>
                <div className="spinner" />
                <p>{closingMessage}</p>
                {saveProgress ? (
                  <p className="session-saving-note">Step: {saveProgress}</p>
                ) : null}
                <p className="session-saving-note">
                  Keep this screen open. The next launch will use this saved profile.
                </p>
              </>
            )}
          </div>
        ) : null}
        {toast ? (
          <div className="session-toast" role="status">
            {toast}
          </div>
        ) : null}
      </div>
    );
  }

  return (
    <div
      className={`session-screen ${keyboardOpen ? "keyboard-open" : ""}`}
      ref={rootRef}
      style={screenStyle}
    >
      <div className="session-stage" ref={stageRef}>
        <div className="session-canvas" ref={screenRef} />
        {state === "connected" && verticalScrollable ? (
          <div
            className="session-scroll-rail vertical"
            aria-label="Page scroll"
            onPointerDown={scrollRailStart("y")}
            onPointerMove={scrollRailMove}
            onPointerUp={scrollRailEnd}
            onPointerCancel={scrollRailEnd}
          >
            <div
              className="session-scroll-thumb"
              style={{
                top: `${verticalThumbTop}%`,
                height: `${verticalThumbHeight}%`,
                minHeight: 44,
              }}
            />
          </div>
        ) : null}
        {state === "connected" && horizontalScrollable ? (
          <div
            className="session-scroll-rail horizontal"
            aria-label="Page horizontal scroll"
            onPointerDown={scrollRailStart("x")}
            onPointerMove={scrollRailMove}
            onPointerUp={scrollRailEnd}
            onPointerCancel={scrollRailEnd}
          >
            <div
              className="session-scroll-thumb"
              style={{
                left: `${horizontalThumbLeft}%`,
                width: `${horizontalThumbWidth}%`,
                minWidth: 44,
              }}
            />
          </div>
        ) : null}

        {state === "connected" && selectionBox ? (
          <>
            <div
              className="selection-handle"
              style={{ left: selectionBox.from.x - 11, top: selectionBox.from.y - 11 }}
              onPointerDown={startSelectionHandle("start")}
              onPointerMove={moveSelectionHandle}
              onPointerUp={endSelectionHandle}
              onPointerCancel={endSelectionHandle}
              aria-label="Selection start handle"
            />
            <div
              className="selection-handle"
              style={{ left: selectionBox.to.x - 11, top: selectionBox.to.y - 11 }}
              onPointerDown={startSelectionHandle("end")}
              onPointerMove={moveSelectionHandle}
              onPointerUp={endSelectionHandle}
              onPointerCancel={endSelectionHandle}
              aria-label="Selection end handle"
            />
            <div
              className="selection-menu"
              style={{
                left: Math.max(10, Math.min(selectionBox.from.x, selectionBox.to.x) - 20),
                top: Math.max(8, Math.min(selectionBox.from.y, selectionBox.to.y) - 58),
              }}
              onPointerDown={(event) => event.stopPropagation()}
            >
              <button type="button" onClick={() => void copyFromBrowser()}>
                Copy
              </button>
              <button
                type="button"
                onClick={() => {
                  runMacro("selectAll");
                  setSelectionBox(null);
                }}
              >
                Select all
              </button>
            </div>
          </>
        ) : null}
        {state !== "connected" ? (
          <div className="session-overlay">
            <div>
              {state === "error" ? null : <div className="spinner" />}
              <p style={{ fontWeight: 700 }}>
                {state === "error"
                  ? "Could not connect"
                  : state === "reconnecting"
                    ? online
                      ? "Reconnecting..."
                      : "Waiting for internet"
                    : cloudBootTitle(phase)}
              </p>
              <p style={{ marginTop: 6, color: "rgba(255,255,255,.7)", fontSize: 12 }}>
                {state === "error"
                  ? error
                  : state === "reconnecting"
                    ? online
                      ? "The connection was interrupted. Retrying automatically."
                      : "Your connection is unavailable. We will reconnect automatically."
                    : cloudBootNote(phase)}
              </p>
              {state === "error" ? (
                <div className="inline" style={{ justifyContent: "center", marginTop: 14 }}>
                  <button className="btn ghost sm" onClick={() => setAttempt((value) => value + 1)}>
                    <RefreshCw size={13} /> Start new session
                  </button>
                  {login ? (
                    <a
                      className="btn ghost sm"
                      href={login.viewUrl}
                      target="_blank"
                      rel="noreferrer"
                    >
                      Open in new tab
                    </a>
                  ) : null}
                  <button className="btn ghost sm" onClick={() => void close()}>
                    <Power size={13} /> Quit
                  </button>
                </div>
              ) : null}
            </div>
          </div>
        ) : null}
      </div>

      <textarea
        ref={keyboardInputRef}
        className="session-keyboard-input"
        aria-label="Remote keyboard input"
        autoCapitalize="off"
        autoCorrect="off"
        spellCheck={false}
        tabIndex={-1}
        onKeyDownCapture={(event) => {
          if (event.key !== "Unidentified" && event.keyCode !== 229) {
            lastKeyAtRef.current = Date.now();
          }
          if (event.key === "Enter" && keyboardSourceRef.current === "chrome") {
            event.preventDefault();
            event.stopPropagation();
            submitChromeEnter();
          }
        }}
        onBeforeInput={(event) => {
          const native = event.nativeEvent as InputEvent;
          if (Date.now() - lastKeyAtRef.current < 80) return;
          if (native.inputType.startsWith("delete")) {
            event.preventDefault();
            flushThenKey("Backspace");
          } else if (native.inputType === "insertLineBreak") {
            event.preventDefault();
            if (keyboardSourceRef.current === "chrome") submitChromeEnter();
            else flushThenKey("Enter");
          } else if (native.data) {
            event.preventDefault();
            sendUnicode(native.data);
          }
        }}
        onCompositionEnd={(event) => {
          if (event.data) sendUnicode(event.data);
          event.currentTarget.value = "";
        }}
        onInput={(event) => {
          const value = event.currentTarget.value;
          event.currentTarget.value = "";
          if (!value || Date.now() - lastKeyAtRef.current < 80) return;
          if (value.includes("\n")) {
            if (keyboardSourceRef.current === "chrome") submitChromeEnter();
            else flushThenKey("Enter");
            return;
          }
          sendUnicode(value);
        }}
        onFocus={() => {
          if (keyboardWantedRef.current) setKeyboardOpen(true);
        }}
        onBlur={() => {
          if (!keyboardWantedRef.current) {
            setKeyboardOpen(false);
            return;
          }
          // Toolbar/pointer handlers preventDefault so they do not blur the
          // hidden input. If a browser still moves focus, restore it while
          // the user explicitly wants the remote keyboard.
          window.setTimeout(() => {
            if (
              keyboardWantedRef.current &&
              document.activeElement !== keyboardInputRef.current &&
              loginRef.current
            ) {
              keyboardInputRef.current?.focus({ preventScroll: true });
            }
          }, 0);
        }}
      />

      {login ? (
        <CloudBrowserBar
          state={state}
          keyboardOpen={keyboardOpen}
          modifiers={modifiers}
          canCopy={state === "connected"}
          blocked={state !== "connected"}
          onToggleKeyboard={toggleKeyboard}
          onModifier={toggleModifier}
          onKey={sendToolbarKey}
          onMacro={runMacro}
          onPaste={() => void pasteFromPhone()}
          onCopy={() => void copyFromBrowser()}
          onFullscreen={() => rootRef.current?.requestFullscreen?.()}
          onClose={() => void close()}
        />
      ) : null}

      {closing ? (
        <div className="session-saving-overlay" role="status" aria-live="polite">
          {closeFailed ? (
            <>
              <p role="alert">{closeError}</p>
              <div className="inline" style={{ justifyContent: "center", marginTop: 8 }}>
                {closeRetryAvailable ? (
                  <button className="btn ghost sm" onClick={() => void close(true)}>
                    <RefreshCw size={13} /> Try saving again
                  </button>
                ) : (
                  <button
                    className="btn ghost sm"
                    onClick={() => {
                      setClosing(false);
                      setCloseFailed(false);
                      setSaveProgress("");
                      setAttempt((value) => value + 1);
                    }}
                  >
                    <RefreshCw size={13} /> Start new session
                  </button>
                )}
              </div>
            </>
          ) : (
            <>
              <div className="spinner" />
              <p>{closingMessage}</p>
              {saveProgress ? (
                <p className="session-saving-note">Step: {saveProgress}</p>
              ) : null}
              <p className="session-saving-note">
                Keep this screen open. The next launch will use this saved profile.
              </p>
            </>
          )}
        </div>
      ) : null}

      {clipboardOpen ? (
        <div className="sheet-backdrop" onClick={() => setClipboardOpen(false)}>
          <div className="sheet" onClick={(event) => event.stopPropagation()}>
            <h2>Clipboard</h2>
            <p className="sub">
              Send text to the cloud browser, or copy text that was copied inside it.
            </p>
            <label className="field" style={{ marginTop: 14 }}>
              <span>Text</span>
              <textarea
                className="textarea"
                value={clipboardText}
                onChange={(event) => setClipboardText(event.target.value.slice(0, MAX_CLIPBOARD))}
                placeholder="Paste or type text here"
              />
            </label>
            <div className="inline" style={{ marginTop: 12, justifyContent: "flex-end" }}>
              <button className="btn ghost" onClick={() => setClipboardOpen(false)}>
                Cancel
              </button>
              {remoteClipboard ? (
                <button
                  className="btn soft"
                  onClick={() => {
                    setClipboardText(remoteClipboard);
                    void writeToPhone(remoteClipboard);
                  }}
                >
                  Copy browser clipboard
                </button>
              ) : null}
              <button
                className="btn primary"
                disabled={!clipboardText}
                onClick={() => {
                  pushClipboard(clipboardText, true);
                  setClipboardOpen(false);
                  showToast("Text sent to the cloud browser.");
                }}
              >
                Use in browser
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {state === "connected" && guideOpen ? (
        <div className="sheet-backdrop" onClick={dismissGuide}>
          <div className="sheet" onClick={(event) => event.stopPropagation()}>
            <h2>Using the cloud browser</h2>
            <p className="sub">A few gestures keep the page easy to control.</p>
            <div style={{ display: "grid", gap: 10, marginTop: 16, fontSize: 13 }}>
              <div>
                <strong>Scroll</strong>
                <p style={{ marginTop: 3, color: "var(--muted)" }}>
                  Swipe the page, or drag the visible right and bottom scroll rails.
                </p>
              </div>
              <div>
                <strong>Select text</strong>
                <p style={{ marginTop: 3, color: "var(--muted)" }}>
                  Press and hold on the page, then drag to select.
                </p>
              </div>
              <div>
                <strong>Keyboard</strong>
                <p style={{ marginTop: 3, color: "var(--muted)" }}>
                  Tap the keyboard icon to show or hide the phone keyboard.
                </p>
              </div>
              <div>
                <strong>Copy</strong>
                <p style={{ marginTop: 3, color: "var(--muted)" }}>
                  Select text, then tap the Copy icon. If your phone blocks clipboard access, use
                  the Clipboard sheet.
                </p>
              </div>
              <div>
                <strong>Toolbar keys</strong>
                <p style={{ marginTop: 3, color: "var(--muted)" }}>
                  Esc, Tab, arrows, Enter, Backspace, modifiers, and the other keys work on the
                  remote browser.
                </p>
              </div>
            </div>
            <label
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                marginTop: 16,
                fontSize: 12,
              }}
            >
              <input
                type="checkbox"
                checked={dontShowGuide}
                onChange={(event) => setDontShowGuide(event.target.checked)}
              />
              Don&apos;t show again
            </label>
            <div className="inline" style={{ marginTop: 16, justifyContent: "flex-end" }}>
              <button className="btn primary" onClick={dismissGuide}>
                Got it
              </button>
            </div>
          </div>
        </div>
      ) : null}
      {toast ? (
        <div className="session-toast" role="status">
          {toast}
        </div>
      ) : null}
    </div>
  );
}
