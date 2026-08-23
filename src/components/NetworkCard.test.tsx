import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { NetworkCard } from "./NetworkCard";
import type { ProfileDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const profile: ProfileDescriptor = {
    id: "profile_1",
    name: "Marketing",
    engine: "chromium",
    environment: "private",
    network: { mode: "direct", proxy: null, dnsMode: "automatic" },
    startupUrl: "https://example.com",
    headless: false,
    autoRestart: false,
    status: "STOPPED",
    runtimeId: null,
    error: null,
    dataDir: "C:\\profiles\\profile_1",
    createdAtMs: 0,
    updatedAtMs: 0,
  };
  return {
    profile,
    state: {
      statuses: {} as Record<string, unknown>,
      lastTest: {} as Record<string, unknown>,
      loading: false,
      testingProfileId: null as string | null,
      savingCredentialsFor: null as string | null,
      savingConfigFor: null as string | null,
      error: null as string | null,
      loadForProfile: vi.fn(),
      test: vi.fn(),
      saveNetwork: vi.fn(),
      saveCredentials: vi.fn(),
      removeCredentials: vi.fn(),
      clear: vi.fn(),
      clearError: vi.fn(),
    },
  };
});

vi.mock("../stores/networkStore", () => {
  const hook = () => mock.state;
  hook.getState = () => mock.state;
  hook.setState = () => undefined;
  return { useNetworkStore: hook };
});

describe("NetworkCard", () => {
  beforeEach(() => {
    mock.state.statuses = {};
    mock.state.lastTest = {};
    mock.state.testingProfileId = null;
    mock.state.savingCredentialsFor = null;
    mock.state.savingConfigFor = null;
    mock.state.error = null;
    mock.state.loadForProfile.mockReset();
    mock.state.test.mockReset();
    mock.state.saveNetwork.mockReset();
    mock.state.saveCredentials.mockReset();
    mock.state.removeCredentials.mockReset();
  });

  it("renders the direct-mode form", () => {
    render(<NetworkCard profile={mock.profile} />);
    expect(screen.getByTestId("network-mode")).toHaveValue("direct");
    expect(screen.getByText("No connection has been tested yet.")).toBeInTheDocument();
  });

  it("persists the current form before running a connection test", async () => {
    mock.state.saveNetwork.mockResolvedValue(true);
    mock.state.test.mockResolvedValue(undefined);
    render(<NetworkCard profile={mock.profile} />);
    fireEvent.click(screen.getByTestId("network-test"));
    await waitFor(() =>
      expect(mock.state.saveNetwork).toHaveBeenCalledWith("profile_1", {
        mode: "direct",
        proxy: null,
        dnsMode: "automatic",
      }),
    );
    await waitFor(() => expect(mock.state.test).toHaveBeenCalledWith("profile_1"));
  });

  it("does not run a test when the configuration cannot be saved", async () => {
    mock.state.saveNetwork.mockResolvedValue(false);
    mock.state.test.mockResolvedValue(undefined);
    render(<NetworkCard profile={mock.profile} />);
    fireEvent.click(screen.getByTestId("network-test"));
    await waitFor(() => expect(mock.state.saveNetwork).toHaveBeenCalled());
    expect(mock.state.test).not.toHaveBeenCalled();
  });

  it("saves a proxy configuration", async () => {
    mock.state.saveNetwork.mockResolvedValue(true);
    render(<NetworkCard profile={mock.profile} />);
    fireEvent.change(screen.getByTestId("network-mode"), { target: { value: "proxy" } });
    fireEvent.change(screen.getByTestId("network-host"), {
      target: { value: "proxy.example.com" },
    });
    fireEvent.change(screen.getByTestId("network-port"), { target: { value: "8080" } });
    fireEvent.click(screen.getByTestId("network-save"));

    await waitFor(() =>
      expect(mock.state.saveNetwork).toHaveBeenCalledWith("profile_1", {
        mode: "proxy",
        proxy: {
          protocol: "socks5",
          host: "proxy.example.com",
          port: 8080,
          auth: { type: "none" },
        },
        dnsMode: "automatic",
      }),
    );
  });

  it("saves credentials when auth is enabled", async () => {
    mock.state.saveNetwork.mockResolvedValue(true);
    mock.state.saveCredentials.mockResolvedValue(true);
    render(<NetworkCard profile={mock.profile} />);
    fireEvent.change(screen.getByTestId("network-mode"), { target: { value: "proxy" } });
    fireEvent.click(screen.getByTestId("network-auth"));
    fireEvent.change(screen.getByTestId("network-username"), { target: { value: "alice" } });
    fireEvent.change(screen.getByTestId("network-password"), { target: { value: "secret" } });
    fireEvent.click(screen.getByTestId("network-save"));

    await waitFor(() =>
      expect(mock.state.saveCredentials).toHaveBeenCalledWith("profile_1", {
        username: "alice",
        password: "secret",
      }),
    );
  });

  it("warns about gecko authenticated HTTP proxies", () => {
    const gecko = { ...mock.profile, engine: "gecko" as const };
    render(<NetworkCard profile={gecko} />);
    fireEvent.change(screen.getByTestId("network-mode"), { target: { value: "proxy" } });
    fireEvent.change(screen.getByTestId("network-protocol"), { target: { value: "http" } });
    fireEvent.click(screen.getByTestId("network-auth"));
    expect(screen.getByTestId("network-gecko-auth-warning")).toBeInTheDocument();
  });

  it("does not warn about gecko authenticated SOCKS5 proxies", () => {
    const gecko = { ...mock.profile, engine: "gecko" as const };
    render(<NetworkCard profile={gecko} />);
    fireEvent.change(screen.getByTestId("network-mode"), { target: { value: "proxy" } });
    fireEvent.click(screen.getByTestId("network-auth"));
    expect(screen.queryByTestId("network-gecko-auth-warning")).not.toBeInTheDocument();
  });

  it("warns about camoufox authenticated HTTP proxies", () => {
    const camoufox = { ...mock.profile, engine: "camoufox" as const };
    render(<NetworkCard profile={camoufox} />);
    fireEvent.change(screen.getByTestId("network-mode"), { target: { value: "proxy" } });
    fireEvent.change(screen.getByTestId("network-protocol"), { target: { value: "https" } });
    fireEvent.click(screen.getByTestId("network-auth"));
    expect(screen.getByTestId("network-gecko-auth-warning")).toBeInTheDocument();
  });

  it("shows the latest test result", () => {
    mock.state.lastTest.profile_1 = {
      profileId: "profile_1",
      ok: true,
      state: "CONNECTED",
      latencyMs: 42,
      checkedAtMs: 0,
      detail: "Connected via SOCKS5 proxy",
      errorCode: null,
    };
    render(<NetworkCard profile={mock.profile} />);
    expect(screen.getByText("Connected via SOCKS5 proxy")).toBeInTheDocument();
  });
});
