import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/integrations";
import type {
  AuthConfig,
  ConnectedAccount,
  ExecuteToolResult,
  IntegrationsStatus,
  IntegrationTool,
  LinkSession,
  ServiceLink,
  ToolkitInfo,
} from "../types";

interface IntegrationStore {
  status: IntegrationsStatus | null;
  accounts: ConnectedAccount[];
  toolkits: ToolkitInfo[];
  tools: IntegrationTool[];
  toolsFor: string | null;
  authConfigs: AuthConfig[];
  authConfigsFor: string | null;
  loading: boolean;
  busy: boolean;
  error: string | null;
  /** Non-blocking save-time hint (e.g. limited/scoped key). Cleared on next save, test, or disconnect. */
  keyNotice: string | null;
  lastTest: number | null;

  load: () => Promise<void>;
  loadToolkits: () => Promise<void>;
  loadCatalog: (toolkit?: string | null) => Promise<void>;
  loadAuthConfigs: (toolkit?: string | null) => Promise<void>;
  setKey: (apiKey: string) => Promise<boolean>;
  clearKey: () => Promise<boolean>;
  test: () => Promise<boolean>;
  connect: (authConfigId: string) => Promise<LinkSession | null>;
  connectService: (toolkit: string) => Promise<ServiceLink | null>;
  disconnect: (accountId: string) => Promise<boolean>;
  setEnabled: (accountId: string, enabled: boolean) => Promise<boolean>;
  executeTool: (
    toolSlug: string,
    args: Record<string, unknown>,
    connectedAccountId?: string | null,
  ) => Promise<ExecuteToolResult | null>;
  clearError: () => void;
}

export const useIntegrationStore = create<IntegrationStore>((set) => ({
  status: null,
  accounts: [],
  toolkits: [],
  tools: [],
  toolsFor: null,
  authConfigs: [],
  authConfigsFor: null,
  loading: false,
  busy: false,
  error: null,
  keyNotice: null,
  lastTest: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      // Status first and kept: it already names the problem via health
      // (e.g. auth_required + saved-key length) even when the account list
      // itself fails. Reads never leave the user with a bare spinner.
      const status = await api.integrationsStatus();
      set({ status });
      try {
        const accounts = await api.listAccounts();
        set({ accounts, loading: false });
      } catch (cause) {
        set({ error: toKeresError(cause).message, loading: false });
      }
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  loadToolkits: async () => {
    // Silent background load for the service picker (no busy spinner —
    // the picker shows "loading…" inline until the catalog arrives).
    try {
      const toolkits = await api.listToolkits();
      set({ toolkits });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  loadCatalog: async (toolkit) => {
    set({ busy: true, error: null });
    try {
      const [toolkits, tools] = await Promise.all([
        api.listToolkits(),
        api.listIntegrationTools(toolkit ?? null, 100),
      ]);
      set({ toolkits, tools, toolsFor: toolkit ?? null, busy: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
    }
  },

  setKey: async (apiKey) => {
    set({ busy: true, error: null, keyNotice: null });
    try {
      await api.setIntegrationsKey(apiKey);
      const [status, accounts] = await Promise.all([api.integrationsStatus(), api.listAccounts()]);
      // Save-time scope probe: a key that reads fine but may not set up
      // new service sign-ins (scoped keys) surfaces now, at the fix, rather
      // than as a confusing failure at first connect. Only an explicit
      // permission refusal counts — any other hiccup stays silent.
      let keyNotice: string | null = null;
      try {
        await api.listAuthConfigs(null);
      } catch (probe) {
        if (toKeresError(probe).code === "CONNECTOR_PERMISSION_DENIED") {
          keyNotice =
            "Key saved, but it looks limited — it can read, yet may not set up new service sign-ins. For full access, use the default project key rather than a scoped one.";
        }
      }
      set({ status, accounts, keyNotice, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  clearKey: async () => {
    set({ busy: true, error: null, keyNotice: null });
    try {
      await api.clearIntegrationsKey();
      set({ status: null, accounts: [], toolkits: [], tools: [], busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  test: async () => {
    set({ busy: true, error: null, keyNotice: null });
    try {
      const count = await api.testIntegrations();
      const status = await api.integrationsStatus();
      set({ status, lastTest: count, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  loadAuthConfigs: async (toolkit) => {
    set({ busy: true, error: null });
    try {
      const authConfigs = await api.listAuthConfigs(toolkit ?? null);
      set({ authConfigs, authConfigsFor: toolkit ?? null, busy: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
    }
  },

  connect: async (authConfigId) => {
    set({ busy: true, error: null });
    try {
      const session = await api.connectAccount(authConfigId);
      set({ busy: false });
      return session;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return null;
    }
  },

  connectService: async (toolkit) => {
    set({ busy: true, error: null });
    try {
      const link = await api.connectService(toolkit);
      set({ busy: false });
      return link;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return null;
    }
  },

  disconnect: async (accountId) => {
    set({ busy: true, error: null });
    try {
      await api.disconnectAccount(accountId);
      const [status, accounts] = await Promise.all([api.integrationsStatus(), api.listAccounts()]);
      set({ status, accounts, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  setEnabled: async (accountId, enabled) => {
    set({ busy: true, error: null });
    try {
      await api.setAccountEnabled(accountId, enabled);
      const accounts = await api.listAccounts();
      set({ accounts, busy: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return false;
    }
  },

  executeTool: async (toolSlug, args, connectedAccountId) => {
    set({ busy: true, error: null });
    try {
      const result = await api.executeIntegrationTool(toolSlug, args, connectedAccountId ?? null);
      set({ busy: false });
      return result;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busy: false });
      return null;
    }
  },

  clearError: () => set({ error: null }),
}));

/** Test seam: reset transient state between suites. */
export function resetIntegrationStore(): void {
  useIntegrationStore.setState({
    status: null,
    accounts: [],
    toolkits: [],
    tools: [],
    toolsFor: null,
    authConfigs: [],
    authConfigsFor: null,
    loading: false,
    busy: false,
    error: null,
    keyNotice: null,
    lastTest: null,
  });
}
