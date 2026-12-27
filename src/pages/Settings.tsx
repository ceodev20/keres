import { useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import {
  BookOpen,
  Bot,
  Building2,
  Lock,
  Mail,
  MonitorSmartphone,
  Palette,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  CircleUserRound,
  TerminalSquare,
  Wrench,
} from "lucide-react";

import { AccountCard } from "../components/AccountCard";
import { WorkspaceSummaryCard } from "../components/WorkspaceSummaryCard";
import { BillingSection } from "../components/billing/BillingSection";
import { IntegrationsCard } from "../components/IntegrationsCard";
import { TriggersTab } from "../components/TriggersTab";
import { ProviderSettingsCard } from "../components/ProviderSettingsCard";
import { RemoteAccessCard } from "../components/RemoteAccessCard";
import { McpCard } from "../components/McpCard";
import { ThemeSwitcher } from "../components/ThemeSwitcher";
import { UpdatesCard } from "../components/UpdatesCard";
import { Card, CardBody, CardHeader, SectionHeader, Switch, toast } from "../components/ui";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useAppStore } from "../stores/appStore";
import { useAuthStore } from "../stores/authStore";

function SectionTitle({
  icon: Icon,
  children,
}: {
  icon: typeof Sparkles;
  children: React.ReactNode;
}) {
  return (
    <h2 className="mb-2 flex items-center gap-2 text-xs font-semibold uppercase tracking-[0.12em] text-faint">
      <Icon size={13} className="text-brand-500" aria-hidden="true" />
      {children}
    </h2>
  );
}

/**
 * Settings is a normal-user surface (ADR-070). Billing and workspaces lead;
 * developer surfaces stay behind Developer Mode.
 */
export function Settings() {
  const developerMode = useDeveloperMode();
  const setDeveloperMode = useAppStore((state) => state.setDeveloperMode);
  const signedIn = useAuthStore((state) => state.status?.signedIn ?? false);
  const [searchParams] = useSearchParams();
  const webhookTask = searchParams.get("webhookTask") ?? undefined;
  const newTrigger = searchParams.get("newTrigger") === "1";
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
    <div className="mx-auto max-w-4xl space-y-8">
      <SectionHeader
        title="Settings"
        description="Plan, workspaces, AI, account, and local preferences."
      />

      <section data-testid="billing-section-wrap">
        <SectionTitle icon={Sparkles}>Plan &amp; credits</SectionTitle>
        <BillingSection />
      </section>

      <section data-testid="workspace-section">
        <SectionTitle icon={Building2}>Workspaces</SectionTitle>
        <WorkspaceSummaryCard />
      </section>

      <section data-testid="remote-access-section">
        <SectionTitle icon={MonitorSmartphone}>Keres Remote</SectionTitle>
        <Card>
          <CardHeader
            title="Your phone passkey"
            description="Connect Keres Remote on a phone or tablet. One passkey connects one device; Plus and Pro enable cloud runs inside the app."
          />
          <CardBody>
            {signedIn ? (
              <RemoteAccessCard />
            ) : (
              <p className="text-sm text-muted">
                Sign in under Account &amp; devices to generate a Keres Remote passkey.
              </p>
            )}
          </CardBody>
        </Card>
      </section>

      <section data-testid="ai-providers-section">
        <SectionTitle icon={Bot}>AI</SectionTitle>
        <ProviderSettingsCard />
      </section>

      <section data-testid="account-section" id="account-section">
        <SectionTitle icon={CircleUserRound}>Account &amp; devices</SectionTitle>
        <AccountCard />
      </section>

      <section data-testid="integrations-section">
        <SectionTitle icon={SlidersHorizontal}>Integrations</SectionTitle>
        <IntegrationsCard />
      </section>

      <section data-testid="appearance-section">
        <SectionTitle icon={Palette}>Appearance</SectionTitle>
        <Card>
          <CardBody className="flex items-center justify-between">
            <div>
              <p className="text-sm font-medium text-text">Theme</p>
              <p className="text-xs text-muted">Light, dark, or follow your system.</p>
            </div>
            <ThemeSwitcher />
          </CardBody>
        </Card>
      </section>

      <section data-testid="updates-section">
        <SectionTitle icon={Sparkles}>Updates</SectionTitle>
        <UpdatesCard />
      </section>

      <section>
        <Card data-testid="advanced-section">
          <CardHeader
            title={
              <span className="flex items-center gap-2">
                <Wrench size={14} className="text-brand-500" aria-hidden="true" />
                Advanced (for developers)
              </span>
            }
            description="MCP AI access and webhook event triggers. Off by default."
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
      </section>

      {developerMode ? (
        <>
          <section data-testid="ai-access-section">
            <SectionTitle icon={Bot}>Connect external AI apps (MCP)</SectionTitle>
            <McpCard />
          </section>

          <section data-testid="developer-access-section">
            <SectionTitle icon={Lock}>Webhooks &amp; app events</SectionTitle>
            <TriggersTab initialTaskId={webhookTask} openBuilder={newTrigger} />
          </section>

          <p className="text-xs text-faint">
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

      <section data-testid="help-contact-section">
        <SectionTitle icon={Mail}>Help &amp; contact</SectionTitle>
        <Card>
          <CardBody className="flex flex-wrap items-center justify-between gap-4">
            <div>
              <p className="text-sm font-medium text-text">Questions or need a hand?</p>
              <p className="mt-0.5 text-xs text-muted">
                Email{" "}
                <a
                  className="font-medium text-brand-600 hover:underline dark:text-brand-300"
                  href="mailto:hello@keresruntime.com?subject=Keres%20enquiry"
                >
                  hello@keresruntime.com
                </a>{" "}
                or read the docs at docs.keresruntime.com.
              </p>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <a
                className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text transition-colors hover:border-brand-500/40"
                href="mailto:hello@keresruntime.com?subject=Keres%20enquiry"
              >
                <Mail size={13} aria-hidden="true" /> Email us
              </a>
              <a
                className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text transition-colors hover:border-brand-500/40"
                href="https://docs.keresruntime.com"
                target="_blank"
                rel="noreferrer"
              >
                <BookOpen size={13} aria-hidden="true" /> Docs
              </a>
            </div>
          </CardBody>
        </Card>
      </section>

      <section>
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
              <li>AI keys stay on this device unless Managed AI is selected.</li>
              <li>Developer tools stay hidden until you turn on Developer Mode.</li>
              <li>
                Keres is local-first. Signing out does not delete your account or anything stored on
                Keres.
              </li>
            </ul>
          </CardBody>
        </Card>
      </section>
    </div>
  );
}
