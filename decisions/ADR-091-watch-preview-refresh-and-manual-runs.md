# ADR-091 — Watch Preview, Refresh-And-Diff, and Manual Runs

Status: Accepted
Date: December 2026
Stage: Live watch reliability + normal-user UX

## Context

ADR-088 defined live watches as workflow triggers. Real use exposed four gaps:

- Area selection launched a temporary browser and closed it after reading the
  page, so users lost the page they were configuring.
- Non-SPA pages changed only after a reload, but a reload re-baselined the
  supervisor and discarded the new item.
- Manual **Run now** on a watched task failed on a dynamic item click because no
  watch event existed to provide `event_key`.
- The normal UI exposed the whole page structure instead of a short list of
  meaningful areas.

## Decision

- **One preview session.** Outline, pick, arm, and recording reuse one live
  browser/page. A preview is released explicitly only when setup is cancelled
  and the browser is not already in use.
- **Area first.** Normal users see a small set of suggested areas and a real
  page overlay. Repeated-item detection supplies `itemSelector` and the key
  attribute. Raw page structure stays behind Developer Mode.
- **Refresh and diff.** Watches may reload every 1/5/15/30 minutes. Before a
  reload the runtime retains a bounded item snapshot; after the page settles it
  emits only real additions/removals/text changes, then re-baselines. The first
  arm never emits existing items. `watch_check_now` forces one cycle.
- **Captured values.** A watch may read up to eight fields inside each new item;
  playback exposes `{{item_<name>}}`, `{{event_time}}`, and the existing event
  variables to alerts and later steps.
- **Manual preview.** Manual runs seed `event_manual=1`. Dynamic targets then
  use the first visible current item, and the watch is paused/resumed around the
  manual attempt. A manual run never consumes a watch event.
- **Actionable setup.** The capture pill opens a watch-setup dialog that does
  not ask for the known browser/page again. It supports custom messages,
  event-token insertion, optional CSV append, and a record path.

## Consequences

- Users can configure and test a watch without the browser disappearing.
- Server-rendered pages and classic forums work without a custom adapter.
- Watch tasks are independently runnable and keep their live trigger intact.
- The runtime owns the snapshot/diff logic, so no page text or item keys are
  written into ordinary web storage.
- Additive schema changes (`fields`, `itemCount`, `lastCheckAtMs`) keep older
  watch tasks and events readable.
