import { useEffect, useState } from "react";

import { EnvironmentCard } from "../components/EnvironmentCard";
import { LoadingState } from "../components/LoadingState";
import { NetworkCard } from "../components/NetworkCard";
import { initProfileEvents, useProfileStore } from "../stores/profileStore";
import { initNetworkEvents, useNetworkStore } from "../stores/networkStore";
import { useEnvironmentStore } from "../stores/environmentStore";
import type {
  ProfileDescriptor,
  ProfileEngine,
  ProfileEnvironment,
  ProfileNetwork,
  ProfileState,
  ProxyProtocol,
  UpdateProfileRequest,
} from "../types";

const PROTOCOL_LABELS: Record<ProxyProtocol, string> = {
  http: "HTTP",
  https: "HTTPS",
  socks5: "SOCKS5",
};

function describeNetwork(network: ProfileNetwork): string {
  if (network.mode === "direct" || !network.proxy) {
    return "Direct";
  }
  return PROTOCOL_LABELS[network.proxy.protocol];
}

const STATE_STYLES: Record<ProfileState, string> = {
  STOPPED: "bg-slate-100 text-slate-700",
  STARTING: "bg-amber-100 text-amber-700",
  RUNNING: "bg-emerald-100 text-emerald-700",
  STOPPING: "bg-amber-100 text-amber-700",
  CRASHED: "bg-red-100 text-red-700",
  ERROR: "bg-red-100 text-red-700",
};

const ENGINE_LABELS: Record<ProfileEngine, string> = {
  automatic: "Automatic",
  chromium: "Chromium",
  gecko: "Gecko",
  camoufox: "Camoufox",
};

const ENVIRONMENT_LABELS: Record<ProfileEnvironment, string> = {
  standard: "Standard",
  private: "Private",
  automation: "Automation",
  developer: "Developer",
  custom: "Custom",
};

function StateBadge({ state }: { state: ProfileState }) {
  return (
    <span
      className={`rounded-full px-2 py-0.5 text-xs font-medium ${STATE_STYLES[state]}`}
      data-testid="profile-state-badge"
    >
      {state}
    </span>
  );
}

function formatDate(ms: number | null): string {
  if (ms === null || ms <= 0) return "-";
  return new Date(ms).toLocaleString();
}

export function Profiles() {
  const {
    profiles,
    loading,
    busyId,
    error,
    load,
    create,
    update,
    remove,
    launch,
    stop,
    clearError,
  } = useProfileStore();

  const [name, setName] = useState("");
  const [engine, setEngine] = useState<ProfileEngine>("automatic");
  const [environment, setEnvironment] = useState<ProfileEnvironment>("standard");
  const [startupUrl, setStartupUrl] = useState("");
  const [headless, setHeadless] = useState(false);

  useEffect(() => {
    initProfileEvents();
    initNetworkEvents();
    void load();
  }, [load]);

  async function handleCreate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const created = await create({
      name,
      engine,
      environment,
      startupUrl: startupUrl.trim() === "" ? undefined : startupUrl.trim(),
      headless,
    });
    if (created) {
      setName("");
      setStartupUrl("");
      setHeadless(false);
      setEngine("automatic");
      setEnvironment("standard");
    }
  }

  if (loading && profiles.length === 0) {
    return <LoadingState label="Loading profiles..." />;
  }

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold text-slate-900">Profiles</h1>
        <p className="text-sm text-slate-500">
          Isolated browser environments. Each profile keeps its own persistent browser data.
        </p>
      </header>

      {error ? (
        <div className="flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-4 py-3">
          <p className="text-sm text-red-700" role="alert">
            {error}
          </p>
          <button
            type="button"
            onClick={clearError}
            className="text-sm font-medium text-red-700 underline"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      <form
        onSubmit={handleCreate}
        className="space-y-4 rounded-lg border border-slate-200 bg-white p-5 shadow-sm"
      >
        <div className="grid grid-cols-2 gap-4">
          <div>
            <label htmlFor="name" className="mb-1 block text-sm font-medium text-slate-700">
              Name
            </label>
            <input
              id="name"
              type="text"
              value={name}
              onChange={(event) => setName(event.target.value)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
              placeholder="e.g. Marketing"
            />
          </div>

          <div>
            <label htmlFor="engine" className="mb-1 block text-sm font-medium text-slate-700">
              Engine
            </label>
            <select
              id="engine"
              value={engine}
              onChange={(event) => setEngine(event.target.value as ProfileEngine)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
            >
              <option value="automatic">Automatic</option>
              <option value="chromium">Chromium</option>
              <option value="gecko">Gecko</option>
              <option value="camoufox">Camoufox</option>
            </select>
          </div>

          <div>
            <label htmlFor="environment" className="mb-1 block text-sm font-medium text-slate-700">
              Environment
            </label>
            <select
              id="environment"
              value={environment}
              onChange={(event) => setEnvironment(event.target.value as ProfileEnvironment)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
            >
              <option value="standard">Standard</option>
              <option value="private">Private</option>
              <option value="automation">Automation</option>
              <option value="developer">Developer</option>
              <option value="custom">Custom</option>
            </select>
          </div>

          <div>
            <label htmlFor="startupUrl" className="mb-1 block text-sm font-medium text-slate-700">
              Start page (optional)
            </label>
            <input
              id="startupUrl"
              type="text"
              value={startupUrl}
              onChange={(event) => setStartupUrl(event.target.value)}
              className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
              placeholder="https://example.com"
            />
          </div>
        </div>

        <label className="flex items-center gap-2 text-sm text-slate-700">
          <input
            type="checkbox"
            checked={headless}
            onChange={(event) => setHeadless(event.target.checked)}
            className="rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
          />
          Headless
        </label>

        <div>
          <button
            type="submit"
            disabled={busyId !== null || name.trim() === ""}
            className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {busyId === "new" ? "Creating..." : "Create profile"}
          </button>
        </div>
      </form>

      <section>
        <h2 className="mb-2 text-lg font-semibold text-slate-900">Profiles</h2>
        {profiles.length === 0 ? (
          <p className="text-sm text-slate-500">No profiles yet.</p>
        ) : (
          <ul className="space-y-3">
            {profiles.map((profile) => (
              <ProfileRow
                key={profile.id}
                profile={profile}
                busy={busyId === profile.id}
                onLaunch={() => void launch(profile.id)}
                onStop={() => void stop(profile.id)}
                onUpdate={(request) => void update(profile.id, request)}
                onDelete={(force) => {
                  useEnvironmentStore.getState().clear(profile.id);
                  useNetworkStore.getState().clear(profile.id);
                  void remove(profile.id, force);
                }}
              />
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

function ProfileRow({
  profile,
  busy,
  onLaunch,
  onStop,
  onUpdate,
  onDelete,
}: {
  profile: ProfileDescriptor;
  busy: boolean;
  onLaunch: () => void;
  onStop: () => void;
  onUpdate: (request: UpdateProfileRequest) => void;
  onDelete: (force?: boolean) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [confirmingDelete, setConfirmingDelete] = useState(false);

  const running = profile.status === "RUNNING";
  const transition = profile.status === "STARTING" || profile.status === "STOPPING";

  return (
    <li className="rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <p className="font-medium text-slate-900">{profile.name}</p>
            <StateBadge state={profile.status} />
          </div>
          <p className="mt-0.5 truncate text-xs text-slate-500">
            {ENGINE_LABELS[profile.engine]} · {ENVIRONMENT_LABELS[profile.environment]} · Network{" "}
            {describeNetwork(profile.network)}
          </p>
          <p className="text-xs text-slate-500">
            <span className="font-mono">{profile.id}</span>
            {profile.runtimeId ? ` · runtime ${profile.runtimeId}` : ""}
          </p>
          <p className="text-xs text-slate-500">
            Created {formatDate(profile.createdAtMs)} · Updated {formatDate(profile.updatedAtMs)}
            {profile.headless ? " · headless" : ""}
          </p>
          {profile.error ? (
            <p className="mt-1 text-xs font-medium text-red-600" data-testid="profile-error">
              {profile.error}
            </p>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {running ? (
            <button
              type="button"
              disabled={busy}
              onClick={onStop}
              className="rounded-md bg-slate-100 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-200 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? "Stopping..." : "Stop"}
            </button>
          ) : (
            <button
              type="button"
              disabled={busy || transition}
              onClick={onLaunch}
              className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? "Starting..." : "Launch"}
            </button>
          )}
          <button
            type="button"
            disabled={busy || running}
            onClick={() => setEditing((value) => !value)}
            className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Edit
          </button>
          {confirmingDelete ? (
            <>
              <button
                type="button"
                disabled={busy}
                onClick={() => onDelete(false)}
                className="rounded-md bg-red-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-red-700 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Confirm
              </button>
              <button
                type="button"
                onClick={() => setConfirmingDelete(false)}
                className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50"
              >
                Cancel
              </button>
            </>
          ) : (
            <button
              type="button"
              disabled={busy}
              onClick={() => setConfirmingDelete(true)}
              className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-red-50 hover:text-red-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Delete
            </button>
          )}
        </div>
      </div>
      {editing ? (
        <ProfileEditForm
          profile={profile}
          busy={busy}
          onSave={onUpdate}
          onCancel={() => setEditing(false)}
        />
      ) : null}
      <EnvironmentCard profileId={profile.id} />
      <NetworkCard profile={profile} />
    </li>
  );
}

function ProfileEditForm({
  profile,
  busy,
  onSave,
  onCancel,
}: {
  profile: ProfileDescriptor;
  busy: boolean;
  onSave: (request: UpdateProfileRequest) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(profile.name);
  const [engine, setEngine] = useState<ProfileEngine>(profile.engine);
  const [environment, setEnvironment] = useState<ProfileEnvironment>(profile.environment);
  const [startupUrl, setStartupUrl] = useState(profile.startupUrl ?? "");
  const [headless, setHeadless] = useState(profile.headless);

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const trimmedUrl = startupUrl.trim();
    onSave({
      name,
      engine,
      environment,
      ...(trimmedUrl === "" ? { clearStartupUrl: true } : { startupUrl: trimmedUrl }),
      headless,
    });
    onCancel();
  }

  return (
    <form
      onSubmit={handleSubmit}
      className="mt-4 space-y-3 border-t border-slate-200 pt-4"
      data-testid="profile-edit-form"
    >
      <div className="grid grid-cols-2 gap-3">
        <div>
          <label htmlFor="edit-name" className="mb-1 block text-xs font-medium text-slate-700">
            Name
          </label>
          <input
            id="edit-name"
            type="text"
            value={name}
            onChange={(event) => setName(event.target.value)}
            className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          />
        </div>
        <div>
          <label htmlFor="edit-engine" className="mb-1 block text-xs font-medium text-slate-700">
            Engine
          </label>
          <select
            id="edit-engine"
            value={engine}
            onChange={(event) => setEngine(event.target.value as ProfileEngine)}
            className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          >
            <option value="automatic">Automatic</option>
            <option value="chromium">Chromium</option>
            <option value="gecko">Gecko</option>
            <option value="camoufox">Camoufox</option>
          </select>
        </div>
        <div>
          <label
            htmlFor="edit-environment"
            className="mb-1 block text-xs font-medium text-slate-700"
          >
            Environment
          </label>
          <select
            id="edit-environment"
            value={environment}
            onChange={(event) => setEnvironment(event.target.value as ProfileEnvironment)}
            className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          >
            <option value="standard">Standard</option>
            <option value="private">Private</option>
            <option value="automation">Automation</option>
            <option value="developer">Developer</option>
            <option value="custom">Custom</option>
          </select>
        </div>
        <div>
          <label
            htmlFor="edit-startup-url"
            className="mb-1 block text-xs font-medium text-slate-700"
          >
            Start page
          </label>
          <input
            id="edit-startup-url"
            type="text"
            value={startupUrl}
            onChange={(event) => setStartupUrl(event.target.value)}
            className="w-full rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          />
        </div>
      </div>
      <label className="flex items-center gap-2 text-sm text-slate-700">
        <input
          type="checkbox"
          checked={headless}
          onChange={(event) => setHeadless(event.target.checked)}
          className="rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
        />
        Headless
      </label>
      <div className="flex items-center gap-2">
        <button
          type="submit"
          disabled={busy || name.trim() === ""}
          className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {busy ? "Saving..." : "Save"}
        </button>
        <button
          type="button"
          onClick={onCancel}
          className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50"
        >
          Cancel
        </button>
      </div>
    </form>
  );
}
