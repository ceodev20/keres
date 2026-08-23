import type { ReactNode } from "react";
import { AlertTriangle } from "lucide-react";

import { Button } from "./Button";
import { Modal } from "./Overlay";

export function ConfirmDialog({
  open,
  onClose,
  onConfirm,
  title,
  message,
  confirmLabel = "Confirm",
  busy = false,
  tone = "danger",
}: {
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  message: ReactNode;
  confirmLabel?: string;
  busy?: boolean;
  tone?: "danger" | "warning" | "primary";
}) {
  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      footer={
        <>
          <Button variant="secondary" size="sm" onClick={onClose}>
            Cancel
          </Button>
          <Button variant={tone} size="sm" disabled={busy} onClick={onConfirm}>
            {busy ? "Working..." : confirmLabel}
          </Button>
        </>
      }
    >
      <div className="flex items-start gap-3">
        <span
          className={`mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full ${
            tone === "danger" ? "bg-danger/10 text-danger" : "bg-warning/10 text-warning"
          }`}
        >
          <AlertTriangle size={16} aria-hidden="true" />
        </span>
        <div className="text-sm text-muted">{message}</div>
      </div>
    </Modal>
  );
}
