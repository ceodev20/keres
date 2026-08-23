import { create } from "zustand";
import { persist } from "zustand/middleware";

export type ThemeChoice = "system" | "light" | "dark";

interface ThemeStore {
  choice: ThemeChoice;
  setChoice: (choice: ThemeChoice) => void;
}

function systemPrefersDark(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches
  );
}

/** Applies the resolved theme to <html> as the `dark` class. */
export function applyTheme(choice: ThemeChoice): void {
  if (typeof document === "undefined") return;
  const dark = choice === "dark" || (choice === "system" && systemPrefersDark());
  document.documentElement.classList.toggle("dark", dark);
}

export const useThemeStore = create<ThemeStore>()(
  persist(
    (set) => ({
      choice: "system",
      setChoice: (choice) => {
        applyTheme(choice);
        set({ choice });
      },
    }),
    {
      name: "keres.theme",
      partialize: (state) => ({ choice: state.choice }),
      onRehydrateStorage: () => (state) => {
        if (state) applyTheme(state.choice);
      },
    },
  ),
);

/** Resolves what the current choice means for rendering. */
export function resolveIsDark(choice: ThemeChoice): boolean {
  return choice === "dark" || (choice === "system" && systemPrefersDark());
}

let mediaListenerAttached = false;

/** Follows OS theme changes while in system mode. Attached once per session. */
export function initThemeFollow(): void {
  if (mediaListenerAttached || typeof window === "undefined") return;
  if (typeof window.matchMedia !== "function") return;
  mediaListenerAttached = true;
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const handler = () => {
    if (useThemeStore.getState().choice === "system") {
      applyTheme("system");
    }
  };
  if (typeof media.addEventListener === "function") {
    media.addEventListener("change", handler);
  } else if (typeof media.addListener === "function") {
    media.addListener(handler);
  }
}

/** Applies the persisted choice immediately at startup, before React mounts.
 * Reads the zustand-persist record directly so there is no hydration flash. */
export function bootstrapTheme(): void {
  if (typeof window === "undefined") return;
  let choice: ThemeChoice = "system";
  try {
    const raw = window.localStorage.getItem("keres.theme");
    if (raw) {
      const parsed = JSON.parse(raw) as { state?: { choice?: unknown } } | null;
      const stored = parsed?.state?.choice;
      if (stored === "light" || stored === "dark" || stored === "system") {
        choice = stored;
      }
    }
  } catch {
    // Corrupt storage falls through to the default.
  }
  applyTheme(choice);
}
