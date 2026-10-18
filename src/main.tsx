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
