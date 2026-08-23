# Stage 14 — Keres Experience System (Desktop UX)

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 14 — Keres Experience System)
**Companion docs:** `docs/UX_PRINCIPLES.md`, `decisions/ADR-014-design-system-and-theme.md`,
`decisions/ADR-007-engine-variant-and-hardening-policy.md`, `stages/stage13.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Aurora design tokens + light/dark/system theme system + UI primitive library (`src/components/ui/`) | Done |
| B | Application shell redesign: grouped navigation, top bar, theme switcher, command bar, routing | Done |
| C | Home dashboard (KPIs, quick actions, needs-attention) + Activity center fed by existing event channels | Done |
| D | Profiles experience: card grid, creation wizard, profile detail page with tabs | Done |
| E | Camoufox first-class: browser-choice presentation, capability-honest identity display, install UX | Done |
| F | Sessions + automation polish inside the design system; Diagnostics page; Settings by intent | Done |
| G | Tests (primitives/theme/wizard/Home/Activity/Diagnostics), validation gates, docs (ADR-014, MEMORY) | Done |

---

## Objective

Build the polished Keres desktop experience that hides Stages 1–13 complexity behind a
simple, choices-first interface. The former vision text (1,797 lines) lives in git
history; its principles stay in `stages/STAGES.md` §12–13. This stage establishes the
Keres **design language** ("Aurora") and restructures every surface around:

> «Choices over configurations. Simple by default, powerful when needed.»

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Plan format | Phased rewrite of this file (stage13 pattern) |
| Stage boundary | **Browser UX only.** Agent/Task/Scheduler UI gets honest "planned for a future release" empty states; no mock screens (AGENTS §48). Those backends are Stages 20+ |
| Design language | **Aurora** — violet/indigo brand ramp (`#7c3aed` → `#4f46e5`), cyan accent, glowing accents on layered near-black dark mode; crisp white/violet light mode |
| Theme | Light + Dark + **System default**; toggle in top bar + Settings Appearance; persisted in `localStorage` via zustand persist — **no Rust/config-schema change** |
| Icons | `lucide-react` (single small MIT dependency; tree-shaken imports) |
| Backend surface | Zero new IPC commands. Everything consumes existing stores/services from Stages 1–13 |
| Lab UX | None this stage. ADR-013 keeps `lab/` test-only; exposing results needs its own IPC decision (flagged, not silently dropped) |

## Verified Current State (grounding for the implementer)

- Frontend at start: 4 pages (Dashboard / Profiles / Runtimes / Settings), light-only
  slate+indigo styling, functional but plain; Tailwind v4 + React 19 + Zustand 5 +
  react-router v7; 97 TS tests green.
- Every backend capability this stage needs exists: profile CRUD/launch, three engines
  incl. Camoufox managed install (sha256-verified), environment generate/regenerate/
  audit, network + SOCKS5 bridge + keyring credentials, sessions, automation operations,
  MCP/gateway settings, dev-access disclosure, event channels on
  `profile://event`, `runtime://event`, `session://event`, `network://event`,
  `automation://event`.
- Debts explicitly deferred into Stage 14 by earlier records: full environment UX,
  full session UX, full automation UX, diagnostics UX.
- `ConfigUpdates.theme` existed but no code ever applied `config.application.theme`;
  the frontend-local `themeStore` becomes the real consumer.

## Phase A — Aurora Design System Foundation

- `src/index.css`: Tailwind v4 `@theme inline` token layer over CSS custom properties:
  - Surfaces: `canvas`, `surface`, `surface2`, `line`, `text`, `muted`, `faint`
    (light values under `:root`, dark values under `.dark`).
  - Brand ramp `brand-50..950` (violet→indigo), static across modes.
  - Semantic `success/warning/danger/info` ramps for status colors in both modes.
  - Radii/shadows incl. glow utilities; motion durations;
    `prefers-reduced-motion` respected globally.
  - Dark mode = class strategy: `@custom-variant dark (&:where(.dark, .dark *));`
    so `dark:` utilities work alongside semantic tokens.
- `src/stores/themeStore.ts`: `system | light | dark` (default `system`),
  persisted to `localStorage` (`keres.theme`), resolves system via `matchMedia`,
  applies/removes the `dark` class on `<html>`, follows OS changes live while in
  system mode. Bootstrapped in `main.tsx` before first paint.
- Primitive library `src/components/ui/`: Button (primary gradient / secondary /
  ghost / danger × sm/md/lg), Card (+CardHeader/CardBody/CardFooter), Input, Select,
  Textarea, Field wrapper, Switch, Badge, StatusDot, Tabs, Modal (focus-trapped,
  Escape-to-close), Drawer (right side panel), Tooltip, Toaster + toastStore,
  Skeleton, Progress, ConfirmDialog, SectionHeader, StatCard.
- Redesigned global EmptyState/ErrorState/LoadingState inside the token system.
- Accessibility: visible focus rings everywhere, AA contrast both modes, keyboard
  navigation, aria labels on icon buttons.

## Phase B — Application Shell & Navigation

- New `AppShell`: branded sidebar (gradient logo mark), primary nav
  (Home, Profiles, Activity), collapsible Developer group (Diagnostics, Settings),
  footer with version badge. Top bar: command-bar trigger (Ctrl/Cmd+K), running-browser
  count chip, ThemeSwitcher (light/dark/system segmented control).
- `CommandBar` component: fuzzy filter over navigation actions + per-profile launch +
  create-profile; built only on existing stores.
- Routes: `/` Home, `/profiles`, `/profiles/:id`, `/activity`, `/diagnostics`,
  `/settings`. Legacy `/runtimes` path redirects to `/diagnostics`.

## Phase C — Home Dashboard + Activity Center

- `Home.tsx` replaces Dashboard as `/`: greeting header, quick actions
  (New Profile wizard, relaunch last profile, engine-install nudge when an engine is
  missing), KPI StatCards (profiles by state, running browsers, engine availability
  incl. per-engine version/source, AI-access state from MCP status),
  "Needs attention" strip (crashed runtimes, store errors).
- `activityStore.ts`: capped ring buffer (~200 entries) fed by the five existing
  Tauri event channels; entries carry kind/severity/label/timestamp only.
- `Activity.tsx` page renders the feed with kind filters and relative timestamps.
  Local-only, session-scoped, never persisted.

## Phase D — Profiles Experience

- Profiles page: card grid (purpose-derived accent icon/color, engine badge, identity
  preset chip, network summary, StatusDot, last-used time) with Launch/Stop inline and
  overflow menu (Open details / Edit / Delete-with-confirm).
- `ProfileWizard` (modal flow): Purpose (Work/Personal/Client/Automation/Custom →
  defaults) → Browser choice cards → Identity preset cards → Connection
  (Direct/Proxy reveal) → Review & Create; advanced drawer holds name/startup
  URL/headless. Creates through the existing `profile_create`.
- `ProfileDetail.tsx` route with tabs: Overview (status/actions/facts), Identity
  (EnvironmentCard + audit + confirmed regenerate), Network (NetworkCard),
  Sessions (SessionSection filtered to the profile's runtime).
- Guided engine install: choosing an uninstalled engine surfaces an install card
  wired to `engine_install`.

## Phase E — Camoufox First-Class

- Browser-choice cards present three equal options with honest copy:
  Chromium "Fast and widely compatible" · Firefox "The independent open-source Gecko
  browser" · **Camoufox "Hardened Firefox variant with coherent built-in browser
  identity — Recommended for Private"**. Automatic stays available as the recommended
  default chip.
- Selecting Private suggests Camoufox (a hint, never a silent switch — ADR-007).
- EnvironmentCard displays capability honesty driven by the audit output: Camoufox's
  Supported canvas/fonts/graphics/audio/media/timezone/display vs stock Gecko's
  Partial set; the always-false `navigator.webdriver` behavior note surfaced.
- Engine availability banners include Camoufox version/source and managed install.

## Phase F — Sessions, Automation, Diagnostics & Settings

- `SessionSection` restyled within tokens: owner badges, permission summary chips,
  page list with live states, honest per-engine webdriver disclosure note.
- `AutomationConsole` restyled (URL bar, snapshot tree, screenshot preview, evaluate).
- `Diagnostics.tsx` (ex-Runtimes): three engine banners with install, advanced runtime
  launch form, instance list with endpoint probes, dev-access hints behind the
  disclosure toggle, sessions section. This is the Level-3 "Developer" surface.
- `Settings.tsx` reorganized by intent: Appearance (themeStore-backed segmented
  control + instant apply), General (language/log level), AI Access (McpCard),
  Developer Access (GatewayCard), Security & Privacy notes.

## Phase G — Tests, Validation & Docs

- Vitest: theme store resolution/persistence/class application, ui primitives
  (Button/Modal/toasts/Tabs/ConfirmDialog), AppShell nav + theme switch, CommandBar,
  Home KPIs, ProfileWizard happy path, Profiles grid actions, Activity page,
  Diagnostics (updated Runtimes suite), Settings appearance.
- Existing component suites kept green where contracts survive (data-testid names
  preserved: `state-badge`, `engine-banner`, `endpoint-info`, `session-section`,
  `environment-*`, `network-*`, `mcp-card`, `gateway-card`, ...).
- Gates: npm lint/typecheck/format/test/build green; Rust untouched
  (`cargo fmt --check`, clippy `-D warnings`, test count unchanged at 756).
- Docs: ADR-014 (design language, theming strategy, IA/terminology mapping,
  progressive disclosure, dependency choice); this file's record;
  `docs/MEMORY.md` journal entry.

---

## Camoufox in Stage 14 (explicit)

- First-class browser choice in the creation wizard and edit forms, with honest,
  defensible copy (no undetectability claims anywhere — AGENTS §4, ADR-007).
- Recommended pairing surfaced for the Private identity preset; explicit request is
  never silently downgraded to another engine.
- Capability-honest identity display per engine, driven by audit data.
- Install/status parity with Chromium/Gecko in banners and Home KPIs.

## Non-Goals

Stage 14 must not implement:

- Agent/Task/Scheduler/notification backends or mock agent screens (Stages 20–28);
  navigation may reference them only as clearly-labeled future items.
- PWA/mobile surfaces (Stage 30); enterprise/org features (Stage 18).
- Compatibility-Lab report UI (`lab/` stays test-only per ADR-013 until an IPC
  surface is deliberately designed).
- New Rust subsystems or config-schema changes; cloud sync of preferences.
- Any change to runtime/profile/session/automation behavior — this stage reskins and
  restructures presentation only.

## Exit Criteria

Stage 14 is complete when:

- The Aurora design system exists as tokens + primitives and is used on every page.
- Light, dark, and system themes all render correctly with AA contrast and persist
  across restarts; OS changes are followed live in system mode.
- Navigation exposes Home / Profiles / Activity plus a collapsed Developer group;
  no backend subsystem appears as top-level navigation.
- Users can create a profile through the wizard without encountering engine/runtime/
  fingerprint jargon; advanced fields remain progressively disclosed.
- Camoufox is presented as a first-class browser choice with honest capability
  display and parity install UX.
- Sessions and automation controls are usable from the profile detail and
  diagnostics surfaces without raw protocol knowledge.
- Diagnostics retains every Stage 4–12 capability (banners, probes, endpoints,
  sessions, dev-access disclosure).
- All validation gates pass; existing functionality is preserved; tests cover the
  new components and theme behavior.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Dark-mode contrast/a11y regressions | Token-level palette review; semantic ramps defined once; contrast checked during implementation |
| Test churn from page rewrites | Preserve data-testid contracts; update page suites deliberately rather than deleting coverage |
| Scope creep toward agent UIs | Enforced non-goals; future items rendered only as labeled placeholders |
| Theme flash on startup | Bootstrap applied in `main.tsx` before React mounts |
| lucide-react bundle growth | Per-icon tree-shaken imports only |
