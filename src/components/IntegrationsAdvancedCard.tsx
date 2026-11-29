import { useEffect, useState } from "react";
import { KeyRound, Loader2, PlugZap } from "lucide-react";

import { getIntegrationMode, setIntegrationMode } from "../services/integrations";
import { tryOpenExternalUrl } from "../services/opener";
import { useIntegrationStore } from "../stores/integrationStore";
import { Button, Card, CardBody, CardHeader, Field, Input, StatusDot, toast } from "./ui";
import { COMPOSIO_KEY_PAGE_URL } from "../services/integrations";

/**
 * Developer Mode card (ADR-072): choose Keres-managed integrations (the
 * default — no key on the device) or your own Composio project key for full
 * control and self-paid usage. The agency surface never shows this.
 */
export function IntegrationsAdvancedCard() {
  const status = useIntegrationStore((state) => state.status);
  const busy = useIntegrationStore((state) => state.busy);
  const error = useIntegrationStore((state) => state.error);
  const keyNotice = useIntegrationStore((state) => state.keyNotice);
  const load = useIntegrationStore((state) => state.load);
  const setKey = useIntegrationStore((state) => state.setKey);
  const clearKey = useIntegrationStore((state) => state.clearKey);
  const test = useIntegrationStore((state) => state.test);

  const [mode, setMode] = useState<"auto" | "managed" | "byo">("auto");
  const [apiKey, setApiKey] = useState("");
  const [savingMode, setSavingMode] = useState(false);

  useEffect(() => {
    void getIntegrationMode()
      .then(setMode)
      .catch(() => undefined);
    void load();
  }, [load]);

  async function chooseMode(next: "managed" | "byo") {
    setSavingMode(true);
    try {
      await setIntegrationMode(next);
      setMode(next);
      await load();
      toast(
        "success",
        next === "managed" ? "Using Keres-managed integrations." : "Using your own Composio key.",
      );
    } catch (cause) {
      toast(
        "error",
        cause instanceof Error ? cause.message : "Could not change the integration mode.",
      );
    } finally {
      setSavingMode(false);
    }
  }

  const managed = status?.mode !== "byo" && mode !== "byo";

  return (
    <Card data-testid="integrations-advanced-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <PlugZap size={14} className="text-brand-500" aria-hidden="true" />
            App integration account
          </span>
        }
        description="Managed uses Keres' platform account — nothing to paste. Your own key is for developers who want self-paid usage and their own Composio project."
      />
      <CardBody className="space-y-4">
        <div className="grid gap-2 sm:grid-cols-2">
          <button
            type="button"
            aria-pressed={managed}
            disabled={savingMode}
            onClick={() => void chooseMode("managed")}
            className={`rounded-xl border p-3 text-left text-sm transition-colors ${
              managed
                ? "border-brand-500 bg-brand-500/5"
                : "border-line bg-surface hover:border-brand-500/40"
            }`}
            data-testid="integration-mode-managed"
          >
            <p className="font-medium text-text">Keres-managed (recommended)</p>
            <p className="mt-1 text-xs text-muted">
              Connect Gmail, Slack, and more with one click. No Composio account or API key.
            </p>
          </button>
          <button
            type="button"
            aria-pressed={!managed}
            disabled={savingMode}
            onClick={() => void chooseMode("byo")}
            className={`rounded-xl border p-3 text-left text-sm transition-colors ${
              !managed
                ? "border-brand-500 bg-brand-500/5"
                : "border-line bg-surface hover:border-brand-500/40"
            }`}
            data-testid="integration-mode-byo"
          >
            <p className="font-medium text-text">Use your own Composio key</p>
            <p className="mt-1 text-xs text-muted">
              Your project, your quota. The key stays in this machine's OS keyring.
            </p>
          </button>
        </div>

        {!managed ? (
          <div className="space-y-3" data-testid="byo-key-section">
            <div className="flex flex-wrap items-center gap-2">
              <StatusDot
                state={status?.configured ? "ok" : "idle"}
                label={status?.configured ? "Key saved" : "No key saved"}
              />
              <Button
                type="button"
                size="sm"
                disabled={busy}
                onClick={() => void tryOpenExternalUrl(COMPOSIO_KEY_PAGE_URL)}
              >
                <KeyRound size={12} aria-hidden="true" /> Get your key
              </Button>
              {status?.configured ? (
                <>
                  <Button type="button" size="sm" disabled={busy} onClick={() => void test()}>
                    {busy ? "Testing…" : "Test"}
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    disabled={busy}
                    onClick={() => void clearKey()}
                  >
                    Remove key
                  </Button>
                </>
              ) : null}
            </div>
            <form
              className="flex flex-wrap items-end gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                void setKey(apiKey).then((ok) => {
                  if (ok) setApiKey("");
                });
              }}
            >
              <Field label="Composio project API key" htmlFor="advanced-composio-key">
                <Input
                  id="advanced-composio-key"
                  type="password"
                  value={apiKey}
                  onChange={(event) => setApiKey(event.target.value)}
                  placeholder="Paste the project key"
                  autoComplete="off"
                  className="max-w-md"
                />
              </Field>
              <Button type="submit" disabled={busy || apiKey.trim().length < 8}>
                {busy ? <Loader2 size={12} className="animate-spin" aria-hidden="true" /> : null}
                Save key
              </Button>
            </form>
            <p className="text-xs text-muted">
              The key travels once into the OS keyring; it is never shown again or written to logs.
            </p>
            {keyNotice ? (
              <p
                className="rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
                role="status"
              >
                {keyNotice}
              </p>
            ) : null}
          </div>
        ) : (
          <p className="text-xs text-muted" data-testid="managed-mode-note">
            Connections are stored in your Keres account by the platform. Free includes 10 app
            actions a month; Pro is unlimited.
          </p>
        )}

        {error ? (
          <p className="text-sm text-danger-strong dark:text-danger" role="alert">
            {error}
          </p>
        ) : null}
      </CardBody>
    </Card>
  );
}
