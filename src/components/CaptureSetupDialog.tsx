import { useEffect, useState } from "react";
import { Monitor, Play } from "lucide-react";

import { Button, Input, Modal, Select } from "./ui";
import { normalizeHttpUrl } from "../lib/humanFlow";
import type { ProfileDescriptor } from "../types";

/**
 * Capture setup appears only after the user chooses Capture. The profile /
 * browser choice belongs here, next to the action it controls, not on the
 * Create Task start screen.
 */
export function CaptureSetupDialog({
  open,
  profiles,
  initialProfileId,
  onClose,
  onStart,
  onCreateProfile,
}: {
  open: boolean;
  profiles: ProfileDescriptor[];
  initialProfileId?: string | null;
  onClose: () => void;
  onStart: (profileId: string, startUrl: string | null, taskName: string) => void;
  onCreateProfile: () => void;
}) {
  const [profileId, setProfileId] = useState<string>("");
  const [startUrl, setStartUrl] = useState("");
  const [taskName, setTaskName] = useState("");
  const [urlError, setUrlError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const next =
      profiles.find((profile) => profile.id === initialProfileId) ??
      profiles.find((profile) => profile.status === "RUNNING") ??
      profiles[0] ??
      null;
    setProfileId(next?.id ?? "");
  }, [open, initialProfileId, profiles]);

  useEffect(() => {
    if (!open) return;
    setStartUrl("");
    setTaskName("");
    setUrlError(null);
  }, [open]);

  const profile = profiles.find((candidate) => candidate.id === profileId) ?? null;

  const start = () => {
    const raw = startUrl.trim();
    const normalized = raw ? normalizeHttpUrl(raw) : null;
    if (raw && !normalized) {
      setUrlError("Enter a valid http(s) URL, for example https://example.com.");
      return;
    }
    setUrlError(null);
    if (profileId) onStart(profileId, normalized, taskName.trim());
  };

  return (
    <Modal open={open} onClose={onClose} title="Start capture">
      <div className="space-y-4" data-testid="capture-setup">
        <p className="text-xs text-muted">
          Choose the browser Keres should watch. Capture is optional — you can also describe the
          task or build it manually.
        </p>
        {profiles.length === 0 ? (
          <div className="rounded-xl border border-warning/40 bg-warning/10 p-3">
            <p className="text-sm font-medium text-text">No profiles yet</p>
            <p className="mt-0.5 text-xs text-muted">
              Create a profile first, then come back to capture steps.
            </p>
            <Button className="mt-3" size="sm" onClick={onCreateProfile}>
              Create a profile
            </Button>
          </div>
        ) : (
          <>
            <label htmlFor="capture-setup-profile" className="block text-xs font-medium text-muted">
              Capture in
            </label>
            <Select
              id="capture-setup-profile"
              value={profileId}
              onChange={(event) => setProfileId(event.target.value)}
              data-testid="capture-setup-profile"
            >
              {profiles.map((candidate) => (
                <option key={candidate.id} value={candidate.id}>
                  {candidate.name} - {candidate.engine}
                  {candidate.status === "RUNNING" ? " (running)" : ""}
                </option>
              ))}
            </Select>
            {profile ? (
              <div className="flex items-center gap-2 rounded-xl border border-line bg-surface2/50 px-3 py-2 text-xs text-muted">
                <Monitor size={14} className="text-brand-500" aria-hidden="true" />
                <span>
                  {profile.engine} -{" "}
                  {profile.status === "RUNNING" ? "already running" : "Keres will launch it"}
                </span>
              </div>
            ) : null}
            <div className="space-y-1.5">
              <label htmlFor="capture-setup-name" className="block text-xs font-medium text-muted">
                Task name
              </label>
              <Input
                id="capture-setup-name"
                value={taskName}
                onChange={(event) => setTaskName(event.target.value)}
                placeholder="e.g. Verify the Nairaland email"
                autoComplete="off"
                data-testid="capture-setup-name"
              />
              <p className="text-[11px] text-muted">Used for this task and its workflow.</p>
            </div>
            <div className="space-y-1.5">
              <label htmlFor="capture-setup-url" className="block text-xs font-medium text-muted">
                Start URL <span className="font-normal text-faint">(optional)</span>
              </label>
              <Input
                id="capture-setup-url"
                value={startUrl}
                onChange={(event) => {
                  setStartUrl(event.target.value);
                  if (urlError) setUrlError(null);
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") start();
                }}
                placeholder="https://example.com"
                inputMode="url"
                autoComplete="url"
                data-testid="capture-setup-url"
              />
              <p className="text-[11px] text-muted">
                Keres opens this first and records it as the first step.
              </p>
              {urlError ? (
                <p className="text-[11px] text-danger" role="alert">
                  {urlError}
                </p>
              ) : null}
            </div>
          </>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={start} disabled={!profileId} data-testid="capture-setup-start">
            <Play size={14} aria-hidden="true" />
            Start capture
          </Button>
        </div>
      </div>
    </Modal>
  );
}
