````markdown
# Keres Browser — Testing

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Testing Principles

Keres must be tested at multiple levels.

```text
Unit
  ↓
Integration
  ↓
Runtime
  ↓
End-to-End
```
````

A feature is not complete because it compiles.

---

## 2. Unit Tests

Test individual components in isolation.

Examples:

- Profile validation
- Configuration
- Storage operations
- Runtime state
- Network configuration
- Error handling
- Permission checks

---

## 3. Integration Tests

Test interactions between Keres components.

Examples:

- Profile Manager + Storage
- Runtime + Profile Manager
- Runtime + Engine Manager
- Automation + Browser Engine
- MCP + Automation API
- Tauri API + Rust Runtime

---

## 4. Runtime Tests

Verify real browser lifecycle behavior.

Test:

- Browser launch
- Browser shutdown
- Profile loading
- Profile isolation
- Process monitoring
- Crash handling
- Session management
- Engine selection

---

## 5. Browser Tests

Both engines must be tested independently.

### Chromium

Test:

- Startup
- Profile persistence
- Automation
- Network configuration
- Browser functionality

### Gecko

Test:

- Startup
- Profile persistence
- Automation
- Network configuration
- Browser functionality

---

## 6. Profile Isolation Tests

Verify that profiles cannot accidentally share:

- Cookies
- Local storage
- Sessions
- Preferences
- Extensions
- Authentication state

Isolation tests are mandatory for profile-system changes.

---

## 7. Automation Tests

Test supported operations such as:

```text
Navigate
Click
Type
Fill
Scroll
Snapshot
Screenshot
Wait
Session management
```

Test both supported engine protocols where applicable.

---

## 8. MCP Tests

Test:

- MCP startup
- Tool discovery
- Tool schemas
- Permission enforcement
- Profile access
- Browser operations
- Invalid requests
- Unauthorized requests
- Session lifecycle

---

## 9. Security Tests

Test:

- IPC validation
- Profile isolation
- Permission boundaries
- Credential protection
- Sensitive-data handling
- Local endpoint exposure
- Process ownership validation

Security tests must be included whenever security-sensitive functionality changes.

---

## 10. UI Tests

Test critical user workflows:

```text
Create Profile
    ↓
Configure
    ↓
Launch
    ↓
Browse
    ↓
Stop
```

Also test:

- Profile deletion
- Error states
- Settings
- AI access
- Multiple active profiles

---

## 11. Cross-Platform Testing

Critical workflows should be tested on:

- Windows
- macOS
- Linux

Platform-specific failures must be isolated rather than worked around with platform-specific hacks.

---

## 12. Regression Testing

Existing functionality must be tested after changes to:

- Browser engines
- Runtime
- Profiles
- Automation
- MCP
- Storage
- Networking

### 12.1 Compatibility & Detection Lab (Stage 13)

The lab (`src-tauri/src/lab/`, test-only module — see `ADR-013`) is Keres'
regression laboratory. It measures observable browser behavior across
Chromium, Gecko, and Camoufox through the same sessions/Automation API that
production uses, and never ships in the binary.

What it measures:

- Browser API compatibility (scripting, storage, Intl, canvas, WebGL, WebRTC,
  permissions)
- Declared-vs-observed identity conformance per engine, driven by each
  engine's honest capability matrix (`Supported` ⇒ hard assert, `Partial` ⇒
  warning, `Unsupported` ⇒ record-only)
- Cross-profile cookie isolation (CRITICAL — release-blocking)
- In-browser network reachability through the fixture origin
- The Stage 10 automation contract per engine
- Camoufox `CAMOU_CONFIG` masking conformance against a real runtime
  (`engines/gecko/camoufox/README.md` §6 gate)

How to run:

```text
cargo test                                   # hermetic lab logic only (CI default)
KERES_TEST_LAB=1 cargo test                  # full live matrix vs resolvable engines
KERES_TEST_LAB=1 KERES_TEST_LAB_ENGINES=camoufox cargo test   # single engine
KERES_TEST_LAB_BASELINE_DIR=<dir> …          # diff against / record baselines
KERES_TEST_RESEARCH=1 KERES_TEST_RESEARCH_URLS=<urls> cargo test   # research harness
```

Rules:

- Live gates skip loudly when no engine is resolvable; tests never fake success.
- Reports land in `%TEMP%\keres-lab-report.json` / `.md` (machine + human);
  there is deliberately no composite score.
- Findings at FAIL status fail the gate; `Unsupported` and
  `ExpectedDifference` results do not.
- Baseline diffs classify regressions by severity; profile-isolation failures
  BLOCK releases.

---

## 13. Performance Testing

Measure where relevant:

- Application startup
- Profile launch time
- Browser launch time
- Memory usage
- CPU usage
- Automation latency
- Concurrent profile performance

---

## 14. Failure Testing

Test expected failures such as:

- Missing browser binary
- Browser crash
- Invalid profile
- Invalid configuration
- Network failure
- Port conflict
- Storage failure
- MCP permission denial

Keres must fail safely and leave the system in a valid state.

---

## 15. Definition of Test Completion

A feature is test-complete when:

- Relevant unit tests pass.
- Relevant integration tests pass.
- Critical workflows pass.
- Security implications are tested.
- Existing functionality remains intact.
- Acceptance criteria are satisfied.

> **Tests must verify real behavior, not simply confirm that code executes without errors.**

---

## Stage 31 Addendum - Cloud Test Matrix

Hermetic (server):
- duplicate cron ticks never duplicate an occurrence
- overlapping schedules queue on the running machine
- missed occurrences follow SKIP
- lease expiry fails the job and stops the machine
- entitlement gate rejects Free accounts

Runner (Linux CI):
- bundle install rejects traversal and plaintext without dev opt-in
- runner exits after an empty claim
- forced termination leaves no orphan browser
- SIGTERM reports or leaves a recoverable lease

End-to-end (staging):
- one managed account, one profile, one scheduled task, one wake
- machine stops after the run
- usage ledger matches wall-clock minutes
- remote login flushes cookies and sleeps the machine

## Playwright UI E2E — Create task → Describe it (ADR-073)

Command:

```powershell
npm run e2e:describe
```

What it proves: the real React app is booted with the guide harness's stubbed
Tauri bridge, the Workflows page opens the **Describe it** dialog, a prompt runs
against a simulated agent, the captured recording is reviewed, and **Save as
task** creates and activates a replay task. A screenshot lands in
`artifacts/e2e/describe-task.png`.

Requirements:

- system Google Chrome (override with `KERES_E2E_CHROME`), or set
  `KERES_E2E_HEADLESS=0` to watch it;
- the `describe` fixture variant in `scripts/guide-shots/harness.mjs`
  (`agent_run`, `agent_running`, `agent_execution_get`, `recording_list`,
  `task_create`, `task_activate`).
- The harness fails the run if any Tauri command is missing from the fixtures,
  so UI drift cannot pass silently.

Unit-level coverage remains in `DescribeTaskDialog.test.tsx` (success, no
provider, failed run) and `NewTaskDialog.test.tsx` (local replay with no
provider).
