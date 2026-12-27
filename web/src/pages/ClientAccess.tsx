import { useEffect, useState } from "react";
import {
  Bell,
  KeyRound,
  Loader2,
  LogOut,
  MessageSquare,
  MonitorSmartphone,
  ShieldCheck,
} from "lucide-react";
import { BrandMark } from "../components/Brand";
import { clientPushState, enableClientPush } from "../lib/clientPush";
import {
  ClientApiError,
  clientApi,
  clientDeviceId,
  clientSeatId,
  rememberClientSeat,
  type ClientAnnouncement,
  type ClientMe,
  type ClientMessage,
} from "../lib/client";

type Step = "key" | "setup" | "passkey" | "console";

function errorText(error: unknown): string {
  if (error instanceof ClientApiError) {
    if (error.code === "CLIENT_WORKSPACE_PAUSED") return "Your workspace is paused right now.";
    if (error.code === "CLIENT_KEY_INVALID") return "That access key is not valid.";
    if (error.code === "CLIENT_SEAT_BOUND")
      return "This seat is connected to another device. Ask your agency to reset it.";
    return error.message;
  }
  return error instanceof Error ? error.message : "Something went wrong.";
}

export function ClientAccessPage() {
  const [step, setStep] = useState<Step>("key");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [key, setKey] = useState("");
  const [passkey, setPasskey] = useState("");
  const [seatId, setSeatId] = useState(clientSeatId());
  const [setupToken, setSetupToken] = useState("");
  const [me, setMe] = useState<ClientMe | null>(null);
  const [messages, setMessages] = useState<ClientMessage[]>([]);
  const [announcements, setAnnouncements] = useState<ClientAnnouncement[]>([]);
  const [browserBusy, setBrowserBusy] = useState(false);
  const [pushState, setPushState] = useState<"unsupported" | "off" | "on" | "denied">("off");

  const loadConsole = async () => {
    const profile = await clientApi.me();
    setMe(profile);
    rememberClientSeat(profile.seatId);
    setSeatId(profile.seatId);
    try {
      const [inbox, notices] = await Promise.all([clientApi.messages(), clientApi.announcements()]);
      setMessages(inbox.messages);
      setAnnouncements(notices.announcements);
    } catch (err) {
      if (err instanceof ClientApiError && err.status === 423) {
        setMessages([]);
        setAnnouncements([]);
      } else {
        throw err;
      }
    }
    setStep("console");
  };

  useEffect(() => {
    void loadConsole().catch(() => setStep("key"));
  }, []);

  useEffect(() => {
    if (step !== "console") return;
    void clientPushState()
      .then(setPushState)
      .catch(() => undefined);
  }, [step]);

  const exchange = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      const result = await clientApi.exchange(
        key.trim(),
        clientDeviceId(),
        /iPhone|iPad/i.test(navigator.userAgent)
          ? "iPhone"
          : /Android/i.test(navigator.userAgent)
            ? "Android"
            : "Keres Remote",
      );
      rememberClientSeat(result.seatId);
      setSeatId(result.seatId);
      setSetupToken(result.setupToken);
      setKey("");
      setStep("setup");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const activate = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await clientApi.setPasskey(seatId, setupToken, passkey);
      setPasskey("");
      setSetupToken("");
      await loadConsole();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const signIn = async (event: React.FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      await clientApi.login(seatId, passkey, clientDeviceId());
      setPasskey("");
      await loadConsole();
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  const logout = async () => {
    await clientApi.logout().catch(() => undefined);
    setMe(null);
    setMessages([]);
    setAnnouncements([]);
    setStep("key");
  };

  if (step === "console" && me) {
    const paused = me.pausedUntilMs > 0;
    return (
      <div className="wrap" style={{ maxWidth: 760, padding: "32px 18px" }}>
        <div className="inline" style={{ justifyContent: "space-between", marginBottom: 18 }}>
          <BrandMark size={34} />
          <div className="inline" style={{ gap: 8 }}>
            <button
              className="btn ghost sm"
              type="button"
              disabled={browserBusy}
              onClick={() =>
                void (async () => {
                  setBrowserBusy(true);
                  try {
                    const session = await clientApi.browserSession();
                    window.open(session.viewUrl, "_blank", "noopener,noreferrer");
                  } catch (err) {
                    setError(errorText(err));
                  } finally {
                    setBrowserBusy(false);
                  }
                })()
              }
            >
              {browserBusy ? (
                <Loader2 size={14} className="spin" />
              ) : (
                <MonitorSmartphone size={14} />
              )}
              Open browser
            </button>
            {pushState === "on" ? (
              <span className="badge green">Notifications on</span>
            ) : pushState === "unsupported" || pushState === "denied" ? null : (
              <button
                className="btn ghost sm"
                type="button"
                onClick={() =>
                  void enableClientPush()
                    .then((next) => setPushState(next === "failed" ? "off" : next))
                    .catch(() => setPushState("off"))
                }
              >
                <Bell size={14} /> Enable notifications
              </button>
            )}
            <button className="btn ghost sm" type="button" onClick={() => void logout()}>
              <LogOut size={14} /> Sign out
            </button>
          </div>
        </div>
        <div className="card pad">
          <div className="inline" style={{ justifyContent: "space-between", gap: 12 }}>
            <div>
              <div className="kicker">Client workspace</div>
              <h1 className="title" style={{ margin: "4px 0 2px" }}>
                {me.workspaceName}
              </h1>
              <p className="lede" style={{ margin: 0 }}>
                {me.label} · {me.role === "operator" ? "Operator" : "Viewer"}
              </p>
            </div>
            <span className={`badge ${paused ? "amber" : "green"}`}>
              {paused ? "Paused" : "Connected"}
            </span>
          </div>
          {paused ? (
            <div className="notice" style={{ marginTop: 14 }}>
              <ShieldCheck size={16} />
              <span>
                Your agency paused this workspace. Messages stay here and the console returns when
                it resumes.
              </span>
            </div>
          ) : null}
        </div>

        <div className="grid two" style={{ marginTop: 18 }}>
          <section className="card pad">
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <h2 className="title" style={{ fontSize: 17, margin: 0 }}>
                Messages
              </h2>
              <MessageSquare size={16} />
            </div>
            {messages.length === 0 ? (
              <p className="lede" style={{ marginTop: 12 }}>
                No messages from your agency yet.
              </p>
            ) : (
              <div style={{ display: "grid", gap: 10, marginTop: 12 }}>
                {messages.map((message) => (
                  <article key={message.messageId} className="card pad" style={{ padding: 12 }}>
                    <div className="inline" style={{ justifyContent: "space-between", gap: 8 }}>
                      <strong style={{ fontSize: 13.5 }}>{message.title}</strong>
                      {message.priority === "high" ? (
                        <span className="badge amber">Important</span>
                      ) : null}
                    </div>
                    <p style={{ margin: "6px 0", fontSize: 13, color: "var(--muted)" }}>
                      {message.body}
                    </p>
                    {message.link ? (
                      <a
                        href={message.link}
                        target="_blank"
                        rel="noreferrer"
                        style={{ fontSize: 12.5 }}
                      >
                        Open link
                      </a>
                    ) : null}
                    <div className="inline" style={{ marginTop: 8, gap: 8 }}>
                      {!message.read ? (
                        <button
                          className="btn ghost sm"
                          type="button"
                          onClick={() =>
                            void clientApi
                              .mark(message.messageId, "read")
                              .then(() =>
                                setMessages((current) =>
                                  current.map((entry) =>
                                    entry.messageId === message.messageId
                                      ? { ...entry, read: true }
                                      : entry,
                                  ),
                                ),
                              )
                          }
                        >
                          Mark read
                        </button>
                      ) : (
                        <span className="badge">Read</span>
                      )}
                      {message.acknowledged ? (
                        <span className="badge green">Acknowledged</span>
                      ) : (
                        <button
                          className="btn soft sm"
                          type="button"
                          onClick={() =>
                            void clientApi
                              .mark(message.messageId, "acknowledge")
                              .then(() =>
                                setMessages((current) =>
                                  current.map((entry) =>
                                    entry.messageId === message.messageId
                                      ? { ...entry, read: true, acknowledged: true }
                                      : entry,
                                  ),
                                ),
                              )
                          }
                        >
                          Acknowledge
                        </button>
                      )}
                    </div>
                  </article>
                ))}
              </div>
            )}
          </section>

          <section className="card pad">
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <h2 className="title" style={{ fontSize: 17, margin: 0 }}>
                From Keres
              </h2>
              <ShieldCheck size={16} />
            </div>
            {announcements.length === 0 ? (
              <p className="lede" style={{ marginTop: 12 }}>
                No platform notices right now.
              </p>
            ) : (
              <div style={{ display: "grid", gap: 10, marginTop: 12 }}>
                {announcements.map((item) => (
                  <article key={item.announcementId} className="card pad" style={{ padding: 12 }}>
                    <div className="inline" style={{ justifyContent: "space-between", gap: 8 }}>
                      <strong style={{ fontSize: 13.5 }}>{item.title}</strong>
                      {!item.read ? <span className="badge blue">New</span> : null}
                    </div>
                    <p style={{ margin: "6px 0 0", fontSize: 13, color: "var(--muted)" }}>
                      {item.body}
                    </p>
                    {item.link ? (
                      <a
                        href={item.link}
                        target="_blank"
                        rel="noreferrer"
                        style={{ fontSize: 12.5 }}
                      >
                        Details
                      </a>
                    ) : null}
                    {!item.read ? (
                      <button
                        className="btn ghost sm"
                        type="button"
                        style={{ marginTop: 8 }}
                        onClick={() =>
                          void clientApi
                            .readAnnouncement(item.announcementId)
                            .then(() =>
                              setAnnouncements((current) =>
                                current.map((entry) =>
                                  entry.announcementId === item.announcementId
                                    ? { ...entry, read: true }
                                    : entry,
                                ),
                              ),
                            )
                        }
                      >
                        Mark read
                      </button>
                    ) : null}
                  </article>
                ))}
              </div>
            )}
          </section>
        </div>
      </div>
    );
  }

  const returning = step === "key" && Boolean(seatId);

  return (
    <div className="auth-page">
      <div className="auth-card">
        <BrandMark size={46} />
        <h1>
          {step === "setup" ? "Set your passkey" : returning ? "Client sign in" : "Client access"}
        </h1>
        <p>
          {step === "setup"
            ? "Choose a passkey you will remember. It never leaves this device in plaintext."
            : returning
              ? "Enter the passkey you set for this device, or use a new access key from your agency."
              : "Enter the one-time access key from your agency. No account or email is needed."}
        </p>

        {step === "setup" ? (
          <form className="form" onSubmit={activate}>
            <div className="field">
              <label htmlFor="new-passkey">New passkey</label>
              <input
                id="new-passkey"
                className="input"
                type="password"
                minLength={8}
                maxLength={128}
                autoComplete="new-password"
                value={passkey}
                onChange={(event) => setPasskey(event.target.value)}
                required
              />
            </div>
            {error ? <p style={{ color: "var(--red)", fontSize: 12.5 }}>{error}</p> : null}
            <button className="btn primary" type="submit" disabled={busy || passkey.length < 8}>
              {busy ? <Loader2 className="spin" size={15} /> : <ShieldCheck size={15} />} Save
              passkey
            </button>
          </form>
        ) : returning ? (
          <form className="form" onSubmit={signIn}>
            <div className="field">
              <label htmlFor="client-passkey">Passkey</label>
              <input
                id="client-passkey"
                className="input"
                type="password"
                autoComplete="current-password"
                value={passkey}
                onChange={(event) => setPasskey(event.target.value)}
                required
              />
            </div>
            {error ? <p style={{ color: "var(--red)", fontSize: 12.5 }}>{error}</p> : null}
            <button className="btn primary" type="submit" disabled={busy || !passkey}>
              {busy ? <Loader2 className="spin" size={15} /> : <KeyRound size={15} />} Sign in
            </button>
            <button
              className="btn ghost sm"
              type="button"
              onClick={() => {
                setSeatId("");
                localStorage.removeItem("keres.client.seat");
                setPasskey("");
                setError("");
              }}
            >
              Use a new access key
            </button>
          </form>
        ) : (
          <form className="form" onSubmit={exchange}>
            <div className="field">
              <label htmlFor="client-key">Client access key</label>
              <input
                id="client-key"
                className="input"
                autoCapitalize="off"
                autoCorrect="off"
                spellCheck={false}
                placeholder="ck_wk_..."
                value={key}
                onChange={(event) => setKey(event.target.value)}
                required
              />
            </div>
            {error ? <p style={{ color: "var(--red)", fontSize: 12.5 }}>{error}</p> : null}
            <button className="btn primary" type="submit" disabled={busy || !key.trim()}>
              {busy ? <Loader2 className="spin" size={15} /> : <KeyRound size={15} />} Continue
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
