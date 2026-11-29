# ADR-059 ? Conversational refinement, batch scripts, and large DOM

**Status:** Accepted  
**Date:** November 2026

## Context

The editor kept the prompt visible after Generate but sent only the new prompt
to the model. Refinement therefore behaved like a fresh generation; users had
to paste their current code. Saved steps reopened with no authoring context.
Large rendered pages (Google AI Mode was 11,494,455 bytes) also failed before
the recipe ran because the whole DOM was transferred into Rhai under an 8 MB
cap. Bulk jobs need a loop that does not repeatedly inspect or re-model the same
template.

## Decision

1. **Current source is refinement context.** `human_script_generate` accepts
   `currentSource`, `mode`, bounded `history`, and `lastError`. Refine mode
   preserves existing behavior unless the latest request changes it. The
   source editor is canonical; prompt history only disambiguates references.
2. **Dynamic UI.** A source draft switches the action from Generate to Refine.
   The prompt remains editable and is never cleared by generation. Add history,
   chips, Undo, Start over, and Fix-with-AI. A failed refinement never replaces
   the working source.
3. **Batch script mode.** Script specs may carry an optional `batch` config.
   The runtime loads rows, binds mapped variables, runs the body once per row,
   collects outputs, and writes the requested file. Each row has a fresh script
   context, so the HTTP ceiling is per row. The body does not re-read the rows
   file or loop.
4. **Large DOM.** Script string/HTML caps are 32 MB. Oversized browser DOM is
   sanitized (executable/metadata junk removed) before crossing into Rhai;
   scoped `browser_visit(url, selector)` remains the escape hatch.
5. **Origin transport reuse.** Captured sessions are indexed by origin as well
   as exact URL, so bulk detail fetches reuse one browser bootstrap's cookies
   and common headers without navigating per URL. Exact URL contexts still win.

## Consequences

- Refining "now do all rows" no longer requires pasting code.
- Bulk jobs scale beyond one all-in-one 64-call script and can be proven on a
  representative first row.
- Existing saved recordings remain compatible but are not silently migrated;
  regenerate or repair them to pick up new recipes.
- Sanitization can remove content that exists only inside scripts; such data
  belongs in `browser_network_body/json`.
