import { useState } from "react";
import { Crown } from "lucide-react";

import { PLUS_FEATURES, PLUS_PRICE } from "../lib/pricing";
import { useAuthStore } from "../stores/authStore";
import { useUpgradeStore } from "../stores/upgradeStore";
import { Button, Field, Input, Modal } from "./ui";

/**
 * The single upgrade moment (ADR-038 D4). Opened by every Pro gate with the
 * plain-language feature the user tried. Checkout reuses the account flow;
 * the link is kept on screen so a blocked auto-open is never a dead end.
 */
export function UpgradeModal() {
  const feature = useUpgradeStore((state) => state.feature);
  const close = useUpgradeStore((state) => state.close);
  const checkout = useAuthStore((state) => state.checkout);
  const openCheckoutLink = useAuthStore((state) => state.openCheckoutLink);
  const copyCheckoutLink = useAuthStore((state) => state.copyCheckoutLink);
  const checkoutUrl = useAuthStore((state) => state.checkoutUrl);
  const copiedLink = useAuthStore((state) => state.copiedLink);
  const signedIn = useAuthStore((state) => state.status?.signedIn ?? false);
  const signIn = useAuthStore((state) => state.signIn);
  const pollOnce = useAuthStore((state) => state.pollOnce);
  const cancelSignIn = useAuthStore((state) => state.cancelSignIn);
  const openPendingLink = useAuthStore((state) => state.openPendingLink);
  const copyPendingLink = useAuthStore((state) => state.copyPendingLink);
  const pendingLink = useAuthStore((state) => state.pendingLink);
  const backend = useAuthStore((state) => state.backend);
  const [checkingOut, setCheckingOut] = useState(false);
  const [email, setEmail] = useState("");
  const [signingIn, setSigningIn] = useState(false);
  const [checkingSignIn, setCheckingSignIn] = useState(false);

  async function handleSendLink() {
    setSigningIn(true);
    try {
      await signIn(email.trim() === "" ? null : email.trim());
    } finally {
      setSigningIn(false);
    }
  }

  async function handleCheckAgain() {
    setCheckingSignIn(true);
    try {
      await pollOnce();
    } finally {
      setCheckingSignIn(false);
    }
  }

  if (feature === null) return null;
  const backendDown = backend?.mode !== "connected";

  // Signed out: checkout would fail (it needs an account id), so don't
  // offer a dead button — say where the sign-in lives instead. The modal
  // stays open and re-renders into the checkout flow once they sign in.
  const needSignIn = !signedIn;

  return (
    <Modal
      open
      onClose={close}
      title={
        <span className="flex items-center gap-2">
          <Crown size={15} className="text-brand-500" aria-hidden="true" />
          {feature} needs Keres Plus or Pro
        </span>
      }
      footer={
        <div className="flex gap-2">
          <Button variant="ghost" size="sm" onClick={close}>
            Not now
          </Button>
          {needSignIn ? null : (
            <Button
              size="sm"
              disabled={checkingOut || backendDown}
              title={
                backendDown
                  ? "Upgrade needs the account server — it looks unreachable right now."
                  : undefined
              }
              onClick={() => {
                setCheckingOut(true);
                void checkout().finally(() => setCheckingOut(false));
              }}
              data-testid="upgrade-checkout"
            >
              {checkingOut ? "Opening…" : `Upgrade to Plus · ${PLUS_PRICE}`}
            </Button>
          )}
        </div>
      }
    >
      <div className="space-y-3" data-testid="upgrade-modal">
        <p className="text-sm text-text">
          {feature} is part of Keres Plus and Pro. Everything else — browsing, automation, agents,
          tasks, schedules — stays free forever.
        </p>
        {needSignIn ? (
          <div
            className="space-y-2 rounded-lg border border-line bg-surface2 p-3"
            data-testid="upgrade-signin-first"
          >
            <p className="text-xs text-muted">
              You&apos;re signed out — Pro lives on your Keres account. Create it with one email
              link, then upgrade right here.
            </p>
            {!pendingLink ? (
              <form
                className="flex flex-wrap items-center gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  void handleSendLink();
                }}
              >
                <Field label="Email address" htmlFor="upgrade-email">
                  <Input
                    id="upgrade-email"
                    type="email"
                    autoComplete="email"
                    value={email}
                    onChange={(event) => setEmail(event.target.value)}
                    placeholder="you@example.com"
                    data-testid="upgrade-email-input"
                  />
                </Field>
                <Button
                  type="submit"
                  size="sm"
                  disabled={signingIn || email.trim() === ""}
                  data-testid="upgrade-signin"
                >
                  {signingIn ? "Sending…" : "Email me a sign-in link"}
                </Button>
              </form>
            ) : (
              <div className="space-y-2">
                <p className="text-xs text-success-strong dark:text-success">
                  Sign-in email sent — open the link in it, then come back here.
                </p>
                <p className="break-all text-xs text-faint">{pendingLink.url}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <Button size="sm" variant="secondary" onClick={() => void openPendingLink()}>
                    Open sign-in page
                  </Button>
                  <Button size="sm" variant="secondary" onClick={() => void copyPendingLink()}>
                    {copiedLink ? "Copied" : "Copy link"}
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={checkingSignIn}
                    onClick={() => void handleCheckAgain()}
                  >
                    {checkingSignIn ? "Checking…" : "I've signed in — continue"}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={cancelSignIn}>
                    Cancel
                  </Button>
                </div>
              </div>
            )}
          </div>
        ) : null}
        <ul className="space-y-1.5">
          {PLUS_FEATURES.map((name) => (
            <li key={name} className="flex items-center gap-2 text-xs text-muted">
              <Crown size={11} aria-hidden="true" className="shrink-0 text-brand-500" />
              {name}
            </li>
          ))}
        </ul>
        {checkoutUrl ? (
          <div className="space-y-1.5 rounded border border-line p-2">
            <p className="text-xs text-muted">
              Your Plus checkout is ready — finish paying there, then Plus unlocks by itself.
            </p>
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
      </div>
    </Modal>
  );
}
