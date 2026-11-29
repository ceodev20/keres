import { useEffect, useState } from "react";
import { Download, Smartphone, X } from "lucide-react";
import { isStandalone, promptInstall, subscribeInstall } from "../lib/install";

export function InstallBanner() {
  const [available, setAvailable] = useState(false);
  const [dismissed, setDismissed] = useState(
    () => localStorage.getItem("keres.install.dismissed") === "1",
  );
  useEffect(() => subscribeInstall(setAvailable), []);
  if (!available || dismissed || isStandalone()) return null;
  return (
    <div className="mobile-card" style={{ marginBottom: 12, borderColor: "var(--brand)" }}>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div className="inline" style={{ gap: 10 }}>
          <span
            className="icon"
            style={{
              display: "grid",
              placeItems: "center",
              width: 36,
              height: 36,
              borderRadius: 11,
              background: "var(--brand-soft)",
              color: "var(--brand-strong)",
            }}
          >
            <Smartphone size={18} />
          </span>
          <div>
            <strong style={{ fontSize: 13 }}>Install Keres Remote</strong>
            <p style={{ color: "var(--muted)", fontSize: 11.5, marginTop: 2 }}>
              Full-screen app + background alerts.
            </p>
          </div>
        </div>
        <button
          className="btn ghost icon"
          aria-label="Dismiss install prompt"
          onClick={() => {
            localStorage.setItem("keres.install.dismissed", "1");
            setDismissed(true);
          }}
        >
          <X size={15} />
        </button>
      </div>
      <button
        className="btn primary sm"
        style={{ marginTop: 10 }}
        onClick={() => void promptInstall()}
      >
        <Download size={14} /> Install app
      </button>
    </div>
  );
}
