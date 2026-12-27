import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { PlugZap } from "lucide-react";

import { useIntegrationStore } from "../stores/integrationStore";
import { useUpgradeStore } from "../stores/upgradeStore";
import { useIsKnownFree } from "../lib/entitlement";
import {
  COMPOSIO_KEY_PAGE_URL,
  listAuthConfigs,
  setIntegrationMode,
} from "../services/integrations";
import { copyText, tryOpenExternalUrl } from "../services/opener";
import type {
  AuthConfig,
  ConnectedAccount,
  ConnectorHealth,
  IntegrationActionClass,
  ToolkitAuth,
  ToolkitInfo,
} from "../types";
import { Badge, Button, Card, CardBody, CardHeader, Field, Input, Select, StatusDot } from "./ui";

const HEALTH_LABEL: Record<ConnectorHealth, string> = {
  healthy: "Connected",
  degraded: "Degraded",
  auth_required: "Needs attention",
  disconnected: "Not connected",
};

const ACTION_TONES: Record<IntegrationActionClass, "neutral" | "brand" | "danger"> = {
  read: "neutral",
  write: "brand",
  destructive: "danger",
};

/** Next calendar month name for the trial meter ("resets November"). */
function resetMonthName(): string {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth() + 1, 1).toLocaleString(undefined, {
    month: "long",
  });
}

/** One-click OAuth services. Slugs match Composio toolkit slugs. */
const POPULAR_SERVICES: Array<{ slug: string; label: string }> = [
  { slug: "slack", label: "Slack" },
  { slug: "gmail", label: "Gmail" },
  { slug: "outlook", label: "Outlook" },
  { slug: "discord", label: "Discord" },
  { slug: "github", label: "GitHub" },
  { slug: "notion", label: "Notion" },
];

const SERVICE_LABELS: Record<string, string> = {
  gmail: "Gmail",
  slack: "Slack",
  outlook: "Outlook",
  discord: "Discord",
  github: "GitHub",
  notion: "Notion",
  googlesheets: "Google Sheets",
  googlecalendar: "Google Calendar",
  googledrive: "Google Drive",
  hubspot: "HubSpot",
  salesforce: "Salesforce",
  trello: "Trello",
  asana: "Asana",
  notioncalendar: "Notion Calendar",
};

/** Plain service name for an auth-config toolkit slug. */
function serviceLabel(slug: string): string {
  const known = SERVICE_LABELS[slug];
  if (known) return known;
  return slug.replace(/[_-]+/g, " ").replace(/\b\w/g, (character) => character.toUpperCase());
}

/**
 * Settings card for external integrations (Stage 25, Composio).
 * Progressive disclosure: connect with one key, expand to accounts and the
 * action catalog only when needed. The API key is write-only — it lands in
 * the OS keyring and is never displayed back.
 */
export function IntegrationsCard() {
  const {
    status,
    trial,
    accounts,
    toolkits,
    tools,
    loading,
    busy,
    error,
    keyNotice,
    lastTest,
    load,
    loadTrial,
    loadToolkits,
    loadCatalog,
    setKey,
    clearKey,
    test,
    connectService,
    toolkitAuth,
    loadToolkitAuth,
    connectWithKey,
    clearToolkitAuth,
    disconnect,
    setEnabled,
    clearError,
  } = useIntegrationStore();

  const [apiKey, setApiKey] = useState("");
  const [pendingLink, setPendingLink] = useState<{ url: string; label: string } | null>(null);
  const [linkNotice, setLinkNotice] = useState<string | null>(null);
  const [copiedLink, setCopiedLink] = useState(false);
  const [toolkitFilter, setToolkitFilter] = useState("");
  const [showCatalog, setShowCatalog] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  /** Toolkit slug whose key form is open (API-key services like Apify). */
  const [keyFormFor, setKeyFormFor] = useState<string | null>(null);
  const [connectedNotice, setConnectedNotice] = useState<string | null>(null);
  /** Services already configured on the Keres platform account (ADR-072). */
  const [readyServices, setReadyServices] = useState<Array<{ slug: string; label: string }>>([]);
  const [switchingMode, setSwitchingMode] = useState(false);

  useEffect(() => {
    void load();
    void loadTrial();
  }, [load, loadTrial]);

  // While any account is still settling on Composio's side, re-check on a
  // timer instead of leaving it stuck on "finishing". Capped so a wedged
  // connection can't poll forever; the user can always Refresh manually.
  const settlingPolls = useRef(0);
  const anySettling = accounts.some((account) => account.status === "connecting");
  useEffect(() => {
    if (!anySettling) {
      settlingPolls.current = 0;
      return;
    }
    const timer = setInterval(() => {
      settlingPolls.current += 1;
      if (settlingPolls.current > 24) {
        clearInterval(timer);
        return;
      }
      void load();
    }, 5000);
    return () => clearInterval(timer);
  }, [anySettling, accounts.length, load]);

  const configured = status?.configured === true;
  // ADR-072: managed is the default. A response without `mode` is a
  // pre-managed build/status and behaves exactly as before (BYO key).
  const managed = status?.mode === "managed";
  const health: ConnectorHealth = status?.health ?? "disconnected";

  async function chooseMode(next: "managed" | "byo") {
    setSwitchingMode(true);
    try {
      await setIntegrationMode(next);
      await load();
    } finally {
      setSwitchingMode(false);
    }
  }

  // Managed mode: every auth config the platform account already has becomes
  // a one-click service (Gmail, Slack, ...). No catalog search, no keys.
  useEffect(() => {
    if (!managed || !configured) {
      setReadyServices([]);
      return;
    }
    let cancelled = false;
    void listAuthConfigs(null)
      .then((configs: AuthConfig[]) => {
        if (cancelled) return;
        const byToolkit = new Map<string, string>();
        for (const config of configs) {
          const slug = config.toolkit?.trim().toLowerCase();
          if (!slug || byToolkit.has(slug)) continue;
          byToolkit.set(slug, serviceLabel(slug));
        }
        setReadyServices([...byToolkit.entries()].map(([slug, label]) => ({ slug, label })));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [managed, configured]);

  // ADR-039 taste-then-pay: connecting is free for everyone (the first
  // connect enrolls the monthly trial); RUNS are metered at execute, where
  // exhaustion opens the upgrade moment. No connect-time paywall remains —
  // the meter below and the modal carry the Pro story. Pre-existing setups
  // (saved key, no trial doc) keep working unlimited.
  const isFree = useIsKnownFree();
  const openUpgrade = useUpgradeStore((state) => state.open);
  // Grandfathering is backend-authoritative (trial state): the local
  // key/accounts check cannot tell a pre-existing setup apart from a trial
  // user who just connected — and the nudge must never promise "unlimited"
  // to a metered trial.
  const grandfathered = trial?.state === "grandfathered";
  const trialRunsLeft = trial?.state === "trial" ? Math.max(0, trial.quota - trial.used) : null;

  // Toolkit catalog for the service picker: loaded once per configured
  // session, silently in the background (the picker shows its own loading
  // state; the card never blocks on it).
  useEffect(() => {
    if (configured && toolkits.length === 0) void loadToolkits();
  }, [configured, toolkits.length, loadToolkits]);

  async function handleConnectKey(event: React.FormEvent) {
    event.preventDefault();
    clearError();
    const ok = await setKey(apiKey);
    if (ok) setApiKey("");
  }

  /** Methods completable by pasting a credential (never browser OAuth). */
  function keyableMethods(auth: ToolkitAuth) {
    return auth.methods.filter((method) =>
      ["API_KEY", "BEARER_TOKEN", "BASIC"].includes(method.mode.toUpperCase()),
    );
  }

  async function handleConnectService(toolkit: string) {
    clearError();
    setLinkNotice(null);
    setCopiedLink(false);
    setConnectedNotice(null);
    setKeyFormFor(null);
    clearToolkitAuth();
    // Ask the service how it signs in BEFORE choosing a flow: OAuth
    // services keep the one-click link, API-key services (Apify and
    // friends) get an inline key form instead of the old dead-end error.
    const auth = await loadToolkitAuth(toolkit.trim().toLowerCase());
    if (!auth) return;
    if (!auth.managedOauth && keyableMethods(auth).length > 0) {
      setKeyFormFor(auth.slug);
      return;
    }
    // Managed OAuth — or nothing recognizable, in which case the attempt
    // itself returns the backend's honest guidance as the error.
    await startLinkFlow(toolkit);
  }

  async function handleConnectWithKey(
    toolkit: string,
    mode: string,
    fields: Array<{ name: string; value: string }>,
  ) {
    const name = toolkitAuth?.name ?? toolkit;
    const account = await connectWithKey(toolkit, mode, fields);
    if (account) {
      setKeyFormFor(null);
      setConnectedNotice(
        `${name} connected — its actions are ready under Browse available actions below.`,
      );
      // Fresh names, not ids: the next connect of the same service shows ✓.
      void load();
    }
  }

  function handleCancelKeyForm() {
    setKeyFormFor(null);
    clearToolkitAuth();
  }

  async function startLinkFlow(toolkit: string) {
    const link = await connectService(toolkit.trim().toLowerCase());
    if (link) {
      setPendingLink({
        url: link.redirectUrl,
        label: `${link.toolkit} (${link.authConfigName})`,
      });
      // Opening here, immediately, is the whole point: the #1 failure was
      // a sign-in link that never reached a browser. When the automatic
      // open fails, say exactly why and copy the link so a manual paste
      // is one step, not a hunt.
      const result = await tryOpenExternalUrl(link.redirectUrl);
      if (!result.ok) {
        const copied = await copyText(link.redirectUrl);
        setCopiedLink(copied);
        setLinkNotice(
          `Couldn't open your browser automatically (${result.error ?? "blocked"}) — ` +
            (copied
              ? "the link is already copied, just paste it in your browser."
              : "use Copy link below, then paste it in your browser."),
        );
      }
    }
  }

  async function handleCopyLink() {
    if (!pendingLink) return;
    const ok = await copyText(pendingLink.url);
    setCopiedLink(ok);
    setLinkNotice(ok ? null : "Copy failed — long-press the URL below to copy it manually.");
  }

  async function handleOpenLink() {
    if (!pendingLink) return;
    setLinkNotice(null);
    const result = await tryOpenExternalUrl(pendingLink.url);
    if (!result.ok) {
      const copied = await copyText(pendingLink.url);
      setCopiedLink(copied);
      setLinkNotice(
        `Still couldn't open it (${result.error ?? "blocked"}) — ` +
          (copied
            ? "the link is already copied, just paste it in your browser."
            : "use Copy link below, then paste it in your browser."),
      );
    }
  }

  async function handleBrowse() {
    const next = !showCatalog;
    setShowCatalog(next);
    if (next) void loadCatalog(toolkitFilter || null);
  }

  if (loading && !status) {
    return (
      <Card data-testid="integrations-card">
        <CardBody>
          <p className="text-sm text-muted">Loading integrations…</p>
        </CardBody>
      </Card>
    );
  }

  return (
    <Card data-testid="integrations-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <PlugZap size={14} className="text-brand-500" aria-hidden="true" />
            External integrations
            {trial?.state === "trial" || trial?.state === "unenrolled" ? (
              <Badge>Free trial</Badge>
            ) : null}
          </span>
        }
        description={
          managed
            ? "Send finished task results to Slack, email, and other apps. One click to connect — no keys."
            : "Send finished task results to Slack, email, and other apps. Keys stay in your OS keyring."
        }
      />
      <CardBody className="space-y-4">
        <div className="grid gap-2 sm:grid-cols-2" role="radiogroup" aria-label="Integration mode">
          <button
            type="button"
            role="radio"
            aria-checked={managed}
            disabled={switchingMode}
            onClick={() => void chooseMode("managed")}
            className={`rounded-xl border p-3 text-left transition-colors ${
              managed
                ? "border-brand-500 bg-brand-500/5"
                : "border-line bg-surface hover:border-brand-500/40"
            }`}
            data-testid="integration-mode-managed"
          >
            <span className="block text-sm font-medium text-text">Keres-managed</span>
            <span className="mt-1 block text-xs text-muted">
              One-click services. No key or Composio account.
            </span>
          </button>
          <button
            type="button"
            role="radio"
            aria-checked={!managed}
            disabled={switchingMode}
            onClick={() => void chooseMode("byo")}
            className={`rounded-xl border p-3 text-left transition-colors ${
              !managed
                ? "border-brand-500 bg-brand-500/5"
                : "border-line bg-surface hover:border-brand-500/40"
            }`}
            data-testid="integration-mode-byo"
          >
            <span className="block text-sm font-medium text-text">My own Composio key</span>
            <span className="mt-1 block text-xs text-muted">
              Your project and quota. Key stays in this device&apos;s keyring.
            </span>
          </button>
        </div>
        {isFree && grandfathered ? (
          <p
            className="rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
            data-testid="integrations-grandfathered"
          >
            Connected before Pro — your setup keeps working, unlimited. New connections start a free
            trial.
          </p>
        ) : null}
        {isFree && !grandfathered && trial?.state === "unenrolled" ? (
          <p
            className="rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
            data-testid="trial-invite"
          >
            Connect any service free — every month includes 10 runs, then Pro for unlimited.
          </p>
        ) : null}
        {trialRunsLeft !== null ? (
          <div
            className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-surface2 p-3"
            data-testid="trial-meter"
          >
            <p className="text-xs text-muted">
              {trialRunsLeft > 0
                ? `${trialRunsLeft} of ${trial?.quota} free runs left — resets ${resetMonthName()}.`
                : "Free runs used up — upgrade to Pro for unlimited runs."}
            </p>
            {trialRunsLeft === 0 ? (
              <Button
                size="sm"
                onClick={() => openUpgrade("App integrations")}
                data-testid="trial-upgrade"
              >
                Upgrade to Pro
              </Button>
            ) : null}
          </div>
        ) : null}
        {error ? (
          <p className="text-sm text-danger-strong dark:text-danger" role="alert">
            {error}
          </p>
        ) : null}

        {health === "auth_required" ? (
          <div
            className="space-y-1.5 rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
            data-testid="auth-troubleshoot"
          >
            <p className="font-medium text-text">Composio rejected the saved key.</p>
            {status?.keyLen != null ? (
              <p>
                The saved key is only {status.keyLen} characters long. If that looks shorter than
                what the dashboard showed, the paste was cut off — re-copy the full value.
              </p>
            ) : null}
            <ul className="list-inside list-disc space-y-1">
              <li>
                Paste the full Platform project key (dashboard → Platform → your project → Settings
                → API keys) — not the “For you” key and not an MCP client key.
              </li>
              <li>
                If you made a scoped key, give it full project access (or use the default project
                key) — limited keys cannot set up service sign-ins.
              </li>
              <li>If it worked before, the key may have been revoked — create a fresh one.</li>
              <li>After saving a corrected key, press Test connection below.</li>
            </ul>
          </div>
        ) : null}

        {!configured ? (
          managed ? (
            <div
              className="space-y-2 rounded-lg border border-line bg-surface2 p-3 text-sm text-muted"
              data-testid="integrations-sign-in"
            >
              <p>Sign in to Keres to connect Gmail, Slack, and other apps — no keys or setup.</p>
              <Link
                to="/settings"
                className="inline-flex text-xs font-medium text-brand-600 hover:underline dark:text-brand-300"
              >
                Go to Settings → Account
              </Link>
            </div>
          ) : (
            <div className="space-y-3">
              <p className="rounded-lg border border-line bg-surface2 px-3 py-2 text-xs text-muted">
                External integrations are not configured yet. Add your Composio API key below.
              </p>
              <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
                Step 1 — get a Composio key (one time, about a minute)
              </h3>
              <ol className="list-decimal space-y-2 pl-5 text-sm text-text">
                <li>
                  Get your project key{" "}
                  <Button
                    type="button"
                    disabled={busy}
                    onClick={() => void tryOpenExternalUrl(COMPOSIO_KEY_PAGE_URL)}
                  >
                    Get your key
                  </Button>
                  <p className="mt-1 text-xs text-muted">
                    Composio → sign in → Platform → your project → Settings → API Keys.
                  </p>
                </li>
                <li>Copy the project API key (not the personal “For you” key).</li>
                <li>
                  Paste it here — extra spaces or quotes are cleaned automatically.
                  <form onSubmit={handleConnectKey} className="mt-2 flex flex-wrap items-end gap-2">
                    <Field label="Project API key" htmlFor="composio-key">
                      <Input
                        id="composio-key"
                        type="password"
                        value={apiKey}
                        onChange={(event) => setApiKey(event.target.value)}
                        placeholder="Paste the key"
                        autoComplete="off"
                        className="max-w-md"
                      />
                    </Field>
                    <Button type="submit" disabled={busy || apiKey.trim().length < 8}>
                      {busy ? "Connecting…" : "Save key"}
                    </Button>
                  </form>
                </li>
              </ol>
              <p className="text-xs text-muted">
                Stored in your OS keyring, never shown again. Afterwards every service below
                connects with one click — no more keys.
                {isFree
                  ? " Connecting apps needs Keres Pro — saving a key will ask you to upgrade."
                  : null}
              </p>
            </div>
          )
        ) : (
          <>
            {keyNotice ? (
              <p
                className="rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
                role="status"
              >
                {keyNotice}
              </p>
            ) : null}
            {!managed ? (
              <details
                className="rounded-lg border border-line bg-surface2/40 p-3"
                data-testid="integrations-advanced"
              >
                <summary className="cursor-pointer text-xs font-medium text-muted select-none">
                  Advanced — connection status and key
                </summary>
                <div className="mt-3 space-y-3">
                  <div
                    className="flex flex-wrap items-center gap-2"
                    data-testid="integrations-status"
                  >
                    <StatusDot
                      state={
                        health === "healthy" ? "ok" : health === "disconnected" ? "idle" : "error"
                      }
                      label={HEALTH_LABEL[health]}
                    />
                    <span className="text-xs text-muted">
                      {status?.accountCount ?? 0} connected account(s)
                      {lastTest !== null ? ` · last test saw ${lastTest}` : ""}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Button
                      type="button"
                      disabled={busy}
                      onClick={() => {
                        void test();
                      }}
                    >
                      {busy ? "Testing…" : "Test connection"}
                    </Button>
                    <Button
                      type="button"
                      disabled={busy}
                      onClick={() => {
                        void load();
                      }}
                    >
                      Refresh
                    </Button>
                    {confirmClear ? (
                      <>
                        <Button
                          type="button"
                          disabled={busy}
                          onClick={() => {
                            void clearKey().then((ok) => {
                              if (ok) setConfirmClear(false);
                            });
                          }}
                        >
                          Confirm disconnect
                        </Button>
                        <Button
                          type="button"
                          disabled={busy}
                          onClick={() => setConfirmClear(false)}
                        >
                          Keep
                        </Button>
                      </>
                    ) : (
                      <Button type="button" disabled={busy} onClick={() => setConfirmClear(true)}>
                        Disconnect key
                      </Button>
                    )}
                  </div>
                </div>
              </details>
            ) : null}

            <div>
              <h3 className="mb-2 text-xs font-semibold tracking-wide text-muted uppercase">
                Connected accounts
              </h3>
              {accounts.length === 0 ? (
                <p className="text-xs text-muted">
                  No accounts yet — connect a service below, then authorize in your browser.
                  Accounts connected on the Composio website appear here too.
                </p>
              ) : (
                <ul className="space-y-1.5" data-testid="integrations-accounts">
                  {accounts.map((account) => (
                    <AccountRow
                      key={account.id}
                      account={account}
                      busy={busy}
                      onToggle={() => {
                        void setEnabled(account.id, account.disabled).then(() => {
                          void load();
                        });
                      }}
                      onReconnect={() => void handleConnectService(account.toolkit)}
                      onDisconnect={() => {
                        void disconnect(account.id);
                      }}
                    />
                  ))}
                </ul>
              )}
            </div>

            {managed && readyServices.length > 0 ? (
              <div className="space-y-2" data-testid="ready-services">
                <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
                  Ready to connect
                </h3>
                <p className="-mt-1 text-xs text-muted">
                  These services are already set up for your Keres account. Pick one to sign in.
                </p>
                <div className="grid gap-2 sm:grid-cols-2">
                  {readyServices.map((service) => {
                    const connected = accounts.some(
                      (account) =>
                        account.toolkit.toLowerCase() === service.slug &&
                        account.status === "active" &&
                        !account.disabled,
                    );
                    return (
                      <button
                        key={service.slug}
                        type="button"
                        disabled={busy}
                        onClick={() => void handleConnectService(service.slug)}
                        className="flex items-center justify-between rounded-xl border border-line bg-surface px-3 py-2.5 text-left text-sm transition-colors hover:border-brand-500/40 focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-50"
                        data-testid={`ready-service-${service.slug}`}
                      >
                        <span className="font-medium text-text">{service.label}</span>
                        <span className="text-xs font-medium text-brand-600 dark:text-brand-300">
                          {connected ? "Connected" : "Connect"}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : null}

            <div className="space-y-2">
              <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
                {managed
                  ? readyServices.length > 0
                    ? "Connect another service"
                    : "Connect a service"
                  : "Step 2 — connect a service"}
              </h3>
              <p className="-mt-1 text-xs text-muted">
                {managed
                  ? "Pick a service and sign in in your browser. Nothing to install."
                  : "Browser sign-in opens automatically; key-based services ask for the key right here. No dashboard visits either way."}
              </p>
              {managed && readyServices.length > 0 ? null : (
                <div className="flex flex-wrap gap-2" data-testid="service-picker">
                  {POPULAR_SERVICES.map((service) => {
                    const connected = accounts.some(
                      (account) =>
                        account.toolkit.toLowerCase() === service.slug &&
                        account.status === "active" &&
                        !account.disabled,
                    );
                    return (
                      <Button
                        key={service.slug}
                        type="button"
                        disabled={busy}
                        onClick={() => void handleConnectService(service.slug)}
                        title={connected ? "Add another account" : `Connect ${service.label}`}
                      >
                        {connected ? `${service.label} ✓` : `Connect ${service.label}`}
                      </Button>
                    );
                  })}
                </div>
              )}
              <ServicePicker
                toolkits={toolkits}
                busy={busy}
                isConnected={(slug) =>
                  accounts.some(
                    (account) =>
                      account.toolkit.toLowerCase() === slug.toLowerCase() &&
                      account.status === "active" &&
                      !account.disabled,
                  )
                }
                onPick={(slug) => void handleConnectService(slug)}
              />
              {connectedNotice ? (
                <p className="text-xs text-text" role="status">
                  {connectedNotice}
                </p>
              ) : null}
              {keyFormFor && toolkitAuth && keyFormFor === toolkitAuth.slug ? (
                <KeyConnectPanel
                  auth={toolkitAuth}
                  methods={keyableMethods(toolkitAuth)}
                  busy={busy}
                  onConnect={(mode, fields) =>
                    void handleConnectWithKey(toolkitAuth.slug, mode, fields)
                  }
                  onCancel={handleCancelKeyForm}
                />
              ) : null}
              {pendingLink ? (
                <div className="space-y-2 text-xs text-muted" data-testid="connection-link">
                  <p>
                    Authorize {pendingLink.label} — your browser should have opened. After approving
                    there, come back and check:
                  </p>
                  <div className="flex flex-wrap gap-2">
                    <Button type="button" disabled={busy} onClick={() => void handleOpenLink()}>
                      Open sign-in page
                    </Button>
                    <Button type="button" disabled={busy} onClick={() => void handleCopyLink()}>
                      {copiedLink ? "Copied ✓" : "Copy link"}
                    </Button>
                    <Button
                      type="button"
                      disabled={busy || loading}
                      onClick={() => {
                        void load();
                      }}
                    >
                      {loading ? "Checking…" : "Check now"}
                    </Button>
                  </div>
                  {linkNotice ? (
                    <p role="status" className="text-warning-strong dark:text-warning">
                      {linkNotice}
                    </p>
                  ) : null}
                  <p className="break-all font-mono text-[11px]">{pendingLink.url}</p>
                </div>
              ) : null}
            </div>

            <div>
              <Button type="button" disabled={busy} onClick={() => void handleBrowse()}>
                {showCatalog ? "Hide action catalog" : "Browse available actions"}
              </Button>
              {showCatalog ? (
                <div className="mt-2 space-y-2" data-testid="integrations-catalog">
                  <div className="flex flex-wrap gap-2">
                    <Select
                      aria-label="Filter by service"
                      value={toolkitFilter}
                      onChange={(event) => {
                        setToolkitFilter(event.target.value);
                        void loadCatalog(event.target.value || null);
                      }}
                      className="max-w-xs"
                    >
                      <option value="">All services</option>
                      {toolkits.map((toolkit) => (
                        <option key={toolkit.slug} value={toolkit.slug}>
                          {toolkit.name}
                        </option>
                      ))}
                    </Select>
                  </div>
                  {tools.length === 0 ? (
                    <p className="text-xs text-muted">No actions found.</p>
                  ) : (
                    <ul className="max-h-64 space-y-1 overflow-y-auto">
                      {tools.map((tool) => (
                        <li
                          key={tool.slug}
                          className="flex flex-wrap items-center gap-2 rounded-lg bg-surface2 px-3 py-1.5 text-xs"
                        >
                          <span className="font-mono font-medium text-text">{tool.slug}</span>
                          <Badge tone={ACTION_TONES[tool.actionClass]}>{tool.actionClass}</Badge>
                          <span className="w-full truncate text-muted" title={tool.description}>
                            {tool.description}
                          </span>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              ) : null}
            </div>
          </>
        )}
      </CardBody>
    </Card>
  );
}

/**
 * One connected account in plain language. Technical slugs never reach the
 * user: "active" becomes Connected, transitional states become Finishing
 * (with automatic re-checks from the parent), expired/error become
 * Reconnect needed with a one-click fix. Pause/Resume maps onto the
 * administrative disabled switch, which is independent of the OAuth state.
 */
function AccountRow({
  account,
  busy,
  onToggle,
  onReconnect,
  onDisconnect,
}: {
  account: ConnectedAccount;
  busy: boolean;
  onToggle: () => void;
  onReconnect: () => void;
  onDisconnect: () => void;
}) {
  const usable = account.status === "active" && !account.disabled;
  const label =
    account.status === "connecting"
      ? "Finishing…"
      : usable
        ? "Connected"
        : account.status === "expired"
          ? "Reconnect needed"
          : account.disabled
            ? "Paused"
            : "Needs attention";
  const tone =
    account.status === "connecting"
      ? "info"
      : usable
        ? "success"
        : account.status === "error"
          ? "danger"
          : "warning";
  const needsReconnect = account.status === "expired" || account.status === "error";

  return (
    <li className="flex flex-wrap items-center gap-2 rounded-lg bg-surface2 px-3 py-2 text-xs">
      <span className="font-medium text-text">{account.toolkit}</span>
      <Badge tone={tone} testId={`account-status-${account.id}`}>
        {label}
      </Badge>
      {account.status === "connecting" ? (
        <span className="text-muted">
          Composio is finishing the connection — checking back shortly.
        </span>
      ) : null}
      <span className="ml-auto flex gap-2">
        {account.status === "connecting" ? null : needsReconnect ? (
          <button
            type="button"
            className="text-brand-600 hover:underline disabled:opacity-40 dark:text-brand-300"
            disabled={busy}
            onClick={onReconnect}
          >
            Reconnect
          </button>
        ) : (
          <button
            type="button"
            className="text-brand-600 hover:underline disabled:opacity-40 dark:text-brand-300"
            disabled={busy}
            onClick={onToggle}
          >
            {account.disabled || account.status === "inactive" ? "Resume" : "Pause"}
          </button>
        )}
        <button
          type="button"
          className="text-danger-strong hover:underline disabled:opacity-40 dark:text-danger"
          disabled={busy}
          onClick={onDisconnect}
        >
          Disconnect
        </button>
      </span>
    </li>
  );
}

/**
 * Inline key form for credential-scheme services (Apify and friends):
 * the provider's own field names render as inputs — secrets as password
 * fields — and the values leave state the moment the call settles.
 * Nothing here persists: the key travels once into Composio, which stores
 * it on the connection there.
 */
function KeyConnectPanel({
  auth,
  methods,
  busy,
  onConnect,
  onCancel,
}: {
  auth: ToolkitAuth;
  methods: ToolkitAuth["methods"];
  busy: boolean;
  onConnect: (mode: string, fields: Array<{ name: string; value: string }>) => void;
  onCancel: () => void;
}) {
  const [mode, setMode] = useState(methods[0]?.mode ?? "");
  const [values, setValues] = useState<Record<string, string>>({});
  const method = methods.find((candidate) => candidate.mode === mode) ?? methods[0];

  function submit(event: React.FormEvent) {
    event.preventDefault();
    if (!method || busy) return;
    const missing = method.fields.some(
      (field) => field.required && (values[field.name] ?? "").trim().length === 0,
    );
    if (missing) return;
    onConnect(
      method.mode,
      method.fields.map((field) => ({
        name: field.name,
        value: (values[field.name] ?? "").trim(),
      })),
    );
  }

  if (!method) return null;
  const hintUrl = method.hintUrl ?? auth.guideUrl ?? null;
  return (
    <form
      onSubmit={submit}
      className="space-y-3 rounded-lg border border-line bg-surface2 p-3"
      data-testid="key-connect-form"
    >
      <div className="space-y-1">
        <h4 className="text-sm font-medium text-text">Connect {auth.name}</h4>
        <p className="text-xs text-muted">
          {auth.name} signs in with {method.name.toLowerCase()} instead of a browser page — paste it
          below. It goes straight to Composio and lives on the connection there; Keres never saves
          it.
        </p>
      </div>
      {methods.length > 1 ? (
        <Field label="Sign-in method" htmlFor="key-connect-mode">
          <Select
            id="key-connect-mode"
            value={mode}
            onChange={(event) => setMode(event.target.value)}
            disabled={busy}
            className="max-w-xs"
          >
            {methods.map((candidate) => (
              <option key={candidate.mode} value={candidate.mode}>
                {candidate.name}
              </option>
            ))}
          </Select>
        </Field>
      ) : null}
      {method.fields.map((field) => (
        <Field
          key={field.name}
          label={`${field.label || field.name}${field.required ? " (required)" : " (optional)"}`}
          htmlFor={`key-connect-${field.name}`}
        >
          <Input
            id={`key-connect-${field.name}`}
            type={field.secret ? "password" : "text"}
            value={values[field.name] ?? ""}
            onChange={(event) =>
              setValues((current) => ({ ...current, [field.name]: event.target.value }))
            }
            autoComplete="off"
            spellCheck={false}
            disabled={busy}
            className="max-w-md"
          />
        </Field>
      ))}
      {hintUrl ? (
        <p className="text-xs text-muted">
          <button
            type="button"
            className="text-brand-600 hover:underline dark:text-brand-300"
            disabled={busy}
            onClick={() => void tryOpenExternalUrl(hintUrl)}
          >
            Where do I find this?
          </button>
        </p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={busy}>
          {busy ? "Connecting…" : `Connect ${auth.name}`}
        </Button>
        <Button type="button" disabled={busy} onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

/** Matches the backend's compaction: lowercase alphanumeric only, so
 * "Google Drive" finds "googledrive" while typing. */
function compactServiceName(raw: string): string {
  return raw.toLowerCase().replace(/[^a-z0-9]/g, "");
}

const PICKER_MATCH_LIMIT = 30;

/**
 * Searchable service picker: type a name, pick the service, connect with
 * one click. Replaces the old type-the-exact-slug field (the source of the
 * "service reference is invalid" reports) — only real catalog entries can
 * be submitted, and the backend resolves names to slugs anyway.
 */
function ServicePicker({
  toolkits,
  busy,
  isConnected,
  onPick,
}: {
  toolkits: ToolkitInfo[];
  busy: boolean;
  isConnected: (slug: string) => boolean;
  onPick: (slug: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);

  const matches = query.trim()
    ? toolkits.filter((toolkit) => {
        const want = compactServiceName(query);
        return (
          compactServiceName(toolkit.slug).includes(want) ||
          compactServiceName(toolkit.name).includes(want)
        );
      })
    : toolkits;
  const shown = matches.slice(0, PICKER_MATCH_LIMIT);
  const hiddenCount = matches.length - shown.length;

  function pick(slug: string) {
    setOpen(false);
    setQuery("");
    onPick(slug);
  }

  return (
    <div className="max-w-xs">
      <Field label="Another service" htmlFor="service-search">
        <div className="relative">
          <Input
            id="service-search"
            role="combobox"
            aria-expanded={open}
            aria-controls="service-search-list"
            aria-label="Search services"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setOpen(true);
            }}
            onFocus={() => setOpen(true)}
            onBlur={() => setOpen(false)}
            onKeyDown={(event) => {
              if (event.key === "Escape") setOpen(false);
              if (event.key === "Enter" && shown.length > 0) pick(shown[0].slug);
            }}
            placeholder={toolkits.length === 0 ? "Loading services…" : "Type a service name…"}
            autoComplete="off"
            disabled={busy}
          />
          {open && query.trim() && !busy ? (
            <ul
              id="service-search-list"
              role="listbox"
              aria-label="Matching services"
              className="absolute z-10 mt-1 max-h-56 w-full overflow-y-auto rounded-lg border border-line bg-surface shadow-lg"
            >
              {shown.length === 0 ? (
                <li className="px-3 py-2 text-xs text-muted">
                  No service matches — check the spelling.
                </li>
              ) : (
                shown.map((toolkit) => {
                  const connected = isConnected(toolkit.slug);
                  return (
                    <li key={toolkit.slug} role="option" aria-selected="false">
                      <button
                        type="button"
                        className="flex w-full items-center gap-2 px-3 py-2 text-left text-xs text-text hover:bg-surface2"
                        // Mousedown (not click): fires before the input's
                        // blur closes the list, so the pick always lands.
                        onMouseDown={(event) => {
                          event.preventDefault();
                          pick(toolkit.slug);
                        }}
                      >
                        <span className="font-medium">{toolkit.name}</span>
                        {connected ? <span className="text-muted">✓ connected</span> : null}
                      </button>
                    </li>
                  );
                })
              )}
              {hiddenCount > 0 ? (
                <li className="px-3 py-2 text-[11px] text-faint">
                  {hiddenCount} more — keep typing to narrow.
                </li>
              ) : null}
            </ul>
          ) : null}
        </div>
      </Field>
    </div>
  );
}
