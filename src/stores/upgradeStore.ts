import { create } from "zustand";

interface UpgradeStore {
  /** Plain-language feature the user tried to use, or null when closed. */
  feature: string | null;
  open: (feature: string) => void;
  close: () => void;
}

/**
 * The single upgrade moment (ADR-038 D4): every Pro gate in the app opens
 * this instead of executing. One modal, one funnel — no bespoke paywalls.
 */
export const useUpgradeStore = create<UpgradeStore>((set) => ({
  feature: null,
  open: (feature) => set({ feature }),
  close: () => set({ feature: null }),
}));

export function resetUpgradeStore() {
  useUpgradeStore.setState({ feature: null });
}
