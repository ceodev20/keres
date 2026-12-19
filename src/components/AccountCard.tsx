import { useCallback, useEffect, useRef, useState } from "react";
import { CircleUserRound } from "lucide-react";

import { useSettingsRefresh } from "../lib/settingsRefresh";
import { useAuthStore } from "../stores/authStore";
import { Badge, Button, Card, CardBody, CardHeader, Field, Input, StatusDot } from "./ui";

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
  const [revokingId, setRevokingId] = useState<string | null>(null);
  const [showDevices, setShowDevices] = useState(false);
  const [email, setEmail] = useState("");
  const [checkingOut, setCheckingOut] = useState(false);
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

  const reloadSettings = useCallback(() => {
    void load();
    void loadBackend();
    if (useAuthStore.getState().status?.signedIn) void refreshEntitlements();
  }, [load, loadBackend, refreshEntitlements]);
  useSettingsRefresh(reloadSettings);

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

  // After checkout starts, watch for the payment webhook: Plus unlocks by
  // itself, no Refresh needed. Capped (~10 min); Refresh stays manual too.
  const watches = useRef(0);
  useEffect(() => {
    if (!signedIn || plan !== "free" || !checkoutUrl) {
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
              <Badge tone={plan !== "free" ? "brand" : "neutral"} testId="account-plan">
                {plan === "pro" ? "Pro" : plan === "plus" ? "Plus" : "Free"}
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
            <p className="text-sm font-medium text-text">Create a free account or sign in</p>
            <p className="text-xs text-muted">
              Browsing, profiles, automation, and agents work without one. An account unlocks cloud
              runs, app integrations, and Pro features.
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
                {busy ? "Sending…" : "Continue with email"}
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
              {plan === "free" ? (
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
                  {checkingOut ? "Opening…" : "Upgrade to Plus"}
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
              profiles, website logins, connected integrations, and saved keys stay on this machine.
              Manage saved keys under AI and Integrations.
              {plan === "free"
                ? " After paying, Plus unlocks here by itself within a minute — or press Refresh."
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
                {plan === "free" ? (
                  <p className="text-xs text-muted" data-testid="checkout-watching">
                    Waiting for the payment — Plus unlocks here by itself once it clears.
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

        <PrivacySection />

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
