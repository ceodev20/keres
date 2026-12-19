import { Eye, Loader2, Pause, TriangleAlert } from "lucide-react";

import type { WatchStatus } from "../types";
import { Badge } from "./ui";

export function WatchStatusBadge({
  status,
  onClick,
}: {
  status: WatchStatus | undefined;
  onClick?: () => void;
}) {
  if (!status || status.phase === "stopped") return null;
  const tone =
    status.phase === "needs_attention"
      ? "danger"
      : status.phase === "paused"
        ? "warning"
        : status.phase === "running"
          ? "brand"
          : "success";
  const label =
    status.phase === "needs_attention"
      ? "Needs a look"
      : status.phase === "paused"
        ? "Paused"
        : status.phase === "running"
          ? "Running your task"
          : "Watching";
  const Icon =
    status.phase === "needs_attention"
      ? TriangleAlert
      : status.phase === "paused"
        ? Pause
        : status.phase === "running"
          ? Loader2
          : Eye;
  return (
    <button
      type="button"
      onClick={onClick}
      className="inline-flex items-center gap-1"
      title={status.lastError || `${status.eventCount} events`}
    >
      <Badge tone={tone}>
        <Icon size={11} className={status.phase === "running" ? "animate-spin" : ""} />
        {label}
      </Badge>
    </button>
  );
}

