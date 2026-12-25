# ADR-098 — MCP and Webhooks as the developer surface

**Status:** Accepted  
**Date:** December 2026

## Decision

Developer Mode exposes two focused integrations in Settings:

1. AI access (MCP)
2. Custom Webhooks

The Workflows page no longer has an App events tab. The full webhook manager and builder live in
Settings → Developer Mode → Webhooks, with task-context shortcuts linking to it.

Composio app-event triggers were removed: Composio remains available for normal tool actions, but
event ingestion is custom-webhook only. This keeps webhook delivery deterministic, provider-agnostic,
and free of OAuth trigger-instance/polling-state complexity.

SDK and Playwright gateway code remains in the backend for compatibility, but desktop UI no longer
advertises, configures, or documents it. Existing gateway configuration and connections are not
disabled.

## Consequences

- One authoritative trigger manager; no Settings summary card duplicating the list.
- MCP is the primary AI integration surface.
- Webhook/app-event management is discoverable from task rows and Settings.
- Guide and Diagnostics no longer reference SDK/Playwright.
