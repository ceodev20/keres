import { Cloud, MonitorSmartphone } from "lucide-react";

import { useProfileStore } from "../stores/profileStore";
import { Button, Modal } from "./ui";

export function CloudProfileConflictDialog() {
  const conflict = useProfileStore((state) => state.cloudConflict);
  const busyId = useProfileStore((state) => state.busyId);
  const resolve = useProfileStore((state) => state.resolveCloudConflict);
  const dismiss = useProfileStore((state) => state.dismissCloudConflict);
  const busy = conflict !== null && busyId === conflict.profileId;

  return (
    <Modal
      open={conflict !== null}
      onClose={dismiss}
      title="Choose browser state"
      footer={
        <>
          <Button
            variant="secondary"
            size="sm"
            disabled={busy}
            onClick={() => void resolve(false)}
          >
            Keep this computer
          </Button>
          <Button size="sm" disabled={busy} onClick={() => void resolve(true)}>
            Use cloud
          </Button>
        </>
      }
    >
      {conflict ? (
        <div className="space-y-4 text-sm">
          <p className="text-muted">
            Cloud and this computer both changed{" "}
            <span className="font-medium text-text">{conflict.profileName}</span>. Choose the
            version to open, then Keres will keep the two sides aligned.
          </p>
          <div className="space-y-2 rounded-xl border border-line bg-surface2 px-3 py-2 text-xs text-muted">
            <p className="flex items-center gap-2">
              <Cloud size={13} aria-hidden="true" />
              Cloud saved{" "}
              {conflict.status.createdAtMs > 0
                ? new Date(conflict.status.createdAtMs).toLocaleString()
                : "more recently"}
            </p>
            <p className="flex items-center gap-2">
              <MonitorSmartphone size={13} aria-hidden="true" />
              This computer changed{" "}
              {conflict.status.localUpdatedAtMs > 0
                ? new Date(conflict.status.localUpdatedAtMs).toLocaleString()
                : "locally"}
            </p>
          </div>
          <p className="text-xs text-faint">
            Use cloud keeps the PWA/cloud fix. Keep this computer uploads the local fix before
            opening.
          </p>
        </div>
      ) : null}
    </Modal>
  );
}
