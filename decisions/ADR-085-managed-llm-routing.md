# ADR-085 — Managed LLM Routing and Residency

**Status:** Accepted — implemented (Stage 32F)
**Date:** November 2026
**Related:** ADR-081, ADR-084

## Context

Managed runs need a predictable, low-cost default model with automatic
failover, while some agency clients require US/EU zero-data-retention routing.
Forcing users to buy keys creates onboarding friction; forcing bundled keys
exposes Keres to LLM price and abuse risk.

## Decision

1. **Default managed provider is the official DeepSeek API** with the
   configurable `deepseek-v4.1-flash` model.
2. **OpenRouter is the automatic failover** for retryable failures and is the
   only provider for `zdr` workspaces.
3. **Residency modes:**
   - `managed` — DeepSeek first, OpenRouter fallback;
   - `zdr` — OpenRouter only with `data_collection: "deny"` and
     `allow_fallbacks: false`;
   - `byok` — caller key only, never a server key.
4. **BYOK is available on every tier.** It is not a paid unlock.
5. **Errors are normalized** (`LLM_AUTH`, `LLM_PROVIDER`, `LLM_NETWORK`,
   `LLM_NOT_CONFIGURED`) and never include keys or upstream bodies.
6. **Usage receipts** (`prompt_tokens`, cached tokens, completion tokens) feed
   the credit ledger; BYOK charges compute only.
7. **Provider keys are server-side only**; the frontend and agents never
   receive them.

## Consequences

- Managed runs work without user provider accounts and remain cheap by
  default.
- Agencies with residency requirements choose ZDR per workspace.
- Heavy users can bring their own key and avoid token markup.
- The router is a pure module with injected fetch, so failover is testable
  without network access.

## Implementation

- `POST /v1/llm/chat` is workspace-scoped and supports JSON and SSE
  (`stream: true`), with per-workspace `settings.llmRoutingMode`.
- Token receipts feed the org credit ledger (workspace budget caps included).
- Streaming meters the final usage chunk; BYOK never debits tokens.

## Remaining work

- Settings UI for the per-workspace routing mode.
- Tool-call receipts from Composio.
- Provider key management surface.
