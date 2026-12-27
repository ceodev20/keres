# Keres MCP

MCP is the AI-agent interface to the same Keres Core. It never bypasses the
Automation API or the permission engine.

## Tool tiers

| Tier | Examples |
| --- | --- |
| Safe | `browser_sessions`, `browser_pages`, `browser_snapshot`, `browser_screenshot` |
| Standard | `browser_navigate`, `browser_click`, `browser_type`, `browser_open`, `browser_close` |
| Advanced | `browser_evaluate`, cookies/storage/inspection tools |
| Privileged | profile launch/stop lifecycle tools |

The active preset (`observe_only`, `browse_and_interact`, `fully_automate`)
caps which tiers are listed and callable. The permission engine remains the
final authority for every browser action.

## Cloud

Cloud is account-scoped and is exposed through the CLI (`keres cloud ...`) and
the SDK (`KeresCloudClient`) with the same HTTPS API the Desktop uses. MCP
currently exposes browser control; it does not proxy cloud control-plane calls
or attach an MCP session directly to a cloud machine. Cloud machines use the
secured remote-login session for interactive work and scheduled/manual jobs for
unattended work.

Direct Playwright/CDP attachment to cloud profiles is also not part of this
build: the cloud runner binds Chromium's devtools port to loopback inside the
machine, and no authenticated CDP/BiDi WebSocket proxy exists yet. Adding one
is an architectural change that needs its own ADR and threat review.

## Workflow authoring and capture (ADR-100)

Settings → AI access has a separate **Let agents create and edit workflows and tasks**
toggle (default off). When enabled, an MCP client can use the same shared
`WorkflowAuthoring` service as Task Studio: plan with Keres AI, capture live
browser work (with the existing pill/Task Studio view), compose any step kind,
verify/prove before adding, save canonical revisions, promote AI steps, and
manage tasks, schedules, watches and workspace files. The browser access preset
still caps which steps a connection may author and `WorkflowAuthority` is
enforced at authoring and playback. See `api/MCP_API.md` §5b.
