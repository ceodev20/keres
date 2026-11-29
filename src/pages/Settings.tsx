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
  PlugZap,
  TerminalSquare,
  Wrench,
} from "lucide-react";

import { AccountCard } from "../components/AccountCard";
import { CloudAccountCard } from "../components/CloudAccountCard";

import { GatewayCard } from "../components/GatewayCard";
import { IntegrationsAdvancedCard } from "../components/IntegrationsAdvancedCard";
import { IntegrationsCard } from "../components/IntegrationsCard";
import { ProviderSettingsCard } from "../components/ProviderSettingsCard";
import { McpCard } from "../components/McpCard";
import { ThemeSwitcher } from "../components/ThemeSwitcher";
import { UpdatesCard } from "../components/UpdatesCard";
import { Card, CardBody, CardHeader, SectionHeader, Switch, toast } from "../components/ui";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useAppStore } from "../stores/appStore";

/**
 * Settings is a normal-user surface (ADR-070). Tokens, ports, protocol
 * endpoints, and Diagnostics live behind Developer Mode — off by default and
 * one switch away for the people who want them.
 */
export function Settings() {
  const developerMode = useDeveloperMode();
  const setDeveloperMode = useAppStore((state) => state.setDeveloperMode);
  const [savingMode, setSavingMode] = useState(false);

  async function toggleDeveloperMode(enabled: boolean) {
    setSavingMode(true);
    try {
      const ok = await setDeveloperMode?.(enabled);
      if (ok === false) toast("error", "Could not save Developer Mode.");
    } finally {
      setSavingMode(false);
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

      <div data-testid="account-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <CircleUserRound size={13} className="text-brand-500" aria-hidden="true" />
          Account
        </h2>
        <AccountCard />
        <div className="mt-4">
          <CloudAccountCard />
        </div>
      </div>

      <div data-testid="ai-providers-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Bot size={13} className="text-brand-500" aria-hidden="true" />
          AI providers
        </h2>
        <ProviderSettingsCard />
      </div>

      <div data-testid="integrations-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <SlidersHorizontal size={13} className="text-brand-500" aria-hidden="true" />
          Integrations
        </h2>
        <IntegrationsCard />
      </div>

      <Card data-testid="advanced-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <Wrench size={14} className="text-brand-500" aria-hidden="true" />
              Advanced (for developers)
            </span>
          }
          description="Tokens, SDK and Playwright automation, AI access ports, and protocol diagnostics. Off by default — nothing here is needed for recording and running workflows."
        />
        <CardBody className="flex items-center justify-between gap-4">
          <div>
            <p className="text-sm font-medium text-text">Developer Mode</p>
            <p className="text-xs text-muted">
              Shows developer tools in the sidebar and on this page.
            </p>
          </div>
          <Switch
            checked={developerMode}
            onChange={(enabled) => void toggleDeveloperMode(enabled)}
            label="Developer Mode"
            disabled={savingMode}
          />
        </CardBody>
      </Card>

      {developerMode ? (
        <>
          <div data-testid="ai-access-section">
            <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
              <Bot size={13} className="text-brand-500" aria-hidden="true" />
              Connect external AI apps (MCP) - advanced
            </h2>
            <McpCard />
          </div>

          <p className="-mt-2 text-xs text-faint" data-testid="providers-moved-note">
            AI provider keys are in the AI providers section above — click a connected provider to
            update its key, test it, or disconnect.
          </p>

          <div data-testid="developer-access-section">
            <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
              <Lock size={13} className="text-brand-500" aria-hidden="true" />
              Developer tools
            </h2>
            <GatewayCard />
          </div>

          <div data-testid="integrations-advanced-section">
            <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
              <PlugZap size={13} className="text-brand-500" aria-hidden="true" />
              App integration account
            </h2>
            <IntegrationsAdvancedCard />
          </div>

          <p className="-mt-2 text-xs text-faint">
            Runtime internals, protocol endpoints, logs, and engine details live in{" "}
            <Link
              to="/diagnostics"
              className="inline-flex items-center gap-1 font-medium text-brand-600 hover:underline dark:text-brand-300"
            >
              <TerminalSquare size={11} aria-hidden="true" />
              Diagnostics
            </Link>
            .
          </p>
        </>
      ) : null}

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
            <li>AI access is limited by the access preset you choose; AI defaults read-only.</li>
            <li>Developer tools stay hidden until you turn on Developer Mode.</li>
            <li>Keres is local-first: no telemetry, and browsing works without an account.</li>
          </ul>
        </CardBody>
      </Card>
    </div>
  );
}
