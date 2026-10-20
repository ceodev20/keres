import { Compass, X } from "lucide-react";

import { FIRST_WORKFLOW_TOUR_ID } from "../tour/tours";
import { useTourStore } from "../tour/tourStore";
import { Button, Card, CardBody } from "./ui";

/**
 * First-run tour offer on Home. Shows once: never for users who finished
 * (or skipped) the tour, never again after Dismiss. Starting changes
 * nothing — the tour only points and explains.
 */
export function TourOffer() {
  const completed = useTourStore((state) => state.completed);
  const offerDismissed = useTourStore((state) => state.offerDismissed);
  const start = useTourStore((state) => state.start);
  const dismissOffer = useTourStore((state) => state.dismissOffer);

  if (completed[FIRST_WORKFLOW_TOUR_ID] || offerDismissed) return null;

  return (
    <Card data-testid="tour-offer">
      <CardBody className="flex flex-wrap items-center gap-3">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-gradient text-white">
          <Compass size={16} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-medium text-text">New to Keres? Take the 2-minute tour</p>
          <p className="mt-0.5 text-xs text-muted">
            Separate browser, record once, replay and schedule. Nothing changes while you look.
          </p>
        </div>
        <Button
          size="sm"
          variant="primary"
          onClick={() => start(FIRST_WORKFLOW_TOUR_ID)}
          data-testid="tour-offer-start"
        >
          Start tour
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => dismissOffer()}
          data-testid="tour-offer-dismiss"
        >
          Not now
        </Button>
        <button
          type="button"
          onClick={() => dismissOffer()}
          aria-label="Dismiss tour offer"
          className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-text"
        >
          <X size={14} />
        </button>
      </CardBody>
    </Card>
  );
}
