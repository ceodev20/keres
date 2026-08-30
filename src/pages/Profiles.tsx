import { useEffect, useState } from "react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";
import {
  ArrowUpRight,
  Globe2,
  LayoutGrid,
  MoreVertical,
  Pencil,
  Play,
  ShieldAlert,
  Square,
  Trash2,
  Video,
} from "lucide-react";

import { EnvironmentCard } from "../components/EnvironmentCard";
import { NetworkCard } from "../components/NetworkCard";
import { ProfileWizard } from "../components/ProfileWizard";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { ENGINE_LABELS } from "../lib/engines";
import { initNetworkEvents, useNetworkStore } from "../stores/networkStore";
import { initProfileEvents, useProfileStore } from "../stores/profileStore";
import { useEnvironmentStore } from "../stores/environmentStore";
import { Badge, Button, Card, ConfirmDialog, SectionHeader, StatusDot } from "../components/ui";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import type { ProfileDescriptor, ProfileState } from "../types";

const DOT_FOR_STATE: Record<ProfileState, "ok" | "busy" | "error" | "idle"> = {
  RUNNING: "ok",
  STARTING: "busy",
  STOPPING: "busy",
  CRASHED: "error",
  ERROR: "error",
  STOPPED: "idle",
};

const STATE_LABELS: Record<ProfileState, string> = {
  STOPPED: "Ready",
  STARTING: "Starting",
  RUNNING: "Running",
  STOPPING: "Stopping",
  CRASHED: "Crashed",
  ERROR: "Error",
};

function describeNetwork(profile: ProfileDescriptor): string {
  if (profile.network.mode !== "proxy" || profile.network.proxy === null) return "Direct";
  const protocol = profile.network.proxy.protocol.toUpperCase();
  return `${protocol} proxy`;
}

export function Profiles() {
  const [searchParams, setSearchParams] = useSearchParams();
  const { profiles, loading, busyId, error, load, remove, launch, stop, clearError } =
    useProfileStore();

  const [wizardOpen, setWizardOpen] = useState(searchParams.get("new") === "1");
  const [deleteTarget, setDeleteTarget] = useState<ProfileDescriptor | null>(null);
  const [menuFor, setMenuFor] = useState<string | null>(null);

  useEffect(() => {
    initProfileEvents();
    initNetworkEvents();
    void load();
  }, [load]);

  function closeWizard() {
    setWizardOpen(false);
    if (searchParams.get("new") === "1") {
      searchParams.delete("new");
      setSearchParams(searchParams, { replace: true });
    }
  }

  function handleDeleteConfirm() {
    if (deleteTarget === null) return;
    useEnvironmentStore.getState().clear(deleteTarget.id);
    useNetworkStore.getState().clear(deleteTarget.id);
    void remove(deleteTarget.id);
    setDeleteTarget(null);
  }

  if (loading && profiles.length === 0) {
    return <LoadingState label="Loading profiles..." />;
  }

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Profiles"
        description="Each profile is a fully isolated browser with its own cookies, storage and identity."
        actions={
          <Button size="sm" onClick={() => setWizardOpen(true)} data-testid="open-wizard">
            New Profile
          </Button>
        }
      />

      {error ? (
        <div
          className="flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-4 py-3"
          role="alert"
        >
          <p className="text-sm text-danger-strong dark:text-danger">{error}</p>
          <button
            type="button"
            onClick={clearError}
            className="text-sm font-medium text-danger-strong underline dark:text-danger"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      {profiles.length === 0 ? (
        <EmptyState
          icon={<LayoutGrid size={20} aria-hidden="true" />}
          title="No profiles yet"
          description="Create your first isolated browser environment. Choose what it's for and Keres handles the rest."
          action={
            <Button size="sm" onClick={() => setWizardOpen(true)}>
              Create your first profile
            </Button>
          }
        />
      ) : (
        <ul className="grid grid-cols-1 gap-4 lg:grid-cols-2" data-testid="profile-grid">
          {profiles.map((profile) => (
            <li key={profile.id}>
              <ProfileCard
                profile={profile}
                busy={busyId === profile.id || busyId === "new"}
                menuOpen={menuFor === profile.id}
                onToggleMenu={() =>
                  setMenuFor((value) => (value === profile.id ? null : profile.id))
                }
                onCloseMenu={() => setMenuFor(null)}
                onLaunch={() => void launch(profile.id)}
                onStop={() => void stop(profile.id)}
                onDelete={() => setDeleteTarget(profile)}
              />
            </li>
          ))}
        </ul>
      )}

      <section className="pt-2">
        <Card>
          <div className="flex items-start gap-3 px-5 py-4">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
              <ShieldAlert size={16} aria-hidden="true" />
            </span>
            <div>
              <p className="text-sm font-medium text-text">Isolation you can trust</p>
              <p className="mt-0.5 text-xs text-muted">
                Profiles never share cookies, sessions or browser data. Deleting a profile removes
                its stored data permanently.
              </p>
            </div>
          </div>
        </Card>
      </section>

      <ProfileWizard open={wizardOpen} onClose={closeWizard} />

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={handleDeleteConfirm}
        title={`Delete ${deleteTarget?.name ?? "profile"}?`}
        confirmLabel="Delete permanently"
        message={
          <>
            This removes the profile and all of its browser data — cookies, storage and saved
            identity. This cannot be undone.
          </>
        }
      />
    </div>
  );
}

function ProfileCard({
  profile,
  busy,
  menuOpen,
  onToggleMenu,
  onCloseMenu,
  onLaunch,
  onStop,
  onDelete,
}: {
  profile: ProfileDescriptor;
  busy: boolean;
  menuOpen: boolean;
  onToggleMenu: () => void;
  onCloseMenu: () => void;
  onLaunch: () => void;
  onStop: () => void;
  onDelete: () => void;
}) {
  const navigate = useNavigate();
  const openRecorder = useHumanRecorderOverlay((s) => s.openFor);
  const running = profile.status === "RUNNING";
  const transition = profile.status === "STARTING" || profile.status === "STOPPING";

  return (
    <Card
      className="h-full transition-all duration-150 hover:border-brand-500/40 hover:shadow-glow-sm"
      data-testid="profile-card"
    >
      <div className="relative px-5 pt-4">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <StatusDot state={DOT_FOR_STATE[profile.status]} />
              <Link
                to={`/profiles/${profile.id}`}
                className="truncate text-base font-semibold text-text hover:text-brand-600 focus-visible:outline-2 focus-visible:outline-brand-500 dark:hover:text-brand-300"
                data-testid="profile-name-link"
              >
                {profile.name}
              </Link>
              <ArrowUpRight
                size={13}
                aria-hidden="true"
                className="shrink-0 text-faint opacity-0 transition-opacity group-hover:opacity-100"
              />
            </div>
            <p className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
              <Badge tone="brand">{ENGINE_LABELS[profile.engine]}</Badge>
              <span className="capitalize">{profile.environment}</span>
              <span aria-hidden="true">·</span>
              <span>{describeNetwork(profile)}</span>
              {profile.headless ? (
                <>
                  <span aria-hidden="true">·</span>
                  <span>headless</span>
                </>
              ) : null}
            </p>
          </div>

          <div className="relative shrink-0">
            <button
              type="button"
              aria-label={`Actions for ${profile.name}`}
              aria-expanded={menuOpen}
              onClick={onToggleMenu}
              className="rounded-lg p-1.5 text-faint transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
            >
              <MoreVertical size={16} aria-hidden="true" />
            </button>
            {menuOpen ? (
              <>
                <button
                  type="button"
                  aria-hidden="true"
                  tabIndex={-1}
                  className="fixed inset-0 z-10 cursor-default"
                  onClick={onCloseMenu}
                />
                <ul
                  className="absolute right-0 top-9 z-20 w-44 overflow-hidden rounded-xl border border-line bg-surface py-1 shadow-glow-md"
                  role="menu"
                >
                  <li role="none">
                    <button
                      type="button"
                      role="menuitem"
                      onClick={() => {
                        onCloseMenu();
                        navigate(`/profiles/${profile.id}`);
                      }}
                      className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-text transition-colors hover:bg-surface2 focus-visible:bg-surface2 focus-visible:outline-none"
                    >
                      <Globe2 size={14} aria-hidden="true" /> Open details
                    </button>
                  </li>
                  <li role="none">
                    <button
                      type="button"
                      role="menuitem"
                      disabled={running}
                      onClick={() => {
                        onCloseMenu();
                        navigate(`/profiles/${profile.id}?edit=1`);
                      }}
                      className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-text transition-colors hover:bg-surface2 focus-visible:bg-surface2 focus-visible:outline-none disabled:opacity-40"
                    >
                      <Pencil size={14} aria-hidden="true" /> Edit
                    </button>
                  </li>
                  <li role="none">
                    <button
                      type="button"
                      role="menuitem"
                      disabled={running}
                      onClick={() => {
                        onCloseMenu();
                        onDelete();
                      }}
                      className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-danger-strong transition-colors hover:bg-danger/10 focus-visible:bg-danger/10 focus-visible:outline-none disabled:opacity-40 dark:text-danger"
                    >
                      <Trash2 size={14} aria-hidden="true" /> Delete
                    </button>
                  </li>
                </ul>
              </>
            ) : null}
          </div>
        </div>
      </div>

      <div className="px-5 pb-4 pt-3">
        <div className="flex items-center justify-between gap-2">
          <span
            className="text-xs font-medium capitalize text-faint"
            data-testid="profile-state-label"
          >
            {STATE_LABELS[profile.status]}
          </span>
          <div className="flex items-center gap-1.5">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => openRecorder(profile.id)}
              data-testid={`record-${profile.id}`}
              title="Record a flow — floating panel, drag anywhere"
            >
              <Video size={12} /> Record
            </Button>
            {running ? (
              <Button variant="secondary" size="sm" disabled={busy} onClick={onStop}>
                <Square size={12} aria-hidden="true" />
                {busy ? "Stopping..." : "Stop"}
              </Button>
            ) : (
              <Button size="sm" disabled={busy || transition} onClick={onLaunch}>
                <Play size={12} aria-hidden="true" />
                {busy ? "Starting..." : "Launch"}
              </Button>
            )}
          </div>
        </div>
        {profile.error ? (
          <p
            className="mt-2 rounded-lg bg-danger/10 px-2.5 py-1.5 text-xs font-medium text-danger-strong dark:text-danger"
            data-testid="profile-error"
          >
            {profile.error}
          </p>
        ) : null}

        <details className="group mt-3 border-t border-line pt-3">
          <summary className="cursor-pointer select-none text-xs font-medium text-brand-600 transition-colors hover:text-brand-700 dark:text-brand-300 dark:hover:text-brand-200">
            Identity &amp; network details
          </summary>
          <div className="mt-2 space-y-3">
            <EnvironmentCard profileId={profile.id} />
            <NetworkCard profile={profile} />
          </div>
        </details>
      </div>
    </Card>
  );
}
