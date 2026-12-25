# ADR-098 — MCP and Webhooks as the developer surface

**Status:** Accepted  
**Date:** December 2026

## Decision

Developer Mode exposes two focused integrations in Settings:

1. AI access (MCP)
2. Webhooks & app events

The Workflows page no longer has an App events tab. The full trigger manager and builder live in
Settings → Developer Mode → Webhooks & app events, with task-context shortcuts linking to it.

SDK and Playwright gateway code remains in the backend for compatibility, but desktop UI no longer
advertises, configures, or documents it. Existing gateway configuration and connections are not
disabled.

## Consequences

- One authoritative trigger manager; no Settings summary card duplicating the list.
- MCP is the primary AI integration surface.
- Webhook/app-event management is discoverable from task rows and Settings.
- Guide and Diagnostics no longer reference SDK/Playwright.
