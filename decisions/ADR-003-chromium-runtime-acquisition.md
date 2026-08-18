```markdown
# ADR-003 — Chromium Runtime Acquisition

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 4 — Chromium Engine

---

## Context

Keres needs a supported Chromium runtime it can launch, validate, and keep
isolated per profile. We must not require users to install browsers manually,
but Keres also must not maintain a Chromium fork or silently download a runtime
at launch. The runtime source, version, checksum, license, and update channel
must be recorded, and the engine must remain replaceable.

## Decisions

### 1. Chrome for Testing (CfT) as the managed runtime source

`engine_install` downloads the latest stable Chrome for Testing build from the
official manifest
(`googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json`),
validates the zip, extracts it, and flattens the tree so the executable lives at
`<runtime_dir>/chromium/versions/<version>/chrome[.exe]`.

- Integrity: the CfT JSON API no longer publishes SHA-256 digests (the manifest
  only carries `platform` + `url`), so cryptographic checksums are impossible.
  Keres validates the archive with the `zip` crate's CRC-32 per-entry check
  during extraction and confirms the extracted executable exists; a corrupt or
  truncated archive fails as `ENGINE_RUNTIME_VERIFY_FAILED`. Functional
  verification (the binary runs and reports a version) is handled by the launch
  path.
- License/redistribution: CfT is Chromium-based and freely redistributable;
  upstream repository and version are recorded in the manifest response.
- Acquisition is explicit and user-triggered via the `engine_install` command
  (and the UI "Install" action). **Spawning never downloads anything.**

### 2. Runtime resolution order

Before launching, the provider resolves an executable in this order:

1. `KERES_CHROMIUM_PATH` environment override (development),
2. the newest installed managed version,
3. a discovered system Chromium-family browser (Chrome, Edge, Chromium, Brave).

Resolution failures are explicit (`ENGINE_RUNTIME_UNAVAILABLE` /
`ENGINE_RUNTIME_INVALID`) so the UI can offer installation rather than failing
opaquely.

### 3. Version detection with a hard probe timeout

`--version` on a real browser process can hang indefinitely on some machines —
most notably when a Chrome instance is already running, which made system
discovery miss Chrome entirely. On Windows, `system_version` therefore reads the
installed version from the registry first
(`reg.exe query <hive>\<product>\BLBeacon /v version`, checking `HKCU\Software`,
`HKLM\Software`, and `HKLM\Software\WOW6432Node`, for `Google\Chrome` or
`Microsoft\Edge`), falling back to `detect_version` (a 3-second probe,
`VERSION_PROBE_TIMEOUT`) for other candidates. An unresponsive binary is treated
as `ENGINE_RUNTIME_INVALID` and skipped during discovery. Discovery never blocks
the UI thread.

### 4. Managed storage layout

Managed runtimes are stored under the runtime data directory, separate from
profiles:

    <runtime_dir>/chromium/
    ├── versions/<version>/chrome[.exe]
    └── scratch/<runtime_id>/   (throwaway user-data dir for profile-less runtimes)

Profile-bound runtimes use the profile's own `browser_data_dir`; the provider's
`cleanup(runtime_id)` removes only the scratch directory and never touches
profile data.

### 5. Network configuration stays a launch-time boundary

Proxy-mode profiles are refused at launch with `NETWORK_PROXY_NOT_SUPPORTED`
rather than silently launched with direct connections (no fake success). Full
proxy support belongs to Stage 8.

### 6. CDP for status only in Stage 4

CDP is used only for readiness probing (`/json/version`) and a short-lived
WebSocket `Browser.getVersion`. No persistent automation sessions are created;
full automation is a later stage. Readiness parses Chrome's actual `/json/version`
schema (`Browser`, `Protocol-Version`, `User-Agent`, `webSocketDebuggerUrl`), and
the WebSocket client connects to the `webSocketDebuggerUrl` it returns — recent
Chrome versions answer 404 on the bare `/devtools/browser` path. `Browser.getVersion`
is exercised in the live integration test (gated by `KERES_TEST_CHROMIUM=1`).

## Consequences

- **Positive:** users get a working Chromium engine with one explicit install;
  the engine is replaceable; resolution/validation is explicit; profiles stay
  isolated; no network I/O happens at launch.
- **Trade-off:** a system-browser fallback means an uninstalled-managed-runtime
  launch may use the user's own Chrome; capabilities/version come from whatever
  runtime was resolved.
- **Future work:** Gecko/BiDi provider, full proxy/network handling, engine
  updates/rollback, and the automation layer.

## References

- `AGENTS.md` §8 (engine abstraction), §9-11 (isolation/lifecycle), §25 (upstream
  updates), §48 (no fake implementations).
- `stages/stage4.md`, `engines/CHROMIUM.md`, `api/RUNTIME_API.md`.
- Implementation: `src-tauri/src/engines/chromium/`.
```
