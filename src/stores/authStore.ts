import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { requestSettingsRefresh } from "../lib/settingsRefresh";
import * as api from "../services/auth";
import { copyText, tryOpenExternalUrl } from "../services/opener";
import type {
  AuthDevice,
  AuthStatus,
  BackendInfo,
  DisconnectAllReport,
  EntitlementInfo,
  SignInLink,
} from "../types";

interface AuthStore {
  status: AuthStatus | null;
  devices: AuthDevice[];
  entitlement: EntitlementInfo | null;
  /** Account-server selection (Settings → Advanced). Null until loaded. */
  backend: BackendInfo | null;
  /** Pending browser sign-in handoff (link opened, completion polling). */
  pendingLink: SignInLink | null;
  polling: boolean;
  /** Last Pro checkout URL (kept so a blocked auto-open is never a dead end). */
  checkoutUrl: string | null;
  loading: boolean;
  busy: boolean;
  error: string | null;
  linkNotice: string | null;
  copiedLink: boolean;

  load: () => Promise<void>;
  signIn: (email?: string | null) => Promise<boolean>;
  /** One poll tick. Returns true once the account is active. */
  pollOnce: () => Promise<boolean>;
  cancelSignIn: () => void;
  signOut: () => Promise<boolean>;
  /** Disconnect-everything wipe (best-effort sweep, see services/auth). */
  disconnectAll: () => Promise<DisconnectAllReport | null>;
  loadDevices: () => Promise<void>;
  /** Pulls the authoritative registry (standing/pending rows) and merges. */
  refreshDevices: () => Promise<void>;
  revokeDevice: (deviceId: string) => Promise<boolean>;
  /** Owner approval: approves (or denies) a pending device from this machine. */
  approveDevice: (deviceId: string, approved: boolean) => Promise<boolean>;
  refreshEntitlements: () => Promise<boolean>;
  /** Background revalidation: silent, never nags, keeps the session alive. */
  refreshEntitlementsQuiet: () => Promise<boolean>;
  openPendingLink: () => Promise<boolean>;
  copyPendingLink: () => Promise<boolean>;
  clearError: () => void;
  loadBackend: () => Promise<void>;
  /** Switches the account server (null/blank = local-only). */
  setBackend: (url: string | null) => Promise<boolean>;
  /** This machine's anonymous install identity (ADR-042). Null until loaded. */
  telemetry: { installId: string; lastBeatMs: number } | null;
  loadTelemetry: () => Promise<void>;
  /** Opens a Pro checkout for the signed-in account. */
  checkout: () => Promise<boolean>;
  openCheckoutLink: () => Promise<boolean>;
  copyCheckoutLink: () => Promise<boolean>;
}

export const useAuthStore = create<AuthStore>((set, get) => ({
  status: null,
  devices: [],
  entitlement: null,
  backend: null,
  pendingLink: null,
  polling: false,
  checkoutUrl: null,
  loading: false,
  busy: false,
  error: null,
  linkNotice: null,
  copiedLink: false,
  telemetry: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await api.authStatus();
      set({ status, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  signIn: async (email) => {
    set({ busy: true, error: null, linkNotice: null, copiedLink: false });
    try {
      const link = await api.authSignIn(email ?? null);
      // The email carries the sign-in: the app stays put and polls. No
      // browser opens automatically — the portal link stays visible and
      // copyable below in case the email goes astray.
      set({ pendingLink: link, polling: true, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  pollOnce: async () => {
    const { pendingLink } = get();
    if (!pendingLink) return false;
    try {
      const done = await api.authPoll(pendingLink.linkId);
      if (done) {
        const [status, devices] = await Promise.all([api.authStatus(), api.authDevices()]);
        set({ status, devices, pendingLink: null, polling: false });
        requestSettingsRefresh();
        return true;
      }
      return false;
    } catch (cause) {
      // Expiry/rejection ends the flow with the reason; still-waiting is Ok(false), not an error.
      set({
        error: toKeresError(cause).message,
        pendingLink: null,
        polling: false,
      });
      return false;
    }
  },

  cancelSignIn: () => set({ pendingLink: null, polling: false, linkNotice: null }),

  signOut: async () => {
    set({ busy: true, error: null });
    try {
      await api.authSignOut();
      const status = await api.authStatus();
      set({
        status,
        devices: [],
        entitlement: null,
        busy: false,
        checkoutUrl: null,
        linkNotice: null,
        copiedLink: false,
      });
      requestSettingsRefresh();
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  disconnectAll: async () => {
    set({ busy: true, error: null });
    try {
      const report = await api.authDisconnectAll();
      const status = await api.authStatus();
      set({
        status,
        devices: [],
        entitlement: null,
        busy: false,
        checkoutUrl: null,
        linkNotice: null,
        copiedLink: false,
      });
      return report;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return null;
    }
  },

  loadDevices: async () => {
    try {
      const devices = await api.authDevices();
      set({ devices });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  refreshDevices: async () => {
    try {
      const [devices, status] = await Promise.all([api.authDevicesRefresh(), api.authStatus()]);
      set({ devices, status });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  revokeDevice: async (deviceId) => {
    set({ busy: true, error: null });
    try {
      await api.authRevokeDevice(deviceId);
      const [status, devices] = await Promise.all([api.authStatus(), api.authDevices()]);
      set({ status, devices, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  approveDevice: async (deviceId, approved) => {
    set({ busy: true, error: null });
    try {
      await api.authApproveDevice(deviceId, approved);
      const [status, devices] = await Promise.all([api.authStatus(), api.authDevices()]);
      set({ status, devices, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  refreshEntitlements: async () => {
    set({ busy: true, error: null });
    try {
      // Paid restore first: a completed purchase heals the owner-approval
      // dead end (pending device, Pro account, zero active devices) before
      // the entitlement snapshot is read — so Refresh actually resolves
      // instead of re-showing the same notice. Explicit verdicts (NOT_PRO,
      // NEEDS_APPROVAL) ride inside the outcome; only transport failures
      // reject, and those fail soft here — the snapshot read below still
      // runs so offline Refresh degrades to "unchanged", never to an error
      // wall. Signed-out: nothing to claim, skip straight to the snapshot.
      if (get().status?.signedIn) {
        try {
          await api.authClaimPurchase();
        } catch {
          // Offline or backend hiccup — snapshot read still runs below.
        }
      }
      const [entitlement, status] = await Promise.all([api.authEntitlements(), api.authStatus()]);
      set({ entitlement, status, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  /**
   * Background revalidation. Never busy, never an error banner: this runs
   * on every app start, and a machine that is offline must not be nagged
   * about it. The cached entitlement stays until a refresh actually
   * succeeds — and a successful refresh is what keeps the session window
   * rolling, so an active user is never asked to sign in again.
   */
  refreshEntitlementsQuiet: async () => {
    try {
      const [entitlement, status] = await Promise.all([api.authEntitlements(), api.authStatus()]);
      set({ entitlement, status });
      return true;
    } catch {
      // Offline or backend hiccup — keep the cached snapshot, say nothing.
      return false;
    }
  },

  openPendingLink: async () => {
    const { pendingLink } = get();
    if (!pendingLink) return false;
    const result = await tryOpenExternalUrl(pendingLink.url);
    if (!result.ok) {
      set({
        linkNotice: `Couldn't open the page automatically (${result.error ?? "blocked"}). Open the link below manually instead.`,
      });
    }
    return result.ok;
  },

  copyPendingLink: async () => {
    const { pendingLink } = get();
    if (!pendingLink) return false;
    const ok = await copyText(pendingLink.url);
    set({ copiedLink: ok });
    return ok;
  },

  clearError: () => set({ error: null }),

  loadBackend: async () => {
    try {
      const backend = await api.authBackend();
      set({ backend });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  loadTelemetry: async () => {
    try {
      const telemetry = await api.authTelemetry();
      set({ telemetry });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  setBackend: async (url) => {
    set({ busy: true, error: null });
    try {
      const backend = await api.authSetBackend(url);
      // A server switch drops pending sign-ins backend-side; mirror that up
      // front so the UI can't poll a link the new server never issued.
      set({ backend, pendingLink: null, polling: false, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  checkout: async () => {
    try {
      const { url } = await api.authCheckout();
      // Kept visible: if the browser won't open automatically, the checkout
      // link stays on screen with a copy button instead of vanishing.
      set({ checkoutUrl: url, linkNotice: null, copiedLink: false });
      const result = await tryOpenExternalUrl(url);
      if (!result.ok) {
        set({
          linkNotice: `Couldn't open the checkout automatically (${result.error ?? "blocked"}). Use the link below instead.`,
        });
      }
      return result.ok;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  openCheckoutLink: async () => {
    const { checkoutUrl } = get();
    if (!checkoutUrl) return false;
    const result = await tryOpenExternalUrl(checkoutUrl);
    if (!result.ok) {
      set({
        linkNotice: `Couldn't open the checkout automatically (${result.error ?? "blocked"}). Copy the link below into your browser instead.`,
      });
    }
    return result.ok;
  },

  copyCheckoutLink: async () => {
    const { checkoutUrl } = get();
    if (!checkoutUrl) return false;
    const ok = await copyText(checkoutUrl);
    set({ copiedLink: ok });
    return ok;
  },
}));

/** Test seam: reset transient state between suites. */
export function resetAuthStore(): void {
  useAuthStore.setState({
    status: null,
    devices: [],
    entitlement: null,
    backend: null,
    pendingLink: null,
    polling: false,
    checkoutUrl: null,
    loading: false,
    busy: false,
    error: null,
    linkNotice: null,
    copiedLink: false,
    telemetry: null,
  });
}
