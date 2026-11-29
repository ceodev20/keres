# ADR-073: Unified Workflow Authoring and Execution Boundary

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-030 (Composio), ADR-037 (compiled workflows), ADR-043 (Rhai script steps),
ADR-049 (proof-before-effects), ADR-070 (Developer Mode)

## Context

Task creation currently has three overlapping surfaces: a human recording, an
agent recording, and a task that references one of them. The visible "New
task" dialog is recording-only and is labelled "New schedule" from every entry
point. Users who are not developers read it as a macro recorder, and the AI
capabilities are hidden behind an "Agent step" button with a developer label.

At the same time Keres already has the right primitives:

- a JSON step model with native playback, healing, frames, tabs, conditions,
  loops, telemetry, and cancellation;
- an AI-authored, dry-run-proved Rhai Script step (a `rhai_block` in effect);
- an AI step that can use browser, file, and Composio tools;
- agent runs captured as replayable recordings via a compiler;
- Composio delivery.

The temptation is to compile every JSON step into Rhai and run one generated
script. That would duplicate and regress the most mature part of the product.

## Decisions

### D1 — One workflow, one timeline

All authoring methods append to the same JSON workflow and the same visual
timeline: record, ask AI, add a smart step, add an AI step, add a manual step,
or start from a template. Modes are starting points, never restrictions.

### D2 — JSON is the source of truth

The workflow is persisted as JSON steps. Standard actions and structured
control flow remain native nodes; Smart steps store verified Rhai source; AI
steps store a prompt and outputs. Nothing is stored only as an opaque script.

### D3 — Determinism boundary

| Node                      | Runtime                                                  | Replay cost            |
| ------------------------- | -------------------------------------------------------- | ---------------------- |
| Action / Control          | Native engine (healing, frames, tabs, telemetry, cancel) | Free                   |
| Smart step (`rhai_block`) | Rhai sandbox with a small browser host API               | Free, zero model calls |
| AI step (`ai_block`)      | Existing AI step loop with browser/file/Composio tools   | Model tokens, tracked  |
| App node                  | Composio with a typed destination                        | Provider cost only     |

AI is never hidden inside a "deterministic" block. Semantic work lives in
explicit AI nodes; logic that can be deterministic lives in Smart steps.

### D4 — Do not replace the engine with full JSON→Rhai

The native interpreter owns action execution and structured control flow.
Compiling every step to Rhai would require reimplementing locator healing,
frame/tab handling, waits, cancellation, and telemetry, and would make
AI-generated control flow harder to inspect and approve.

The JSON→Rhai idea is adopted where it is a strength:

- AI compiles free-form logic into a verified Rhai Smart step at authoring
  time; replay is deterministic.
- A read-only "compiled plan" view (and an optional full-task "eject to raw
  Rhai" workflow for power users) provides the code-level contract.
- Literal full-task Rhai execution is a separate future ADR, not a prerequisite.

### D5 — Smart steps are proved before they are stored

AI receives the picked element's text/HTML/selector, the current variables,
and the exact Keres primitive names. The draft is compiled, statically
checked, and dry-run-proved (reads allowed, mutations blocked), with a bounded
self-correction loop. The stored step carries a plain summary, the verified
source, and a proof hash. Editing the source invalidates the proof.

### D6 — Simple conditions stay native

Conditions such as "element exists", "text contains", or "number is below"
use the structured condition editor and native engine. AI→Rhai is for logic
that does not fit the structured form (multi-action branches, transforms,
parsing, image work).

### D7 — Agents author; workflows execute

An agent may run once to discover a flow ("Describe it"). Its captured
`TaskRecording` is converted into workflow steps; any step that cannot be
converted faithfully becomes an explicit opaque AgentPlan node rather than a
fake card. Scheduled execution runs the workflow, not an undocumented agent
loop. A first-class local executor will remove the current AI-provider
requirement for deterministic replays.

### D8 — Progressive disclosure

Default surfaces show browser, data, AI, and app choices in plain language:
"Simple condition", "Smart step", "AI step", "Send to...". Raw Rhai, selectors,
providers, retries, and tool slugs remain under Advanced / Developer Mode.

## Implementation status (November 2026)

- Recorder **Add logic / AI** with simple condition, Smart step (AI?verified
  Rhai), and AI step is live, with plain step labels and capture ordering.
- **Describe it** authoring is live: prompt + profile ? one visible agent run
  ? captured `TaskRecording` ? Save as task (replayable recording task). Partial
  runs never become tasks.
- **Local replay** is live: a recording task may be owned by the reserved
  `local` executor (`LOCAL_REPLAY_AGENT_ID`) when no AI agent exists. Building
  or scheduling a pure replay no longer requires an AI provider; AI steps still
  fail honestly until one is connected.
- Playwright UI E2E covers Describe -> run -> review -> save against the real
  components with the stubbed Tauri bridge, including a template click.
- **Template gallery** (collect/watch/download/summarize/change-check/form-fill)
  fills the Describe prompt; generic starters, no vendor claims.
- **Agent recording -> editable workflow**: deterministic tool calls convert
  into native steps in the recorder (planning-only calls are skipped and
  counted), opened as a draft for review before saving.
- **Execution plan view**: read-only plan with step start/end hooks, native
  action descriptions, Smart Rhai sources, and AI prompts; explicitly a
  preview, not a standalone script.
- **AI presets**: Summarize / Extract fields / Decide / Draft text / Use an app
  make the AI step and Composio path discoverable.
- Still phased: a full canonical WorkflowDefinition migration (the JSON
  workflow is the source of truth today) and a deterministic in-flow App step
  beyond task delivery plus the guided AI "Use an app" preset.

## Consequences

- The recorder gains a prominent **Add logic / AI** action with three choices:
  simple condition (no AI), Smart step (AI→Rhai), and AI step.
- Smart steps and AI steps show a plain-language label from the user's request.
- Recording drain pauses while an editor sheet is open so inserted logic keeps
  its exact place in the timeline.
- The canonical `WorkflowDefinition`, task decoupling, agent conversion,
  templates, app nodes, and local replay are phased follow-ups; they must reuse
  this boundary rather than introduce a second model.
- Existing human and agent recordings remain replayable; no migration is
  required for this ADR.

## Non-goals

- Replacing the native playback engine with generated Rhai.
- Hiding AI usage or its cost.
- Forcing Rhai on simple conditions.
- Vendor-specific template claims before live validation.
