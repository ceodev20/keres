import type { ReactNode } from "react";

export type BadgeTone = "neutral" | "brand" | "success" | "warning" | "danger" | "info";

const TONE_CLASSES: Record<BadgeTone, string> = {
  neutral: "bg-surface2 text-muted",
  brand: "bg-brand-500/10 text-brand-600 dark:text-brand-300",
  success: "bg-success/10 text-success-strong dark:text-success",
  warning: "bg-warning/10 text-warning-strong dark:text-warning",
  danger: "bg-danger/10 text-danger-strong dark:text-danger",
  info: "bg-info/10 text-info dark:text-accent-400",
};

export function Badge({
  tone = "neutral",
  children,
  testId,
}: {
  tone?: BadgeTone;
  children: ReactNode;
  testId?: string;
}) {
  return (
    <span
      data-testid={testId}
      className={`inline-flex items-center rounded-full px-2 py-0.5 text-xs font-medium ${TONE_CLASSES[tone]}`}
    >
      {children}
    </span>
  );
}

export type StatusDotState = "ok" | "busy" | "error" | "idle";

const DOT_CLASSES: Record<StatusDotState, string> = {
  ok: "bg-success shadow-[0_0_8px_rgba(16,185,129,0.6)]",
  busy: "bg-warning animate-pulse",
  error: "bg-danger",
  idle: "bg-faint",
};

const DOT_LABELS: Record<StatusDotState, string> = {
  ok: "Running",
  busy: "Transitioning",
  error: "Failed",
  idle: "Idle",
};

export function StatusDot({ state, label }: { state: StatusDotState; label?: string }) {
  return (
    <span className="inline-flex items-center gap-1.5" title={label ?? DOT_LABELS[state]}>
      <span aria-hidden="true" className={`h-2 w-2 rounded-full ${DOT_CLASSES[state]}`} />
      {label ? <span className="text-xs text-muted">{label}</span> : null}
    </span>
  );
}
