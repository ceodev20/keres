# Task Recording & LLM-free Playback

**Status:** Implemented (recording + playback + scheduler seam)
**Stage:** Recording/playback stage
**ADR:** ADR-025 — Task Recording and Playback

## 1. Purpose

An agent task is a sequence of tool calls. When that sequence succeeds, it is
the *compiled program* for the task: the exact arguments the model sent and the
exact results the tools returned. Keres captures that stream as a **task
recording** and can re-execute it **deterministically with no LLM** — a
playback run that drives the same browser, workspace, and tab machinery the
agent used. The scheduler (Stage 24) will consume these recordings as runnable
units.

```
Agent run (LLM)                        Playback run (LLM-free)
  RunContext::invoke_tool                  PlaybackRunner
       │  ┌───────────────────┐                │
       ├──┤ RecordingWriter   ├──► recordings/ │
       │  └───────────────────┘     <id>.json  │
       └───────────────────────────────────────┴──► shared tool dispatch
```

## 2. The recording format

`agent::recording::TaskRecording` (schema v1, versioned for migration):

- **Provenance:** recording_id, source_execution_id, agent_id/name, profile_id,
  engine, goal, status (`completed` | `partial`), timestamps.
- **Steps:** `RecordingStep` — for every tool call:
  - `tool` + `arguments` — the exact arguments the model (or auto-executor) sent.
  - `result` — the exact serialized result returned to the model.
  - `status`/`error_code`/`duration_ms` — the step outcome.
  - `page_id`/`page_url` — which session page it ran on (captured after
    dispatch, so tab-creating steps point at the page they produced).
  - `ref_selectors` — every snapshot `ref_id` the step used, resolved to its
    stable CSS selector at record time (see §4).

Because arguments *and* results are captured verbatim, generated values —
temporary emails, passwords created inside `evaluate` scripts, confirmation
links — are compiled into the recording exactly as the agent used them.

### Why not the existing records?

`StepRecord` is deliberately metadata-only and `TraceEvent` is a sanitized
whitelist (AGENTS.md §22). A recording is a **separate, opt-in local artifact**
that holds full-fidelity payloads. It is stored beside profile data, never in
git, logs, or traces. Recordings are sensitive data (credentials, cookies,
page payloads) and are treated as such.

## 3. Recording — the capture seam

Every tool call funnels through `RunContext::invoke_tool` (browser, workspace,
tab, and control-plane tools alike). The recording writer wraps that funnel:

- `begin_step(tool, args, page, ref_selectors)` before dispatch;
- `complete_step(status, error, result, duration, page, url)` after;
- the terminal `finish` tool is appended via the `LoopIo::note_finish` hook so
  the recording always ends with the task's summary + success verdict.

Recording is always on (in-memory), and the recording is persisted **always**
via `RecordingStore` at `<data>/recordings/<recording_id>.json`, tagged
`completed`/`partial` from the execution status. `partial` recordings are kept
for debugging but refused by the scheduler unless explicitly forced.

## 4. Replaying refs across sessions

Snapshot ref ids (`el_...`) are session-scoped and never survive a fresh
session. At record time, each ref used by a step is resolved against the last
snapshot to a **stable CSS selector** (`SnapshotElement.selector`). At replay
time, `apply_ref_selectors` rewrites the recorded arguments back to CSS
locators (`{"target":{"ref":"el_7"}}` → `{"target":{"selector":"..."}}`),
including the flattened-alias and JSON-stringified target shapes the model
uses. This is what makes a recorded click/fill resolve on a fresh page.

## 5. Playback — `AgentRuntime::playback`

`playback(recording_id, profile_override)`:

1. Loads the recording; refuses `partial` recordings and unknown schemas.
2. Loads the **source agent** definition (permission model, bound profile —
   optionally redirected to another profile). The replay runs under the
   agent's policy, never a new one.
3. Spawns a worker (`RunContext::replay_and_finish`) through the same
   running-map so the UI/task system polls completions identically.

Inside `RunContext::playback_steps`, the recorded step stream replaces the
model's brain:

- **Same dispatch** — each step is a `NormalizedToolCall` routed through the
  exact `invoke_tool` path (permission engine, workspace/tab handlers,
  `run_automation`).
- **Page mapping** — recorded page ids are ephemeral; `map_step_page` binds
  recorded ids to live pages as tabs are created/moved, and
  `translate_tab_args` rewrites `switch_tab`/`close_tab` targets.
- **Ref replay** — `apply_ref_selectors` restores CSS targets (§4).
- **Verification** — each live result is compared to the recorded result.
  Result drift (timestamps, page ids, ad contents) is logged as a deviation,
  never fatal. A step that *actually errors* aborts deterministically.
- **Finish** — the recorded `finish` step yields the task verdict; running out
  of steps ends the replay as completed.

**Security:** replay runs the real permission engine. In replay mode an `Ask`
decision **fails closed** (`replay_evaluation`) — there is no human in the loop
of a scheduled replay, so the action is refused unless the policy already
allows it. `Ask` never waits.

## 6. Scheduler seam (Stage 24 ready)

- `TaskDefinition.execution_target = Recording` + `recording_id` identify a
  replay task (validated at create/edit).
- `TaskManager::dispatch` routes such tasks to `TaskRunner::start_recording`.
- The production `RecordingRunner` (wrapping `AgentServiceRunner`) implements
  it via `AgentRuntime::playback`, persisting a normal `ExecutionRecord` so the
  task system's completion polling is unchanged.
- `schedule_id` stays reserved for the Stage 24 scheduler; the seam exists, the
  scheduler does not.

## 7. The replay compiler (ADR-026)

Playback of a *literal* step stream replays the values the agent compiled —
a recording that generated a fresh temp email, read it, and pasted it into a
form would replay the **old** email. The compiler fixes this so replay behaves
like the agent's brain: a loop of `(query the page → act on the page)`.

`agent::compiler::compile_recording` is a pure, offline pass over a completed
recording producing a declarative `CompiledTask` at `recordings/<id>.compiled.json`
(the raw recording stays authoritative; artifacts are re-compilable). JSON is
**data, not code**: it describes conditions and value flow, and the Rust
interpreter (`playback_steps`) executes them.

- **Value flow** — steps are classified into re-runnable **queries**
  (`evaluate`, `snapshot`, `read_table`, `read_file`, `list_tabs`) and actions.
  Each query's expression and produced string leaves are extracted (unquoting
  the stringified-JSON results evaluate scripts return); every produced value
  a later action embedded becomes a `FlowEdge` (exact, case-normalized with a
  recorded `transform`, containment, or URL-encoded with `Transform::UrlEncode`).
  `FlowEdge.recorded_value` is the value **exactly as the consumer embedded it**
  (the substitution key) — this is what makes case- and URL-normalized consumers
  actually resolve. Replay re-runs the same query, reads the live value at the
  recorded path, applies the transform, and flows it into the consuming action —
  a freshly generated email, code, or password replaces the compiled one.
- **Systematic extraction — replay the agent's own query, not a heuristic** —
  the recording preserves the **full structured result** of every query (string
  leaves bounded, JSON shape kept) rather than the bounded text the model saw.
  So a value the agent produced under a key of its own script — e.g. the
  confirmation link in an evaluate that returned `{afterDelete, nairalandMatches,
  tokenMatches}` — is addressable at that exact path (`nairalandMatches.0`) on
  record *and* replay. The compiler then emits a precise exact edge and replay
  reads the live value at the same path the agent's script created it, instead of
  re-deriving it from a truncated dump.
- **HTML rendering fidelity** — page text is HTML-escaped (`&amp;` → `&`); a URL
  an agent read from an email body and navigated to arrives escaped but is used
  decoded. Produced leaves are HTML-decoded before matching and, when the leaf
  carried entities (`FlowEdge.html_entities`), the live leaf is decoded the same
  way before substitution — so a fresh confirmation link extracted from an
  escaped body flows verbatim like the agent used it. Links are also recognized
  by value shape (`http(s)://…`), so a URL in a plain `bodyText` leaf is a valid
  link flow.
- **Blob-embedded values** — when a produced leaf **contains** the embedded
  argument inside surrounding page text (e.g. emailnator's "Disposable Gmail
  Address" banner), the compiler records the static text immediately
  before/after the value (`FlowEdge.anchor_before`/`anchor_after`) and the
  semantic role. On replay the fresh value is **extracted** from the live blob
  between the same anchors — absorbing length changes — and validated against
  its role before substitution, so the value flows rather than the whole blob,
  and a bare common word inside a URL/email never becomes a spurious flow.
  Unanchored edges and failed extractions degrade to the recorded literal.
- **Locator regeneration** — at record time every snapshot ref resolves to a
  stable CSS selector *and* its element's semantic identity (tag/role/name/
  text). When a replayed action fails with `ELEMENT_NOT_FOUND` on a drifted
  page, the interpreter re-snapshots (with generous element limits so ad-heavy
  pages are not truncated), finds the element by its recorded identity (the
  agent's way of finding it), and retries. Text matching tolerates drift: the
  full recorded text is preferred, but the first-line sender/title
  discriminator (which survives volatile relative timestamps) is the fallback.
- **Failed steps are skipped** — replay (and the compiler) follow only steps
  that completed during recording. Failed/denied steps belong to the agent's
  recovery path and are not re-run.
- **Wait-retry patience** — replay runs far ahead of the recording's pacing
  (the agent paused 10–25 s reading pages / waiting for inbound email). A
  missing target is retried with escalating poll intervals (~45 s total, 10
  attempts) with re-derivation on each attempt; transient navigation aborts
  (`net::ERR_ABORTED`) get a small bounded retry. On final failure the live
  page URL + a body-text excerpt are logged for diagnosis.
- **Overlay-obstructed clicks** — the CDP click path detects a covering overlay
  (`elementFromPoint`), scrolls into view, re-checks, and falls back to a DOM
  click when the target is still covered, so ad banners cannot silently steal
  coordinate clicks.
- **Fallback ladder** — per step: compiler edges (precise) → positional result
  diff (universal) → recorded literal + logged deviation.

## 8. IPC

- `recording_list`, `recording_get`, `recording_delete` (guarded, also removes
  the compiled artifact), and `recording_replay` (guarded, spawns a background
  playback worker).

## 9. Testing

- Unit: recording writer/finalize, store round-trip + ordering, ref
  capture/rewrite (canonical, aliases, stringified), deviation detection,
  dynamic-value diff/substitution.
- Unit (`agent::compiler`): step classification, leaf extraction with
  stringified-JSON unquoting, value-flow edge building (exact/case/containment,
  transform detection, role inference incl. URL-by-shape), HTML-entity decode +
  escaped-leaf exact edges, blob-embedded value edges with anchored live
  extraction + role re-validation + graceful degradation, live-path resolution,
  compiled store round-trip, semantic locator re-derivation.
- Integration (`agent::live`, gated by `KERES_TEST_AGENT_LIVE=1`): a scripted
  agent run compiles a recording over real Chromium; `playback` then
  re-executes the same step stream LLM-free and the persisted execution is
  `Completed`; a generated-value flow proves the replay writes the FRESH value.
- Real-world: the emailnator/Nairaland registration task was recorded; its
  recording is replayable without any model.

## 10. Storage & privacy

- Location: `<data>/recordings/` (top-level, independent of the task system so
  ad-hoc runs can be captured). Compiled artifacts share the directory as
  `<id>.compiled.json`.
- Recordings contain credentials by design — never committed, never logged,
  never in traces. Versioned schema (AGENTS.md §42) with tested migration
  seams.
