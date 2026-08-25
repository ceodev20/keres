# AGENT_API.md

**Status:** Implemented (Stage 22)
**Stability:** Stable within Stages 19–22; additive changes only
**Channel:** Tauri IPC (`invoke`) + `agent://event`

---

## 1. Scope

The agent surface lets the desktop app create bounded browser agents, run
them with a goal, observe live progress (state-machine phases), cancel them,
and read finished-run history plus sanitized step-level traces. AI provider
credentials are managed here too (BYOK).

Agents are one capability of Keres — never a second runtime. Every browser
action an agent performs flows through the same Session → Automation
pipeline as MCP and Playwright.

---

## 2. Commands

All requests use camelCase; errors serialize as `KeresErrorDto` (category
`AGENT` unless noted).

### Agents

| Command                        | Args                                                                                                                           | Returns                                                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------ |
| `agent_list`                   | —                                                                                                                              | `AgentSummary[]`                                                                           |
| `agent_get`                    | `agentId`                                                                                                                      | `AgentDefinition`                                                                          |
| `agent_create`                 | `request: { name, description?, profileId, providerId, model, permissionPreset, approvalPolicy?, observationLevel?, limits? }` | `AgentDefinition`                                                                          |
| `agent_update`                 | `agentId`, `request` (same shape)                                                                                              | `AgentDefinition`                                                                          |
| `agent_delete`                 | `agentId`                                                                                                                      | `void` (refused while running)                                                             |
| `agent_run`                    | `agentId`, `goal`                                                                                                              | `ExecutionDescriptor` (returns immediately)                                                |
| `agent_cancel`                 | `executionId`                                                                                                                  | `void` (cooperative stop; force-resolves pending approvals + cancels the in-flight action) |
| `agent_running`                | —                                                                                                                              | `ExecutionDescriptor[]`                                                                    |
| `agent_pause` _(22)_           | `executionId`                                                                                                                  | `void` (no new actions until resumed)                                                      |
| `agent_resume` _(22)_          | `executionId`                                                                                                                  | `void`                                                                                     |
| `agent_approvals_list` _(22)_  | —                                                                                                                              | `ApprovalRequest[]` oldest-first                                                           |
| `agent_approval_decide` _(22)_ | `request: { approvalId, approve }`                                                                                             | `ApprovalRequest` (first decision wins)                                                    |
| `agent_executions`             | `agentId`                                                                                                                      | `ExecutionRecord[]` newest-first                                                           |
| `agent_execution_get`          | `agentId`, `executionId` _(Stage 20)_                                                                                          | `ExecutionRecord`                                                                          |
| `agent_execution_trace`        | `agentId`, `executionId` _(Stage 20)_                                                                                          | `TraceEvent[]` (torn lines skipped)                                                        |

Types:

```ts
type AgentProviderKind = "mock" | "openai_compatible" | "anthropic" | "google";
// "mock" is refused by production IPC (test fixture + gated live check only).

type ObservationLevel = "standard" | "minimal";

interface AgentLimits {
  maxSteps: number;
  maxToolCalls: number;
  maxRuntimeMs: number;
  /** Shared budget for provider retries + session reconnects (Stage 20). */
  maxRetries: number; // default 2, ceiling 10
  retryDelayMs: number; // default 1000, ceiling 30000; exponential backoff capped at 10 s
}

interface AgentSummary {
  id: string;
  name: string;
  description: string;
  profileId: string;
  providerId: AgentProviderKind;
  model: string;
  permissionPreset: McpAccessPreset;
  approvalPolicy: ApprovalPolicy; // Stage 22
  createdAtMs: number;
  updatedAtMs: number;
}
type AgentDefinition = AgentSummary & { limits: AgentLimits; observationLevel: ObservationLevel };

// --- Stage 22: approval policy (layers UNDER the preset ceiling) ------------
type ApprovalPreset = "safe" | "balanced" | "autonomous"; // default: balanced
type PermissionDecision = "allow" | "ask" | "deny";

interface ApprovalPolicy {
  preset: ApprovalPreset;
  /** Per-class overrides; absent keys follow the preset base. */
  overrides?: {
    observe?: PermissionDecision;
    navigate?: PermissionDecision;
    interact?: PermissionDecision;
    script?: PermissionDecision;
  };
  /** Navigation host rules. Blocked always wins; a non-empty allowed list
   *  denies every unmatched host (subdomains count as the same site). */
  domains?: { allowed: string[]; blocked: string[] };
}

/** One pending human-approval request. `preview` is size-capped,
 *  secret-screened display text — never page dumps or credentials. */
interface ApprovalRequest {
  id: string;
  executionId: string;
  agentId: string;
  profileId: string;
  tool: string;
  actionClass: "observe" | "navigate" | "interact" | "script" | "unknown";
  risk: "low" | "medium" | "high" | "critical";
  reason: string;
  preview: string | null;
  actionHash: string; // SHA-256 binding over the exact operation
  createdAtMs: number;
  expiresAtMs: number; // fixed 5-minute TTL
}

interface ExecutionDescriptor {
  executionId: string;
  agentId: string;
  status: "running";
  /** Live state machine phase. */
  phase:
    | "initializing"
    | "running"
    | "waiting_for_model"
    | "waiting_for_permission" // Stage 22: suspended on an approval request
    | "executing_tool"
    | "processing_result"
    | "recovering"
    | "paused"; // Stage 22: user pause at safe points
}

interface TraceEvent {
  seq: number;
  tsMs: number;
  kind:
    | "started"
    | "phase"
    | "observation"
    | "model_completed"
    | "tool_requested"
    | "tool_completed"
    | "tool_failed"
    | "tool_denied"
    | "recovery_started"
    | "recovery_completed"
    | "approval_requested" // Stage 22 (tool + risk + approval id)
    | "approval_resolved" // Stage 22 (outcome + approval id)
    | "paused" // Stage 22
    | "resumed" // Stage 22
    | "finished";
  phase?: string;
  tool?: string;
  status?: string;
  durationMs?: number;
  errorCode?: string;
  targetId?: string;
}

interface ExecutionRecord {
  executionId: string;
  agentId: string;
  agentName: string;
  goal: string;
  status: "completed" | "partial_success" | "failed" | "cancelled" | "limit_reached" | "timed_out"; // distinct since Stage 20
  startedAtMs: number;
  finishedAtMs: number;
  steps: {
    seq: number;
    tool: string;
    status: "completed" | "failed" | "denied";
    errorCode: string | null;
    durationMs: number;
  }[];
  resultSummary: string | null;
  failure: { category: FailureCategory; code: string | null; message: string } | null;
  limitHit: string | null;
}
```

Guarantees:

- One running execution per agent (`AGENT_ALREADY_RUNNING` otherwise); at
  most **3** executions process-wide (`EXECUTION_LIMIT_REACHED` otherwise).
- A busy bound profile surfaces `PROFILE_BUSY`; sessions are never adopted.
- Limits are enforced by the runtime before every model/tool call and can
  never be waived by the model. Deadline exhaustion reports `timed_out`
  (never folded into other outcomes).
- Recovery shares one bounded retry budget between provider transport
  failures and session interruptions; side-effecting browser actions are
  never auto-retried — their errors return to the model as observations.
- Completion is validated: `finish(success=true)` after zero successful
  actions while failures exist downgrades to `partial_success`.
- Step records and traces carry metadata only — never page content,
  prompts, or credentials. Traces are written _during_ the run, so a crash
  leaves a partial trace and never a fabricated record.
- Old v1 definitions (without the two new limit fields / observation level)
  parse unchanged via serde defaults.

### AI providers (BYOK — opencode-style catalog)

| Command                    | Args                                        | Returns                                                                                       |
| -------------------------- | ------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `ai_provider_status`       | —                                           | `AdapterStatus[]` — one entry per selectable provider (configured flag + models + last error) |
| `ai_provider_configure`    | `request: { providerId, apiKey }`           | `void` — key lands in the OS keyring, never returned                                          |
| `ai_provider_disconnect`   | `providerId`                                | `void`                                                                                        |
| `ai_provider_test`         | `providerId`                                | `string[]` model ids (auth check; no tokens billed)                                           |
| `ai_provider_set_base_url` | `request: { providerId, baseUrl?: string }` | `void` — optional non-secret override; must be http(s)                                        |

**Catalog (Stage 22 UX round):** every OpenAI-compatible cloud provider is a
first-class choice with a BUILT-IN default endpoint, so setup is
key-only (`openai`, `openrouter`, `xai`, `groq`, `deepseek`, `mistral`,
`together`, `fireworks`, `ollama_cloud`) alongside native `anthropic` and
`google`. Local runtimes (`ollama_local`, `lm_studio`, `vllm`) come with
pre-filled loopback endpoints and need NO key (a harmless placeholder is
stored so credential plumbing stays uniform). `openai_compatible` remains the
explicit custom/self-hosted escape hatch requiring a URL. Model lists are
discovered live from each provider once connected — nothing is hard-coded.
Resolution order per call: providers.json override → built-in default →
adapter native default.

Keys live under keyring service `com.keres.browser`, ids `ai::<provider>`.
Provider settings documents (`<data>/agents/providers.json`) never hold
secrets. Provider completion calls honor a request-scoped timeout derived
from the execution's remaining wall clock (ADR-020 D3).

The UI surface for this lives on the **Agents page** (provider chips +
opencode-style connect flow); Settings no longer hosts it.

### Agent memory (Stage 21, ADR-021)

| Command               | Args                                                | Returns                                                             |
| --------------------- | --------------------------------------------------- | ------------------------------------------------------------------- |
| `agent_memory_list`   | `agentId`                                           | `MemoryItem[]` newest-first (expired items swept as a side effect)  |
| `agent_memory_add`    | `agentId, request: { content, kind?, importance? }` | `MemoryItem` — user-authored (`source=user`, confidence `explicit`) |
| `agent_memory_delete` | `agentId, memoryId`                                 | `boolean` — `false` for already-unknown ids, never an error         |
| `agent_memory_clear`  | `agentId`                                           | `number` items removed ("forget everything")                        |

Guarantees:

- Memory exists only when the definition's `memoryPolicy.enabled` is true;
  every write path (user notes included) is refused otherwise with
  `AGENT_MEMORY_DISABLED`.
- Model-facing tools are exactly two, both Safe tier: `memory_search`
  and `memory_save`. Saves are _proposals_ passing one admission gate:
  size ≤ 2000 chars → secret-pattern rejection (`AGENT_MEMORY_SECRET_REJECTED`)
  → per-execution rate limit (10, `AGENT_MEMORY_RATE_LIMITED`) → exact-duplicate
  reinforcement instead of accumulation → capacity cap 200/agent
  (`AGENT_MEMORY_LIMIT_REACHED`). Agent saves record `source=agent,
confidence=inferred`; the model can never delete.
- Retrieval is keyword + metadata ranking (overlap × importance × recency
  half-life × confidence), top-8 under a 1024-token slice appended to the
  goal message inside a `<retrieved_memory>` block that carries the
  "context, not authority" line. Retrieval failure degrades to empty — it
  never fails a run.
- History compaction condenses large evictions via ONE bounded provider
  call; any failure falls back to the static `[earlier steps summarized]`
  marker. Summarization never consumes the retry budget.
- Storage: `<data>/agents/<id>/memory/items.json`, schema v1, atomic writes;
  corruption surfaces as `AGENT_MEMORY_DATA_CORRUPTED`, never a silent
  rewrite. Retention presets: `days_30` (default) / `days_90` / `permanent`;
  expiry is deterministic and swept lazily plus at startup.
- Deletion by the model does not exist until Stage 22 approvals own it.

### Agent workspace tools (round 3, ADR-023 + policy extension)

Host-side tools. Unlike memory they pass through the permission engine
(ALLOW / ASK / DENY), so their tiers + risk classes matter:

| Tool              | Tier     | Class     | Risk     | Default (safe / balanced / autonomous)          |
| ----------------- | -------- | --------- | -------- | ----------------------------------------------- |
| `list_files`      | Safe     | file      | Low      | allow / allow / allow                           |
| `read_file`       | Safe     | file      | Low      | allow / allow / allow                           |
| `read_table`      | Safe     | file      | Low      | allow / allow / allow                           |
| `write_file`      | Standard | file      | Medium   | allow / allow / allow                           |
| `write_table`     | Standard | file      | Medium   | allow / allow / allow                           |
| `clipboard_write` | Standard | clipboard | Medium   | ask / allow / allow                             |
| `clipboard_read`  | Standard | clipboard | High     | ask / ask / allow                               |
| `os_click`        | Standard | os_input  | Critical | ask / ask / ask (only explicit override allows) |
| `os_type`         | Standard | os_input  | Critical | ask / ask / ask (only explicit override allows) |
| `os_key`          | Standard | os_input  | Critical | ask / ask / ask (only explicit override allows) |

Sandbox contract: `<data>/agents/<id>/workspace/`. Absolute paths, `..`
traversal and symlink escapes refuse structurally; reads cap at 5 MB and
500 listed entries; table reads return ≤ 200 rows × 50 columns with honest
totals and a `truncated` flag. CSV and XLSX are read (calamine) and written
(csv crate / rust_xlsxwriter). Clipboard and OS input operate on the real
system surface; OS input defaults to ASK under EVERY preset because it leaves
the browser sandbox entirely.

### Built-in local model (round 3, ADR-023)

| Command           | Args                  | Returns                                                                      |
| ----------------- | --------------------- | ---------------------------------------------------------------------------- |
| `sidecar_status`  | —                     | `{ binaryInstalled, sidecarTag, models[], runtimeState, port, loadedModel }` |
| `sidecar_install` | `request: { target }` | fresh status — `target` = `"binary"` or `"model:<id>"`                       |
| `sidecar_start`   | —                     | live `/v1` endpoint string                                                   |
| `sidecar_stop`    | —                     | —                                                                            |

`ProviderKind::keres_local` ("Keres Local (built-in)") appears in
`ai_provider_status` as configured once at least one model is installed; the
wizard lists only installed models. Preflight fails with
`LOCAL_MODEL_NOT_INSTALLED` until artifacts exist. The sidecar binds
`127.0.0.1` on a dynamic free port, starts lazily on first use, stays warm
across runs, and restarts with the requested model on a mismatch. Acquisition
verifies streaming sha256 against the pinned Keres mirror manifest, fail-closed
(ADR-023 D2).

---

## 3. Events — `agent://event`

```ts
type AgentEventPayload =
  | { type: "EXECUTION_STARTED"; executionId; agentId; profileId }
  | { type: "PHASE_CHANGED"; executionId; phase } // Stage 20
  | { type: "TURN_STARTED"; executionId; seq }
  | { type: "OBSERVATION_CREATED"; executionId; seq; level } // Stage 20
  | { type: "MODEL_COMPLETED"; executionId; seq; durationMs } // Stage 20
  | { type: "STEP_FINISHED"; executionId; seq; tool; status; durationMs }
  | { type: "TOOL_REQUESTED"; executionId; seq; tool } // Stage 20
  | { type: "RECOVERY_STARTED"; executionId; attempt } // Stage 20
  | { type: "RECOVERY_COMPLETED"; executionId; attempt; outcome } // Stage 20
  | { type: "EXECUTION_FINISHED"; executionId; agentId; status; errorCode }
  | { type: "MEMORY_SAVED"; executionId; agentId; memoryId; created } // Stage 21
  | { type: "MEMORY_DENIED"; executionId; agentId; reasonCode } // Stage 21
  | { type: "MEMORY_DELETED"; agentId; memoryId } // Stage 21
  | { type: "MEMORY_CLEARED"; agentId; count } // Stage 21
  | { type: "APPROVAL_REQUESTED"; executionId; agentId; approvalId; tool; risk; reason } // Stage 22
  | { type: "APPROVAL_RESOLVED"; executionId; agentId; approvalId; outcome } // Stage 22: approved|denied|expired|cancelled
  | { type: "EXECUTION_PAUSED"; executionId } // Stage 22
  | { type: "EXECUTION_RESUMED"; executionId }; // Stage 22
```

Payloads carry identifiers and statuses only. Goals, prompts, model output,
page content, memory item content, AND approval previews are intentionally
excluded so the event channel cannot leak sensitive data (AGENTS.md §22).
The same events mirror
into per-execution JSONL traces under
`<data>/agents/<id>/executions/<exec>.trace.jsonl`
(newest 20 retained per agent).

Agent counters ride `metrics_snapshot.agents` (counts and token sums only):
started/completed/partialSuccess/failed/cancelled/timedOut/limitReached/
modelCalls/toolCalls/retries/inputTokens/outputTokens, the Stage 21
memoryWrites/memoryReads/memoryDeletes/memoryDenied/historySummaries, and the
Stage 22 approvalsRequested/approvalsGranted/approvalsDenied/
approvalsExpired/pauses/emergencyStops.

---

## 4. Permission boundary (Stage 22, ADR-022)

An agent's authority is two layers, evaluated in order:

1. **Ceiling** — the access preset chosen at creation (same three presets as
   MCP access). The mapping to `SessionPermissions` is the shared matrix in
   `mcp::preset`; a pinned test keeps both surfaces in lockstep. Tool tiers
   mirror `operation_tier`; tools above the live preset are not even offered
   to the model, and the pipeline denies them underneath regardless.
2. **Approval policy** (`approvalPolicy`, default `balanced`) — every
   ceiling-authorized browser action is classified by risk and resolved by a
   deterministic pure function:
   - domain rules first (blocked ⇒ deny; non-empty allow list denies the rest),
   - then per-class overrides,
   - then the preset base matrix
     (`safe`: observe+navigate run / interact+script ask;
     `balanced`: script asks; `autonomous`: all run).

Resolution:

- **ALLOW** → executes immediately through the automation pipeline.
- **DENY** → structured refusal (`AGENT_POLICY_DENIED`), recorded as a
  `denied` step; never executed.
- **ASK** → an `ApprovalRequest` is registered (single-use, SHA-256-bound to
  the exact operation, fixed 5-minute TTL, max 12 requests per execution) and
  the execution suspends in phase `waiting_for_permission`. The desktop UI
  shows what/why/where/effect plus a secret-screened preview. A decision via
  `agent_approval_decide` resumes the run: approve re-validates the binding
  AND re-evaluates policy before executing exactly the approved action; deny/
  expiry/cancel return stable refusal codes (`AGENT_APPROVAL_DENIED`,
  `AGENT_APPROVAL_EXPIRED`, `AGENT_APPROVAL_CANCELLED`) as denied steps.

Control-plane tools (`finish`, `memory_search`, `memory_save`) bypass the
engine — they never touch the browser.

Workspace tools (round 3) execute on the HOST beside the loop and DO pass
through the engine — they are risky, so unlike memory they resolve ALLOW /
ASK / DENY exactly like browser actions:

- `list_files`, `read_file`, `read_table` — Safe tier; sandboxed to this
  agent's workspace (`<agents>/<id>/workspace/`), traversal-proof, capped.
- `write_file`, `write_table` — Standard tier; same sandbox.
- `clipboard_write` / `clipboard_read` — Standard tier; read is High risk
  (users paste secrets) so it asks under `safe` and `balanced`.
- `os_click`, `os_type`, `os_key` — Standard tier; leave the browser sandbox
  entirely, so every preset ASKs by default — only an explicit per-class
  override (`os_input`) can loosen it.

Approval bindings for local actions hash the tool name + canonical argument
JSON (same single-use/expiry semantics as browser operations); previews show
the file/action, never long payloads or secret-shaped content.

Control commands:

- `agent_pause` takes effect at loop safe points (no new actions start); a
  model call or approval wait already in flight finishes first — documented,
  not hidden.
- `agent_cancel` stops at the next safe point AND force-resolves pending
  approvals (their waiters wake with `cancelled`) AND cancels the in-flight
  automation action at its own safe point. Stop authority never depends on
  model cooperation.

MCP/Gateway keep their existing tier enforcement over the same shared preset
matrix; interactive remote approvals remain reserved (`-32003`) until Tasks
and Scheduler exist. Every permission-sensitive event lands in the enterprise
audit store (ADR-022 D5).
