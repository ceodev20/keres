import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";

import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import "./index.css";
import { initFrontendLogging } from "./services/logger";
import { bootstrapTheme, initThemeFollow } from "./stores/themeStore";

void initFrontendLogging();
bootstrapTheme();
initThemeFollow();

/**
 * Takes the inline boot splash down once the app is actually on screen.
 * The splash is what makes Keres appear instantly on a slow machine (it
 * paints before this bundle is even parsed), so it must disappear the
 * moment React has rendered — not a second later, and never later than the
 * first paint.
 */
function dismissBootSplash(): void {
  const splash = document.getElementById("keres-boot");
  if (!splash) return;
  splash.style.opacity = "0";
  splash.style.transition = "opacity 180ms ease-out";
  window.setTimeout(() => splash.remove(), 220);
}

/**
 * Safety net for the inline boot splash. The app dismisses it from its
 * first commit (see App.tsx); this only matters if React never mounts at
 * all, so the user is not left staring at a logo forever.
 */
window.setTimeout(dismissBootSplash, 15_000);

const BrowserRouterWithFuture = BrowserRouter as unknown as React.ComponentType<
  React.PropsWithChildren<{ future?: Record<string, boolean> }>
>;
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <BrowserRouterWithFuture future={{ v7_startTransition: true, v7_relativeSplatPath: true }}>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </BrowserRouterWithFuture>
  </React.StrictMode>,
);
