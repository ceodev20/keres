import { useState } from "react";
import { Link } from "react-router-dom";
import {
  Bot,
  Lock,
  Palette,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  CircleUserRound,
} from "lucide-react";

import { AccountCard } from "../components/AccountCard";

import { GatewayCard } from "../components/GatewayCard";
import { IntegrationsCard } from "../components/IntegrationsCard";
import { McpCard } from "../components/McpCard";
import { ThemeSwitcher } from "../components/ThemeSwitcher";
import { UpdatesCard } from "../components/UpdatesCard";
import {
  Button,
  Card,
  CardBody,
  CardHeader,
  Field,
  Input,
  SectionHeader,
  Select,
} from "../components/ui";
import { toKeresError } from "../lib/errors";
import { updateConfig } from "../services/ipc";
import { logError, logInfo } from "../services/logger";
import { useAppStore } from "../stores/appStore";
import type { LogLevel } from "../types";

const LOG_LEVELS: LogLevel[] = ["error", "warn", "info", "debug", "trace"];

export function Settings() {
  const config = useAppStore((state) => state.config);
  const load = useAppStore((state) => state.load);

  const [language, setLanguage] = useState<string>(config?.application.language ?? "en");
  const [logLevel, setLogLevel] = useState<LogLevel>(config?.logging.level ?? "info");
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; message: string } | null>(null);

  if (config === null) {
    return (
      <div className="space-y-5">
        <SectionHeader title="Settings" />
        <Card>
          <CardBody className="py-10 text-center text-sm text-muted">Loading settings…</CardBody>
        </Card>
      </div>
    );
  }

  async function handleSave(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setStatus(null);
    try {
      await updateConfig({ language, logLevel });
      await load();
      setStatus({ kind: "success", message: "Saved." });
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
    <div className="space-y-6">
      <SectionHeader
        title="Settings"
        description="Preferences are stored locally on this machine."
      />

      <Card data-testid="appearance-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <Palette size={14} className="text-brand-500" aria-hidden="true" />
              Appearance
            </span>
          }
          description="Light, dark, or follow your system automatically."
        />
        <CardBody className="flex items-center justify-between">
          <p className="text-sm text-muted">Theme</p>
          <ThemeSwitcher />
        </CardBody>
      </Card>

      <Card data-testid="general-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <SlidersHorizontal size={14} className="text-brand-500" aria-hidden="true" />
              General
            </span>
          }
        />
        <CardBody>
          <form onSubmit={handleSave} className="space-y-4" id="general-settings">
            <Field label="Language" htmlFor="language" hint='A short code such as "en" or "fr".'>
              <Input
                id="language"
                value={language}
                onChange={(event) => setLanguage(event.target.value)}
                placeholder="en"
                className="max-w-40"
              />
            </Field>

            <Field label="Log level" htmlFor="logLevel">
              <Select
                id="logLevel"
                value={logLevel}
                onChange={(event) => setLogLevel(event.target.value as LogLevel)}
                className="max-w-40"
              >
                {LOG_LEVELS.map((option) => (
                  <option key={option} value={option}>
                    {option.toUpperCase()}
                  </option>
                ))}
              </Select>
            </Field>

            <div className="flex items-center gap-3">
              <Button type="submit" disabled={saving}>
                {saving ? "Saving..." : "Save"}
              </Button>
              {status ? (
                <p
                  className={`text-sm ${
                    status.kind === "success"
                      ? "text-success-strong dark:text-success"
                      : "text-danger-strong dark:text-danger"
                  }`}
                  role={status.kind === "error" ? "alert" : "status"}
                >
                  {status.message}
                </p>
              ) : null}
            </div>
          </form>
        </CardBody>
      </Card>

      <div data-testid="account-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <CircleUserRound size={13} className="text-brand-500" aria-hidden="true" />
          Account
        </h2>
        <AccountCard />
      </div>

      <div data-testid="ai-access-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Bot size={13} className="text-brand-500" aria-hidden="true" />
          AI access
        </h2>
        <McpCard />
      </div>

      <p className="-mt-2 text-xs text-faint" data-testid="providers-moved-note">
        AI provider keys live with{" "}
        <Link
          to="/agents"
          className="font-medium text-brand-600 hover:underline dark:text-brand-300"
        >
          Workflows
        </Link>{" "}
        — click a connected provider to update its key, test it, or disconnect.
      </p>

      <div data-testid="integrations-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <SlidersHorizontal size={13} className="text-brand-500" aria-hidden="true" />
          Integrations
        </h2>
        <IntegrationsCard />
      </div>

      <div data-testid="developer-access-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Lock size={13} className="text-brand-500" aria-hidden="true" />
          Developer access
        </h2>
        <GatewayCard />
      </div>

      <div data-testid="updates-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Sparkles size={13} className="text-brand-500" aria-hidden="true" />
          Updates
        </h2>
        <UpdatesCard />
      </div>

      <Card data-testid="security-notes">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <ShieldCheck size={14} className="text-brand-500" aria-hidden="true" />
              Security &amp; privacy
            </span>
          }
        />
        <CardBody>
          <ul className="list-inside list-disc space-y-1.5 text-xs leading-relaxed text-muted">
            <li>Profiles are isolated: cookies and site data never cross between them.</li>
            <li>Proxy passwords live in your operating system keyring — never in files.</li>
            <li>
              AI access is limited by the access preset you choose above; AI defaults read-only.
            </li>
            <li>Keres is local-first: no telemetry, and browsing works without an account.</li>
          </ul>
        </CardBody>
      </Card>
    </div>
  );
}
