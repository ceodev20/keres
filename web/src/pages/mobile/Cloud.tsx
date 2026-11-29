import { useEffect, useState } from "react";
import { Cloud, FileText, MonitorSmartphone, RefreshCw } from "lucide-react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { api } from "../../lib/api";
import { dateTime, minutes } from "../../lib/format";
import { useLiveRefresh } from "../../lib/live";
import type { CloudStatus } from "../../lib/types";
import { ProfilePicker } from "../../components/ProfilePicker";
import { CloudFilesPanel } from "./Files";

export function MobileCloud() {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const tab = params.get("tab") === "files" ? "files" : "browsers";
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [picker, setPicker] = useState(false);
  const [profileId, setProfileId] = useState("");

  const load = async (quiet = false) => {
    if (!quiet) setLoading(true);
    setError("");
    try {
      const next = await api.cloudStatus();
      setStatus(next);
      setProfileId(
        (current) =>
          current || next.profiles?.[0]?.profileId || next.machines[0]?.profileGroupId || "",
      );
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load cloud status.");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);
  useLiveRefresh(() => load(true));

  return (
    <>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div>
          <p className="kicker">Cloud</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>
            Cloud workspace
          </h1>
          <p className="mobile-sub">Open the browser or manage files in the same place.</p>
        </div>
        <button className="btn ghost icon" onClick={() => void load()} aria-label="Refresh cloud">
          <RefreshCw size={16} />
        </button>
      </div>

      <div className="seg" style={{ marginTop: 16, gridTemplateColumns: "1fr 1fr" }}>
        <button
          className={tab === "browsers" ? "active" : ""}
          onClick={() => setParams({ tab: "browsers" })}
        >
          <MonitorSmartphone size={14} style={{ display: "inline", marginRight: 5 }} /> Browsers
        </button>
        <button
          className={tab === "files" ? "active" : ""}
          onClick={() => setParams({ tab: "files" })}
        >
          <FileText size={14} style={{ display: "inline", marginRight: 5 }} /> Files
        </button>
      </div>

      {error ? <p style={{ color: "var(--red)", fontSize: 12, marginTop: 12 }}>{error}</p> : null}

      {tab === "files" ? (
        <section className="mobile-section">
          <CloudFilesPanel />
        </section>
      ) : (
        <section className="mobile-section">
          {loading ? (
            <div className="skeleton" style={{ height: 150 }} />
          ) : status?.enabled && status.machines.length > 0 ? (
            <div className="list">
              {status.machines.map((machine) => (
                <div className="mobile-card" key={machine.machineId}>
                  <div className="inline" style={{ justifyContent: "space-between" }}>
                    <div className="badge green">
                      <span className="status-dot on" /> {machine.state}
                    </div>
                    <span className="badge">{machine.region.toUpperCase()}</span>
                  </div>
                  <h2 style={{ marginTop: 12, fontSize: 18 }}>Keres Cloud browser</h2>
                  <p
                    style={{ marginTop: 4, color: "var(--muted)", fontSize: 12.5, lineHeight: 1.5 }}
                  >
                    {machine.size} machine ·{" "}
                    {machine.keyMode === "escrow" ? "unattended ready" : "device key"}{" "}
                  </p>
                  <div className="inline" style={{ marginTop: 14 }}>
                    <button
                      className="btn primary sm"
                      onClick={() => {
                        setProfileId(
                          profileId ||
                            machine.profileGroupId ||
                            status.profiles?.[0]?.profileId ||
                            "",
                        );
                        setPicker(true);
                      }}
                    >
                      <MonitorSmartphone size={14} /> Open browser
                    </button>
                    <button className="btn ghost sm" onClick={() => setParams({ tab: "files" })}>
                      <FileText size={14} /> Cloud Files
                    </button>
                  </div>
                </div>
              ))}
              <div className="mobile-card">
                <p className="badge">Usage</p>
                <p style={{ marginTop: 10, fontSize: 13, fontWeight: 700 }}>
                  {minutes(status.usage?.remainingMinutes ?? 0)} compute left
                </p>
                <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                  {minutes(status.usageMinutes)} machine time used this period · next period{" "}
                  {dateTime(status.addons?.periodEndMs)}
                </p>
                <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12 }}>
                  Scheduled tasks {minutes(status.usage?.jobMinutes ?? 0)} · browser/machine{" "}
                  {minutes(status.usage?.interactiveMinutes ?? 0)}
                </p>
                {status.usage?.days?.length ? (
                  <div style={{ display: "grid", gap: 5, marginTop: 12 }}>
                    {status.usage.days.slice(0, 7).map((day) => (
                      <div
                        className="inline"
                        key={day.day}
                        style={{ justifyContent: "space-between", fontSize: 11.5 }}
                      >
                        <span style={{ color: "var(--muted)" }}>{day.day}</span>
                        <span>
                          {minutes(day.minutes)} · tasks {minutes(day.jobMinutes)} · browser{" "}
                          {minutes(day.interactiveMinutes)}
                        </span>
                      </div>
                    ))}
                  </div>
                ) : null}
              </div>
            </div>
          ) : (
            <div className="mobile-card">
              <div className="empty">
                <div className="icon">
                  <Cloud size={20} />
                </div>
                <h3>Cloud is not enabled</h3>
                <p>
                  Enable Keres Cloud from Desktop or CLI, then sync a profile. The browser will
                  appear here.
                </p>
              </div>
            </div>
          )}
        </section>
      )}
      {picker && status?.machines[0] ? (
        <ProfilePicker
          profiles={status.profiles ?? []}
          selected={profileId}
          fallbackProfileId={status.machines[0].profileGroupId}
          onSelect={setProfileId}
          onClose={() => setPicker(false)}
          onOpen={() => {
            setPicker(false);
            navigate(
              `/mobile/session?machine=${encodeURIComponent(status.machines[0].machineId)}&profile=${encodeURIComponent(profileId || status.machines[0].profileGroupId)}`,
            );
          }}
        />
      ) : null}
    </>
  );
}
