# Keres CLI (`keres`)

The command line for Keres Browser: the same Core the desktop app uses —
profiles, sessions, runtimes, agents, tasks, backups — headless and
scriptable. Anything you can do in the UI, you can do here, plus a few
things the UI doesn't offer (JSON output, dry runs, headless health).

If a command below doesn't do what this page says, `keres help <topic>`
is the tiebreaker: built-in help always matches the binary you run.

## Install

Download the binary for your OS from the
[public releases](https://github.com/tunagy/keres-releases/releases)
(`keres-cli-windows-x86_64.exe`, `keres-cli-macos-universal`,
`keres-cli-linux-x86_64`), put it on your `PATH` as `keres` (macOS/Linux:
`chmod +x`), and check it:

```text
keres version
keres status
keres doctor
```

Or build it yourself (Rust stable required):

```text
cargo build --release --bin keres-cli
./target/release/keres-cli status
```

`keres doctor` diagnoses common problems (missing engines, bad config,
backend unreachable). Run it first when something feels off.

## First 60 seconds

```text
keres open "Client A"          # launch a profile (creates it if missing)
keres run my-task              # run a task by name
keres status                   # health + counts
```

## The short verbs (DWIM)

The most common flows need no taxonomy:

| Command | Does |
| ------- | ---- |
| `keres open "NAME"` | Launch a profile (creates it with defaults if missing) |
| `keres run NAME [--goal "..."]` | Run a task (or agent) by name or id |
| `keres stop NAME` | Stop a profile / runtime / session / execution by name or id |
| `keres status` | Health + counts |
| `keres doctor` | Diagnose problems |
| `keres logs` | Recent logs |
| `keres menu` | Interactive menu |
| `keres version` | Print version |

Everything else is `keres <resource> <action> [options]`. Singular and
plural resource names both work, and common aliases (`ls`, `rm`, `new`,
`show`) are accepted.

## Global flags and exit codes

```text
--output json|table   # tables by default, JSON for scripts
--yes                 # skip confirmations (destructive ops ask first otherwise)
--dry-run             # show what would happen without doing it
```

Exit codes are stable for scripts:

| Code | Meaning |
| ---- | ------- |
| 0 | Success |
| 1 | General failure |
| 2 | Invalid arguments (`keres help` shows usage) |
| 3 | Not found (profile/task/agent/… doesn't exist) |
| 4 | Permission denied |
| 5 | Runtime failure (browser/engine) |
| 6 | Connection failure (backend/network) |
| 7 | Cancelled |
| 8 | Validation failure |

Scripting example (PowerShell):

```powershell
$profiles = keres profile list --output json | ConvertFrom-Json
keres task run nightly --output json
if ($LASTEXITCODE -ne 0) { throw "task failed" }
```

## Reference

### `keres auth` — account and Pro entitlement

```text
keres auth login [--email you@example.com]   # sign in (link opens in your browser)
keres auth logout / status / devices
keres auth device-revoke ID / device-approve ID [--deny]
keres auth upgrade                            # start Pro checkout
keres auth backend [--set URL | --default | --local-only]
```

Keys and sessions live in the OS keyring; the CLI never prints secrets.

### `keres profile` — browser workspaces

```text
keres profile list
keres profile create NAME [--engine chromium|gecko|camoufox]
  [--env standard|private|automation|developer] [--as host|windows|linux|macos|android|ios]
  [--device desktop|laptop|tablet|mobile]
  [--network direct|socks5|http] [--proxy-host H --proxy-port P] [--url URL] [--headless]
keres profile open NAME                       # launch (start browsing)
keres profile get NAME                        # details
keres profile start NAME / stop NAME [--force]
keres profile update NAME [--rename NEW] [--engine E] [--env V]
keres profile delete NAME                     # asks first unless --yes
keres profile export NAME [--output FILE] [--include-logins --from-state STATE.json]
keres profile import FILE [--as NAME]
keres profile capture-logins NAME             # save running logins to encrypted vault
keres profile inject-logins NAME              # restore the vault into the running profile
```

Choose, don't configure: `--env private` beats a dozen fingerprint flags.
Replicate a real device with two choices: `--device mobile --as android`
(phone screen + handheld identity) or `--device tablet --as ios` (tablet
screen + iPad identity). Mobile needs a mobile OS pin and vice versa —
incoherent pairs fail with a message, never silent coercion. Camoufox is a
desktop variant and refuses mobile identities.

### `keres session` — live browser connections

```text
keres session list / open --profile NAME | open --runtime ID / close ID
keres session pages ID / page-open ID [--url URL] / page-close ID PAGE / page-focus ID PAGE
keres session snapshot ID|--profile NAME [--url URL] [--page PAGE]
keres session evaluate ID|--profile NAME --script JS [--page PAGE]
keres session read ID|--profile NAME --target CSS [--kind text|attr|html] [--name ATTR]
keres session scrape ID|--profile NAME [--top N] [--selector CSS] [--open-topics]
```

### `keres runtime` — browser processes

```text
keres runtime list / health [ID]
keres runtime start|stop|restart|recover ID
keres runtime endpoint ID [--bidi]
```

### `keres engine` — browser engine runtimes

```text
keres engine status [chromium|gecko|camoufox] / discover
keres engine install|diagnostics|update-check|rollback ENGINE
```

### `keres env` — browser environment presets

```text
keres env get|validate|audit|regenerate --profile NAME
keres env appearance --profile NAME [--set host|windows|linux|macos|android|ios]
keres env device --profile NAME [--set desktop|laptop|tablet|mobile]
```

### `keres network` — per-profile connectivity

```text
keres network get|validate|test --profile NAME
```

### `keres agent` — AI browser operators

```text
keres agent list
keres agent create NAME [--helper|--observer] [--profile P] [--goal G]
  [--provider openai|anthropic|google|deepseek|...] [--model M]
keres agent get NAME / delete NAME
keres agent run NAME [--goal "..." | --prompt "..."] [--wait]
keres agent cancel|pause|resume EXEC
keres agent approvals / approve ID [--deny]
keres agent executions NAME                       # finished-run history
keres agent memory NAME [--add "note" | --clear]
```

### `keres task` — durable work for agents

```text
keres task list [--status draft|ready|running|...]
keres task create NAME --agent A --goal "..." [--priority low|normal|high|urgent]
keres task create NAME --recording REC [--agent A]   # replay a recording
keres task get|validate|run|pause|resume|cancel|rearm|duplicate NAME
keres task attempts NAME / deliveries NAME
```

### `keres schedule` — when tasks run (presets, no cron needed)

```text
keres schedule list                                  # all schedules + next run
keres schedule set --task T --every daily|weekday|weekend|weekly|monthly|once|interval
  --at 09:00 [--days mon,wed,fri] [--date 15] [--once-at 2026-10-01T09:00]
  [--interval-ms 3600000] [--timezone "Africa/Lagos"|profile] [--cron "0 9 * * *"]
keres schedule preview --task T [--count 5]
keres schedule pause|resume|disable|enable|clear --task T
```

### `keres provider` — AI provider keys

Keys live in the OS keyring and are never shown back.

```text
keres provider status / setup ID [--api-key KEY] [--base-url URL]
keres provider test ID / disconnect ID
```

### `keres mcp` / `keres gateway` — machine access

```text
keres mcp status / rotate-token [--reveal]
keres gateway status / rotate-token [--reveal]   # Playwright-compatible endpoint
keres gateway token                               # show the current token (no rotation)
keres gateway serve                               # run the gateway headless until Ctrl+C
```

Point Playwright at the gateway endpoint with the token to drive Keres
browsers from existing scripts. `keres gateway serve` is the headless
mode: no window, the endpoint stays up, Ctrl+C stops it — the way a CI
job or a script drives Keres.

```bash
keres gateway serve
# in another shell
KERES_GATEWAY_ENDPOINT=ws://127.0.0.1:9379/gateway \
KERES_GATEWAY_TOKEN=$(keres gateway token) \
  node my-playwright-script.mjs
```

A short-lived command never binds the MCP or gateway ports, so the CLI
keeps working while the desktop app (or `keres gateway serve`) is
running.

### `keres connectors` — external apps via Composio

```text
keres connectors status / connect SERVICE [--account A] / tools [--toolkit K]
keres connectors run TOOL --params '{"to":"..."}' / disconnect ID
```

First connect is free; ongoing runs use the integration trial, then Pro
(see `keres auth upgrade`).

### `keres backup` / `keres koofr` — your workspace, in files you own

```text
keres backup create --profile NAME [--output FILE]          # single profile (.kprofile)
keres backup workspace [--profiles A,B] [--no-agents] [--no-tasks]
  [--no-config] [--no-enterprise] [--include-recordings] [--output FILE] [--encrypt]
keres backup restore FILE [--as NAME] [--only kind:id,...] [--exclude ...] [--replace]
keres backup inspect FILE / verify FILE / history / list [--dir DIR]
keres koofr status
keres koofr connect you@example.com                         # app password via KOOFR_APP_PASSWORD or prompt
keres koofr disconnect / test / list
keres koofr upload FILE / download NAME [--output FILE]
keres koofr delete NAME                                      # prune the shelf (asks first)
keres koofr backup-now [--encrypt]                          # straight to Koofr
```

Moving a workspace between two machines:

```bash
# machine A
keres backup workspace --output workspace.kbackup
keres koofr upload workspace.kbackup

# machine B
keres koofr list
keres koofr download workspace.kbackup --output workspace.kbackup
keres backup restore workspace.kbackup
```

### `keres update` — application updates

```text
keres update status / check / install
```

Checks the signed public feed; each OS installs its own artifact
(Windows MSI/NSIS handoff, macOS bundle swap, Linux AppImage swap —
package-manager installs update through apt instead).

### `keres server` / `keres logs`

```text
keres server status        # headless health (start/stop managed by the desktop app)
keres logs [--profile NAME] [--agent NAME] [--task NAME] [--lines N]
```

## Suspended machines

If an account or install is suspended, every command that *does*
something refuses with the operator's notice — only reads, stops,
sign-out, backup/export, and `status` keep working. This is enforced in
the Core managers, not the UI, so it holds identically in the desktop
app, the CLI, MCP, and scheduled tasks.

## Help and contracts

- `keres help` — overview; `keres help <topic>` — per-resource details.
- `api/CLI_API.md` — the machine contract (command model, output shapes).
- `docs/core/CLI_ARCHITECTURE.md` — how the CLI shares Core with desktop.
