# ADR-104 — Self-Describing MCP Schemas, Script Help, and Operation IDs

**Status:** Accepted  
**Date:** 2026-12-28

## Context

Agents authoring workflows had to guess step field names, loop count locations,
selector template behavior, and Rhai helpers. Invalid inputs could hang
authoring state, unknown fields were silently dropped, and long-running work
had only planning-specific job IDs. MCP also lacked a single effective-context
call (`whoami`).

## Decision

1. Workflow steps expose a machine-readable JSON Schema contract through
   `workflow_step_schema(kind?)`; `workflow_capabilities` advertises its schema
   version and tool name. Canonical snake_case kinds and camelCase aliases are
   listed in the schema; `HumanStep` remains the single runtime shape.
2. Unknown top-level step fields produce explicit proof warnings instead of
   silent drops; `frame_selector`/`page_url`/`run_recording` are canonicalized
   to their camelCase wire names. Types are validated by serde before proof.
3. `script_help(query?)` exposes the real Rhai primitive list, guide excerpt,
   dry-run/authority rules and reserved identifiers; the guide is bounded.
4. `mcp_whoami` returns connection id, client label, access preset/tier,
   authoring grant, workspace/account summary, tool count and contract versions.
   `system_help` filters by grants and includes input schemas/tiers.
5. Long-running operations use `operationId`/`jobId` with `operation_status`,
   `operation_result`, and `operation_cancel`. Existing `workflow_job_*` tools
   remain aliases. Cancellation sets the job to `cancelling` before the worker
   observes it.
6. MCP errors map to stable JSON-RPC codes: not-found, conflict, invalid state,
   invalid params, permission, capability, approval, and cancellation. Error
   data carries a `suggestedAction` without secrets or host paths.

## Consequences

- Existing clients stay compatible: schemas are additive, aliases still work,
  and unknown fields warn rather than fail.
- Future tools and step kinds must register their schema/aliases and engine
  contract tests; self-description is part of the tool definition review.
