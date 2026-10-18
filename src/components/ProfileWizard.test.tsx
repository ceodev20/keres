import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ProfileWizard } from "./ProfileWizard";
import { useAuthStore } from "../stores/authStore";
import { useEngineStore } from "../stores/engineStore";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";
import type { AuthStatus } from "../types";

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector?: (state: Record<string, unknown>) => unknown) => {
    const state = { create: vi.fn() };
    return selector ? selector(state) : state;
  },
}));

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

describe("ProfileWizard camoufox gate", () => {
  beforeEach(() => {
    resetUpgradeStore();
    useEngineStore.setState({ descriptors: {} });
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
});

describe("ProfileWizard device and appearance", () => {
  beforeEach(() => {
    resetUpgradeStore();
    useEngineStore.setState({ descriptors: {} });
    useAuthStore.setState({ status: FREE });
  });

  function advance(times: number) {
    for (let i = 0; i < times; i += 1) {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    }
  }

  it("walks one question per step: browser, identity, device, system, review", () => {
    toBrowserStep();
    expect(screen.getByTestId("wizard-step-browser")).toBeInTheDocument();
    advance(1);
    expect(screen.getByTestId("wizard-step-identity")).toBeInTheDocument();
    expect(screen.queryByTestId("wizard-step-device")).not.toBeInTheDocument();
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
    advance(2);
    expect(screen.getByTestId("device-desktop")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByTestId("device-mobile")).toHaveAttribute("aria-pressed", "false");
    advance(1);
    expect(screen.getByTestId("appearance-host")).toHaveAttribute("aria-pressed", "true");
  });

  it("picking Mobile selects Android until iOS is chosen", () => {
    toBrowserStep();
    advance(2);
    fireEvent.click(screen.getByTestId("device-mobile"));
    expect(screen.getByTestId("device-mobile")).toHaveAttribute("aria-pressed", "true");
    advance(1);
    expect(screen.getByTestId("appearance-android")).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByTestId("appearance-ios"));
    expect(screen.getByTestId("appearance-ios")).toHaveAttribute("aria-pressed", "true");
  });

  it("picking a desktop OS while Mobile yields a desktop device", () => {
    toBrowserStep();
    advance(2);
    fireEvent.click(screen.getByTestId("device-mobile"));
    advance(1);
    fireEvent.click(screen.getByTestId("appearance-windows"));
    advance(1);
    expect(screen.getByTestId("wizard-review-device")).toHaveTextContent("desktop");
    expect(screen.getByTestId("wizard-review-appearance")).toHaveTextContent("windows");
  });

  it("summarizes device and appearance on the review step", () => {
    toBrowserStep();
    advance(2);
    fireEvent.click(screen.getByTestId("device-tablet"));
    advance(1);
    fireEvent.click(screen.getByTestId("appearance-linux"));
    advance(1);
    expect(screen.getByTestId("wizard-review-device")).toHaveTextContent("tablet");
    expect(screen.getByTestId("wizard-review-appearance")).toHaveTextContent("linux");
  });

  it("disables Mobile while Camoufox is selected", () => {
    // Installed runtime set BEFORE render so the gate lets the pick through
    // (a post-render setState would leave the click handler on stale state).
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
    expect(screen.getByTestId("browser-camoufox")).toHaveAttribute("aria-pressed", "true");
    advance(2);
    expect(screen.getByTestId("device-mobile")).toBeDisabled();
    expect(screen.getByTestId("device-tablet")).not.toBeDisabled();
  });
});
