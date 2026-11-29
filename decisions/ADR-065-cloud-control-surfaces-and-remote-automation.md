# ADR-065 — Cloud Control Surfaces and Remote Automation

**Status:** Accepted for CLI/SDK control surfaces; Proposed for cloud CDP/BiDi
**Date:** November 2026
**Related:** ADR-060 (managed cloud execution), ADR-061 (escrow), ADR-062
(Cloud Files backups), `api/CLOUD_API.md`, `docs/cli/CLOUD.md`,
`docs/sdk/CLOUD.md`

---

## 1. Context

The Desktop is not the only client. Users script with the CLI and SDK, and
agents use MCP. Cloud resources (machines, bundles, schedules, jobs, Cloud
Files) are account-scoped HTTP APIs. The local browser gateway is a different
boundary: it drives browser sessions on the user's machine.

Cloud machines currently support:

- scheduled/manual task execution;
- a secured noVNC remote-login session;
- no direct browser automation socket outside the machine.

## 2. Decision — control surfaces

- CLI exposes typed cloud commands for the common resources, plus
  `keres cloud api METHOD /v1/cloud/...` for the remaining endpoints. The
  escape hatch is restricted to `/v1/cloud/` and still passes the normal
  session and entitlement checks.
- `@keres/sdk` exposes `KeresCloudClient` with methods for machines, encrypted
  bundles, runs, schedules, jobs, Cloud Files, remote login, enrollment, usage,
  and checkout. It is a separate client from the local browser gateway.
- MCP remains the browser-automation surface. Cloud control is not tunneled
  through MCP; doing so would mix an account control plane with a local
  browser permission model.

## 3. Decision — remote automation (proposed, not enabled)

Direct Playwright/CDP or BiDi attachment to a cloud profile requires:

1. A machine-local protocol proxy bound to a Fly service, never the public
   internet without authentication.
2. A per-session, short-lived Worker URL (`/v1/cloud/sessions/:id/cdp`) that
   verifies the Keres session token, adds a deployment HMAC, and routes to the
   specific Fly machine (`fly-force-instance-id`).
3. The runner-side proxy validates the HMAC and forwards to Chromium's
   loopback devtools port (Chromium only initially; BiDi needs a separate
   adapter).
4. A new Fly service port, machine env secret, and Worker secret; CDP is never
   exposed on the VNC port and never accepts unauthenticated connections.
5. Playwright `connectOverCDP` / SDK `remoteDebug()` examples and tests against
   a real machine.

Until that proxy, HMAC, and threat review exist, Keres does **not** expose a
cloud CDP/BiDi socket. Interactive cloud work uses noVNC; unattended work uses
cloud jobs. This avoids shipping an unauthenticated browser-control endpoint.

### Focus telemetry (implemented)

The interactive PWA uses an authenticated loopback focus WebSocket through the
existing nginx `/control` path. It reads only active-element state and visible
editable rectangles from the browser through the existing SessionManager
automation backend. It does not expose CDP/BiDi, execute page scripts on behalf
of the PWA, inject native text, or return field values. This keeps the cloud
automation proxy decision above separate from the narrower UI need to open the
mobile keyboard only for editable fields.

## 4. Consequences

- CLI/SDK users can manage the cloud platform without the Desktop.
- MCP users keep the stable browser tool surface; cloud control is deliberately
  out of scope for MCP until permissions can be expressed per account resource.
- A future CDP proxy is an additive, separately reviewed feature, not a silent
  change to the existing remote-login session.
