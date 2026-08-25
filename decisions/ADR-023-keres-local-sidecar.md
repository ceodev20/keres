# ADR-023: Keres Local — Built-in Model via llama-server Sidecar

**Status:** Accepted
**Date:** August 2026
**Stage:** 22 record round 3 (merged round: wizard UX + workspace tools + local AI)
**Supersedes:** none
**Related:** ADR-002 (engine acquisition precedents), ADR-003/004 (download +
integrity patterns), ADR-016 (fail-closed integrity), ADR-017 (distribution),
ADR-019 (agent platform), stage22.md round-3 plan,
`docs/architecture/UPDATE_ARCHITECTURE.md`, `docs/SECURITY.md`

## Context

Users without an API key cannot use agents at all. The provider catalog
already supports keyless _external_ runtimes (Ollama, LM Studio), but those
require the user to install and operate a separate server. We want a zero-
dependency "it just works" option: one optional download that gives every
agent a small but honest local model.

llama.cpp's `llama-server` exposes an OpenAI-compatible `/v1` API on
loopback. The existing `OpenAiCompatAdapter` already speaks exactly that
protocol for thirteen provider kinds. The new capability therefore needs NO
new AI-provider machinery — what is genuinely new is **binary acquisition**
and a **second kind of child process** (a non-browser sidecar).

## Decisions

### D1 — A sidecar, not a RuntimeProvider

The browser engine abstraction (`RuntimeProvider`) is browser-shaped:
endpoints, pages, sessions, CDP/BiDi. An LLM server shares none of that
shape. Forcing it in would be architecture pollution. Instead a dedicated
`sidecar::SidecarManager` lives beside MCP/gateway lifecycle wiring and owns
exactly one process. The provider layer sees only an OpenAI-compatible base
URL.

### D2 — Keres mirror bundle with pinned digests; CPU-first

The `llama-server` binary ships as ONE curated Windows x86_64 (CPU AVX2
baseline) zip on the same controlled release mirror as updater assets,
described by a versioned `manifest.json` carrying URL + sha256 + size for
the binary and each model file. Verification is streaming sha256, fail-closed
before trust (ADR-016 D1 discipline); mismatched artifacts never execute.
GPU/Vulkan flavors may arrive later as additional manifest entries — no code
change to the trust model.

### D3 — Two optional models; honest capability declaration

Qwen2.5-0.5B-Instruct (~380 MB) and Qwen2.5-1.5B-Instruct (~1 GB) GGUF
Q4_K_M are independently installable. The declared model table lists both
with `tools=true`, window 8192, `vision=false`. UI copy states plainly that
these are light-duty models ("bring a cloud key for serious work") — honest
positioning per AGENTS.md §4.

### D4 — Lazy lifecycle, warm reuse, restart-on-mismatch

The sidecar starts automatically when an agent bound to `keres_local`
runs (`ensure_started(preferred_model)`), binds `127.0.0.1:<free-port>`
only, reaches readiness via bounded `/health` polling, and stays warm across
executions (model load takes seconds; reloading per run would be hostile).
When an execution requests a different installed model than the loaded one,
the manager restarts the server with the requested model and documents the
swap. Manual start/stop exists in the UI alongside auto-start.

### D5 — Provider integration without special-casing the protocol

`ProviderKind::KeresLocal` joins the catalog as a keyless local kind.
`default_base_url()` returns nothing — the endpoint comes from
SidecarManager at connection time, because ports are dynamic. Status reports
configured only when at least one model is actually installed; preflight
fails with `LOCAL_MODEL_NOT_INSTALLED` naming what to download. Everything
downstream (completion, listing, capabilities, budgeting) is the existing
OpenAI-compat path unchanged.

### D6 — Process hygiene identical in spirit to browsers

Loopback bind only. Child tracked by pid; killed via tree-kill in shutdown
order beside MCP/gateway; pid-file based orphan sweep reuses the established
pattern; crash marks the manager unhealthy and the next demand heals it. No
telemetry, no phone-home beyond the user-initiated download itself
(local-first, AGENTS.md §21).

## Consequences

- Agents work offline out of the box after one download; quality expectations
  are set honestly in UI copy.
- The permission/workspace rounds compose cleanly: a fully local agent can
  browse with a tiny model AND write its findings into its workspace files.
- New dependency surface is process-shaped only (no Rust crates added);
  acquisition reuses the engine download/integrity helpers verbatim.
- Non-Windows packaging waits for demand; the module compiles cross-platform
  and gates artifacts by manifest entries, so adding macOS/Linux later is a
  release task, not a redesign.
