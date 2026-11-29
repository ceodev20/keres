import { useEffect } from "react";
import { Link } from "react-router-dom";
import { CheckCircle2, Download, Globe, TerminalSquare } from "lucide-react";

import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ProgressBar,
  SectionHeader,
} from "../components/ui";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { BROWSER_CHOICES, RUNTIME_ENGINE_LABELS } from "../lib/engines";
import { useEngineStore } from "../stores/engineStore";
import type { Engine } from "../types";

const ENGINES: Engine[] = ["chromium", "gecko", "camoufox"];

function choiceFor(engine: Engine) {
  return BROWSER_CHOICES.find((choice) => choice.id === engine);
}

/**
 * Plain-language browser installation (ADR-070 D4). A first-run user needs
 * browsers, not protocols: this page replaces the old "go to Diagnostics"
 * detour. Diagnostics keeps its own engine cards for developers.
 */
export function Browsers() {
  const descriptors = useEngineStore((state) => state.descriptors);
  const loading = useEngineStore((state) => state.loading);
  const installing = useEngineStore((state) => state.installing);
  const error = useEngineStore((state) => state.error);
  const loadAll = useEngineStore((state) => state.loadAll);
  const install = useEngineStore((state) => state.install);
  const clearError = useEngineStore((state) => state.clearError);
  const developerMode = useDeveloperMode();

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const installedCount = ENGINES.filter(
    (engine) => descriptors[engine]?.source !== undefined && descriptors[engine]?.source !== "none",
  ).length;

  return (
    <div className="space-y-5" data-testid="browsers-page">
      <SectionHeader
        title="Browsers"
        description="Keres runs real browsers. Install one here — every profile can use any of them."
        actions={
          developerMode ? (
            <Link
              to="/diagnostics"
              className="inline-flex items-center gap-1.5 text-xs font-medium text-brand-600 hover:text-brand-700 dark:text-brand-300"
            >
              <TerminalSquare size={13} aria-hidden="true" />
              Diagnostics
            </Link>
          ) : undefined
        }
      />

      {loading && installedCount === 0 ? (
        <Card>
          <CardBody>
            <p className="text-sm text-muted">Checking which browsers are installed…</p>
            <ProgressBar label="Looking for Chromium, Firefox, and Camoufox" />
          </CardBody>
        </Card>
      ) : null}

      {error ? (
        <Card className="border-danger/40 bg-danger/5" data-testid="browsers-error">
          <CardBody className="flex items-center gap-3 py-3">
            <p className="flex-1 text-sm text-text">{error}</p>
            <Button variant="ghost" size="sm" onClick={clearError}>
              Dismiss
            </Button>
          </CardBody>
        </Card>
      ) : null}

      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        {ENGINES.map((engine) => {
          const descriptor = descriptors[engine];
          const choice = choiceFor(engine);
          const available = descriptor?.source !== undefined && descriptor.source !== "none";
          const busy = installing === engine;
          return (
            <Card key={engine} data-testid={`browser-card-${engine}`}>
              <CardHeader
                title={
                  <span className="flex items-center gap-2">
                    <Globe size={15} className="text-brand-500" aria-hidden="true" />
                    {RUNTIME_ENGINE_LABELS[engine]}
                    {available ? (
                      <Badge tone="success">
                        <CheckCircle2 size={11} aria-hidden="true" /> Installed
                      </Badge>
                    ) : null}
                  </span>
                }
                description={choice?.tagline}
              />
              <CardBody className="space-y-4">
                <p className="text-sm leading-relaxed text-muted">{choice?.description}</p>
                <div className="flex items-center justify-between gap-3">
                  <p className="text-xs text-faint">
                    {available
                      ? descriptor?.version
                        ? `Version ${descriptor.version}`
                        : "Ready to use"
                      : "Not installed"}
                  </p>
                  <Button
                    size="sm"
                    disabled={busy || installing !== null}
                    onClick={() => void install(engine)}
                    data-testid={`browser-install-${engine}`}
                  >
                    {busy ? (
                      "Installing…"
                    ) : (
                      <>
                        <Download size={13} aria-hidden="true" />
                        {available ? "Reinstall" : "Install"}
                      </>
                    )}
                  </Button>
                </div>
              </CardBody>
            </Card>
          );
        })}
      </div>

      <Card>
        <CardBody className="text-xs leading-relaxed text-muted">
          Browsers download once and are shared by every profile. Profiles stay separate — cookies,
          logins, and storage never cross between them. Camoufox is part of Pro; installing it on a
          free plan shows the upgrade options.
        </CardBody>
      </Card>
    </div>
  );
}
