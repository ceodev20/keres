# Keres CLI

`keres` is the scriptable interface to the same Core the Desktop app uses.
There is one runtime, one profile store, one task system, and one permission
engine. The CLI is another surface over that Core, not a second Keres.

## Form

```text
keres <resource> <action> [options]
```

Run `keres help` or `keres help <resource>` for the built-in reference.

## Global flags

| Flag | Effect |
| --- | --- |
| `--output json` | Machine-readable JSON envelope. |
| `--output table` | Human table (default). |
| `--yes` | Skip destructive confirmations. |
| `--dry-run` | Show what would happen without writing. |

## Authentication and entitlement

Most workspace and cloud commands require a signed-in Keres account. The CLI
itself is included on Free and Pro; cloud is part of Pro.

```bash
keres auth login --email you@example.com
keres auth status
keres auth upgrade
keres auth devices
keres auth logout
```

Shortcuts:

```bash
keres open "Client A"      # launch a profile, creating it if missing
keres run "Daily report"   # run a task or agent by name
keres stop "Client A"      # stop a profile, session, runtime, or execution
```

## Guides

- [Core workspace: profiles, sessions, runtimes, engines, network](CORE.md)
- [Agents, tasks, schedules, AI providers](WORK.md)
- [Keres Cloud](CLOUD.md)
- [Backups and saved files](BACKUP.md)
