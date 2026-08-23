import { useState } from "react";

import { toKeresError } from "../lib/errors";
import { updateConfig } from "../services/ipc";
import { logError, logInfo } from "../services/logger";
import { useAppStore } from "../stores/appStore";
import { LoadingState } from "../components/LoadingState";
import { McpCard } from "../components/McpCard";
import { GatewayCard } from "../components/GatewayCard";
import type { LogLevel, Theme } from "../types";

const THEMES: Theme[] = ["system", "light", "dark"];
const LOG_LEVELS: LogLevel[] = ["error", "warn", "info", "debug", "trace"];

export function Settings() {
  const config = useAppStore((state) => state.config);
  const load = useAppStore((state) => state.load);

  const [theme, setTheme] = useState<Theme>(config?.application.theme ?? "system");
  const [language, setLanguage] = useState<string>(config?.application.language ?? "en");
  const [logLevel, setLogLevel] = useState<LogLevel>(config?.logging.level ?? "info");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; message: string } | null>(null);

  if (config === null) {
    return <LoadingState label="Loading settings..." />;
  }

  async function handleSave(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setStatus(null);
    try {
      await updateConfig({ theme, language, logLevel });
      await load();
      setStatus({ kind: "success", message: "Settings saved." });
      logInfo("settings saved");
    } catch (cause) {
      const error = toKeresError(cause);
      setStatus({ kind: "error", message: error.message });
      logError("failed to save settings", error.code);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold text-slate-900">Settings</h1>
        <p className="text-sm text-slate-500">Application preferences are stored locally.</p>
      </header>

      <form
        onSubmit={handleSave}
        className="space-y-5 rounded-lg border border-slate-200 bg-white p-5 shadow-sm"
      >
        <div>
          <label htmlFor="theme" className="mb-1 block text-sm font-medium text-slate-700">
            Theme
          </label>
          <select
            id="theme"
            value={theme}
            onChange={(event) => setTheme(event.target.value as Theme)}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          >
            {THEMES.map((option) => (
              <option key={option} value={option}>
                {option[0].toUpperCase() + option.slice(1)}
              </option>
            ))}
          </select>
        </div>

        <div>
          <label htmlFor="language" className="mb-1 block text-sm font-medium text-slate-700">
            Language
          </label>
          <input
            id="language"
            type="text"
            value={language}
            onChange={(event) => setLanguage(event.target.value)}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
            placeholder="en"
          />
          <p className="mt-1 text-xs text-slate-500">A short language code such as "en" or "fr".</p>
        </div>

        <div>
          <label htmlFor="logLevel" className="mb-1 block text-sm font-medium text-slate-700">
            Log level
          </label>
          <select
            id="logLevel"
            value={logLevel}
            onChange={(event) => setLogLevel(event.target.value as LogLevel)}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          >
            {LOG_LEVELS.map((option) => (
              <option key={option} value={option}>
                {option.toUpperCase()}
              </option>
            ))}
          </select>
        </div>

        <div className="flex items-center gap-3">
          <button
            type="submit"
            disabled={saving}
            className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {saving ? "Saving..." : "Save"}
          </button>
          {status ? (
            <p
              className={`text-sm ${
                status.kind === "success" ? "text-emerald-600" : "text-red-600"
              }`}
              role={status.kind === "error" ? "alert" : "status"}
            >
              {status.message}
            </p>
          ) : null}
        </div>
      </form>

      <McpCard />
      <GatewayCard />
    </div>
  );
}
