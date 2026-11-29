# ADR-070: Agency-First Default with Developer Mode

**Status:** Accepted
**Date:** November 2026
**Related:** ADR-038 (pricing), ADR-039 (integration trial), AGENTS.md §38, `docs/UX_PRINCIPLES.md`
**Amends:** nothing (presentation only)

## Context

Keres has two real audiences. The paying primary user is an agency owner or
freelancer who runs browser work for clients and does not write code. The
secondary audience is a developer who wants the SDK, Playwright handoff, MCP,
CLI, and raw protocol endpoints.

The product has always said the right thing ("simple by default, powerful
underneath"), but the shipped UI mixed both audiences:

- the sidebar filed **Settings** — a normal-user surface containing account,
  appearance, and integrations — under a heading permanently labelled
  **Developer**;
- Settings stacked **AI access** (MCP token, port, access presets) and
  **Developer access** (gateway token, example scripts, endpoints) inline with
  Appearance and Account;
- Home advertised an "AI access" metric and a "Connect AI access" action;
- browser installation pushed non-technical users into **Diagnostics**, a
  protocol console.

The risk is commercial, not technical: a first-run user who sees terminal
vocabulary concludes the product is for programmers and leaves before the
first recording. The features themselves are assets and must stay.

## Decision

### D1 — One default surface: the agency owner

The default UI shows only: Home, Profiles, Workflows (record / run /
schedule), Cloud, Browsers, Backups, Files, Guide, and Settings. No tokens,
ports, endpoints, slugs, protocol names, or example code appear anywhere in
this surface.

### D2 — Developer Mode is one persisted, audited flag

`AppConfig.developer_access.developer_mode` (default `false`) is the single
switch. It is persisted in `config.json`, changed through the existing audited
`dev_access_configure` command (same `SecurityManage` guard and audit trail as
`show_endpoints`), and is local-first. It is not a build flag and it does not
change permissions — only disclosure.

### D3 — Developer surfaces are gated, never deleted

With Developer Mode off:

- the **Diagnostics** navigation entry is hidden and the command bar omits it;
- Settings shows only basic sections plus an "Advanced (for developers)"
  toggle; MCP/`AI access` and the SDK/Playwright gateway are not rendered;
- the profile **Sessions & automation** tab (runtime ids, protocol names,
  `navigator.webdriver`) is not rendered;
- the Guide's developer article is visibly tagged "For developers" and kept
  out of the default list (still reachable by search, so existing links keep
  working).

With Developer Mode on, every previously available surface is present,
unchanged, in the same place. `show_endpoints` remains nested inside it.

### D4 — Browser installation is a normal-user flow

A dedicated **Browsers** page offers Chromium / Firefox / Camoufox install and
update actions in plain language and is part of the default navigation.
Diagnostics keeps its engine banners for developers but is no longer the path a
first-run user must take.

### D5 — Integrations stay front and centre; plumbing is demoted

Connecting Gmail/Slack and sending task results is "the magic" and remains on
the default surface. On non-developer surfaces, machine identifiers (tool
slugs, raw account ids) are replaced with service names; technical controls
(health detail, key management, tool catalogue) collapse behind an Advanced
disclosure.

The Composio API-key onboarding in this release is unchanged in behaviour:
making Composio invisible to users requires platform-hosted credentials
(server-side key, per-user account mapping, quotas) and is a separate,
security-sensitive stage with its own ADR. This ADR does not claim that
capability.

## Consequences

- New config field with `serde(default)`; existing configs load unchanged and
  keep `developer_mode = false`.
- `dev_access_configure` accepts either or both of `showEndpoints` and
  `developerMode`, so older frontends keep working.
- `src/stores/appStore.ts` owns the flag for the UI; no new subsystem.
- New `Browsers` page reuses `engineStore` (no new install path).
- Default-surface copy is agency-oriented; developer copy is unchanged inside
  the gated surfaces.
- Tests must cover: flag default/migration, nav gating, Settings gating,
  command-bar gating, Browsers install, and de-jargoned delivery output.

## Non-Goals

- Removing or disabling MCP, SDK, Playwright, CLI, or Diagnostics.
- Changing the permission model, profile model, or automation architecture.
- Hiding engine names from profiles (engine choice is a legitimate user choice).
- Hosting Composio on the user's behalf (deferred; see `docs/PRODUCT.md`).
