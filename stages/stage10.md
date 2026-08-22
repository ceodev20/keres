````markdown
# Stage 10 — Automation API

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 10 — Automation API)
**Companion docs:** `docs/architecture/AUTOMATION_ARCHITECTURE.md`, `api/AUTOMATION_API.md`,
`decisions/ADR-010-automation-api.md`, `docs/ERROR_HANDLING.md`,
`docs/protocols/CDP.md`, `docs/protocols/BIDI.md`, `docs/engines/ENGINE_COMPATIBILITY.md`,
`docs/architecture/SESSION_ARCHITECTURE.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Automation module foundation (`automation/`: model, errors, capabilities, action ids, SessionPermission extension) | Done |
| B | CDP page backend (per-target flattened sessions, navigation) | Done |
| C | BiDi page backend (shared Gecko + Camoufox, navigation) | Done |
| D | Locators + element-ref registry (snapshot refs, staleness) | Done |
| E | Element actions & input pipeline (click/fill/type/check/select/hover/focus/scroll) | Done |
| F | Keyboard/mouse/scroll page-level | Done |
| G | Waits / timeouts / cancellation / action pipeline | Done |
| H | Snapshots & screenshots (viewport/full-page/element) | Done |
| I | JavaScript evaluation (permission-gated) | Done |
| J | Cookies / storage / frames / dialogs / downloads / network observation | Done |
| K | Batch operations + normalized events (`automation://event`) | Done |
| L | IPC (`commands/automation.rs`) + wiring + minimal `AutomationConsole` frontend | Done |
| M | Tests (hermetic manager suite + live cross-engine gates) + clippy/fmt/release | Done |
| N | Docs + ADR-010 + validation gate | Done |

---

## Objective

Turn a running Keres Session into a controllable browser behind one engine-neutral
Automation API. Consumers (desktop UX, CLI, MCP, agents, Playwright compatibility) talk
only to the Automation Manager; CDP (Chromium) and BiDi (Gecko **and Camoufox**) stay
below it.

```text
Automation API  →  Session  →  Runtime  →  Engine Adapter (CdpSession | BidiSession)
```

> **User goal:** "I can navigate a page, find and act on elements, wait for conditions,
> capture snapshots and screenshots, evaluate scripts, and read cookies/storage — without
> ever dealing with CDP targets, BiDi contexts, object ids, or shared ids."

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Subsystem location | Top-level `src-tauri/src/automation/` (model, errors, capabilities, events, refs, waits, manager); protocol work extends the existing `engines/protocol/` adapters; `BrowserSession` trait stays stable (Stage 9 contract) |
| Backend contract | New `AutomationBackend` implemented by `CdpSession` and `BidiSession`; `session_for` returns `Box<dyn AutomationSession>` (`BrowserSession + AutomationBackend`) so session + automation share the same live connection |
| Scope | Full STAGES.md surface, phased; capability-dependent items (downloads observation, network interception) honestly `CAPABILITY_UNSUPPORTED` |
| IPC surface | Typed tagged-enum `automation_execute(session_id, operation) -> ActionResult` + `automation_capabilities`, `automation_open_dialogs`, `automation_cancel`. A structured enum, never a generic stringly-typed executor (AGENTS.md §15) |
| Element targeting | **Both** Keres `Locator` (css/xpath/text/role/label/placeholder/test_id) resolved at operation time, **and** ephemeral snapshot refs (`el_...`, page-scoped, invalidated on navigation → `ELEMENT_STALE`) |
| Permissions | `SessionPermission` extended with automation scopes. Defaults: User/System full; Agent/Task/ApiClient **observation only** (snapshot + network observe) until central auth (AGENTS.md §19) |
| Timeouts/cancellation | Keres-enforced timeouts (waits poll with deadlines); cooperative cancellation keyed by `action_id` (`action_<millis>_<counter>`), checked at each safe point |
| URL safety | Scheme allowlist default http/https + `about:blank`; `javascript:`/`file:`/`data:` rejected (`INVALID_URL`) |
| Events | Normalized vocabulary on new `automation://event` channel (existing bus pattern) |
| Errors | `ErrorCategory::Automation` + codes (see `docs/ERROR_HANDLING.md`); operation outcomes are structured `ActionResult`s |
| Frontend | Minimal `AutomationConsole` inside each session page row (navigate, snapshot refs, screenshot preview, evaluate); full automation UX is Stage 14 |
| Dependencies | None new; `tokio`/`serde_json` reused |

---

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 9 close; re-verified before editing.

- `session/` layer: `SessionManager` (one active session per running runtime), owners,
  permissions (User/System full; Agent/Task/ApiClient read+observe), event forwarder on
  `session://event`, crash/stop recovery boundaries. `SessionFactory` returned
  `Box<dyn BrowserSession>`.
- `engines/protocol/`: `BrowserSession` trait (page lifecycle only), shared
  `ProtocolClient` (persistent WS, one-command-at-a-time, id-routed responses, broadcast
  events, 30 s command timeout), `CdpSession` (browser-level CDP only), `BidiSession`
  (shared Gecko + Camoufox), `adapter_for` (Camoufox → BiDi).
- `engines/core/events.rs`: `BrowserEventKind` + `EventTranslator` vocabulary.
- `runtime/id.rs`: `next_session_id`/`next_page_id`; no action ids.
- `errors/mod.rs`: `ErrorCategory` without `Automation`.
- Frontend: `services/session.ts`, `stores/sessionStore.ts`, `components/SessionSection.tsx`
  (session cards + pages), types in `src/types/index.ts`.
- Validation gate baseline: 521 Rust + 55 TS tests.

---

## Phase A — Automation Module Foundation (`src-tauri/src/automation/`)

- `model.rs` — Keres-owned domain objects: `Locator` (tagged), `ElementTarget`
  (`Locator`/`Ref`), `NavigationWaitUntil`, `NavigationResult`, `ActionResult`/`ActionStatus`,
  `SnapshotLimits`/`PageSnapshot`/`SnapshotElement`/`ElementStates`, `ScreenshotOptions`/
  `ScreenshotData`/`ScreenshotMode`/`ScreenshotFormat`, `CookieModel`, `StorageType`/
  `StorageEntry`, `FrameInfo`, `DialogInfo`/`DialogKind`, `DownloadHandle`/`DownloadState`,
  `NetworkRequestSummary`, `WaitForSelectorState`, `LoadState`, `UrlPattern`, the full
  `AutomationOperation` tagged enum (including `Batch { actions: Vec<BatchAction> }`),
  `BatchAction`/`BatchResult`, `AutomationRequest`, `timeouts`, `allocate_action_id`.
- `errors.rs` — `ErrorCategory::Automation` + stable codes (`INVALID_URL`,
  `NAVIGATION_FAILED/TIMEOUT`, `ELEMENT_NOT_FOUND/NOT_INTERACTABLE/STALE`, `INVALID_LOCATOR`,
  `ACTION_TIMEOUT/CANCELLED/NOT_FOUND`, `SCRIPT_ERROR/TIMEOUT`, `FRAME_NOT_FOUND`,
  `DIALOG_UNAVAILABLE`, `DOWNLOAD_FAILED`, `AUTOMATION_PERMISSION_DENIED`,
  `BATCH_PARTIAL_FAILURE`, `CAPABILITY_UNSUPPORTED`); forward-contract codes marked
  `#[allow(dead_code)]` per repo convention.
- `capabilities.rs` — `AutomationCapabilities::for_engine` honest per engine
  (`AUT_CAP_*` keys); Camoufox shares the BiDi row (ADR-007); network observation is
  Chromium-only; downloads/interception deferred.
- `events.rs` — `AutomationEvent` (+ `AUTOMATION_EVENT_CHANNEL = "automation://event"`),
  `AutomationEventBus`, `action_event` helper. Unused-contract variants (dialog/console/
  download/network) marked `#[allow(dead_code)]`.
- `refs.rs` — `ElementRefRegistry`: `el_...` refs mapped to stable CSS-path locators,
  page-scoped, TTL, `invalidate_page`/`clear`; `resolve` → `ELEMENT_STALE`.
- `waits.rs` — `validate_navigation_url`, `url_matches`/`glob_match`, `poll_until`,
  `sleep_cancellable` (cooperative interruption).
- `runtime/id.rs` — added `next_action_id()` (`action_<millis>_<counter>`).
- `session/model.rs` — `SessionPermission` + `SessionPermissions` extended with the nine
  automation scopes; owner defaults (agents observation-only). `session/manager.rs`
  `permission_label` updated; added `AutomationContext` + `automation_context`,
  `resolve_native_page`, `with_backend` helpers.

## Phase B — CDP Page Backend (`engines/protocol/cdp_session.rs` + `client.rs`)

- `ProtocolClient::command_with_session` — top-level `{id, method, params, sessionId}`
  envelope for CDP flattened sessions.
- `Target.attachToTarget { targetId, flatten: true }` per page; enable
  `Runtime.enable`/`Page.enable`/`Network.enable`; cache session ids per target.
- Navigation: `Page.navigate`/`Page.reload`/`Page.getNavigationHistory` +
  `navigateToHistoryEntry`; `wait_for_load` polls `page_state_expression`.
- Locators: `Runtime.evaluate` → object id; `Runtime.callFunctionOn` for element actions.
- Input: `Input.dispatchMouseEvent` (real clicks at element rect center),
  `Input.dispatchKeyEvent` + `Input.insertText`; key/shortcut mapping table.
- `Page.captureScreenshot` (viewport / full-page via `captureBeyondViewport` + clip /
  element clip); `Page.getFrameTree`; `Page.handleJavaScriptDialog`;
  `Network.getCookies/setCookie/deleteCookies/clearBrowserCookies`.
- Internal event watcher keeps dialog + network-observation caches in sync (dedicated
  std thread; never blocks commands). Downloads/interception stay default
  `CAPABILITY_UNSUPPORTED`.

## Phase C — BiDi Page Backend (shared Gecko + Camoufox) (`engines/protocol/bidi_session.rs`)

- Same `AutomationBackend`; **shared by stock Gecko and Camoufox** (ADR-007 — never a
  silent protocol substitution).
- Navigation: `browsingContext.navigate` (wait: none/interactive/complete) / `reload` /
  `traverseHistory` (delta ±1).
- Locators: `script.evaluate` with `maxDomDepth:0` returns node shared ids; actions via
  `script.callFunction` + `input.performActions` (real pointer/key input).
- Screenshot: `browsingContext.captureScreenshot` (viewport/document origin).
- Cookies: `storage.getCookies/setCookie/deleteCookies` (context partition).
- Frames: `browsingContext.getTree` (root, maxDepth -1, excluding root context).
- Dialogs: `browsingContext.userPromptOpened` event + `handleUserPrompt`.
- `bidi_key_value` maps named keys to BiDi unicode key values.
- Downloads/network observation/interception stay default `CAPABILITY_UNSUPPORTED`
  (honest until the live gate exercises a stable contract).

## Phase D — Locators + Element Refs

- `resolve_element(page, locator) -> NativeElementHandle` per backend.
- Snapshots return elements with a stable `selector` (CSS nth-of-type path built in JS);
  the manager registers `el_...` refs → `Locator::Css { selector }` per session.
- `ElementTarget::Ref` resolves via the registry then re-resolves on the page; a vanished
  element → `ELEMENT_STALE`. Navigation invalidates the page's refs.
- Wait ops (`wait_for_selector/url/load_state/function/timeout`) run at the manager level
  with polling + cancellation + explicit timeouts (never blocking the connection for the
  whole wait).

## Phase E–F — Element Actions, Keyboard, Mouse

- click/double_click/fill/type/press/select_option/check/uncheck/hover/focus/blur/
  scroll_into_view/scroll; key_down/key_up/insert_text; mouse move/click_at/down/up/wheel.
- Clicks/hovers use the element's bounding-rect center with real protocol input events;
  fill uses the standard value + `input`/`change` dispatch; both honest per engine
  (emulation via JS where the protocol has no native sugar is documented, never silent).

## Phase G — Waits / Timeouts / Cancellation / Action Pipeline

- Pipeline per operation: session validation → permission → capability → input validation
  → execution → result normalization → event. Waits bypass the page-lock for their
  duration (poll `evaluate`/`resolve_element` with `poll_until`).
- Cancellation registry keyed by `action_id`; `cancel(action_id)` sets a flag; waits
  `interrupt` at each safe point → `ACTION_CANCELLED`. Batch stops at the first failure
  and reports `BatchResult { completed, failed, remaining, results }`.

## Phase H — Snapshots & Screenshots

- Snapshot collector JS produces a compact, deterministic, AI-friendly tree
  (url/title/elements with role/name/text/value/states/attributes/selector, limits
  `max_elements`/`max_text_length`/`interactive_only`/`visible_only`, `truncated`).
- Screenshots: viewport/full-page/element; PNG/JPEG+quality; returned as base64
  `ScreenshotData` over IPC; permission-gated; never logged.

## Phase I — JavaScript Evaluation

- `Evaluate { page_id, script }` scoped to the page execution context, JSON-safe
  serialization, `SCRIPT_ERROR` on exceptions, `AutomationEvaluate` permission-gated.
- No path to Keres internals/secrets (runs inside the page only).

## Phase J — Cookies / Storage / Frames / Dialogs / Downloads / Network

- Cookies: read/write/delete/clear with distinct `AutomationCookies` permission; values
  never logged. Storage (local/session) via evaluate-backed expressions.
- Frames: `list_frames` (CDP `Page.getFrameTree` / BiDi `getTree`).
- Dialogs: observe + accept/dismiss/provide_input (`Page.handleJavaScriptDialog` /
  `browsingContext.handleUserPrompt`).
- Downloads observation and network interception: `CAPABILITY_UNSUPPORTED` this stage
  (honest capability rows).

## Phase K — Batch + Events

- `Batch { actions: Vec<BatchAction> }` sequential, per-action ids, stop-on-first-failure.
- `automation://event` normalized vocabulary (Action*/Navigation*/Dialog/Console/PageError/
  Download/Network/PermissionDenied) for the Audit Architecture (Stage 38).

## Phase L — IPC + Wiring + Minimal Frontend

- `commands/automation.rs`: `automation_execute` (async `spawn_blocking`),
  `automation_capabilities`, `automation_open_dialogs`, `automation_cancel`. Registered in
  `lib.rs`; `AppState.automation`; `build_automation` wires the bus to Tauri.
- Frontend: types (`Locator`, `ElementTarget`, `AutomationOperation`, `ActionResult`,
  `PageSnapshot`, `ScreenshotData`, `AutomationCapabilities`, ...; `ErrorCategory +=
  "AUTOMATION"`; `SessionPermissions` += automation fields); `services/automation.ts`;
  `stores/automationStore.ts`; `components/AutomationConsole.tsx` (URL bar + Go/reload,
  snapshot tree with Click/Fill refs, screenshot preview, evaluate box, error banner);
  rendered per page row in `SessionSection`.

## Phase M — Tests

- **Rust (590 total):** model serde (locators, targets, operations, snapshot limits);
  errors; capabilities honesty (incl. Camoufox row); refs registry (stale/expiry/page
  mismatch/invalidation); waits (poll/timeout/interrupt, URL patterns/globs, URL
  validation); key mapping (CDP named keys/shortcuts, BiDi unicode); snapshot parsing;
  cookie mapping; frame collection; and a hermetic `AutomationManager` suite against a
  fake `AutomationSession` + fake backend (navigate/evaluate/invalid URL/permission
  denied for agents/observation for agents/capability gate/ref lifecycle/locator click/
  wait timeout/wait success/batch stop-on-failure/cancel-interrupts-wait/unknown cancel).
- **Live cross-engine gates (skipped unless enabled, never fake-success):** shared
  `engines/common/live_automation.rs::run_automation_contract` (navigate → inject form →
  fill locator → click ref → evaluate → snapshot → screenshot → cookies) wired into
  `KERES_TEST_CHROMIUM=1`, `KERES_TEST_GECKO=1`, `KERES_TEST_CAMOUFOX=1`.
- **TS (61 total):** `AutomationConsole` (navigate, snapshot + actionable refs, click ref,
  screenshot preview, evaluate, error banner); existing suites updated for the
  AutomationConsole inside page rows.
- **Docs:** `ADR-010-automation-api.md`; `docs/architecture/AUTOMATION_ARCHITECTURE.md` +
  `api/AUTOMATION_API.md` → Implemented; `docs/ERROR_HANDLING.md` (Automation category);
  `docs/protocols/CDP.md` + `BIDI.md` (Stage 10 notes); `docs/engines/ENGINE_COMPATIBILITY.md`
  (Stage 10 automation matrix incl. Camoufox row); `SESSION_ARCHITECTURE.md`;
  `stages/stage10.md` → Implemented; `docs/MEMORY.md`.

### Validation gate (all green)

```text
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test                       # 590 Rust tests
cargo check --release
npm lint / typecheck / format:check / test / build   # 61 TS tests
```

---

## Camoufox in Stage 10 (explicit)

- Camoufox rides the **same `BidiSession`/`AutomationBackend` as stock Gecko**; every
  BiDi automation operation covers it with zero separate adapter (ADR-007 — variants never
  substitute protocols silently).
- Honest capability rows: `automation.network_observe`, `automation.downloads`,
  `automation.network_intercept` are `Unsupported` for Camoufox (shared with Gecko) until
  the live gate exercises a stable BiDi contract.
- The `KERES_TEST_CAMOUFOX=1` gate runs the **full shared automation contract**
  (navigate → fill → click → evaluate → snapshot → screenshot → cookies) against a real
  Camoufox runtime — skipped, never fake-success. If a Camoufox build stops speaking
  stock BiDi on any operation, capability/`CAPABILITY_UNSUPPORTED` is reported honestly.

---

## Non-Goals

Stage 10 must not implement:

- MCP tools (Stage 11), Playwright compatibility (12), compatibility lab (13).
- Multiple sessions per runtime / incognito contexts (Stage 12).
- The central authorization/permission engine granting agents write access (Stage 23).
- Network interception policy, download tracking, full session UX (Stage 14).
- Any fake runtime/session: live engine tests are gated and never fake-success.

---

## Exit Criteria

Stage 10 is complete when:

- A stable, engine-neutral Automation API exists above sessions; consumers never touch CDP
  or BiDi identifiers.
- Navigation, page targeting, locators, clicks/interaction, keyboard, mouse, scrolling,
  waiting, timeouts, cancellation, screenshots, snapshots, evaluation, cookies, storage,
  frames, dialogs, and batch operations work through the API.
- Permissions separate observation from control; sensitive operations are individually
  gated; unsupported capabilities fail explicitly (`CAPABILITY_UNSUPPORTED`).
- Chromium (per-target CDP) and Gecko **and Camoufox** (shared BiDi) operate through one
  `AutomationBackend` contract with honest per-engine capabilities.
- Operation outcomes are structured `ActionResult`s; `automation://event` carries the
  normalized vocabulary without secrets.
- The minimal `AutomationConsole` lets a user drive the primary operations; the IPC
  surface maps 1:1 onto future MCP tools.
- ADR-010 records the architecture; companion docs updated; validation gate green.
- No scope creep into Stages 11–14 (non-goals enforced).

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| CDP per-target `sessionId` routing complexity | `command_with_session` envelope; id-based response routing already handled by `ProtocolClient`; attach/detach bookkeeping; events attributed via `sessionId`. |
| BiDi one-command-at-a-time limits throughput | Existing discipline retained; batch executes sequentially; waits poll without holding the connection. |
| Element-ref staleness semantics across engines | Ref = stable CSS path re-resolved at action time; TTL + page scoping + navigation invalidation → `ELEMENT_STALE`, never silent wrong-element actions. |
| Camoufox stock-BiDi divergence on new domains (input/network) | Shared adapter + `KERES_TEST_CAMOUFOX=1` contract gate; honest capability rows (ADR-007). |
| Large scope | Phased phases with green gates between; capability-dependent items honestly deferred. |
| Screenshot/download sensitivity | Permission-gated, base64 over IPC, never logged; download observation deferred. |
| Cancellation of synchronous commands | Cooperative at safe points (waits/interrupt); `ProtocolClient` command timeout bounds single commands; documented deterministic `ACTION_CANCELLED`. |
````