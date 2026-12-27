import { useEffect, useState } from "react";
import { Building2, ChevronRight } from "lucide-react";
import { Link } from "react-router-dom";

import { getBillingSummary, type BillingSummary } from "../services/billing";
import { useWorkspaceStore } from "../stores/workspaceStore";
import { Card, CardBody } from "./ui";

export function WorkspaceSummaryCard() {
  const orgs = useWorkspaceStore((state) => state.orgs);
  const selectedWorkspaceId = useWorkspaceStore((state) => state.selectedWorkspaceId);
  const load = useWorkspaceStore((state) => state.load);
  const [billing, setBilling] = useState<BillingSummary | null>(null);

  const org =
    orgs.find((entry) =>
      entry.workspaces.some((workspace) => workspace.workspaceId === selectedWorkspaceId),
    ) ?? orgs[0];
  const workspace =
    org?.workspaces.find((entry) => entry.workspaceId === selectedWorkspaceId) ??
    org?.workspaces[0];

  useEffect(() => {
    if (orgs.length === 0) void load();
  }, [orgs.length, load]);

  const orgId = org?.org.orgId;
  useEffect(() => {
    if (!orgId) {
      setBilling(null);
      return;
    }
    void getBillingSummary(orgId)
      .then(setBilling)
      .catch(() => setBilling(null));
  }, [orgId]);

  const plan =
    billing?.plan.sku === "plan_pro" || org?.org.plan === "pro"
      ? "Pro"
      : billing?.plan.sku === "plan_plus" || org?.org.plan === "plus"
        ? "Plus"
        : "Free";
  const limit = billing?.plan.workspaceLimit ?? (plan === "Pro" ? -1 : plan === "Plus" ? 5 : 1);
  const count = org?.workspaces.length ?? 0;

  return (
    <Card>
      <CardBody className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-500/10 text-brand-500">
            <Building2 size={16} />
          </span>
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold text-text">
              {workspace?.personal ? "Default workspace" : (workspace?.name ?? "Workspaces")}
            </p>
            <p className="mt-0.5 text-xs text-muted">
              {plan} plan · {count}/{limit} workspaces
            </p>
          </div>
        </div>
        <Link
          to="/workspaces"
          className="inline-flex items-center gap-1 rounded-lg border border-line bg-surface px-3 py-1.5 text-xs font-medium text-text hover:bg-surface2"
        >
          Manage workspaces <ChevronRight size={13} />
        </Link>
      </CardBody>
    </Card>
  );
}
