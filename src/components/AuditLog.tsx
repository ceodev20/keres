import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";

import { Badge, Button, Card, CardBody, Select, type BadgeTone } from "./ui";
import { useEnterpriseStore } from "../stores/enterpriseStore";
import type { AuditResult } from "../types";

function resultTone(result: AuditResult): BadgeTone {
  switch (result) {
    case "allowed":
      return "success";
    case "denied":
      return "warning";
    case "failed":
      return "danger";
  }
}

function formatTime(timestampMs: number): string {
  const date = new Date(timestampMs);
  return date.toLocaleTimeString();
}

/**
 * Persistent audit history (Stage 18). Every protected action records its
 * actual outcome here; sensitive values never enter an audit event. This
 * section is the only enterprise surface visible to personal users - it is
 * their own action history.
 */
export function AuditLog() {
  const { audit, auditLoading, auditError, queryAudit } = useEnterpriseStore();
  const [result, setResult] = useState<"" | AuditResult>("");

  useEffect(() => {
    void queryAudit({ limit: 50 });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const refresh = () => {
    void queryAudit({
      limit: 50,
      result: result === "" ? null : result,
    });
  };

  return (
    <section className="space-y-3" data-testid="audit-section">
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-text">Audit log</h2>
          <p className="text-xs text-faint">
            Persistent record of protected actions. Sensitive values are never recorded.
          </p>
        </div>
        <Button variant="ghost" size="sm" disabled={auditLoading} onClick={refresh}>
          <RefreshCw size={13} aria-hidden="true" />
          {auditLoading ? "Loading..." : "Refresh"}
        </Button>
      </div>

      {auditError !== null ? (
        <p role="alert" className="text-sm text-danger-strong dark:text-danger">
          {auditError}
        </p>
      ) : null}

      <Card>
        <CardBody className="py-3.5">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <label htmlFor="audit-result" className="text-xs font-medium text-muted">
              Outcome
            </label>
            <Select
              id="audit-result"
              value={result}
              onChange={(event) => setResult(event.target.value as "" | AuditResult)}
              onBlur={() => void queryAudit({ limit: 50, result: result === "" ? null : result })}
              className="w-40"
              data-testid="audit-result-filter"
            >
              <option value="">All</option>
              <option value="allowed">Allowed</option>
              <option value="denied">Denied</option>
              <option value="failed">Failed</option>
            </Select>
          </div>

          {audit === null && !auditLoading ? (
            <p className="text-sm text-muted">No audit events loaded yet.</p>
          ) : null}
          {audit !== null && audit.events.length === 0 ? (
            <p className="text-sm text-muted" data-testid="audit-empty">
              No recorded actions yet. Launching, editing, or deleting a browser will appear here.
            </p>
          ) : null}
          {audit !== null && audit.events.length > 0 ? (
            <>
              <ul className="space-y-1" data-testid="audit-list">
                {audit.events.map((event) => (
                  <li
                    key={event.eventId}
                    className="flex flex-wrap items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-xs odd:bg-surface"
                  >
                    <span className="font-mono text-muted">{formatTime(event.timestampMs)}</span>
                    <span className="min-w-0 flex-1 truncate font-mono text-text">
                      {event.action}
                      {event.resourceId !== null ? (
                        <span className="ml-1 text-faint">({event.resourceId})</span>
                      ) : null}
                    </span>
                    <Badge tone={resultTone(event.result)}>{event.result}</Badge>
                  </li>
                ))}
              </ul>
              <div className="mt-2 flex items-center justify-between text-[11px] text-faint">
                <span>
                  Showing the most recent {audit.events.length} event
                  {audit.events.length === 1 ? "" : "s"}.
                </span>
                {audit.skippedMalformed > 0 ? (
                  <span>{audit.skippedMalformed} unreadable line(s) skipped.</span>
                ) : null}
              </div>
            </>
          ) : null}
        </CardBody>
      </Card>
    </section>
  );
}
