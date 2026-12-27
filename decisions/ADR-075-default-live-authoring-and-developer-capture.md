# ADR-075: Default Live Authoring and Developer-Only Recorder

**Status:** Accepted, implemented (incremental)
**Date:** November 2026
**Related:** ADR-070 (Developer Mode), ADR-073 (unified authoring), ADR-074
(canonical workflows), ADR-043/049 (Rhai proof)

## Context

Recorder-first UX made the product read as a macro recorder even though Keres
can author browser work from plain language. Capture remains valuable, but it
should not be the default authoring surface.

## Decisions

1. **Default authoring is prompt-first.**
   - No global Capture action.
   - No default "Do something on the page" or manual App step.
   - One composer: outcome prompt + scope (whole page / element / no page).
   - Keres decides between native, Smart/Rhai, App, and AI judgment.

2. **Capture is default; the full recorder is Developer Mode-only.**
   - Capture button, capture setup, pill, and in-browser composer are visible
     by default.
   - The full step-by-step recorder, floating recorder, "Build by capturing",
     and "Open in recorder" stay behind Developer Mode.

3. **Element and whole-page scope.**
   - The composer can pick an existing element (selector + semantic identity +
     text/HTML) or use the whole page.
   - When an element is not in the DOM yet, the user describes it by text,
     role, or selector; the generated step waits for it.

4. **Browser-capable Smart steps.**
   - Rhai v10 adds browser interaction primitives: wait selector/text/URL,
     click, fill, type, press, select, hover, scroll, read, back/forward.
   - Authoring may execute real browser actions (live proof); file writes and
     external sends remain dry during proof.
   - Replay remains zero-model-call.

5. **Live render before add.**
   - The composer shows the deterministic result/source or AI judgment output
     before the step is added.
   - Unproved results are never presented as ready.

6. **Task naming.**
   - Capture setup owns a Task name field.
   - Fallbacks are prompt/page-derived, never "Keres task".

7. **In-page composer.**
   - Pill "+ Step" opens a compact Shadow-DOM composer with prompt, scope,
     selector, Generate, collapse, and close.
   - Generation can continue while collapsed.
   - Task Studio Add step remains an app modal.

8. **Agent/Smart parity.**
   - The AgentStepSheet and Smart composer use the same Rhai primitive catalog,
     including browser tools, so agent-authored/reviewed steps can be Script
     steps instead of repeated model tool calls.
   - The agent gains a `rhai_step` tool: it proves one recipe live, records the
     source/hash, and converts to a canonical Script step for LLM-free replay.
9. **Shared authoring state and refinement.**
   - The app modal and in-browser composer use the same authoring service:
     target precedence, live proof, AI preview, refine conversation, and add.
   - Refinement is available in both surfaces before the step is committed.

## Consequences

- Existing capture workflows remain valid in Developer Mode.
- Task Studio defaults are simpler; advanced tooling remains disclosed.
- Browser actions may run during explicit Generate; destructive/submit actions
  should be reviewed before acceptance.
- Browser-internal blank pages still cannot host the pill/composer.

## Non-goals

- Removing the capture backend.
- Hiding AI usage/cost.
- Letting Rhai access raw cookies, shell, or arbitrary files.
