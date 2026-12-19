import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const pickWatchArea = vi.fn();
const releaseWatchPreview = vi.fn().mockResolvedValue(undefined);
const createAlertOnlyWatchTask = vi.fn();

vi.mock("../services/watch", () => ({
  pickWatchArea: (...args: unknown[]) => pickWatchArea(...args),
  openWatchPreview: vi.fn(),
  releaseWatchPreview: (...args: unknown[]) => releaseWatchPreview(...args),
}));

vi.mock("../services/pagePicker", () => ({
  pickElement: vi.fn(),
}));

vi.mock("../services/watchTask", () => ({
  createAlertOnlyWatchTask: (...args: unknown[]) => createAlertOnlyWatchTask(...args),
}));

import { WatchWizard } from "./WatchWizard";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import type { ProfileDescriptor } from "../types";

const profile = {
  id: "profile_1",
  name: "Nairaland browser",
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

describe("WatchWizard", () => {
  beforeEach(() => {
    pickWatchArea.mockReset();
    releaseWatchPreview.mockReset().mockResolvedValue(undefined);
    createAlertOnlyWatchTask.mockReset();
    useProfileStore.setState({ profiles: [profile], loading: false, error: null });
    useTaskStore.setState({ tasks: [], busyId: null, error: null });
  });

  it("shows https:// when the user types only a domain", async () => {
    render(<WatchWizard open onClose={vi.fn()} onCreated={vi.fn()} />);

    fireEvent.change(screen.getByLabelText("Browser"), { target: { value: "profile_1" } });
    const page = screen.getByLabelText("Page") as HTMLInputElement;
    fireEvent.change(page, { target: { value: "nairaland.com" } });
    fireEvent.blur(page);

    await waitFor(() => expect(page.value).toBe("https://nairaland.com"));
  });
});
