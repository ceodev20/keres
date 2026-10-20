import { useCallback, useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { ArrowLeft, ArrowRight, X } from "lucide-react";

import { getTour } from "../tour/tours";
import { useTourStore } from "../tour/tourStore";
import { Button } from "./ui";

const TOOLTIP_WIDTH = 320;
const RING_PAD = 8;

/**
 * Spotlight tour overlay. Points at the real UI, performs zero actions:
 * steps navigate and highlight, the user does everything else.
 *
 * Friction rules enforced here: Esc/Skip always exits; a missing target
 * degrades to a centered card (never a hang); the dim layer never blocks
 * pointer input (the tour guides, it does not trap); positions recompute
 * on scroll, resize, and late-loading content.
 */
export function TourOverlay() {
  const activeTourId = useTourStore((state) => state.activeTourId);
  const stepIndex = useTourStore((state) => state.stepIndex);
  const next = useTourStore((state) => state.next);
  const back = useTourStore((state) => state.back);
  const finish = useTourStore((state) => state.finish);
  const navigate = useNavigate();
  const location = useLocation();
  const [ring, setRing] = useState<{
    top: number;
    left: number;
    width: number;
    height: number;
  } | null>(null);

  const tour = getTour(activeTourId);
  const step = tour?.steps[stepIndex] ?? null;
  const last = tour !== null && stepIndex >= tour.steps.length - 1;

  const locate = useCallback(() => {
    if (!step?.target) {
      setRing(null);
      return;
    }
    const element = document.querySelector(`[data-testid="${step.target}"]`);
    if (!element) {
      setRing(null);
      return;
    }
    // scrollIntoView is optional-chained: jsdom (tests) and some
    // embedders do not implement it, and locating must never throw.
    element.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
    const rect = element.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) {
      setRing(null);
      return;
    }
    setRing({ top: rect.top, left: rect.left, width: rect.width, height: rect.height });
  }, [step]);

  // A stray stepIndex past the end can only come from a bug — end the tour
  // instead of rendering nothing over a dimmed app.
  useEffect(() => {
    if (tour && stepIndex >= tour.steps.length) finish();
  }, [tour, stepIndex, finish]);

  // Steps own their route: arriving navigates (cheap, no-op when there).
  useEffect(() => {
    if (step?.route && location.pathname !== step.route) navigate(step.route);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [step?.route, stepIndex]);

  // Locate now, then keep polling briefly: tour targets often render after
  // their page's async loads. Missing targets settle to null (centered
  // card) instead of hanging.
  useEffect(() => {
    locate();
    let attempts = 0;
    const timer = window.setInterval(() => {
      attempts += 1;
      locate();
      if (attempts >= 12) window.clearInterval(timer);
    }, 250);
    return () => window.clearInterval(timer);
  }, [locate, stepIndex, location.pathname]);

  // Follow scroll + resize + reflow so the ring never drifts off target.
  useEffect(() => {
    let frame = 0;
    const update = () => {
      window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(locate);
    };
    window.addEventListener("scroll", update, { passive: true, capture: true });
    window.addEventListener("resize", update);
    return () => {
      window.cancelAnimationFrame(frame);
      window.removeEventListener("scroll", update, { capture: true });
      window.removeEventListener("resize", update);
    };
  }, [locate]);

  useEffect(() => {
    if (!tour) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") finish();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [tour, finish]);

  if (!tour || !step) return null;

  // Below the target when it fits, above it when that fits, otherwise a
  // centered bottom card over the dim (never clipped, never off-screen).
  const left = ring
    ? Math.max(16, Math.min(ring.left, window.innerWidth - TOOLTIP_WIDTH - 16))
    : undefined;
  const tooltipStyle: React.CSSProperties =
    ring && ring.top + ring.height + 300 < window.innerHeight
      ? {
          position: "fixed",
          width: TOOLTIP_WIDTH,
          maxWidth: "calc(100vw - 32px)",
          left,
          top: ring.top + ring.height + 12,
        }
      : ring && ring.top > 300
        ? {
            position: "fixed",
            width: TOOLTIP_WIDTH,
            maxWidth: "calc(100vw - 32px)",
            left,
            bottom: window.innerHeight - ring.top + 12,
          }
        : {
            position: "fixed",
            width: TOOLTIP_WIDTH,
            maxWidth: "calc(100vw - 32px)",
            left: "50%",
            bottom: 32,
            transform: "translateX(-50%)",
          };

  return (
    <div data-testid="tour-overlay" className="fixed inset-0 z-[90]">
      {/* Dim: pointer-events-none — the tour guides, never traps. */}
      <div aria-hidden="true" className="pointer-events-none absolute inset-0 bg-black/45" />
      {ring ? (
        <div
          aria-hidden="true"
          data-testid="tour-ring"
          className="pointer-events-none absolute rounded-2xl shadow-[0_0_0_3px_var(--color-brand-500),0_0_32px_var(--color-brand-500)] transition-all duration-200"
          style={{
            top: ring.top - RING_PAD,
            left: ring.left - RING_PAD,
            width: ring.width + RING_PAD * 2,
            height: ring.height + RING_PAD * 2,
          }}
        />
      ) : null}
      <div
        role="dialog"
        aria-label={step.headline}
        className="rounded-2xl border border-line bg-surface p-4 shadow-2xl"
        style={tooltipStyle}
      >
        <div className="flex items-start justify-between gap-2">
          <p className="text-xs font-semibold tracking-wide text-faint uppercase">
            {tour.title} · {stepIndex + 1} / {tour.steps.length}
          </p>
          <button
            type="button"
            onClick={() => finish()}
            aria-label="Skip tour"
            data-testid="tour-skip"
            className="rounded-lg p-1 text-faint hover:bg-surface2 hover:text-text"
          >
            <X size={14} />
          </button>
        </div>
        <p className="mt-1 text-sm font-semibold text-text">{step.headline}</p>
        <p className="mt-1 text-sm leading-relaxed text-muted">{step.body}</p>
        <div className="mt-3 flex items-center gap-2">
          {stepIndex > 0 ? (
            <Button size="sm" variant="ghost" onClick={() => back()} data-testid="tour-back">
              <ArrowLeft size={12} aria-hidden="true" /> Back
            </Button>
          ) : null}
          <Button
            size="sm"
            variant="primary"
            onClick={() => (last ? finish() : next())}
            data-testid="tour-next"
            className="ml-auto"
          >
            {last ? (step.nextLabel ?? "Finish") : (step.nextLabel ?? "Next")}
            {last ? null : <ArrowRight size={12} aria-hidden="true" />}
          </Button>
        </div>
      </div>
    </div>
  );
}
