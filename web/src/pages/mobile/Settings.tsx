import { useEffect, useState } from "react";
import {
  Bell,
  Check,
  Crown,
  Download,
  KeyRound,
  Loader2,
  LogOut,
  Monitor,
  MonitorSmartphone,
  Moon,
  Sun,
  ShieldCheck,
  Smartphone,
  Sparkles,
  Trash2,
} from "lucide-react";
import { useNavigate } from "react-router-dom";
import { api } from "../../lib/api";
import { PWA_BUILD } from "../../lib/build";
import { ago, formatCredits } from "../../lib/format";
import { canInstall, isStandalone, promptInstall } from "../../lib/install";
import { disablePush, enablePush, ensurePushRegistration, pushState } from "../../lib/push";
import { useSession } from "../../lib/session";
import { useWorkspace } from "../../lib/workspace";
import type { RemoteSession } from "../../lib/types";

interface CatalogProduct {
  sku: string;
  kind: string;
  name: string;
  priceCents: number;
  credits: number;
  bonusPercent: number;
  workspaceLimit?: number;
  alwaysOnIncluded?: number;
  period?: string;
}

function PlanUpgradeCard({
  item,
  buying,
  onBuy,
}: {
  item: CatalogProduct;
  buying: string;
  onBuy: (sku: string) => void;
}) {
  const isPro = item.sku === "plan_pro";
  const included = item.alwaysOnIncluded ?? (isPro ? 1 : 0);
  const workspaces =
    item.workspaceLimit != null && item.workspaceLimit < 0
      ? "Unlimited workspaces"
      : `${item.workspaceLimit ?? 1} workspace${item.workspaceLimit === 1 ? "" : "s"}`;
  const price = `$${(item.priceCents / 100).toFixed(0)}/mo`;
  const features = [
    `${item.credits.toLocaleString()} credits every month`,
    workspaces,
    "Cloud tasks, schedules and Keres Remote",
    isPro ? "Client seats, messages and RBAC" : "Always-On add-on available for $19/mo",
  ];
  return (
    <div className={`plan-option ${isPro ? "featured" : ""}`} data-testid={`pwa-plan-${item.sku}`}>
      <div className="plan-option-head">
        <div className="inline">
          <p className="plan-option-name">{item.name}</p>
          <span className={`badge ${isPro ? "blue" : "green"}`}>
            {isPro ? "Best for teams" : "Most popular"}
          </span>
        </div>
        {isPro ? (
          <Crown size={18} color="var(--brand-strong)" />
        ) : (
          <Sparkles size={18} color="var(--brand-strong)" />
        )}
      </div>
      <p className="plan-price">
        ${(item.priceCents / 100).toFixed(0)}
        <small>/mo</small>
      </p>
      {included > 0 ? (
        <p className="plan-included">
          Includes {included} Always-On workspace{included === 1 ? "" : "s"}
        </p>
      ) : null}
      <ul className="plan-features">
        {features.map((feature) => (
          <li key={feature}>
            <Check size={13} aria-hidden="true" /> {feature}
          </li>
        ))}
      </ul>
      <button
        type="button"
        className="btn primary plan-cta"
        disabled={buying === item.sku}
        onClick={() => onBuy(item.sku)}
        data-testid={`pwa-buy-${item.sku}`}
      >
        {buying === item.sku ? <Loader2 size={15} className="spin" aria-hidden="true" /> : null}
        {buying === item.sku
          ? "Opening checkout..."
          : `${isPro ? "Upgrade to Pro" : "Upgrade to Plus"} - ${price}`}
      </button>
    </div>
  );
}
export function MobileSettings() {
  const { session, clear, refresh: refreshSession } = useSession();
  const { current, refresh: refreshWorkspace } = useWorkspace();
  const [catalog, setCatalog] = useState<CatalogProduct[]>([]);
  const [creditBalance, setCreditBalance] = useState<number | null>(null);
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
  const [serverPush, setServerPush] = useState<{
    active: number;
    lastSeenAt: string | null;
  } | null>(null);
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
    void api
      .billingCatalog()
      .then((value) => setCatalog(value.products))
      .catch(() => undefined);
  }, []);

  const orgId = current?.orgId;

  useEffect(() => {
    if (!orgId) {
      setCreditBalance(null);
      return;
    }
    void api
      .orgCredits(orgId)
      .then((result) => setCreditBalance(result.wallet.balanceCredits))
      .catch(() => setCreditBalance(null));
  }, [orgId]);

  useEffect(() => {
    const refresh = () => {
      void refreshSession();
      void refreshWorkspace();
      void api
        .billingCatalog()
        .then((value) => setCatalog(value.products))
        .catch(() => undefined);
      if (orgId) {
        void api
          .orgCredits(orgId)
          .then((result) => setCreditBalance(result.wallet.balanceCredits))
          .catch(() => undefined);
      }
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
  }, [refreshSession, refreshWorkspace, orgId]);

  const planSku =
    session.planSku ??
    (session.entitlement?.plan === "pro"
      ? "plan_pro"
      : session.entitlement?.plan === "plus"
        ? "plan_plus"
        : "plan_free");
  const planName = planSku === "plan_pro" ? "Pro" : planSku === "plan_plus" ? "Plus" : "Free";
  const planUpgrades = catalog
    .filter((item) => item.kind === "plan" && item.priceCents > 0)
    .filter((item) => {
      if (planSku === "plan_pro") return false;
      if (planSku === "plan_plus") return item.sku === "plan_pro";
      return item.sku === "plan_plus" || item.sku === "plan_pro";
    });
  const isPaid = planSku === "plan_plus" || planSku === "plan_pro";
  const packs = isPaid ? catalog.filter((item) => item.kind === "pack") : [];
  const addons = isPaid ? catalog.filter((item) => item.kind === "addon") : [];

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
    if (!isPaid && (sku === "pack_10k" || sku === "addon_always_on")) {
      setError("Cloud credits and Always-On workspaces are available on Plus and Pro.");
      return;
    }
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

      <section className="mobile-section" id="plans">
        <div className="mobile-card">
          <div className="inline" style={{ justifyContent: "space-between" }}>
            <p className="label">Plan &amp; credits</p>
            <span className={`badge ${isPaid ? "blue" : ""}`}>{planName}</span>
          </div>
          <p style={{ marginTop: 6, fontSize: 13, color: "var(--muted)" }}>
            {current?.name ?? "Default workspace"} - {planName} plan
          </p>
          <p className="plan-balance" data-testid="pwa-credit-balance">
            {creditBalance === null
              ? "Credits load when the workspace is ready."
              : `${formatCredits(creditBalance)} credits`}
          </p>
          <p className="plan-summary-copy">
            {creditBalance === null
              ? "Usage balance for cloud runs, managed AI and app actions."
              : "Usage balance for cloud runs, managed AI and app actions."}
          </p>
          {planName === "Pro" ? (
            <p className="plan-included">Includes 1 Always-On workspace</p>
          ) : null}
          {planName === "Plus" ? (
            <p className="plan-summary-copy">Always-On workspace add-on is $19/mo.</p>
          ) : null}
          {!isPaid ? (
            <p className="plan-summary-copy">
              Free includes local profiles, recording, tasks and 2,000 free AI credits each month.
              Upgrade to unlock Keres Cloud, credits and Always-On workspaces.
            </p>
          ) : null}
        </div>

        {planUpgrades.length > 0 ? (
          <>
            <div className="plan-section-title">
              <span>{isPaid ? "Upgrade your plan" : "Unlock Cloud with Plus or Pro"}</span>
            </div>
            <div style={{ display: "grid", gap: 12 }}>
              {planUpgrades.map((item) => (
                <PlanUpgradeCard
                  key={item.sku}
                  item={item}
                  buying={buying}
                  onBuy={(sku) => void buy(sku)}
                />
              ))}
            </div>
          </>
        ) : null}

        {isPaid && addons.length > 0 ? (
          <div className="mobile-card" style={{ marginTop: 14 }}>
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <p className="label">Always-On workspace</p>
              <span className="badge">Runs 24/7</span>
            </div>
            <p className="plan-summary-copy">
              Keep live watches running while this computer sleeps. One workspace per add-on.
            </p>
            <div style={{ display: "grid", gap: 8, marginTop: 10 }}>
              {addons.map((item) => (
                <button
                  key={item.sku}
                  type="button"
                  className="btn secondary sm plan-cta"
                  disabled={buying === item.sku}
                  onClick={() => void buy(item.sku)}
                  style={{ justifyContent: "space-between", marginTop: 0 }}
                  data-testid={`pwa-buy-${item.sku}`}
                >
                  <span>{planSku === "plan_pro" ? "Add another Always-On" : "Buy Always-On"}</span>
                  <span>
                    {buying === item.sku
                      ? "Opening..."
                      : `${(item.priceCents / 100).toFixed(0)}/mo`}
                  </span>
                </button>
              ))}
            </div>
            <p className="plan-summary-copy" style={{ marginTop: 8 }}>
              Or bring your own server - free on Plus and Pro. You only pay your VPS provider.
            </p>
          </div>
        ) : null}

        {isPaid && packs.length > 0 ? (
          <div className="mobile-card" style={{ marginTop: 12 }}>
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <p className="label">Cloud credits</p>
              <span className="badge">Never expire</span>
            </div>
            <p className="plan-summary-copy">Top up for cloud runs, managed AI and app actions.</p>
            <div style={{ display: "grid", gap: 8, marginTop: 10 }}>
              {packs.map((item) => (
                <button
                  key={item.sku}
                  type="button"
                  className="btn primary sm plan-cta"
                  disabled={buying === item.sku}
                  onClick={() => void buy(item.sku)}
                  style={{ justifyContent: "space-between", marginTop: 0 }}
                  data-testid={`pwa-buy-${item.sku}`}
                >
                  <span>Buy {item.credits.toLocaleString()} credits</span>
                  <span>
                    {buying === item.sku ? "Opening..." : `${(item.priceCents / 100).toFixed(0)}`}
                  </span>
                </button>
              ))}
            </div>
          </div>
        ) : null}
      </section>

      <section className="mobile-section">
        <div className="mobile-card">
          <div className="inline" style={{ justifyContent: "space-between" }}>
            <div>
              <p className="badge blue">{planName}</p>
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
              This device has browser permission, but the server has no active registration. Send a
              test to repair it.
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
        <p style={{ marginTop: 10, textAlign: "center", color: "var(--faint)", fontSize: 11 }}>
          {PWA_BUILD}
        </p>
      </section>
    </>
  );
}
