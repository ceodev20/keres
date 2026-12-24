import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowLeft, Fingerprint, Globe2, Play, Square, TerminalSquare, Wifi } from "lucide-react";

import { CloudSyncCard } from "../components/CloudSyncCard";
import { EnvironmentCard } from "../components/EnvironmentCard";
import { HumanRecordingsPanel } from "../components/HumanRecordingsPanel";
import { NetworkCard } from "../components/NetworkCard";
import { SessionSection } from "../components/SessionSection";
import { profileBrowserLabel } from "../lib/engines";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useProfileStore } from "../stores/profileStore";
import { initRuntimeEvents, useRuntimeStore } from "../stores/runtimeStore";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  Field,
  Input,
  SectionHeader,
  Select,
  StatusDot,
  Switch,
  Tabs,
  Drawer,
} from "../components/ui";
import { ErrorState } from "../components/ErrorState";
import { LoadingState } from "../components/LoadingState";
import type {
  ProfileDescriptor,
  ProfileEngine,
  ProfileEnvironment,
  UpdateProfileRequest,
} from "../types";

const DOT_FOR_STATE = {
  RUNNING: "ok",
  STARTING: "busy",
  STOPPING: "busy",
  CRASHED: "error",
  ERROR: "error",
  STOPPED: "idle",
} as const;

export function ProfileDetail() {
  const { profileId } = useParams<{ profileId: string }>();
  const navigate = useNavigate();
  const developerMode = useDeveloperMode();
  const { profiles, loading, busyId, load, launch, stop, update } = useProfileStore();
  const runtimes = useRuntimeStore((state) => state.runtimes);
  const loadRuntimes = useRuntimeStore((state) => state.load);

  const [editOpen, setEditOpen] = useState(
    new URLSearchParams(window.location.search).get("edit") === "1",
  );
  useEffect(() => {
    initRuntimeEvents();
    void load();
    void loadRuntimes();
  }, [load, loadRuntimes]);

  const profile = profiles.find((candidate) => candidate.id === profileId) ?? null;

  if (loading && profile === null) {
    return <LoadingState label="Loading profile..." />;
  }

  if (profile === null) {
    return (
      <ErrorState
        message="This profile could not be found. It may have been deleted."
        onRetry={() => void load()}
      />
    );
  }

  const current = profile;
  const running = current.status === "RUNNING";
  const transition = current.status === "STARTING" || current.status === "STOPPING";
  const boundRuntimes =
    current.runtimeId !== null
      ? runtimes.filter((runtime) => runtime.runtimeId === current.runtimeId)
      : [];

  async function handleSave(request: UpdateProfileRequest) {
    await update(current.id, request);
    setEditOpen(false);
    window.history.replaceState(null, "", window.location.pathname);
  }

  return (
    <div className="space-y-5">
      <button
        type="button"
        onClick={() => navigate("/profiles")}
        className="inline-flex items-center gap-1.5 text-sm text-muted transition-colors hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
      >
        <ArrowLeft size={14} aria-hidden="true" />
        All profiles
      </button>

      <SectionHeader
        title={profile.name}
        description={`Created ${new Date(profile.createdAtMs).toLocaleDateString()} · ${profile.id}`}
        actions={
          <>
            <Button variant="secondary" size="sm" onClick={() => setEditOpen(true)}>
              Edit
            </Button>
            {running ? (
              <Button
                variant="secondary"
                size="sm"
                disabled={busyId === profile.id}
                onClick={() => void stop(profile.id)}
              >
                <Square size={12} aria-hidden="true" />
                Stop
              </Button>
            ) : (
              <Button
                size="sm"
                disabled={busyId === profile.id || transition}
                onClick={() => void launch(profile.id)}
                data-testid="detail-launch"
              >
                <Play size={12} aria-hidden="true" />
                Launch
              </Button>
            )}
          </>
        }
      />

      <div className="flex flex-wrap items-center gap-3">
        <StatusDot state={DOT_FOR_STATE[profile.status]} label={profile.status.toLowerCase()} />
        <Badge tone="brand">{profileBrowserLabel(profile)}</Badge>
        <Badge tone="neutral" testId="detail-environment">
          <span className="capitalize">{profile.environment}</span>
        </Badge>
        <Badge tone="neutral">
          {profile.network.mode === "proxy" && profile.network.proxy !== null
            ? `${profile.network.proxy.protocol.toUpperCase()} proxy`
            : "Direct"}
        </Badge>
        {profile.headless ? <Badge tone="neutral">Hidden window</Badge> : null}
      </div>

      <Tabs
        testId="profile-detail-tabs"
        items={[
          {
            id: "overview",
            label: "Overview",
            content: <OverviewTab profile={profile} />,
          },
          {
            id: "identity",
            label: "Identity",
            content: (
              <Card data-testid="identity-tab">
                <CardHeader
                  title={
                    <span className="flex items-center gap-2">
                      <Fingerprint size={14} className="text-brand-500" aria-hidden="true" />
                      Browser environment
                    </span>
                  }
                  description="The coherent identity this browser presents to websites."
                />
                <CardBody>
                  <EnvironmentCard profileId={profile.id} embedded />
                </CardBody>
              </Card>
            ),
          },
          {
            id: "network",
            label: "Network",
            content: (
              <Card data-testid="network-tab">
                <CardHeader
                  title={
                    <span className="flex items-center gap-2">
                      <Wifi size={14} className="text-brand-500" aria-hidden="true" />
                      Connection
                    </span>
                  }
                  description="How this browser reaches the internet."
                />
                <CardBody>
                  <NetworkCard profile={profile} />
                </CardBody>
              </Card>
            ),
          },
          ...(developerMode
            ? [
                {
                  id: "sessions",
                  label: "Sessions & automation",
                  content:
                    boundRuntimes.length > 0 ? (
                      <SessionSection runtimes={boundRuntimes} />
                    ) : (
                      <Card>
                        <CardBody className="flex items-center gap-3 text-sm text-muted">
                          <TerminalSquare size={15} aria-hidden="true" className="text-brand-500" />
                          Launch this profile to create sessions and automate it.
                        </CardBody>
                      </Card>
                    ),
                },
              ]
            : []),
          {
            id: "recordings",
            label: "Human recordings",
            content: (
              <div className="space-y-4">
                <Card>
                  <CardBody>
                    <p className="text-sm text-muted">
                      Flows recorded with this browser live here. To record a new one, pick this
                      profile in the recorder on the{" "}
                      <button
                        type="button"
                        onClick={() => navigate("/agents")}
                        className="font-medium text-brand-600 hover:text-brand-700 focus-visible:outline-2 focus-visible:outline-brand-500 dark:text-brand-300 dark:hover:text-brand-200"
                        data-testid="goto-workflows-record"
                      >
                        Workflows page
                      </button>
                      .
                    </p>
                  </CardBody>
                </Card>
                <HumanRecordingsPanel filterProfileId={profile.id} />
              </div>
            ),
          },
        ]}
      />

      <EditDrawer
        profile={profile}
        open={editOpen}
        busy={busyId === profile.id}
        onClose={() => {
          setEditOpen(false);
          window.history.replaceState(null, "", window.location.pathname);
        }}
        onSave={(request) => void handleSave(request)}
      />
    </div>
  );
}

function OverviewTab({ profile }: { profile: ProfileDescriptor }) {
  return (
    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
      <Card>
        <CardHeader title="At a glance" />
        <CardBody>
          <dl className="space-y-2.5 text-sm">
            <Fact label="Browser" value={profileBrowserLabel(profile)} />
            <Fact
              label="Identity preset"
              value={<span className="capitalize">{profile.environment}</span>}
            />
            <Fact
              label="Connection"
              value={
                profile.network.mode === "proxy" && profile.network.proxy !== null
                  ? `${profile.network.proxy.protocol.toUpperCase()} · ${profile.network.proxy.host}`
                  : "Direct"
              }
            />
            <Fact label="Start page" value={profile.startupUrl ?? "Keres start"} />
            <Fact label="Window" value={profile.headless ? "Hidden" : "Visible window"} />
          </dl>
        </CardBody>
      </Card>
      <Card>
        <CardHeader title="Data on disk" description="This profile's isolated storage location." />
        <CardBody>
          <p className="break-all rounded-xl bg-surface2 px-3 py-2 font-mono text-xs text-muted">
            {profile.dataDir}
          </p>
          <p className="mt-2 flex items-center gap-1.5 text-xs text-faint">
            <Globe2 size={12} aria-hidden="true" />
            Cookies and site data never leave this folder.
          </p>
        </CardBody>
      </Card>
      <div className="sm:col-span-2">
        <CloudSyncCard
          profileId={profile.id}
          running={profile.status === "RUNNING" || profile.status === "STARTING"}
        />
      </div>
    </div>
  );
}

function Fact({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4">
      <dt className="text-muted">{label}</dt>
      <dd className="text-right font-medium text-text">{value}</dd>
    </div>
  );
}

function EditDrawer({
  profile,
  open,
  busy,
  onClose,
  onSave,
}: {
  profile: ProfileDescriptor;
  open: boolean;
  busy: boolean;
  onClose: () => void;
  onSave: (request: UpdateProfileRequest) => void;
}) {
  const [name, setName] = useState(profile.name);
  const [engine, setEngine] = useState<ProfileEngine>(profile.engine);
  const [environment, setEnvironment] = useState<ProfileEnvironment>(profile.environment);
  const [startupUrl, setStartupUrl] = useState(profile.startupUrl ?? "");
  const [headless, setHeadless] = useState(profile.headless);
  const [autoRestart, setAutoRestart] = useState(profile.autoRestart);

  useEffect(() => {
    if (open) {
      setName(profile.name);
      setEngine(profile.engine);
      setEnvironment(profile.environment);
      setStartupUrl(profile.startupUrl ?? "");
      setHeadless(profile.headless);
      setAutoRestart(profile.autoRestart);
    }
  }, [open, profile]);

  return (
    <Drawer open={open} onClose={onClose} title={`Edit ${profile.name}`}>
      <form
        className="space-y-4"
        data-testid="profile-edit-form"
        onSubmit={(event) => {
          event.preventDefault();
          const trimmedUrl = startupUrl.trim();
          onSave({
            name,
            engine,
            environment,
            ...(trimmedUrl === "" ? { clearStartupUrl: true } : { startupUrl: trimmedUrl }),
            headless,
            autoRestart,
          });
        }}
      >
        <Field label="Name" htmlFor="edit-name">
          <Input id="edit-name" value={name} onChange={(event) => setName(event.target.value)} />
        </Field>
        <Field
          label="Browser engine"
          htmlFor="edit-engine"
          hint="Changing engines keeps the same identity environment where possible."
        >
          <Select
            id="edit-engine"
            value={engine}
            onChange={(event) => setEngine(event.target.value as ProfileEngine)}
          >
            <option value="automatic">Automatic</option>
            <option value="chromium">Chromium</option>
            <option value="gecko">Firefox</option>
            <option value="camoufox">Camoufox</option>
          </Select>
        </Field>
        <Field label="Identity preset" htmlFor="edit-environment">
          <Select
            id="edit-environment"
            value={environment}
            onChange={(event) => setEnvironment(event.target.value as ProfileEnvironment)}
          >
            <option value="standard">Standard</option>
            <option value="private">Private</option>
            <option value="automation">Automation</option>
            <option value="developer">Developer</option>
            <option value="custom">Custom</option>
          </Select>
        </Field>
        <Field label="Start page" htmlFor="edit-startup-url">
          <Input
            id="edit-startup-url"
            value={startupUrl}
            onChange={(event) => setStartupUrl(event.target.value)}
            placeholder="https://example.com"
          />
        </Field>
        <div className="flex items-center justify-between rounded-xl border border-line bg-surface2 px-3 py-2.5">
          <div>
            <p className="text-sm font-medium text-text">Run without a visible window</p>
            <p className="text-xs text-muted">
              Useful for scheduled work — the browser still runs, just hidden.
            </p>
          </div>
          <Switch
            checked={headless}
            onChange={setHeadless}
            label="Run without a visible window"
            disabled={busy}
          />
        </div>
        <div
          className="flex items-center justify-between rounded-xl border border-line bg-surface2 px-3 py-2.5"
          data-testid="auto-restart-row"
        >
          <div>
            <p className="text-sm font-medium text-text">Auto-restart after crash</p>
            <p className="text-xs text-muted">
              Relaunch this browser automatically if it crashes (max 3 attempts per hour). Sessions
              are never restored.
            </p>
          </div>
          <Switch
            checked={autoRestart}
            onChange={setAutoRestart}
            label="Auto-restart after crash"
            disabled={busy}
          />
        </div>
        <div className="flex items-center justify-end gap-2 pt-1">
          <Link
            to="/profiles"
            onClick={onClose}
            className="rounded-lg px-3 py-1.5 text-sm text-muted hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
          >
            Cancel
          </Link>
          <Button type="submit" size="sm" disabled={busy || name.trim() === ""}>
            {busy ? "Saving..." : "Save changes"}
          </Button>
        </div>
      </form>
    </Drawer>
  );
}
