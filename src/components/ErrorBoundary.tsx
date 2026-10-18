import { Component, type ReactNode } from "react";

/**
 * Last-resort catch around the whole UI. Without this, any render crash
 * unmounts React and the app goes fully blank with no explanation — the
 * worst possible failure mode for a runtime dashboard. With it, the user
 * sees what broke (pasteable for diagnosis) and a one-click recovery.
 */
export class ErrorBoundary extends Component<
  { children: ReactNode },
  { error: Error | null; stack: string | null }
> {
  state = { error: null as Error | null, stack: null as string | null };

  static getDerivedStateFromError(error: unknown) {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: unknown, info: { componentStack?: string }) {
    // Surfaces in the dev console and the frontend log forwarder.
    console.error("[keres] UI crash caught by boundary:", error);
    this.setState({ stack: info.componentStack ?? null });
  }

  render() {
    const { error, stack } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="flex min-h-screen items-center justify-center bg-background p-6">
        <div
          className="w-full max-w-lg rounded-xl border border-line bg-surface p-5"
          data-testid="ui-crash-fallback"
        >
          <p className="text-sm font-medium text-text">Something broke in the display</p>
          <p className="mt-1 text-xs text-muted">
            The app itself is fine — only this screen failed to draw. Your profiles, workflows and
            runs are untouched.
          </p>
          <p
            className="mt-3 max-h-32 overflow-y-auto rounded-lg bg-surface2/60 p-2 font-mono text-[11px] text-muted"
            data-testid="ui-crash-message"
          >
            {error.message}
          </p>
          {stack ? (
            <details className="mt-2">
              <summary
                className="cursor-pointer text-[11px] text-muted"
                data-testid="ui-crash-stack-toggle"
              >
                Where it broke (send this too)
              </summary>
              <p
                className="mt-1 max-h-32 overflow-y-auto whitespace-pre-wrap rounded-lg bg-surface2/60 p-2 font-mono text-[11px] text-muted"
                data-testid="ui-crash-stack"
              >
                {stack}
              </p>
            </details>
          ) : null}
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="mt-4 rounded-lg border border-line px-3 py-1.5 text-xs font-medium text-text hover:bg-surface2"
            data-testid="ui-crash-reload"
          >
            Reload app
          </button>
        </div>
      </div>
    );
  }
}
