import { Link } from "react-router-dom";
import {
  Bot,
  CloudUpload,
  Lock,
  Palette,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  CircleUserRound,
} from "lucide-react";

import { AccountCard } from "../components/AccountCard";
import { AutonomyCard } from "../components/AutonomyCard";

import { GatewayCard } from "../components/GatewayCard";
import { IntegrationsCard } from "../components/IntegrationsCard";
import { KoofrCard } from "../components/KoofrCard";
import { McpCard } from "../components/McpCard";
import { ThemeSwitcher } from "../components/ThemeSwitcher";
import { UpdatesCard } from "../components/UpdatesCard";
import { Card, CardBody, CardHeader, SectionHeader } from "../components/ui";

export function Settings() {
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

      <div data-testid="automation-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Bot size={13} className="text-brand-500" aria-hidden="true" />
          Automation
        </h2>
        <AutonomyCard />
      </div>

      <div data-testid="developer-access-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <Lock size={13} className="text-brand-500" aria-hidden="true" />
          Developer access
        </h2>
        <GatewayCard />
      </div>

      <div data-testid="backup-sync-section">
        <h2 className="mb-2 flex items-center gap-2 text-sm font-semibold uppercase tracking-wide text-faint">
          <CloudUpload size={13} className="text-brand-500" aria-hidden="true" />
          Backup sync
        </h2>
        <KoofrCard />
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
