import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter } from "react-router-dom";
import App from "./App";
import { PWA_BUILD } from "./lib/build";
import { registerServiceWorker } from "./lib/push";
import "./styles.css";

(window as Window & { __KERES_PWA_BUILD__?: string }).__KERES_PWA_BUILD__ = PWA_BUILD;
void registerServiceWorker();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <BrowserRouter>
      <App />
    </BrowserRouter>
  </StrictMode>,
);
