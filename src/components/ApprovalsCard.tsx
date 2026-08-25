import { useEffect } from "react";
import { ShieldAlert } from "lucide-react";

import { Badge, Button, Card, CardBody, CardHeader } from "./ui";
import { useAgentStore } from "../stores/agentStore";
import type { ApprovalRiskLevel } from "../types";

const RISK_TONE: Record<ApprovalRiskLevel, "info" | "warning" | "danger"> = {
  low: "info",
  medium: "warning",
  high: "danger",
  critical: "danger",
};

/** Plain-language action labels (choices, not capability names — §51). */
const TOOL_LABELS: Record<string, string> = {
  snapshot: "Read the page",
  screenshot: "Take a screenshot",
  navigate: "Open a website",
  wait_for_load: "Wait for the page",
  click: "Click a page element",
  fill: "Fill a form field",
  press_key: "Press a key",
  scroll: "Scroll the page",
  evaluate: "Run page script",
};

function approvalToolLabel(tool: string): string {
  return TOOL_LABELS[tool] ?? tool.replace(/_/g, " ");
}

/**
 * Stage 22 human-in-the-loop surface: pending approval requests with enough
 * context to decide (what / why / where / effect), never technical detail.
 */
export function ApprovalsCard({ agentId }: { agentId?: string }) {
  const approvals = useAgentStore((state) => state.approvals);
  const busyId = useAgentStore((state) => state.approvalBusyId);
  const loadApprovals = useAgentStore((state) => state.loadApprovals);
  const decideApproval = useAgentStore((state) => state.decideApproval);

  useEffect(() => {
    void loadApprovals();
    // Refresh on mount and whenever the parent re-mounts the card (run start).
    // Live events refresh the list through the store subscription.
  }, [loadApprovals]);

  const relevant0 = approvals ?? [];
  const relevant = agentId ? relevant0.filter((entry) => entry.agentId === agentId) : relevant0;

  if (relevant.length === 0) return null;

  return (
    <Card data-testid="approvals-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <ShieldAlert
              size={13}
              className="text-warning-strong dark:text-warning"
              aria-hidden="true"
            />
            Needs your approval
            <Badge tone="warning">{relevant.length}</Badge>
          </span>
        }
      />
      <CardBody className="space-y-3">
        {relevant.map((request) => (
          <div
            key={request.id}
            className="rounded-xl border border-line bg-surface2 px-3 py-3"
            data-testid={`approval-${request.id}`}
          >
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm font-medium text-text">
                Wants to {approvalToolLabel(request.tool)}
              </span>
              <Badge tone={RISK_TONE[request.risk] ?? "warning"}>{request.risk} risk</Badge>
              <span className="ml-auto text-xs text-faint">
                expires {new Date(request.expiresAtMs).toLocaleTimeString()}
              </span>
            </div>
            <p className="mt-1 text-xs text-muted">
              Using profile “{request.profileId}”. Reason: {request.reason}.
            </p>
            {request.preview ? (
              <p
                className="mt-2 break-words rounded-lg bg-surface px-2.5 py-1.5 text-xs text-text"
                data-testid="approval-preview"
              >
                “{request.preview}”
              </p>
            ) : null}
            <div className="mt-3 flex items-center gap-2">
              <Button
                size="sm"
                disabled={busyId === request.id}
                onClick={() => void decideApproval(request.id, true)}
                data-testid={`approve-${request.id}`}
              >
                Approve
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={busyId === request.id}
                onClick={() => void decideApproval(request.id, false)}
                data-testid={`deny-${request.id}`}
              >
                Deny
              </Button>
              <span className="text-xs text-faint">
                Approving lets the agent perform exactly this action once.
              </span>
            </div>
          </div>
        ))}
      </CardBody>
    </Card>
  );
}
