# ADR-014 — Keres Design System ("Aurora"), Theming & Experience IA

**Status:** Accepted
**Date:** August 2026
**Stage:** 14 — Keres Experience System
**Related:** `stages/stage14.md`, `docs/UX_PRINCIPLES.md`, `ADR-007` (engine variant
policy), `decisions/ADR-005-engine-architecture.md`

## Context

Stages 1–13 delivered the browser platform behind functional but plain UI. Stage 14
establishes the product experience: a design language, light/dark theming, a
choices-first information architecture, and first-class presentation of the Camoufox
engine — without new backend functionality (AGENTS §32, §48: no future-stage
subsystems, no fake screens for Agents/Tasks whose backends are Stages 20+).

## Decision

### 1. Aurora design language

- Semantic **surface tokens** (`canvas`, `surface`, `surface2`, `line`, `text`,
  `muted`, `faint`) defined as CSS custom properties with light values under
  `:root` and dark values under `.dark`; utilities generated through Tailwind v4
  `@theme inline` so a single class set follows the active theme.
- Static **brand ramp** `brand-50..950` (violet `#7c4dff` → indigo) plus cyan
  accent; primary actions use the `bg-brand-gradient` token class with glow
  shadows. Semantic `success/warning/danger/info` ramps are theme-aware.
- Dark mode = **class strategy** (`@custom-variant dark`), so `dark:` utilities
  remain available where semantic tokens are insufficient.
- Primitives live in `src/components/ui/` (Button, Card, Input/Select/Switch,
  Modal/Drawer with focus trap, Tabs, Toaster, Badge/StatusDot, ConfirmDialog,
  StatCard/Skeleton/Progress). Accessibility rules: visible focus rings, AA
  contrast in both themes, keyboard operability, `prefers-reduced-motion`
  respected globally.

### 2. Theming strategy

- Choices: `system` (default) | `light` | `dark`.
- State lives in a frontend-local zustand store persisted to
  `localStorage` (`keres.theme`) — deliberately **not** in the Rust config schema.
  Rationale: appearance is per-device preference; keeping it out of
  `config.json` avoids a config-schema migration and keeps the backend frozen.
- `bootstrapTheme()` reads the persisted record synchronously in `main.tsx`
  before React mounts (no flash); `initThemeFollow()` subscribes to
  `prefers-color-scheme` changes while in system mode.
- The legacy `application.theme` config field existed but never had a consumer;
  Settings → Appearance now drives the real theme store instead (the field stays
  untouched in the backend contract for backward compatibility).

### 3. Information architecture & progressive disclosure

- Primary navigation is user-oriented only: **Home · Profiles · Activity**, plus a
  collapsed **Developer** group (**Diagnostics**, **Settings**). No backend
  subsystem (runtime/engine/MCP/fingerprint) appears at top level (STAGES §12).
- Profile creation is a five-step choices wizard (Purpose → Browser → Identity →
  Connection → Review) with an advanced drawer for name/start-page/headless.
  Every step preselects sensible defaults; Continue always works.
- Diagnostics (formerly "Runtimes") retains every technical capability: engine
  banners incl. managed install, protocol endpoint probes, dev-access endpoint
  disclosure behind the existing toggle, sessions, automation console.
- Agents/Tasks are represented only as clearly-labeled "Planned" placeholders;
  no mock functionality exists.

### 4. Camoufox first-class presentation

- Browser choice cards present Chromium / Firefox / Camoufox equally with honest,
  capability-based copy ("Hardened Firefox variant…"). No undetectability claims
  (AGENTS §4, ADR-007 §detection-claims boundary).
- The Private identity preset shows a pairing hint toward Camoufox — a suggestion,
  never a silent switch; explicit engine requests are honored exactly as the
  backend enforces today (`ENGINE_VARIANT_UNAVAILABLE` on unresolvable requests).
- Capability honesty is surfaced from audit data (e.g., Camoufox presents canvas/
  fonts/media/timezone coherently; `navigator.webdriver` is always false there).

### 5. Activity feed boundary

The Activity page consumes the five existing Tauri event channels into a capped
(≈200-entry), session-scoped, frontend-only ring buffer. It introduces no
persistence, no new IPC, and never displays sensitive data (IDs/labels only,
consistent with existing event payloads).

### 6. Dependency choice

`lucide-react` added (MIT, actively maintained, tree-shakeable per-icon imports)
as the single icon dependency. Hand-rolled SVGs were rejected on maintenance cost;
larger icon/UI kits were rejected on bundle size (§26 Dependency Management).

## Consequences

- Every surface now shares one token system; new features get dark/light support
  by construction when they use semantic tokens.
- The backend contract is unchanged: zero `src-tauri` diffs, no config migration,
  all hermetic Rust gates remain valid without re-running engine-dependent suites.
- Page rewrites replaced some legacy test expectations; data-testid contracts were
  preserved wherever components survived (`state-badge`, `engine-banner`,
  `environment-*`, `network-*`, `mcp-*`, `gateway-*`, `session-section`, …).
- Future stages (Agents/Tasks) inherit the design system directly; their planned
  navigation slots are reserved without shipping stub screens.
