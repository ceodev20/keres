# ADR-008 — Network & Credential Storage

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 8 — Network Architecture
- **Related:** `docs/architecture/NETWORK_ARCHITECTURE.md`, `api/NETWORK_API.md`

---

## Context

Every Keres profile needs an independent, predictable network environment
(Direct / HTTP / HTTPS / SOCKS5 proxy), with optional proxy authentication. The
design questions were:

1. Where do proxy credentials live? Profiles are persistent JSON documents and
   could accidentally carry secrets; there is no browser session boundary
   guaranteeing that profile data stays out of logs, backups, or repositories.
2. What happens when an engine cannot honor the configuration? Stock Gecko has no
   reliable preference for proxy _authentication_ (no `user.js` pref can carry a
   password safely), while Chromium embeds credentials in `--proxy-server`.
3. How do we verify a proxy actually works without a browser in the loop?
4. What does "network isolation" mean across profiles?

## Decisions

### 1. Proxy credentials live in the OS keyring; profiles hold only a `credential_id`

- The `keyring` crate (`service = "com.keres.browser"`) stores the secret; the
  profile document stores a reference. Windows uses Credential Manager, macOS the
  Keychain, Linux the Secret Service.
- A `CredentialStore` trait (`set`/`get`/`delete`) decouples the runtime from the
  backend. Production uses `KeyringCredentialStore`; tests use an in-memory fake
  (hermetic and CI-safe).
- Profile JSON, runtime configuration, and IPC never contain secrets. Credentials
  are resolved only inside `NetworkManager::resolve_proxy` at launch time and
  embedded transiently in engine launch material.

### 2. Fail-safe launch — a proxy profile can never silently launch direct

- Launch resolves the proxy from the profile's configuration; a profile that
  requires a proxy either launches with that proxy or fails with a structured
  error (`NETWORK_PROXY_UNAVAILABLE`, `NETWORK_PROXY_UNSUPPORTED`, ...).
- No fallback to direct, no partial configuration.

### 3. Gecko/Camoufox proxy authentication is honestly `Unsupported` and refused at launch

- Stock Gecko/Camoufox have no reliable credential preference. The capability
  matrix reports `CAP_NETWORK_PROXY_AUTH = Unsupported`, and the launch path
  refuses authenticated-proxy profiles with `NETWORK_PROXY_UNSUPPORTED`.
- This replaces the Stage 7-era `NETWORK_PROXY_NOT_SUPPORTED` launch-time
  refusal. Camoufox is re-verified on a live runtime behind
  `KERES_TEST_CAMOUFOX=1`; never a fake success.

### 4. The network test verifies the Keres→proxy path, not the in-browser path

- `ureq` (already a dependency, `socks-proxy` feature) probes a fixed URL
  through the resolved proxy. This validates the proxy is reachable and the
  credentials are accepted before a profile is launched.
- In-browser network testing arrives with automation (Stages 9–10) and is
  documented as such — no fake "in-browser" claim in Stage 8.

### 5. DNS is automatic-only in Stage 8

- `dnsMode: "automatic"` is reserved in schema v2; there is no behavior and no UI.
  Custom DNS is future work and must not be faked.

### 6. No cloud dependency

- Everything — status, testing, credential storage, resolution — works locally.
  The OS keyring is a local service. No cloud backend is introduced.

## Consequences

- **Positive:** secrets never leak into profile data, logs, or repositories; a
  broken proxy is reported instead of silently bypassed; capability claims are
  honest per engine; tests are hermetic.
- **Negative:** authenticated proxies are unavailable on stock Gecko/Camoufox
  until an engine path exists; the Stage 8 network test does not exercise the
  browser's own networking stack (deferred to automation stages).

## Alternatives considered

- **Secrets in profile JSON** — rejected: risk of plaintext secrets in logs,
  backups, and the repository.
- **In-memory only credentials** — rejected: credentials would be lost on restart
  and could not be managed independently of the browser process.
- **Silent direct fallback on proxy failure** — rejected: violates the fail-safe
  principle and would let a misconfiguration browse direct behind the user's back.
