# Stage 12A — Python Client (`keres-playwright`)

**Status:** Implemented (2026-08)
**Depends on:** Stage 12 — Automation Gateway + `@keres/playwright`
**Companion docs:** `api/PLAYWRIGHT_API.md`, `decisions/ADR-012-playwright-compatibility.md`

---

## Objective

Mirror the TypeScript client as an idiomatic Playwright-Python-style package
over the **same governed wire contract** (`KERES_GATEWAY_V1`). The gateway
already exists; this stage adds a second consumer and proves the protocol is
truly language-agnostic.

```text
Python script
   ↓
keres-playwright  (sync + async facades)
   ↓
Automation Gateway  (loopback WS, KERES_GATEWAY_V1)
   ↓
Keres Automation API → engines (Chromium / Gecko / Camoufox)
```

## Scope decisions (user-approved 2026-08)

| Decision | Choice |
| --- | --- |
| Package name | `keres-playwright` (import `keres_playwright`), PEP 621, src layout |
| API styles | sync **and** async facades |
| Transport | `websockets>=12,<16` (framing delegated — same posture as Rust → tokio-tungstenite) |
| Runtime floor | Python ≥ 3.10; developed/validated on CPython 3.12.10 (installed via winget) |
| Publishing | Deferred to **Stage 17** (npm org + PyPI Trusted Publishing); recorded in STAGES.md |

## Phases

| Phase | Scope | Status |
| --- | --- | --- |
| A | Scaffold `compatibility/python/` (pyproject, README, src layout, py.typed) | Done |
| B | Protocol core: `_protocol.py` frames, `_operations.py` golden builders, `_errors.py` mapping table | Done |
| C | `_transport.py` async `GatewayConnection` + `_resolution.py` endpoint/token discovery | Done |
| D | Public APIs: `async_api.py` native tree; `sync_api.py` blocking facade via private background loop | Done |
| E | Tests: mock gateway (`websockets.serve`) + mappings/errors/resolution/wire/client/sync suites | Done |
| F/G | Docs: this file, PLAYWRIGHT_API.md §2 Python section, README, MEMORY.md; Stage 17 publishing note in STAGES.md | Done |

## Implementation record

### Architecture

- **One async core, two faces.** `Browser`/`Page`/`Locator` are natively async.
  `sync_api.py` runs one dedicated event loop on a daemon thread per connection
  and marshals every call with `run_coroutine_threadsafe(...).result()` — the
  same architectural shape Playwright-Python uses. Locator actions remain
  coroutines in both flavors (Playwright semantics).
- **Golden contract shared with TS.** `_operations.py` builders are pinned by
  tests ported assertion-for-assertion from `test/mappings.test.ts`; both file
  headers cross-reference each other so any wire-shape change touches BOTH
  suites. The Rust integration suite remains server-side contract owner.
- **LocatorSpec = dataclasses** (`Css`, `XPath`, `Text`, `Role`, `Label`,
  `Placeholder`, `TestId`). Bare strings as targets are snapshot element ref
  ids (`{"type":"ref","refId":...}`), mirroring `Locator.from_ref`.
- **Errors**: `KeresError` base + `TimeoutError`, `UnsupportedCapabilityError`,
  `PermissionDeniedError`, `TargetClosedError`, `ProfileError`,
  `ServerBusyError`, `ConnectionError` — same code→class table as TS,
  preserving `exc.code`. Names intentionally shadow builtins inside the
  package namespace (Playwright-Python does the same).

### Files

```text
compatibility/python/
├── pyproject.toml            # deps: websockets>=12,<16 only; [dev]: pytest
├── README.md
├── src/keres_playwright/
│   ├── __init__.py           # top-level `keres` (sync) + error exports
│   ├── _protocol.py          # frames, ErrorShape, ActionResult, AUTH_CORRELATION_ID
│   ├── _errors.py            # hierarchy + from_gateway_error
│   ├── _operations.py        # golden builders + execute/execute_data
│   ├── _resolution.py        # endpoint/token resolution (param > env > endpoint.json)
│   ├── _transport.py         # GatewayConnection: first-frame auth, correlated futures
│   ├── browser.py            # Browser / Context (async)
│   ├── page.py               # Page (async): events, run/run_data, Tier 1–2 ops
│   ├── locator.py            # Locator (async actions)
│   ├── sync_api.py           # SyncBrowser/SyncContext/SyncPage/SyncLocator + keres
│   └── async_api.py          # keres.connect coroutine re-exports
└── tests/
    ├── conftest.py           # asyncio.run helper (no pytest-asyncio dep)
    ├── mock_gateway.py       # websockets.serve gateway + threaded mode for sync tests
    ├── test_mappings.py      # golden shapes == TS (ported 1:1)
    ├── test_errors.py        # folded into test_mappings.py translation class
    ├── test_resolution.py    # explicit > env > discovery file; platform paths
    ├── test_wire.py          # auth/correlation/events/rejection/timeout vs real socket
    ├── test_client.py        # FakeTransport behavior (pages, goto shapes, refs, b64)
    └── test_sync.py          # full-stack sync facade vs real mock gateway
```

### Semantics carried over verbatim

- Profile selection is **explicit and required**; desktop sessions never adopted.
- `browser.close()` is disconnect-only; Keres owns session/profile lifecycle.
- First-frame auth awaiting the `@auth` ack; token never in URLs or logs.
- Endpoint/token resolution order identical to §2 of `PLAYWRIGHT_API.md`.
- Auto-waiting delegated to the Keres wait engine; no second client implementation.

### Validation gate (2026-08)

- `pip install -e ".[dev]"` on CPython 3.12.10 (winget install completed Phase 0).
- **32 pytest tests green** (~1 s): 13 golden/error-mapping, 6 resolution,
  4 wire-vs-real-socket, 10 client-behavior/sync end-to-end.
- Root gates unaffected: `tsc` typecheck re-run green after adding the folder.

## Non-goals

PyPI/npm publishing (Stage 17); remote/non-loopback endpoints; Juggler or
`camoufox-python` launch flows; multiple sessions per runtime; type-stub
generation beyond inline annotations.

## Future work noted

- Live engine gates for the Python path can reuse the planned
  `KERES_TEST_PLAYWRIGHT_*` pattern once Stage 13's runtime lab lands.
- If a third client (e.g. Rust crate) ever appears, promote the shared golden
  shapes into a language-neutral fixture file instead of per-suite ports.
