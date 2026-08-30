import { create } from "zustand";

interface OverlayState {
  open: boolean;
  profileId: string | null;
  minimized: boolean;
  position: { x: number; y: number };
  openFor: (profileId: string | null) => void;
  close: () => void;
  toggleMinimize: () => void;
  setPosition: (pos: { x: number; y: number }) => void;
}

const STORAGE_KEY = "keres-human-recorder-pos";

function loadPos(): { x: number; y: number } {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) return JSON.parse(raw) as { x: number; y: number };
  } catch {
    // ignore
  }
  // Default: bottom-right area via left/top (approx)
  if (typeof window !== "undefined") {
    return { x: Math.max(24, window.innerWidth - 520), y: Math.max(24, window.innerHeight - 500) };
  }
  return { x: 24, y: 24 };
}

export const useHumanRecorderOverlay = create<OverlayState>((set) => ({
  open: false,
  profileId: null,
  minimized: false,
  position: typeof window !== "undefined" ? loadPos() : { x: 24, y: 24 },
  openFor: (profileId) => set({ open: true, profileId, minimized: false }),
  close: () => set({ open: false, minimized: false }),
  toggleMinimize: () => set((s) => ({ minimized: !s.minimized })),
  setPosition: (pos) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(pos));
    } catch {
      // ignore
    }
    set({ position: pos });
  },
}));
