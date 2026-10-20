# Keres Browser

Web browser, profile management, and automation software. Isolated
browser profiles on Chromium and Gecko, a Playwright-compatible
automation layer, and native AI control — local-first, with an
account system that stays out of the way until you need Pro.

## Download

Grab the installer for your OS from the
[public releases](https://github.com/tunagy/keres-releases/releases):

| OS                            | Installer                          | Updates via                                                |
| ----------------------------- | ---------------------------------- | ---------------------------------------------------------- |
| Windows (x64)                 | `Keres_*_x64.msi` (or NSIS `.exe`) | In-app (Settings → Updates)                                |
| macOS (Apple Silicon + Intel) | `Keres_*.dmg`                      | In-app                                                     |
| Linux (x64)                   | `.AppImage` (or `.deb`)            | In-app (AppImage swaps itself; `.deb` updates through apt) |

Every update artifact is minisign-signed and verified before it runs.
Installers are Authenticode/Apple-notarization unsigned for now —
SmartScreen/Gatekeeper will ask once on first install; that's expected
and documented, never hidden.

Developers: standalone `keres-cli-<os>` binaries ship on the same page
(see [CLI](#command-line)).

## Five-minute start

1. Create a profile.
2. Choose an environment (`Standard`, `Private`, `Automation`…).
3. Launch it. Browse.

That's the whole default experience. Everything advanced — engines,
networking, automation, AI access — unfolds progressively in Settings.

## Command line

```text
keres open "Client A"     # launch a profile (creates it if missing)
keres run my-task         # run a task by name
keres status              # health + counts
keres doctor              # diagnose problems
```

Full reference: [`docs/CLI.md`](docs/CLI.md). `keres help <topic>` in
the terminal always matches your binary.

## What Keres is

- **Profiles** — isolated, persistent browser environments (cookies,
  storage, extensions, network, per-profile).
- **Engines** — Chromium and Gecko behind one abstraction; Camoufox for
  Pro automation work.
- **Automation** — one API over CDP/BiDi; Playwright-compatible gateway
  for existing scripts; record → replay → schedule built in.
- **Agents** — AI browser operators with approvals, memory, and
  human-in-the-loop; MCP server included for external agents.
- **Local-first** — profiles, automation, and backups work with no
  account. Sign in only for Pro, sync-adjacent features, and support.

## Documentation map

| Path                 | For                                           |
| -------------------- | --------------------------------------------- |
| `docs/CLI.md`        | CLI users: install, reference, scripting      |
| `docs/PRODUCT.md`    | What the product is and isn't                 |
| `docs/architecture/` | System, runtime, profile, automation, MCP…    |
| `api/`               | Machine contracts (CLI, automation, gateway…) |
| `docs/RELEASE.md`    | Cutting a release (maintainers)               |
| `decisions/`         | Architecture Decision Records                 |

## Development

Prerequisites: Node 22, Rust stable, and (Linux only)
`libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`.

```text
npm ci
npm run tauri dev        # desktop app (Vite + Tauri)
cargo test --lib         # Rust suites (src-tauri)
npm test                 # frontend suites
npm --prefix server test # backend suites
```

CI runs frontend checks plus Rust checks on Windows, macOS, and Linux.
Tagging `vX.Y.Z` builds signed installers for all three OSes and
publishes the update feed (see `docs/RELEASE.md`).

`AGENTS.md` is the authoritative instruction set for AI coding agents
working in this repo — read it before modifying code.
