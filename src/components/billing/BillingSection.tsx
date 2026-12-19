import { useCallback, useEffect, useState } from "react";
import { Crown, Sparkles } from "lucide-react";

import { Badge, Card, CardBody, CardHeader } from "../ui";
import { useSettingsRefresh } from "../../lib/settingsRefresh";
import { formatCredits } from "../../lib/cloudPacks";
import { PricingTable } from "./PricingTable";
import { getBillingSummary, type BillingSummary } from "../../services/billing";
import { useAuthStore } from "../../stores/authStore";
import { useWorkspaceStore } from "../../stores/workspaceStore";

type PlanState = "local" | "free" | "plus" | "pro";

const PLAN_STATE: Record<PlanState, { label: string; description: string }> = {
  local: {
    label: "Guest",
    description: "Keres works without an account. Sign in to unlock free AI and Cloud runs.",
  },
  free: {
    label: "Free",
    description: "Local automation is unlimited. Includes 2,000 managed-AI credits each month.",
  },
  plus: {
    label: "Plus",
    description: "10,000 monthly credits for cloud, AI and app actions, with more workspaces.",
  },
  pro: {
    label: "Pro",
    description: "Unlimited workspaces, 50,000 credits, and one Always-On workspace included.",
  },
};

function planStateOf(summary: BillingSummary | null, signedIn: boolean, plan: string): PlanState {
  if (!signedIn) return "local";
  if (summary?.plan.sku === "plan_pro" || plan === "pro") return "pro";
  if (summary?.plan.sku === "plan_plus" || plan === "plus") return "plus";
  return "free";
}

function PlanStateCard({ summary }: { summary: BillingSummary | null }) {
  const status = useAuthStore((state) => state.status);
  const state = planStateOf(summary, status?.signedIn ?? false, status?.plan ?? "free");
  const meta = PLAN_STATE[state];
  const renewal =
    summary?.plan.periodEndMs && summary.plan.periodEndMs > Date.now()
      ? new Date(summary.plan.periodEndMs).toLocaleDateString(undefined, {
          month: "short",
          day: "numeric",
        })
      : null;

  return (
    <div
      className="mb-4 flex flex-wrap items-start justify-between gap-3 rounded-2xl border border-line bg-surface2/50 p-4"
      data-testid="plan-state"
      data-plan-state={state}
    >
      <div className="flex min-w-0 items-start gap-3">
        <span className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-brand-500/10 text-brand-500">
          {state === "plus" || state === "pro" ? (
            <Crown size={15} aria-hidden="true" />
          ) : (
            <Sparkles size={15} aria-hidden="true" />
          )}
        </span>
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <p className="text-sm font-semibold text-text">
              {state === "local" ? "Using Keres locally" : `${meta.label} plan`}
            </p>
            <Badge tone={state === "plus" || state === "pro" ? "brand" : "neutral"}>
              {meta.label}
            </Badge>
          </div>
          <p className="mt-1 text-xs text-muted">{meta.description}</p>
          {summary ? (
            <p className="mt-1 text-xs text-faint">
              {formatCredits(summary.credits.balance)} credits balance
              {renewal ? ` · renews ${renewal}` : ""}
              {summary.plan.workspaceLimit
                ? ` · ${summary.plan.workspaceLimit} workspace${summary.plan.workspaceLimit === 1 ? "" : "s"}`
                : ""}
            </p>
          ) : state === "free" ? (
            <p className="mt-1 text-xs text-faint">
              Choose a plan below to add Cloud runs and managed AI.
            </p>
          ) : null}
        </div>
      </div>
      {state === "local" ? (
        <p className="text-xs text-faint">Sign in under Account &amp; devices.</p>
      ) : state === "free" ? (
        <p className="text-xs text-faint">Upgrade below.</p>
      ) : (
        <p className="text-xs text-faint">Manage in Workspaces.</p>
      )}
    </div>
  );
}

export function BillingSection() {
  const status = useAuthStore((state) => state.status);
  const orgs = useWorkspaceStore((state) => state.orgs);
  const selectedWorkspaceId = useWorkspaceStore((state) => state.selectedWorkspaceId);
  const loadWorkspaces = useWorkspaceStore((state) => state.load);
  const [summary, setSummary] = useState<BillingSummary | null>(null);

  const orgId =
    orgs.find((org) =>
      org.workspaces.some((workspace) => workspace.workspaceId === selectedWorkspaceId),
    )?.org.orgId ?? orgs[0]?.org.orgId;

  const loadSummary = useCallback(async () => {
    if (!orgId || !status?.signedIn) {
      setSummary(null);
      return;
    }
    try {
      setSummary(await getBillingSummary(orgId));
    } catch {
      setSummary(null);
    }
  }, [orgId, status?.signedIn]);

  useEffect(() => {
    if (orgs.length === 0) void loadWorkspaces();
  }, [orgs.length, loadWorkspaces]);

  useEffect(() => {
    void loadSummary();
  }, [loadSummary]);
  useSettingsRefresh(() => void loadSummary());

  return (
    <Card data-testid="billing-section" id="billing">
      <CardHeader
        title="Plan & credits"
        description="Run scheduled work 24/7 and open Keres Cloud from any device. Change plans anytime."
      />
      <CardBody>
        <PlanStateCard summary={summary} />
        <PricingTable planSku={summary?.plan.sku} />
      </CardBody>
    </Card>
  );
}

