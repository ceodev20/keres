# ADR-049 — Script source grounding and repeated-item validation

**Status:** Accepted  
**Date:** 2026-11-01  
**Supersedes:** none

## Context

A Script step is authoring-verified by executing it against live variables, but
execution only proves that the code runs. It does not prove that the result
comes from the page the user pointed at.

Live failure (`test6`): a Fiverr listing was captured as `fiver` HTML, but the
generated script swept `a[href]` and returned a flat list of anchors. It ran
successfully and could be marked verified, yet it did not represent the
service cards on the page. The model had been given tag/class counts and link
samples, but no evidence that the page had repeated card containers.

## Decision

1. **Show repeated item sections.** The variable catalog now measures repeated
   structural containers with stable classes or `data-*` attributes, together
   with their count, average link count, and a bounded text sample. The model
   chooses a card selector instead of guessing from a flat class census.
2. **Reject flat link dumps on card pages.** During generation and on the
   authoring proof path, an output that is only `name`/`url` (or similar)
   rows is rejected when the page has card-like repeats with multiple links
   each. The repair names the container and asks for the card fields.
3. **Ground every extracted value.** Output values are checked against the
   source HTML: text fields must appear in the page text, URL fields in an
   href/path. Rows whose comparable values are absent fail the proof. Computed
   fields (`score`, `rank`, `index`, `position`) are exempt.
4. **Keep the gate deterministic.** No extra model call is needed to verify a
   draft; the same checks run during generation and the Add/Verify proof. The
   model still decides which fields the request needs. Replay also re-checks
   an existing Script step before storing its output, so an old saved draft
   cannot silently keep writing bad rows.
5. **Proof before effects.** Verification runs with `ScriptCtx::dry_run`:
   file writes, table edits, folder operations, PDF/CSV output, and external
   sends are suppressed. Replay performs a dry proof run first and only then
   runs the script for real. A stale test7 script therefore cannot overwrite
   `gigs.csv` before its bad rows are rejected. Scripts that read a file they
   wrote earlier in the same script are out of contract; split that into two
   steps.
6. **Do not claim semantic omniscience.** A vague prompt can still ask for the
   wrong fields. The gate guarantees source-grounded, structurally plausible
   output, not that an ambiguous request was interpreted as the user imagined.

## Consequences

- Fiverr-style listings produce card rows rather than a link dump.
- Fabricated titles/prices/sellers/URLs cannot pass authoring.
- Explicit "list every link" requests remain allowed.
- Pages whose items are genuinely bare links still pass.
- A correct custom script that emits transformed values not present in the
  source must use an exempt computed field name or remain a manual exception;
  the default contract favors extraction integrity.
