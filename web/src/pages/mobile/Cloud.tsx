import { useEffect, useState } from "react";
import { Cloud, FileText, MonitorSmartphone, RefreshCw } from "lucide-react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { api } from "../../lib/api";
import { creditMoney, dateTime, minutes } from "../../lib/format";
import { useLiveRefresh } from "../../lib/live";
import type { CloudStatus } from "../../lib/types";
import { ProfilePicker } from "../../components/ProfilePicker";
import { CloudFilesPanel } from "./Files";
import { useWorkspace } from "../../lib/workspace";

function creditRateForSize(size: string): number {
  if (size === "light") return 1350;
  if (size === "heavy") return 5400;
  return 2700;
}

export function MobileCloud() {
  const { current } = useWorkspace();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const tab = params.get("tab") === "files" ? "files" : "browsers";
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [picker, setPicker] = useState(false);
  const [profileId, setProfileId] = useState("");
  const [credits, setCredits] = useState<number | null>(null);

  const load = async (quiet = false) => {
    if (!quiet) setLoading(true);
    setError("");
    try {
      const [next, wallet] = await Promise.all([
        api.cloudStatus(current?.workspaceId),
        current?.orgId
          ? api.orgCredits(current.orgId).catch(() => null)
          : Promise.resolve(null),
      ]);
      setStatus(next);
      setCredits(wallet?.wallet.balanceCredits ?? null);
      const saved = current?.workspaceId
        ? localStorage.getItem(`keres.cloud.profile.${current.workspaceId}`)
        : null;
      setProfileId((selected) => {
        const valid = (value: string | null | undefined) =>
          value && next.profiles?.some((profile) => profile.profileId === value) ? value : "";
        return (
          valid(selected) ||
          valid(saved) ||
          next.profiles?.[0]?.profileId ||
          next.machines[0]?.profileGroupId ||
          ""
        );
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load cloud status.");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, [current?.workspaceId]);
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
                    {machine.specs
                      ? `${machine.specs.cpu} · ${machine.specs.memoryMb} MB RAM`
                      : `${machine.size} machine`}{" "}
                    · {machine.keyMode === "escrow" ? "unattended ready" : "device key"}
                  </p>
                  <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                    ~{creditMoney(creditRateForSize(machine.size))}/hour · Cloud Files
                    in R2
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
                <p className="badge">Credits &amp; storage</p>
                <p style={{ marginTop: 10, fontSize: 13, fontWeight: 700 }}>
                  {credits !== null ? `${creditMoney(credits)} usage balance` : "Credits in Keres"}
                </p>
                <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                  Cloud storage is persistent in R2 · next period{" "}
                  {dateTime(status.addons?.periodEndMs)}
                </p>
                <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12 }}>
                  Machine time this period {minutes(status.usageMinutes)} · scheduled work{" "}
                  {minutes(status.usage?.jobMinutes ?? 0)}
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
          onSelect={(id) => {
            setProfileId(id);
            if (current?.workspaceId) {
              localStorage.setItem(`keres.cloud.profile.${current.workspaceId}`, id);
            }
          }}
          onClose={() => setPicker(false)}
          onOpen={() => {
            const selected =
              status.profiles?.find((entry) => entry.profileId === profileId)?.profileId ||
              status.profiles?.[0]?.profileId ||
              status.machines[0].profileGroupId;
            if (!selected) return;
            if (current?.workspaceId) {
              localStorage.setItem(`keres.cloud.profile.${current.workspaceId}`, selected);
            }
            setPicker(false);
            navigate(
              `/mobile/session?machine=${encodeURIComponent(status.machines[0].machineId)}&profile=${encodeURIComponent(selected)}`,
            );
          }}
        />
      ) : null}
    </>
  );
}



