```markdown
# ADR-004 — Gecko Runtime Acquisition

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 5 — Gecko Engine

---

## Context

Keres needs a supported Gecko/Firefox runtime it can launch, validate, and keep
isolated per profile, matching the Chromium acquisition story (explicit
`engine_install`, no elevation, no system install, no network I/O at launch).
The initial plan assumed a Firefox Windows `.zip` distribution, mirroring Chrome
for Testing.

**That assumption is wrong.** Mozilla publishes no official Windows `.zip` for
Firefox. For release 153.0.4 the official `win64` directory contains only:

- `Firefox Setup 153.0.4.exe` (installer — GUI, would silently install to the
  machine),
- `Firefox Setup 153.0.4.msi` (Windows Installer).

`download.mozilla.org` with `os=win64` redirects to the `.exe`. There is no
first-party zip to download.

## Decisions

### 1. Windows managed acquisition = MSI administrative extraction

On Windows, `engine_install` downloads the official MSI

    https://ftp.mozilla.org/pub/firefox/releases/<version>/win64/en-US/Firefox Setup <version>.msi

and extracts it without installing anything using **MSI administrative install**:

    msiexec /a "<msi>" /qn /norestart TARGETDIR="<runtime_dir>/gecko/versions/<version>/"

- No elevation is required; `msiexec /a` runs under the current user.
- Nothing is registered with the OS (no Add/Remove Programs entry, no shortcuts).
- Exit codes `0` and `3010` (reboot required) are treated as success.
- The extraction is bounded by `MSI_EXTRACT_TIMEOUT = 300 s`; a timed-out or
  failed `msiexec` becomes `ENGINE_RUNTIME_DOWNLOAD_FAILED`.
- Administrative extraction nests the application under a `core` directory, so
  the real Firefox root is located by a bounded scan (`MAX_FIND_DEPTH = 4`) for
  `firefox.exe` with a sibling `browser/omni.ja`, preferring the shallowest hit.

This is Windows-only. macOS/Linux managed acquisition is deferred (users can use
`KERES_GECKO_PATH` or system Firefox); requesting `engine_install` there returns
a structured error (`ENGINE_RUNTIME_DOWNLOAD_FAILED`) rather than silently doing
nothing.

### 2. Version source = Mozilla product-details API

The latest stable version is read from Mozilla's public product-details JSON
(`product-details.mozilla.org/1.0/firefox_versions.json`, field
`LATEST_FIREFOX_VERSION`) rather than scraping release directories.

### 3. Runtime resolution order

Before launching, the provider resolves an executable in this order:

1. `KERES_GECKO_PATH` environment override (development),
2. the newest installed managed version,
3. a discovered system Firefox (Windows: `%LOCALAPPDATA%\Mozilla Firefox\firefox.exe`,
   `%ProgramFiles%\Mozilla Firefox\firefox.exe`,
   `%ProgramFiles(x86)%\Mozilla Firefox\firefox.exe`; macOS:
   `/Applications/Firefox.app/Contents/MacOS/firefox`; Linux:
   `/usr/bin/firefox`, `/usr/bin/firefox-esr`, `/usr/local/bin/firefox`).

Resolution failures are explicit (`ENGINE_RUNTIME_UNAVAILABLE` /
`ENGINE_RUNTIME_INVALID`) so the UI can offer installation rather than failing
opaquely.

### 4. Managed storage layout

Mirrors Chromium (`decisions/ADR-003-chromium-runtime-acquisition.md`):

    <runtime_dir>/gecko/
    ├── manifest.json                    (last install metadata)
    ├── downloads/<version>.msi          (staging download)
    ├── versions/<version>/firefox.exe   (extracted runtime)
    └── scratch/<runtime_id>/            (throwaway Firefox profile)

Profile-bound runtimes use the profile's own `browser_data_dir` as the Firefox
profile; the provider's `cleanup(runtime_id)` removes only the scratch
directory.

### 5. Version detection with a hard probe timeout

`firefox --version` prints `Mozilla Firefox 153.0.4`; the parser accepts two or
more dot-separated numeric components. As with Chromium, the probe is bounded
(`VERSION_PROBE_TIMEOUT = 3 s`) so a hung binary becomes `ENGINE_RUNTIME_INVALID`
and is skipped during discovery. Discovery never blocks the UI thread.

### 6. BiDi for status only in Stage 5

Firefox's remote agent exposes **only** a WebSocket at
`ws://127.0.0.1:<port>/session` — there is no HTTP `/json/version`. Readiness
probing therefore branches on the endpoint protocol (`cdp` → HTTP probe,
`bidi` → TCP connect). `runtime_bidi_status` opens a short-lived session
(`session.new` + `browsingContext.getTree`) and closes the connection, which
ends the session. No persistent automation sessions are created; full automation
is a later stage.

## Consequences

- **Positive:** users get a working Gecko engine with one explicit install on
  Windows; nothing is installed system-wide; the engine is replaceable;
  resolution/validation is explicit; profiles stay isolated; no network I/O at
  launch.
- **Trade-off:** Windows-only managed acquisition (macOS/Linux fall back to
  env/system browsers for now); the MSI is extracted with `msiexec`, adding a
  child-process dependency with its own exit-code semantics; the extracted tree
  must be searched to find the real Firefox root.
- **Future work:** full BiDi automation, engine updates/rollback, managed
  acquisition for macOS/Linux if warranted.

## References

- `AGENTS.md` §8 (engine abstraction), §9–11 (isolation/lifecycle), §25
  (upstream updates), §45 (cross-platform), §48 (no fake implementations).
- `stages/stage5.md`, `engines/GECKO.md`, `protocols/BIDI.md`,
  `api/RUNTIME_API.md`.
- Implementation: `src-tauri/src/engines/gecko/` and
  `src-tauri/src/engines/common/`.
```
