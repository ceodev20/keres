import { useEffect, useState } from "react";
import { Cloud, CloudOff, Download, RefreshCw, Upload } from "lucide-react";

import { toKeresError } from "../lib/errors";
import { openUpgradeForEntitlement, useIsKnownFree } from "../lib/entitlement";
import { useUpgradeStore } from "../stores/upgradeStore";
import {
  backupNowToKoofr,
  connectKoofr,
  disconnectKoofr,
  downloadFromKoofr,
  getKoofrStatus,
  listKoofrBackups,
  testKoofr,
} from "../services/koofr";
import { openExternalUrl } from "../services/opener";
import { logError, logInfo } from "../services/logger";
import type { KoofrRemoteFile, KoofrStatus } from "../types";
import { Badge, Button, Card, CardBody, CardHeader, Field, Input, Switch } from "./ui";

async function pickSaveFile(defaultName: string): Promise<string | null> {
  const mod: unknown = await import("@tauri-apps/plugin-dialog");
  const dlg = mod as { save: (opts: unknown) => Promise<string | null> };
  return dlg.save({
    defaultPath: defaultName,
    filters: [{ name: "Keres backup", extensions: ["kbackup"] }],
  });
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[unit]}`;
}

/**
 * Optional Koofr backup sync (Settings → Backup sync).
 *
 * Manual by design: connect with email + app password, back up to Koofr on
 * demand, download remote backups to restore. No automatic sync, no
 * background uploads — the card says so explicitly.
 */
export function KoofrCard() {
  const [status, setStatus] = useState<KoofrStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [email, setEmail] = useState("");
  const [appPassword, setAppPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [encrypt, setEncrypt] = useState(true);
  const [uploadPassword, setUploadPassword] = useState("");
  const [remoteFiles, setRemoteFiles] = useState<KoofrRemoteFile[]>([]);
  const [message, setMessage] = useState<{ kind: "success" | "error"; text: string } | null>(null);

  // ADR-038: sync is Pro. The card, instructions, and status stay visible —
  // only linking a NEW account opens the upgrade moment. A linked account
  // keeps working (grandfathered).
  const isFree = useIsKnownFree();
  const openUpgrade = useUpgradeStore((state) => state.open);

  async function refresh() {
    try {
      const next = await getKoofrStatus();
      setStatus(next);
      if (next.connected) {
        setRemoteFiles(await listKoofrBackups().catch(() => []));
      } else {
        setRemoteFiles([]);
      }
    } catch (cause) {
      setMessage({ kind: "error", text: toKeresError(cause).message });
    }
  }

  useEffect(() => {
    let cancelled = false;
    (async () => {
      setLoading(true);
      await refresh().catch(() => undefined);
      if (!cancelled) setLoading(false);
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  async function run(label: string, task: () => Promise<string | null>) {
    setBusy(true);
    setMessage(null);
    try {
      const text = await task();
      if (text) setMessage({ kind: "success", text });
      logInfo(`koofr ${label}`);
    } catch (cause) {
      // Plan refusal is never a dead-end error line: the upgrade moment
      // carries the price and the checkout. Covers the states the instant
      // pre-gate can't see (signed out, status loading, stale snapshot).
      if (openUpgradeForEntitlement(cause, "Cross-device sync")) {
        return;
      }
      const error = toKeresError(cause);
      setMessage({ kind: "error", text: error.message });
      logError(`koofr ${label} failed`, error.code);
    } finally {
      setBusy(false);
    }
  }

  async function handleConnect() {
    if (email.trim() === "" || appPassword.trim() === "") {
      setMessage({ kind: "error", text: "Enter your Koofr email address and an app password." });
      return;
    }
    if (isFree) {
      openUpgrade("Cross-device sync");
      return;
    }
    await run("connected", async () => {
      const next = await connectKoofr(email.trim(), appPassword.trim());
      setAppPassword("");
      setStatus(next);
      setRemoteFiles(await listKoofrBackups().catch(() => []));
      return `Connected as ${next.email}.`;
    });
  }

  async function handleBackupNow() {
    if (encrypt && uploadPassword.trim() === "") {
      setMessage({ kind: "error", text: "Set an upload password, or turn encryption off." });
      return;
    }
    await run("backup uploaded", async () => {
      const result = await backupNowToKoofr(encrypt, encrypt ? uploadPassword : null);
      setUploadPassword("");
      setRemoteFiles(await listKoofrBackups().catch(() => []));
      return `Backed up to Koofr as ${result.name} (${formatBytes(result.bytes)}).`;
    });
  }

  async function handleDownload(name: string) {
    const dest = await pickSaveFile(name).catch(() => null);
    if (!dest) return;
    await run("downloaded", async () => {
      await downloadFromKoofr(name, dest);
      return `Downloaded ${name}. Restore it from the Backups page.`;
    });
  }

  if (loading && !status) {
    return (
      <div className="rounded-lg border border-line bg-surface p-5 shadow-sm">
        <p className="text-sm text-muted">Loading backup sync…</p>
      </div>
    );
  }

  const connected = status?.connected === true;

  return (
    <section
      className="space-y-4 rounded-lg border border-line bg-surface p-5 shadow-sm"
      data-testid="koofr-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="flex items-center gap-2 text-base font-semibold text-text">
            {connected ? (
              <Cloud size={14} className="text-brand-500" aria-hidden="true" />
            ) : (
              <CloudOff size={14} className="text-brand-500" aria-hidden="true" />
            )}
            Backup sync <Badge>Optional</Badge>
            {isFree && !connected ? <Badge>Pro</Badge> : null}
          </h2>
          <p className="mt-1 text-xs text-muted">
            Keep copies of your backups in your own Koofr storage. Manual: you decide when to upload
            or download — Keres never syncs automatically.
          </p>
        </div>
        {connected ? (
          <span className="rounded-full bg-success/10 px-2 py-0.5 text-xs font-medium text-success-strong dark:text-success">
            {status?.email}
          </span>
        ) : null}
      </header>

      {connected && isFree ? (
        <p
          className="rounded-lg border border-line bg-surface2 p-3 text-xs text-muted"
          data-testid="koofr-grandfathered"
        >
          Linked before Pro — your sync keeps working. Linking another account needs Keres Pro.
        </p>
      ) : null}

      {!connected ? (
        <div className="space-y-3 text-sm">
          <ol className="list-inside list-decimal space-y-1.5 text-xs leading-relaxed text-muted">
            <li>
              <button
                type="button"
                className="font-medium text-brand-600 hover:underline dark:text-brand-300"
                onClick={() => void openExternalUrl("https://koofr.net/")}
              >
                Open koofr.net
              </button>{" "}
              and sign in (or create a free account).
            </li>
            <li>
              In Koofr, open your account menu → <strong>Preferences</strong> →{" "}
              <strong>App passwords</strong> and generate a new one named “Keres”.
            </li>
            <li>
              Copy the app password it shows — it is not your login password, and Koofr shows it
              only once.
            </li>
            <li>Paste your Koofr email and the app password below and connect.</li>
          </ol>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Koofr email" htmlFor="koofr-email">
              <Input
                id="koofr-email"
                type="email"
                value={email}
                onChange={(event) => setEmail(event.target.value)}
                placeholder="you@example.com"
                autoComplete="email"
              />
            </Field>
            <Field label="App password" htmlFor="koofr-app-password">
              <Input
                id="koofr-app-password"
                type="password"
                value={appPassword}
                onChange={(event) => setAppPassword(event.target.value)}
                placeholder="Paste from Koofr"
                autoComplete="new-password"
              />
            </Field>
          </div>
          <p className="text-xs text-faint">
            The app password is saved in your OS keyring and verified with Koofr before anything is
            stored. A typo can never lock you out — failed logins save nothing.
            {isFree ? " Linking Koofr needs Keres Pro." : null}
          </p>
          <Button onClick={() => void handleConnect()} disabled={busy}>
            {busy ? "Connecting…" : "Connect Koofr"}
          </Button>
        </div>
      ) : (
        <div className="space-y-4">
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                void run("connection ok", async () => {
                  const report = await testKoofr();
                  return `Koofr is reachable — ${report.remoteFiles} backup(s) stored.`;
                })
              }
              disabled={busy}
            >
              <RefreshCw size={13} aria-hidden="true" className="mr-1.5 inline" />
              Test connection
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                void run("disconnected", async () => {
                  await disconnectKoofr();
                  setStatus({ connected: false, email: null });
                  setRemoteFiles([]);
                  return "Koofr disconnected — the app password was forgotten.";
                })
              }
              disabled={busy}
            >
              Disconnect
            </Button>
          </div>

          <Card>
            <CardHeader
              title="Back up to Koofr now"
              description="Creates a fresh full-workspace backup and uploads it to your Keres Backups folder."
            />
            <CardBody className="space-y-3">
              <div className="flex flex-wrap items-end gap-4">
                <label className="flex cursor-pointer items-center gap-2 text-sm">
                  <Switch
                    checked={encrypt}
                    onChange={(on) => setEncrypt(on)}
                    label="Encrypt upload"
                  />
                  Encrypt upload
                </label>
                {encrypt ? (
                  <Field label="Upload password" htmlFor="koofr-upload-password">
                    <Input
                      id="koofr-upload-password"
                      type="password"
                      value={uploadPassword}
                      onChange={(event) => setUploadPassword(event.target.value)}
                      placeholder="Stored nowhere — don't lose it"
                      className="max-w-64"
                      autoComplete="new-password"
                    />
                  </Field>
                ) : null}
              </div>
              <Button onClick={() => void handleBackupNow()} disabled={busy}>
                <Upload size={13} aria-hidden="true" className="mr-1.5 inline" />
                {busy ? "Backing up…" : "Back up to Koofr"}
              </Button>
              <p className="text-xs text-faint">
                Large profiles take a few minutes: the snapshot is prepared first, then uploaded.
                The page stays usable while it runs.
              </p>
            </CardBody>
          </Card>

          <div>
            <h3 className="mb-2 text-sm font-medium">Backups in Koofr</h3>
            {remoteFiles.length === 0 ? (
              <p className="text-xs text-muted">
                Nothing stored yet — your first upload will appear here.
              </p>
            ) : (
              <ul className="space-y-2">
                {remoteFiles.map((file) => (
                  <li
                    key={file.name}
                    className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-line px-3 py-2 text-xs"
                  >
                    <span className="font-medium">{file.name}</span>
                    <span className="text-muted">{formatBytes(file.size)}</span>
                    <Button
                      variant="secondary"
                      size="sm"
                      className="ml-auto"
                      onClick={() => void handleDownload(file.name)}
                      disabled={busy}
                    >
                      <Download size={12} aria-hidden="true" className="mr-1 inline" />
                      Download
                    </Button>
                  </li>
                ))}
              </ul>
            )}
            <p className="mt-2 text-xs text-faint">
              Downloads land wherever you choose — restore them from the Backups page.
            </p>
          </div>
        </div>
      )}

      {message ? (
        <p
          className={`text-xs ${message.kind === "success" ? "text-success-strong dark:text-success" : "text-danger-strong dark:text-danger"}`}
          role={message.kind === "error" ? "alert" : "status"}
        >
          {message.text}
        </p>
      ) : null}
    </section>
  );
}
