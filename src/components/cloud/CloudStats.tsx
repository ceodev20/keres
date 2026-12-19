import { Card, CardBody } from "../ui";
import { formatCredits } from "../../lib/cloudPacks";
import type { CreditSummary } from "../../services/tenancy";
import type { CloudStatus } from "../../types";
import { formatDateTime } from "./helpers";

function MiniStat({
  label,
  value,
  detail,
  percent,
}: {
  label: string;
  value: string;
  detail?: string;
  percent?: number;
}) {
  return (
    <Card>
      <CardBody className="space-y-1.5 p-4">
        <p className="text-[11px] font-semibold uppercase tracking-wide text-faint">{label}</p>
        <p className="text-xl font-semibold tracking-tight text-text">{value}</p>
        {typeof percent === "number" ? (
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface2">
            <div
              className="h-full rounded-full bg-brand-gradient"
              style={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
            />
          </div>
        ) : null}
        {detail ? <p className="text-xs text-muted">{detail}</p> : null}
      </CardBody>
    </Card>
  );
}

export function CloudStats({
  status,
  credits,
  planCredits,
}: {
  status: CloudStatus | null;
  credits: CreditSummary | null;
  planCredits: number;
}) {
  if (!status) {
    return (
      <div className="grid gap-3 sm:grid-cols-3">
        <MiniStat label="Usage balance" value="..." detail="Loading cloud usage" />
        <MiniStat label="Active work" value="..." detail="Checking machine state" />
        <MiniStat label="Next cloud run" value="..." detail="Loading schedule" />
      </div>
    );
  }
  const balance = credits?.wallet.balanceCredits ?? 0;
  const reserved = credits?.wallet.reservedCredits ?? 0;
  const planRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind === "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const bonusRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind !== "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const spent = (credits?.ledger ?? [])
    .filter((entry) => entry.kind === "debit")
    .reduce((sum, entry) => sum + Math.max(0, entry.credits), 0);
  const percent =
    planCredits > 0 ? Math.min(100, Math.round((Math.max(0, spent) / planCredits) * 100)) : 0;
  const next = [...(status.schedules ?? [])]
    .filter((schedule) => schedule.state === "queued")
    .sort((a, b) => a.runAtMs - b.runAtMs)[0];
  const activeJobs =
    status.jobs.filter(
      (job) => job.state === "queued" || job.state === "claimed" || job.state === "running",
    ).length;
  const machine = status.machines[0];

  return (
    <div className="grid gap-3 sm:grid-cols-3" data-testid="cloud-stats">
      <MiniStat
        label="Usage balance"
        value={`${formatCredits(balance)} credits`}
        percent={percent}
        detail={
          `${formatCredits(planRemaining)} plan + ${formatCredits(bonusRemaining)} bonus` +
          (reserved > 0 ? ` - ${formatCredits(reserved)} reserved` : "")
        }
      />
      <MiniStat
        label="Active work"
        value={activeJobs > 0 ? `${activeJobs} running` : "Idle"}
        detail={
          machine
            ? `Machine ${machine.state} - ${machine.region}`
            : "Turn on cloud to run tasks unattended"
        }
      />
      <MiniStat
        label="Next cloud run"
        value={next ? formatDateTime(next.runAtMs) : "Nothing queued"}
        detail={next?.scheduleLabel || next?.timezone || "Cloud tasks run on their schedule"}
      />
    </div>
  );
}
