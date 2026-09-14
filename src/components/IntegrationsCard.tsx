import { useEffect, useRef, useState } from "react";
import { PlugZap } from "lucide-react";

import { useIntegrationStore } from "../stores/integrationStore";
import { COMPOSIO_KEY_PAGE_URL } from "../services/integrations";
import { copyText, tryOpenExternalUrl } from "../services/opener";
import type {
  ConnectedAccount,
  ConnectorHealth,
  IntegrationActionClass,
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

/** One-click OAuth services. Slugs match Composio toolkit slugs. */
const POPULAR_SERVICES: Array<{ slug: string; label: string }> = [
  { slug: "slack", label: "Slack" },
  { slug: "gmail", label: "Gmail" },
  { slug: "outlook", label: "Outlook" },
  { slug: "discord", label: "Discord" },
  { slug: "github", label: "GitHub" },
  { slug: "notion", label: "Notion" },
];

/**
 * Settings card for external integrations (Stage 25, Composio).
 * Progressive disclosure: connect with one key, expand to accounts and the
 * action catalog only when needed. The API key is write-only — it lands in
 * the OS keyring and is never displayed back.
 */
export function IntegrationsCard() {
  const {
    status,
    accounts,
    toolkits,
    tools,
    loading,
    busy,
    error,
    keyNotice,
    lastTest,
    load,
    loadToolkits,
    loadCatalog,
    setKey,
    clearKey,
    test,
    connectService,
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

  useEffect(() => {
    void load();
  }, [load]);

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
  const health: ConnectorHealth = status?.health ?? "disconnected";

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

  async function handleConnectService(toolkit: string) {
    clearError();
    setLinkNotice(null);
    setCopiedLink(false);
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
          </span>
        }
        description="Send finished task results to Slack, email, and other apps. Keys stay in your OS keyring."
      />
      <CardBody className="space-y-4">
        <div className="flex flex-wrap items-center gap-2" data-testid="integrations-status">
          <StatusDot
            state={health === "healthy" ? "ok" : health === "disconnected" ? "idle" : "error"}
            label={HEALTH_LABEL[health]}
          />
          {configured ? (
            <span className="text-xs text-muted">
              {status?.accountCount ?? 0} connected account(s)
              {lastTest !== null ? ` · last test saw ${lastTest}` : ""}
            </span>
          ) : null}
        </div>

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
          <div className="space-y-3">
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
              Stored in your OS keyring, never shown again. Afterwards every service below connects
              with one click — no more keys.
            </p>
          </div>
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
                  <Button type="button" disabled={busy} onClick={() => setConfirmClear(false)}>
                    Keep
                  </Button>
                </>
              ) : (
                <Button type="button" disabled={busy} onClick={() => setConfirmClear(true)}>
                  Disconnect key
                </Button>
              )}
            </div>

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

            <div className="space-y-2">
              <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
                Step 2 — connect a service (OAuth, one click each)
              </h3>
              <p className="-mt-1 text-xs text-muted">
                Keres sets up each service&apos;s sign-in automatically — you just approve in your
                browser. No dashboard visits.
              </p>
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
