import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CloudPage } from "./Cloud";
import type { CloudStatus } from "../types";

const mock = vi.hoisted(() => ({
  auth: {
    status: null as {
      signedIn: boolean;
      plan: "free" | "plus" | "pro";
      stale: boolean;
      deviceCount: number;
      syncAvailable: boolean;
      cliAvailable: boolean;
    } | null,
    load: vi.fn(async () => undefined),
  },
  profile: {
    profiles: [] as Array<{
      id: string;
      name: string;
      engine?: "automatic" | "chromium" | "gecko" | "camoufox";
      chromiumBrowser?: string;
    }>,
    loading: false,
    load: vi.fn(async () => undefined),
  },
  workspace: {
    orgs: [
      {
        org: { orgId: "org_1", name: "Personal", plan: "pro" },
        role: "owner",
        workspaces: [
          {
            workspaceId: "ws_1",
            orgId: "org_1",
            name: "Personal",
            status: "active",
            personal: true,
            availability: null,
            role: "owner",
            createdAtMs: 0,
            updatedAtMs: 0,
          },
        ],
      },
    ],
    selectedWorkspaceId: "ws_1",
    load: vi.fn(async () => undefined),
  },
  cloud: {
    enableCloud: vi.fn(),
    getCloudStatus: vi.fn(),
    updateCloudSettings: vi.fn(),
    getCloudLocations: vi.fn(async () => [
      {
        code: "fra",
        name: "Frankfurt",
        country: "Germany",
        geoRegion: "eu",
        dataRateGroup: "standard",
        requiresPaidPlan: false,
      },
    ]),
    getCloudNetworkUsage: vi.fn(),
    getCloudNetworkRuns: vi.fn(),
    enrollCloudServer: vi.fn(),
    syncCloudProfiles: vi.fn(async () => 0),
    syncCloudProfileCatalog: vi.fn(async () => undefined),
    disableCloud: vi.fn(async () => undefined),
    removeCloud: vi.fn(async () => undefined),
    clearCloudJobs: vi.fn(async () => 0),
    cancelCloudJob: vi.fn(async () => undefined),
    deleteCloudJob: vi.fn(async () => undefined),
    deleteCloudSchedule: vi.fn(async () => undefined),
    deleteCloudCopy: vi.fn(async () => undefined),
    startCloudScheduleOnServer: vi.fn(async () => undefined),
    runCloudTaskNow: vi.fn(async () => undefined),
    pauseCloudSchedule: vi.fn(async () => undefined),
    resumeCloudSchedule: vi.fn(async () => undefined),
    openCloudRemoteLogin: vi.fn(),
    pullCloudProfile: vi.fn(),
    cloudCheckout: vi.fn(async () => "https://checkout.example"),
  },
  others: {
    listTasks: vi.fn(async () => []),
    listHumanRecordings: vi.fn(async () => []),
    getCredits: vi.fn(async () => null),
    getBillingSummary: vi.fn(async () => null),
    tryOpenExternalUrl: vi.fn(async () => ({ ok: true })),
  },
}));

vi.mock("../stores/authStore", () => {
  const hook = (selector?: (s: typeof mock.auth) => unknown) =>
    selector ? selector(mock.auth) : mock.auth;
  hook.getState = () => mock.auth;
  return { useAuthStore: hook };
});
vi.mock("../stores/profileStore", () => {
  const hook = (selector?: (s: typeof mock.profile) => unknown) =>
    selector ? selector(mock.profile) : mock.profile;
  hook.getState = () => mock.profile;
  return { useProfileStore: hook };
});
vi.mock("../stores/workspaceStore", () => {
  const hook = (selector?: (s: typeof mock.workspace) => unknown) =>
    selector ? selector(mock.workspace) : mock.workspace;
  hook.getState = () => mock.workspace;
  return { useWorkspaceStore: hook };
});
vi.mock("../services/cloud", () => mock.cloud);
vi.mock("../services/task", () => ({ listTasks: mock.others.listTasks }));
vi.mock("../services/humanRecording", () => ({
  listHumanRecordings: mock.others.listHumanRecordings,
}));
vi.mock("../services/tenancy", () => ({ getCredits: mock.others.getCredits }));
vi.mock("../services/billing", () => ({ getBillingSummary: mock.others.getBillingSummary }));
vi.mock("../services/opener", () => ({ tryOpenExternalUrl: mock.others.tryOpenExternalUrl }));
vi.mock("../components/billing/PricingTable", () => ({
  PricingTable: () => <div data-testid="pricing-stub">Plans</div>,
}));
vi.mock("../components/CloudRemoteLogin", () => ({ CloudRemoteLoginModal: () => null }));

function statusWithMachine(state: "stopped" | "running" = "stopped"): CloudStatus {
  return {
    enabled: true,
    settings: {
      accountId: "acct_1",
      workspaceId: "ws_1",
      maxJobMinutes: 5,
      browserSessionMinutes: 30,
      defaultProfileId: "profile_1",
      updatedAtMs: 1,
    },
    machines: [
      {
        machineId: "machine_1",
        provider: "managed",
        profileGroupId: "profile_1",
        region: "fra",
        size: "standard",
        keyMode: "escrow",
        state,
        imageVersion: "1",
        lastWakeAtMs: 0,
        lastSleepAtMs: 0,
      },
    ],
    jobs: [],
    schedules: [],
    usageMinutes: 0,
    caps: { monthlyMinutes: 600, maxJobMinutes: 60, wakeBufferMs: 0, bootDeadlineMs: 0 },
    addons: {
      monthlyComputeQuantity: 0,
      oneTimeComputeMinutes: 0,
      oneTimeExpiresAtMs: 0,
      monthlyStorage: false,
      oneTimeStorageUntilMs: 0,
      periodEndMs: 0,
    },
  };
}

function renderPage() {
  return render(
    <MemoryRouter>
      <CloudPage />
    </MemoryRouter>,
  );
}

describe("CloudPage", () => {
  beforeEach(() => {
    mock.auth.status = {
      signedIn: false,
      plan: "free",
      stale: false,
      deviceCount: 1,
      syncAvailable: false,
      cliAvailable: false,
    };
    mock.profile.profiles = [
      { id: "profile_1", name: "Work", engine: "chromium", chromiumBrowser: "edge" },
    ];
    mock.profile.loading = false;
    mock.cloud.enableCloud.mockReset();
    mock.cloud.enableCloud.mockResolvedValue(statusWithMachine().machines[0]);
    mock.cloud.getCloudStatus.mockReset();
    mock.cloud.getCloudStatus.mockResolvedValue(null);
    mock.cloud.updateCloudSettings.mockReset();
    mock.cloud.disableCloud.mockClear();
    mock.cloud.removeCloud.mockClear();
    mock.cloud.enrollCloudServer.mockReset();
    mock.cloud.enrollCloudServer.mockResolvedValue({
      runCommand: "curl https://runner.example/install | sh",
      token: "secret",
    });
    mock.cloud.getCloudNetworkUsage.mockReset();
    mock.cloud.getCloudNetworkUsage.mockResolvedValue({
      entries: [],
      totalCredits: 0,
      totalBytes: 0,
      totalHours: 0,
      fixedIpCredits: 0,
      fixedIpHours: 0,
      dataCredits: 0,
      dataBytes: 0,
    });
    mock.cloud.getCloudNetworkRuns.mockReset();
    mock.cloud.getCloudNetworkRuns.mockResolvedValue({ totalRuns: 0, runs: [] });
    Object.values(mock.others).forEach((value) => {
      if (typeof value === "function" && "mockClear" in value)
        (value as { mockClear: () => void }).mockClear();
    });
  });

  it("asks signed-out visitors to sign in", async () => {
    renderPage();
    expect(await screen.findByText(/Sign in to use Keres Cloud/i)).toBeInTheDocument();
  });

  it("shows plans to a signed-in free user", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "free",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    renderPage();
    expect(await screen.findByText(/Choose Plus or Pro to use Cloud/i)).toBeInTheDocument();
    expect(screen.getByTestId("pricing-stub")).toBeInTheDocument();
  });

  it("asks for a profile before setup", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    mock.profile.profiles = [];
    renderPage();
    expect(await screen.findByText(/Create a browser profile first/i)).toBeInTheDocument();
  });

  it("walks a Plus user through on-demand managed setup", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    renderPage();
    fireEvent.click(await screen.findByTestId("cloud-purpose-on_demand"));
    fireEvent.click(screen.getByTestId("cloud-runner-managed"));
    fireEvent.click(screen.getByTestId("cloud-review"));
    fireEvent.click(screen.getByTestId("cloud-enable-submit"));
    await waitFor(() => expect(mock.cloud.enableCloud).toHaveBeenCalled());
    const args = mock.cloud.enableCloud.mock.calls[0]![1] as { execution?: string; pack?: string };
    expect(mock.cloud.enableCloud.mock.calls[0]![0]).toBe("profile_1");
    expect(args.execution).toBeUndefined();
    expect(args.pack).toBe("balanced");
  });

  it("starts Always-On managed setup", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "pro",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    renderPage();
    fireEvent.click(await screen.findByTestId("cloud-purpose-always_on"));
    fireEvent.click(screen.getByTestId("cloud-runner-managed"));
    fireEvent.click(screen.getByTestId("cloud-review"));
    fireEvent.click(screen.getByTestId("cloud-enable-submit"));
    await waitFor(() => expect(mock.cloud.enableCloud).toHaveBeenCalled());
    const args = mock.cloud.enableCloud.mock.calls[0]![1] as { execution?: string };
    expect(args.execution).toBe("always_on");
  });

  it("generates a BYO server command without managed setup", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    renderPage();
    fireEvent.click(await screen.findByTestId("cloud-purpose-always_on"));
    fireEvent.click(screen.getByTestId("cloud-runner-byo"));
    fireEvent.click(screen.getByTestId("cloud-enroll-generate"));
    expect(await screen.findByTestId("cloud-enroll-command")).toHaveTextContent(
      "curl https://runner.example/install | sh",
    );
    expect(mock.cloud.enrollCloudServer).toHaveBeenCalledWith("profile_1", true);
    expect(mock.cloud.enableCloud).not.toHaveBeenCalled();
  });

  it("shows the dashboard for Plus and lazy-loads network usage", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    mock.cloud.getCloudStatus.mockResolvedValue(statusWithMachine());
    renderPage();
    expect(await screen.findByTestId("cloud-tabs")).toBeInTheDocument();
    expect(screen.getByTestId("cloud-stats")).toBeInTheDocument();
    expect(mock.cloud.getCloudNetworkUsage).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("tab", { name: "Usage" }));
    await waitFor(() => expect(mock.cloud.getCloudNetworkUsage).toHaveBeenCalled());
    await waitFor(() => expect(mock.cloud.getCloudNetworkRuns).toHaveBeenCalled());
  });

  it("shows the saved default profile with its browser name", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    mock.cloud.getCloudStatus.mockResolvedValue(statusWithMachine());
    renderPage();
    fireEvent.click(await screen.findByRole("tab", { name: "Settings" }));
    const select = (
      await screen.findByText("Default browser profile")
    ).parentElement?.querySelector("select");
    expect(select).toBeTruthy();
    expect(select).toHaveValue("profile_1");
    expect(select).toHaveTextContent("Work · Microsoft Edge");
    mock.cloud.updateCloudSettings.mockResolvedValue({
      accountId: "acct_1",
      workspaceId: "ws_1",
      maxJobMinutes: 5,
      browserSessionMinutes: 30,
      defaultProfileId: "",
      updatedAtMs: 2,
    });
    fireEvent.change(select!, { target: { value: "" } });
    await waitFor(() =>
      expect(mock.cloud.updateCloudSettings).toHaveBeenCalledWith({ defaultProfileId: "" }),
    );
  });

  it("requires a verification modal before turning off a running cloud browser", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    mock.cloud.getCloudStatus.mockResolvedValue(statusWithMachine("running"));
    renderPage();
    fireEvent.click(await screen.findByRole("tab", { name: "Settings" }));
    fireEvent.click(await screen.findByRole("button", { name: "Turn off" }));
    expect(mock.cloud.disableCloud).not.toHaveBeenCalled();
    expect(await screen.findByText("Turn off Cloud?")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Turn off Cloud" }));
    await waitFor(() => expect(mock.cloud.disableCloud).toHaveBeenCalledWith("machine_1", "ws_1"));
  });

  it("disables Turn off when the managed cloud is already stopped", async () => {
    mock.auth.status = {
      signedIn: true,
      plan: "plus",
      stale: false,
      deviceCount: 1,
      syncAvailable: true,
      cliAvailable: false,
    };
    mock.cloud.getCloudStatus.mockResolvedValue(statusWithMachine("stopped"));
    renderPage();
    fireEvent.click(await screen.findByRole("tab", { name: "Settings" }));
    expect(await screen.findByRole("button", { name: "Cloud is off" })).toBeDisabled();
  });
});
