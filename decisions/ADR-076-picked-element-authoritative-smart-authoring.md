# ADR-076: Picked Element Is Authoritative for Smart Authoring

**Status:** Accepted, implemented  
**Date:** November 2026  
**Related:** ADR-043/049 (Rhai proof), ADR-073 (unified authoring),
ADR-074 (canonical workflows), ADR-075 (live authoring + capture)

## Context

A user picks one element, asks “give me the text of this”, and expects exactly
that element’s text. The composer instead fell back to a page-blind AI judgment
and returned unrelated page text (`Nairaland Forum`) or whole-page content.
This happened because Smart generation returned no verified source, and
`authorStep` silently called `aiRun` without the target snapshot. Provider
rate limits made the silent fallback more frequent.

A picked element is not a hint. It is the user’s exact scope.

## Decisions

1. **Target requests never silently fall back to page-blind AI.**
   - If the target can be proved, the composer returns a verified Smart step.
   - If it cannot, the composer shows the real failure. It does not replace the
     target with an unrelated judgment.

2. **Deterministic target recipes precede model generation.**
   - Simple intents map to browser primitives:
     - text → `browser_get_text(selector)`
     - HTML → `browser_get_html(selector)`
     - attribute / href → `browser_get_attr(selector, name)`
     - click → `browser_click(selector)`
     - wait → `browser_wait_selector(selector, timeout)`
     - visibility → `browser_is_visible(selector)`
   - Recipes are proved live and replay with zero model calls.
   - Text results must match the picked element snapshot; a whole-page answer is
     rejected.

3. **Selector-only targets are hydrated.**
   - When a composer sends only a selector, the runtime reads that element’s
     text, outerHTML, and page URL from the attached browser before authoring.
   - App picks and in-page picks therefore share one evidence shape.

4. **The composer shows the target it used.**
   - The preview includes the selector and picked text.
   - AI judgment is labeled as “calls the model on every run”, never presented
     as Smart.

5. **The in-page composer can pick.**
   - Capture script v3 adds `Pick element`; it queues `pick_element`.
   - `HumanRecorder` runs the shared picker and returns the full snapshot to the
     panel.
   - `targetSnapshot` travels with Generate/Refine; the legacy `add_step` path
     no longer opens the app modal.

## Consequences

- Simple picked-element text/action steps work without any AI provider and stay
  deterministic at replay.
- Complex judgment requests still use the model, but no longer masquerade as a
  verified picked-element result.
- Fill/type-with-values and multi-page flows remain model-authored until a
  deterministic parser is designed.
- Capture script version 3 replaces old pill overlays on the next injection.

## Non-goals

- Removing AI judgment for tasks that genuinely need reasoning.
- Letting Rhai read secrets or bypass browser permissions.
- Treating an element whose text cannot be read as a successful step.
