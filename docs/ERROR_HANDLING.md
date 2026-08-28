````markdown
# Keres Browser — Error Handling

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

> **Stage 3 status (2026-08):** the `Profile` error category and codes
> `PROFILE_NOT_FOUND`, `PROFILE_ACTIVE`, `PROFILE_LOCKED`,
> `PROFILE_DATA_MISSING`, `PROFILE_DATA_CORRUPTED`, `INVALID_PROFILE`
> (`INVALID_ENGINE`/`INVALID_NETWORK` reserved) are implemented in
> `src-tauri/src/profile/errors.rs` under the existing `KeresError`
> (code/category/context/recoverable) model.

> **Stage 4 status (2026-08):** the `Engine` error category and codes
> `ENGINE_RUNTIME_UNAVAILABLE`, `ENGINE_RUNTIME_INVALID`,
> `ENGINE_RUNTIME_DOWNLOAD_FAILED`, `ENGINE_RUNTIME_VERIFY_FAILED`,
> `ENGINE_STARTUP_FAILED`, `ENGINE_STARTUP_TIMEOUT`,
> `ENGINE_CDP_CONNECT_FAILED`, `ENGINE_CDP_RESPONSE_TIMEOUT`, and
> `NETWORK_PROXY_NOT_SUPPORTED` are implemented in
> `src-tauri/src/engines/errors.rs`. Version probes use a hard timeout so a
> hung `--version` becomes `ENGINE_RUNTIME_INVALID` instead of blocking startup.

> **Stage 5 status (2026-08):** the `Engine` category now covers both engines.
> `ENGINE_NOT_SUPPORTED` was removed (Gecko now exists); messages were
> neutralized ("the browser runtime"); and BiDi codes were added:
> `ENGINE_BIDI_CONNECT_FAILED`, `ENGINE_BIDI_RESPONSE_TIMEOUT`,
> `ENGINE_BIDI_SESSION_FAILED`. Gecko-specific acquisition failures reuse
> `ENGINE_RUNTIME_DOWNLOAD_FAILED` (e.g. MSI extraction timeout or unsupported
> platform).

> **Stage 7 status (2026-08):** a `Fingerprint` error category and codes
> `ENVIRONMENT_NOT_FOUND`, `ENVIRONMENT_GENERATION_FAILED`,
> `ENVIRONMENT_INVALID`, `ENVIRONMENT_DATA_CORRUPTED`,
> `ENVIRONMENT_UNSUPPORTED_VALUE`, and `ENVIRONMENT_LOCKED` are implemented in
> `src-tauri/src/fingerprint/errors.rs` under the existing `KeresError`
> (code/category/context/recoverable) model. Environment writes are refused
> while a profile has an active runtime (`ENVIRONMENT_LOCKED`); identity data is
> never exposed in logs or IPC descriptors (the seed is excluded from the
> `EnvironmentDescriptor`).

> **Stage 7A status (2026-08):** `ENGINE_VARIANT_UNAVAILABLE` is added to the
> `Engine` category in `src-tauri/src/engines/errors.rs`. It is raised when an
> explicitly requested engine variant (Camoufox) cannot be resolved — no silent
> fallback to a stock engine. Recoverable; the caller should surface it so the
> user can install the runtime or change the engine choice.

> **Stage 8 status (2026-08):** the `Network` error category is implemented in
> `src-tauri/src/network/errors.rs` under the existing `KeresError`
> (code/category/context/recoverable) model. Codes: `NETWORK_CONFIGURATION_INVALID`,
> `NETWORK_PROXY_UNAVAILABLE`, `NETWORK_PROXY_AUTH_FAILED`, `NETWORK_PROXY_TIMEOUT`,
> `NETWORK_PROXY_UNSUPPORTED`, `NETWORK_CREDENTIAL_NOT_FOUND`,
> `NETWORK_CREDENTIAL_STORE_FAILED`, `NETWORK_TEST_FAILED`. The Stage 4-era
> `NETWORK_PROXY_NOT_SUPPORTED` (`engines/errors.rs`) is **retired**: launch-time
> capability refusal now raises `NETWORK_PROXY_UNSUPPORTED` (all recoverable).
> Proxy credentials live in the OS keyring and are never part of error context.

> **Stage 9 status (2026-08):** the `Session` error category is implemented in
> `src-tauri/src/session/errors.rs`. Codes: `SESSION_NOT_FOUND`,
> `SESSION_NOT_READY`, `SESSION_ALREADY_CLOSED`, `SESSION_ALREADY_EXISTS`,
> `SESSION_START_FAILED`, `SESSION_INTERRUPTED`, `SESSION_RECOVERY_FAILED`
> (reserved), `SESSION_PERMISSION_DENIED`, `SESSION_LIMIT_REACHED`,
> `RUNTIME_UNAVAILABLE`, `SESSION_TIMEOUT` (reserved), `PAGE_NOT_FOUND`,
> `PAGE_NOT_OWNED` (reserved), `PAGE_CLOSED` (reserved), `CAPABILITY_UNSUPPORTED`
> (reserved). A session that dies unexpectedly (runtime crash / dead connection)
> surfaces `SESSION_INTERRUPTED` on subsequent operations — not "already closed",
> which would imply the user closed it. All recoverable; error context never
> contains cookies, tokens, or proxy credentials.

> **Stage 10 status (2026-08):** the `Automation` error category is implemented in
> `src-tauri/src/automation/errors.rs`. Codes: `INVALID_URL`, `NAVIGATION_FAILED`,
> `NAVIGATION_TIMEOUT`, `ELEMENT_NOT_FOUND`, `ELEMENT_NOT_INTERACTABLE`,
> `ELEMENT_STALE`, `INVALID_LOCATOR`, `ACTION_TIMEOUT`, `ACTION_CANCELLED`,
> `ACTION_NOT_FOUND`, `SCRIPT_ERROR`, `SCRIPT_TIMEOUT` (reserved),
> `FRAME_NOT_FOUND` (reserved), `DIALOG_UNAVAILABLE` (reserved),
> `DOWNLOAD_FAILED` (reserved), `AUTOMATION_PERMISSION_DENIED`,
> `BATCH_PARTIAL_FAILURE`, `CAPABILITY_UNSUPPORTED`. Operation outcomes are
> structured `ActionResult`s (status/data/error); a failed automation action
> returns `ActionResult.status = FAILED/TIMEOUT/CANCELLED` with the embedded
> error, while infrastructure failures (unknown session, panic) propagate as
> top-level errors. Context never contains cookies, tokens, screenshot bytes, or
> proxy credentials.

> **Stage 11 status (2026-08):** the `Mcp` error category is implemented in
> `src-tauri/src/errors/mod.rs`. Codes: `MCP_INVALID_ARGUMENT` (reserved - argument
> problems surface as JSON-RPC invalid-params today), `MCP_PERMISSION_DENIED`
> (preset does not allow the tool), `MCP_TOOL_NOT_FOUND` (reserved),
> `MCP_TRANSPORT_ERROR` (listener/framing/discovery), and `APPROVAL_REQUIRED`
> (reserved for Human-in-the-Loop, Stage 23). MCP surfaces map Keres errors onto
> stable JSON-RPC extension codes: `-32001` permission denied,
> `-32002` capability unsupported (incl. honest per-engine rows for Camoufox),
> `-32003` approval required, `-32004` server busy; every other failure travels as
> `-32000` with the full structured Keres error DTO under `data`, so agents see
> `code/category/message/recoverable` without CDP/BiDi internals. Error context never
> contains tokens (`token`/`authorization` are redacted from all logs), tool argument
> payloads, or page content.

> **Stage 12 status (2026-08):** the `Gateway` error category is implemented in
> `src-tauri/src/errors/mod.rs` for the Automation Gateway (Playwright
> compatibility). Codes: `GATEWAY_PERMISSION_DENIED` (operation above the
> connection's authorized tier, or a session the connection did not open /
> desktop-user sessions), `GATEWAY_INVALID_REQUEST` (unknown method, malformed
> frame or params, oversize frames), `GATEWAY_SERVER_BUSY` (concurrency cap),
> and `GATEWAY_TRANSPORT_ERROR` (listener/framing). All are recoverable. The
> full structured Keres error DTO travels inside each failed response frame as
> `{code, message, category, recoverable}`; the `@keres/playwright` package maps
> stable codes onto Playwright-familiar error classes (`TimeoutError`,
> `UnsupportedCapabilityError`, …) while preserving `code`. Auth tokens never
> appear in error context.

> **Stage 13 status (2026-08):** the `Lab` error category is implemented for the
> Compatibility & Detection Lab (`src-tauri/src/lab/`, test-only module per
> ADR-013). Codes: `LAB_BASELINE_NOT_FOUND` (no baseline recorded for a suite/
> engine — first runs record instead of diffing), `LAB_BASELINE_CORRUPTED`
> (unreadable baseline or unsupported baseline schema version), and
> `LAB_ENGINE_UNAVAILABLE` (a live measurement was explicitly required but no
> runtime is resolvable). All are recoverable and developer-facing; lab
> findings themselves are check results with statuses/severities, not errors.

> **Stage 16 status (2026-08):** security hardening reuses existing engine
> codes (`ENGINE_RUNTIME_VERIFY_FAILED` for fail-closed digests); no new
> category. Metrics counters surface authorization refusals without any
> identifier or token material.

> **Stage 17 status (2026-08):** the `Updates` error category is implemented in
> `src-tauri/src/updates/errors.rs` for application updates. Codes:
> `UPDATE_NOT_CONFIGURED` (no feed URL — the normal state for private
> distribution, not a malfunction), `UPDATE_CHECK_FAILED` (feed unreachable),
> `UPDATE_FEED_INVALID` (unparsable manifest / missing platform entry / scheme
> rejected), `UPDATE_DOWNLOAD_FAILED`, `UPDATE_SIGNATURE_INVALID` (minisign
> verification failed — the artifact is discarded, never installed),
> `UPDATE_ARTIFACT_TOO_LARGE` (hard size cap exceeded, treated as hostile),
> `UPDATE_INSTALL_FAILED` (staging/launch), and `UPDATE_NOTHING_STAGED`. All are
> recoverable. Feed URLs and artifact contents never appear in messages. The
> engine category also gained `ENGINE_UPDATE_CHECK_FAILED` (read-only check
> failed, or the runtime is not a managed installation), `ENGINE_ROLLBACK_FAILED`
> (quarantine move failed), and `ENGINE_NO_PREVIOUS_VERSION` (nothing to roll
> back to).

---

## 1. Principles

Keres error handling must be:

- Explicit
- Structured
- Predictable
- Recoverable where possible
- Safe
- Understandable to users

Errors must never silently fail.

---

## 2. Error Categories

Core error categories include:

```text
Profile
Runtime
Browser Engine
Network
Automation
MCP
Gateway
Agent
Session
Fingerprint
Enterprise
Lab
Storage
IPC
Security
Configuration
Update
```
````

---

## 2a. As-built category map (Stage 19)

Implemented categories and their codes (see each stage's docs for
detail). Stage 18 added the `ENTERPRISE` category:

```text
ENTERPRISE
├── PERMISSION_DENIED            authorization failed closed
├── POLICY_VIOLATION             organization policy forbids the operation
├── SETTINGS_PINNED              field is managed by organization policy
├── ORGANIZATION_NOT_FOUND
├── WORKSPACE_NOT_FOUND
├── USER_NOT_FOUND
├── RESOURCE_NOT_FOUND           no ownership entry for the resource
├── ENTERPRISE_DATA_CORRUPTED    enterprise documents unreadable/unknown schema
└── AUDIT_WRITE_FAILED           audit append failed (operation result unaffected)
```

Stage 19 added the `AGENT` category (agent platform integration; provider
codes are normalized from every AI adapter — see `api/AGENT_API.md`).
Stage 20 reuses the same codes (no additions): `EXECUTION_LIMIT_REACHED`
now also covers the process-wide concurrency cap, deadline exhaustion is a
distinct `timed_out` terminal status on execution records (not an error
code), and retryable classification covers `PROVIDER_NETWORK_ERROR`,
`PROVIDER_TIMEOUT`, `PROVIDER_UNAVAILABLE`, `SESSION_INTERRUPTED`, and
`ENGINE_BIDI_RESPONSE_TIMEOUT`:

```text
AGENT
├── AGENT_NOT_FOUND                referenced agent does not exist
├── AGENT_INVALID                  definition failed validation/storage schema
├── AGENT_ALREADY_RUNNING          one execution at a time per agent
├── PROFILE_BUSY                   bound profile is locked by another session
├── EXECUTION_NOT_FOUND            referenced execution does not exist
├── EXECUTION_LIMIT_REACHED        hard limit hit (steps/tool calls/runtime)
├── PROVIDER_NOT_CONFIGURED        no API key in the OS keyring for the provider
├── PROVIDER_AUTH_FAILED           key rejected by the provider
├── PROVIDER_RATE_LIMITED          provider is throttling requests
├── PROVIDER_UNAVAILABLE           5xx / unknown transport state
├── PROVIDER_TIMEOUT               completion exceeded the time budget
├── PROVIDER_NETWORK_ERROR         could not reach the endpoint
├── PROVIDER_REQUEST_REJECTED      4xx: bad request/model/size
├── PROVIDER_INVALID_RESPONSE      response JSON could not be understood
└── MODEL_CAPABILITY_UNSUPPORTED   declared model lacks a required capability
```

Stage 21 (agent memory, ADR-021) adds six `AGENT`-category codes. Memory
failures degrade gracefully inside executions: retrieval/storage problems
continue without memory, and admission refusals return to the model as
failed steps — they never abort a run:

```text
AGENT
├── AGENT_MEMORY_DISABLED          agent's definition has memory off
├── AGENT_MEMORY_INVALID           blank/oversized content or bad enum argument
├── AGENT_MEMORY_SECRET_REJECTED   content matches a credential shape
├── AGENT_MEMORY_RATE_LIMITED      >10 model saves in one execution
├── AGENT_MEMORY_LIMIT_REACHED     store full (200 items per agent)
└── AGENT_MEMORY_DATA_CORRUPTED    items.json unreadable / unknown schema
```

Stage 22 (permissions & HITL, ADR-022) adds six `AGENT`-category codes. All
of them classify as **denied steps** on execution records (`is_permission_
denial` covers the `AGENT_POLICY_*` / `AGENT_APPROVAL_*` prefixes), so a
refused action is an observation for the model, never a generic browser
failure. `APPROVAL_NOT_FOUND` also surfaces to IPC when an approval id is
unknown or already resolved (first decision wins; replays refuse):

```text
AGENT
├── AGENT_POLICY_DENIED        policy rule/domain rule denies, or policy turned
│                              to deny while an approval was pending
├── AGENT_APPROVAL_DENIED      the human denied the approval request
├── AGENT_APPROVAL_EXPIRED     request expired before any decision
├── AGENT_APPROVAL_CANCELLED   stop/emergency stop/shutdown resolved it
├── APPROVAL_NOT_FOUND         approval id unknown or already resolved
└── EXECUTION_NOT_FOUND        pause/resume/stop target not running anymore
```

The MCP surface keeps `-32003 APPROVAL_REQUIRED` reserved (ADR-022 D6):
interactive approvals from external clients are deferred until Tasks and
Scheduler exist.

Stage 23 (task system, ADR-024) adds the `TASK` category. Task failures keep
the underlying cause: attempts record the agent layer's structured failure
(category + code + message), and task-level codes only add lifecycle truth —
failures are never flattened into a generic "task failed":

```text
TASK
├── TASK_NOT_FOUND              referenced task does not exist
├── TASK_INVALID                definition failed validation/storage schema
├── TASK_STATE_INVALID          lifecycle transition refused (e.g. queue a running task)
├── TASK_ALREADY_QUEUED         task already has a queued/running attempt
├── TASK_VALIDATION_FAILED      pre-activation issues; message lists them in plain language
├── TASK_CONCURRENCY_LIMIT      global running-attempt cap reached
├── TASK_ATTEMPT_NOT_FOUND      referenced attempt does not exist
├── TASK_DATA_CORRUPTED         task.json / attempt file unreadable or wrong schema
├── TASK_SCHEDULE_UNSUPPORTED   schedule references wait for the Stage 24 scheduler
├── TASK_AGENT_UNAVAILABLE      referenced agent cannot start right now
└── TASK_RETRY_EXHAUSTED        every allowed attempt was made
```

---

## 3. Structured Errors

Errors should have stable error codes.

Example:

```text
PROFILE_NOT_FOUND
PROFILE_ALREADY_RUNNING
ENGINE_UNAVAILABLE
ENGINE_STARTUP_FAILED
NETWORK_CONFIGURATION_INVALID
AUTOMATION_SESSION_FAILED
MCP_PERMISSION_DENIED
STORAGE_ERROR
INVALID_CONFIGURATION
```

---

## 4. Error Flow

Errors should propagate through defined layers:

```text
Browser / System Error
        ↓
Engine / Service
        ↓
Rust Runtime
        ↓
Tauri API
        ↓
Frontend
```

The frontend should receive structured errors rather than raw exceptions.

---

## 5. User-Facing Errors

User-facing messages should explain:

1. What happened.
2. Why it happened when known.
3. What the user can do next.

Example:

```text
Browser could not start.

Chromium failed to initialize.

[Retry] [View Details]
```

Avoid exposing stack traces or internal implementation details by default.

---

## 6. Recovery

Where safe, Keres should attempt recovery from:

- Browser crashes
- Temporary startup failures
- Stale sessions
- Interrupted operations
- Temporary network failures

Recovery must not risk profile corruption or duplicate browser sessions.

---

## 7. Process Failures

If a browser process terminates unexpectedly:

```text
Process Exit
    ↓
Runtime Detects Failure
    ↓
Session Marked Failed
    ↓
Resources Cleaned
    ↓
User Notified
```

Automatic restart should only occur when explicitly supported by the profile or operation.

---

## 8. Validation

Validate inputs before executing operations.

Validate:

- Profile IDs
- Paths
- Configuration
- Network settings
- Engine selection
- Automation requests
- MCP requests

Invalid input must fail safely.

---

## 9. Security Errors

Security-related failures must fail closed.

Examples:

```text
PERMISSION_DENIED
INVALID_CREDENTIAL
UNAUTHORIZED_SESSION
INVALID_RUNTIME_ENDPOINT
PROFILE_ACCESS_DENIED
```

Do not bypass security checks to recover from an error.

---

## 10. Logging

Errors should produce appropriate structured logs while following `LOGGING.md`.

Never include:

- Passwords
- Cookies
- Tokens
- API keys
- Proxy credentials
- Sensitive browser content

---

## 11. Frontend Behavior

The UI must:

- Show meaningful error states.
- Prevent duplicate actions where necessary.
- Preserve valid user input when possible.
- Provide retry or recovery actions where appropriate.
- Avoid leaving the interface in an incorrect state.

---

## 12. No Silent Failure

Every operation must result in a known state:

```text
Success
Failure
Cancelled
In Progress
```

Do not report success when an underlying operation has failed.

---

## 13. Testing

Error handling must be tested for critical operations, including:

- Invalid profiles
- Failed browser launches
- Browser crashes
- Invalid network configuration
- Automation failures
- MCP permission failures
- Storage failures
- IPC failures

---

## 14. Goal

> **Keres should fail safely, explain clearly, recover when possible, and never hide a failure from the user or the runtime.**

```

```
