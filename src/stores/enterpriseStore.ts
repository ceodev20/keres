import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { getEnterpriseStatus, queryAuditLog } from "../services/enterprise";
import type { AuditPage, AuditQuery, EnterpriseStatus } from "../types";

interface EnterpriseStore {
  status: EnterpriseStatus | null;
  loading: boolean;
  error: string | null;
  audit: AuditPage | null;
  auditLoading: boolean;
  auditError: string | null;
  loadStatus: () => Promise<void>;
  queryAudit: (query?: AuditQuery) => Promise<void>;
  clearErrors: () => void;
}

export const useEnterpriseStore = create<EnterpriseStore>((set) => ({
  status: null,
  loading: false,
  error: null,
  audit: null,
  auditLoading: false,
  auditError: null,

  loadStatus: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getEnterpriseStatus();
      set({ status, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  queryAudit: async (query) => {
    set({ auditLoading: true, auditError: null });
    try {
      const page = await queryAuditLog(query);
      set({ audit: page, auditLoading: false });
    } catch (cause) {
      set({ auditError: toKeresError(cause).message, auditLoading: false });
    }
  },

  clearErrors: () => set({ error: null, auditError: null }),
}));
