````markdown
# Keres Browser — ENVIRONMENT_API

**Version:** 1.0
**Status:** Implemented
**Date:** August 2026

---

> **Stage 30 status (2026-10, ADR-007 amendment A30):** automation disclosure
> retired (stock Chromium always presents `navigator.webdriver = false`;
> `fingerprint.behavior` is `Unsupported` on Chromium). Device classes are
> user-chosen (`desktop`/`laptop`/`tablet`/`mobile`) via creation
> (`CreateProfileRequest.device`) or `environment_set_device`; `target_os`
> gains `android`/`ios` with handheld UA branches. Incoherent device↔OS
> pairs are refused, never coerced. Camoufox refuses mobile pins and
> defaults to a light theme.
>
> **Stage 7 status (2026-08):** implemented end-to-end (Rust + React). Profile
> create already generates a profile's environment internally (no separate
> command). Commands live in `src-tauri/src/commands/environment.rs` and are
> registered in the Tauri `invoke_handler`; frontend access is via
> `src/services/environment.ts` and `src/stores/environmentStore.ts`, surfaced on
> the Profiles page as an environment summary card with a confirmed
> **Regenerate** action. Full environment UX (preset wizard, custom editing,
> audit display) is Stage 14.

---

## 1. Purpose

ENVIRONMENT_API defines the API for a profile's deterministic browser identity:
generation, regeneration, validation, mutation, and auditing. The environment is
engine-neutral; each engine provider translates it via its own adapter.

## 2. Core Principle

> One profile. One coherent environment. Stable by default. Explicit changes only.

Regeneration and mutation are explicit, user-confirmed operations and are refused
while a profile has an active runtime (`ENVIRONMENT_LOCKED`).

## 3. Architecture

```text
UI / MCP / API
      ↓
Environment API
      ↓
Environment Manager (fingerprint/)
      ↓
Environment Repository → profiles/<id>/environment.json
      ↓
EnvironmentManifest → RuntimeConfig → engine provider adapter
```

## 4. Commands

### 4.1 `environment_get(profile_id) → EnvironmentDescriptor`

Returns the IPC-safe view of a profile's environment. Excludes the seed.

Errors: `ENVIRONMENT_NOT_FOUND`.

### 4.2 `environment_regenerate(profile_id) → EnvironmentDescriptor`

Generates a fresh environment for the profile from a new seed, keeping the
profile's preset and engine preference. Explicit + user-confirmed.

Errors: `ENVIRONMENT_NOT_FOUND`, `ENVIRONMENT_LOCKED`,
`ENVIRONMENT_GENERATION_FAILED`.

### 4.3 `environment_update(profile_id, request) → EnvironmentDescriptor`

Applies a validated, partial mutation (`localeLanguage`, `localePreferences`,
`timezone`, `display { width, height, devicePixelRatio }`, `canvas`,
`navigatorWebdriver`). Absent fields keep their values; the result is
re-validated before persistence.

Errors: `ENVIRONMENT_NOT_FOUND`, `ENVIRONMENT_LOCKED`, `ENVIRONMENT_INVALID`,
`ENVIRONMENT_UNSUPPORTED_VALUE`.

### 4.4 `environment_validate(environment) → ValidationReport`

Validates an arbitrary environment model without touching storage. Returns
`{ valid, issues[] }` where each issue has `severity` (`error` | `warning`),
`code`, and `message`.

### 4.5 `environment_audit(profile_id) → EnvironmentAudit`

Audits the stored environment against the engine actually resolved for the
profile (if any). Returns `{ profileId, environmentId, generatedAtMs, checks[] }`
where each check has `name`, `status`
(`consistent` | `warning` | `unsupported` | `unknown`), and `detail`. Capability
surfaces a stock engine cannot honor are reported `unsupported` — never silently
claimed.

Errors: `ENVIRONMENT_NOT_FOUND`.

### 4.6 `environment_set_appearance(profile_id, target_os) → EnvironmentDescriptor`

Pins a stopped profile's browser OS signals (`host` = this machine,
`windows`/`linux`/`macos`/`android`/`ios` = pinned choice that travels
with the profile). Regenerates OS-derived values (platform, fonts, user
agent) from the stored seed; the device class is preserved. Refused while
running (`ENVIRONMENT_LOCKED`); refused when the pin contradicts the
device class (`ENVIRONMENT_GENERATION_FAILED` — change the device first).

### 4.7 `environment_set_device(profile_id, device) → EnvironmentDescriptor`

Changes a stopped profile's device class (`desktop`/`laptop`/`tablet`/
`mobile`). Re-derives the display rows and user agent from the stored
seed; everything else is preserved. Same guards as 4.6, mirrored:
refused when the device contradicts the pinned OS (pin the OS first).

## 5. Data Model (frontend view)

```ts
EnvironmentDescriptor {
  profileId: string;
  environmentId: string;
  preset: "standard" | "private" | "automation" | "developer" | "custom";
  generatorVersion: number;
  browser: { family: string; version: string; userAgent: string | null };
  os: { targetOs: string; platform: string; architecture: string; deviceClass: string };
  display: {
    width: number; height: number;
    availableWidth: number; availableHeight: number;
    devicePixelRatio: number; colorDepth: number;
  };
  locale: { language: string; preferences: string[] };
  timezone: string;
  hardware: { logicalCores: number; memoryClass: string };
  canvas: "native" | "seededNoise" | "disabled";
  behavior: { navigatorWebdriver: boolean };
  createdAtMs: number;
  updatedAtMs: number;
}
```

## 6. Security & Privacy

- The seed is never returned over IPC and never logged.
- Identity data is not exposed to MCP tools by default (`FINGERPRINT_ARCHITECTURE.md` §46).
- Environment writes are refused while a runtime is active.
- Frontend inputs are validated on the Rust side before any write.

## 7. Related

- `engines/FINGERPRINT_ARCHITECTURE.md`
- `architecture/PROFILE_ARCHITECTURE.md`, `architecture/STORAGE_ARCHITECTURE.md`
- `api/PROFILE_API.md`
- `stages/stage7.md`, `decisions/ADR-006-engine-fork-strategy.md`
````
