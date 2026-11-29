import { Check, MonitorSmartphone, X } from "lucide-react";

import type { CloudProfile } from "../lib/types";

export function ProfilePicker({
  profiles,
  selected,
  fallbackProfileId,
  onSelect,
  onClose,
  onOpen,
}: {
  profiles: CloudProfile[];
  selected: string;
  fallbackProfileId: string;
  onSelect: (profileId: string) => void;
  onClose: () => void;
  onOpen: () => void;
}) {
  const options =
    profiles.length > 0
      ? profiles
      : fallbackProfileId
        ? [{ profileId: fallbackProfileId, profileName: "Cloud profile", engine: "" }]
        : [];

  return (
    <div className="sheet-backdrop" onClick={onClose}>
      <div className="sheet" onClick={(event) => event.stopPropagation()}>
        <div className="inline" style={{ justifyContent: "space-between" }}>
          <div>
            <p className="kicker">Cloud browser</p>
            <h2 style={{ marginTop: 4, fontSize: 18 }}>Choose a profile</h2>
          </div>
          <button className="btn ghost icon" onClick={onClose} aria-label="Close profile picker">
            <X size={17} />
          </button>
        </div>
        <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12.5, lineHeight: 1.5 }}>
          Open the browser with the cookies, logins, and environment saved in this profile.
        </p>

        <div className="list" style={{ marginTop: 14 }}>
          {options.length === 0 ? (
            <div className="mobile-card">
              <p style={{ fontSize: 12.5, color: "var(--muted)" }}>
                Sync a profile from Keres Desktop first. It will appear here.
              </p>
            </div>
          ) : (
            options.map((profile) => {
              const active = profile.profileId === selected;
              return (
                <button
                  className="mobile-card"
                  key={profile.profileId}
                  onClick={() => onSelect(profile.profileId)}
                  style={{
                    textAlign: "left",
                    borderColor: active ? "var(--brand)" : undefined,
                    background: active ? "var(--brand-soft)" : undefined,
                  }}
                >
                  <div className="inline" style={{ justifyContent: "space-between" }}>
                    <div className="inline" style={{ minWidth: 0 }}>
                      <span className="file-icon" style={{ width: 34, height: 34 }}>
                        <MonitorSmartphone size={16} />
                      </span>
                      <div style={{ minWidth: 0 }}>
                        <p style={{ fontSize: 13, fontWeight: 700 }}>
                          {profile.profileName || "Cloud profile"}
                        </p>
                        <p style={{ marginTop: 2, color: "var(--muted)", fontSize: 11.5 }}>
                          {profile.engine ? `${profile.engine} engine` : "Synced profile"}
                        </p>
                      </div>
                    </div>
                    {active ? <Check size={17} color="var(--brand-strong)" /> : null}
                  </div>
                </button>
              );
            })
          )}
        </div>

        <button
          className="btn primary"
          style={{ width: "100%", marginTop: 14 }}
          disabled={!selected || options.length === 0}
          onClick={onOpen}
        >
          <MonitorSmartphone size={15} /> Open browser
        </button>
      </div>
    </div>
  );
}
