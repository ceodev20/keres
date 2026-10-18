/**
 * Guided tours: spotlight walkthroughs of the real UI. Rules that keep a
 * tour from becoming friction (non-negotiable):
 *
 * - Never starts by itself — the user presses Start (Home offer, Guide).
 * - Never creates, modifies, launches, or deletes anything. Steps point at
 *   controls or explain; the tour performs zero actions.
 * - Never traps: Skip and Esc work on every step, one click/keypress.
 * - Never breaks on missing targets: an absent element degrades to a
 *   centered card instead of crashing or hanging.
 * - Short: the flagship tour is 5 steps, ~2 minutes.
 */

export interface TourStep {
  /** Stable id for tests and analytics. */
  id: string;
  headline: string;
  body: string;
  /** Route activated when the step shows (no-op when already there). */
  route?: string;
  /** data-testid to spotlight. Absent/unfound = centered card. */
  target?: string;
  /** Next-button label (default "Next", last step "Finish"). */
  nextLabel?: string;
}

export interface Tour {
  id: string;
  title: string;
  steps: TourStep[];
}

export const FIRST_WORKFLOW_TOUR_ID = "first-workflow";

export const TOURS: Tour[] = [
  {
    id: FIRST_WORKFLOW_TOUR_ID,
    title: "Your first workflow",
    steps: [
      {
        id: "welcome",
        headline: "See how Keres works in 2 minutes",
        body: "We will walk the core loop: a separate browser, one recording, replays, schedules. This tour changes nothing — look around freely, skip any time.",
        route: "/",
        nextLabel: "Start",
      },
      {
        id: "profiles",
        headline: "Every job gets its own browser",
        body: "Profiles are isolated browsers with their own logins and storage. This button creates one — up to 3 free. No need to press it now; noticing it is the whole step.",
        route: "/profiles",
        target: "open-wizard",
      },
      {
        id: "new-task",
        headline: "Captures become tasks here",
        body: "The Recordings tab holds raw captures of things you did once. New task turns one into a named, runnable unit — right now, or on a schedule.",
        route: "/agents",
        target: "new-task-link",
      },
      {
        id: "tabs",
        headline: "Three tabs, one word each",
        body: "Tasks do the work. Schedules run them alone. Recordings are the raw material. Replays marked Run free cost nothing — no AI, no catch.",
        route: "/agents",
        target: "workflows-tabs",
      },
      {
        id: "finish",
        headline: "That is the loop",
        body: "Profile, record, replay, schedule. The Guide on this page explains everything else with pictures — AI providers, integrations, backup sync, and Pro.",
        route: "/guide",
        nextLabel: "Finish",
      },
    ],
  },
];

export function getTour(id: string | null): Tour | null {
  if (!id) return null;
  return TOURS.find((tour) => tour.id === id) ?? null;
}
