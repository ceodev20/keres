# ADR-088 — Event-Driven Watch Triggers

Status: Accepted
Date: December 2026
Stage: Live watch (desktop-local V1)

## Context

Keres workflows replay recorded browser actions deterministically, and the task
system already owns manual runs, schedules, retries, permission checks, and
delivery. There was no way to start a workflow when the browser itself changed:
a new chat, a new table row, a changed status, or a popup.

Adding a second "watcher workflow" type would duplicate authoring, playback,
permissions, and delivery. Keres must keep one workflow model.

## Decision

A live watch is a **trigger on an existing task**, not a new execution engine.

- `TaskDefinition.watch` is optional. It is mutually exclusive with
  `TaskDefinition.schedule` in V1.
- A watch references a profile, a page URL, a target selector/locator, one of
  seven event kinds, an optional text filter, a cooldown, and health defaults.
- The watch runtime is stored separately in `tasks/<id>/watch_state.json`.
  Page text is never copied into the portable task definition.
- `WatchManager` translates a browser event into `TaskManager.queue_watch`.
  The task system still owns queueing, profile locking, permissions, attempts,
  retries, and delivery.
- The workflow receives read-only `event.*` variables and flat aliases
  (`event_text`, `event_key`, `event_url`, `event_type`, `event_match`).
- V1 watches are local while Keres is open. Cloud always-on workers and
  container/dynamic-tab watching are later stages.
- A recorded click may carry `HumanStep.dynamic` to resolve the item that
  triggered the event from `event_key` at replay time. This is item targeting
  inside the watched page, not a second browser tab.

## Engine bridge

The supervisor is a single injected MutationObserver script shared by Chromium
and Gecko/Camoufox. V1 installs it and drains a bounded in-page queue through
the existing `AutomationOperation::Evaluate` seam. Event delivery is therefore
engine-neutral and requires no second browser-control implementation.

The supervisor:

- baselines on attach, so page load never fires;
- debounces and hashes text;
- ignores cosmetic class churn by default;
- deduplicates child items by a stable key;
- pauses while Keres executes the workflow and re-baselines afterwards;
- reattaches after navigation or target replacement.

## UX boundary

Users choose a plain-language event ("A new item appears", "Text changes",
"Text matches...", "A popup appears"). They never see MutationObserver, CDP,
BiDi, selectors, or Rhai in the default flow. Advanced filters remain available
but progressive.

## Consequences

- One user-visible workflow, multiple trigger choices.
- No second runtime, no duplicated authoring, no bypass of permissions.
- V1 alerting uses the existing Keres Remote/PWA alert feed only. No
  platform-specific messaging integration is introduced.
- Watch tasks return to READY after each attempt so the watcher keeps running.
- Dynamic item targeting is implemented for the watched container. Container
  child tabs and cloud always-on remain intentionally deferred.
