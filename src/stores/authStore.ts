import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/auth";
import { copyText, tryOpenExternalUrl } from "../services/opener";
import type { AuthDevice, AuthStatus, BackendInfo, EntitlementInfo, SignInLink } from "../types";

interface AuthStore {
  status: AuthStatus | null;
  devices: AuthDevice[];
  entitlement: EntitlementInfo | null;
  /** Account-server selection (Settings → Advanced). Null until loaded. */
  backend: BackendInfo | null;
  /** Pending browser sign-in handoff (link opened, completion polling). */
  pendingLink: SignInLink | null;
  polling: boolean;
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
  loadDevices: () => Promise<void>;
  revokeDevice: (deviceId: string) => Promise<boolean>;
  refreshEntitlements: () => Promise<boolean>;
  openPendingLink: () => Promise<boolean>;
  copyPendingLink: () => Promise<boolean>;
  clearError: () => void;
  loadBackend: () => Promise<void>;
  /** Switches the account server (null/blank = local-only). */
  setBackend: (url: string | null) => Promise<boolean>;
  /** Opens a Pro checkout for the signed-in account. */
  checkout: () => Promise<boolean>;
}

export const useAuthStore = create<AuthStore>((set, get) => ({
  status: null,
  devices: [],
  entitlement: null,
  backend: null,
  pendingLink: null,
  polling: false,
  loading: false,
  busy: false,
  error: null,
  linkNotice: null,
  copiedLink: false,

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
      set({ pendingLink: link, polling: true, busy: false });
      // Open immediately (same gesture-friendly pattern as Composio links);
      // the URL stays visible + copyable when the open fails.
      const opened = await get().openPendingLink();
      if (!opened) {
        set({
          linkNotice:
            "We couldn't open the sign-in page automatically — open the link below manually, then keep this window open while you finish signing in.",
        });
      }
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
      set({ status, devices: [], entitlement: null, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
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

  refreshEntitlements: async () => {
    set({ busy: true, error: null });
    try {
      const [entitlement, status] = await Promise.all([api.authEntitlements(), api.authStatus()]);
      set({ entitlement, status, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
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
      const result = await tryOpenExternalUrl(url);
      if (!result.ok) {
        set({
          linkNotice: `Couldn't open the checkout automatically (${result.error ?? "blocked"}).`,
        });
      }
      return result.ok;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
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
    loading: false,
    busy: false,
    error: null,
    linkNotice: null,
    copiedLink: false,
  });
}
