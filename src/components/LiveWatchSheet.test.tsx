import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const configureWatch = vi.fn();
const armWatch = vi.fn();
const listProfiles = vi.fn();
const listWatches = vi.fn();
const watchStatus = vi.fn();
const watchHistory = vi.fn();
const pickWatchArea = vi.fn();

vi.mock("../services/watch", () => ({
  configureWatch: (...args: unknown[]) => configureWatch(...args),
  armWatch: (...args: unknown[]) => armWatch(...args),
  disarmWatch: vi.fn(),
  pauseWatch: vi.fn(),
  resumeWatch: vi.fn(),
  watchStatus: (...args: unknown[]) => watchStatus(...args),
  listWatches: (...args: unknown[]) => listWatches(...args),
  watchHistory: (...args: unknown[]) => watchHistory(...args),
  testWatch: vi.fn(),
  pickWatchArea: (...args: unknown[]) => pickWatchArea(...args),
  releaseWatchTarget: vi.fn(),
  subscribeWatchEvents: vi.fn().mockResolvedValue(() => undefined),
  WATCH_EVENT_CHANNEL: "watch://event",
}));

vi.mock("../services/task", () => ({
  reportRemoteAlert: vi.fn().mockResolvedValue(undefined),
}));

import { LiveWatchSheet } from "./LiveWatchSheet";
import { useProfileStore } from "../stores/profileStore";
import { resetWatchStore } from "../stores/watchStore";
import type { ProfileDescriptor, TaskDefinition } from "../types";

const task = {
  id: "task_1",
  name: "WhatsApp lead watch",
  description: "",
  agentId: "local",
  goal: "Reply",
  instructions: "",
  priority: "normal",
  outputPolicy: "save_result",
  executionTarget: "recording",
  constraints: {},
  retry: { maxAttempts: 1, backoffMs: 5000 },
  dependsOn: [],
  recordingId: "rec_1",
  schedule: null,
  watch: null,
  status: "ready",
  version: 1,
  createdAtMs: 1,
  updatedAtMs: 1,
  schemaVersion: 5,
} as unknown as TaskDefinition;

const profile = {
  id: "profile_1",
  name: "WhatsApp",
  engine: "chromium",
  environment: "standard",
  network: { mode: "direct", proxy: null, dnsMode: "system" },
  startupUrl: null,
  headless: false,
  autoRestart: false,
  status: "stopped",
  runtimeId: null,
  error: null,
  dataDir: "",
  createdAtMs: 1,
  updatedAtMs: 1,
} as unknown as ProfileDescriptor;

describe("LiveWatchSheet", () => {
  beforeEach(() => {
    resetWatchStore();
    useProfileStore.setState({ profiles: [profile], loading: false, error: null });
    listWatches.mockResolvedValue([]);
    watchStatus.mockResolvedValue({
      taskId: task.id,
      watcherId: "watch_task_1",
      taskName: task.name,
      profileId: profile.id,
      pageUrl: "",
      selector: "",
      event: "child_added",
      phase: "stopped",
      armed: false,
      paused: false,
      sessionId: "",
      pageId: "",
      lastEventAtMs: 0,
      lastError: "",
      eventCount: 0,
      pending: 0,
      updatedAtMs: 0,
    });
    watchHistory.mockResolvedValue([]);
    configureWatch.mockResolvedValue(task);
    armWatch.mockResolvedValue({
      taskId: task.id,
      watcherId: "watch_task_1",
      taskName: task.name,
      profileId: profile.id,
      pageUrl: "https://example.com/inbox",
      selector: "#pane-side",
      event: "child_added",
      phase: "armed",
      armed: true,
      paused: false,
      sessionId: "s1",
      pageId: "p1",
      lastEventAtMs: 0,
      lastError: "",
      eventCount: 0,
      pending: 0,
      updatedAtMs: 1,
    });
    pickWatchArea.mockResolvedValue({
      selector: "#pane-side",
      tag: "div",
      text: "Chats",
      pageUrl: "https://example.com/inbox",
    });
  });

  afterEach(() => {
    resetWatchStore();
    listProfiles.mockReset();
    vi.clearAllMocks();
  });

  it("picks an area and saves a live watch", async () => {
    const onClose = vi.fn();
    render(<LiveWatchSheet task={task} open onClose={onClose} />);

    expect(screen.getByText("Watch this page")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Browser"), {
      target: { value: profile.id },
    });
    fireEvent.change(screen.getByLabelText("Page"), {
      target: { value: "https://example.com/inbox" },
    });
    fireEvent.click(screen.getByRole("button", { name: /pick on page/i }));
    await waitFor(() => expect(pickWatchArea).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByText("Chats")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: /save and start watching/i }));
    await waitFor(() => expect(configureWatch).toHaveBeenCalled());
    await waitFor(() => expect(armWatch).toHaveBeenCalledWith(task.id));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
  });

  it("refuses to start without a picked area", () => {
    render(<LiveWatchSheet task={task} open onClose={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("Browser"), {
      target: { value: profile.id },
    });
    fireEvent.change(screen.getByLabelText("Page"), {
      target: { value: "https://example.com/inbox" },
    });
    expect(screen.getByRole("button", { name: /save and start watching/i })).toBeDisabled();
  });
});


