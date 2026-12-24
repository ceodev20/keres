import { useEffect, useState, type ReactNode } from "react";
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
  verificationLabel,
  verificationText,
}: {
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  message: ReactNode;
  confirmLabel?: string;
  busy?: boolean;
  tone?: "danger" | "warning" | "primary";
  verificationLabel?: string;
  verificationText?: string;
}) {
  const [entered, setEntered] = useState("");
  useEffect(() => {
    if (open) setEntered("");
  }, [open, verificationText]);
  const verified = !verificationText || entered.trim() === verificationText;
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
          <Button
            variant={tone}
            size="sm"
            disabled={busy || !verified}
            onClick={onConfirm}
          >
            {busy ? "Working..." : confirmLabel}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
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
        {verificationText ? (
          <label className="block space-y-1.5 text-xs text-muted">
            <span>
              {verificationLabel ?? `Type ${verificationText} to confirm`}
            </span>
            <input
              type="text"
              value={entered}
              onChange={(event) => setEntered(event.target.value)}
              placeholder={verificationText}
              autoComplete="off"
              spellCheck={false}
              className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm text-text outline-none focus:border-danger focus-visible:outline-2 focus-visible:outline-danger"
            />
          </label>
        ) : null}
      </div>
    </Modal>
  );
}
