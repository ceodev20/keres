import { useEffect, useRef, useState } from "react";
import { CircleUserRound } from "lucide-react";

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
    revokeDevice,
    refreshEntitlements,
    checkout,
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

  // The account server matters once signed in (Upgrade button) or when the
  // user opens Advanced; otherwise no backend call happens at all.
  useEffect(() => {
    if (status?.signedIn) void loadBackend();
  }, [status?.signedIn, loadBackend]);

  useEffect(() => {
    if (status?.signedIn && devices.length === 0) {
      void loadDevices();
    }
  }, [status?.signedIn, devices.length, loadDevices]);

  // Poll while the browser sign-in is pending. Capped so a forgotten tab
  // can't poll forever; "Check again" re-arms one manual tick.
  const polls = useRef(0);
  useEffect(() => {
    if (!polling || !pendingLink) {
      polls.current = 0;
      return;
    }
    const timer = setInterval(() => {
      polls.current += 1;
      if (polls.current > 90) {
        clearInterval(timer);
        return;
      }
      void pollOnce();
    }, 2000);
    return () => clearInterval(timer);
  }, [polling, pendingLink, pollOnce]);

  const signedIn = status?.signedIn ?? false;
  const plan = status?.plan ?? "free";
  const dotState = loading ? "busy" : signedIn ? "ok" : "idle";
  const dotLabel = loading ? "Loading" : signedIn ? "Signed in" : "Not signed in";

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
              Optional — browsing, profiles, automation, and agents work without one. Sign in
              with your email to unlock Pro: unlimited profiles, plus sync and CLI when they
              arrive.
            </p>
            <div className="flex items-center gap-2 text-xs text-faint">
              <Badge tone="neutral">Free includes 5 profiles · unlimited automation</Badge>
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
            <p className="text-sm text-muted">
              We emailed you a sign-in link — open it on any device, then come back here.
              We&apos;ll pick it up automatically.
            </p>
            <p className="break-all text-xs text-faint">{pendingLink.url}</p>
            {linkNotice ? <p className="text-xs text-warning-strong">{linkNotice}</p> : null}
            <div className="flex flex-wrap items-center gap-2">
              <Button size="sm" variant="secondary" onClick={() => void openPendingLink()}>
                Open again
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void copyPendingLink()}>
                {copiedLink ? "Copied" : "Copy link"}
              </Button>
              <Button size="sm" variant="secondary" onClick={() => void pollOnce()}>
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
              <span>
                {status.syncAvailable ? "Sync: on" : "Sync across devices: Pro (coming soon)"}
              </span>
              <span aria-hidden="true">·</span>
              <span>{status.cliAvailable ? "CLI: on" : "CLI access: Pro (coming soon)"}</span>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  setShowDevices((shown) => !shown);
                  if (!showDevices) void loadDevices();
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
              {plan !== "pro" && backend?.mode === "connected" ? (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={checkingOut}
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
              Signing out removes this device&apos;s access only — your profiles and website logins
              stay untouched.
              {plan !== "pro" && backend?.mode === "connected"
                ? " After paying, press Refresh above — Pro unlocks within a minute."
                : null}
            </p>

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
      </CardBody>
    </Card>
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
            Account server — where sign-in and Pro status are verified. You
            shouldn&apos;t need to change this.
          </p>
          <p className="text-xs text-muted" data-testid="backend-status">
            {backend == null ? (
              "Loading…"
            ) : backend.envOverride ? (
              <>Managed by your environment — the stored setting is dormant.</>
            ) : backend.mode === "connected" ? (
              <>
                Using {backend.url}{" "}
                {isDefault ? <Badge tone="neutral">Default</Badge> : null}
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
                  Switching servers keeps you signed in here — press Refresh
                  above to re-check Pro status against the new server.
                </p>
              ) : null}
            </>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
