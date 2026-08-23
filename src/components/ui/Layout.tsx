import type { ReactNode } from "react";

export function SectionHeader({
  title,
  description,
  actions,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
}) {
  return (
    <div className="flex items-end justify-between gap-4">
      <div>
        <h1 className="text-xl font-semibold tracking-tight text-text">{title}</h1>
        {description ? <p className="mt-0.5 text-sm text-muted">{description}</p> : null}
      </div>
      {actions ? <div className="flex shrink-0 items-center gap-2">{actions}</div> : null}
    </div>
  );
}

export function StatCard({
  label,
  value,
  hint,
  accent = false,
  children,
}: {
  label: string;
  value: ReactNode;
  hint?: string;
  accent?: boolean;
  children?: ReactNode;
}) {
  return (
    <div
      className={`relative overflow-hidden rounded-2xl border p-5 transition-shadow duration-200 ${
        accent
          ? "border-brand-500/30 bg-brand-gradient text-white shadow-glow-sm"
          : "border-line bg-surface hover:shadow-glow-sm"
      }`}
    >
      <p
        className={`text-xs font-medium uppercase tracking-wide ${
          accent ? "text-white/70" : "text-faint"
        }`}
      >
        {label}
      </p>
      <p
        className={`mt-1 text-2xl font-semibold tracking-tight ${
          accent ? "text-white" : "text-text"
        }`}
        data-testid="stat-value"
      >
        {value}
      </p>
      {hint ? (
        <p className={`mt-1 text-xs ${accent ? "text-white/70" : "text-faint"}`}>{hint}</p>
      ) : null}
      {children}
    </div>
  );
}

export function Skeleton({ className = "" }: { className?: string }) {
  return <div className={`animate-pulse rounded-lg bg-surface2 ${className}`} aria-hidden="true" />;
}

export function ProgressBar({ busy = true, label }: { busy?: boolean; label?: string }) {
  return (
    <div className="w-full">
      {label ? <p className="mb-1 text-xs text-muted">{label}</p> : null}
      <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface2" role="progressbar">
        {busy ? (
          <div className="h-full w-1/3 animate-pulse rounded-full bg-brand-gradient" />
        ) : null}
      </div>
    </div>
  );
}
