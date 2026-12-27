import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ProfileWizard } from "./ProfileWizard";
import { useAuthStore } from "../stores/authStore";
import { useEngineStore } from "../stores/engineStore";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";
import type { AuthStatus } from "../types";

const dev = vi.hoisted(() => ({ value: true }));
const createMock = vi.hoisted(() => vi.fn());

vi.mock("../hooks/useDeveloperMode", () => ({
  useDeveloperMode: () => dev.value,
}));

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector?: (state: Record<string, unknown>) => unknown) => {
    const state = { create: createMock };
    return selector ? selector(state) : state;
  },
}));

const MANAGED_CHROMIUM = {
  id: "managed",
  label: "Keres Chromium",
  version: "1",
  executable: "",
  source: "managed",
  recommended: true,
};

const FREE = {
  signedIn: false,
  displayLabel: null,
  plan: "free",
  stale: false,
  deviceCount: 0,
  profileCap: 3,
  syncAvailable: false,
  cliAvailable: true,
} as AuthStatus;

function toBrowserStep() {
  render(<ProfileWizard open onClose={() => undefined} />);
  fireEvent.change(screen.getByTestId("wizard-name"), { target: { value: "Work" } });
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
}

function chooseChromium() {
  fireEvent.click(screen.getByTestId("browser-chromium"));
}

function advance(times: number) {
  for (let i = 0; i < times; i += 1) {
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  }
}

describe("ProfileWizard camoufox gate", () => {
  beforeEach(() => {
    dev.value = true;
    resetUpgradeStore();
    useEngineStore.setState({ descriptors: {}, chromiumCandidates: [MANAGED_CHROMIUM] });
  });

  it("shows the option with a Pro badge but opens upgrade on Free", () => {
    useAuthStore.setState({ status: FREE });
    toBrowserStep();
    const card = screen.getByTestId("browser-camoufox");
    expect(card).toHaveTextContent("Pro");
    fireEvent.click(card);
    expect(useUpgradeStore.getState().feature).toBe("Camoufox hardened browser");
  });

  it("selects normally when the runtime is already installed", () => {
    useAuthStore.setState({ status: FREE });
    useEngineStore.setState({
      descriptors: {
        camoufox: {
          engine: "camoufox",
          provider: "managed",
          source: "managed",
          version: "1",
          executable: null,
          available: true,
          protocol: "cdp",
          capabilities: { capabilities: [] },
          compatibility: {
            compatible: true,
            engine: "camoufox",
            requiredVersion: null,
            actualVersion: "1",
            issues: [],
          },
          platform: "win32",
          architecture: "x64",
        },
      },
    });
    toBrowserStep();
    fireEvent.click(screen.getByTestId("browser-camoufox"));
    expect(useUpgradeStore.getState().feature).toBeNull();
    expect(screen.getByTestId("browser-camoufox")).toHaveAttribute("aria-pressed", "true");
  });

  it("offers exactly three browsers and no Recommended/automatic option", () => {
    useAuthStore.setState({ status: FREE });
    toBrowserStep();
    expect(screen.queryByTestId("browser-automatic")).not.toBeInTheDocument();
    expect(screen.getByTestId("browser-chromium")).toBeInTheDocument();
    expect(screen.getByTestId("browser-gecko")).toBeInTheDocument();
    expect(screen.getByTestId("browser-camoufox")).toBeInTheDocument();
  });
});

describe("ProfileWizard developer-mode steps", () => {
  beforeEach(() => {
    dev.value = true;
    resetUpgradeStore();
    useEngineStore.setState({ descriptors: {}, chromiumCandidates: [MANAGED_CHROMIUM] });
    useAuthStore.setState({ status: FREE });
  });

  it("walks browser, device, system, then review", () => {
    toBrowserStep();
    expect(screen.getByTestId("wizard-step-browser")).toBeInTheDocument();
    chooseChromium();
    advance(1);
    expect(screen.getByTestId("wizard-step-device")).toBeInTheDocument();
    expect(screen.queryByTestId("wizard-step-appearance")).not.toBeInTheDocument();
    advance(1);
    expect(screen.getByTestId("wizard-step-appearance")).toBeInTheDocument();
    advance(1);
    expect(screen.getByTestId("wizard-step-review")).toBeInTheDocument();
  });

  it("renders device and appearance pickers with desktop defaults", () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    expect(screen.getByTestId("device-desktop")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("device-mobile")).toHaveAttribute("aria-pressed", "false");
    advance(1);
    expect(screen.getByTestId("appearance-host")).toHaveAttribute("aria-pressed", "true");
  });

  it("picking Mobile selects Android until iOS is chosen", () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    fireEvent.click(screen.getByTestId("device-mobile"));
    expect(screen.getByTestId("device-mobile")).toHaveAttribute("aria-pressed", "true");
    advance(1);
    expect(screen.getByTestId("appearance-android")).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByTestId("appearance-ios"));
    expect(screen.getByTestId("appearance-ios")).toHaveAttribute("aria-pressed", "true");
  });

  it("picking a desktop OS while Mobile yields a desktop device", () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    fireEvent.click(screen.getByTestId("device-mobile"));
    advance(1);
    fireEvent.click(screen.getByTestId("appearance-windows"));
    advance(1);
    expect(screen.getByTestId("wizard-review-device")).toHaveTextContent("desktop");
    expect(screen.getByTestId("wizard-review-appearance")).toHaveTextContent("windows");
  });

  it("summarizes device and appearance on the review step", () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    fireEvent.click(screen.getByTestId("device-tablet"));
    advance(1);
    fireEvent.click(screen.getByTestId("appearance-linux"));
    advance(1);
    expect(screen.getByTestId("wizard-review-device")).toHaveTextContent("tablet");
    expect(screen.getByTestId("wizard-review-appearance")).toHaveTextContent("linux");
  });

  it("disables Mobile while Camoufox is selected", () => {
    useEngineStore.setState({
      descriptors: {
        camoufox: {
          engine: "camoufox",
          provider: "managed",
          source: "managed",
          version: "1",
          executable: null,
          available: true,
          protocol: "cdp",
          capabilities: { capabilities: [] },
          compatibility: {
            compatible: true,
            engine: "camoufox",
            requiredVersion: null,
            actualVersion: "1",
            issues: [],
          },
          platform: "win32",
          architecture: "x64",
        },
      },
    });
    toBrowserStep();
    fireEvent.click(screen.getByTestId("browser-camoufox"));
    advance(1);
    expect(screen.getByTestId("device-mobile")).toBeDisabled();
    expect(screen.getByTestId("device-tablet")).not.toBeDisabled();
  });
});

describe("ProfileWizard agency-first flow", () => {
  beforeEach(() => {
    dev.value = false;
    resetUpgradeStore();
    createMock.mockReset();
    createMock.mockResolvedValue({ id: "p1", name: "Work" });
    useEngineStore.setState({ descriptors: {}, chromiumCandidates: [MANAGED_CHROMIUM] });
    useAuthStore.setState({ status: FREE });
  });

  it("goes browser straight to review with no device or system steps", () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    expect(screen.getByTestId("wizard-step-review")).toBeInTheDocument();
    expect(screen.queryByTestId("wizard-step-identity")).not.toBeInTheDocument();
    expect(screen.queryByTestId("wizard-step-device")).not.toBeInTheDocument();
    expect(screen.queryByTestId("wizard-step-appearance")).not.toBeInTheDocument();
    expect(screen.queryByTestId("wizard-review-device")).not.toBeInTheDocument();
  });

  it("derives the environment from the chosen browser and sends no device pins", async () => {
    toBrowserStep();
    chooseChromium();
    advance(1);
    fireEvent.click(screen.getByRole("button", { name: "Create profile" }));

    await waitFor(() =>
      expect(createMock).toHaveBeenCalledWith({
        name: "Work",
        engine: "chromium",
        chromiumBrowser: "managed",
        environment: "standard",
        appearance: undefined,
        device: undefined,
        network: { mode: "direct", proxy: null, dnsMode: "automatic" },
      }),
    );
  });

  it("cannot continue from the browser step without choosing a browser", () => {
    toBrowserStep();
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    chooseChromium();
    expect(screen.getByRole("button", { name: "Continue" })).not.toBeDisabled();
  });
});
