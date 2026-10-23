# ADR-045 — Playwright Protocol Server

**Status:** Accepted
**Date:** October 2026
**Supersedes:** Partially — amends ADR-012 §1 (the compatibility layer's envelope)
**Related:** ADR-010 (Automation API), ADR-012 (Playwright compatibility), ADR-013 (Compatibility Lab), ADR-007 (engine variants)

---

## Context

Stage 12 shipped a **Keres-owned compatibility layer**: the Automation Gateway
(`src-tauri/src/gateway/`) speaking `KERES_GATEWAY_V1`, plus two hand-written
clients (`@keres/playwright`, `keres-playwright`) that mirror Playwright's
_method names_.

That design was the right first move, and it worked. But it cannot reach 100%
Playwright compatibility, for a structural reason that only became clear when
the two implementations were compared method by method:

> **Playwright's client library is a thin RPC facade. Every hard behaviour
> lives server-side.**

Concretely (verified against `playwright-core` v1.64.1):

| Behaviour                                                           | Where it lives                                     |
| ------------------------------------------------------------------- | -------------------------------------------------- |
| The selector language (`>>` chains, `internal:*` engines, `nth=`)   | `server/frameSelectors.ts` + the injected script   |
| Strict mode (ambiguous selector ⇒ error)                            | server-side selector resolution                    |
| Actionability (visible/enabled/stable/editable), auto-wait, retries | `server/frames.ts` + `packages/injected`           |
| `expect(locator).toBeVisible()` and every other DOM assertion       | `Frame.expect` RPC + the injected expect evaluator |
| Screenshot comparison (`toHaveScreenshot`)                          | `Page.expectScreenshot` RPC                        |

`Locator` on the client is only a selector-string builder; `locator.click()` is
one RPC (`Frame.click({ selector, strict: true })`).

So a client that mirrors Playwright's method names must ALSO re-implement the
selector language, the actionability state machine, the strict-mode contract,
and the `expect` evaluator — in TypeScript **and** Python — and must track
Playwright's API churn by hand, forever. The measured result of Stage 12 was
**57 of Playwright's 648 public methods (8.8%)**, and 0% of the wire protocol:
a stock `playwright` client could not connect to Keres at all.

Meanwhile Playwright itself publishes a **server protocol** (Apache-2.0,
`packages/protocol/spec/*.yml`) that any client library — `playwright`,
`playwright-core`, `playwright-python`, `playwright-java`, `playwright-dotnet`,
`@playwright/test` — speaks. `browserType.connect(wsEndpoint)` exists
precisely for this: attach to a browser somebody else runs.

### Verified protocol facts (v1.64.1)

- The server speaks JSON over a WebSocket. `Root.initialize` is the only
  handshake; there is no version field on the wire, so version compatibility
  is enforced out of band.
- Attach is expressed in the `Root.initialize` **reply**: the `Playwright`
  initializer carries `preLaunchedBrowser: Browser?`. `denyLaunch` then
  forbids `launch`, `launchPersistentContext`, `connectOverCDP` and
  `connectToWorker` — exactly the "Keres owns the runtime" posture.
- A parent's initializer is validated against the channels the client already
  knows, so **children are created first and re-parented with `__adopt__`**.
- The client sends `Authorization` headers at the upgrade
  (`connect(wsEndpoint, { headers })`), which is a clean authentication hook.
- `BrowserType.connect` is 100% client-side: the server never needs to be
  able to launch anything.

---

## Decision

### 1. Keres implements Playwright's own server protocol

A second loopback endpoint, `/playwright`, speaks Playwright's wire protocol.
Stock Playwright clients connect to a Keres profile with no Keres SDK and no
Keres-shaped API:

```ts
import { chromium } from "playwright";

const browser = await chromium.connect("ws://127.0.0.1:9379/playwright?profile=my-profile", {
  headers: { Authorization: `Bearer ${token}` },
});
```

ADR-012 §1's _envelope_ is replaced. Everything else in ADR-012 stands:

- §2 — raw CDP/BiDi remain a documented, default-off Developer-access
  disclosure, never the compatibility layer.
- §3 — Camoufox stays on BiDi.
- §4 — the bearer token lives in its own keyring entry.
- §5 — one authorization choice governs every interface.
- §6 — **Profile ≠ Context** is unchanged.

### 2. The protocol server sits above the Automation API, not beside it

```text
stock playwright client
      │  Playwright wire protocol (JSON over WS)
      ▼
Playwright Protocol Server   (src-tauri/src/playwright_protocol/)
      │  channel commands → AutomationOperation
      ▼
Automation API → Session → Runtime → Engine → CDP / BiDi
```

The protocol server issues **Automation Operations**, never engine commands.
Permissions, capability honesty, cooperative cancellation, audit, and the
access preset therefore apply to a stock Playwright client exactly as they
apply to the Keres-native client, the desktop UI, and MCP. There is one
browser-control implementation, and it is not Playwright-aware.

### 3. The Keres-native client stays

`@keres/playwright` and `keres-playwright` remain supported. They are the
convenient, Keres-flavoured surface; the protocol server is the _compatibility_
surface. Neither is a dependency of the other.

### 4. The profile travels in the connection URL

Playwright's protocol has no field for it, so it is a query parameter:
`?profile=<profile-id>`. It is **required** — Keres never attaches a client to
an arbitrary profile, and an absent profile is refused with the exact URL to
use.

### 5. Authorization is header-only on this route

A stock client cannot send a first frame before `Root.initialize`, so the
first-frame fallback of the gateway does not apply here: the
`Authorization: Bearer <token>` header is **required**. The token is the
existing `gateway::local` credential, so rotating it rotates both surfaces
together and nothing else changes.

### 6. Governance differences are stated, never faked

The protocol server **refuses** what Keres will not do, with a message that
says why:

| Command                      | Behaviour                                                |
| ---------------------------- | -------------------------------------------------------- |
| `browserType.launch*`        | refused — Keres owns the runtime lifecycle               |
| `browserType.connectOverCDP` | refused — raw CDP bypasses governance                    |
| `browser.newContext()`       | refused — the profile IS the context                     |
| `browser.close()`            | refused — the profile keeps running                      |
| `browserContext.close()`     | refused — the session keeps running                      |
| `playwright.request`         | refused — Keres is a browser runtime, not an HTTP client |

The Playwright access preset must grant the tier the command needs. Because
Playwright's API includes script evaluation and file uploads, the protocol
server requires the **fully automate** preset for those commands and says so
in the error.

### 7. Coverage is measured, not claimed

`scripts/playwright-api-inventory.mjs` parses Playwright's own type
definitions (the oracle), scans the Keres-native client sources **and** the
protocol server's dispatch table (the implementation), and emits
`docs/compatibility/PLAYWRIGHT_API_MATRIX.{json,md}`. A method counts only
when the code that serves it exists. Semantic states that source scanning
cannot judge — deliberate divergence, engine limits — require a written
reason in `docs/compatibility/playwright-support-overrides.json`.

`compatibility/conformance/playwright-protocol.test.ts` drives Keres with the
**stock `playwright-core` client**, so "compatible" means the real client
works, not that a lookalike does.

---

## Alternatives rejected

### A. Keep expanding the Keres-native client

Rejected. It is the Stage 12 path. It requires re-implementing Playwright's
server behaviour in two client languages and tracking API churn by hand. It
can approach "the same method names" but can never be 100% Playwright, and it
gives users none of the Playwright ecosystem (test runner, reporters,
fixtures, trace viewer) — which is the actual goal.

### B. Vendor Playwright's server as a Node sidecar

Rejected. It would give 100% of the API almost for free, but it requires
Node.js in the product (Keres must work without it), ships Microsoft's server
code, and — decisively — **bypasses Keres' session, permission, and audit
layers** unless Keres re-imposes them through a proxy, which is exactly the
protocol server this ADR adopts. Gecko parity would still be unsolved:
Playwright's Firefox support is an experimental `moz-firefox` channel that
launches its own browser.

### C. Expose the CDP endpoint and let clients use `connectOverCDP`

Rejected as the compatibility layer; kept as the Developer-access escape
hatch ADR-012 §2 already describes. It is Chromium-only, explicitly lower
fidelity ("significantly lower fidelity than the Playwright protocol
connection"), and it bypasses governance.

### D. Implement only the client-facing parts of the protocol

Rejected. The envelope is a day of work; the selector language, the
actionability machine, and the expect evaluator are the real cost, and they
are needed either way. There is no cheap subset that is worth shipping.

---

## Consequences

- **The compatibility surface becomes stock.** A user's existing Playwright
  script runs against Keres unchanged, including `@playwright/test`.
- **One browser-control implementation.** The protocol server is a translator,
  not a second automation layer.
- **The wire protocol has no stability policy.** Playwright changes it between
  minors. Keres therefore pins the Playwright version it validates against
  (`PLAYWRIGHT_PROTOCOL_VERSION`), vendors the Apache-2.0 spec, and runs the
  conformance suite on every upgrade.
- **Strict mode becomes a real contract.** The Automation API gained
  `CountMatches` so an ambiguous selector can be an error instead of a silent
  first match. This improves the Keres-native client too.
- **The selector language is Keres-owned from here.** Keres compiles
  Playwright selectors onto its engine-neutral locator strategies. A construct
  Keres cannot express is **refused with a message naming it** — never
  approximated silently, because a selector that quietly matches the wrong
  element is worse than one that refuses.
- **Honest limits remain.** Tracing, video, PDF, and the virtual clock are
  Chromium-only; Playwright itself has the same split.

---

## Status of claims

No undetectability claims are made anywhere in the protocol server (AGENTS §4).
Keres claims protocol compatibility, measured by the conformance suite and the
generated matrix — not behavioural equivalence with stock Playwright in every
corner.
