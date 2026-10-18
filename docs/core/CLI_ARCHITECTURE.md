````markdown
# CLI_ARCHITECTURE.md

**Project:** Keres  
**Status:** Implemented (Stage 28, v1 — see `api/CLI_API.md` for the command reference)

> Stage 28 note: the CLI ships as the `keres-cli` binary (presenting as
> `keres`), built from the same crate with zero new dependencies. It boots
> the identical manager stack headless through the shared `build_*`
> constructors (`src-tauri/src/cli/core.rs`) and the same storage dirs
> (`StoragePaths::resolve_headless`). STAGES.md examples were illustrative;
> v1 covers profiles, sessions, runtimes, engines, environments, networks,
> agents, tasks, schedules, providers, MCP, gateway, connectors, backups,
> server health, updates, logs, status, and doctor.

---

## 1. Purpose

The Keres CLI provides a technical interface for managing and operating Keres without the desktop application.

It is designed for:

- Developers
- System administrators
- Cloud deployments
- Automation scripts
- CI/CD
- Headless environments

The CLI uses Keres Core and must not implement duplicate runtime logic.

---

## 2. Architecture

```text
                    Keres CLI
                        │
                 Command Layer
                        │
                 Keres Core API
                        │
        ┌───────────────┼────────────────┐
        ↓               ↓                ↓
    Profiles         Agents           Server
    Sessions         Tasks            Runtime
    Engines          Scheduler         Storage
    Backups          Connectors        Logs
````

---

## 3. Core Principles

### Core First

The CLI is an interface to Keres Core.

### Scriptable

Commands must support automation and predictable exit codes.

### Human Friendly

Default output should be concise and readable.

### Machine Friendly

Commands should support structured output such as JSON where appropriate.

### Safe by Default

Destructive operations require explicit confirmation or a non-interactive confirmation flag.

### Choices Over Configuration

Common operations should use simple commands and sensible defaults.

---

## 4. Command Structure

```text
keres <resource> <action> [options]
```

Examples:

```bash
keres profile list
keres profile create "Client A"
keres profile start "Client A"

keres agent list
keres agent run sales-agent

keres task list
keres task run task-id

keres backup create profile-id
keres profile restore backup.kprofile

keres server status
keres logs
```

---

## 5. Primary Commands

### Profiles

```bash
keres profile list
keres profile create
keres profile start
keres profile stop
keres profile delete
keres profile export
keres profile import
keres profile backup
keres profile restore
```

### Sessions

```bash
keres session list
keres session start
keres session stop
keres session inspect
```

### Agents

```bash
keres agent list
keres agent create
keres agent inspect
keres agent run
keres agent pause
keres agent resume
keres agent stop
```

### Tasks

```bash
keres task list
keres task create
keres task inspect
keres task run
keres task pause
keres task resume
keres task cancel
```

### Schedules

```bash
keres schedule list
keres schedule create
keres schedule enable
keres schedule disable
keres schedule delete
```

### Backups

```bash
keres backup list
keres backup create
keres backup restore
```

### Server

```bash
keres server status
keres server start
keres server stop
keres server restart
```

### Diagnostics

```bash
keres status
keres doctor
keres logs
keres version
```

---

## 6. Profile Management

Profiles created on Desktop must be manageable through the CLI.

Example:

```bash
keres profile list
```

```text
NAME          ENGINE      STATUS
Client A      Chromium    Ready
Client B      Gecko       Running
Research      Chromium    Stopped
```

Profiles can be exported and restored between compatible environments.

```bash
keres profile export "Client A" --output client-a.kprofile
```

```bash
keres profile import client-a.kprofile
```

---

## 7. Server Operation

The CLI must support fully headless Keres deployments.

```text
Cloud Server
     │
 Keres CLI
     │
 Keres Core
     │
 Browser / Agents / Tasks
```

The server must not require the desktop UI to operate.

---

## 8. Interactive Mode

Running:

```bash
keres
```

may launch an interactive terminal interface.

```text
Keres

1. Profiles
2. Agents
3. Tasks
4. Schedules
5. Sessions
6. Backups
7. Logs
8. Server
9. Diagnostics

Select:
```

Interactive mode is an interface convenience, not a separate runtime.

---

## 9. Non-Interactive Mode

Every administrative operation intended for automation should support non-interactive execution.

Example:

```bash
keres profile start "Client A" --yes
```

Scripts must never depend on terminal prompts.

---

## 10. Output Formats

Human-readable output is the default.

Machine-readable output should be available where useful:

```bash
keres profile list --output json
```

Example:

```json
{
  "profiles": [
    {
      "name": "Client A",
      "engine": "chromium",
      "status": "ready"
    }
  ]
}
```

Supported formats should include:

* `table`
* `json`

Additional formats may be added later.

---

## 11. Exit Codes

The CLI must provide predictable exit codes.

```text
0   Success
1   General error
2   Invalid command or arguments
3   Resource not found
4   Permission denied
5   Runtime error
6   Connection error
7   Operation cancelled
8   Validation error
```

Exact codes may evolve but must remain documented and stable once released.

---

## 12. Authentication

The CLI must support:

* Local authentication
* Remote Keres server authentication
* API tokens
* Device pairing where appropriate
* Credential revocation

Credentials must never be printed in normal command output.

---

## 13. Remote Servers

A user may connect the CLI to a remote Keres instance.

```bash
keres server connect production
```

Then:

```bash
keres profile list
keres agent list
keres task list
```

can operate against the configured remote server.

The CLI must clearly indicate when an operation targets a remote environment.

---

## 14. Configuration

Configuration should use sensible defaults.

Typical configuration:

```text
Keres endpoint
Authentication
Default output format
Default profile
Logging preferences
```

Advanced runtime configuration must remain optional.

---

## 15. Safety

The CLI must protect destructive operations.

Example:

```bash
keres profile delete "Client A"
```

should require confirmation unless explicitly running in an approved non-interactive mode.

Operations affecting:

* Profiles
* Credentials
* Sessions
* Agents
* Production tasks
* Remote servers

must have appropriate safeguards.

---

## 16. Logging

The CLI should provide access to Keres Core logs without owning the logging system.

```bash
keres logs
```

Filtering:

```bash
keres logs --profile "Client A"
keres logs --agent sales-agent
keres logs --task task-id
```

---

## 17. Compatibility

The CLI must work with the same Keres Core version it is designed for.

Remote CLI/Core version incompatibilities must produce a clear error instead of silently executing unsupported operations.

---

## 18. Extensibility

The CLI should allow future command groups without changing Core architecture.

Potential future commands:

```text
keres plugin
keres engine
keres connector
keres workspace
keres organization
keres deployment
```

---

## 19. Non-Goals

The CLI should not:

* Reimplement browser automation
* Reimplement agent execution
* Store independent profile state
* Contain UI-specific business logic
* Depend on the Tauri desktop application
* Require a graphical environment

---

## 20. Architectural Rule

**The Keres CLI is an administrative and automation interface to Keres Core.**

It must be possible to operate a complete Keres deployment using:

```text
Keres Core
+
CLI
```

without installing or running the Keres Desktop application.

```
```
