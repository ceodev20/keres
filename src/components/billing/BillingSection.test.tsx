import { render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { BillingSection } from "./BillingSection";
import { resetAuthStore, useAuthStore } from "../../stores/authStore";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import type { AuthStatus } from "../../types";
import type { TenancyOrg } from "../../services/tenancy";

const mock = vi.hoisted(() => ({
  getBillingCatalog: vi.fn(),
  getBillingSummary: vi.fn(),
  startBillingCheckout: vi.fn(),
}));

vi.mock("../../services/billing", () => mock);

vi.mock("../../services/opener", () => ({
  tryOpenExternalUrl: vi.fn().mockResolvedValue(true),
}));

const PRODUCTS = [
  {
    sku: "plan_pro",
    kind: "plan" as const,
    name: "Pro",
    priceCents: 2900,
    currency: "usd",
    credits: 10000,
    period: "month",
    workspaceLimit: 5,
    bonusPercent: 0,
  },
  {
    sku: "plan_agency",
    kind: "plan" as const,
    name: "Agency",
    priceCents: 14900,
    currency: "usd",
    credits: 50000,
    period: "month",
    workspaceLimit: 20,
    bonusPercent: 0,
  },
];

const ORG: TenancyOrg = {
  org: { orgId: "org_1", name: "Agency", plan: "pro" },
  role: "owner",
  workspaces: [
    {
      workspaceId: "ws_1",
      orgId: "org_1",
      name: "Client A",
      status: "active",
      personal: false,
      availability: null,
      role: "owner",
      createdAtMs: 1,
      updatedAtMs: 1,
    },
  ],
};

function authStatus(signedIn: boolean, plan: "free" | "pro"): AuthStatus {
  return {
    signedIn,
    displayLabel: signedIn ? "Owner" : null,
    plan,
    stale: false,
    deviceCount: signedIn ? 1 : 0,
    profileCap: 5,
    syncAvailable: signedIn,
    cliAvailable: signedIn,
  };
}

beforeEach(() => {
  resetAuthStore();
  useWorkspaceStore.setState({ orgs: [ORG], selectedWorkspaceId: "ws_1", loading: false });
  mock.getBillingCatalog.mockResolvedValue({ provider: "freemius", configured: true, products: [] });
  mock.getBillingSummary.mockResolvedValue({
    plan: { sku: "plan_free", status: "inactive", periodEndMs: 0, workspaceLimit: 1 },
    credits: { balance: 0, reserved: 0 },
  });
});

describe("BillingSection plan state", () => {
  it("labels an anonymous user as local", () => {
    useAuthStore.setState({ status: authStatus(false, "free") });
    render(<BillingSection />);
    expect(screen.getByTestId("plan-state")).toHaveAttribute("data-plan-state", "local");
    expect(screen.getByText(/using keres locally/i)).toBeInTheDocument();
  });

  it("labels a signed-in free account distinctly from local and Pro", () => {
    useAuthStore.setState({ status: authStatus(true, "free") });
    render(<BillingSection />);
    expect(screen.getByTestId("plan-state")).toHaveAttribute("data-plan-state", "free");
    expect(screen.getByText(/free plan/i)).toBeInTheDocument();
  });

  it("shows only the Agency upgrade for Pro", async () => {
    useAuthStore.setState({ status: authStatus(true, "pro") });
    mock.getBillingCatalog.mockResolvedValue({
      provider: "freemius",
      configured: true,
      products: PRODUCTS,
    });
    mock.getBillingSummary.mockResolvedValue({
      plan: { sku: "plan_pro", status: "active", periodEndMs: 0, workspaceLimit: 5 },
      credits: { balance: 9000, reserved: 0 },
    });
    render(<BillingSection />);
    expect(await screen.findByRole("button", { name: /upgrade to agency/i })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /choose pro/i })).not.toBeInTheDocument();
  });

  it("shows no plan upgrade buttons on Agency", async () => {
    useAuthStore.setState({ status: authStatus(true, "pro") });
    mock.getBillingCatalog.mockResolvedValue({
      provider: "freemius",
      configured: true,
      products: PRODUCTS,
    });
    mock.getBillingSummary.mockResolvedValue({
      plan: { sku: "plan_agency", status: "active", periodEndMs: 0, workspaceLimit: 20 },
      credits: { balance: 50000, reserved: 0 },
    });
    render(<BillingSection />);
    expect(await screen.findByText(/agency is your current plan/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /upgrade to agency/i })).not.toBeInTheDocument();
  });

  it("shows the agency plan from the organization billing summary", async () => {
    useAuthStore.setState({ status: authStatus(true, "pro") });
    mock.getBillingSummary.mockResolvedValue({
      plan: { sku: "plan_agency", status: "active", periodEndMs: Date.now() + 86400000, workspaceLimit: 20 },
      credits: { balance: 42000, reserved: 0 },
    });
    render(<BillingSection />);
    expect(await screen.findByText(/agency plan/i)).toBeInTheDocument();
    expect(screen.getByTestId("plan-state")).toHaveAttribute("data-plan-state", "agency");
    expect(screen.getByTestId("plan-state")).toHaveTextContent(/42,000 credits/i);
  });
});
