import { AlertCircle, RotateCw } from "lucide-react";

export function ErrorState({ message, onRetry }: { message: string; onRetry?: () => void }) {
  return (
    <div
      role="alert"
      className="flex flex-col items-center gap-3 rounded-2xl border border-danger/30 bg-danger/5 px-6 py-12 text-center"
    >
      <span className="flex h-10 w-10 items-center justify-center rounded-full bg-danger/10 text-danger">
        <AlertCircle size={18} aria-hidden="true" />
      </span>
      <div>
        <p className="text-sm font-semibold text-text">Something went wrong</p>
        <p className="mt-1 max-w-md text-sm text-muted">{message}</p>
      </div>
      {onRetry ? (
        <button
          type="button"
          onClick={onRetry}
          className="inline-flex items-center gap-1.5 rounded-lg border border-line bg-surface px-3 py-1.5 text-xs font-medium text-text transition-colors hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
        >
          <RotateCw size={13} aria-hidden="true" />
          Retry
        </button>
      ) : null}
    </div>
  );
}
