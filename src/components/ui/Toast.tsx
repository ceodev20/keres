import { AlertTriangle, CheckCircle2, Info, XCircle } from "lucide-react";

import { useToastStore, type ToastTone } from "./toastStore";

const TONE_STYLES: Record<ToastTone, string> = {
  success: "border-success/40 text-success-strong dark:text-success",
  error: "border-danger/40 text-danger-strong dark:text-danger",
  info: "border-info/40 text-info dark:text-accent-400",
  warning: "border-warning/40 text-warning-strong dark:text-warning",
};

const TONE_ICONS: Record<ToastTone, typeof Info> = {
  success: CheckCircle2,
  error: XCircle,
  info: Info,
  warning: AlertTriangle,
};

export function Toaster() {
  const { toasts, dismiss } = useToastStore();
  if (toasts.length === 0) return null;
  return (
    <div
      className="pointer-events-none fixed bottom-4 right-4 z-[60] flex w-80 flex-col gap-2"
      aria-live="polite"
    >
      {toasts.map((item) => {
        const Icon = TONE_ICONS[item.tone];
        return (
          <div
            key={item.id}
            data-testid="toast"
            role={item.tone === "error" ? "alert" : "status"}
            className={`pointer-events-auto flex items-start gap-2 rounded-xl border bg-surface px-3 py-2.5 shadow-glow-sm ${TONE_STYLES[item.tone]}`}
          >
            <Icon size={16} className="mt-0.5 shrink-0" aria-hidden="true" />
            <p className="flex-1 text-xs text-text">{item.message}</p>
            <button
              type="button"
              onClick={() => dismiss(item.id)}
              aria-label="Dismiss notification"
              className="shrink-0 text-faint hover:text-text"
            >
              <XCircle size={14} aria-hidden="true" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
