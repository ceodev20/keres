import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react";
import { Check, ChevronRight, KeyRound, Search, Trash2 } from "lucide-react";

import { Badge, Button, Field, Input, Modal, StatusDot } from "./ui";
import { catalogEntry, PROVIDER_CATALOG } from "../lib/providers";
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
                    <StatusDot state={status?.configured ? "ok" : "idle"} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium text-text">
                        {entry.label}
                      </span>
                      <span className="block truncate text-xs text-muted">{entry.tagline}</span>
                    </span>
                    {status?.configured ? (
                      <Badge tone="success">key saved</Badge>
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
  const disconnectProvider = useAgentStore((state) => state.disconnectProvider);
  const [selected, setSelected] = useState<AgentProviderKind | null>(initialKind);
  const [stage, setStage] = useState<"choose" | "key">(initialKind ? "key" : "choose");

  useEffect(() => {
    if (open) {
      setSelected(initialKind);
      setStage(initialKind ? "key" : "choose");
    }
  }, [open, initialKind]);

  const entry = selected ? catalogEntry(selected) : null;
  const configured = selected
    ? Boolean(providers.find((provider) => provider.providerId === selected)?.configured)
    : false;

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
          {configured ? (
            <p
              className="flex items-center gap-2 rounded-xl border border-success/30 bg-success/10 px-3 py-2 text-sm text-success-strong dark:text-success"
              data-testid="already-connected-note"
            >
              <Check size={14} aria-hidden="true" /> Connected — paste a new key to replace it, or
              disconnect below.
            </p>
          ) : null}
          <ConnectProviderFields kind={selected} />
          {configured ? (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => void disconnectProvider(selected)}
              data-testid="disconnect-provider"
            >
              <Trash2 size={12} aria-hidden="true" /> Disconnect {entry?.label}
            </Button>
          ) : null}
        </div>
      ) : null}
    </Modal>
  );
}
