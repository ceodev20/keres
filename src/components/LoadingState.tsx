export function LoadingState({ label = "Loading..." }: { label?: string }) {
  return (
    <div className="flex flex-col items-center justify-center gap-3 py-16 text-muted">
      <span
        className="h-8 w-8 animate-spin rounded-full border-2 border-line border-t-brand-500"
        aria-hidden="true"
      />
      <p className="text-sm">{label}</p>
    </div>
  );
}
