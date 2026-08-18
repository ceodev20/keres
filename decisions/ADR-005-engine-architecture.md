# ADR-005 — Engine Architecture

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 6 — Engine Architecture

---

## Context

Stages 4 and 5 delivered two concrete engine implementations — Chromium
(`engines/chromium/`) and Gecko (`engines/gecko/`) — each exposing its own
`RuntimeProvider`. Both engines already share the generic runtime interface, but
engine discovery, selection, capability normalization, compatibility validation,
and protocol probing were still implemented separately per engine and surfaced to
the frontend through engine-specific commands and payloads.

Stage 6 must unify Chromium and Gecko behind a stable engine layer so that the
rest of Keres (runtime, profile, automation, MCP, UI) can operate without
depending on either engine's implementation details, while allowing each engine
to keep its native implementation internally.

The layer must support:

- centralized engine discovery and registration,
- engine selection that never silently overrides an explicit user choice,
- a normalized capability matrix that never pretends engines are identical,
- compatibility validation **before** runtime startup,
- engine-specific configuration translation boundaries,
- protocol adapters that keep CDP and BiDi isolated,
- common browser abstractions as the foundation for the future automation API,
- normalized engine errors and diagnostics.

## Decisions

### 1. Dedicated engine-neutral layer under `engines/core/`

A new engine-neutral core layer lives at `src-tauri/src/engines/core/` and owns:
registry, selection, capabilities, compatibility, config translation, dependency
tracking, diagnostics, events, mapping, the engine-manager contract, and common
browser abstractions. The per-engine crates (`engines/chromium/`,
`engines/gecko/`) remain the concrete implementations. The old `Engines` struct
in `engines/mod.rs` is replaced by `EngineRegistry` (re-exported as
`engines::EngineRegistry`); `engine_status`/`engine_install` still accept an
`engine` argument.

### 2. `EngineRegistry` as the single discovery point

`EngineRegistry` holds ordered `EngineEntry`s (Chromium before Gecko) and
provides `get`, `list`, `descriptors`, `is_usable`, and `register_into`. It
supports multiple providers per engine family in the future (e.g. system Chrome +
managed runtime) without changing the rest of Keres. It owns no profile data.

### 3. `EngineSelector` — explicit choices are never silently switched

`EngineSelector::resolve(preference)`:

- `Automatic` prefers the first usable engine in registry order (Chromium →
  Gecko), where usable means resolvable (`source != "none"`) **and** compatible.
- an explicit `Chromium`/`Gecko` returns that engine and, if it is not usable,
  reports a structured error — Keres must not fall back to a different engine
  behind the user's back.

`ensure_launchable(engine)` performs the same check at launch time so a runtime
whose engine disappeared since creation fails with a clear `ENGINE_RUNTIME_*`
error rather than launching with a substitute. `profile::manager` delegates
selection through a `RegistrySelector`; profile tests use a `StubSelector`.

### 4. Additive capability matrix

`EngineCapabilities` is an additive extension of `RuntimeCapabilities` — the
existing runtime capability model is unchanged. Canonical capability ids:
`navigation`, `tabs`, `windows`, `input`, `screenshots`, `snapshots`,
`evaluation`, `downloads`, `cookies`, `storage`, `extensions`, `headless`,
`network_control`. Each capability is `supported | unsupported | partial |
versionDependent` with an optional note. The matrix is honest: Keres never
pretends engines are identical.

**Correction:** Chromium's `network_control` and Gecko's `network_control` are
both `Unsupported` until Stage 8 (Gecko's `RuntimeCapabilities.network_control`
was previously reported `true`; this stage corrects that over-claim).

### 5. Compatibility checked before startup

A compatibility layer computes, per engine: minimum major version
(`MINIMUM_CHROMIUM_MAJOR=120`, `MINIMUM_GECKO_MAJOR=128`), parsed actual major,
platform/architecture match, and a structured `CompatibilityIssue` list. Results
are exposed in discovery and diagnostics, and enforced by `ensure_launchable`
before any process is spawned. Incompatible engines surface `ENGINE_INCOMPATIBLE`.

### 6. Status-level protocol abstraction

`engines/protocol/` defines the `BrowserProtocol` trait and a normalized
`ProtocolStatus` (engine, protocol, version, userAgent, pages). `adapter_for`
routes to `CdpAdapter` or `BidiAdapter`. `runtime_cdp_status` and
`runtime_bidi_status` now both return the same `ProtocolStatus` shape, so the
frontend probes either engine identically. Full sessions, subscriptions, and
commands remain behind `ENGINE_FEATURE_UNSUPPORTED`/`ENGINE_PROTOCOL_UNSUPPORTED`
until the Session (9) and Automation (10) stages.

### 7. Common browser abstractions are type-foundation only

`engines/core/browser.rs` defines shared types (Browser, Page, Frame, Target,
Window, Cookie, Storage, Download, NetworkRequest) and `engines/core/events.rs`
defines `BrowserEventKind` + `EventTranslator` with CDP and BiDi translators.
These are the foundation for the Automation API and are intentionally marked
`#[allow(dead_code)]` until Stages 9–10 consume them.

### 8. Normalized errors and diagnostics

`engines/errors.rs` gains `ENGINE_INCOMPATIBLE`, `ENGINE_FEATURE_UNSUPPORTED`,
and `ENGINE_PROTOCOL_UNSUPPORTED` alongside the existing codes. `engine_diagnostics`
returns a standardized `EngineDiagnostics` (engine, provider, source, version,
executable, platform, architecture, protocol, capabilities, compatibility,
generatedAtMs) that never includes profile or session data.

### 9. Frontend consumes the batch descriptor

A new `engine_discover` command returns `EngineDescriptor[]` for all engines at
once; the engine store loads via `discoverEngines()` instead of per-engine
`engine_status`. The Runtimes page renders one banner per engine from the
descriptor (source, version, compatible) and probes endpoints via the unified
`ProtocolStatus`. `engine_status`/`EngineStatus` are retained as the single-engine
view.

## Consequences

- **Positive:** discovery, selection, capabilities, compatibility, and protocol
  probing are now engine-neutral; adding a future engine is a registry entry plus
  its provider and protocol adapter; the frontend no longer branches on CDP vs
  BiDi payload shapes.
- **Trade-off:** the protocol layer is status-only this stage — session commands
  are explicitly deferred, not faked. Some foundation types are unused until
  Stages 9–10 and carry documented `allow(dead_code)`.
- **Trade-off:** Gecko's `network_control` capability was corrected to
  `Unsupported`, which is honest but may surprise code written against the
  earlier over-claim.
- **Future work:** environment presets (Stage 7), network adapters (Stage 8),
  sessions (Stage 9), automation API (Stage 10), MCP (Stage 11).

## References

- `AGENTS.md` §8 (engine abstraction), §16 (automation boundary), §23-25
  (environment/engine modifications), §33-34 (architecture changes/ADRs).
- `stages/stage6.md`, `architecture/ENGINE_ARCHITECTURE.md`.
- Implementation: `src-tauri/src/engines/core/`, `src-tauri/src/engines/protocol/`,
  `src-tauri/src/commands/{engine,runtime}.rs`, `src-tauri/src/profile/manager.rs`.
- Related: `decisions/ADR-001-runtime-architecture.md`.
