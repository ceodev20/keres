# ADR-102 — Reliable Auth Email and Desktop-MCP Parity

**Status:** Accepted  
**Date:** December 2026  
**Related:** ADR-100, ADR-101, `docs/SECURITY.md`, `docs/protocols/MCP.md`

## Context

Live Supabase Auth logs showed sign-in `/otp` failing because the Send Email Hook
returned 500. The hook used the Cloudflare `LEAD_EMAIL` binding restricted to
`hello@keresruntime.com`, so arbitrary sign-in recipients were rejected, and the
desktop collapsed most backend statuses into a generic error. Separately, an
open MCP session cached the tool list from before the workflow-authoring grant
was enabled, so the agent fell back to shelling out to `keres-cli.exe` for
status/help/logs and direct MCP HTTP scripts.

## Decision

1. **Auth mail has its own transport.** Auth email never uses the restricted
   `LEAD_EMAIL` binding. It uses an unrestricted `AUTH_EMAIL` binding when the
   account plan permits arbitrary recipients, then falls back to a transactional
   API key (`BREVO_API_KEY`) if configured. Inline provider errors are surfaced
   as structured `AUTH_EMAIL_FAILED` responses and logged without recipient or
   credential data.
2. **Actionable auth errors.** The desktop parses the backend `{code,message}`
   contract for every HTTP status and maps sign-in/email/rate-limit/service
   errors to specific user-facing messages instead of one generic failure.
3. **Authoring tools stay visible; the grant is enforced at call time.**
   `tools/list` shows the full tier-allowed surface so an already-connected
   client sees newly relevant tools without reconnecting. Every gated call still
   checks the user's `mcp.workflowAuthoring` grant and returns
   `MCP_PERMISSION_DENIED` when off. `workflow_capabilities` reports
   `authoringEnabled`.
4. **Desktop-MCP parity replaces CLI dependence.** MCP exposes always-available
   `system_status`, `system_logs` (bounded, sanitized local log tail), and
   `system_help` (capability/help discovery). `task_studio_state` exposes the
   redacted Task Studio view (task, workflow revision, proofs, validation,
   attempts with run logs, schedule, watch status/history). Initialize guidance
   explicitly tells agents not to shell out to `keres-cli.exe`.
5. **Replay diagnostics are visible.** MCP replay/try responses include
   non-fatal warnings (including partial alert delivery), skipped/repaired steps
   with bounded details, so an agent sees the same failures Task Studio shows.
   Authoring replays use the desktop `ControlAlertSink` instead of `None`.

## Consequences

- Sign-in can be restored immediately by disabling the hook while using working
  custom SMTP, or by configuring an unrestricted auth transport; the lead-alert
  binding remains protected for internal alerts.
- Existing MCP sessions see task/workflow/watch tools immediately after the user
  enables the grant, while unauthorized calls remain denied.
- Agents no longer need CLI/help/logs shell-outs or direct HTTP workarounds;
  CLI remains shipped but is not required.
- Sensitive log output stays bounded/redacted; task attempts and workflow values
  remain redacted in MCP responses.
