import { useEffect, useState } from "react";
import {
  Bell,
  Download,
  KeyRound,
  LogOut,
  Monitor,
  MonitorSmartphone,
  Moon,
  Sun,
  ShieldCheck,
  Smartphone,
  Trash2,
} from "lucide-react";
import { useNavigate } from "react-router-dom";
import { api } from "../../lib/api";
import { ago } from "../../lib/format";
import { canInstall, isStandalone, promptInstall } from "../../lib/install";
import { disablePush, enablePush, ensurePushRegistration, pushState } from "../../lib/push";
import { useSession } from "../../lib/session";
import { useWorkspace } from "../../lib/workspace";
import type { RemoteSession } from "../../lib/types";

export function MobileSettings() {
  const { session, clear, refresh: refreshSession } = useSession();
  const { current, refresh: refreshWorkspace } = useWorkspace();
  const [catalog, setCatalog] = useState<Array<{ sku: string; kind: string; name: string; priceCents: number; credits: number; bonusPercent: number }>>([]);
  const [buying, setBuying] = useState("");
  const navigate = useNavigate();
  const [devices, setDevices] = useState<RemoteSession[]>([]);
  const [count, setCount] = useState(0);
  const [loadingDevices, setLoadingDevices] = useState(true);
  const [error, setError] = useState("");
  const [push, setPush] = useState<"unsupported" | "off" | "on" | "denied">("off");
  const [pushBusy, setPushBusy] = useState(false);
  const [pushTestBusy, setPushTestBusy] = useState(false);
  const [pushMessage, setPushMessage] = useState("");
  const [serverPush, setServerPush] = useState<{ active: number; lastSeenAt: string | null } | null>(
    null,
  );
  const [installable, setInstallable] = useState(canInstall());
  const [theme, setTheme] = useState<"system" | "light" | "dark">(() => {
    const stored = localStorage.getItem("keres.pwa.theme");
    return stored === "light" || stored === "dark" ? stored : "system";
  });
  const chooseTheme = (value: "system" | "light" | "dark") => {
    setTheme(value);
    if (value === "system") {
      localStorage.removeItem("keres.pwa.theme");
      delete document.documentElement.dataset.theme;
    } else {
      localStorage.setItem("keres.pwa.theme", value);
      document.documentElement.dataset.theme = value;
    }
  };

  const loadDevices = async () => {
    setLoadingDevices(true);
    try {
      const result = await api.devices();
      setDevices(result.devices);
      setCount(result.count);
    } finally {
      setLoadingDevices(false);
    }
  };

  useEffect(() => {
    void api.billingCatalog().then((value) => setCatalog(value.products)).catch(() => undefined);
  }, []);

  useEffect(() => {
    const refresh = () => {
      void refreshSession();
      void refreshWorkspace();
      void api.billingCatalog().then((value) => setCatalog(value.products)).catch(() => undefined);
    };
    const visible = () => {
      if (document.visibilityState === "visible") refresh();
    };
    window.addEventListener("focus", refresh);
    window.addEventListener("pageshow", refresh);
    document.addEventListener("visibilitychange", visible);
    return () => {
      window.removeEventListener("focus", refresh);
      window.removeEventListener("pageshow", refresh);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [refreshSession, refreshWorkspace]);

  const planSku = session.planSku ?? (session.entitlement?.plan === "pro" ? "plan_pro" : "plan_free");
  const planName =
    planSku === "plan_agency" ? "Agency" : planSku === "plan_pro" ? "Pro" : "Free";
  const planUpgrades = catalog
    .filter((item) => item.kind === "plan" && item.priceCents > 0)
    .filter((item) => {
      if (planSku === "plan_agency") return false;
      if (planSku === "plan_pro") return item.sku === "plan_agency";
      return item.sku === "plan_pro" || item.sku === "plan_agency";
    });

  useEffect(() => {
    void loadDevices();
    void pushState()
      .then(setPush)
      .catch(() => setPush("unsupported"));
    void api
      .pushStatus()
      .then((status) => setServerPush({ active: status.active, lastSeenAt: status.lastSeenAt }))
      .catch(() => setServerPush(null));
    const timer = window.setInterval(() => setInstallable(canInstall()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  const revoke = async (sessionId: string) => {
    if (
      !window.confirm(
        "Revoke this device and its passkey? It will need a new passkey from Desktop.",
      )
    )
      return;
    await api.revokeDevice(sessionId);
    if (sessionId === session.session.sessionId) {
      clear();
      return;
    }
    await loadDevices();
  };

  const togglePush = async () => {
    setPushBusy(true);
    setError("");
    try {
      if (push === "on") {
        await disablePush();
        setPush("off");
      } else {
        const result = await enablePush();
        setPush(
          result === "on"
            ? "on"
            : result === "denied"
              ? "denied"
              : result === "unsupported"
                ? "unsupported"
                : "off",
        );
        if (result !== "on") setError("Notifications are not enabled on this device.");
      }
      const status = await api.pushStatus().catch(() => null);
      if (status) setServerPush({ active: status.active, lastSeenAt: status.lastSeenAt });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not update notifications.");
    } finally {
      setPushBusy(false);
    }
  };

  const testPush = async () => {
    setPushTestBusy(true);
    setPushMessage("");
    try {
      const repaired = await ensurePushRegistration();
      if (repaired !== "on") {
        setPush(repaired === "denied" ? "denied" : "off");
        setPushMessage("Could not repair this device's notification registration.");
        return;
      }
      const result = await api.testPush();
      setPushMessage(
        result.delivered > 0
          ? "Test notification sent. Check your notification shade."
          : "No active subscription accepted the test.",
      );
      const status = await api.pushStatus();
      setServerPush({ active: status.active, lastSeenAt: status.lastSeenAt });
    } catch (err) {
      setPushMessage(err instanceof Error ? err.message : "Could not send a test notification.");
    } finally {
      setPushTestBusy(false);
    }
  };

  const buy = async (sku: string) => {
    setBuying(sku);
    try {
      const result = await api.billingCheckout(sku, 1, current?.orgId);
      window.open(result.url, "_blank", "noopener,noreferrer");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not start checkout.");
    } finally {
      setBuying("");
    }
  };

  const logout = async () => {
    await api.logout().catch(() => undefined);
    clear();
  };

  return (
    <>
      <div>
        <p className="kicker">Settings</p>
        <h1 className="mobile-title" style={{ marginTop: 5 }}>
          This device
        </h1>
        <p className="mobile-sub">Passkey, alerts, and connected devices.</p>
      </div>

      {error ? <p style={{ color: "var(--red)", fontSize: 12, marginTop: 12 }}>{error}</p> : null}

      <section className="mobile-section">
        <div className="mobile-card">
          <p className="label">Plan & credits</p>
          <p style={{ marginTop: 6, fontSize: 13, color: "var(--muted)" }}>
            {current?.name ?? "Default workspace"} · {planName} plan
          </p>
          <div style={{ display: "grid", gap: 8, marginTop: 12 }}>
            {planSku === "plan_agency" ? (
              <p style={{ color: "var(--muted)", fontSize: 12 }}>
                Agency is your current plan. There is no higher plan to upgrade to.
              </p>
            ) : (
              planUpgrades.map((item) => (
                <button key={item.sku} className="btn secondary sm" disabled={buying === item.sku} onClick={() => void buy(item.sku)} style={{ justifyContent: "space-between" }}>
                  <span>{planSku === "plan_pro" && item.sku === "plan_agency" ? "Upgrade to Agency" : item.name}</span>
                  <span>{buying === item.sku ? "Opening…" : `$${(item.priceCents / 100).toFixed(0)}/mo`}</span>
                </button>
              ))
            )}
            {catalog.filter((item) => item.kind === "pack").map((item) => (
              <button key={item.sku} className="btn ghost sm" disabled={buying === item.sku} onClick={() => void buy(item.sku)} style={{ justifyContent: "space-between" }}>
                <span>{item.credits.toLocaleString()} credits{item.bonusPercent ? ` · +${item.bonusPercent}%` : ""}</span>
                <span>{buying === item.sku ? "Opening…" : `$${(item.priceCents / 100).toFixed(0)}`}</span>
              </button>
            ))}
          </div>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-card">
          <div className="inline" style={{ justifyContent: "space-between" }}>
            <div>
              <p className="badge blue">{session.entitlement?.plan === "pro" ? "Pro" : "Free"}</p>
              <h2 style={{ marginTop: 10, fontSize: 15 }}>{session.displayLabel}</h2>
              <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                {session.deviceId} · {session.session.deviceName || "Keres Remote"}
              </p>
            </div>
            <ShieldCheck size={26} color="var(--brand-strong)" />
          </div>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Appearance</h2>
        </div>
        <div className="mobile-card">
          <div className="seg" style={{ gridTemplateColumns: "1fr 1fr 1fr" }}>
            {(
              [
                ["system", "System", Monitor],
                ["light", "Light", Sun],
                ["dark", "Dark", Moon],
              ] as const
            ).map(([value, label, Icon]) => (
              <button
                key={value}
                className={theme === value ? "active" : ""}
                onClick={() => chooseTheme(value)}
              >
                <Icon size={13} style={{ display: "inline", marginRight: 4 }} /> {label}
              </button>
            ))}
          </div>
          <p style={{ marginTop: 9, color: "var(--muted)", fontSize: 11.5 }}>
            System follows your phone's light or dark setting.
          </p>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Device passkey</h2>
          <span className="badge green">
            <KeyRound size={11} /> Connected
          </span>
        </div>
        <div className="mobile-card">
          <p style={{ color: "var(--muted)", fontSize: 12.5, lineHeight: 1.6 }}>
            This phone is bound to one device passkey. The passkey is stored only as a verifier on
            the server; the readable value lives in Keres Desktop.
          </p>
          <div className="notice" style={{ marginTop: 12 }}>
            <div>
              To reveal, hide, or generate another passkey, open{" "}
              <strong>Desktop → Settings → Keres Remote</strong>.
            </div>
          </div>
          <button
            className="btn ghost sm"
            style={{ marginTop: 10 }}
            onClick={() => navigate("/desktop")}
          >
            Get Desktop
          </button>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Connected devices</h2>
          <span className="badge">{count}</span>
        </div>
        {loadingDevices ? (
          <div className="skeleton" style={{ height: 70 }} />
        ) : (
          <div className="device-list">
            {devices.map((device) => (
              <div className="device-row" key={device.sessionId}>
                <span className="icon">
                  <MonitorSmartphone size={16} />
                </span>
                <div className="body">
                  <div className="name">
                    {device.deviceName || "Keres Remote"}{" "}
                    {device.current ? (
                      <span className="badge green" style={{ marginLeft: 5 }}>
                        This device
                      </span>
                    ) : null}
                  </div>
                  <div className="meta">
                    {device.browser ? device.browser.slice(0, 42) : device.platform} · seen{" "}
                    {ago(device.lastSeenAt)}
                  </div>
                </div>
                <button
                  className="btn danger sm"
                  onClick={() => void revoke(device.sessionId)}
                  aria-label="Revoke device"
                >
                  <Trash2 size={13} />
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Notifications</h2>
        </div>
        <div className="mobile-card">
          <div className="pref-row">
            <div>
              <strong style={{ fontSize: 13, display: "flex", gap: 7, alignItems: "center" }}>
                <Bell size={15} /> Background alerts
              </strong>
              <p style={{ marginTop: 3, color: "var(--muted)", fontSize: 11.5 }}>
                Push failures, missed runs, logins, and admin messages.
              </p>
            </div>
            <button
              className={`switch ${push === "on" ? "on" : ""}`}
              onClick={() => void togglePush()}
              disabled={pushBusy || push === "unsupported"}
              aria-label="Toggle background alerts"
            />
          </div>
          {push === "denied" ? (
            <div className="notice warn" style={{ marginTop: 10 }}>
              Notifications are blocked in your browser settings. Enable them for Keres Remote, then
              try again.
            </div>
          ) : null}
          {push === "on" && serverPush?.active === 0 ? (
            <div className="notice warn" style={{ marginTop: 10 }}>
              This device has browser permission, but the server has no active registration.
              Send a test to repair it.
            </div>
          ) : null}
          <div className="inline" style={{ marginTop: 10, gap: 8, flexWrap: "wrap" }}>
            <button
              className="btn ghost sm"
              disabled={pushBusy || pushTestBusy || push === "unsupported"}
              onClick={() => void testPush()}
            >
              <Bell size={13} /> {pushTestBusy ? "Sending test…" : "Send test notification"}
            </button>
            <span style={{ color: "var(--faint)", fontSize: 11 }}>
              {serverPush
                ? `${serverPush.active} registered${serverPush.lastSeenAt ? ` · last seen ${ago(serverPush.lastSeenAt)}` : ""}`
                : "Registration status unavailable"}
            </span>
          </div>
          {pushMessage ? (
            <p style={{ marginTop: 8, color: "var(--muted)", fontSize: 11.5 }}>{pushMessage}</p>
          ) : null}
          {isStandalone() ? (
            <p style={{ marginTop: 8, color: "var(--faint)", fontSize: 11 }}>
              Installed app — background notifications are available.
            </p>
          ) : (
            <p style={{ marginTop: 8, color: "var(--faint)", fontSize: 11 }}>
              Install Keres Remote to receive notifications when the app is closed.
            </p>
          )}
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Install</h2>
        </div>
        <div className="mobile-card">
          <div className="inline">
            <Smartphone size={18} color="var(--brand-strong)" />
            <strong style={{ fontSize: 13 }}>Add to home screen</strong>
          </div>
          <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12, lineHeight: 1.55 }}>
            iPhone: Share → Add to Home Screen. Android: browser menu → Install app.
          </p>
          {installable ? (
            <button
              className="btn primary sm"
              style={{ marginTop: 10 }}
              onClick={() => void promptInstall()}
            >
              <Download size={14} /> Install Keres Remote
            </button>
          ) : (
            <span className="badge" style={{ marginTop: 10 }}>
              {isStandalone() ? "Installed" : "Use your browser menu"}
            </span>
          )}
        </div>
      </section>

      <section className="mobile-section">
        <button className="btn ghost" onClick={() => void logout()} style={{ width: "100%" }}>
          <LogOut size={15} /> Sign out (keep this passkey)
        </button>
        <button
          className="btn ghost"
          onClick={() => navigate("/desktop")}
          style={{ width: "100%", marginTop: 8 }}
        >
          Download Keres Desktop
        </button>
      </section>
    </>
  );
}
