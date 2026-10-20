import { create } from "zustand";

const STORAGE_KEY = "keres-tour";

interface PersistedTourState {
  completed: Record<string, true>;
  offerDismissed: boolean;
}

function loadPersisted(): PersistedTourState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PersistedTourState>;
      return {
        completed: parsed.completed ?? {},
        offerDismissed: parsed.offerDismissed ?? false,
      };
    }
  } catch {
    /* fresh start on corrupt state */
  }
  return { completed: {}, offerDismissed: false };
}

function persist(state: PersistedTourState) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    /* private mode etc. — the tour still works for the session */
  }
}

interface TourStore {
  activeTourId: string | null;
  stepIndex: number;
  completed: Record<string, true>;
  offerDismissed: boolean;

  start: (tourId: string) => void;
  next: () => void;
  back: () => void;
  /** Skip or finish: the offer has done its job, never nag again. */
  finish: () => void;
  dismissOffer: () => void;
}

export const useTourStore = create<TourStore>((set, get) => {
  const initial =
    typeof window !== "undefined" ? loadPersisted() : { completed: {}, offerDismissed: false };
  return {
    activeTourId: null,
    stepIndex: 0,
    completed: initial.completed,
    offerDismissed: initial.offerDismissed,

    start: (tourId) => set({ activeTourId: tourId, stepIndex: 0 }),

    next: () => {
      const { activeTourId, stepIndex } = get();
      if (!activeTourId) return;
      // The overlay advances past the last step through finish(); a stray
      // next() never leaks past the end.
      set({ stepIndex: stepIndex + 1 });
    },

    back: () => {
      const { stepIndex } = get();
      if (stepIndex > 0) set({ stepIndex: stepIndex - 1 });
    },

    finish: () => {
      const { activeTourId, completed } = get();
      const nextCompleted = activeTourId
        ? { ...completed, [activeTourId]: true as const }
        : completed;
      persist({ completed: nextCompleted, offerDismissed: true });
      set({ activeTourId: null, stepIndex: 0, completed: nextCompleted, offerDismissed: true });
    },

    dismissOffer: () => {
      const { completed } = get();
      persist({ completed, offerDismissed: true });
      set({ offerDismissed: true });
    },
  };
});

/** Test seam: reset to a fresh session without touching real storage. */
export function resetTourStore(): void {
  useTourStore.setState({ activeTourId: null, stepIndex: 0, completed: {}, offerDismissed: false });
}
