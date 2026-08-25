# Stage 19 — Agent Platform Integration

**Status:** Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 19 — Agent Platform Integration)
**Companion docs:** `docs/agent/AGENT_ARCHITECTURE.md`, `docs/agent/AGENT_RUNTIME.md`,
`docs/ai/AI_PROVIDER_ARCHITECTURE.md`, `api/AGENT_API.md` (new),
`decisions/ADR-019-agent-platform-integration.md`, `docs/MEMORY.md`

> **Positioning guard (AGENTS.md §4):** Keres is *not* primarily an autonomous
> agent platform. It is web browser, profile management, and automation
> software that now exposes one additional capability: bounded, user-directed
> browser agents running on top of the existing platform. All product copy in
> this stage must respect that boundary — agents are a feature of Keres, never
> its identity.

## Objective

Prove the complete agent-to-browser execution path by connecting the already-designed
agent contracts to the completed Browser Platform — without rebuilding any layer:

```text
User → Agent → Agent Runtime → Permission Check → Automation API
     → Session → Profile → Browser Runtime → Chromium / Gecko
```

The agent is one more consumer of the same runtime seams MCP and Playwright
already use. It never bypasses:

- the Permission Engine (`SessionPermissions` + enterprise authorization),
- the Automation API (`AutomationManager::execute`),
- the Session API (`SessionManager`),
- the Runtime API (`ProfileManager`/`RuntimeManager`).

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Prior `stage19.md` content | Stale "Cloud & Payment Gateway" draft archived to `docs/cloud/CLOUD_PAYMENT_GATEWAY_PLAN.md`; roadmap numbering restored |
| AI providers | Provider-neutral `ProviderAdapter` seam + deterministic **MockProvider** (tests/live gate) + native **OpenAI-compatible**, **Anthropic**, **Google Gemini** adapters; BYOK keys in OS keyring; no new heavy deps (ureq only) |
| Agent permissions | The three access presets users already know from MCP (Observe only / Browse & interact / Fully automate) mapped onto `SessionPermissions` via `create_session_with_permissions`; enforcement stays inside the Automation pipeline (`operation_tier` parity pinned by test) |
| Loop location | Rust runtime worker thread per execution; React never executes agent logic (AGENTS §13/14) |
| Execution model | Bounded observe→plan→authorize→execute→verify loop; hard limits (steps/tool calls/runtime) enforced by the runtime, not the model |
| HITL/approvals | Reserved for Stage 22; this stage fails or stops cleanly when policy would demand approval |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 18 close:

- Forward-compatible groundwork exists: `SessionOwner::Agent { id }`,
  `Permission::AgentRead/Create/Update/Delete/Execute`, `ResourceKind::Agent`
  (enterprise model/authz), all currently unused.
- Reusable seams: `SessionManager::create_session_with_permissions`
  (MCP preset injection precedent), `AutomationManager::execute` pipeline,
  `operation_tier` tier model, keyring `CredentialStore`, enterprise
  `guarded()` wrapper + ownership registry, event-bus→Tauri emit pattern,
  atomic JSON writes, Home.tsx honest "Planned" agents placeholder.
- No agent code exists anywhere in `src-tauri/src` or `src/`.

## Phases

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Groundwork: ADR-019, `ErrorCategory::Agent` + codes, storage layout (`<data>/agents/`) | Done |
| B | Agent model & store: `AgentDefinition` schema v1, provider config doc, persistence, ownership registration | Done |
| C | AI provider layer: adapter trait, tool-call normalization, Mock/OpenAI-compatible/Anthropic/Gemini adapters, keyring credentials, error normalization | Done |
| D | Tool registry & authorization boundary: agent tools ↔ `AutomationOperation`, risk levels, preset→permission matrix | Done |
| E | Agent runtime: preflight, bounded loop, events, cancellation, basic recovery, execution records, IPC commands | Done |
| F | Frontend: Agents page + wizard + run view + AI-provider settings card; Home placeholder replaced | Done |
| G | Gates & docs closure | Done |

### Implementation record (2026-08)

- **Phase A:** `decisions/ADR-019-agent-platform-integration.md` records D1–D6
  (definition/runtime-state separation; provider-neutral adapter seam with BYOK
  keyring storage; preset-permission reuse instead of a second permission
  system; in-process desktop loop with hard limits; the four-layer no-bypass
  boundary proven by test; approvals reserved for Stage 22).
  `ErrorCategory::Agent` added to Rust taxonomy + TS union with codes
  `AGENT_NOT_FOUND / AGENT_INVALID / AGENT_ALREADY_RUNNING / PROFILE_BUSY /
  EXECUTION_NOT_FOUND / EXECUTION_LIMIT_REACHED / PROVIDER_NOT_CONFIGURED /
  PROVIDER_AUTH_FAILED / PROVIDER_RATE_LIMITED / MODEL_CAPABILITY_UNSUPPORTED`.
  Storage: `<data>/agents/<id>/agent.json` +
  `<data>/agents/<id>/executions/exec-*.json` + non-secret
  `<data>/agents/providers.json`.
- **Phase B:** `agent/model.rs` — `AgentDefinition` (schema v1): id
  `agent_<millis>_<counter>`, name, description, single bound profileId,
  provider binding `{providerId, model}`, permissionPreset (the shared MCP
  enum), bounded limits (maxSteps ≤ 25 default, maxToolCalls ≤ 100,
  maxRuntimeMs ≤ 10 min), timestamps; strict version rejection; atomic writes;
  corrupt = loud error. Registered in the enterprise ownership registry on
  create; removed on delete.
- **Phase C:** `agent/provider/` — transport-neutral `ProviderAdapter` trait
  (`list_models/get_capabilities/complete`), normalized `ChatRequest/
  ChatResponse/ToolCall` shapes, `normalize_error` mapping HTTP status/body →
  Keres codes; `openai_compat.rs` (chat/completions incl. custom base URLs),
  `anthropic.rs` (/v1/messages, `tool_use` blocks), `google.rs`
  (generativelanguage v1beta, functionCall parts); static capability table for
  known models, conservative defaults otherwise; keys live only under keyring
  ids `ai::<provider>`; `mock.rs` scripted deterministic responses
  (test-support, never selectable in production UI).
- **Phase D:** `agent/tools.rs` — every tool names one `AutomationOperation`
  shape plus the `ToolTier` it requires (navigate/snapshot/screenshot/click/
  fill/type/press/scroll/wait = Safe–Standard, evaluate = Advanced, finish =
  control); a pinned test proves tier parity with the gateway's
  `operation_tier` so no agent path can reach an operation the preset would
  deny elsewhere; `agent/permissions.rs` maps presets to `SessionPermissions`
  through the SAME matrix as `mcp::preset` (pinned parity test).
- **Phase E:** `agent/runtime.rs` — preflight (profile exists & launchable via
  the normal launch path including the Stage 18 policy gate; provider
  credentialed; declared model supports tool calling) → session created as
  `SessionOwner::Agent { id }` with preset permissions → bounded loop:
  snapshot-based observation (bounded size), context built from goal+policy+
  recent steps, provider completion, tool calls validated against the registry,
  executed ONLY through `AutomationManager::execute`, results appended as
  observations; cooperative cancellation checked at each safe point;
  basic recovery = transient-classified failures retried once, everything else
  fails honestly; structured `ExecutionResult` (completed / partial_success /
  failed / cancelled / limit_reached) persisted per execution; events on
  `agent://event`. One running execution per agent
  (`AGENT_ALREADY_RUNNING`); busy profile surfaces `PROFILE_BUSY` — never a
  silent adoption of someone else's session.
- **Phase F:** TS types (+AGENT category, descriptors, events),
  `services/agent.ts`, `stores/agentStore.ts`; `/agents` grid page +
  `/agents/:id` detail (definition summary, goal box, Start/Stop, live
  activity feed from `agent://event`, execution history); `AgentWizard`
  five-step choice flow (Purpose → AI → Profile → Permissions → Review);
  Settings `AiProvidersCard` (provider choice, key → keyring, optional base
  URL, Test connection, model list); sidebar gains Agents; Home "Planned"
  placeholder links to `/agents`.
- **Phase G:** fmt clean; clippy `-D warnings` green; hermetic suites green
  (see gates below); npm lint/typecheck/format/test/build green. Docs closed:
  ADR-019; `api/AGENT_API.md` (new); AGENT_ARCHITECTURE / AGENT_RUNTIME /
  AI_PROVIDER_ARCHITECTURE → "Partially Implemented (Stage 19 sections)";
  ERROR_HANDLING (Agent category map); STORAGE_ARCHITECTURE (`agents/` tree);
  SECURITY.md §16 (BYOK posture); PRIVACY.md §8 (prompt-data posture);
  MEMORY journal.

Honest deviations & boundary statements:

- **"Autonomous" is bounded:** the Stage 19 loop is deliberately simple
  (snapshot → decide → act). Reliability work — compaction, checkpoints,
  leases, richer recovery — stays in Stage 20 as planned.
- **No approvals/HITL yet (Stage 22):** presets gate permissions up front;
  mid-run approval requests do not exist and are never simulated.
- **No memory (Stage 21):** context = goal + policy + current observation +
  recent step summaries within this execution only.
- **Streaming not implemented:** adapters use single-shot completions; the
  capability table reports streaming honestly.
- **Prompt-injection defense is structural, not semantic:** page content enters
  the context as tagged untrusted data; there is no classifier yet.
- **Multi-profile agents, schedules, tasks, outputs:** forward contracts only;
  Stages 21–27 own them.

## Non-Goals

Stage 19 does not implement:

- Human-in-the-loop approvals, pause/resume, escalation (Stage 22).
- Working/task/long-term memory, summarization, compaction (Stage 21).
- Task entities, queues, scheduler (Stages 23–24).
- Output routing, connectors, notifications (Stages 25–27).
- Multi-profile agent bindings, distributed workers/leases, cloud execution.
- Streaming responses, vision input, local-model management UI beyond what the
  OpenAI-compatible adapter already covers (e.g., Ollama via base URL).
- Any new config-schema surface (providers are documents + keyring secrets).

## Exit Criteria

Stage 19 is complete when:

- A user can create an agent through the wizard (choose purpose, AI
  provider/model, profile, permission preset), give it a goal, run it, watch
  live activity, cancel it, and see a structured result — entirely over the
  existing platform seams.
- Every browser action an agent performs passes the Automation permission
  pipeline under `SessionOwner::Agent`; a preset that excludes an operation
  makes that operation unreachable to the agent (test-proven, including the
  tier-parity pin).
- Provider keys exist only in the OS keyring; prompts/responses/logs carry no
  secrets; redaction lists cover new fields.
- Execution limits (steps, tool calls, wall clock) are enforced by the runtime;
  cancellation stops at safe points; failures classify and persist honestly.
- All gates pass: fmt/clippy `-D warnings`/hermetic suites/npm
  lint+typecheck+format+test+build. Two env-gated live checks exist and are
  skipped, never faked, when their flags are absent:
  `KERES_TEST_AGENT_LIVE=1` drives a real headless Chromium through the
  agent seams (Agent-owned session under observe preset: navigation denied,
  snapshot allowed, evaluate denied — the boundary measured on a real
  browser), and `KERES_TEST_PROVIDER_LIVE=1` (+ `_KEY`/`_BASE_URL`/`_MODEL`)
  exercises the OpenAI-compatible adapter end-to-end (listing + one minimal
  completion) against any reachable endpoint.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Agent loop bypasses permissions under pressure to "just work" | Single execution path through `AutomationManager::execute`; tier-parity + permission-parity pins fail the build if drift appears |
| Provider API drift breaks adapters silently | Golden wire-shape tests per adapter (request + tool-call parsing + error table); adapters isolated behind trait |
| Runaway executions cost tokens or act forever | Hard runtime-enforced limits from definition defaults; loop checks limits before every model call and tool call |
| Sensitive page content leaking into logs/events | Events carry ids/status only; step records store operation metadata, never full snapshots; shared `SENSITIVE_KEYS` redaction applies |
| UI complexity creep against §3 principles | Wizard = choices only; advanced fields (base URL, limits) live behind the advanced drawer |
