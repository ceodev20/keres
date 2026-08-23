# ADR-016 — Security & Privacy Hardening Baseline

**Status:** Accepted (Stage 16, 2026-08)
**Related:** `AGENTS.md` §19–§23, §51–§52; ADR-006 (fork strategy), ADR-007
(engine-variant hardening policy), ADR-011 (native MCP auth), ADR-012
(gateway auth); `docs/SECURITY.md`, `docs/THREAT_MODEL.md`, `docs/PRIVACY.md`

---

## Context

Stage 15 left Keres reliable and measured, but a security review of the
implementation against `SECURITY.md` / `THREAT_MODEL.md` (both still
"Planning") surfaced concrete gaps:

1. **Engine acquisition integrity was inconsistent.** Camoufox verified its
   download against the GitHub release's published `sha256:` digest — but
   _skipped_ verification when a release shipped without one (fail-open).
   Chromium for Testing and the Firefox MSI had only functional checks
   (CRC-32 on extraction / msiexec exit codes); upstream publishes no digests.
2. **The webview ran without a Content-Security-Policy** (`"csp": null`).
3. **Authorization enforcement was not observable** — failed MCP/gateway
   authentications and permission denials produced at most scattered logs and
   no counters anywhere.
4. **No dependency-audit practice existed** (no npm audit script, no
   cargo-audit cadence, no CI in which to run one).
5. **The security/privacy/threat-model documents predated the implementation**
   and could not serve as an accurate statement of the actual posture.

## Decisions

### D1 — Engine downloads are fail-closed where upstream publishes a digest

Camoufox's missing-digest path becomes a hard error
(`ENGINE_RUNTIME_VERIFY_FAILED`): an install whose release asset lacks a
usable `sha256:` digest is refused before download begins. Digest shape is
validated (64 hex chars) so malformed values are treated as _no digest_.
Rationale: AGENTS §51 — when ambiguity affects security, choose the safer
behavior. Today every Camoufox release carries a digest, so the policy costs
nothing real and removes a silent downgrade.

### D2 — Every managed engine records an integrity ledger

All three engines write into `<runtime_dir>/<engine>/manifest.json`:

```json
{
  "version": "…",
  "installed_at_ms": 0,
  "integrity": {
    "artifactSha256": "…",
    "sourceHost": "objects.githubusercontent.com",
    "verifiedAgainst": "release-digest | self-recorded"
  }
}
```

- `release-digest` (Camoufox): cryptographically verified against the
  upstream feed.
- `self-recorded` (Chromium CfT zip, Firefox MSI): upstream publishes no
  digest; Keres records what it downloaded. This is tamper **evidence**, not
  verification — stated honestly everywhere it appears.

The ledger lives in `engines/common/integrity.rs`; manifests written before
Stage 16 remain readable (the field is absent). Launch paths never read it.

### D3 — The webview gets a strict CSP

Production policy:
`default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ipc:
http://ipc.localhost; object-src 'none'; base-uri 'self'`

Tauri's asset-CSP modification stays enabled (nonces/hashes injected for its
bootstrap scripts). `data:`/`blob:` img-src exists because page screenshots
render as data URLs in the automation console. A separate `devCsp` adds the
Vite HMR socket (`ws://localhost:1420`) and nothing else; dev-only grants must
never appear in the production policy (guarded by test).

### D4 — Authorization enforcement is observable, via counters only

The Stage 15 metrics registry gains three cumulative counters: MCP auth
failures, gateway auth failures, permission denials. Counts only — never
identifiers, addresses, or presented token material — surfaced through
`metrics_snapshot` and a small Diagnostics readout. This makes enforcement
_visible_ without building new access-control machinery.

### D5 — Dependency auditing stays local-first

`npm run audit` (`--audit-level=high`) plus a documented cargo-audit cadence
and a dependency-review checklist in SECURITY.md. No CI workflows are added;
when CI arrives (Stage 17+ distribution work), these gates migrate there.

### D6 — Redaction lists are a cross-language contract

The Rust (`logging/mod.rs`) and TypeScript (`src/lib/redact.ts`) sensitive-key
lists must stay identical; tests on both sides assert the full list and fail
if one side changes alone. `camou_config` joins the list defensively (the
identity payload is sensitive-adjacent).

## What this ADR deliberately does NOT decide

- Per-profile/per-agent ACLs and central agent authorization — Stage 23
  (roadmap). Stage 16 adds evidence, not new authorization models.
- Application updater / code signing — Stage 17.
- Any telemetry: all counters and ledger entries stay local.

## Consequences

- An upstream Camoufox release that stops publishing digests breaks managed
  installs loudly instead of silently weakening integrity guarantees.
- Chromium/Firefox installs gain audit-grade provenance without new network
  calls or dependencies (`sha2` was already in the tree).
- CSP misconfiguration risk is bounded by the config-guard tests; a UI smoke
  pass remains part of the stage exit criteria.
