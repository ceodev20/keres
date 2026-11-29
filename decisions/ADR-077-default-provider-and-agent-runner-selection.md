# ADR-077: Default Provider Wins for Automatic Runners

**Status:** Accepted, implemented  
**Date:** November 2026  
**Related:** ADR-019 (provider abstraction), ADR-023 (local sidecar),
ADR-036/037 (task execution), ADR-076 (picked-element authoring)

## Context

The user set a working Custom/DeepSeek endpoint as the default provider but
agent runs kept using Google and failing with `PROVIDER_RATE_LIMITED`.

Three independent selection paths caused it:

1. `preferredProvider()` ignored `AdapterStatus.isDefault` and returned the
   first live provider in catalog order (usually Google).
2. `resolveAgentForProfile()`/`resolveRecordingOwner()` reused the first agent
   for a profile and bound new runners to `provider.models[0]`, not the user's
   selected model.
3. `resolve_for_run()` tried the agent's old bound provider before the user's
   default.

## Decisions

1. **Default-first frontend selection.**
   - Live default → any live provider → saved default → any saved provider.
   - `selectedModel` wins over `provider.models[0]`.

2. **Runners are provider-aware.**
   - A runner is reused only when `profileId + providerId + model` match the
     current default selection.
   - A stale Google-bound runner is never silently reused for a new Describe
     run; a runner bound to the current default/model is created and its real
     ID returned.
   - Replay owners use the same rule.

3. **Default-first backend resolution.**
   - `resolve_for_run()` puts an explicitly configured default provider before
     the agent's bound provider, then the fallback order and remaining
     configured providers.
   - `selected_model` is used for the chosen provider.

4. **No silent provider downgrade.**
   - Provider switches are logged with the actual provider/model.
   - A missing selected model is reported honestly; the runtime never invents
     a model.

## Consequences

- Making Custom/DeepSeek the default makes new and existing automatic runs use
  it instead of a rate-limited Google binding.
- Explicitly created user agents remain stored with their binding, but an
  explicit default takes precedence for automatic runs.
- Provider fallback order remains available for unconfigured providers.

## Non-goals

- Guaranteeing a provider succeeds; rate limits and credits are still surfaced.
- Replacing explicit per-agent provider choices in the editor.
- Silently retrying a provider forever.
