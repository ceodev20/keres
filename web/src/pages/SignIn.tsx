import { useEffect, useState } from "react";
import { ArrowRight, KeyRound, Loader2, MonitorSmartphone } from "lucide-react";
import { Link, useNavigate } from "react-router-dom";
import { BrandMark } from "../components/Brand";
import { canInstall, isStandalone, promptInstall, subscribeInstall } from "../lib/install";
import { ApiError, api } from "../lib/api";

export function SignInPage() {
  const navigate = useNavigate();
  const [passkey, setPasskey] = useState("");
  const [deviceName, setDeviceName] = useState(
    /iPhone|iPad/i.test(navigator.userAgent)
      ? "iPhone"
      : /Android/i.test(navigator.userAgent)
        ? "Android"
        : "Keres Remote",
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [installable, setInstallable] = useState(canInstall());
  useEffect(() => subscribeInstall(setInstallable), []);

  useEffect(() => {
    void api
      .session()
      .then(() => navigate("/mobile/home", { replace: true }))
      .catch(() => undefined);
  }, [navigate]);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await api.passkeyLogin(passkey.trim(), deviceName.trim() || "Keres Remote");
      navigate("/mobile/home", { replace: true });
    } catch (err) {
      setError(
        err instanceof ApiError && err.code === "PASSKEY_ALREADY_BOUND"
          ? "This passkey is already connected to another phone. Generate a new one in Desktop → Settings → Keres Remote."
          : err instanceof Error
            ? err.message
            : "That passkey did not work.",
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="auth-page">
      <div className="auth-card">
        <BrandMark size={46} />
        <h1>Open Keres Remote</h1>
        <p>
          Enter the device passkey you generated in Keres Desktop. No email, no password, no
          waiting. One passkey connects one phone.
        </p>

        <form className="form" onSubmit={submit}>
          <div className="field">
            <label htmlFor="passkey">Device passkey</label>
            <input
              id="passkey"
              className="input"
              type="password"
              autoComplete="current-password"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              placeholder="kp_pk_..."
              value={passkey}
              onChange={(event) => setPasskey(event.target.value)}
              required
            />
          </div>
          <div className="field">
            <label htmlFor="device">Name this device</label>
            <input
              id="device"
              className="input"
              value={deviceName}
              onChange={(event) => setDeviceName(event.target.value)}
              maxLength={120}
            />
          </div>
          {error ? <p style={{ color: "var(--red)", fontSize: 12.5 }}>{error}</p> : null}
          <button className="btn primary" type="submit" disabled={busy || !passkey.trim()}>
            {busy ? <Loader2 className="spin" size={15} /> : <KeyRound size={15} />}
            Enter Keres Remote
          </button>
        </form>

        {!isStandalone() ? (
          <div className="inline" style={{ marginTop: 12, justifyContent: "center" }}>
            {installable ? (
              <button className="btn ghost sm" type="button" onClick={() => void promptInstall()}>
                Install Keres Remote
              </button>
            ) : (
              <span className="badge">Use browser menu → Install app</span>
            )}
          </div>
        ) : null}
        <div className="notice" style={{ marginTop: 16 }}>
          <MonitorSmartphone size={16} style={{ flex: "none", marginTop: 2 }} />
          <span>
            In Desktop, go to <strong>Settings → Keres Remote</strong>, choose{" "}
            <strong>Generate</strong>, then copy the device passkey here. You can hide, reveal, or
            revoke it again from that same card.
          </span>
        </div>

        <p style={{ marginTop: 18, textAlign: "center", color: "var(--faint)", fontSize: 11.5 }}>
          Lost the passkey? Generate a new one on Desktop. Existing devices can be revoked there at
          any time.
          <ArrowRight size={12} style={{ display: "inline", marginLeft: 4 }} />
        </p>
        <p style={{ marginTop: 10, textAlign: "center", fontSize: 12 }}>
          <Link to="/client">Client of an agency? Use your access key</Link>
        </p>
      </div>
    </div>
  );
}
