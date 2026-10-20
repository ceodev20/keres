# ADR-041: Operator Console (Admin Portal)

**Status:** Accepted
**Date:** October 2026
**Related:** ADR-040 (device trust), ADR-032 (backend platform),
`server/src/admin.ts`, `server/src/portal.ts` (`adminPage`)

## Context

Device approval stops casual resale, but the operator still needs eyes and
a hand: which accounts look abusive, which machines belong where, and a way
to cut off a confirmed reseller account entirely (ban) or restore it
(unban). Without this, enforcement is all mechanism and no judgment.

## Decisions

### D1 — Narrow console: lookup, inspect, suspend/unsuspend, revoke

The console does four things: find accounts, inspect one (devices with
standing + country, entitlement, subscription, audit tail), suspend /
unsuspend with a mandatory reason, revoke a single device. No bulk actions,
no plan editing (billing owns plans via webhooks — manual flips would
desync Lemon Squeezy), no data export (the backend holds no workspace
data to export).

### D2 — Suspend, never delete; reason mandatory

Ban = `suspended` flag + reason + timestamp on the account. Every value
gate denies suspended accounts first (`ACCOUNT_SUSPENDED`), the desktop
downgrades its cache to Free on the spot and says so plainly. Local data
stays on the user's machines; unsuspend restores Pro on approved devices
after a refresh. Deletion would destroy evidence and user data for no
enforcement gain.

### D2b — Suspension carries the operator's own message (addendum)

Suspend accepts an optional user-facing message (500 chars) shown verbatim
in-app on suspended machines — the upgrade-leverage path for Free accounts:
a long-time free rider gets blocked with "Upgrade to Pro to keep using
Keres" (or any copy) instead of a generic notice. The reason stays
operator-private (records); the message is user-visible (leverage).

### D2c — Suspended mode blocks everything, not just Pro (addendum)

A suspended machine fails EVERY feature gate (even free ones) and every
browser launch, all with the operator's notice — a blocked account cannot
act in-app. Always available: sign-out and data export. The machine is
stopped, never held hostage. Takes effect on next online contact
(poll/refresh/revalidation); offline machines learn it when they phone
home — revocation is eventually consistent, like everywhere else.

### D2d — The block is presented, not just enforced (addendum)

Gates alone failed the human test: a suspended user who never triggers a
denial sees a normal app, and already-open browser windows (separate OS
windows) keep working behind any in-app banner. So suspension also
renders a non-dismissible full-app overlay (operator's message plus the
paid-restore path — D2f) and closes open browsers once per suspension
episode via the
existing stop paths. Deliberate stops emit `RuntimeStopping` (never
`Crashed`), so crash auto-restart cannot resurrect them.

### D2e — Suspension binds the machine, not the session (addendum)

Two gaps made a filed suspension look like nothing happened, both
closed: (1) `status.suspended` required a signed-in session, so an
install-origin ban on a signed-out machine never surfaced — status now
reports the local flag regardless of sign-in; (2) only profile launch
was gated while `runtime create/start/restart/recover` (desktop and
CLI) spawned browsers unchecked. All browser-spawning entry points now
funnel through one seam, `AuthManager::deny_if_suspended`, shared with
the feature and launch gates. Stops and read-only paths stay ungated:
the machine is stopped, never held hostage.

### D2f — Paid restore: the upgrade button must actually work (addendum)

The overlay offers no Sign out — suspension binds the machine, so
signing out cannot lift it and the button would be a dead end. It
offers the single upgrade funnel instead ("Restore access"), plus
"I've upgraded — check again". But a button that takes money while
the ban persists is a trap, so paying must lift the ban:

- The client reports its anonymous install id at sign-in and device
  registration (the same id beats already send — no new data). The
  backend claims the install row to the account there.
- When a banned install beats and its claimed account is now Pro, the
  heartbeat clears the ban server-side and verified — the client can
  never clear itself. Unclaimed installs never restore; account-origin
  bans are untouched (only the install row restores, and only for Pro).
- "Check again" pulls a fresh entitlement, forces the beat that learns
  the clearance, and reloads status: access returns within about a
  minute of paying, with no operator action and no support ticket.

### D2g — Enforcement lives in the managers, not the UI (addendum)

Deleting the overlay in devtools must yield a dead app, not a usable
one — the overlay is presentation, and presentation can always be
removed. So every effect floor enforces suspension itself, following
the established `set_auth_gate` precedent (first used for Composio):

- `RuntimeManager` (create/start/restart/recover): no new browsers
  from any surface — desktop, CLI, profile launch, crash recovery,
  agents, tasks, MCP.
- `SessionManager` (create/create-page): no new driving targets.
- `AutomationManager` (`execute_with_cancel`): no driving at all —
  playback, replay, and MCP tools all funnel through it.
- `AgentService` (run/resume/approval-decide/interpret): no
  model/external effects, including model-only runs that never touch
  a browser.
- `TaskManager` (queue/tick): no manual runs and no schedule/ retry
  firing behind the user's back; the dispatcher thread tolerates tick
  denial and resumes on restore.
- Trial/integration gates deny first — grandfathering never overrides
  a ban.
  Reads, stops, sign-out, and export stay open: the machine is stopped,
  never held hostage. CLI gets the identical wiring (same managers, no
  overlay, deny-only — already-running browsers are stopped with
  `runtime stop`). Per-command checks that the floors subsume were
  removed so there is one enforcement point per effect, not two.

### D3 — One operator key, separate from everything

Access is a single `ADMIN_API_KEY` env secret sent as `X-Admin-Key` —
never a user token, never in URLs. Missing env = admin disabled entirely
(503, never open). Wrong key = 403 indistinguishable from missing key.
Constant-time compare, per-IP rate limiting, every mutation audit-logged.
The UI keeps the key in page memory only (re-asked on reload, never
stored). Multi-admin roles are deferred; v1 is one rotatable key.

### D4 — The page holds no authority

`GET /admin` serves the same zero-dependency Worker page pattern as the
sign-in portal. It is pure UI: every call re-presents the key and passes
the same gates as any client. Compromising the page alone grants nothing.

### D5 — The console measures behavior, not just registrations (addendum)

Sign-ins and sign-outs move server state automatically: poll completion
stamps presence and counts one sign-in; revoke (sign-out) stamps presence
without touching standing (sign-out is not revocation — the row stays for
the owner). The desktop reports its build version on sign-in and every
revalidation. The console shows per account: created (first-install
proxy), last activity anywhere, plan, billing, device counts; per machine:
first seen, last active + country, app version, sign-in count, standing.
All of it is descriptors + counters — no browsing, no profiles, no content
ever. The privacy boundary does not move.

## Consequences

- Migrations `0004_account_suspension` (`suspended`, `suspended_reason`,
  `suspended_at_ms`) and `0005_suspension_message` (`suspended_message`)
  on `keres_accounts`.
- The desktop reports its own machine (`POST /v1/devices` upsert on
  sign-in + every revalidation, best-effort) so the registry backfills
  accounts created before trust enforcement — the console reflects reality
  without any user action beyond updating.
- Legacy builds (predating device ids) rotate and read leases unbound but
  never strand on 400s; binding applies once they update.
- Desktop maps `ACCOUNT_SUSPENDED` → Free downgrade + `suspended` status
  flag + banner; CLI/Settings copy names suspension plainly.
- Key lives in `opencode_input.txt` (git-ignored, memory-only) and as a
  Worker secret on both envs; rotation = generate + `wrangler secret put`
  - hand over once.
- Explicitly deferred: email/push alerts to the operator, multi-admin
  roles, IP allow-listing (Cloudflare Access in front of `/admin` is the
  natural next hardening step).
