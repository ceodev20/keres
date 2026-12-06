import { useCallback, useEffect, useState } from "react";
import { CloudDownload, CloudUpload, RefreshCw } from "lucide-react";

import {
  applyCloudProfileState,
  getCloudProfileSyncStatus,
  saveCloudProfileState,
} from "../services/cloudProfileSync";
import type { CloudProfileSyncState, CloudProfileSyncStatus } from "../types";
import { Badge, Button, Card, CardBody, CardHeader } from "./ui";

const LABELS: Record<CloudProfileSyncState, string> = {
  noCloud: "No cloud state",
  upToDate: "Cloud up to date",
  cloudNewer: "Cloud has newer changes",
  localNewer: "Local changes not saved",
  conflict: "Conflict",
  pulled: "Cloud applied",
  uploaded: "Saved to cloud",
  pending: "Upload pending",
  unavailable: "Cloud unavailable",
  running: "Browser running",
};

function tone(state: CloudProfileSyncState): "success" | "warning" | "danger" | "neutral" {
  if (state === "upToDate" || state === "pulled" || state === "uploaded") return "success";
  if (state === "conflict") return "danger";
  if (state === "cloudNewer" || state === "localNewer" || state === "pending") return "warning";
  return "neutral";
}

function when(ms: number): string {
  return ms > 0 ? new Date(ms).toLocaleString() : "not yet";
}

export function CloudSyncCard({
  profileId,
  running,
}: {
  profileId: string;
  running: boolean;
}) {
  const [status, setStatus] = useState<CloudProfileSyncStatus | null>(null);
  const [busy, setBusy] = useState<"refresh" | "save" | null>(null);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");

  const load = useCallback(async () => {
    try {
      setStatus(await getCloudProfileSyncStatus(profileId));
    } catch {
      // The card still shows the local actions when cloud is unavailable.
    }
  }, [profileId]);

  useEffect(() => {
    void load();
    if (running) return;
    const timer = window.setTimeout(() => void load(), 3_500);
    return () => window.clearTimeout(timer);
  }, [load, running]);

  const refresh = async () => {
    setBusy("refresh");
    setError("");
    setNotice("");
    try {
      await applyCloudProfileState(profileId);
      await load();
      setNotice("This profile now uses the cloud browser state.");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Cloud state could not be applied.");
    } finally {
      setBusy(null);
    }
  };

  const save = async () => {
    setBusy("save");
    setError("");
    setNotice("");
    try {
      const result = await saveCloudProfileState(profileId);
      setStatus(result);
      if (result.state === "uploaded") {
        setNotice("This computer's browser state was saved to Cloud.");
      } else if (result.state === "noCloud") {
        setError("This profile does not have cloud browser state yet.");
      } else {
        setError(result.message);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Cloud state could not be saved.");
    } finally {
      setBusy(null);
    }
  };

  const state = status?.state ?? "unavailable";
  const blocked = running || busy !== null;

  return (
    <Card>
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <RefreshCw size={14} className="text-brand-500" aria-hidden="true" />
            Cloud browser state
          </span>
        }
        description="Keep this profile aligned with the same browser state used by Cloud and the PWA."
      />
      <CardBody className="space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone={tone(state)}>{LABELS[state]}</Badge>
          {status?.pending ? <Badge tone="warning">Upload pending</Badge> : null}
        </div>
        <p className="text-xs text-muted">
          {status?.message ?? "Checking cloud state..."}
        </p>
        {status ? (
          <dl className="grid gap-1 text-xs text-faint sm:grid-cols-2">
            <div>Cloud saved: {when(status.createdAtMs)}</div>
            <div>This computer changed: {when(status.localUpdatedAtMs)}</div>
          </dl>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={blocked}
            onClick={() => void refresh()}
          >
            <CloudDownload size={13} aria-hidden="true" />
            {busy === "refresh" ? "Applying..." : "Use cloud state"}
          </Button>
          <Button size="sm" disabled={blocked} onClick={() => void save()}>
            <CloudUpload size={13} aria-hidden="true" />
            {busy === "save" ? "Saving..." : "Save this computer's state"}
          </Button>
        </div>
        {running ? (
          <p className="text-xs text-faint">Stop the browser before changing its cloud state.</p>
        ) : null}
        {notice ? <p className="text-xs font-medium text-success">{notice}</p> : null}
        {error ? <p className="text-xs font-medium text-danger">{error}</p> : null}
      </CardBody>
    </Card>
  );
}
