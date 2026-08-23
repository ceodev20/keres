import React from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter } from "react-router-dom";

import App from "./App";
import "./index.css";
import { initFrontendLogging } from "./services/logger";
import { bootstrapTheme, initThemeFollow } from "./stores/themeStore";

void initFrontendLogging();
bootstrapTheme();
initThemeFollow();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <BrowserRouter>
      <App />
    </BrowserRouter>
  </React.StrictMode>,
);
