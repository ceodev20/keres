import { useEffect, useRef, useState } from "react";
import { Loader2, Monitor, RefreshCw, X } from "lucide-react";

import type { CloudRemoteLogin } from "../types";
import { closeCloudRemoteLogin } from "../services/cloud";
import { Button } from "./ui";

type ConnectionState = "connecting" | "connected" | "error";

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
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const autoRetries = useRef(0);
  const closing = useRef(false);

  const handleClose = async () => {
    if (closing.current) return;
    closing.current = true;
    try {
      await closeCloudRemoteLogin(login.sessionId);
    } catch {
      // The modal must still close; the control plane expires stale sessions.
    }
    try {
      await onClosed?.(login);
    } finally {
      onClose();
    }
  };

  useEffect(() => {
    return () => {
      if (!closing.current) {
        closing.current = true;
        void closeCloudRemoteLogin(login.sessionId).catch(() => undefined);
      }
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
    let rfb: import("@novnc/novnc").RFBInstance | null = null;
    target.innerHTML = "";
    setState("connecting");
    setError("");

    void (async () => {
      try {
        const module = await import("@novnc/novnc");
        if (disposed) return;
        const Rfb = module.default;
        rfb = new Rfb(target, socketUrl, { credentials: { password: "" } });
        rfb.scaleViewport = true;
        rfb.clipViewport = false;
        rfb.resizeSession = false;
        rfb.dragViewport = false;
        rfb.focusOnClick = true;
        rfb.viewOnly = false;
        rfb.addEventListener("connect", () => {
          if (!disposed) {
            autoRetries.current = 0;
            setState("connected");
          }
        });
        rfb.addEventListener("disconnect", () => {
          if (disposed) return;
          // The runner can accept the tunnel before its VNC server is ready
          // during a cold boot. Retry briefly instead of showing a dead screen.
          if (autoRetries.current < 20) {
            autoRetries.current += 1;
            setState("connecting");
            setError("");
            window.setTimeout(() => {
              if (!disposed) setAttempt((value) => value + 1);
            }, 1500);
            return;
          }
          setState("error");
          setError("The cloud browser disconnected. Reconnect to continue.");
        });
        rfb.addEventListener("securityfailure", () => {
          if (!disposed) {
            setState("error");
            setError("The cloud browser could not negotiate a secure session.");
          }
        });
        rfb.addEventListener("credentialsrequired", () => {
          if (!disposed) {
            setState("error");
            setError("The cloud browser asked for credentials. Reconnect to continue.");
          }
        });
      } catch (cause) {
        if (disposed) return;
        setState("error");
        setError(cause instanceof Error ? cause.message : "Could not open the cloud browser.");
      }
    })();

    return () => {
      disposed = true;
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
      <div className="flex items-center justify-between border-b border-line bg-surface px-4 py-3">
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
          aria-label="Close cloud browser"
        >
          <X className="h-4 w-4" />
        </Button>
      </div>
      <div className="relative min-h-0 flex-1 bg-black" data-testid="cloud-vnc-stage">
        <div ref={screenRef} className="h-full w-full" />
        {state !== "connected" ? (
          <div className="absolute inset-0 flex flex-col items-center justify-center gap-3 bg-black/80 px-6 text-center">
            {state === "connecting" ? (
              <>
                <Loader2 className="h-5 w-5 animate-spin text-brand-400" />
                <p className="text-sm text-white/80">Connecting to your cloud browser…</p>
              </>
            ) : (
              <>
                <p className="max-w-md text-sm text-white/80">{error}</p>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setAttempt((value) => value + 1)}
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
