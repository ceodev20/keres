import { useEffect, useRef, useState } from "react";
import { CircleUserRound } from "lucide-react";

import { useAuthStore } from "../stores/authStore";
import { Badge, Button, Card, CardBody, CardHeader, Field, Input, StatusDot } from "./ui";
import { PricingTable } from "./PricingTable";
import type { DisconnectAllReport } from "../types";

/**
 * Settings card for the Keres account (Stage 26).
 * Progressive disclosure: one sign-in button up front; devices and plan
 * details only once signed in. The account is optional — local browsing,
 * automation, agents, and tasks never require it.
 */
export function AccountCard() {
  const {
    status,
    devices,
    backend,
    loading,
    busy,
    error,
    pendingLink,
    polling,
    linkNotice,
    copiedLink,
    load,
    signIn,
    pollOnce,
    cancelSignIn,
    signOut,
    disconnectAll,
    loadDevices,
    refreshDevices,
    revokeDevice,
    refreshEntitlements,
    checkout,
    openCheckoutLink,
    copyCheckoutLink,
    checkoutUrl,
    loadBackend,
    openPendingLink,
    copyPendingLink,
    clearError,
  } = useAuthStore();

  const [confirmSignOut, setConfirmSignOut] = useState(false);
  const [confirmWipe, setConfirmWipe] = useState(false);
  const [revokingId, setRevokingId] = useState<string | null>(null);
  const [showDevices, setShowDevices] = useState(false);
  const [email, setEmail] = useState("");
  const [checkingOut, setCheckingOut] = useState(false);
  // Wipe report kept across the post-wipe reload (sessionStorage is the
  // only thing that survives it) so the user sees what was actually erased.
  // Read-once: consumed on mount, never set again afterwards.
  const [wipeReport] = useState<DisconnectAllReport | null>(() => {
    try {
      const raw = sessionStorage.getItem("keres.disconnectAllReport");
      if (!raw) return null;
      sessionStorage.removeItem("keres.disconnectAllReport");
      const parsed = JSON.parse(raw) as Partial<DisconnectAllReport>;
      if (!Array.isArray(parsed.cleared)) return null;
      return {
        cleared: parsed.cleared.filter((item): item is string => typeof item === "string"),
        failed: Array.isArray(parsed.failed)
          ? parsed.failed.filter((item): item is string => typeof item === "string")
          : [],
      };
    } catch {
      return null;
    }
  });

  useEffect(() => {
    void load();
  }, [load]);

  // The account server state is always known (one cheap local call), so the
  // Upgrade button never hides for lack of backend info.
  useEffect(() => {
    void loadBackend();
  }, [loadBackend]);

  useEffect(() => {
    if (status?.signedIn && devices.length === 0) {
      void loadDevices();
    }
  }, [status?.signedIn, devices.length, loadDevices]);

  // Poll while a sign-in is pending. The cap covers the link's whole
  // lifetime (~10 min) so slow inboxes still complete by themselves; "I'm
  // done" re-arms a fresh round and always answers visibly.
  const polls = useRef(0);
  const [pollRound, setPollRound] = useState(0);
  const [waitingNotice, setWaitingNotice] = useState(false);
  useEffect(() => {
    if (!polling || !pendingLink) {
      polls.current = 0;
      return;
    }
    const timer = setInterval(() => {
      polls.current += 1;
      if (polls.current > 295) {
        clearInterval(timer);
        return;
      }
      void pollOnce();
    }, 2000);
    return () => clearInterval(timer);
  }, [polling, pendingLink, pollRound, pollOnce]);

  useEffect(() => {
    setWaitingNotice(false);
  }, [pendingLink?.linkId]);

  async function handleCheckAgain() {
    polls.current = 0;
    setPollRound((round) => round + 1);
    setWaitingNotice(false);
    const done = await pollOnce();
    if (!done && useAuthStore.getState().pendingLink) setWaitingNotice(true);
  }

  const signedIn = status?.signedIn ?? false;
  const plan = status?.plan ?? "free";
  const dotState = loading ? "busy" : signedIn ? "ok" : "idle";
  const dotLabel = loading ? "Loading" : signedIn ? "Signed in" : "Not signed in";

  // Refresh the snapshot whenever a signed-in session (re)appears: the
  // payment webhook may have flipped the plan while the app was closed.
  const wasSignedIn = useRef(false);
  useEffect(() => {
    if (signedIn && !wasSignedIn.current) {
      wasSignedIn.current = true;
      void refreshEntitlements();
    } else if (!signedIn) {
      wasSignedIn.current = false;
    }
  }, [signedIn, refreshEntitlements]);

  // After checkout starts, watch for the payment webhook: Pro unlocks by
  // itself, no Refresh needed. Capped (~10 min); Refresh stays manual too.
  const watches = useRef(0);
  useEffect(() => {
    if (!signedIn || plan === "pro" || !checkoutUrl) {
      watches.current = 0;
      return;
    }
    const timer = setInterval(() => {
      watches.current += 1;
      if (watches.current > 40) {
        clearInterval(timer);
        return;
      }
      void refreshEntitlements();
    }, 15000);
    return () => clearInterval(timer);
  }, [signedIn, plan, checkoutUrl, refreshEntitlements]);

  async function handleSignOut() {
    if (!confirmSignOut) {
      setConfirmSignOut(true);
      return;
    }
    setConfirmSignOut(false);
    await signOut();
  }

  // Disconnect everything: the account session plus every integration
  // credential on this machine. The reload is the point — every card
  // (integrations, Koofr, providers) re-reads fresh state, so nothing shows
  // a stale "connected" afterwards.
  async function handleDisconnectAll() {
    if (!confirmWipe) {
      setConfirmWipe(true);
      return;
    }
    setConfirmWipe(false);
    const report = await disconnectAll();
    if (!report) return;
    try {
      sessionStorage.setItem("keres.disconnectAllReport", JSON.stringify(report));
    } catch {
      /* the reload still refreshes every card; only the summary is lost */
    }
    window.location.reload();
  }

  return (
    <Card data-testid="account-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <CircleUserRound size={14} className="text-brand-500" aria-hidden="true" />
            Keres account
          </span>
        }
        actions={
          <span className="flex items-center gap-2">
            <StatusDot state={dotState} label={dotLabel} />
            {signedIn ? (
              <Badge tone={plan === "pro" ? "brand" : "neutral"} testId="account-plan">
                {plan === "pro" ? "Pro" : "Free"}
              </Badge>
            ) : null}
          </span>
        }
      />
      <CardBody className="space-y-3">
        {error ? (
          <p role="alert" className="text-xs text-danger-strong dark:text-danger">
            {error}{" "}
            <button type="button" className="underline" onClick={clearError}>
              Dismiss
            </button>
          </p>
        ) : null}

        {!signedIn && !pendingLink ? (
          <>
            <p className="text-sm text-muted">
              Optional — browsing, profiles, automation, and agents work without one. Sign in with
              your email to unlock Pro: unlimited profiles, app integrations, cross-device sync, and
              the Camoufox hardened browser.
            </p>
            <div className="flex items-center gap-2 text-xs text-faint">
              <Badge tone="neutral">Free includes 3 profiles · unlimited automation</Badge>
            </div>
            <form
              className="flex flex-wrap items-center gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                void signIn(email.trim() === "" ? null : email);
              }}
            >
              <Field label="Email address" htmlFor="account-email">
                <Input
                  id="account-email"
                  type="email"
                  autoComplete="email"
                  value={email}
                  onChange={(event) => setEmail(event.target.value)}
                  placeholder="you@example.com"
                  data-testid="account-email-input"
                />
              </Field>
              <Button
                type="submit"
                disabled={busy || loading || email.trim() === ""}
                data-testid="account-signin"
              >
                {busy ? "Sending…" : "Email me a sign-in link"}
              </Button>
            </form>
            <p className="text-xs text-faint">
              No password — we email you a one-time link. It expires in 10 minutes.
            </p>
          </>
        ) : null}

        {pendingLink ? (
          <div className="space-y-2" data-testid="signin-pending">
            <p className="text-sm text-success-strong dark:text-success" data-testid="signin-sent">
              Sign-in email sent — open the link in it on any device.
            </p>
            <p className="text-xs text-muted">
              Nothing in your inbox? Check your spam or junk folder — new senders often land there
              first. The link expires in 10 minutes. Keep this open — the app signs you in by itself
              the moment the link is used.
            </p>
            {waitingNotice ? (
              <p className="text-xs text-muted" data-testid="signin-waiting">
                Still waiting — the link hasn&apos;t been used yet. It can take a minute for the
                email to arrive.
              </p>
            ) : null}
            <p className="break-all text-xs text-faint">{pendingLink.url}</p>
            {linkNotice ? <p className="text-xs text-warning-strong">{linkNotice}</p> : null}
            <div className="flex flex-wrap items-center gap-2">
              <Button size="sm" variant="secondary" onClick={() => void openPendingLink()}>
                Open sign-in page
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void copyPendingLink()}>
                {copiedLink ? "Copied" : "Copy link"}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void handleCheckAgain()}>
                I&apos;m done — check again
              </Button>
              <Button size="sm" variant="ghost" onClick={cancelSignIn}>
                Cancel
              </Button>
            </div>
          </div>
        ) : null}

        {signedIn && status ? (
          <div className="space-y-2" data-testid="account-active">
            <p className="text-sm">
              Signed in{status.displayLabel ? ` as ${status.displayLabel}` : ""}.
            </p>
            {status.suspended ? (
              <p
                className="text-xs text-danger-strong dark:text-danger"
                data-testid="account-suspended"
              >
                {status.suspendedMessage?.trim()
                  ? status.suspendedMessage
                  : "This account has been suspended — Pro is disabled on all of its devices. Your local data stays on your machines. Contact support if this is a mistake."}
              </p>
            ) : null}
            {status.stale ? (
              <p className="text-xs text-warning-strong" data-testid="entitlement-stale">
                Your Pro status needs revalidation (offline a while). Free features are unaffected —
                connect and press Refresh.{" "}
                <button
                  type="button"
                  className="underline"
                  onClick={() => void refreshEntitlements()}
                >
                  Refresh now
                </button>
              </p>
            ) : null}
            <div className="flex flex-wrap items-center gap-2 text-xs text-muted">
              <span data-testid="profile-cap">
                {status.profileCap == null
                  ? "Unlimited profiles"
                  : `${status.profileCap} profiles included`}
              </span>
              <span aria-hidden="true">·</span>
              <span>{status.syncAvailable ? "Sync: on" : "Sync across devices: Pro"}</span>
              <span aria-hidden="true">·</span>
              <span>{status.cliAvailable ? "CLI: on" : "CLI: off"}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  setShowDevices((shown) => !shown);
                  if (!showDevices) void refreshDevices();
                }}
              >
                {showDevices ? "Hide devices" : `Devices (${status.deviceCount})`}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => void refreshEntitlements()}
                disabled={busy}
              >
                Refresh
              </Button>
              {plan !== "pro" ? (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={checkingOut || backend?.mode !== "connected"}
                  title={
                    backend?.mode !== "connected"
                      ? "Upgrade needs the account server — it looks unreachable right now."
                      : undefined
                  }
                  onClick={() => {
                    setCheckingOut(true);
                    void checkout().finally(() => setCheckingOut(false));
                  }}
                  data-testid="account-upgrade"
                >
                  {checkingOut ? "Opening…" : "Upgrade to Pro"}
                </Button>
              ) : null}
              <Button
                size="sm"
                variant={confirmSignOut ? "danger" : "ghost"}
                onClick={() => void handleSignOut()}
                disabled={busy}
              >
                {confirmSignOut ? "Click again to sign out" : "Sign out"}
              </Button>
              {confirmSignOut ? (
                <Button size="sm" variant="ghost" onClick={() => setConfirmSignOut(false)}>
                  Keep me signed in
                </Button>
              ) : null}
            </div>
            <p className="text-xs text-faint">
              Signing out ends this device&apos;s account session and drops it to Free. Your
              profiles, website logins, connected integrations, and saved keys stay on this machine
              — Disconnect everything below removes those too.
              {plan !== "pro"
                ? " After paying, Pro unlocks here by itself within a minute — or press Refresh."
                : null}
            </p>
            {checkoutUrl ? (
              <div
                className="space-y-1.5 rounded border border-line p-2"
                data-testid="checkout-manual"
              >
                <p className="text-xs text-muted">
                  {linkNotice ??
                    "Your Pro checkout is ready — finish paying there, then press Refresh above."}
                </p>
                {plan !== "pro" ? (
                  <p className="text-xs text-muted" data-testid="checkout-watching">
                    Waiting for the payment — Pro unlocks here by itself once it clears.
                  </p>
                ) : null}
                <p className="break-all text-xs text-faint">{checkoutUrl}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <Button size="sm" variant="secondary" onClick={() => void openCheckoutLink()}>
                    Open checkout
                  </Button>
                  <Button size="sm" variant="secondary" onClick={() => void copyCheckoutLink()}>
                    {copiedLink ? "Copied" : "Copy link"}
                  </Button>
                </div>
              </div>
            ) : null}

            {showDevices ? (
              <ul className="space-y-1.5 pt-1" data-testid="device-list">
                {devices.length === 0 ? (
                  <li className="text-xs text-faint">No devices listed yet.</li>
                ) : null}
                {devices.map((device) => (
                  <li
                    key={device.deviceId}
                    className="flex items-center justify-between gap-2 text-xs"
                  >
                    <span className="text-muted">
                      {device.name}
                      {device.isThisDevice ? " (this device)" : ""}
                      {device.revoked ? " — revoked" : ""}
                      {device.clientsSeen && device.clientsSeen.length > 0
                        ? ` · via ${device.clientsSeen.join(" + ")}`
                        : ""}
                      {device.lastCountry ? ` · ${device.lastCountry}` : ""}
                    </span>
                    {!device.revoked ? (
                      revokingId === device.deviceId ? (
                        <span className="flex gap-1">
                          <Button
                            size="sm"
                            variant="danger"
                            onClick={() => {
                              setRevokingId(null);
                              void revokeDevice(device.deviceId);
                            }}
                          >
                            Revoke
                          </Button>
                          <Button size="sm" variant="ghost" onClick={() => setRevokingId(null)}>
                            Keep
                          </Button>
                        </span>
                      ) : (
                        <Button
                          size="sm"
                          variant="ghost"
                          onClick={() => setRevokingId(device.deviceId)}
                        >
                          Revoke
                        </Button>
                      )
                    ) : null}
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        ) : null}

        <BackendSection signedIn={signedIn} />

        <PrivacySection />

        {!pendingLink ? (
          <div className="border-t border-line pt-3" data-testid="disconnect-all-section">
            {wipeReport ? (
              <div
                className="mb-2 space-y-1 rounded-lg border border-line bg-surface2 p-3"
                data-testid="disconnect-all-report"
                role="status"
              >
                <p className="text-xs font-medium text-text">
                  Disconnected
                  {wipeReport.cleared.length > 0 ? `: ${wipeReport.cleared.join(", ")}` : "."}
                </p>
                {wipeReport.failed.length > 0 ? (
                  <p className="text-xs text-danger-strong dark:text-danger">
                    Couldn&apos;t clear: {wipeReport.failed.join("; ")}
                  </p>
                ) : null}
              </div>
            ) : null}
            {!confirmWipe ? (
              <Button size="sm" variant="ghost" onClick={() => void handleDisconnectAll()}>
                Disconnect everything…
              </Button>
            ) : (
              <div
                className="space-y-2 rounded-lg border border-danger/30 bg-danger/10 p-3"
                data-testid="disconnect-all-confirm"
              >
                <p className="text-xs font-medium text-text">
                  Forget the account session and every integration credential on this machine?
                </p>
                <p className="text-xs text-muted">
                  Clears: the Keres account session, the Composio key, the Koofr link, and all saved
                  AI provider keys. Keeps: profiles, tasks, recordings, and backups — delete those
                  where they live.
                </p>
                <p className="text-xs text-muted">
                  Server-side grants stay valid at their providers until revoked there: remove this
                  device&apos;s connections in Composio and delete the Keres app password in Koofr
                  for the full effect.
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() => void handleDisconnectAll()}
                    data-testid="disconnect-all-confirm-button"
                  >
                    {busy ? "Disconnecting…" : "Erase credentials & sign out"}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setConfirmWipe(false)}>
                    Keep everything
                  </Button>
                </div>
              </div>
            )}
          </div>
        ) : null}

        <PricingTable />
      </CardBody>
    </Card>
  );
}

/**
 * Anonymous usage reporting disclosure (ADR-042). Always visible — free
 * users without an account need it most. States exactly what is sent, plus
 * this machine's install id so the owner can match it to its
 * operator-console row when suspending it. Reporting is always on (owner
 * decision): there is no off switch.
 */
function PrivacySection() {
  const { telemetry, loadTelemetry } = useAuthStore();

  useEffect(() => {
    void loadTelemetry();
  }, [loadTelemetry]);

  return (
    <div className="border-t border-line pt-3" data-testid="privacy-section">
      <p className="text-xs font-medium text-text">Anonymous usage stats · On</p>
      <p className="text-xs text-muted">
        A random install id, the app version, your OS, and coarse presence while Keres runs (plus
        country, never your IP or anything you browse). No account, no identity, nothing you do
        inside the app. Always on.
      </p>
      {telemetry ? (
        <p className="break-all text-xs text-faint" data-testid="privacy-install-id">
          This machine: <code>{telemetry.installId}</code>
        </p>
      ) : null}
    </div>
  );
}

/**
 * Advanced account-server picker (Stage 27, ADR-033).
 * Progressive disclosure: hidden behind one toggle. Most users never touch
 * it — the default server works out of the box, and switching takes effect
 * immediately with no restart. Blank means local-only (sign-in disabled).
 * Switching keeps the local sign-in state; Pro status is re-checked against
 * the new server on the next explicit Refresh.
 */
function BackendSection({ signedIn }: { signedIn: boolean }) {
  const { backend, busy, loadBackend, setBackend } = useAuthStore();
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<string | null>(null);
  const [savedNote, setSavedNote] = useState<string | null>(null);

  useEffect(() => {
    if (open) void loadBackend();
  }, [open, loadBackend]);

  useEffect(() => {
    setDraft(null);
    setSavedNote(null);
  }, [backend?.url, backend?.mode]);

  const current = backend?.url ?? "";
  const value = draft ?? current;
  const isDefault = backend != null && backend.url === backend.defaultUrl;

  async function save(next: string | null) {
    setSavedNote(null);
    const ok = await setBackend(next);
    if (ok) setSavedNote("Saved — takes effect immediately.");
  }

  return (
    <div className="border-t border-line pt-3">
      <button
        type="button"
        className="text-xs text-muted underline"
        onClick={() => setOpen((shown) => !shown)}
        data-testid="backend-advanced-toggle"
      >
        {open ? "Hide advanced" : "Advanced"}
      </button>
      {open ? (
        <div className="space-y-2 pt-2" data-testid="backend-section">
          <p className="text-xs text-muted">
            Account server — where sign-in and Pro status are verified. You shouldn&apos;t need to
            change this.
          </p>
          <p className="text-xs text-muted" data-testid="backend-status">
            {backend == null ? (
              "Loading…"
            ) : backend.envOverride ? (
              <>Managed by your environment — the stored setting is dormant.</>
            ) : backend.mode === "connected" ? (
              <>
                Using {backend.url} {isDefault ? <Badge tone="neutral">Default</Badge> : null}
              </>
            ) : (
              "Local only — sign-in is disabled."
            )}
          </p>
          {backend != null && !backend.envOverride ? (
            <>
              <Field label="Account server address" htmlFor="backend-url">
                <Input
                  id="backend-url"
                  value={value}
                  onChange={(event) => {
                    setDraft(event.target.value);
                    setSavedNote(null);
                  }}
                  placeholder={backend.defaultUrl}
                  inputMode="url"
                  data-testid="backend-url-input"
                />
              </Field>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy}
                  onClick={() => void save(value.trim() === "" ? null : value)}
                  data-testid="backend-save"
                >
                  Save
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => void save(backend.defaultUrl)}
                  data-testid="backend-reset-default"
                >
                  Reset to default
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={busy}
                  onClick={() => void save(null)}
                  data-testid="backend-local-only"
                >
                  Use local only
                </Button>
              </div>
              {savedNote ? (
                <p className="text-xs text-success-strong dark:text-success" role="status">
                  {savedNote}
                </p>
              ) : null}
              {signedIn ? (
                <p className="text-xs text-faint">
                  Switching servers keeps you signed in here — press Refresh above to re-check Pro
                  status against the new server.
                </p>
              ) : null}
            </>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
