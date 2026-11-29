# ADR-038: Free vs Pro Pricing Contract (amends ADR-031 D4)

**Status:** Accepted
**Date:** October 2026
**Stage:** 26 (follow-up)
**Amends:** ADR-031 D4 (`FREE_PROFILE_CAP = 5`, CLI as premium)
**Amended by:** ADR-062 (Koofr sync leg removed; Cloud Files backups replace it)
**Related:** `opencode_input.txt` (pricing table, 2026-10), `docs/server/AUTHENTICATION_ARCHITECTURE.md`,
`api/AUTH_API.md`

## Context

ADR-031 D4 set `FREE_PROFILE_CAP = 5` and gated sync/CLI/cloud as premium
from a pre-launch monetization note. The ratified pricing table
(`opencode_input.txt`) is now the contract and contradicts D4 twice: free
profiles are **3**, and the **CLI is free**. It also pends three currently
ungated surfaces to Pro: Composio integrations, Koofr cross-device sync, and
Camoufox hardening. Nothing enforces those three today — no `require_feature`
call exists on any of their paths — so gating them restricts working setups.
That is why the table ships with an explicit UX rule (below, D3): the
restriction must never read as theft.

## Decisions

### D1 — The table is the contract; code follows it

Free: 3 browser profiles; Desktop app; CLI; Automation API; MCP server;
Playwright adapter; agents, tasks, scheduler; agent memory; permission
engine + HITL; local backup; Chromium engine; Gecko engine. Pro ($29/mo):
everything above unlimited plus Camoufox hardening, Composio integrations,
Koofr cross-device sync, priority support, all future paid features, and the
optional Keres account. `FREE_PROFILE_CAP` becomes 3; `Entitlement::free`
gets `cli_enabled: true`.

Users over the new cap keep every existing profile (creation blocks past 3;
nothing is deleted or disabled). The CLI gate stays structurally in place
(`require_cli` keeps calling `require_feature`) and now passes for Free.

### D2 — Grandfather existing, gate new

Connections and installs that predate this version keep working without Pro:
Composio keys/accounts, Koofr linkage, installed Camoufox runtimes. New
connections, new links, and new installs require Pro. Grandfathered rows
show an upgrade nudge, never a gate. Grandfathering is evaluated from LOCAL
state at gate time (saved key in keyring, linked account present, runtime
installed on disk) — no stored flags to migrate, no network probes (so
airplane-mode use of pre-existing setups keeps working), and unlinking
naturally ends it.

### D3 — Visible, never buried; only the action is gated

A paywalled surface renders fully for Free users: the integration catalog,
the connection screen, the engine option, the sync status. The _action_
(connect, authorize, link, install, launch-on-Camoufox) opens the single
upgrade moment instead of executing. Copy names the feature in plain
language, never "something went wrong." This is a standing rule for every
future paywall, not a one-off for these three.

### D4 — One upgrade moment, one funnel

Every gate opens the same upgrade modal (what Pro unlocks, $29/mo, checkout
via the existing AccountCard flow). The pricing table itself renders from
one shared constant so Settings, prompts, and docs cannot drift.

### D5 — Devices: Free covers two, Pro is unlimited (addendum, Oct 2026)

Free accounts may register 2 machines; Pro has no device cap. Rationale:
a personal pair (desktop + laptop) is the honest Free shape, and a cap is
the cheapest anti-sharing control — five friends cannot share one Free
account without someone being locked out. Pro abuse is handled by device
approval + anomaly signals (separate track), not by a number.

Enforcement mirrors D2: only _new_ registrations are denied
(`AUTH_DEVICE_ISSUE` with "Free covers 2 devices — revoke one … or upgrade
to Pro"), enforced locally and by a plan-aware DB trigger; existing devices
are never signed out by the policy change. Each device entry also records
`clients_seen` (`desktop` and/or `cli` — both share one store per machine,
so one entry covers both), shown in Settings and `keres auth devices`, so
users can tell their machines apart when revoking.

## Consequences

- `Feature` gains `Integrations` and `Camoufox`; Koofr maps to the existing
  `Feature::Sync`. Enforcement sites are enumerated in the implementation
  (connect/authorize/execute, link/sync-now, install/launch).
- No UI-only gates: every gated action is enforced in Rust (`require_feature`
  → `ENTITLEMENT_REQUIRED`); the UI only decides what to show.
- MCP, Playwright, agents/tasks/scheduler, memory, HITL, local backup, and
  both free engines are assertion-covered as _never gated_.
- Explicitly deferred: Team tier, remote license checks beyond the current
  design, touching any ✅ row.
