# Keres Watcher Architecture

Status: Implemented (desktop-local V1)
ADR: ADR-088

## Purpose

A watch turns a live page change into a durable task attempt without creating a
second workflow runtime.

```text
Browser DOM
   ↓
In-page supervisor (MutationObserver)
   ↓ bounded event queue
WatchManager (dedupe, cooldown, queue)
   ↓
TaskManager.queue_watch
   ↓
Existing workflow playback
   ↓
Existing PWA alert feed
```

## Boundaries

`WatchManager` owns the live browser target, the injected supervisor, event
draining, and reconnection. It does not replay steps, launch a second task
system, or write its own delivery layer.

`TaskManager` owns the attempt: queueing, profile locking, permissions, retry
policy, status, and delivery. Live-watch tasks return to `READY` after each
attempt.

## Data

Portable, in `task.json`:

```json
{
  "watches": [
    {
      "watcherId": "watch_task_...",
      "profileId": "profile_...",
      "pageUrl": "https://example.com/inbox",
      "target": { "selector": "#pane-side" },
      "event": "child_added",
      "filter": { "contains": "invoice" },
      "cooldownMs": 1500,
      "alertIncludeText": true,
      "health": { "reloadAfterMinutes": 0, "watchdogMinutes": 0 },
      "attribute": "class",
      "itemKeyAttribute": "href"
    }
  ]
}
```

`watches` accepts one or more areas. All areas on a task currently share the
same profile, page, and optional `target.frameSelector`; each has its own
watcher id, event, filter, cooldown, and open mode. `frameSelector` runs the
supervisor inside that iframe through an engine-level frame evaluation, so
cross-origin frames work without parent DOM access.

Runtime-only, in `tasks/<task_id>/watch_state.json`: phase, armed/paused flags,
session/page ids, last event time, event count, last error.

No cookies, tokens, passwords, or full page contents are persisted in the task
definition or logs.

## Event kinds

- `child_added`
- `child_removed`
- `text_changed`
- `text_matched`
- `attribute_changed`
- `element_appeared`
- `element_hidden`

## Dynamic item targets

A watch reports the key of the item that changed (`event_key`). A recorded
click can carry an optional `dynamic` target so replay opens the fresh item
instead of the item that happened to exist while recording:

```json
{
  "selector": "a.item[data-id=old]",
  "dynamic": {
    "containerSelector": "ul.feed",
    "itemSelector": null,
    "keyAttribute": "href",
    "value": "{{event_key}}",
    "matchMode": "attribute"
  }
}
```

At replay, Keres resolves the container, finds exactly one item whose
attribute/text matches the event value, and uses that item's current
`>>>`-aware CSS path. Matching prefers a visible item when the DOM contains
hidden duplicates. Zero matches wait up to the normal target timeout; multiple
matches fail honestly with an ambiguity error instead of clicking a guess.
`itemSelector` is optional (empty = direct children) for feeds whose items are
nested. `matchMode` is `attribute`, `text`, or `contains`.

Comment-style lists can also set `itemSelector` (nested replies), `listEdge`
(`any`/`top`/`bottom`), and `ignoreScrollMs` so virtualized scrolling does not
turn old comments into new events. Keyword filters now apply to every event
kind, including new children.

The recorder's **Watch** action lets the user pick the changing container and
marks the next click as the item opener. The in-page capture pill exposes the
same action during capture-only sessions. Task Studio's capture review carries
the draft into a normal workflow task, so Developer Mode is not required to
watch. The New Task dialog also offers the watch and arms it when possible.

The normal path is one guided flow: choose a page, choose a recognized area,
choose **Notify me / Run a saved task / Record what to do**, review, then start.
The **Page Outline** command returns human labels, descriptions, item counts,
and stability hints. Raw selectors stay internal and appear only under
Technical details in Developer Mode. A parent area may use a detected nested
item shape; live added/removed nodes are normalized to that item so inner spans
do not create false alerts. Users can also choose the list, the containing row,
or the exact element when they pick a third-grandchild element.

The in-page composer presents one state at a time: request form, working,
preview, refining, and added. After a preview, the prompt and Generate button
are hidden until **Edit request**. The same **Use AI on every run** checkbox is
used in the pill and Task Studio.


## Area-first setup and persistent preview

The normal path no longer starts with a full selector tree. Keres opens the
page once and keeps that browser/page alive while the user picks an area. The
page outline shows a small set of recognizable suggestions; the full structure
is a Developer Mode option. **Pick on page** uses the real page overlay, then
returns the selected container's item count, repeated-item selector, key
attribute, and sample items. If the area looks like a single element, Keres says
so instead of silently treating every child mutation as a new item.

The pill's **Watch** action uses the same area picker, then opens a compact
setup dialog. Browser and page are already known, so they are not asked for
again. Users choose **Notify me** or **Record what to do**, can write a custom
message, insert event values, and optionally append new items to a CSV file.
The setup dialog is actionable; it does not rely on a five-second toast.

## Refresh-and-diff for non-SPA pages

Some pages (server-rendered forums, classic tables, dashboards that do not
install SPA listeners) only change after a reload. A watch can be configured to
check the page every 1, 5, 15, or 30 minutes. The runtime:

1. keeps the pre-reload item snapshot untouched;
2. reloads or waits for the user/health path to reload;
3. re-installs the supervisor in the new document (a full reload destroys it);
4. waits for the watched container to settle, then takes a fresh bounded
   snapshot;
5. diffs against the preserved pre-reload snapshot using key plus normalized
   href/text fallback identity, and emits only real differences;
6. commits the new snapshot and in-page baseline. Empty/failed snapshots are
   retried, never allowed to erase a valid baseline.

The first snapshot on arm never emits existing items. A manual **Check now**
forces one refresh-and-diff cycle. Status exposes the current item count and
last check time, so "Watching � 0 events" is distinguishable from "Watching �
12 items � checked 1 minute ago".

## Captured item values

A watch may carry up to eight `fields` (name, label, relative selector, and
attribute). The supervisor reads them from each new item and sends them with
the event. Playback adds flat and dotted variables such as `{{item_title}}` and
`{{item.link}}`, as well as `{{event_time}}`. These values can be used in any
custom alert message, AI-generated summary, or later workflow step. Unknown
tokens are called out in the alert editor instead of failing silently during a
run.

## Manual runs beside a watch

**Run now** on a task that also has a watch is a normal manual attempt, not a
watch event. The watcher is paused while that attempt runs and resumed after it
finishes. Dynamic item steps fall back to the first visible item in the watched
container (or the recorded item if the container is empty), so a manual preview
does not fail on a missing `event_key`. A watch event is never consumed by a
manual run.

## Safety

- Baseline snapshot on arm; no event on page load.
- FNV-1a text hash and 400 ms debounce inside the page.
- Per-rule cooldown enforced in both the page and Rust.
- Dedupe by item key + text with a bounded seen set.
- Per-watch pending queue cap (20).
- Pause while the workflow runs; re-baseline on resume.
- Event payload caps: 2 000 chars of text, 500 chars of match/key.
- No page text in logs. PWA alerts include a short excerpt only when the user
  opted in.

## Current limits

- Main document, open shadow roots, and frame contexts (same-origin and
  cross-origin through the engine frame operation).
- Desktop-local while Keres is open, or cloud-owned on an Always-On runner.
- A task may combine a schedule with up to eight watched areas.
- Container mode supports same tab, new tab, and new-tab-then-close.
- External watch alerts support Keres Remote plus curated connected apps.

## Commands

`watch_configure`, `watch_arm`, `watch_disarm`, `watch_pause`, `watch_resume`,
`watch_status`, `watch_list`, `watch_history`, `watch_test`, `watch_pick_area`,
`watch_outline`, `watch_release_target`, `watch_open_preview`, `watch_release_preview`, `watch_check_now`.

## Alert steps

Workflow replays may contain `notify` steps. They are deterministic: Keres
resolves `{{variables}}` and sends to Keres Remote and/or the curated
connected-app destinations chosen in the recorder. Alert failure warns and
continues by default; `stopOnFailure` is an explicit advanced choice. No
tool slugs or raw JSON appear in the user interface.

## Always-On ownership

A watch task copied to Cloud must run on an Always-On workspace runner
(managed monthly add-on or the user's own server). Moving a watch to Cloud
disarms the desktop watch and marks the task Cloud-owned so it cannot be
armed locally again. The runner installs the latest encrypted bundle, starts
`WatchManager`, reports health, and refreshes the bundle when it changes.
Ephemeral cloud machines never run watchers.
