import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react";
import { Check, ChevronRight, KeyRound, PlugZap, Search, Trash2 } from "lucide-react";

import { Badge, Button, ConfirmDialog, Field, Input, Modal, StatusDot } from "./ui";
import { catalogEntry, isProviderLive, PROVIDER_CATALOG } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import type { AdapterStatus, AgentProviderKind } from "../types";

function statusFor(providers: AdapterStatus[], id: AgentProviderKind): AdapterStatus | undefined {
  return providers.find((provider) => provider.providerId === id);
}

interface Group {
  title: string;
  hint?: string;
  ids: AgentProviderKind[];
}

const GROUPS: Group[] = [
  {
    title: "Popular",
    ids: PROVIDER_CATALOG.filter((entry) => entry.popular).map((entry) => entry.id),
  },
  {
    title: "On this machine",
    hint: "Runs locally — no API key needed",
    ids: PROVIDER_CATALOG.filter((entry) => entry.local).map((entry) => entry.id),
  },
  {
    title: "More providers",
    ids: PROVIDER_CATALOG.filter((entry) => !entry.popular && !entry.local).map(
      (entry) => entry.id,
    ),
  },
];

/**
 * Opencode-style provider picker: grouped rows, searchable once the list is
 * long. Selection alone never saves anything — the key step owns that.
 */
export function ProviderGrid({
  selected,
  onSelect,
  compact = false,
  detail,
}: {
  selected: AgentProviderKind | null;
  onSelect: (id: AgentProviderKind) => void;
  compact?: boolean;
  /** Rendered directly beneath the selected tile inside its group grid. */
  detail?: (id: AgentProviderKind) => ReactNode;
}) {
  const providers = useAgentStore((state) => state.providers);
  const [query, setQuery] = useState("");

  const visible = useMemo(() => {
    const query_ = query.trim().toLowerCase();
    if (!query_) return GROUPS;
    return GROUPS.map((group) => ({
      ...group,
      ids: group.ids.filter((id) => {
        const entry = catalogEntry(id);
        return (
          entry.label.toLowerCase().includes(query_) || entry.tagline.toLowerCase().includes(query_)
        );
      }),
    })).filter((group) => group.ids.length > 0);
  }, [query]);

  return (
    <div className="space-y-2" data-testid="provider-grid">
      {!compact || PROVIDER_CATALOG.length > 6 ? (
        <label className="relative block">
          <span className="sr-only">Search providers</span>
          <Search
            size={13}
            aria-hidden="true"
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-faint"
          />
          <Input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search providers…"
            className="pl-8"
            data-testid="provider-search"
          />
        </label>
      ) : null}
      {visible.map((group) => (
        <div key={group.title}>
          <p className="mb-1 mt-2 text-[11px] font-medium uppercase tracking-wide text-faint">
            {group.title}
            {group.hint ? (
              <span className="ml-1.5 normal-case text-faint">· {group.hint}</span>
            ) : null}
          </p>
          <div
            className="grid grid-cols-1 gap-1.5 sm:grid-cols-2"
            data-testid={`provider-group-${group.title.replace(/\s+/g, "-").toLowerCase()}`}
          >
            {group.ids.map((id) => {
              const entry = catalogEntry(id);
              const status = statusFor(providers, id);
              const live = isProviderLive(status);
              const unreachable = status?.configured === true && !live;
              return (
                <Fragment key={id}>
                  <button
                    type="button"
                    onClick={() => onSelect(id)}
                    className={`flex items-center gap-2.5 rounded-xl border px-3 py-2.5 text-left transition-all focus-visible:outline-2 focus-visible:outline-brand-500 ${
                      selected === id
                        ? "border-brand-500 bg-surface2"
                        : "border-line bg-surface hover:border-brand-500/40"
                    }`}
                    data-testid={`provider-choice-${id}`}
                  >
                    <StatusDot state={live ? "ok" : unreachable ? "error" : "idle"} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium text-text">
                        {entry.label}
                      </span>
                      <span className="block truncate text-xs text-muted">{entry.tagline}</span>
                    </span>
                    {live ? (
                      <Badge tone="success">key saved</Badge>
                    ) : unreachable ? (
                      <Badge tone="warning">not reachable</Badge>
                    ) : (
                      <ChevronRight size={13} aria-hidden="true" className="shrink-0 text-faint" />
                    )}
                  </button>
                  {selected === id && detail ? (
                    <div className="sm:col-span-2" data-testid={`provider-detail-${id}`}>
                      {detail(id)}
                    </div>
                  ) : null}
                </Fragment>
              );
            })}
          </div>
        </div>
      ))}
      {visible.length === 0 ? (
        <p className="py-4 text-center text-sm text-muted">No provider matches “{query}”.</p>
      ) : null}
    </div>
  );
}

/**
 * The key step rendered standalone so BOTH the modal and the agent wizard can
 * embed it: one API-key field (+ URL only when the kind needs it), save with
 * automatic connectivity test.
 */
export function ConnectProviderFields({
  kind,
  onConnected,
}: {
  kind: AgentProviderKind;
  onConnected?: () => void;
}) {
  const { connectProvider, providerBusyId, error } = useAgentStore();
  const entry = catalogEntry(kind);
  const status = useAgentStore((state) =>
    state.providers.find((provider) => provider.providerId === kind),
  );
  const [apiKey, setApiKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [result, setResult] = useState<string | null>(null);

  useEffect(() => {
    setApiKey("");
    setBaseUrl("");
    setResult(null);
  }, [kind]);

  const needsUrl = Boolean(entry.needsBaseUrl);
  const isLocal = Boolean(entry.local);
  // Local runtimes need no key; custom endpoints need a URL; cloud providers
  // need an actual key. Disabling Save with an empty key avoids the confusing
  // "API key must be 1–4096 characters" error when a provider is merely chosen.
  const canSave = isLocal ? true : needsUrl ? baseUrl.trim().length > 0 : apiKey.trim().length > 0;

  async function handleConnect() {
    // Local runtimes need no key: an empty string stores the backend
    // placeholder; custom endpoints require both fields; cloud = key only.
    const line = await connectProvider(
      kind,
      apiKey,
      needsUrl || isLocal ? (needsUrl ? baseUrl.trim() : null) : undefined,
    );
    if (line) {
      setResult(line);
      setApiKey("");
      onConnected?.();
    }
  }

  return (
    <div className="space-y-3" data-testid={`connect-fields-${kind}`}>
      {isLocal ? (
        <p className="text-xs text-muted" data-testid={`local-note-${kind}`}>
          Keres will use this machine's {entry.label} server at its default address. Make sure it is
          running.
        </p>
      ) : (
        <Field
          label={`Paste your ${entry.label} API key`}
          htmlFor={`connect-key-${kind}`}
          hint={entry.keyUrl ? "You can create one in your provider dashboard." : undefined}
        >
          <Input
            id={`connect-key-${kind}`}
            type="password"
            autoComplete="off"
            value={apiKey}
            onChange={(event) => setApiKey(event.target.value)}
            placeholder="Paste the key — it is stored in this machine's credential vault"
            data-testid={`connect-key-${kind}`}
          />
        </Field>
      )}
      {needsUrl ? (
        <Field label="Endpoint base URL" htmlFor={`connect-url-${kind}`}>
          <Input
            id={`connect-url-${kind}`}
            value={baseUrl}
            onChange={(event) => setBaseUrl(event.target.value)}
            placeholder="https://your-endpoint/v1"
            data-testid={`connect-url-${kind}`}
          />
        </Field>
      ) : null}
      <div className="flex items-center gap-2">
        <Button
          size="sm"
          disabled={!canSave || providerBusyId === kind}
          onClick={() => void handleConnect()}
          data-testid={`connect-save-${kind}`}
        >
          <KeyRound size={12} aria-hidden="true" />
          {providerBusyId === kind ? "Connecting…" : isLocal ? "Connect" : "Save & connect"}
        </Button>
        {result ? (
          <p
            className={`text-xs ${
              result.startsWith("Connected")
                ? "text-success-strong dark:text-success"
                : "text-danger-strong dark:text-danger"
            }`}
            role="status"
            data-testid={`connect-result-${kind}`}
          >
            {result}
          </p>
        ) : null}
      </div>
      {!result && error && !providerBusyId ? (
        <p className="text-xs text-danger-strong dark:text-danger">{error}</p>
      ) : null}
      {status?.error ? (
        <p className="text-xs text-danger-strong dark:text-danger">{status.error}</p>
      ) : null}
    </div>
  );
}

/**
 * One provider's full management: save/replace key, test, endpoint URL for
 * custom kinds, disconnect. Save and Test are SEPARATE steps on purpose —
 * replacing a key must give explicit "saved" feedback even when the
 * connection test itself fails (e.g. no network), so the user always knows
 * the new key replaced the old one.
 */
export function ProviderManagePanel({
  status,
  kind,
}: {
  /** Present when the provider is already known (connected or errored). */
  status?: AdapterStatus;
  /** Required only when the provider has no status row yet (fresh pick). */
  kind?: AgentProviderKind;
}) {
  const id = status?.providerId ?? kind;
  const {
    configureProvider,
    testProvider,
    setProviderBaseUrl,
    setProviderModel,
    setProviderDefault,
    disconnectProvider,
    providerBusyId,
    error,
  } = useAgentStore();
  const [apiKey, setApiKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [savedNote, setSavedNote] = useState<string | null>(null);
  const [testNote, setTestNote] = useState<string | null>(null);
  const [testOk, setTestOk] = useState(false);
  const [disconnectOpen, setDisconnectOpen] = useState(false);
  const [modelChoice, setModelChoice] = useState("");

  useEffect(() => {
    setApiKey("");
    setBaseUrl("");
    setSavedNote(null);
    setTestNote(null);
    setTestOk(false);
    setModelChoice(status?.selectedModel ?? "");
  }, [id, status?.selectedModel]);

  if (!id) return null;
  const entry = catalogEntry(id);
  const configured = Boolean(status?.configured);
  // Saved credentials with a failed live probe (Ollama not running, a
  // rejected key, no network) are NOT connected — say so plainly instead
  // of showing the green "Connected." note next to the probe error.
  const live = isProviderLive(status);
  const needsUrl = Boolean(entry.needsBaseUrl);
  const isLocal = Boolean(entry.local);
  const busy = providerBusyId === id;
  // Custom endpoints need BOTH a URL and a key; local runtimes need
  // neither (an empty key stores the backend placeholder); cloud = key.
  const canSave = isLocal
    ? true
    : needsUrl
      ? baseUrl.trim().length > 0 && apiKey.trim().length > 0
      : apiKey.trim().length > 0;

  async function handleSave() {
    setSavedNote(null);
    setTestNote(null);
    const target = id as AgentProviderKind;
    if (needsUrl) {
      const ok = await configureProvider(target, apiKey);
      if (ok) await setProviderBaseUrl(target, baseUrl.trim());
      if (ok) {
        setApiKey("");
        setSavedNote(
          configured
            ? "Key and endpoint saved — they replace the previous ones."
            : "Key and endpoint saved. Test the connection below to confirm.",
        );
      }
      return;
    }
    const ok = await configureProvider(target, isLocal ? "" : apiKey);
    if (ok) {
      setApiKey("");
      setSavedNote(
        configured
          ? "Key saved — it replaces the previous key."
          : "Key saved. Test the connection below to confirm it works.",
      );
    }
  }

  async function handleTest() {
    setTestNote(null);
    const line = await testProvider(id as AgentProviderKind);
    if (!line) {
      setTestOk(false);
      setTestNote("No answer from the test — try again.");
      return;
    }
    setTestOk(line.startsWith("Connection ready"));
    setTestNote(line);
  }

  async function handleSaveUrl() {
    if (!baseUrl.trim()) return;
    await setProviderBaseUrl(id as AgentProviderKind, baseUrl.trim());
  }

  return (
    <div className="space-y-3" data-testid={`provider-manage-panel-${id}`}>
      {live ? (
        <p
          className="flex items-center gap-2 rounded-xl border border-success/30 bg-success/10 px-3 py-2 text-xs text-success-strong dark:text-success"
          data-testid={`provider-connected-note-${id}`}
        >
          <Check size={13} aria-hidden="true" />
          Connected. Paste a new key below and Save to replace it — the new key takes effect on the
          next run.
        </p>
      ) : null}
      {configured && !live ? (
        <p
          className="flex items-center gap-2 rounded-xl border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-warning-strong dark:text-warning"
          data-testid={`provider-unreachable-note-${id}`}
        >
          Saved, but Keres can't reach it right now �?" start the server (or check the key) and Test
          the connection below.
        </p>
      ) : null}

      {configured ? (
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <Badge tone={status?.isDefault ? "success" : "neutral"}>
            {status?.isDefault ? "Default provider" : "Fallback available"}
          </Badge>
          <Button
            size="sm"
            variant="ghost"
            disabled={busy || status?.isDefault}
            onClick={() => void setProviderDefault(id as AgentProviderKind)}
            data-testid={`provider-default-${id}`}
          >
            {status?.isDefault ? "This is the default" : "Make default"}
          </Button>
          {status?.isDefault ? (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => void setProviderDefault(null)}
            >
              Clear default
            </Button>
          ) : null}
        </div>
      ) : null}

      {isLocal ? (
        <p className="text-xs text-muted">
          Keres will use this machine's {entry.label} server at its default address. Make sure it is
          running, then Save and Test below.
        </p>
      ) : (
        <Field
          label={configured ? `New ${entry.label} API key` : `${entry.label} API key`}
          htmlFor={`provider-key-${id}`}
          hint={entry.keyUrl ? "Create one in your provider dashboard." : undefined}
        >
          <Input
            id={`provider-key-${id}`}
            type="password"
            autoComplete="off"
            value={apiKey}
            onChange={(event) => setApiKey(event.target.value)}
            placeholder={
              configured ? "Paste the replacement key" : "Paste the key — stored on this machine"
            }
            data-testid={`provider-key-${id}`}
          />
        </Field>
      )}

      <div className="flex flex-wrap items-center gap-2">
        <Button
          size="sm"
          disabled={!canSave || busy}
          onClick={() => void handleSave()}
          data-testid={`provider-save-${id}`}
        >
          <KeyRound size={12} aria-hidden="true" />
          {busy ? "Saving…" : configured ? "Save new key" : "Save key"}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={!configured || busy}
          onClick={() => void handleTest()}
          data-testid={`provider-test-${id}`}
          title={configured ? "Check the saved key against the provider" : "Save a key first"}
        >
          <PlugZap size={12} aria-hidden="true" />
          {busy ? "Testing…" : "Test connection"}
        </Button>
        {configured && !isLocal ? (
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setDisconnectOpen(true)}
            data-testid={`provider-disconnect-${id}`}
          >
            <Trash2 size={12} aria-hidden="true" /> Disconnect
          </Button>
        ) : null}
      </div>

      {savedNote ? (
        <p className="text-xs text-success-strong dark:text-success" role="status">
          {savedNote}
        </p>
      ) : null}
      {testNote ? (
        <p
          className={`text-xs ${testOk ? "text-success-strong dark:text-success" : "text-danger-strong dark:text-danger"}`}
          role="status"
          data-testid={`provider-test-result-${id}`}
        >
          {testNote}
        </p>
      ) : null}
      {!savedNote && !testNote && error && !busy ? (
        <p className="text-xs text-danger-strong dark:text-danger">{error}</p>
      ) : null}
      {status?.error ? (
        <p className="text-xs text-danger-strong dark:text-danger">{status.error}</p>
      ) : null}

      {needsUrl ? (
        <Field
          label="Endpoint base URL"
          htmlFor={`provider-url-${id}`}
          hint="Changing the URL applies immediately to the next run."
        >
          <div className="flex gap-2">
            <Input
              id={`provider-url-${id}`}
              value={baseUrl}
              onChange={(event) => setBaseUrl(event.target.value)}
              placeholder="https://your-endpoint/v1"
              data-testid={`provider-url-${id}`}
            />
            <Button
              variant="secondary"
              size="sm"
              disabled={!baseUrl.trim() || busy}
              onClick={() => void handleSaveUrl()}
              data-testid={`provider-save-url-${id}`}
            >
              Save URL
            </Button>
          </div>
        </Field>
      ) : null}

      {isLocal && configured ? (
        <p className="text-xs text-faint">
          {PROVIDER_CATALOG.find((candidate) => candidate.id === id)?.tagline ?? ""}
        </p>
      ) : null}

      {configured && status && status.models.length > 0 ? (
        <Field
          label="Model"
          htmlFor={`provider-model-${id}`}
          hint="Runs use this model. Without a choice, Keres takes the first model the provider lists — which is not always one your plan can run."
        >
          <div className="flex gap-2">
            <select
              id={`provider-model-${id}`}
              value={modelChoice}
              onChange={(event) => setModelChoice(event.target.value)}
              className="min-w-0 flex-1 rounded-lg border border-line bg-surface px-3 py-2 text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
              data-testid={`provider-model-${id}`}
            >
              <option value="">
                {status.models.length > 400
                  ? `First listed of ${status.models.length} (not recommended)`
                  : "First listed (provider default)"}
              </option>
              {status.models.map((candidate) => (
                <option key={candidate.id} value={candidate.id}>
                  {candidate.id}
                </option>
              ))}
            </select>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || modelChoice === (status.selectedModel ?? "")}
              onClick={() => void setProviderModel(id as AgentProviderKind, modelChoice || null)}
              data-testid={`provider-save-model-${id}`}
            >
              Save model
            </Button>
          </div>
        </Field>
      ) : null}

      <ConfirmDialog
        open={disconnectOpen}
        onClose={() => setDisconnectOpen(false)}
        onConfirm={() => {
          setDisconnectOpen(false);
          void disconnectProvider(id as AgentProviderKind);
        }}
        title={`Disconnect ${entry.label}?`}
        confirmLabel="Yes, disconnect"
        message={
          <>
            The saved key is removed from this machine's vault. Agents using {entry.label} will not
            run until you connect again.
          </>
        }
      />
    </div>
  );
}

/** Full connect flow as a modal: choose a provider → paste one key → done. */
export function ConnectProviderModal({
  open,
  onClose,
  initialKind = null,
}: {
  open: boolean;
  onClose: () => void;
  initialKind?: AgentProviderKind | null;
}) {
  const providers = useAgentStore((state) => state.providers);
  const [selected, setSelected] = useState<AgentProviderKind | null>(initialKind);
  const [stage, setStage] = useState<"choose" | "key">(initialKind ? "key" : "choose");

  useEffect(() => {
    if (open) {
      setSelected(initialKind);
      setStage(initialKind ? "key" : "choose");
    }
  }, [open, initialKind]);

  const entry = selected ? catalogEntry(selected) : null;
  const status = selected
    ? providers.find((provider) => provider.providerId === selected)
    : undefined;

  return (
    <Modal
      open={open}
      onClose={onClose}
      wide
      title={
        stage === "choose" ? (
          "Connect an AI provider"
        ) : (
          <button
            type="button"
            className="cursor-pointer text-brand-600 hover:underline dark:text-brand-300"
            onClick={() => setStage("choose")}
            data-testid="back-to-providers"
          >
            ← {entry?.label}
          </button>
        )
      }
      footer={
        stage === "key" && selected ? (
          <p className="text-xs text-faint">
            Keys are stored in this machine's OS credential vault and are never shown again.
          </p>
        ) : null
      }
    >
      {stage === "choose" ? (
        <ProviderGrid
          selected={selected}
          onSelect={(id) => {
            setSelected(id);
            setStage("key");
          }}
        />
      ) : null}

      {stage === "key" && selected ? (
        <div className="space-y-4" data-testid="connect-stage">
          <ProviderManagePanel status={status} kind={selected} />
        </div>
      ) : null}
    </Modal>
  );
}
