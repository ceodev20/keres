# CLI_API.md

**Project:** Keres
**Stage:** 28 — Keres CLI
**Status:** Implemented (v1)

---

## 1. Purpose

The `keres` command line is a headless interface to the same Keres Core the
Desktop uses. It is built from the same crate (`cargo build --bin keres-cli`,
binary `keres-cli`, presenting as `keres`) and shares storage, keyring, and
licensing with the Desktop, so work done in one surface appears in the other.

The STAGES.md examples (`auth login`, `profile list`, `agent run`, …) are
illustrative. This document is the authoritative v1 command reference.

---

## 2. Form

```text
keres <resource> <action> [options]
keres <verb> <target>          (DWIM shortcuts: open, run, stop)
keres                          (interactive menu on a terminal)
```

Resource names accept plurals (`profiles`, `agents`, `tasks`, …) and common
action aliases (`ls`→`list`, `rm`→`delete`, `new`→`create`, `show`→`get`,
`exec`→`run`). Every command accepts a resource by exact id, exact name
(case-insensitive), unique id prefix, or unambiguous name fragment.

Global flags (anywhere): `--output json|table` (default `table`),
`--yes` (skip confirmations), `--dry-run` (mutations only print intent).

---

## 3. Exit codes (stable)

```text
0  success        1  general error      2  invalid command/args
3  not found      4  permission/entitlement denied
5  runtime error  6  connection error   7  cancelled
8  validation error
```

`KeresError.code` maps deterministically (see `cli/output.rs`); `--output
json` failures print `{"ok": false, "error": {"code", "message", "hint"?}}`.

---

## 4. Commands

### auth — account and Pro entitlement (ungated)

```text
keres auth login [--email ADDRESS]   browser-link sign-in + poll (10 min cap)
keres auth logout                    confirm-guarded local sign-out
keres auth status                    plan, CLI access, profile cap, devices, server
keres auth devices                   list registered devices
keres auth device-revoke ID          confirm-guarded revoke
keres auth upgrade                   print the Pro checkout link
keres auth backend [--set URL|--default|--local-only]
```

### profile — browser workspaces (Pro)

```text
keres profile list
keres profile create NAME [--engine automatic|chromium|gecko|camoufox]
  [--env standard|private|automation|developer] [--network direct|socks5|http|https]
  [--proxy-host H] [--proxy-port P] [--proxy-proto socks5|http|https]
  [--proxy-user U (password prompted)] [--url STARTUP_URL] [--headless]
keres profile open NAME              launch (== start)
keres profile start NAME
keres profile stop NAME
keres profile get NAME
keres profile update NAME [--rename NEW] [--engine E] [--env V]
keres profile delete NAME [--force]  confirm-guarded; refuses silently-never
keres profile export NAME [--output FILE.kprofile]
keres profile import FILE [--as NAME]
```

Creation enforces the Free profile cap before authorization (upgrade message,
never a permission denial), then the `ProfileCreate` enterprise guard and
ownership registration — the same order as IPC `profile_create`.

### session — live browser connections (Pro)

```text
keres session list
keres session open --profile NAME | --runtime ID   (launches the profile if needed)
keres session close ID
keres session pages ID
keres session page-open ID [--url URL]   (navigates via the automation API)
keres session page-close ID PAGE
keres session page-focus ID PAGE
keres session snapshot ID|--profile NAME [--url URL] [--page PAGE]   (ANY content tree: refs + -> href)
keres session evaluate ID|--profile NAME [--url URL] --script JS [--page PAGE]
  (ANY content via page JavaScript, JSON-safe: headings, paragraphs, tables,
  images, prices, comments — e.g. --script "JSON.stringify({h1: document.querySelector('h1').innerText})")
keres session read ID|--profile NAME [--url URL] --target CSS [--kind text|attr|html] [--name ATTR] [--page PAGE]
  (ANY single element: text, any attribute, outerHTML)
keres session scrape --profile NAME [--url URL] [--top N] [--open-topics] [--page PAGE] [--selector CSS]
  (generic top-N link scraper for ANY page: text+href+abs via --selector,
  default `a`; on nairaland URLs auto-applies the topic filter; --open-topics
  visits each link and extracts poster/author via by-Name(op) → meta/rel-author;
  fully custom extractions remain `session evaluate --script JS`)
```

### runtime — browser processes (Pro)

```text
keres runtime list | health [ID] | start|stop|restart|recover ID | endpoint ID [--bidi]
```

### engine — engine runtimes (Pro; install/rollback need EngineManage)

```text
keres engine status [chromium|gecko|camoufox] | discover
keres engine install ENGINE | diagnostics ENGINE | update-check ENGINE | rollback ENGINE
```

### env — browser environment presets (Pro)

```text
keres env get|validate|audit|regenerate --profile NAME | NAME
```

`regenerate` is confirm-guarded (sites see a new identity) and refused while
the profile has an active runtime (`ENVIRONMENT_LOCKED`).

### network — per-profile connectivity (Pro)

```text
keres network get|validate|test --profile NAME | NAME
```

### agent — AI browser operators (Pro)

```text
keres agent list
keres agent create NAME [--helper|--observer] [--profile P] [--goal G]
  [--provider openai|anthropic|google|deepseek|…] [--model M] [--instructions T]
keres agent get NAME | delete NAME (refuses while running; confirm-guarded)
keres agent run NAME [--goal "…"|--prompt "…"] [--wait] [--timeout MS]
keres agent cancel|pause|resume EXEC
keres agent approvals | approve ID [--deny]   (confirm-guarded human gate)
keres agent executions NAME
keres agent memory NAME [--add "note"|--clear]
```

`create` defaults: Helper mode (`BrowseAndInteract`), first configured
provider, first tool-capable catalog model, interactive profile picker when
several profiles exist. `--goal` at creation runs immediately after creating.

### task — durable work (Pro)

```text
keres task list [--status STATUS]
keres task create NAME --agent A --goal "…" [--instructions I]
  [--priority low|normal|high|critical] [--timeout MS]
keres task get|validate|run|pause|resume|cancel|rearm|duplicate NAME
keres task delete NAME (confirm-guarded; refused while an attempt is running — cancel first)
keres task attempts NAME | deliveries NAME
```

`run` mirrors IPC exactly: drafts activate, finished tasks re-arm, everything
funnels into QUEUED — never terminal→RUNNING.

### schedule — when tasks run (Pro)

```text
keres schedule list
keres schedule set --task T --every once|daily|weekday|weekend|weekly|monthly|interval
  [--at HH:MM] [--days mon,wed,fri] [--date DD] [--once-at YYYY-MM-DDTHH:MM]
  [--interval-ms N] [--timezone IANA|UTC] [--cron "M H dom mon dow"]
keres schedule preview --task T [--count N]
keres schedule pause|resume|disable|enable|clear --task T
```

No cron knowledge required. `--timezone NAME` pairs with the machine's local
UTC offset (same contract as the Desktop's Intl-supplied offset); pure
`UTC` (default) uses offset 0. Draft tasks activate automatically (printed).

### provider — AI keys, keyring-only, never displayed (Pro)

```text
keres provider status
keres provider setup ID [--api-key KEY] [--base-url URL]   (prompts when missing)
keres provider test ID | disconnect ID (confirm-guarded)
```

### mcp / gateway — AI and developer access (Pro; token ops need SecurityManage)

```text
keres mcp status | rotate-token [--reveal]
keres gateway status | rotate-token [--reveal]
keres gateway token                              (current token, no rotation)
keres gateway serve                              (headless gateway until Ctrl+C)
```

Rotation invalidates connected clients immediately, by design. The token
prints only with `--reveal`, once — or with `keres gateway token`, which
reveals the CURRENT token without invalidating anyone's connection.

`keres gateway serve` runs the automation gateway with no window until the
process is stopped: the way a script or a CI job drives Keres. A
short-lived command never binds the MCP or gateway ports, so the CLI keeps
working while the desktop app (or a serving gateway) is running.

### connectors — external apps via Composio (Pro)

```text
keres connectors status (includes connected accounts)
keres connectors connect SERVICE        (prints the OAuth link)
keres connectors tools [--toolkit K]
keres connectors run TOOL --params '{"…"}'
keres connectors disconnect ID          (confirm-guarded)
```

### backup — your workspace, in files you own (Pro)

```text
keres backup create --profile NAME [--output FILE]   (refuses live profiles)
keres backup workspace [--profiles A,B] [--no-agents] [--no-tasks]
  [--no-config] [--no-enterprise] [--include-recordings]
  [--output FILE] [--encrypt]                        (full workspace)
keres backup restore FILE [--as NAME] [--only kind:id,…]
  [--exclude kind:id,…] [--replace]                  (auto-detects format)
keres backup inspect FILE | verify FILE
keres backup history
keres backup list [--dir DIR]
```

A `.kprofile` is a zip of one `profiles/<id>/` directory plus
`manifest.json` and `integrity.json` (Stage 30 per-file SHA-256 ledger;
restores verify it when present, older files without it stay restorable).
A `.kbackup` is a workspace zip (`manifest.json` + `workspace/profiles`,
`agents`, `tasks`, `config`, `enterprise`, opt-in `recordings`) with
optional password encryption (stdin or `KERES_BACKUP_PASSWORD`, never a
flag). Restores extract to staging first (a corrupt archive never leaves a
half-restored workspace), validate structurally plus via `profiles.get`,
skip existing items unless `--replace` (confirm-guarded, restore-point
rollback), and report credential references to re-enter (`needsReauth`).
`--dry-run` prints the plan. Files are user-owned; Keres never uploads
them. Full contract: `api/BACKUP_API.md` (Stage 30, ADR-036).

### koofr — your Koofr storage, for `.kbackup` files (Pro)

```text
keres koofr status
keres koofr connect you@example.com            (app password via KOOFR_APP_PASSWORD or prompt, never a flag)
keres koofr disconnect | test | list
keres koofr upload FILE                        (local .kbackup → Koofr)
keres koofr download NAME [--output FILE]      (remote backup → local path; restore with `keres backup restore`)
keres koofr delete NAME                        (prune the shelf; confirm-guarded, or --yes)
keres koofr backup-now [--encrypt]             (fresh full-workspace backup, straight to Koofr)
```

Same `KoofrManager` (keyring account, WebDAV backend, 1 GiB caps) as the
Desktop Settings card and the `koofr_*` IPC — manual sync only, no
auto-upload. `backup-now` reuses engine-internal temp staging, so the
user-facing "inside the workspace" destination guard does not apply.
`upload` accepts any local file name: the REMOTE name is sanitised
(lowercase, URL-safe) rather than refused, and the local file is never
renamed.
Full contract: `api/KOOFR_API.md`.

### server — headless health (status ungated)

```text
keres server status
```

`start|stop|restart` honestly refuse in this build: background daemons arrive
with Stage 31. `status` already reports runtimes, sessions, and listeners.

### update — application updates (ungated)

```text
keres update status | check | install (confirm-guarded; exits for the installer)
```

### logs / status / doctor (ungated)

```text
keres status                 version, plan, profile/session/runtime/agent/task counts
keres doctor                 storage, profiles, engines, account-server reachability
keres logs [--profile|--agent|--task X] [--lines N]   tails keres.log (2 MB cap/file)
```

### DWIM verbs (Pro, gated like their targets)

```text
keres open "Client A"        launch; creates with defaults when missing
keres run my-task            tasks first, then agents; --goal "…" for agents
keres stop "Client A"        profile → session → runtime → running execution
```

---

## 5. Non-goals (deferred, refused honestly)

Background service management (`server start|stop`), cross-device sync
(Stage 29), cloud execution (Stage 31), `agent update` (delete + create
in v1).

---

## 6. Verification

- `cargo check` + `cargo check --tests`: clean.
- `cargo clippy`: no warnings in `cli/`.
- Unit tests (`src-tauri/src/cli/tests.rs`): parser, aliases, resolution,
  schedule math, exit-code mapping.
- Integration tests (`src-tauri/tests/cli_integration.rs`): full-surface
  parse coverage + live exit codes for ungated commands.
- Live binary verified: `version`, `help`, `auth status`, `status`,
  `doctor`, `logs`, `update status`, entitlement refusal (`profile list` →
  exit 4 + JSON envelope + upgrade hint), unknown command (exit 2).
- Note: this workstation cannot link the full `--lib` test harness (2 GB
  RAM) or run Pro-gated paths (Free account); both run in CI and on dev
  machines. Gated arms are line-identical manager calls to their IPC twins.
