````markdown
# Keres Browser — Automation Architecture

**Version:** 2.0  
**Status:** Implemented (Stage 10, 2026-08)  
**Date:** August 2026

> **Stage 10 status (2026-08):** the engine-neutral Automation API described
> here is implemented. The authoritative source is `src-tauri/src/automation/`
> (model, errors, capabilities, events, refs, waits, manager) plus the
> `AutomationBackend` implementations on the protocol adapters in
> `src-tauri/src/engines/protocol/` (`automation.rs`, `cdp_session.rs`,
> `bidi_session.rs`). Camoufox rides the same BiDi backend as stock Gecko
> (ADR-007). Live cross-engine contract gates: `KERES_TEST_CHROMIUM=1`,
> `KERES_TEST_GECKO=1`, `KERES_TEST_CAMOUFOX=1`. See `api/AUTOMATION_API.md`
> (Implemented) and `decisions/ADR-010-automation-api.md`.

---

## 1. Purpose

The Automation Layer provides a unified interface for controlling Keres browser sessions.

```text
Playwright / MCP / API
          ↓
   Automation Manager
          ↓
   Browser Session
          ↓
    ┌─────┴─────┐
    │           │
   CDP         BiDi
    │           │
 Chromium      Gecko
```
````

---

## 2. Design Principles

1. Use standard browser protocols where possible.
2. Keep engine-specific logic behind adapters.
3. Provide one consistent Keres automation API.
4. Support both human and AI-driven workflows.
5. Enforce profile and session permissions.
6. Keep automation local by default.

---

## 3. Automation Manager

The Automation Manager is the central automation service.

Responsibilities:

- Create automation sessions
- Connect to browser sessions
- Execute browser actions
- Manage protocol adapters
- Normalize results
- Handle timeouts and failures
- Enforce permissions

---

## 4. Automation API

The common API should support operations such as:

```text
navigate
back
forward
reload
click
type
fill
select
scroll
wait
snapshot
screenshot
evaluate
upload
download
```

Only supported and authorized operations should be exposed.

---

## 5. Protocol Adapters

```text
Automation Manager
       │
 ┌─────┴─────┐
 │           │
CDP Adapter  BiDi Adapter
 │           │
Chromium     Gecko
```

Protocol-specific code must remain inside its adapter.

---

## 6. Session Architecture

```text
Profile
   ↓
Browser Session
   ↓
Automation Session
```

An automation session must be associated with a specific Keres browser session.

It must not accidentally attach to another profile.

---

## 7. Playwright Integration

Keres should work with Playwright through supported browser automation interfaces.

```text
Playwright
    ↓
Browser Connection
    ↓
Keres Session
    ↓
Chromium / Gecko
```

Keres should avoid unnecessarily replacing Playwright functionality.

---

## 8. MCP Integration

MCP provides the AI-agent interface.

```text
AI Agent
   ↓
MCP
   ↓
Keres Automation Manager
   ↓
Automation Session
   ↓
Browser
```

The MCP layer should reuse the same Automation Manager rather than implementing separate browser-control logic.

---

## 9. MCP Tools

Initial tools:

```text
navigate
click
type
fill
snapshot
screenshot
scroll
```

Additional tools can be introduced without changing the underlying browser architecture.

---

## 10. Permission Model

Automation requests must pass through authorization.

```text
Request
  ↓
Authentication
  ↓
Profile Permission
  ↓
Operation Permission
  ↓
Automation Manager
  ↓
Browser
```

AI agents should only access explicitly authorized profiles and operations.

---

## 11. Concurrent Automation

Keres must support multiple independent automation sessions.

```text
Automation Manager
├── Session A → Profile A
├── Session B → Profile B
├── Session C → Profile C
└── Session D → Profile D
```

A failure in one session must not terminate unrelated sessions.

---

## 12. Timeouts

Automation operations must support appropriate timeouts.

Timeouts should prevent:

- Hanging operations
- Permanently blocked sessions
- Resource leaks

Timeout errors must be structured and recoverable where possible.

---

## 13. Error Handling

```text
Automation Error
      ↓
Protocol Adapter
      ↓
Automation Manager
      ↓
Session State
      ↓
Caller
```

Errors must use stable error codes and must not expose sensitive data.

---

## 14. Browser Content Trust

Webpage content must be treated as untrusted input.

Automation and AI layers must not automatically treat webpage instructions as trusted commands.

Sensitive actions should require appropriate authorization.

---

## 15. Local Automation

Local automation endpoints should:

- Bind locally by default.
- Use dynamic ports where appropriate.
- Be associated with the correct session.
- Avoid unnecessary external exposure.

---

## 16. Automation Goal

> **Keres should provide one reliable automation layer that works consistently across Chromium, Gecko, Playwright, MCP, and future automation clients without exposing unnecessary implementation complexity.**

```

## 17. Stage 10 Implementation Notes

- **Backend contract:** `AutomationBackend` (`engines/protocol/automation.rs`)
  implemented by `CdpSession` and `BidiSession`; `session_for` returns
  `Box<dyn AutomationSession>` (`BrowserSession + AutomationBackend`) so the
  session layer and the Automation Manager share the same live connection.
- **Operations:** typed `AutomationOperation` enum (`automation/model.rs`),
  executed through `AutomationManager::execute` via the pipeline
  session→permission→capability→input→execute→normalize→event.
- **Element refs:** snapshots return `el_...` refs resolved lazily via stable
  CSS paths; invalidated on navigation (`ELEMENT_STALE`).
- **Shadow DOM:** CSS locators accept `host >>> inner` for open shadow roots
  (nested chains supported). Capture and the picker use `composedPath()[0]`
  so retargeted events record the real inner control; semantic locators and
  snapshots traverse open shadow trees, and fill/type/click descend a
  custom-element host to the control it renders. Closed shadow roots remain
  unaddressable from outside, same as Playwright.
- **Cancellation:** cooperative, keyed by `action_id`; waits poll with
  cancellation checks at each safe point.
- **Camoufox:** same BiDi adapter as stock Gecko; capability matrix honest per
  engine; `KERES_TEST_CAMOUFOX=1` runs the shared automation contract.
- **Compiled workflows (ADR-037, `COMPILED_SCHEMA_VERSION` v6):** the
  `CompiledTask` IR is now the single compile target for agent runs and
  human recordings (`HumanRecording::to_compiled`). Every replayed argument
  carries provenance (`user_provided` from goal text, `page_produced` via
  `FlowEdge`, `model_invented` otherwise); steps with invented non-link
  values are `Intelligence` mode — regenerable roles (password/code) get
  fresh values, anything else fails closed with
  `REPLAY_INTELLIGENCE_REQUIRED` for AI continuation. `composio_list_tools`
  steps are skipped on replay (recorded `tool_slug` is the contract).
- **Autonomy preset (ADR-037 D6):** global `automatic` (default) /
  `supervised` / `ask_always`, live-applied to the agent runtime. The single
  `apply_execution_mode` funnel converts ASK→Deny in automatic mode and
  escalates non-trivial Allows→Ask in ask-always mode; permissions unchanged.
- **Run reports (ADR-037 D7):** execution summaries fan out to configured
  Composio channels via schema-driven send args; Keres built-in channel is
  the activity feed + run history.
```

```

## Detail-follow and rendered search (ADR-058)

Multi-page detail jobs are a first-class recipe shape: collect URLs from a
saved file (`read_document(...).rows` + `is_url`) or a listing
(`content_links` + `join_url`), apply the explicit count, fetch each detail page
through HTTP ? sniffed HTTP ? browser fetch, then read
`extract_article(html, url)` and write JSON/CSV. The local extractor is semantic
(articleBody/article/main) and strips navigation, comments and share chrome; it
never substitutes the page title for content.

Search/answer pages that are rendered client-side use HTTP to warm transport,
then `browser_visit(url).html` as the authoritative DOM. A 200 application
shell is not treated as success. The HTTP ceiling is 64 calls per execution;
each response remains byte-capped and timed out.
