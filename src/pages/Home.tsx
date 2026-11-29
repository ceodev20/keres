import { useEffect, type ReactNode } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  ArrowRight,
  Bot,
  Download,
  Globe2,
  LayoutGrid,
  Plus,
  ShieldAlert,
  Sparkles,
} from "lucide-react";

import { useAppStore } from "../stores/appStore";
import { useEngineStore } from "../stores/engineStore";
import { initProfileEvents, useProfileStore } from "../stores/profileStore";
import { useRuntimeStore } from "../stores/runtimeStore";
import { useUpdateStore } from "../stores/updateStore";
import { Button, Card, CardBody, SectionHeader, StatCard, StatusDot } from "../components/ui";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { TourOffer } from "../components/TourOffer";
import { ENGINE_LABELS, RUNTIME_ENGINE_LABELS } from "../lib/engines";
import type { Engine, ProfileDescriptor, ProfileState } from "../types";

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Working late";
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

export function Home() {
  const navigate = useNavigate();
  const appInfo = useAppStore((state) => state.appInfo);
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const runtimes = useRuntimeStore((state) => state.runtimes);
  const loadRuntimes = useRuntimeStore((state) => state.load);
  const engineDescriptors = useEngineStore((state) => state.descriptors);
  const loadEngines = useEngineStore((state) => state.loadAll);
  const updateStatus = useUpdateStore((state) => state.status);
  const lastCheck = useUpdateStore((state) => state.lastCheck);
  const loadUpdates = useUpdateStore((state) => state.load);
  const installing = useUpdateStore((state) => state.installing);
  const installUpdate = useUpdateStore((state) => state.install);

  useEffect(() => {
    initProfileEvents();
    void loadProfiles();
    void loadRuntimes();
    void loadEngines();
    void loadUpdates();
  }, [loadProfiles, loadRuntimes, loadEngines, loadUpdates]);

  if (appInfo === null) {
    return <LoadingState label="Preparing your workspace..." />;
  }

  const runningBrowsers = runtimes.filter((runtime) => runtime.state === "RUNNING");
  const activeProfiles = profiles.filter(
    (profile) => profile.status === "RUNNING" || profile.status === "STARTING",
  );
  const attentionProfiles = profiles.filter(
    (profile) => profile.status === "CRASHED" || profile.status === "ERROR",
  );
  const lastUsed = mostRecentProfile(profiles);
  const missingEngines: Engine[] = (["chromium", "gecko", "camoufox"] as Engine[]).filter(
    (engine) => engineDescriptors[engine]?.source === "none",
  );
  const installedBrowsers = (["chromium", "gecko", "camoufox"] as Engine[]).filter((engine) => {
    const source = engineDescriptors[engine]?.source;
    return source !== undefined && source !== "none";
  }).length;
  const availableUpdate =
    updateStatus?.enabled && lastCheck?.kind === "available" ? lastCheck.info : null;

  async function launchLastUsed() {
    if (lastUsed === null) return;
    await useProfileStore.getState().launch(lastUsed.id);
    navigate(`/profiles/${lastUsed.id}`);
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="text-sm font-medium text-brand-600 dark:text-brand-300">{greeting()}</p>
          <h1 className="mt-1 text-2xl font-semibold tracking-tight text-text">
            Your browser workspace
          </h1>
          <p className="mt-0.5 text-sm text-muted">
            Isolated browsers, ready when you are. Everything stays on this machine.
          </p>
        </div>
        <Button onClick={() => navigate("/profiles?new=1")} data-testid="home-new-profile">
          <Plus size={15} aria-hidden="true" />
          New Profile
        </Button>
      </div>

      <TourOffer />

      {availableUpdate ? (
        <Card className="border-success/40 bg-success/5" data-testid="update-available">
          {" "}
          <CardBody className="flex items-center gap-3 py-3">
            <Download
              size={16}
              aria-hidden="true"
              className="shrink-0 text-success-strong dark:text-success"
            />
            <p className="flex-1 text-sm text-text">
              Keres {availableUpdate.availableVersion} is available
              <span className="ml-2 text-xs text-muted">
                you are on {availableUpdate.currentVersion}
              </span>
            </p>
            <Button
              variant="primary"
              size="sm"
              disabled={installing}
              onClick={() => void installUpdate()}
              data-testid="home-install-update"
            >
              {installing ? "Preparing�" : "Update now"}
            </Button>
          </CardBody>
        </Card>
      ) : null}

      {attentionProfiles.length > 0 ? (
        <Card className="border-danger/40 bg-danger/5" data-testid="needs-attention">
          <CardBody className="flex items-center gap-3 py-3">
            <ShieldAlert size={16} aria-hidden="true" className="shrink-0 text-danger" />
            <p className="flex-1 text-sm text-text">
              {attentionProfiles.length === 1
                ? `${attentionProfiles[0].name} needs attention`
                : `${attentionProfiles.length} profiles need attention`}
            </p>
            <Button variant="secondary" size="sm" onClick={() => navigate("/profiles")}>
              Review
            </Button>
          </CardBody>
        </Card>
      ) : null}

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <StatCard
          label="Profiles"
          value={profiles.length}
          hint={`${activeProfiles.length} in use`}
        />
        <StatCard
          label="Live browsers"
          value={runningBrowsers.length}
          hint={runningBrowsers.length > 0 ? "Running right now" : "Nothing running"}
        />
        <StatCard
          label="Browsers ready"
          value={`${installedBrowsers}/3`}
          hint={
            installedBrowsers === 3 ? "All browsers installed" : "Install one to launch profiles"
          }
        />
      </div>

      {missingEngines.length > 0 ? (
        <Card data-testid="engine-nudge">
          <CardBody className="flex flex-wrap items-center gap-3">
            <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-brand-500/10 text-brand-500">
              <Download size={16} aria-hidden="true" />
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium text-text">Install a browser engine</p>
              <p className="text-xs text-muted">
                {missingEngines.map((engine) => RUNTIME_ENGINE_LABELS[engine]).join(", ")}{" "}
                {missingEngines.length === 1 ? "is" : "are"} not installed yet. Camoufox is the
                hardened choice for private environments.
              </p>
            </div>
            <Button variant="secondary" size="sm" onClick={() => navigate("/browsers")}>
              Install
              <ArrowRight size={13} aria-hidden="true" />
            </Button>
          </CardBody>
        </Card>
      ) : null}

      <section className="space-y-3">
        <SectionHeader title="Quick actions" />
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <ActionCard
            icon={<Plus size={18} aria-hidden="true" />}
            title="Create a profile"
            description="A fresh, isolated browser environment."
            onClick={() => navigate("/profiles?new=1")}
            testId="action-create-profile"
          />
          {lastUsed !== null ? (
            <ActionCard
              icon={<Globe2 size={18} aria-hidden="true" />}
              title={`Open ${lastUsed.name}`}
              description={
                lastUsed.status === "RUNNING"
                  ? "Currently running."
                  : `Launch this ${ENGINE_LABELS[lastUsed.engine] ?? ""} profile.`
              }
              onClick={() => void launchLastUsed()}
              testId="action-open-recent"
            />
          ) : (
            <ActionCard
              icon={<LayoutGrid size={18} aria-hidden="true" />}
              title="Install a browser"
              description={
                missingEngines.length === 0
                  ? "All browser engines are ready."
                  : "Chromium, Firefox, and Camoufox install here."
              }
              onClick={() => navigate("/browsers")}
              testId="action-browsers"
            />
          )}
          <ActionCard
            icon={<Sparkles size={18} aria-hidden="true" />}
            title="Create a task"
            description="Describe it, capture steps, or build it yourself."
            onClick={() => navigate("/create")}
            testId="action-create-task"
          />
          <ActionCard
            icon={<LayoutGrid size={18} aria-hidden="true" />}
            title="Run on a schedule"
            description="Automate it daily, weekly, or monthly."
            onClick={() => navigate("/agents")}
            testId="action-schedules"
          />
        </div>
      </section>

      <section className="space-y-3">
        <SectionHeader
          title="Your profiles"
          actions={
            <Link
              to="/profiles"
              className="inline-flex items-center gap-1 text-xs font-medium text-brand-600 hover:text-brand-700 dark:text-brand-300 dark:hover:text-brand-200 focus-visible:outline-2 focus-visible:outline-brand-500"
            >
              View all
              <ArrowRight size={12} aria-hidden="true" />
            </Link>
          }
        />
        {profiles.length === 0 ? (
          <EmptyState
            icon={<LayoutGrid size={20} aria-hidden="true" />}
            title="No profiles yet"
            description="A profile is an isolated browser with its own cookies, storage and identity. Create your first one to get started."
            action={
              <Button size="sm" onClick={() => navigate("/profiles?new=1")}>
                Create Profile
              </Button>
            }
          />
        ) : (
          <ul className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {profiles.slice(0, 4).map((profile) => (
              <li key={profile.id}>
                <Link
                  to={`/profiles/${profile.id}`}
                  className="group block focus-visible:outline-2 focus-visible:outline-brand-500"
                  data-testid="home-profile-card"
                >
                  <Card className="transition-all duration-150 hover:border-brand-500/40 hover:shadow-glow-sm">
                    <CardBody className="py-3.5">
                      <div className="flex items-center justify-between gap-2">
                        <p className="truncate text-sm font-medium text-text">{profile.name}</p>
                        <ProfileDot status={profile.status} />
                      </div>
                      <p className="mt-1 flex items-center gap-1.5 text-xs text-faint">
                        <span>{ENGINE_LABELS[profile.engine] ?? "Automatic"}</span>
                        <span aria-hidden="true">�</span>
                        <span className="capitalize">{profile.environment}</span>
                      </p>
                    </CardBody>
                  </Card>
                </Link>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section>
        <Card>
          <CardBody className="flex items-start gap-3">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
              <Bot size={16} aria-hidden="true" />
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium text-text">Workflows</p>
              <p className="mt-0.5 text-xs text-muted">
                Record a browser workflow once, then replay it on demand or on a schedule � AI steps
                in wherever you allow it.
              </p>
              <div className="mt-2">
                <Link
                  to="/agents"
                  data-testid="home-agents-link"
                  className="text-xs font-semibold text-brand-600 underline-offset-2 transition-colors hover:underline dark:text-brand-300"
                >
                  Open Workflows ?
                </Link>
              </div>
            </div>
          </CardBody>
        </Card>
      </section>
    </div>
  );
}

function mostRecentProfile(profiles: ProfileDescriptor[]): ProfileDescriptor | null {
  let latest: ProfileDescriptor | null = null;
  for (const profile of profiles) {
    if (latest === null || profile.updatedAtMs > latest.updatedAtMs) {
      latest = profile;
    }
  }
  return latest;
}

const DOT_FOR_STATE: Record<ProfileState, "ok" | "busy" | "error" | "idle"> = {
  RUNNING: "ok",
  STARTING: "busy",
  STOPPING: "busy",
  CRASHED: "error",
  ERROR: "error",
  STOPPED: "idle",
};

function ProfileDot({ status }: { status: ProfileState }) {
  return <StatusDot state={DOT_FOR_STATE[status]} />;
}

function ActionCard({
  icon,
  title,
  description,
  onClick,
  testId,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  onClick: () => void;
  testId?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      data-testid={testId}
      className="group rounded-2xl border border-line bg-surface p-4 text-left transition-all duration-150 hover:-translate-y-0.5 hover:border-brand-500/40 hover:shadow-glow-sm focus-visible:outline-2 focus-visible:outline-brand-500"
    >
      <span className="flex h-9 w-9 items-center justify-center rounded-xl bg-brand-500/10 text-brand-500 transition-colors duration-150 group-hover:bg-brand-gradient group-hover:text-white">
        {icon}
      </span>
      <p className="mt-2.5 text-sm font-medium text-text">{title}</p>
      <p className="mt-0.5 line-clamp-2 text-xs text-muted">{description}</p>
    </button>
  );
}
