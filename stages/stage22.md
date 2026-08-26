# Stage 22 — Agent Permissions & Human-in-the-Loop

**Status:** In progress (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 22 — Permissions / HITL)
**Companion docs:** `docs/agent/AGENT_PERMISSIONS.md`,
`docs/agent/HUMAN_IN_THE_LOOP.md`, `docs/agent/AGENT_AUDIT_ARCHITECTURE.md`
(authoritative contracts), `api/AGENT_API.md`, `decisions/ADR-020-agent-execution-engine.md`
(prior), `decisions/ADR-021-agent-memory-and-context.md` (prior),
`decisions/ADR-022-agent-permissions-and-hitl.md` (new), `docs/MEMORY.md`

> **Positioning guard (AGENTS.md §4):** unchanged. Stage 22 does not create a
> new permission architecture — it implements the centralized ALLOW / DENY /
> ASK gate between autonomous intelligence and browser actions that
> AGENT_PERMISSIONS.md already defines. The Stage 19/20/21 agent stack consumes
> it; nothing else re-implements authorization.

## Objective

Every agent tool call must pass through one **Permission Engine** before it can
reach the Automation API:

```text
Agent → Requested Action → Permission Engine
    ├── ALLOW  → execute (as today)
    ├── DENY   → structured refusal (StepStatus::Denied)
    └── ASK    → Approval Request → human decides
                      ├── approve → re-validate binding → execute
                      └── deny/expiry/cancel → structured refusal
```

Plus user control over live executions: pause, resume, stop, emergency stop —
enforced by the runtime, never dependent on model cooperation.

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Presets | **Ceiling + overlay**: the MCP access preset (`observe_only` / `browse_and_interact` / `fully_automate`) stays the capability ceiling exactly as Stage 19 delegated it; a NEW agent-scoped approval policy (risk → ALLOW/ASK/DENY) layers underneath it. Wizard shows both choices. No second tier vocabulary |
| Domain rules | **Included**: navigation allow/deny host lists on the agent policy; blocked host or non-matching host with a non-empty allow list ⇒ DENY (fail-closed) |
| MCP approvals | **Deferred to Stage 23+**: `-32003 APPROVAL_REQUIRED` stays reserved; MCP keeps its existing shared-boundary tier enforcement (same presets/session permissions). Interactive remote approvals need Tasks/Scheduler context |
| Expiry | **Fixed internal constants** (~5 min default, bounded re-request loop); no configuration surface this stage (AGENTS §40) |

## Honest contract mapping

| Contract concept | Stage 22 reality |
| --- | --- |
| Permission Engine above Automation API | Centralized inside `RunContext::invoke_tool` (the single funnel every browser tool call passes through) — never per-tool branches in the loop |
| Scope hierarchy Global→Org→User→Agent→Task→Session→Action | Local honest subset: app-default policy ← **agent policy** (most restrictive wins). Task scope arrives with Stage 23; org/user scopes arrive with multi-user stages |
| Semantic high-risk actions (`message.send`, `payment.submit`) | **Not reliably detectable** over generic browser ops (`click`/`fill`/`evaluate`). Classification is **tool-level** (+ URL-domain rules for navigate). Documented limitation, revisited when semantic probes exist |
| Risk levels LOW/MEDIUM/HIGH/CRITICAL | Per-tool risk table over the existing catalog; CRITICAL reserved (no agent-reachable system tools today) |
| Unknown action ⇒ ASK | Unknown *tool names* are already rejected (`AGENT_INVALID`); unknown *risk classes* fail closed to ASK |
| Approval binding / action hash | SHA-256 canonical hash over the exact `AutomationOperation`; approval is single-use and re-validated before execution (replay-proof) |
| Policy change during approval | Re-evaluation at resume: a policy now denying the action refuses execution despite the earlier approval |
| Audit events | Funneled into the **existing** enterprise append-only audit store (no second audit architecture) |
| Pause semantics | Effective at loop safe points (between steps). While waiting for a model call or an approval decision, pause takes effect after the wait resolves — documented, not hidden |
| Emergency stop | Existing cooperative cancel + force-resolve of pending approvals + cancellation of the registered in-flight automation action; never requires model cooperation |
| Memory deletion by model (AGENT_PERMISSIONS §40) | Stays **user-only** (Stage 21 behavior); model-initiated delete rides a future approval-capable memory surface |

## Phases

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | ADR-022 | Done |
| B | `agent/policy.rs` + `agent/approvals.rs`: risk classifier, deterministic evaluator, domain rules, request registry | Done |
| C | Runtime integration: approval wait inside `invoke_tool`, state-machine entries for `WaitingForPermission`/`Paused`, pause/resume/stop semantics | Done |
| D | Events, counters, error codes, IPC commands, enterprise-audit funnel, wiring | Done |
| E | Frontend: types/service/store, approval card, wizard approval-policy step | Done |
| F | Hermetic suites (policy units + FakeIo loop + security tests), live-gate extension, gates | Done (hermetic; live gate ready via `KERES_TEST_AGENT_LIVE=1`) |
| G | Docs closure | Done |

### Implementation record (2026-08)

- **Phase A:** `decisions/ADR-022-agent-permissions-and-hitl.md` records D1–D6
  (ceiling+overlay with one permission vocabulary; deterministic pure-function
  evaluation with honest scope subset and tool-level classification;
  single-use SHA-256-bound expiring approvals; centralized enforcement in the
  single tool funnel; audit reuse of the enterprise store with payload-free
  metadata; stop authority independent of model cooperation).
- **Phase B:** `agent/policy.rs` — `ActionClass`×`RiskLevel` classifier over
  the catalog (control-plane tools excluded; unknown fails closed),
  `ApprovalPolicy{preset: safe|balanced|autonomous, overrides, domains}`
  serde-defaulted onto schema v1 (default Balanced), fixed evaluation order
  domain→override→preset, subdomain-aware host rules + hand-rolled URL host
  parser, sanitized() bounds. `agent/approvals.rs` — `ApprovalRequest`
  (incl. `action_hash`), single-use registry (first decision wins atomically,
  replay = `APPROVAL_NOT_FOUND`), cancel-by-execution sweep, oldest-first
  list, clock-authoritative sliced waiter (`await_resolution`), SHA-256
  canonical action hash, secret-screened size-capped previews,
  `PermissionAudit` trait seam (+ NoopAudit for tests).
- **Phase C:** runtime integration — engine runs inside `RunContext::
  invoke_tool` after the unchanged tier gate: DENY → `AGENT_POLICY_DENIED`;
  ALLOW → audited execute; ASK → register + `WaitingForPermission` +
  bounded wait (min(TTL, remaining wall clock)) → outcome events/metrics/
  audit → binding re-hash + fresh policy re-evaluation → execute exactly the
  approved operation or structured refusal. State machine produces both
  reserved states per the pinned table (`ExecutingTool→WaitingForPermission`,
  `Running/ProcessingResult→Paused`); pause gates at loop safe points emit
  ExecutionPaused/Resumed; stop force-resolves approvals + cancels the
  registered in-flight automation action id.
- **Phase D:** `AgentEvent::{ApprovalRequested, ApprovalResolved,
  ExecutionPaused, ExecutionResumed}` (ids + policy labels only);
  `AgentCounters` += approvalsRequested/granted/denied/expired/pauses/
  emergencyStops; six AGENT-category codes wired through the denial
  classifier; IPC `agent_pause/resume/approvals_list/approval_decide`
  (mutations enterprise-guarded); production audit sink closes over
  `EnterpriseManager::record_event`; all commands registered.
- **Phase E:** types/services/store extensions (approvals cache + event-
  driven refresh, pause/resume, describeEvent cases); `ApprovalsCard`
  (what/why/where/effect + preview + Approve/Deny) on the agent page;
  Pause/Resume button beside Stop in the run panel; trace timeline cases;
  wizard Permissions step = access-level choice + approval choice + advanced
  drawer (per-class overrides + allowed/blocked domains); review line and
  agent cards show the policy label; Diagnostics agents readout surfaces
  approval counters when nonzero.
- **F/G gates:** fmt clean; clippy `-D warnings` clean; **1044 Rust hermetic
  green** (+27 vs Stage 21's 1017: policy matrix/domain/hash/preview suites,
  registry first-wins/cancel/waiter units, FakeIo pause/stop-during-pause +
  denial-classification tests, definition round-trips); frontend chain
  lint/typecheck/format/test/build green (**196 TS**, +7: ApprovalsCard suite
  + store approval/pause suites). Live gate `agent_approval_flow_over_real_
  chromium` proves ask→approve→execute AND ask→deny→structured refusal over
  real Chromium (`KERES_TEST_AGENT_LIVE=1 --test-threads=1`).
- **Docs closure:** ADR-022; three contract status headers (AGENT_PERMISSIONS/
  HUMAN_IN_THE_LOOP/AGENT_AUDIT_ARCHITECTURE → Partially Implemented v1.1
  with honest deferral lists); ERROR_HANDLING §2a Stage 22 codes;
  api/AGENT_API.md (commands/types/events/counters/boundary rewritten);
  SECURITY.md §18; PRIVACY.md §6 approvals row; this record; MEMORY.md.

### Round 3 record (2026-08 — merged: wizard UX + workspace tools + Keres Local)

- **Wizard UX:** `ProviderGrid` gained a `detail` slot rendered directly
  beneath the selected tile inside its group grid (`sm:col-span-2`); the
  AgentWizard AI step moved connect-fields + the model picker into it, so the
  model chooser no longer sits below the whole provider grid.
- **Workspace tools** (`agent/workspace.rs`; deps `csv`, `calamine`,
  `rust_xlsxwriter`, `arboard`, `enigo`): `list_files`/`read_file`/
  `write_file`/`read_table`/`write_table` sandboxed to
  `<agents>/<id>/workspace/` (structural + canonicalization path validation,
  5 MB / 500-entry / 200-row×50-col caps, CSV+XLSX read & write);
  `clipboard_write`/`clipboard_read`; `os_click`/`os_type`/`os_key`.
  Enforcement: unlike memory these pass the Permission Engine — new
  `ActionClass {file, clipboard, os_input}`, risk-refined preset bases
  (Safe files ALLOW; Balanced clipboard-write ALLOW + read ASK; `os_input`
  ASK under EVERY preset incl. autonomous, loosened only by explicit
  override); `request_approval` refactored into shared `await_approval` with
  canonical-JSON bindings for local actions; same audit funnel. Tiers: reads
  Safe, writes+clipboard+OS Standard. Old policies parse unchanged
  (serde-defaulted new classes).
- **Keres Local** (`decisions/ADR-023-keres-local-sidecar.md`): keyless
  `keres_local` provider served by a llama-server sidecar with optional
  Qwen2.5-0.5B (~380 MB) and 1.5B (~1 GB) GGUFs (CPU AVX2 first). New
  `sidecar/` module: `manifest.rs` (mirror manifest + pinned-digest streaming
  verify, fail-closed; reuses `engines/common` download/archive/integrity
  helpers) and `mod.rs` (`SidecarManager` — lazy auto-start on first use,
  warm reuse, restart-on-model-mismatch, bounded `/health` readiness, crash
  mark + heal, shutdown order beside MCP/gateway, dynamic loopback port).
  `ProviderKind::KeresLocal` + `connection_for_run`/`ready_for_run`/status
  special-cases; wizard lists only installed models; preflight
  `LOCAL_MODEL_NOT_INSTALLED`. IPC `sidecar_status/install/start/stop`;
  Agents-page `BuiltInAiCard` (runtime install + per-model download,
  Start/Stop, size-honest copy).
- **Gates (round 3):** fmt clean; clippy `--all-targets -D warnings` clean;
  **1075 Rust hermetic green** (+31: workspace path/cap/round-trip suites,
  11 sidecar lifecycle+acquisition tests, policy os_input + back-compat,
  approval binding-hash/preview units); frontend chain
  lint/typecheck/format/test/build green (**205 TS**, +9: BuiltInAiCard +
  ProviderGrid detail-slot).

### Round 4 record (2026-08 — small-model mode: Rust as hands, model as brain)

Goal: make even a 0.5B local model *act*, and stop the snapshot-loop. Driven
by LIVE reproduction on real agents (keres_local qwen2.5-0.5b + ollama_cloud
gemma4) — the smoke harness `real_agents_smoke_over_installed_stack`
(`KERES_TEST_REAL_AGENTS=1`) drives the user's real definitions through the
full production stack (real keyring, real profile, real Chromium, real
sidecar) against the canonical "open Google and click on Sign in" goal.

- **Deterministic scaffolding in `RunContext::observe`**: unchanged pages now
  collapse to marker + always-visible **ref digest** (top-14 interactive
  controls) so targets never leave the freshest message; snapshots render
  **interactive-first**.
- **Goal-intent matcher** (pure Rust): `goal_target_phrases` parses
  "open X / click Y" from the goal; `goal_click_target` finds a UNIQUE
  confident element; hints (`goal_hint`, `goal_navigate_hint`) spoon-feed the
  model the exact ref/URL. **Deterministic click executor**: when the goal
  names a click target, a unique match exists, and policy ALLOWS, the loop
  executes the click itself through the normal permission/audit/step path
  (`plan_auto_action`/`note_auto_action` LoopIo seams; once-only per ref;
  ASK still routes to the human, DENY never fires).
- **Stall breaker**: 3 unchanged turns inject a directive to act-or-finish;
  6 end the run as an honest `partial_success` (no more 25-step/4-minute
  burns). Repeated observations no longer dedupe in the loop core (the
  digest keeps them useful).
- **Lite mode** (declared window ≤ 16k): tools limited to browser actions +
  finish (evidence: 0.5B couldn't pick `navigate` among ~20 tools), specs
  compressed (`lite_description`/`lite_parameters`), compact prompt that
  forces "EXACTLY ONE tool call", 512-token completions, temperature 0.1 on
  every agent turn. Sidecar: `--jinja` (native Qwen tool template), `-c 16384`,
  declared window 16384. Strict grammar (`response_format json_schema`)
  shipped but OFF by default (`KERES_LOCAL_GRAMMAR=1`) — it confused the 0.5B
  in live tests.
- **Live-proven fixes**: schemeless URLs auto-prefixed `https://`
  (`normalize_navigate_url`); snapshot no longer pre-filters by
  interactive/visible (backend returned ZERO elements in headless → refs and
  the auto-clicker were starved); observe() retries a null snapshot up to 4×.
- **Gates (round 4):** fmt clean; clippy `-D warnings` clean; **1086 Rust
  hermetic green** (+11: stall-breaker, matcher, navigate-hint, auto-action,
  lite, digest/render tests). Live smoke PASSED on both real agents: keres_local
  auto-clicked the Sign-in element (`click completed`); gemma4 ran to
  **Completed** with 10 successful clicks. Environment caveat observed: this
  host's DNS to Google is flaky (Chrome `net error -2`), so Google loads
  intermittently; the machinery is proven against stable pages regardless.

### Round 5 record (2026-08 — local-model speed + deterministic completion)

Goal: make the LOCAL model (Qwen2.5-0.5B on a 2-core CPU) work as well as
cloud gemma4 — i.e. accurate AND fast. Live measurement showed 43-58 s per
model turn: generation hit the old 512-token cap at ~10 tok/s on 2 cores,
and prompt-eval is slow there too. Fixes:

- **Deterministic fast path** (biggest win): `plan_auto_action` now plans
  NAVIGATE too (goal names a host we're not on → auto-navigate, policy-ALLOW
  only, once-per-URL), and the loop **skips the model call** when an auto
  action succeeded (`continue`). For simple explicit goals ("open X and
  click Y") the ENTIRE task is deterministic: auto-navigate → snapshot →
  auto-click → deterministic finish — **zero model calls**. Measured live:
  keres_local "open Google and click on sign in button" →
  **Completed in 12.3 s, 2 steps** (was ~90 s, was ~3 min partial_success).
  Failed/denied auto actions fall through to the model; once-only guards
  prevent replanning loops; steps/limits still enforced.
- **Deterministic completion**: after a successful auto-click on the goal's
  explicit target, the run finishes properly (`FinishedWithSummary`,
  success=true) with a clean summary instead of the 0.5B's garbled prose
  ending in `partial_success`.
- **Speed knobs**: `LITE_MAX_TOKENS` 512 → **160** (one tool call fits; the
  cap was the dominant latency — 512 tokens ≈ 50 s at 10 tok/s); compact
  `render_snapshot_lite` observation (~600 chars) for lite mode; sidecar
  launch flags `--mlock`, `--threads/--threads-batch <n>`, `-ub 1024` for
  few-core hosts; lite prompt now teaches the finish JSON.
- **Harness**: `KERES_TEST_REAL_AGENTS_ONLY` supports `provider:keres_local`
  / `provider:ollama_cloud` filters; `KERES_TEST_REAL_AGENTS_GOAL` override.
- **Gates (round 5):** fmt clean; clippy `-D warnings` clean; **1087 Rust
  hermetic green** (+1: lite-observation compactness). Live keres_local smoke
  PASSED at **Completed in 12.3 s** (auto-navigate → auto-click → finish).

## Exit criteria (vision §Exit → verification)

- Protected actions cannot execute without permission evaluation (tier gate +
  policy gate both precede every `automation.execute`; FakeIo + pipeline tests).
- Policies are created as choices (Safe/Balanced/Autonomous + advanced rules)
  and evaluated deterministically (pure-function unit suite).
- ASK resolves end-to-end: request → event → IPC decision → binding check →
  execution (hermetic loop test + live gate).
- Approvals are single-use, bound by action hash, expire on a fixed clock, and
  cannot be reused across agents/profiles/executions (security tests).
- Pause/resume/stop/emergency-stop work from IPC independent of the model
  (loop suites incl. stop-during-wait).
- Domain allow/deny rules deny before execution (evaluator units).
- Denials remain structured (`StepStatus::Denied`, distinct stable codes) and
  bounded re-request loops prevent approval spam.
- Every permission-sensitive event lands in the enterprise audit store;
  counters make volume observable; traces stay metadata-only.
- MCP path unchanged this stage (documented deferral; code stays reserved).

## Explicit non-goals

Interactive MCP/Gateway approvals (23+) · task-scoped policies (23) ·
semantic action detection · time-window permissions · rate quotas beyond
existing limits · approval persistence across app restarts (executions die
with the process anyway; decisions persist via audit + records) · bulk/quorum
approvals · delegation · escalation chains · notification-connector delivery ·
model-facing memory deletion · cloud/server surfaces · CLI/PWA surfaces.

---
_Historical vision document replaced 2026-08 by this phased plan
(stage13/14/20/21 pattern). The original 32-section text remains the contract
of record via `docs/agent/AGENT_PERMISSIONS.md`, `HUMAN_IN_THE_LOOP.md`, and
`AGENT_AUDIT_ARCHITECTURE.md`._
