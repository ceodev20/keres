import { useEffect, useRef } from "react";
import { ArrowUpRight, Megaphone, X } from "lucide-react";

import { tryOpenExternalUrl } from "../services/opener";
import { useNotificationStore } from "../stores/notificationStore";

/**
 * The must-see modal for high-priority broadcasts: one announcement at a
 * time (the next appears after dismissing), closable in one click — but
 * never by accident. No backdrop-click or Escape dismissal: closing is an
 * explicit "Got it", so important news is always actually seen.
 */
export function HighPriorityNotice() {
  const pendingHigh = useNotificationStore((state) => state.pendingHigh);
  const dismiss = useNotificationStore((state) => state.dismiss);
  const closeRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (pendingHigh) closeRef.current?.focus();
  }, [pendingHigh?.id]); // eslint-disable-line react-hooks/exhaustive-deps

  if (!pendingHigh) return null;
  const item = pendingHigh;

  return (
    <div
      className="fixed inset-0 z-[90] flex items-center justify-center p-4"
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="high-priority-title"
      data-testid="high-priority-notice"
    >
      <div className="absolute inset-0 bg-black/55 backdrop-blur-sm" aria-hidden="true" />
      <div className="relative w-full max-w-md overflow-hidden rounded-2xl border border-line bg-surface shadow-2xl">
        <div className="flex items-center gap-2.5 border-b border-danger/25 bg-danger/10 px-5 py-3.5">
          <span className="flex h-8 w-8 flex-none items-center justify-center rounded-xl bg-danger text-white">
            <Megaphone size={15} aria-hidden="true" />
          </span>
          <p className="text-[11px] font-bold tracking-widest text-danger uppercase">
            Important from Keres
          </p>
          <button
            type="button"
            onClick={() => void dismiss(item.id)}
            aria-label="Dismiss announcement"
            data-testid="high-priority-x"
            className="ml-auto rounded-lg p-1 text-muted transition-colors hover:bg-surface2 hover:text-text"
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
        <div className="px-5 py-4">
          <h2 id="high-priority-title" className="text-base font-semibold text-text">
            {item.title}
          </h2>
          <p className="mt-1.5 text-sm leading-relaxed text-muted">{item.body}</p>
          {item.link ? (
            <button
              type="button"
              onClick={() => void tryOpenExternalUrl(item.link as string)}
              className="mt-3 inline-flex items-center gap-1 text-sm font-medium text-brand-600 dark:text-brand-300"
            >
              Learn more <ArrowUpRight size={13} aria-hidden="true" />
            </button>
          ) : null}
        </div>
        <div className="flex justify-end gap-2 border-t border-line px-5 py-3.5">
          <button
            ref={closeRef}
            type="button"
            onClick={() => void dismiss(item.id)}
            data-testid="high-priority-got-it"
            className="rounded-xl bg-brand-gradient px-5 py-2 text-sm font-semibold text-white shadow-glow-sm transition-all hover:brightness-110"
          >
            Got it
          </button>
        </div>
      </div>
    </div>
  );
}
