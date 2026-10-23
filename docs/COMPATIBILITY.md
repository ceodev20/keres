````markdown
# Keres Browser — Compatibility

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Supported Platforms

Keres targets:

- Windows
- macOS
- Linux

Platform-specific behavior must remain isolated behind appropriate abstractions.

---

## 2. Browser Engines

Keres supports:

| Engine   | Primary Role                | Automation     |
| -------- | --------------------------- | -------------- |
| Chromium | General web compatibility   | CDP            |
| Gecko    | Firefox-based compatibility | WebDriver BiDi |
| Camoufox | Patched-Gecko variant (explicit choice; ADR-007) | WebDriver BiDi (shared adapter) |

All engines implement the common Keres browser-runtime interface. Camoufox is
never selected automatically and never silently substituted for stock Gecko.

---

## 3. Web Compatibility

Keres should prioritize compatibility with modern web applications, including:

- JavaScript-heavy applications
- Authentication flows
- WebSockets
- WebRTC
- File uploads/downloads
- Notifications
- Extensions where supported
- Modern CSS and web APIs

Engine-specific limitations must be documented rather than hidden.

---

## 4. Automation Compatibility

Keres should support:

- Playwright
- CDP-based tooling
- WebDriver BiDi tooling
- Keres Automation API
- MCP-compatible AI agents

Automation behavior should remain as consistent as possible across supported engines.

### 4.1 Playwright

Keres supports Playwright two ways (see ADR-012 and ADR-045):

1. **Protocol server** — Keres speaks Playwright's own client/server protocol,
   so a stock `playwright`, `playwright-python`, `playwright-java`,
   `playwright-dotnet`, or `@playwright/test` client connects to a Keres
   profile directly:

   ```ts
   const browser = await chromium.connect(
     "ws://127.0.0.1:9379/playwright?profile=my-profile",
     { headers: { Authorization: `Bearer ${token}` } },
   );
   ```

2. **Keres-native clients** — `@keres/playwright` (npm) and
   `keres-playwright` (PyPI) provide a Keres-flavoured surface over the
   Automation Gateway.

Compatibility is **measured, not claimed**. The generated matrix
(`docs/compatibility/PLAYWRIGHT_API_MATRIX.md`) lists every public Playwright
method with its support state, derived from Playwright's own type definitions
and from the code that serves each method. Deliberate divergences (for
example `browser.newContext()`, which Keres refuses because the profile *is*
the context) are recorded with a reason rather than emulated.

---

## 5. MCP Compatibility

The native MCP interface should follow the MCP specification and maintain stable tool schemas.

Keres must avoid unnecessary vendor-specific behavior that prevents compatibility with standard MCP clients.

---

## 6. Profile Compatibility

Profiles must remain compatible across Keres updates whenever practical.

Changes to profile schemas require versioning and migration.

Profiles must not be silently corrupted or discarded during upgrades.

---

## 7. Engine Versioning

Each Keres release must define the supported:

```text
Keres Version
    ↓
Chromium Version
    ↓
Gecko Version
```
````

Browser-engine updates must be tested for:

- Startup
- Profile loading
- Web compatibility
- Automation
- MCP
- Network configuration
- Existing profile compatibility

---

## 8. API Compatibility

Public or developer-facing APIs should follow versioning rules.

Breaking changes must be:

- Documented
- Versioned where appropriate
- Tested
- Communicated before removal

---

## 9. Compatibility Testing

Each release should test:

```text
Platform
  ↓
Browser Engine
  ↓
Profile
  ↓
Network
  ↓
Automation
  ↓
MCP
```

Critical workflows must be tested on every supported platform before release.

### 9.1 The Compatibility Lab (Stage 13)

Since Stage 13, cross-engine compatibility is measured — not claimed — by the
Compatibility & Detection Lab (`src-tauri/src/lab/`, `ADR-013`):

- One unified framework runs the same probes against Chromium (CDP), Gecko
  (BiDi), and Camoufox (BiDi) through the production session/automation seams.
- Declared browser identity is checked against observed behavior according to
  each engine's honest capability matrix; documented engine realities surface
  as `ExpectedDifference`, never hidden.
- Cross-profile isolation, network reachability, and the automation contract
  are part of every run; profile-isolation failures are release-blocking.
- Results are versioned against baselines and classified by severity so engine
  and fingerprint changes can be regression-checked before release.

Keres measures consistency and compatibility. It does not promise universal
invisibility or bypass of third-party detection systems.

---

## 10. Compatibility Goal

> **Keres should provide a consistent user and developer experience across supported operating systems, browser engines, automation tools, and MCP clients while clearly documenting unavoidable engine-specific differences.**
