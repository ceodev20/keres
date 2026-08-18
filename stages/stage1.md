````markdown
# Stage 1 — Foundation

**Status:** Implemented  
**Last Updated:** August 2026  
**Companion docs:** `docs/ARCHITECTURE.md`, `docs/LOGGING.md`, `docs/ERROR_HANDLING.md`, `docs/SECURITY.md`, `docs/TESTING.md`, `architecture/STORAGE_ARCHITECTURE.md`

---

## Objective

Establish the Keres desktop application foundation and development infrastructure.

> **Build the foundation, not the browser.**

Everything created here must remain useful regardless of whether Keres ultimately
uses Chromium, Gecko, or another compatible engine. No browser-engine assumptions
exist in the foundation.

---

## Pinned Technology Decisions

| Area            | Choice                                                                 |
| --------------- | ---------------------------------------------------------------------- |
| Scaffold        | Tauri 2.x + Rust, Vite + React 19 + TypeScript (`create-tauri-app`)    |
| Styling         | Tailwind CSS v4 (`@tailwindcss/vite`)                                  |
| Routing         | react-router-dom v7                                                    |
| Global state    | Zustand v5 (typed store)                                               |
| Frontend tests  | Vitest + React Testing Library + jest-dom (jsdom)                      |
| Frontend lint   | ESLint 9 flat config + typescript-eslint + react-hooks                 |
| Formatting      | Prettier                                                               |
| Rust errors     | `KeresError` (code, category, context, recoverability) + `thiserror`-style struct |
| Rust config     | JSON with `schemaVersion` (serde/serde_json), atomic write, migration hook |
| Rust logging    | `tauri-plugin-log` (levels, rotating file, stdout, webview, redaction) |
| Timestamps      | `time` crate (local-offset)                                            |
| Paths           | Tauri `path` API (`app_data` / `app_cache` / `app_log` / temp)         |
| Test temp dirs  | `tempfile`                                                             |
| Tauri caps      | minimal `core:default` + `log:default` only; no shell, no broad fs     |
| Package id      | `com.keres.browser`                                                    |

### Dependency Policy

- Prefer mature, actively maintained dependencies.
- Prefer existing open-source browser infrastructure over reimplementing it (later stages).
- Verify licenses before integrating external browser projects (later stages).
- Avoid unnecessary dependencies; pin critical runtime dependencies where appropriate.
- Record important external dependencies and their licenses.

#### Chosen dependencies

| Dependency          | Purpose             | License     |
| ------------------- | ------------------- | ----------- |
| `tauri` 2.x         | Desktop runtime     | MIT / Apache-2.0 |
| `tauri-plugin-log`  | Unified logging     | MIT / Apache-2.0 |
| `serde` / `serde_json` | Serialization   | MIT / Apache-2.0 |
| `thiserror`         | Error types         | MIT / Apache-2.0 |
| `log`               | Log macros          | MIT / Apache-2.0 |
| `time`              | Log timestamps      | MIT / Apache-2.0 |
| `tempfile`          | Atomic writes/tests | MIT / Apache-2.0 |
| `react`, `react-dom` | UI                | MIT           |
| `react-router-dom`  | Routing             | MIT           |
| `zustand`           | Global state        | MIT           |
| `tailwindcss`       | Styling             | MIT           |
| `vitest` + Testing Library | Tests       | MIT           |
| `eslint`/`prettier` | Lint/format         | MIT           |

---

## Project Structure

```text
keres/
├── src/                          # React + TypeScript frontend
│   ├── components/               # AppShell, VersionBadge, Loading/Empty/Error states
│   ├── pages/                    # Dashboard, Settings
│   ├── hooks/                    # useAppBootstrap
│   ├── services/                 # typed IPC wrappers, logger
│   ├── stores/                   # Zustand app store
│   ├── lib/                      # error mapping, redaction
│   ├── types/                    # shared TS types (mirror Rust DTOs)
│   └── test/                     # vitest setup
│
├── src-tauri/
│   ├── src/
│   │   ├── commands/             # app, config, paths commands
│   │   ├── config/               # AppConfig model + ConfigManager
│   │   ├── errors/               # KeresError model + DTO
│   │   ├── logging/              # log plugin builder + redaction
│   │   ├── platform/             # OS/arch/family detection
│   │   ├── state/                # AppState managed by Tauri
│   │   ├── storage/              # StoragePaths + PathInfoDto
│   │   └── lib.rs                # builder, setup, command registration
│   ├── capabilities/default.json # minimal permissions
│   └── tauri.conf.json
│
├── .github/workflows/ci.yml      # CI (frontend + Rust matrix)
├── docs/                         # project documentation
├── stages/                       # stage plans
└── package.json
```

The structure evolves in Stages 2–3 as runtime, engine, and profile modules become concrete.
No engine-specific code may be introduced here.

---

## IPC Surface

Typed commands (all validate input, return structured errors):

| Command        | Purpose                                      |
| -------------- | -------------------------------------------- |
| `app_info`     | App name, version, platform info             |
| `app_health`   | Runtime status, version, uptime              |
| `config_get`   | Read application configuration               |
| `config_update`| Apply validated config updates               |
| `paths_list`   | List resolved storage locations + existence  |

Communication flow:

```text
React
  ↓
Tauri Command (services/ipc.ts → invoke)
  ↓
Rust Service
  ↓
Structured Result / KeresErrorDto
  ↓
React
```

Frontend code must never manage browser processes or filesystem state directly.

---

## Configuration

- Location: `<app_data>/config/config.json`.
- JSON with `schemaVersion: 1` so future migrations are explicit.
- First run: default config is created atomically.
- `config_update` validates: language code (non-empty, ≤16 chars, alnum/`-`/`_`),
  theme (`system|light|dark`), log level (`error|warn|info|debug|trace`).
- `migrate()` rejects unknown/newer schema versions instead of silently rewriting.
- Sections: `application`, `runtime`, `storage`, `logging`, `update`.

```json
{
  "schemaVersion": 1,
  "application": { "windowTitle": "Keres", "theme": "system", "language": "en" },
  "runtime": { "runtimeDir": "runtimes" },
  "storage": { "dataDir": null, "cacheDir": null, "logDir": null },
  "logging": { "level": "info", "maxFileSizeBytes": 5242880, "maxFiles": 10 },
  "update": { "enabled": true, "channel": "stable", "checkOnStartup": true }
}
```

---

## Logging

- Rust + frontend logs unified through `tauri-plugin-log`.
- Targets: stdout, rotating file (`keres.log` in the OS log dir), webview console.
- Rotation: `maxFileSizeBytes` + `RotationStrategy::KeepSome(maxFiles)`, `Rotate` on startup.
- Levels: `ERROR WARN INFO DEBUG TRACE`; effective verbosity applied at runtime from config.
- **Redaction:** every message is redacted before reaching any target
  (`lib.rs` Rust formatter + `src/lib/redact.ts` for frontend). Keys such as
  `password`, `cookie`, `token`, `authorization`, `api_key`, `secret`,
  `credential`, `proxy_password` are replaced with `[REDACTED]`.
- Never log passwords, cookies, session tokens, proxy credentials, API keys,
  or private page contents (see `docs/LOGGING.md`).

---

## Error System

Structured errors with stable codes:

```text
Code                Category       Recoverability
INVALID_CONFIGURATION  Configuration  recoverable
STORAGE_ERROR         Storage        recoverable
IPC_INVALID_ARGUMENT  Ipc            recoverable
PLATFORM_UNSUPPORTED  Platform       fatal
PERMISSION_DENIED     Security       fatal
INTERNAL_ERROR        Internal       fatal
```

DTO shape sent over IPC (`KeresErrorDto`):

```text
code, category, message, context, recoverable
```

Frontend maps unknown failures to `IPC_UNEXPECTED`. User-facing messages never
leak internal implementation details (see `docs/ERROR_HANDLING.md`).

---

## Security Foundation

Implemented and audited:

- [x] Minimal Tauri capabilities: `core:default`, `log:default` only.
- [x] No shell plugin, no broad filesystem access.
- [x] All IPC commands validate input (language, enums) and return structured errors.
- [x] Secrets kept out of logs via redaction layer + logging discipline.
- [x] Config writes are atomic (temp file + rename); corrupt files are never overwritten.
- [x] No arbitrary-path or arbitrary-command execution surfaces.

---

## Testing Foundation

- Rust: unit tests for errors, config model, ConfigManager (round-trip, defaults,
  corrupt-file safety, dir creation), storage paths, platform DTO, redaction.
  **28 tests pass.**
- TypeScript: unit tests for redaction + error mapping; component tests for the
  app shell (navigation, error banner) and settings form (render, save, error).
  **17 tests pass.**
- Lint/format/typecheck wired into `package.json` and CI.

---

## Build & CI

- `npm run dev` — Vite dev server (Tauri hooks in via `npm run tauri dev`).
- `npm run build` — `tsc && vite build` (production frontend).
- `npm run tauri build` — full release build + MSI/NSIS bundling on Windows.
- CI (`.github/workflows/ci.yml`):
  - Frontend job: install → typecheck → lint → format:check → test → build.
  - Rust job on `windows-latest`, `ubuntu-latest`, `macos-latest`:
    fmt → clippy (`-D warnings`) → test → `tauri build -- --no-bundle`.

---

## Milestone Status

| Milestone | Content                                      | Status |
| --------- | -------------------------------------------- | ------ |
| M1        | Scaffold, structure, dependency policy       | Done   |
| M2        | Rust foundation (config/logging/errors/platform/storage) | Done |
| M3        | Application shell (nav, routes, states)      | Done   |
| M4        | IPC layer + minimal capabilities             | Done   |
| M5        | Testing foundation                           | Done   |
| M6        | Build & CI                                   | Done   |
| M7        | Documentation + project memory               | Done   |

---

## Exit Criteria

Stage 1 is complete when all of the following hold (verified locally and in CI):

- [x] Keres launches successfully (verified: `keres.exe` runs, creates config + log).
- [x] React ↔ Rust communication works (`app_info`, `config_*`, `paths_list`).
- [x] Configuration works (default created, round-trip, validation).
- [x] Storage paths are established (`data`, `cache`, `logs`, `temp`, `runtimes`, `config`).
- [x] Structured logging works (rotating `keres.log`, redaction).
- [x] Unified errors work (structured DTO over IPC, safe messages).
- [x] Security permissions are minimized (capabilities audited).
- [x] Tests execute successfully (28 Rust + 17 TS).
- [x] Formatting/linting/type checks pass (`cargo fmt/clippy`, ESLint, Prettier, tsc).
- [x] Production builds succeed (`tauri build`, MSI + NSIS on Windows).
- [x] CI can validate the project (workflow defined).
- [x] No browser-engine assumptions exist in the foundation.

---

## Non-Goals

Stage 1 must **not** implement: Chromium, Gecko, fingerprinting, proxy management,
browser profiles, CDP, BiDi, Playwright, MCP, browser automation, AI agents,
detection testing. Those belong to later stages.

---

## Architecture

```text
                 Keres Desktop
                      │
              ┌───────┴───────┐
              │               │
           React           Tauri
              │               │
              └───────┬───────┘
                      ↓
                   Rust
                      │
          ┌───────────┼───────────┐
          ↓           ↓           ↓
       Config      Storage      Logging
          │           │           │
          └───────────┼───────────┘
                      ↓
                  Foundation
```

The foundation remains independent of browser-engine implementation.

---

## Risks & Notes

- **WebView2 (Windows):** the Tauri app depends on the Microsoft Edge WebView2
  runtime; normally preinstalled on Windows 10/11.
- **Log rotation:** rotation happens at `maxFileSizeBytes`; `maxFiles` bounds
  retained rotated files.
- **Config migration:** only `schemaVersion` 1 exists. Future migrations must be
  added to `migrate()` with tests before bumping the version.
- **CI cost:** the Rust matrix compiles Tauri in release mode on three OSes;
  artifact caching is enabled to keep this reasonable.

---

## Deferred Decisions (explicitly not in Stage 1)

- No database/ORM — the storage layer only establishes directory foundations
  (profile DB arrives with the Profile System, Stage 3).
- No auto-update plugin — `update` config is a stub for Stage 18.
- No single-instance lock — revisit with runtime ownership in Stage 2.
- No frontend runtime/business logic — process management stays in Rust.
````