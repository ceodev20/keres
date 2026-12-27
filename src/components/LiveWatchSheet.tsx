import { useEffect, useMemo, useState } from "react";
import { Cloud, Eye, Pause, Play, Radar, RefreshCw, Square, Trash2, Wand2 } from "lucide-react";

import { useProfileStore } from "../stores/profileStore";
import { useWatchStore } from "../stores/watchStore";
import type {
  TaskDefinition,
  WatchEventKind,
  WatchEventSummary,
  WatchFilter,
  WatchOpenMode,
  WatchTrigger,
} from "../types";
import { Badge, Button, Field, Input, Modal, Select, Switch, toast } from "./ui";
import { PageOutlinePicker } from "./PageOutlinePicker";
import { getCloudStatus, syncCloudProfile, syncCloudWatch } from "../services/cloud";
import { profileBrowserLabel } from "../lib/engines";
import { normalizeWatchUrl } from "../lib/url";

const EVENT_OPTIONS: Array<{ value: WatchEventKind; label: string }> = [
  { value: "child_added", label: "A new item appears" },
  { value: "child_removed", label: "An item disappears" },
  { value: "text_changed", label: "Text changes" },
  { value: "text_matched", label: "Text matches a word or pattern" },
  { value: "attribute_changed", label: "A status or colour changes" },
  { value: "element_appeared", label: "A popup or element appears" },
  { value: "element_hidden", label: "A popup or element disappears" },
];

const EVENT_SHORT: Record<WatchEventKind, string> = {
  child_added: "new items",
  child_removed: "items disappearing",
  text_changed: "text changes",
  text_matched: "matching text",
  attribute_changed: "status changes",
  element_appeared: "new popups",
  element_hidden: "hidden popups",
};

const EMPTY_HISTORY: WatchEventSummary[] = [];

const PHASE_LABEL: Record<string, string> = {
  stopped: "Not watching",
  arming: "Starting",
  armed: "Watching",
  paused: "Paused",
  running: "Running your task",
  needs_attention: "Needs a look",
};

const PHASE_TONE: Record<string, "neutral" | "brand" | "success" | "warning" | "danger"> = {
  stopped: "neutral",
  arming: "brand",
  armed: "success",
  paused: "warning",
  running: "brand",
  needs_attention: "danger",
};

function defaultWatch(task: TaskDefinition): WatchTrigger {
  const existing = task.watches?.[0];
  return {
    watcherId: existing?.watcherId || `watch_${task.id}`,
    profileId: existing?.profileId || "",
    pageUrl: existing?.pageUrl || "",
    target: {
      selector: existing?.target.selector || "",
      frameSelector: existing?.target.frameSelector ?? null,
    },
    event: existing?.event || "child_added",
    filter: existing?.filter ?? null,
    cooldownMs: existing?.cooldownMs ?? 1_500,
    alertIncludeText: existing?.alertIncludeText ?? true,
    health: existing?.health ?? { reloadAfterMinutes: 5, watchdogMinutes: 0 },
    attribute: existing?.attribute || "class",
    itemKeyAttribute: existing?.itemKeyAttribute || "href",
    openMode: existing?.openMode ?? "same_tab",
    itemSelector: existing?.itemSelector ?? null,
    listEdge: existing?.listEdge ?? "any",
    ignoreScrollMs: existing?.ignoreScrollMs ?? 0,
  };
}

export function LiveWatchSheet({
  task,
  open,
  onClose,
}: {
  task: TaskDefinition | null;
  open: boolean;
  onClose: () => void;
}) {
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const statuses = useWatchStore((state) => state.statuses);
  const busyId = useWatchStore((state) => state.busyId);
  const error = useWatchStore((state) => state.error);
  const load = useWatchStore((state) => state.load);
  const loadHistory = useWatchStore((state) => state.loadHistory);
  const pickArea = useWatchStore((state) => state.pickArea);
  const releasePreview = useWatchStore((state) => state.releasePreview);
  const configure = useWatchStore((state) => state.configure);
  const arm = useWatchStore((state) => state.arm);
  const disarm = useWatchStore((state) => state.disarm);
  const pause = useWatchStore((state) => state.pause);
  const resume = useWatchStore((state) => state.resume);
  const test = useWatchStore((state) => state.test);
  const checkNow = useWatchStore((state) => state.checkNow);
  const clearError = useWatchStore((state) => state.clearError);

  const status = task ? statuses[task.id] : undefined;
  const history = useWatchStore((state) =>
    task ? (state.history[task.id] ?? EMPTY_HISTORY) : EMPTY_HISTORY,
  );
  const [draft, setDraft] = useState<WatchTrigger | null>(null);
  const [keyword, setKeyword] = useState("");
  const [useRegex, setUseRegex] = useState(false);
  const [picking, setPicking] = useState(false);
  const [outlineOpen, setOutlineOpen] = useState(false);
  const [areaLabel, setAreaLabel] = useState("");
  const [saving, setSaving] = useState(false);
  const [adding, setAdding] = useState(false);
  const [tested, setTested] = useState("");

  useEffect(() => {
    if (!open || !task) return;
    const next = defaultWatch(task);
    setDraft(next);
    setKeyword(next.filter?.contains ?? next.filter?.regex ?? "");
    setUseRegex(Boolean(next.filter?.regex));
    setAreaLabel("");
    setTested("");
    clearError();
    void loadProfiles();
    void load(task.id);
    void loadHistory(task.id);
  }, [open, task, loadProfiles, load, loadHistory, clearError]);

  const active = status?.armed === true;
  const phase = status?.phase ?? "stopped";
  const busy = task ? busyId === task.id : false;

  const resolvedPageUrl = normalizeWatchUrl(draft?.pageUrl ?? "");
  const canPick = Boolean(draft?.profileId && resolvedPageUrl);
  const canStart = Boolean(
    task &&
    draft?.profileId &&
    resolvedPageUrl &&
    draft?.target.selector.trim() &&
    (draft.event !== "text_matched" || keyword.trim()),
  );

  const commitPageUrl = () => {
    const page = normalizeWatchUrl(draft?.pageUrl ?? "");
    if (draft && page !== draft.pageUrl) setDraft({ ...draft, pageUrl: page });
    return page;
  };

  const closeSheet = () => {
    if (draft?.profileId && resolvedPageUrl && !active) {
      void releasePreview(draft.profileId, resolvedPageUrl);
    }
    onClose();
  };

  const eventNeedsText = draft?.event === "text_matched";
  const summary = useMemo(() => {
    if (!draft) return "";
    const event = EVENT_OPTIONS.find((option) => option.value === draft.event)?.label ?? "";
    return `${event} on ${resolvedPageUrl || "the chosen page"}`;
  }, [draft, resolvedPageUrl]);

  if (!task) return null;

  const updateDraft = (patch: Partial<WatchTrigger>) => {
    setDraft((current) => (current ? { ...current, ...patch } : current));
  };

  const pick = async () => {
    if (!draft) return;
    const page = commitPageUrl();
    if (!draft.profileId || !page) {
      toast("error", "Choose a profile and enter the page first.");
      return;
    }
    setPicking(true);
    clearError();
    try {
      const picked = await pickArea(draft.profileId, page);
      if (picked) {
        updateDraft({
          target: { selector: picked.selector },
          event: picked.itemSelector ? "child_added" : "text_changed",
          itemSelector: picked.itemSelector ?? null,
          itemKeyAttribute: picked.keyAttribute || draft.itemKeyAttribute,
        });
        setAreaLabel(
          `${picked.text.trim().slice(0, 60) || "Selected area"}${
            picked.itemCount ? ` · ${picked.itemCount} items` : ""
          }`,
        );
        toast(
          "success",
          picked.itemCount
            ? `Found ${picked.itemCount} item${picked.itemCount === 1 ? "" : "s"} in this area.`
            : "Selected this area. It may be a single element, not a list.",
        );
      }
    } finally {
      try {
        await releasePreview(draft.profileId, page);
      } catch {
        /* the preview may already be closed */
      }
      setPicking(false);
    }
  };

  const chooseOutline = (node: import("../types").PageOutlineNode) => {
    updateDraft({
      target: { selector: node.selector, frameSelector: draft?.target.frameSelector ?? null },
      itemSelector: node.itemSelector ?? null,
    });
    setOutlineOpen(false);
    setAreaLabel(node.label);
    toast("success", `Selected ${node.label}.`);
  };

  const start = async () => {
    if (!draft || !canStart) return;
    const page = commitPageUrl();
    if (!page) return;
    const filter: WatchFilter | null = keyword.trim()
      ? useRegex
        ? { regex: keyword.trim(), caseSensitive: false }
        : { contains: keyword.trim(), caseSensitive: false }
      : null;
    const watch: WatchTrigger = { ...draft, pageUrl: page, filter };
    setSaving(true);
    try {
      const existing = task.watches ?? [];
      const next = adding ? [...existing, watch] : [watch, ...existing.slice(1)];
      const saved = await configure(task.id, next);
      if (!saved) return;
      const ok = await arm(task.id);
      if (ok) {
        toast("success", "Watching. Keres will run the workflow when it changes.");
        void loadHistory(task.id);
        onClose();
      }
    } finally {
      setSaving(false);
    }
  };

  const stop = async () => {
    const ok = await disarm(task.id);
    if (ok) toast("success", "Watch stopped.");
  };

  const remove = async () => {
    await disarm(task.id);
    const saved = await configure(task.id, []);
    if (saved) {
      toast("success", "Watch removed.");
      onClose();
    }
  };

  const addAnother = () => {
    if (!task) return;
    const base = defaultWatch(task);
    setDraft({
      ...base,
      watcherId: `watch_${Date.now()}`,
      target: { ...base.target, selector: "" },
    });
    setKeyword("");
    setUseRegex(false);
    setAreaLabel("");
    setTested("");
    setAdding(true);
  };

  const removeOne = async (watcherId: string) => {
    if (!task) return;
    const next = (task.watches ?? []).filter((watch) => watch.watcherId !== watcherId);
    await disarm(task.id);
    const saved = await configure(task.id, next);
    if (saved && next.length > 0) {
      await arm(task.id);
    }
    if (saved) toast("success", "Watched area removed.");
  };

  const moveToCloud = async () => {
    if (!task) return;
    setSaving(true);
    try {
      await syncCloudWatch(task.id);
      const status = await getCloudStatus();
      const machine = status.machines[0];
      if (!machine) throw new Error("Set up Cloud watching first.");
      await syncCloudProfile(machine.profileGroupId, "escrow");
      toast("success", "Watch moved to Cloud.");
      onClose();
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not move the watch to Cloud.");
    } finally {
      setSaving(false);
    }
  };

  const runTest = async () => {
    const result = await test(task.id);
    if (result) {
      setTested(result.event.text || result.event.key || "Test event detected.");
    }
  };

  const scanNow = async () => {
    const ok = await checkNow(task.id);
    if (ok) toast("success", "Checked the page for new items.");
  };

  const healthMinutes = draft?.health.reloadAfterMinutes ?? 0;

  const footer = (
    <div className="flex w-full flex-wrap items-center justify-between gap-2">
      <div className="flex flex-wrap gap-2">
        {active ? (
          <>
            {status?.paused ? (
              <Button
                size="sm"
                variant="secondary"
                disabled={busy}
                onClick={() => void resume(task.id)}
              >
                <Play size={12} /> Resume
              </Button>
            ) : (
              <Button
                size="sm"
                variant="secondary"
                disabled={busy}
                onClick={() => void pause(task.id)}
              >
                <Pause size={12} /> Pause
              </Button>
            )}
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void runTest()}>
              <Radar size={12} /> Test
            </Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void scanNow()}>
              <RefreshCw size={12} className={busy ? "animate-spin" : ""} /> Check now
            </Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void stop()}>
              <Square size={12} /> Stop
            </Button>
          </>
        ) : null}
        {(task.watches?.length ?? 0) > 0 ? (
          <>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy || saving}
              onClick={() => void moveToCloud()}
            >
              <Cloud size={12} /> Keep running in Cloud
            </Button>
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => void remove()}>
              <Trash2 size={12} /> Remove all
            </Button>
          </>
        ) : null}
      </div>
      <div className="flex gap-2">
        <Button variant="ghost" size="sm" onClick={closeSheet}>
          Close
        </Button>
        <Button size="sm" disabled={!canStart || saving || busy} onClick={() => void start()}>
          {saving ? "Starting..." : active ? "Save and restart" : "Save and start watching"}
        </Button>
      </div>
    </div>
  );

  return (
    <Modal
      open={open}
      onClose={closeSheet}
      title={
        <span className="flex items-center gap-2">
          <Eye size={15} className="text-brand-500" aria-hidden="true" />
          Watch this page
        </span>
      }
      footer={footer}
    >
      <div className="space-y-4" data-testid="live-watch-sheet">
        <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface2/60 px-3 py-2">
          <Badge tone={PHASE_TONE[phase] ?? "neutral"}>{PHASE_LABEL[phase] ?? phase}</Badge>
          <span className="text-sm font-medium text-text">{task.name}</span>
          {status ? (
            <span className="text-xs text-muted">
              {status.itemCount} item{status.itemCount === 1 ? "" : "s"} · {status.eventCount} event
              {status.eventCount === 1 ? "" : "s"}
              {status.lastCheckAtMs
                ? ` · checked ${new Date(status.lastCheckAtMs).toLocaleTimeString()}`
                : ""}
              {status.pending > 0 ? ` · ${status.pending} waiting` : ""}
            </span>
          ) : null}
          {status?.lastError ? (
            <span className="w-full text-xs text-danger">{status.lastError}</span>
          ) : null}
        </div>

        <p className="text-xs leading-relaxed text-muted">
          Pick the area that changes. Keres watches while the app is open and does not use AI while
          idle.
        </p>

        {(task.watches?.length ?? 0) > 0 ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2/40 p-3">
            <p className="text-xs font-medium text-text">Watched areas</p>
            {(task.watches ?? []).map((watch, index) => (
              <div
                key={watch.watcherId}
                className="flex items-center justify-between gap-2 text-xs"
              >
                <span className="truncate text-muted">
                  Area {index + 1} · {EVENT_SHORT[watch.event]}
                </span>
                <button
                  type="button"
                  className="text-muted hover:text-danger"
                  onClick={() => void removeOne(watch.watcherId)}
                  aria-label={`Remove area ${index + 1}`}
                >
                  <Trash2 size={12} />
                </button>
              </div>
            ))}
            <Button size="sm" variant="ghost" onClick={addAnother}>
              Add another area on this page
            </Button>
          </div>
        ) : null}

        {adding ? (
          <p className="text-xs text-brand-600">
            Adding a new watched area. Pick its changing element below.
          </p>
        ) : null}

        <Field label="Browser" htmlFor="watch-profile">
          <Select
            id="watch-profile"
            value={draft?.profileId ?? ""}
            onChange={(event) => updateDraft({ profileId: event.target.value })}
          >
            <option value="">Choose a profile...</option>
            {profiles.map((profile) => (
              <option key={profile.id} value={profile.id}>
                {profile.name} · {profileBrowserLabel(profile)}
              </option>
            ))}
          </Select>
        </Field>

        <Field
          label="Page"
          htmlFor="watch-page-url"
          hint="Open the page you want to follow. A domain is enough — Keres adds https://."
        >
          <Input
            id="watch-page-url"
            value={draft?.pageUrl ?? ""}
            onChange={(event) => updateDraft({ pageUrl: event.target.value })}
            onBlur={() => updateDraft({ pageUrl: normalizeWatchUrl(draft?.pageUrl ?? "") })}
            placeholder="example.com/inbox"
          />
        </Field>

        <div className="rounded-xl border border-line px-3 py-3">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <p className="text-sm font-medium text-text">Area to watch</p>
              <p className="mt-0.5 text-xs text-muted">
                Pick the list, table, chat pane, or element that changes.
              </p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                size="sm"
                variant="secondary"
                disabled={!canPick || picking || busy}
                onClick={() => void pick()}
              >
                <Wand2 size={12} /> {picking ? "Click in the browser..." : "Pick on page"}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={!canPick || busy}
                onClick={() => setOutlineOpen(true)}
                data-testid="watch-browse-outline"
              >
                Browse page
              </Button>
            </div>
          </div>
          <p className="mt-2 text-xs text-text">
            {areaLabel || (draft?.target.selector ? "Area selected" : "No area picked yet")}
          </p>
        </div>

        <Field label="When it changes" htmlFor="watch-event">
          <Select
            id="watch-event"
            value={draft?.event ?? "child_added"}
            onChange={(event) => updateDraft({ event: event.target.value as WatchEventKind })}
          >
            {EVENT_OPTIONS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </Select>
        </Field>

        <details className="rounded-xl border border-line px-3 py-2" data-testid="watch-advanced">
          <summary className="cursor-pointer text-xs font-medium text-muted">
            Advanced settings
          </summary>
          <div className="mt-3 space-y-3">
            <Field
              label="Check this page again"
              htmlFor="watch-refresh-interval"
              hint="Some sites only change when the page is refreshed."
            >
              <Select
                id="watch-refresh-interval"
                value={String(healthMinutes)}
                onChange={(event) =>
                  updateDraft({
                    health: {
                      ...(draft?.health ?? {}),
                      reloadAfterMinutes: Number(event.target.value),
                    },
                  })
                }
              >
                <option value="0">Only when the page updates itself</option>
                <option value="1">Every minute</option>
                <option value="5">Every 5 minutes</option>
                <option value="15">Every 15 minutes</option>
                <option value="30">Every 30 minutes</option>
              </Select>
            </Field>

            <Field label="When a new item appears" htmlFor="watch-open-mode">
              <Select
                id="watch-open-mode"
                value={draft?.openMode ?? "same_tab"}
                onChange={(event) => updateDraft({ openMode: event.target.value as WatchOpenMode })}
              >
                <option value="same_tab">Stay on this page</option>
                <option value="new_tab">Open it in a new tab</option>
                <option value="new_tab_close_after">Open it in a new tab, then close it</option>
              </Select>
            </Field>

            <div className="rounded-lg border border-line bg-surface2/50 px-3 py-2">
              <p className="text-xs font-medium text-text">What counts as an item?</p>
              <p className="mt-0.5 text-[11px] text-muted">
                {draft?.itemSelector
                  ? "Items detected inside this area"
                  : "Direct items in this area"}
              </p>
            </div>

            <div className="rounded-lg border border-line bg-surface2/50 px-3 py-2">
              <p className="text-xs font-medium text-text">Embedded section</p>
              <p className="mt-0.5 text-[11px] text-muted">
                {draft?.target.frameSelector ? "An embedded section is selected" : "Main page"}
              </p>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Where new items appear" htmlFor="watch-list-edge">
                <Select
                  id="watch-list-edge"
                  value={draft?.listEdge ?? "any"}
                  onChange={(event) =>
                    updateDraft({ listEdge: event.target.value as "any" | "top" | "bottom" })
                  }
                >
                  <option value="any">Anywhere</option>
                  <option value="top">At the top</option>
                  <option value="bottom">At the bottom</option>
                </Select>
              </Field>
              <div className="flex items-end pb-1">
                <Switch
                  checked={(draft?.ignoreScrollMs ?? 0) > 0}
                  onChange={(next) => updateDraft({ ignoreScrollMs: next ? 1500 : 0 })}
                  label="Ignore scrolling"
                />
              </div>
            </div>

            <Field
              label={
                eventNeedsText ? "Match this word or pattern" : "Only when text contains (optional)"
              }
              htmlFor="watch-filter"
            >
              <div className="flex flex-wrap items-center gap-2">
                <Input
                  id="watch-filter"
                  value={keyword}
                  onChange={(event) => setKeyword(event.target.value)}
                  placeholder={
                    eventNeedsText ? "e.g. price, invoice, payment" : "Leave blank for any change"
                  }
                  className="min-w-[220px] flex-1"
                />
                <Switch checked={useRegex} onChange={setUseRegex} label="Use a pattern" />
                <span className="text-xs text-muted">pattern</span>
              </div>
            </Field>

            <div className="grid gap-3 sm:grid-cols-2">
              <Field label="Wait before alerting again" htmlFor="watch-cooldown">
                <Select
                  id="watch-cooldown"
                  value={String(draft?.cooldownMs ?? 1500)}
                  onChange={(event) => updateDraft({ cooldownMs: Number(event.target.value) })}
                >
                  <option value="1000">1 second</option>
                  <option value="1500">1.5 seconds</option>
                  <option value="3000">3 seconds</option>
                  <option value="5000">5 seconds</option>
                </Select>
              </Field>
              <div className="flex items-end pb-2">
                <div className="flex items-center gap-2">
                  <Switch
                    checked={draft?.alertIncludeText ?? true}
                    onChange={(value) => updateDraft({ alertIncludeText: value })}
                    label="Include the changed text in alerts"
                  />
                  <span className="text-sm text-text">Include text in alerts</span>
                </div>
              </div>
            </div>
          </div>
        </details>

        <p className="text-xs text-muted">{summary}. Runs while Keres is open.</p>

        {active && status?.itemCount === 0 ? (
          <div className="rounded-xl border border-warning/40 bg-warning/5 px-3 py-2 text-xs text-warning-strong">
            Keres does not see repeated items in this area. Pick the list that contains the items,
            then try again.
          </div>
        ) : null}

        {active && status && status.eventCount === 0 ? (
          <div className="rounded-xl border border-line bg-surface2/60 px-3 py-2 text-xs text-muted">
            No new items yet. If this site only changes after a refresh, choose a check interval
            above or use <strong className="text-text">Check now</strong>.
          </div>
        ) : null}

        {tested ? (
          <p className="rounded-xl border border-line bg-surface2/60 px-3 py-2 text-xs text-text">
            Test event: {tested}
          </p>
        ) : null}

        {history.length > 0 ? (
          <div className="space-y-1">
            <p className="text-xs font-medium text-muted">Recent events</p>
            <ul className="max-h-32 space-y-1 overflow-y-auto">
              {history.slice(0, 8).map((event) => (
                <li
                  key={`${event.atMs}-${event.key}`}
                  className="flex items-start gap-2 rounded-lg bg-surface2/60 px-2 py-1.5 text-xs"
                >
                  <span className="shrink-0 text-faint">
                    {new Date(event.atMs).toLocaleTimeString()}
                  </span>
                  <span className="min-w-0 flex-1 break-words text-muted">{event.summary}</span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}

        {error ? <p className="text-xs text-danger">{error}</p> : null}
      </div>
      <PageOutlinePicker
        open={outlineOpen}
        onClose={() => setOutlineOpen(false)}
        profileId={draft?.profileId ?? ""}
        pageUrl={resolvedPageUrl}
        onChoose={chooseOutline}
      />
    </Modal>
  );
}
