import { useEffect, useRef, useState } from "react";

import { useAuthStore } from "../stores/authStore";
import { useUpgradeStore } from "../stores/upgradeStore";
import { authBeatNow } from "../services/auth";
import { listRuntimes, stopRuntime } from "../services/runtime";
import { Button } from "./ui";

const DEFAULT_NOTICE =
  "This machine has been suspended — Pro is disabled here. Your profiles and data stay on this machine. Contact support if this is a mistake.";

/**
 * Full-app block for suspended machines (ADR-041 D2/D2f). Gated launches
 * and features already refuse underneath; this makes the block
 * unmistakable instead of discoverable-one-denial-at-a-time — and closes
 * browsers that were already open, because separate browser windows keep
 * working behind any in-app banner. Non-dismissible. Nothing here deletes
 * data.
 *
 * The way out is paid restore, not sign-out: suspension binds the machine,
 * so signing out cannot lift it (a Sign out button would be a dead end).
 * "Restore access" opens the single upgrade funnel; "I've upgraded" pulls
 * a fresh entitlement plus a forced heartbeat — the beat is what learns
 * the server cleared the ban after Pro activates, so access returns
 * within a minute of paying, with no operator action.
 */
export function SuspendedOverlay() {
  const status = useAuthStore((state) => state.status);
  const load = useAuthStore((state) => state.load);
  const refreshEntitlements = useAuthStore((state) => state.refreshEntitlements);
  const openUpgrade = useUpgradeStore((state) => state.open);
  const upgradeOpen = useUpgradeStore((state) => state.feature !== null);
  const [checking, setChecking] = useState(false);
  // One enforcement sweep per suspension episode (keyed by the notice, so
  // a re-suspend with new copy re-arms; clearing resets).
  const handledRef = useRef<string | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (!status?.suspended) {
      handledRef.current = null;
      return;
    }
    const key = `${status.suspendedMessage ?? ""}`;
    if (handledRef.current === key) return;
    handledRef.current = key;
    async function enforce() {
      try {
        const runtimes = await listRuntimes();
        // RUNNING and STARTING both end up as usable browsers; stop both.
        // A launch racing this sweep still hits the launch gate itself.
        const live = runtimes.filter(
          (runtime) => runtime.state === "RUNNING" || runtime.state === "STARTING",
        );
        await Promise.allSettled(
          live.map((runtime) => stopRuntime(runtime.runtimeId)),
        );
      } catch {
        // Best-effort: the gates still refuse every new launch, so a failed
        // sweep degrades to "no new activity", never to open access.
      }
    }
    void enforce();
  }, [status?.suspended, status?.suspendedMessage]);

  // The upgrade funnel takes the screen while open; closing it without
  // Pro returns here.
  if (!status?.suspended || upgradeOpen) return null;

  const notice = status.suspendedMessage?.trim() ? status.suspendedMessage : DEFAULT_NOTICE;

  async function handleCheckAgain() {
    setChecking(true);
    try {
      await refreshEntitlements();
      await authBeatNow();
      await load();
    } finally {
      setChecking(false);
    }
  }

  return (
    <div
      className="fixed inset-0 z-[100] flex items-center justify-center bg-black/60 p-4"
      role="alertdialog"
      aria-modal="true"
      aria-label="Access suspended"
      data-testid="suspended-overlay"
    >
      <div className="w-full max-w-md space-y-3 rounded-2xl border border-line bg-surface p-6 text-center shadow-2xl">
        <p className="text-base font-semibold text-text">Access suspended</p>
        <p className="text-sm text-muted" data-testid="suspended-overlay-message">
          {notice}
        </p>
        <p className="text-xs text-faint">
          Keres Pro restores access automatically — usually within a minute
          of upgrading, no support ticket needed.
        </p>
        <div className="flex flex-col items-center gap-2 pt-1">
          <Button size="sm" onClick={() => openUpgrade("Restore access")}>
            Restore access — Go Pro
          </Button>
          <button
            type="button"
            className="text-xs text-muted underline underline-offset-2 hover:text-text disabled:opacity-50"
            disabled={checking}
            onClick={() => void handleCheckAgain()}
          >
            {checking ? "Checking…" : "I've upgraded — check again"}
          </button>
        </div>
      </div>
    </div>
  );
}
