import { useEffect, useState } from "react";
import {
  ArchiveRestore,
  Cloud,
  DatabaseBackup,
  Download,
  FolderOpen,
  RefreshCw,
  ShieldCheck,
  Upload,
} from "lucide-react";

import { toKeresError } from "../lib/errors";
import {
  backupUsage,
  createBackup,
  inspectBackup,
  listBackupHistory,
  restoreBackup,
  restoreProfileBackup,
  verifyBackup,
} from "../services/backup";
import { downloadCloudFile, listCloudFiles, uploadCloudFile } from "../services/cloud";
import { listProfiles } from "../services/profile";
import { logError, logInfo } from "../services/logger";
import { useAuthStore } from "../stores/authStore";
import { useProfileStore } from "../stores/profileStore";
import type {
  BackupHistoryEntry,
  BackupInspectReport,
  BackupRestoreReport,
  BackupUsage,
  CloudFileEntry,
  ProfileDescriptor,
  SingleRestoreReport,
} from "../types";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ConfirmDialog,
  Field,
  Input,
  SectionHeader,
  Switch,
} from "../components/ui";

async function pickSaveFile(defaultName: string): Promise<string | null> {
  const mod: unknown = await import("@tauri-apps/plugin-dialog");
  const dlg = mod as { save: (opts: unknown) => Promise<string | null> };
  return dlg.save({
    defaultPath: defaultName,
    filters: [{ name: "Keres backup", extensions: ["kbackup"] }],
  });
}

async function pickBackupFile(): Promise<string | null> {
  const mod: unknown = await import("@tauri-apps/plugin-dialog");
  const dlg = mod as { open: (opts: unknown) => Promise<string | string[] | null> };
  const picked = await dlg.open({
    multiple: false,
    filters: [{ name: "Keres backups", extensions: ["kbackup", "kprofile"] }],
  });
  if (Array.isArray(picked)) return picked[0] ?? null;
  return (picked as string | null) ?? null;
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

function formatDate(ms: number): string {
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return "—";
  }
}

export function Backups() {
  const storeProfiles = useProfileStore((state) => state.profiles);

  const [profiles, setProfiles] = useState<ProfileDescriptor[]>(storeProfiles);
  const [history, setHistory] = useState<BackupHistoryEntry[]>([]);
  const [loading, setLoading] = useState(true);

  // Create form.
  const [selectedProfiles, setSelectedProfiles] = useState<string[] | null>(null);
  const [includeAgents, setIncludeAgents] = useState(true);
  const [includeTasks, setIncludeTasks] = useState(true);
  const [includeConfig, setIncludeConfig] = useState(true);
  const [includeEnterprise, setIncludeEnterprise] = useState(true);
  const [encrypt, setEncrypt] = useState(false);
  const [password, setPassword] = useState("");
  const [creating, setCreating] = useState(false);
  const [createStatus, setCreateStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  // Restore flow.
  const [restoreFile, setRestoreFile] = useState<string | null>(null);
  const [inspect, setInspect] = useState<BackupInspectReport | null>(null);
  const [singleName, setSingleName] = useState("");
  const [restoreProfiles, setRestoreProfiles] = useState<string[] | null>(null);
  const [restoreAgents, setRestoreAgents] = useState(true);
  const [restoreTasks, setRestoreTasks] = useState(true);
  const [restoreConfig, setRestoreConfig] = useState(true);
  const [restoreEnterprise, setRestoreEnterprise] = useState(true);
  const [replace, setReplace] = useState(false);
  const [restorePassword, setRestorePassword] = useState("");
  const [confirmReplace, setConfirmReplace] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [restoreResult, setRestoreResult] = useState<
    BackupRestoreReport | SingleRestoreReport | null
  >(null);
  const [restoreStatus, setRestoreStatus] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);

  const plan = useAuthStore((state) => state.status?.plan);
  const [cloudBackups, setCloudBackups] = useState<CloudFileEntry[]>([]);
  const [cloudBusy, setCloudBusy] = useState(false);
  const [cloudNote, setCloudNote] = useState<string | null>(null);
  const [usage, setUsage] = useState<BackupUsage | null>(null);

  async function refreshCloudBackups() {
    if (plan !== "pro") return;
    try {
      const list = await listCloudFiles("backups");
      setCloudBackups(list.entries.filter((entry) => !entry.isDir));
      setCloudNote(null);
    } catch (cause) {
      setCloudNote(toKeresError(cause).message);
    }
  }

  async function handleCloudUpload() {
    const picked = await pickBackupFile().catch(() => null);
    if (!picked) return;
    setCloudBusy(true);
    setCloudNote(null);
    try {
      const name = picked.split(/[\\/]/).pop() || "keres-backup.kbackup";
      await uploadCloudFile(`backups/${name}`, picked);
      await refreshCloudBackups();
      setCloudNote(`Uploaded ${name} to Cloud Files.`);
    } catch (cause) {
      setCloudNote(toKeresError(cause).message);
    } finally {
      setCloudBusy(false);
    }
  }

  async function handleCloudDownload(file: CloudFileEntry) {
    const destination = await pickSaveFile(file.name).catch(() => null);
    if (!destination) return;
    setCloudBusy(true);
    setCloudNote(null);
    try {
      await downloadCloudFile(file.path, destination);
      setCloudNote(`Downloaded ${file.name}. Restore it from this page.`);
    } catch (cause) {
      setCloudNote(toKeresError(cause).message);
    } finally {
      setCloudBusy(false);
    }
  }

  useEffect(() => {
    void refreshCloudBackups();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [plan]);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      setLoading(true);
      try {
        const [listed, hist, quota] = await Promise.all([
          listProfiles(),
          listBackupHistory(),
          backupUsage(),
        ]);
        if (!cancelled) {
          setProfiles(listed);
          setHistory(hist);
          setUsage(quota);
        }
      } catch (cause) {
        if (!cancelled) logError("failed to load backups page", toKeresError(cause).code);
      } finally {
        if (!cancelled) setLoading(false);
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, []);

  function toggleProfile(id: string) {
    setSelectedProfiles((current) => {
      const base = current ?? profiles.map((profile) => profile.id);
      return base.includes(id) ? base.filter((entry) => entry !== id) : [...base, id];
    });
  }

  async function handleCreate() {
    setCreateStatus(null);
    if (selectedProfiles !== null && selectedProfiles.length === 0) {
      setCreateStatus({ kind: "error", message: "Select at least one profile, or choose all." });
      return;
    }
    if (encrypt && password.trim() === "") {
      setCreateStatus({ kind: "error", message: "Set a backup password, or turn encryption off." });
      return;
    }
    const dest = await pickSaveFile("keres-backup.kbackup").catch(() => null);
    if (!dest) return;
    setCreating(true);
    try {
      const entry = await createBackup({
        profileIds: selectedProfiles,
        includeAgents,
        includeTasks,
        includeConfig,
        includeEnterprise,
        includeRecordings: false,
        outputPath: dest,
        encrypt,
        password: encrypt ? password : null,
      });
      setPassword("");
      setHistory(await listBackupHistory());
      setUsage(await backupUsage());
      setCreateStatus({
        kind: "success",
        message: `Backed up ${entry.profiles} profile(s), ${entry.files} files (${formatBytes(entry.totalPlainBytes)}) to ${entry.destination}.`,
      });
      logInfo("workspace backup created");
    } catch (cause) {
      const error = toKeresError(cause);
      setCreateStatus({ kind: "error", message: error.message });
      logError("workspace backup failed", error.code);
    } finally {
      setCreating(false);
    }
  }

  async function handlePickRestoreFile() {
    setRestoreStatus(null);
    setRestoreResult(null);
    setInspect(null);
    const picked = await pickBackupFile().catch(() => null);
    if (!picked) return;
    setRestoreFile(picked);
    try {
      if (picked.toLowerCase().endsWith(".kprofile")) {
        setRestoreProfiles(null);
        return;
      }
      const report = await inspectBackup(picked);
      setInspect(report);
      setRestoreProfiles(report.profiles);
      setRestoreAgents(report.agents);
      setRestoreTasks(report.tasks);
      setRestoreConfig(report.config);
      setRestoreEnterprise(report.enterprise);
    } catch (cause) {
      const error = toKeresError(cause);
      setRestoreStatus({ kind: "error", message: error.message });
      logError("backup inspection failed", error.code);
    }
  }

  async function handleVerify() {
    if (!restoreFile) return;
    setVerifying(true);
    setRestoreStatus(null);
    try {
      const report = await verifyBackup(restoreFile);
      setRestoreStatus(
        report.valid
          ? { kind: "success", message: `Backup is valid — ${report.checkedFiles} files checked.` }
          : {
              kind: "error",
              message: `Backup is invalid: ${report.failures.slice(0, 3).join("; ")}`,
            },
      );
    } catch (cause) {
      const error = toKeresError(cause);
      setRestoreStatus({ kind: "error", message: error.message });
    } finally {
      setVerifying(false);
    }
  }

  function buildOnlySelectors(): string[] {
    if (!inspect) return [];
    const only: string[] = [];
    const wantedProfiles = restoreProfiles ?? inspect.profiles;
    for (const id of inspect.profiles) {
      if (wantedProfiles.includes(id)) only.push(`profile:${id}`);
    }
    if (inspect.agents && restoreAgents) only.push("agents");
    if (inspect.tasks && restoreTasks) only.push("tasks");
    if (inspect.config && restoreConfig) only.push("config");
    if (inspect.enterprise && restoreEnterprise) only.push("enterprise");
    return only;
  }

  async function runRestore() {
    if (!restoreFile) return;
    setRestoring(true);
    setRestoreStatus(null);
    setRestoreResult(null);
    try {
      if (restoreFile.toLowerCase().endsWith(".kprofile")) {
        const report = await restoreProfileBackup(
          restoreFile,
          singleName.trim() === "" ? null : singleName.trim(),
        );
        setRestoreResult(report);
        setRestoreStatus({ kind: "success", message: `Restored profile “${report.profileName}”.` });
        logInfo("profile backup restored");
        return;
      }
      if (inspect?.encrypted && restorePassword.trim() === "") {
        setRestoreStatus({
          kind: "error",
          message: "This backup is encrypted — enter its password.",
        });
        return;
      }
      if (buildOnlySelectors().length === 0) {
        setRestoreStatus({ kind: "error", message: "Select at least one item to restore." });
        return;
      }
      const report = await restoreBackup({
        path: restoreFile,
        only: buildOnlySelectors(),
        exclude: [],
        replace,
        renameProfileTo: null,
        password: inspect?.encrypted ? restorePassword : null,
      });
      setRestoreResult(report);
      const skipped =
        report.skippedExisting.length > 0
          ? ` Skipped existing: ${report.skippedExisting.join(", ")}.`
          : "";
      const reauth =
        report.needsReauth.length > 0
          ? " Re-enter proxy credentials after restore (they travel by reference only)."
          : "";
      setRestoreStatus({ kind: "success", message: `Restore complete.${skipped}${reauth}` });
      setRestorePassword("");
      logInfo("workspace backup restored");
    } catch (cause) {
      const error = toKeresError(cause);
      setRestoreStatus({ kind: "error", message: error.message });
      logError("backup restore failed", error.code);
    } finally {
      setRestoring(false);
      setConfirmReplace(false);
    }
  }

  function handleRestoreClick() {
    if (replace) {
      setConfirmReplace(true);
      return;
    }
    void runRestore();
  }

  const isSingleProfile = restoreFile?.toLowerCase().endsWith(".kprofile") ?? false;

  return (
    <div className="space-y-6">
      <SectionHeader
        title="Backups"
        description="Your workspace, in files you own. Keep copies anywhere; optionally upload them to Keres Cloud Files."
      />

      <Card data-testid="cloud-backups-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <Cloud size={14} className="text-brand-500" aria-hidden="true" />
              Cloud backups <Badge>Optional</Badge>
            </span>
          }
          description="Manual copies in Cloud Files. Keres never uploads on its own."
          actions={
            plan === "pro" ? (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void refreshCloudBackups()}
                disabled={cloudBusy}
              >
                <RefreshCw size={13} aria-hidden="true" /> Refresh
              </Button>
            ) : undefined
          }
        />
        <CardBody className="space-y-3">
          {plan !== "pro" ? (
            <p className="text-sm text-muted">
              Cloud backups are part of Keres Pro. Upgrade from the Cloud page to store backups in
              Cloud Files.
            </p>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2">
                <Button size="sm" onClick={() => void handleCloudUpload()} disabled={cloudBusy}>
                  <Upload size={13} aria-hidden="true" /> Upload a backup
                </Button>
                <p className="text-xs text-muted">
                  Files land in the <code>backups</code> folder in Cloud Files.
                </p>
              </div>
              {cloudBackups.length === 0 ? (
                <p className="text-xs text-muted">
                  No cloud backups yet. Upload a .kbackup file you created above.
                </p>
              ) : (
                <ul className="divide-y divide-line">
                  {cloudBackups.map((file) => (
                    <li key={file.path} className="flex flex-wrap items-center gap-2 py-2 text-xs">
                      <span className="font-medium text-text">{file.name}</span>
                      <span className="text-muted">{formatBytes(file.size)}</span>
                      <span className="text-faint">
                        {new Date(file.updatedMs).toLocaleString()}
                      </span>
                      <Button
                        size="sm"
                        variant="secondary"
                        className="ml-auto"
                        disabled={cloudBusy}
                        onClick={() => void handleCloudDownload(file)}
                      >
                        <Download size={12} aria-hidden="true" /> Download
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
            </>
          )}
          {cloudNote ? <p className="text-xs text-muted">{cloudNote}</p> : null}
        </CardBody>
      </Card>

      <Card data-testid="backup-create-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <DatabaseBackup size={14} className="text-brand-500" aria-hidden="true" />
              Create a backup
            </span>
          }
          description="Profiles, agents, tasks and settings in one timestamped file. Stop running profiles first."
        />
        <CardBody className="space-y-4">
          <Field label="Profiles" hint="All profiles by default. Untick to back up a subset.">
            <div className="flex flex-wrap gap-2" data-testid="backup-profile-picker">
              {loading ? (
                <p className="text-xs text-muted">Loading profiles…</p>
              ) : profiles.length === 0 ? (
                <p className="text-xs text-muted">No profiles yet.</p>
              ) : (
                profiles.map((profile) => {
                  const checked = (selectedProfiles ?? profiles.map((entry) => entry.id)).includes(
                    profile.id,
                  );
                  return (
                    <label
                      key={profile.id}
                      className="flex cursor-pointer items-center gap-1.5 rounded-md border border-line px-2 py-1 text-xs"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleProfile(profile.id)}
                      />
                      {profile.name}
                    </label>
                  );
                })
              )}
            </div>
          </Field>

          <p className="text-xs text-muted">
            AI agents &amp; memory includes agent definitions, memory, and run history. Provider
            keys stay in the OS keychain. Tasks &amp; schedules includes task definitions and their
            schedules; saved task flows are not included yet, so restored tasks may need their flow
            reattached.
          </p>
          <div className="flex flex-wrap gap-x-6 gap-y-2 text-sm">
            {(
              [
                ["AI agents & memory", includeAgents, setIncludeAgents],
                ["Tasks & schedules", includeTasks, setIncludeTasks],
                ["App settings", includeConfig, setIncludeConfig],
                ["Organization & policies", includeEnterprise, setIncludeEnterprise],
              ] as const
            ).map(([label, value, setValue]) => (
              <label key={label} className="flex cursor-pointer items-center gap-2">
                <Switch checked={value} onChange={(on) => setValue(on)} label={label} />
                {label}
              </label>
            ))}
          </div>

          <div className="flex flex-wrap items-end gap-4">
            <label className="flex cursor-pointer items-center gap-2 text-sm">
              <Switch
                checked={encrypt}
                onChange={(on) => setEncrypt(on)}
                label="Encrypt with password"
              />
              Encrypt with password
            </label>
            {encrypt ? (
              <Field label="Backup password" htmlFor="backup-password">
                <Input
                  id="backup-password"
                  type="password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  placeholder="Stored nowhere — don't lose it"
                  className="max-w-64"
                  autoComplete="new-password"
                />
              </Field>
            ) : null}
          </div>

          <div className="flex items-center gap-3">
            <Button
              onClick={() => void handleCreate()}
              disabled={
                creating ||
                (selectedProfiles !== null && selectedProfiles.length === 0) ||
                (usage !== null && usage.remaining !== null && usage.remaining <= 0)
              }
            >
              {creating ? "Backing up…" : "Choose location & back up"}
            </Button>
            {createStatus ? (
              <p
                className={`text-sm ${createStatus.kind === "success" ? "text-success-strong dark:text-success" : "text-danger-strong dark:text-danger"}`}
                role={createStatus.kind === "error" ? "alert" : "status"}
              >
                {createStatus.message}
              </p>
            ) : null}
          </div>
          {usage ? (
            <p className="text-xs text-muted" data-testid="backup-usage">
              {usage.isPro
                ? "Pro plan: unlimited local backups."
                : usage.remaining === 0
                  ? `Free backups used: ${usage.created} of ${usage.limit}. Upgrade to Pro for unlimited local backups.`
                  : `Free backups: ${usage.remaining} of ${usage.limit} lifetime local backups remaining on this install (${usage.created} used). Cloud backups require Pro.`}
            </p>
          ) : null}
        </CardBody>
      </Card>

      <Card data-testid="backup-restore-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <ArchiveRestore size={14} className="text-brand-500" aria-hidden="true" />
              Restore a backup
            </span>
          }
          description="Pick a file first — Keres inspects it before anything is restored."
        />
        <CardBody className="space-y-4">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="secondary" onClick={() => void handlePickRestoreFile()}>
              <FolderOpen size={13} aria-hidden="true" className="mr-1.5 inline" />
              Choose backup file…
            </Button>
            {restoreFile ? (
              <span
                className="max-w-full truncate text-xs text-muted"
                data-testid="restore-file-name"
              >
                {restoreFile}
              </span>
            ) : null}
            {restoreFile && !isSingleProfile ? (
              <Button variant="secondary" onClick={() => void handleVerify()} disabled={verifying}>
                <ShieldCheck size={13} aria-hidden="true" className="mr-1.5 inline" />
                {verifying ? "Verifying…" : "Verify integrity"}
              </Button>
            ) : null}
          </div>

          {isSingleProfile ? (
            <Field
              label="Restore as (optional new name)"
              htmlFor="single-name"
              hint="Single-profile backup. Leave empty to keep its original name."
            >
              <Input
                id="single-name"
                value={singleName}
                onChange={(event) => setSingleName(event.target.value)}
                placeholder="Original name"
                className="max-w-64"
              />
            </Field>
          ) : null}

          {inspect ? (
            <div
              className="space-y-3 rounded-md border border-line p-3"
              data-testid="restore-inspect"
            >
              <div className="flex flex-wrap gap-2 text-xs">
                <Badge>{inspect.profiles.length} profile(s)</Badge>
                {inspect.encrypted ? <Badge>Encrypted</Badge> : null}
                <span className="text-muted">
                  {inspect.fileCount} files · {formatBytes(inspect.totalPlainBytes)} · from Keres{" "}
                  {inspect.appVersion}
                </span>
              </div>
              {inspect.warnings.map((warning) => (
                <p key={warning} className="text-xs text-muted">
                  ! {warning}
                </p>
              ))}
              <Field label="Profiles to restore" hint="Untick anything you don't want back.">
                <div className="flex flex-wrap gap-2">
                  {inspect.profiles.map((id) => {
                    const checked = (restoreProfiles ?? inspect.profiles).includes(id);
                    return (
                      <label
                        key={id}
                        className="flex cursor-pointer items-center gap-1.5 rounded-md border border-line px-2 py-1 text-xs"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() =>
                            setRestoreProfiles((current) => {
                              const base = current ?? inspect.profiles;
                              return base.includes(id)
                                ? base.filter((entry) => entry !== id)
                                : [...base, id];
                            })
                          }
                        />
                        {profiles.find((profile) => profile.id === id)?.name ?? id}
                      </label>
                    );
                  })}
                </div>
              </Field>
              <div className="flex flex-wrap gap-x-6 gap-y-2 text-sm">
                {(
                  [
                    ["AI agents & memory", inspect.agents, restoreAgents, setRestoreAgents],
                    ["Tasks", inspect.tasks, restoreTasks, setRestoreTasks],
                    ["App settings", inspect.config, restoreConfig, setRestoreConfig],
                    ["Organization", inspect.enterprise, restoreEnterprise, setRestoreEnterprise],
                  ] as const
                ).map(([label, present, value, setValue]) =>
                  present ? (
                    <label key={label} className="flex cursor-pointer items-center gap-2">
                      <Switch checked={value} onChange={(on) => setValue(on)} label={label} />
                      {label}
                    </label>
                  ) : null,
                )}
              </div>
              {inspect.encrypted ? (
                <Field label="Backup password" htmlFor="restore-password">
                  <Input
                    id="restore-password"
                    type="password"
                    value={restorePassword}
                    onChange={(event) => setRestorePassword(event.target.value)}
                    className="max-w-64"
                    autoComplete="current-password"
                  />
                </Field>
              ) : null}
              <label className="flex cursor-pointer items-center gap-2 text-sm">
                <Switch
                  checked={replace}
                  onChange={(on) => setReplace(on)}
                  label="Replace existing items"
                />
                Replace items that already exist
              </label>
            </div>
          ) : null}

          {restoreFile ? (
            <div className="flex items-center gap-3">
              <Button onClick={handleRestoreClick} disabled={restoring}>
                {restoring ? "Restoring…" : "Restore"}
              </Button>
              {restoreStatus ? (
                <p
                  className={`text-sm ${restoreStatus.kind === "success" ? "text-success-strong dark:text-success" : "text-danger-strong dark:text-danger"}`}
                  role={restoreStatus.kind === "error" ? "alert" : "status"}
                >
                  {restoreStatus.message}
                </p>
              ) : null}
            </div>
          ) : null}

          {restoreResult &&
          "needsReauth" in restoreResult &&
          restoreResult.needsReauth.length > 0 ? (
            <p className="text-xs text-muted" data-testid="restore-reauth-note">
              Re-enter credentials for: {restoreResult.needsReauth.join(", ")} (they travel by
              reference only).
            </p>
          ) : null}
          {restoreResult && "vault" in restoreResult && restoreResult.vault ? (
            <p className="text-xs text-muted" data-testid="restore-vault-note">
              Encrypted logins travel with this profile — run inject-logins after launch to restore
              them.
            </p>
          ) : null}
        </CardBody>
      </Card>

      <Card data-testid="backup-history-section">
        <CardHeader
          title={
            <span className="flex items-center gap-2">
              <Upload size={14} className="text-brand-500" aria-hidden="true" />
              Backup history
            </span>
          }
          description="Backups created in this workspace. The files themselves live where you saved them."
        />
        <CardBody>
          {history.length === 0 ? (
            <p className="text-sm text-muted">No backups created yet.</p>
          ) : (
            <ul className="space-y-2">
              {history.map((entry) => (
                <li
                  key={entry.backupId}
                  className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-md border border-line px-3 py-2 text-xs"
                >
                  <span className="font-medium">{formatDate(entry.createdAtMs)}</span>
                  <span className="text-muted">
                    {entry.profiles} profile(s) · {entry.files} files ·{" "}
                    {formatBytes(entry.totalPlainBytes)}
                  </span>
                  {entry.encrypted ? <Badge>Encrypted</Badge> : null}
                  <span className="max-w-full truncate text-faint">{entry.destination}</span>
                </li>
              ))}
            </ul>
          )}
        </CardBody>
      </Card>

      <ConfirmDialog
        open={confirmReplace}
        onClose={() => setConfirmReplace(false)}
        onConfirm={() => void runRestore()}
        title="Replace existing items?"
        message="Items that already exist will be overwritten with the backup contents. A restore point is kept during the operation and failures roll back — but confirm this is what you want."
        confirmLabel="Replace & restore"
        busy={restoring}
      />
    </div>
  );
}
