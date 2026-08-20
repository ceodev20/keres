````markdown
# Stage 8 — Network Architecture

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 8 — Network Architecture)
**Companion docs:** `architecture/NETWORK_ARCHITECTURE.md`, `api/NETWORK_API.md`,
`decisions/ADR-008-network-and-credential-storage.md`, `docs/ERROR_HANDLING.md`,
`architecture/STORAGE_ARCHITECTURE.md`, `engines/CHROMIUM.md`, `engines/GECKO.md`,
`engines/ENGINE_COMPATIBILITY.md`, `docs/SECURITY.md`, `docs/THREAT_MODEL.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Network module (`network/`: model, validation, proxy, state, events, health, manager) | Done |
| B | Credential store (`CredentialStore` trait + keyring backend + in-memory fake) | Done |
| C | Profile schema v2 (`ProfileNetwork`, `ProxyAuth`, migration) | Done |
| D | Runtime & engine adapters (Chromium `--proxy-server`, Gecko/Camoufox prefs, capabilities) | Done |
| E | Network test / health probe (ureq through resolved proxy) | Done |
| F | IPC commands + AppState wiring + logging redaction | Done |
| G | Frontend (types, service, store, `NetworkCard`, Profiles integration, redact keys) | Done |
| H | Tests (Rust 478 + TS 46) + typecheck / lint / format / build | Done |
| I | Docs (NETWORK_ARCHITECTURE, NETWORK_API, ADR-008, ERROR_HANDLING, STORAGE, engines, SECURITY, THREAT_MODEL, STAGES, MEMORY) | Done |
| J | Validation gate + final status updates | Done |

---

## Objective

Give every Keres profile an independent, predictable network environment behind
Keres-owned abstractions:

- Per-profile network configuration persisted with the profile (direct or proxy).
- HTTP / HTTPS / SOCKS5 proxies, with optional username/password authentication.
- Proxy credentials stored in the **OS keyring**, never as profile-config plaintext;
  profiles hold only a `credential_id`.
- Network is **applied at launch** through the engine adapters (Chromium args,
  Gecko prefs) with **fail-safe behavior**: a profile that requires a proxy can never
  silently launch direct.
- Honest per-engine network capabilities, per-profile network state, and a
  user-facing network test that exercises the real proxy path.
- Network status observable through events and IPC; the UI exposes simple choices
  (`Direct` / `HTTP` / `HTTPS` / `SOCKS5`), never raw protocol internals.

> **User goal:** "each profile connects through its own proxy if I choose one, my
> credentials live in the OS keyring, and if the proxy is broken Keres tells me instead
> of browsing direct behind my back."

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Credential storage | OS **keyring** via the `keyring` crate (`service="com.keres.browser"`; Windows Credential Manager on Windows). Profiles store only a `credential_id`. A `CredentialStore` trait + in-memory fake keep tests hermetic and CI-safe. No plaintext secrets in profile JSON. |
| Gecko proxy authentication | **Honest Unsupported** capability for stock Gecko/Camoufox, and the launch path **refuses to launch** (`NETWORK_PROXY_UNSUPPORTED`) instead of silently applying a partial config. Camoufox re-verified on a live runtime (`KERES_TEST_CAMOUFOX=1` gate; never fake-success). |
| Network test | Probe a fixed URL through the **resolved proxy** using `ureq` with the `socks-proxy` feature (existing dependency, already resolved 2.12.1). This verifies the Keres→proxy path. An in-browser test arrives with automation (Stages 9-10) and is documented as such. |
| DNS | **Automatic only** this stage (engine-managed). `dnsMode: "automatic"` is reserved in the schema; no behavior and no UI. Custom DNS is future work and must not be faked. |

---

## Verified Current State (grounding for the implementer)

All of the following were confirmed in the repo at Stage 7 close; re-verify before editing.

- `ProfileNetwork { mode: NetworkMode }` with `mode` only
  (`src-tauri/src/profile/model.rs:62-84`); `PROFILE_SCHEMA_VERSION = 1`
  (`profile/model.rs:6`). `migrate()` (207-221) rejects older versions with
  `PROFILE_DATA_CORRUPTED` — no migration path exists yet.
- Proxy profiles are refused at launch: `ProfileManager::launch`
  (`profile/manager.rs:191-193`, `NETWORK_PROXY_NOT_SUPPORTED`) and
  `commands/runtime.rs:51-55` (same refusal for profile-bound `runtime_create`).
- `proxy_url: Option<String>` already threads through the runtime:
  `RuntimeConfig.proxy_url` (`runtime/model.rs:101`), `Runtime.proxy_url`
  (`runtime/registry.rs:25`), `EngineConfig.proxy_url` (`engines/core/config.rs:34`),
  Chromium `LaunchSpec.proxy` → `--proxy-server=` (`chromium/launcher.rs:32,56-58`).
- Gecko/Camoufox providers set `proxy_url: None` in their `LaunchSpec` (`gecko/provider.rs`,
  `gecko/camoufox/provider.rs`); Gecko prefs are written by
  `profile_adapter::write_profile_prefs` (`gecko/profile_adapter.rs`), which currently takes
  only the environment manifest. `gecko/environment.rs::environment_prefs` is the existing
  pref seam.
- `CAP_NETWORK_CONTROL` exists (`engines/core/capabilities.rs:32`); all three engines report
  it `Unsupported` ("arrives in Stage 8"). `network_control` feeds the runtime snapshot
  (`RuntimeCapabilities`, `runtime/model.rs:43-51`).
- Redaction list in `logging/mod.rs:3-16` already contains `proxy_password`; no
  `proxy_url` / `proxy-server` key.
- `ErrorCategory` (`errors/mod.rs:5-17`) has no `Network` variant.
- `INVALID_NETWORK` is reserved in `profile/errors.rs`; engine errors define
  `network_proxy_not_supported` (`engines/errors.rs:103-109`).
- `ureq = "2"` (`Cargo.toml:29`), resolved 2.12.1 (`Cargo.lock`). `socks-proxy` feature
  is **not** enabled. `ureq` is used in `engines/common/download.rs`, `runtime/health.rs`,
  `cdp/status.rs`, and acquisition modules — existing dependency, safe to extend.
- `id::next_*` generators live in `runtime/id.rs` (counter + timestamp); add
  `next_credential_id()` there.
- Frontend: `NetworkMode` type exists (`src/types/index.ts:272`); `network` shows only
  `profile.network.mode` (`src/pages/Profiles.tsx:273`); environment card pattern lives in
  `src/components/EnvironmentCard.tsx`; services/stores in `src/services/profile.ts` /
  `src/stores/profileStore.ts`. TS redaction list: `src/lib/redact.ts:13`.

---

## Phase A — Network Module (`src-tauri/src/network/`)

### A1. Errors — `network/errors.rs`

New `ErrorCategory::Network` (`errors/mod.rs`). New constructors on `KeresError`
(category `Network`, all recoverable):

```text
NETWORK_CONFIGURATION_INVALID   — invalid proxy host/port/missing details
NETWORK_PROXY_UNAVAILABLE       — proxy unreachable / connection refused
NETWORK_PROXY_AUTH_FAILED       — proxy rejected credentials (407 / SOCKS auth error)
NETWORK_PROXY_TIMEOUT           — proxy probe exceeded timeout
NETWORK_PROXY_UNSUPPORTED       — requested proxy form not supported by the engine (Gecko auth)
NETWORK_CREDENTIAL_NOT_FOUND    — profile references a credential that no longer exists
NETWORK_CREDENTIAL_STORE_FAILED — OS keyring access failed
NETWORK_TEST_FAILED             — generic network test failure (keep detail user-facing, no secrets)
```

**Retire** `NETWORK_PROXY_NOT_SUPPORTED` (`engines/errors.rs:103-109` + its tests); the
two call sites move to the new resolution path. Keep the removed code out of the crate.

### A2. Model — `network/model.rs`

Product-level network vocabulary (persisted inside `ProfileNetwork`):

```text
ProxyProtocol { Http, Https, Socks5 }          (serde "http" | "https" | "socks5")
ProxyAuth { None, Credentials { credential_id } }   (serde camelCase)
ProxyConfig { protocol, host, port, auth }
DnsMode { Automatic }                          (serde "automatic")
NetworkMode { Direct, Proxy }                  (moves from profile/model.rs)
ProfileNetwork { mode, proxy: Option<ProxyConfig>, dns_mode: DnsMode }
```

`ProfileNetwork` **loses `Copy`/`Eq`** (gains `Option<ProxyConfig>`); `Clone`/`PartialEq`
stay. `#[serde(default)]` on `proxy` and `dns_mode` so schema v1 files deserialize.
Also:

```text
NetworkState { Unknown, Checking, Connected, Degraded, Disconnected, Error }  (SCREAMING_SNAKE_CASE)
NetworkStatus { profile_id, state, connection: Option<String>, latency_ms: Option<u64>,
                last_checked_at_ms: Option<u64>, error: Option<String> }      (IPC-safe, camelCase)
NetworkTestResult { ok, state, latency_ms, checked_at_ms, detail, error_code }
ResolvedProxy { url: String, protocol, host, port, authenticated: bool }      (in-memory only)
```

`ResolvedProxy.url` may transiently contain `user:pass@` **only for Chromium** (embedding in
`--proxy-server=`); it must never be serialized to IPC, logged, or persisted. Add a test that
`NetworkStatus`/`NetworkTestResult`/`ResolvedProxy` never leak the URL's userinfo.

### A3. Validation — `network/validation.rs`

- Host: non-empty, trimmed, no whitespace/control chars, no scheme/userinfo/port embedded.
- Port: 1-65535.
- Protocol required when `mode == Proxy` (`NETWORK_CONFIGURATION_INVALID` otherwise).
- `ProxyAuth::Credentials` requires a non-empty `credential_id`.
- `profile/validation.rs::validate_network` delegates here (single enforcement point kept).

### A4. Proxy URL building — `network/proxy.rs`

- `build_proxy_url(protocol, host, port) -> String` → `http://host:port` /
  `https://host:port` / `socks5://host:port` (credential-free).
- `with_credentials(url, user, pass) -> String` → `scheme://user:pass@host:port`
  (used only for Chromium).
- `parse_proxy_url(url) -> Result<ProxyTarget { protocol, host, port, userinfo }>` for the
  Gecko pref adapter (rejects userinfo with `NETWORK_PROXY_UNSUPPORTED`).
- Round-trip unit tests; URL never logged as a whole (`logging/mod.rs` adds
  `proxy_url` + `proxy-server` keys).

### A5. State + events — `network/state.rs`, `network/events.rs`

- `NetworkEventBus` mirroring `profile/events.rs`; events serialized with a `type` tag:
  `NETWORK_CONFIGURED`, `NETWORK_TEST_STARTED`, `NETWORK_TEST_COMPLETED`,
  `NETWORK_STATE_CHANGED` — never containing credentials or full proxy URLs.
- Per-profile `NetworkState` map held by the manager (transient, in-memory, mutex-guarded),
  cleared when the profile is deleted.

---

## Phase B — Credential Store (`network/credential_store.rs`)

```text
trait CredentialStore: Send + Sync {
    fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError>;
    fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError>; // (user, pass)
    fn delete(&self, id: &str) -> Result<(), KeresError>;
}
```

- `KeyringCredentialStore` — `keyring` crate, `service = "com.keres.browser"`, `user = id`.
  Failures map to `NETWORK_CREDENTIAL_STORE_FAILED` (message never contains the password).
- `InMemoryCredentialStore` — `#[cfg(any(test, feature = "test-support"))]`-style fake or a
  plain struct used by tests and by the default wiring when keyring is unavailable on CI.
- `NetworkManager::set_credentials(profile_id, user, pass)` stores under
  `next_credential_id()` and returns the id for the profile's `ProxyAuth::Credentials`.
- Credentials are **never** in `ProfileNetwork`, `ProfileMetadata`, descriptors, or events.

---

## Phase C — Profile Schema v2 (`profile/model.rs`)

- `PROFILE_SCHEMA_VERSION = 2`.
- `ProfileNetwork` gets `proxy: Option<ProxyConfig>` + `dns_mode: DnsMode`
  (`#[serde(default)]`). `migrate()` accepts version 1 → writes version 2 with the
  defaulted network (a v1 proxy profile keeps `mode: "proxy"` and `proxy: None`, which
  then fails validation at launch with `NETWORK_CONFIGURATION_INVALID` — explicit, no
  silent direct fallback). Versions 0 / >2 stay rejected.
- Update all `ProfileNetwork { mode: ... }` construction sites (tests) to the new fields;
  keep `Default` = direct + automatic DNS so `ProfileNetwork::default()` stays a valid
  construction path.
- `manager.rs` create/update keep calling `validation::validate_network`.

---

## Phase D — Runtime & Engine Adapters

### D1. NetworkManager (`network/manager.rs`)

`NetworkManager { credentials: Arc<dyn CredentialStore>, states, events }`:

- `validate(&ProfileNetwork)` → wraps A3.
- `resolve_proxy_url(&ProfileNetwork, engine: Engine) -> Result<Option<String>, KeresError>`:
  - `Direct` → `None`.
  - `Proxy` without auth → `build_proxy_url(...)`.
  - `Proxy` with `Credentials` → fetch from store (missing → `NETWORK_CREDENTIAL_NOT_FOUND`);
    Chromium → `with_credentials(url, ...)`; Gecko/Camoufox → `NETWORK_PROXY_UNSUPPORTED`.
  - `Proxy` with missing/empty details → `NETWORK_CONFIGURATION_INVALID`.
- `test(&ProfileNetwork, engine) -> NetworkTestResult` (Phase E).
- `status(profile_id) / update_state(profile_id, state)` + event publishing.
- `delete_profile(profile_id)` → clear state; also clears its credential when no other
  profile references it (orphan cleanup, best-effort).

Wiring: `ProfileManager` gains `network: Arc<NetworkManager>`; `AppState` gains
`network: Arc<NetworkManager>`. `ProfileManager::launch` resolves the engine first, then
`self.network.resolve_proxy_url(&metadata.network, engine)?` and passes the result as the
`proxy_url` argument of `create_runtime`. `commands/runtime.rs::runtime_create` does the
same using the descriptor's network + requested engine, replacing the refusal block.

### D2. Chromium

- No launcher changes (already `--proxy-server=`).
- Capability matrix (`chromium/capabilities.rs`): `CAP_NETWORK_CONTROL` → `Supported`;
  new granular keys `network.proxy_http/https/socks5/auth` all `Supported`.
  `runtime_snapshot` → `network_control: true`. Update the two tests asserting
  `!caps.network_control`.

### D3. Gecko (+ Camoufox)

- New `gecko/network.rs`: `network_prefs(proxy_url: &str) -> Result<Vec<(String,String)>>`
  parsing via `proxy::parse_proxy_url` (userinfo → `NETWORK_PROXY_UNSUPPORTED`):
  - `network.proxy.type = 1` (manual)
  - `network.proxy.http` / `network.proxy.http_port`
  - `network.proxy.ssl` / `network.proxy.ssl_port` (HTTPS traffic; always set to the proxy)
  - `network.proxy.socks` / `network.proxy.socks_port`, `network.proxy.socks_version = 5`,
    `network.proxy.socks_remote_dns = true` (SOCKS5)
  - `network.proxy.no_proxies_on = ""` (empty — no local bypass surprises)
- `profile_adapter::write_profile_prefs` gains `network_proxy: Option<&str>` and appends
  `network_prefs(...)` when present. `gecko/provider.rs` and `camoufox/provider.rs` thread
  `config.proxy_url.as_deref()`.
- Capability matrices: `CAP_NETWORK_CONTROL` → `Supported`;
  `network.proxy_http/https/socks5` → `Supported`; `network.proxy_auth` → `Unsupported`
  with an honest note (no reliable auth prefs; dialog/NSS not managed). Snapshots update.

### D4. Capability keys + redaction

- `engines/core/capabilities.rs`: add `CAP_NETWORK_PROXY_HTTP`, `CAP_NETWORK_PROXY_HTTPS`,
  `CAP_NETWORK_PROXY_SOCKS5`, `CAP_NETWORK_PROXY_AUTH` (keys `network.proxy_http`, ...).
- `logging/mod.rs` SENSITIVE_KEYS += `proxy_url`, `proxy-server` (also `src/lib/redact.ts`).

---

## Phase E — Network Test / Health Probe

`network/health.rs` — `probe(proxy: &ResolvedProxy) -> Result<u64 /* latency_ms */>`:

- Enable `socks-proxy` feature for `ureq` in `Cargo.toml`.
- Build an agent with the resolved proxy (HTTP(S) proxy → `http://host:port` CONNECT;
  SOCKS5 → `socks5://host:port`), a 10s timeout, `user_agent = "Keres/0.1 (network-test)"`.
- GET `https://example.com` (fixed probe target), measure latency.
- Map failures: connect/IO → `NETWORK_PROXY_UNAVAILABLE` (or `TIMEOUT` for timeout);
  HTTP 407 or SOCKS auth error → `NETWORK_PROXY_AUTH_FAILED`.
- `NetworkManager::test` records `NetworkState` (Checking → Connected/Disconnected/Error),
  emits events, and returns a `NetworkTestResult` with a user-facing `detail`
  (e.g. "Connection through SOCKS5 proxy working") and the error code on failure.
- Live `KERES_TEST_NETWORK=1` gate for a real end-to-end probe; hermetic unit tests cover
  failure mapping with a local refused-port proxy. Never fake-success.

---

## Phase F — IPC Commands (`commands/network.rs`)

```text
network_get(profile_id)          -> NetworkStatus
network_test(profile_id)         -> NetworkTestResult   (async, spawn_blocking)
network_validate(profile_id)     -> validates stored config, returns Ok/error
credential_set(profile_id, username, password) -> { credentialId }
credential_clear(profile_id)     -> clears stored credential reference
```

- `network_*` read the profile through `state.profiles` (existence + active-runtime guard).
- Validate inputs (non-empty profile_id, etc.). Register in `lib.rs` invoke_handler.
- Profile deletion (`profile_delete`) also calls `network.delete_profile(profile_id)`.

---

## Phase G — Frontend

- `src/types/index.ts`: `ErrorCategory += "NETWORK"`; add `ProxyProtocol`,
  `ProxyAuth`, `ProxyConfig`, `DnsMode`, `NetworkState`, `NetworkStatus`,
  `NetworkTestResult`; `NetworkMode` stays; `ProfileNetwork` gains `proxy`/`dnsMode`.
- `src/services/network.ts`: `network_get`, `network_test`, `network_validate`,
  `credential_set`, `credential_clear`.
- `src/stores/networkStore.ts`: per-profile status cache + test action.
- `src/components/NetworkCard.tsx` (mirror `EnvironmentCard.tsx`):
  - Mode select (`Direct` / `Proxy`); when Proxy: type select (HTTP/HTTPS/SOCKS5),
    host, port, auth toggle + username/password.
  - "Test connection" button → `network_test`; status line
    (Connected / Disconnected / Error + latency), error code shown in plain language.
  - Username/password fields are sent only to `credential_set`; the descriptor/status
    never round-trips secrets.
- `src/pages/Profiles.tsx`: render `NetworkCard`; update the mode label to include the
  proxy type when set (e.g. `SOCKS5`). Keep `Choose, don't configure` (AGENTS.md §3.1).
- `src/lib/redact.ts` += `proxy_url`, `proxy-server`.

---

## Phase H — Tests

- Unit: proxy URL build/parse round-trips; validation (host/port/credentials/missing
  details); `migrate()` v1→v2 (incl. v1 proxy profile → clear error at launch);
  credential store trait (in-memory fake) set/get/delete/missing; capability matrices;
  Gecko `network_prefs` mapping (incl. userinfo rejection); redaction of `proxy_url`/
  `proxy-server`; NetworkStatus/TestResult never leak userinfo; state transitions + events.
- Integration (hermetic): `ProfileManager::launch` with direct profile → no proxy_url;
  with Chromium proxy profile → runtime carries `--proxy-server=`; with Gecko proxy
  profile → prefs written; with Gecko + auth → `NETWORK_PROXY_UNSUPPORTED` and **no
  runtime created**; with missing credential → `NETWORK_CREDENTIAL_NOT_FOUND`.
- Live (gated, never fake-success): `KERES_TEST_CHROMIUM=1` / `KERES_TEST_GECKO=1`
  extended to launch with a proxy profile and assert the browser's effective proxy
  (Chromium: `--proxy-server=` present; Gecko: `network.proxy.type=1` in `user.js`);
  `KERES_TEST_CAMOUFOX=1` re-verifies proxy prefs on Camoufox; `KERES_TEST_NETWORK=1`
  runs the real probe.
- Profile isolation: proxy on profile A never leaks to profile B (launch both, assert
  independent `proxy_url`/prefs).

---

## Phase I — Docs

- `architecture/NETWORK_ARCHITECTURE.md`: status Planning → Implemented; document
  schema v2, credential flow, engine translation tables (Chromium args, Gecko prefs),
  capability levels (incl. Gecko auth unsupported + launch refusal), test semantics,
  DNS automatic-only reservation.
- New `api/NETWORK_API.md`: commands + TS types + error codes + event shapes.
- New `decisions/ADR-008-network-and-credential-storage.md`: OS keyring for proxy
  credentials; fail-safe launch; Gecko auth refusal; DNS reservation; no cloud dependency.
- `docs/ERROR_HANDLING.md`: new codes + retire `NETWORK_PROXY_NOT_SUPPORTED`.
- `architecture/STORAGE_ARCHITECTURE.md`: credential storage section (keyring, not profile
  JSON).
- `engines/CHROMIUM.md`, `engines/GECKO.md`, `engines/ENGINE_COMPATIBILITY.md`: capability
  matrix + proxy translation tables.
- `docs/SECURITY.md` + `docs/THREAT_MODEL.md`: keyring, no plaintext secrets, redaction.
- `stages/STAGES.md`: Stage 8 status → complete.
- `docs/MEMORY.md`: Current State → Stage 8; Key Decisions + Working Journal.

### Validation gate

```text
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
cargo check --release
npm lint / typecheck / format:check / test / build
```

Baseline grows from 412 Rust tests (Stage 7A close) + TS tests.

---

## Non-Goals

Stage 8 must not implement:

- In-browser network testing (arrives with automation, Stages 9-10; the Stage 8 test is
  the Keres→proxy path only — documented honestly).
- Custom/alternative DNS behavior (`dnsMode` is reserved, automatic-only).
- Network policies (fail-stop only this stage; policy UI is future).
- VPN / namespaces / remote gateways / cloud egress.
- Agent/MCP network control or permissions (later stages).
- CLI network subcommands (CLI is a later stage; commands are callable from Rust already).
- Any credential passthrough over IPC or in descriptors/events.

---

## Exit Criteria

Stage 8 is complete when:

- A profile can be Direct or use an HTTP/HTTPS/SOCKS5 proxy with optional auth; the
  config persists with the profile (schema v2, migrated from v1).
- Proxy credentials are stored only in the OS keyring; profiles hold `credential_id`;
  no secret appears in metadata, descriptors, events, IPC, or logs (redaction tests).
- Chromium launches with `--proxy-server=` (credentials embedded when configured); Gecko
  and Camoufox launch with the correct `network.proxy.*` prefs. Gecko + auth is refused
  at launch with `NETWORK_PROXY_UNSUPPORTED`; no runtime is created.
- A profile that requires a proxy can never silently launch direct (validation + launch
  resolution are the only gates).
- Network state, test, and events are observable via IPC; `network_test` exercises the
  real proxy path and reports plain-language results + stable error codes.
- Capability matrices report honest per-engine network levels; `network_control` is
  `true` for all three engines; `network.proxy_auth` is `Supported` (Chromium) /
  `Unsupported` (Gecko, Camoufox).
- All tests (unit/integration, gated live, isolation) pass; validation gate green.
- Companion docs updated; ADR-008 records keyring + fail-safe decisions.
- No scope creep into Stages 9-20 (non-goals enforced).
```

````

---

Now let me start implementing. Todo 1 done. Moving to Phase A.

Let me start with the network module. First, update `errors/mod.rs` to add the `Network` category, then create the network module files.

Let me plan module structure:
- `src-tauri/src/network/mod.rs`
- `src-tauri/src/network/errors.rs`
- `src-tauri/src/network/model.rs`
- `src-tauri/src/network/validation.rs`
- `src-tauri/src/network/proxy.rs`
- `src-tauri/src/network/state.rs`
- `src-tauri/src/network/events.rs`
- `src-tauri/src/network/credential_store.rs`
- `src-tauri/src/network/health.rs`
- `src-tauri/src/network/manager.rs`

But wait - there's a design decision about where ProfileNetwork lives. Currently `ProfileNetwork` is in `profile/model.rs`. To avoid circular module complexity, I'll:
- Keep `ProfileNetwork`, `NetworkMode`, and new `ProxyProtocol`, `ProxyAuth`, `ProxyConfig`, `DnsMode` in `profile/model.rs` (they're persisted profile data).
- The network module re-exports or uses them. Actually the network module can `use crate::profile::model::ProfileNetwork`.

Hmm, but profile/validation.rs will import network::validation. And network::manager will import profile::model. That's fine in a single crate.

Wait, but the plan says ProfileNetwork moves to network/model.rs. Actually keeping it in profile/model.rs is cleaner since it's persisted with the profile. But AGENTS.md says "Do not invent a second profile model in another subsystem. There must be one authoritative profile representation." So ProfileNetwork must stay in profile/model.rs. Good — I'll keep it there and add the new types there. The network module holds behavior.

Let me define the serde for these:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyProtocol { #[default] Http, Https, Socks5 }
```

Wait — does ProxyProtocol need Default? The ProxyConfig.proxy.protocol — for a proxy config, we need a protocol when mode==Proxy. But for serde default (so v1 files work), proxy is Option<ProxyConfig> with #[serde(default)] → None. So ProxyConfig itself doesn't need Default unless we want it. But ProfileNetwork::default() → proxy None. Good. ProxyConfig has `protocol: ProxyProtocol` — no default needed if ProxyConfig never constructed via Default. But let's add Default to ProxyProtocol anyway for convenience? Not needed. I'll skip.

ProxyAuth:
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum ProxyAuth {
    None,
    Credentials { credential_id: String },
}
```
Hmm, tag="type" internally-tagged enum. But then old code that doesn't have auth field... ProxyConfig.auth needs #[serde(default)] → ProxyAuth::None for v1 deserialization? Actually v1 files have no proxy at all, so ProxyConfig never appears. But for forward compat, adding #[serde(default)] on `auth` in ProxyConfig is good practice. Let me add.

Actually, do I want internally tagged? A simpler representation: `auth: ProxyAuth` where ProxyAuth is an untagged simple enum:
```rust
#[serde(tag = "type")]
pub enum ProxyAuth {
    None,
    Credentials { credential_id: String },
}
```
JSON: `{"type":"none"}` and `{"type":"credentials","credentialId":"..."}`. Good.

DnsMode:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DnsMode { #[default] Automatic }
```

ProfileNetwork:
```rust
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileNetwork {
    pub mode: NetworkMode,
    #[serde(default)]
    pub proxy: Option<ProxyConfig>,
    #[serde(default)]
    pub dns_mode: DnsMode,
}
```

Wait, but ProfileNetwork currently derives Copy and Eq. NetworkMode derives Copy, Eq. ProxyConfig can't be Copy (String fields). So ProfileNetwork loses Copy and Eq. Callers: profile/manager.rs test `descriptor.network.mode == NetworkMode::Direct` — mode still Copy. CreateProfileRequest network: Option<ProfileNetwork> — fine.

But there are places comparing ProfileNetwork for equality? Tests use `assert_eq!(descriptor.network.mode, ...)`. Let me search for `ProfileNetwork` usage in the codebase to find all construction sites.

Let me grep for ProfileNetwork and `network: ProfileNetwork` and `NetworkMode::Proxy`.

Also UpdateProfileRequest has `network: Option<ProfileNetwork>`. Fine.

Now `NetworkState` etc.

Let me also decide: does `NetworkStatus` include `engine`? Not needed.

Now the migration. `migrate()` currently:
```rust
match metadata.schema_version {
    PROFILE_SCHEMA_VERSION => Ok(metadata),
    version if version < PROFILE_SCHEMA_VERSION => Err(...),
    version => Err(...),
}
```
Change to handle v1:
```rust
pub fn migrate(metadata: ProfileMetadata) -> Result<ProfileMetadata, KeresError> {
    match metadata.schema_version {
        1 => {
            let mut metadata = metadata;
            metadata.schema_version = PROFILE_SCHEMA_VERSION;
            Ok(metadata)
        }
        PROFILE_SCHEMA_VERSION => Ok(metadata),
        version => Err(...), // both older(<1) and newer(>2)
    }
}
```
Wait, `version if version < PROFILE_SCHEMA_VERSION` would catch version 1 too. Need explicit match arms: 1 first, then current. And reject anything else. Since schema_version is u32, versions are 0,1,2,... Match:
```rust
match metadata.schema_version {
    1 => { ... upgrade ... }
    2 => Ok(metadata),
    version => Err(profile_data_corrupted(...)),  // 0 or >2
}
```

Good.

Now `NetworkMode` stays in profile/model.rs with Display. But plan says "moves from profile/model.rs" — actually no, keep it there. Let me update the plan file later (Phase I) if needed; minor.

Actually wait — plan A2 says "NetworkMode { Direct, Proxy } (moves from profile/model.rs)". But keeping it in profile/model.rs is more correct per "one authoritative profile representation". The network module will `use crate::profile::model::{...}`. I'll keep it in profile/model.rs and note the deviation in implementation notes. That's fine.

Let me now write the code. Order:
1. errors/mod.rs: add Network variant.
2. profile/model.rs: schema v2, new types.
3. network module: errors, model, validation, proxy, state, events, credential_store, health, manager.
4. profile/validation.rs: delegate to network::validation.
5. engines/core/capabilities.rs: new capability keys.
6. engines/capabilities files: update.
7. runtime/model.rs: nothing needed (proxy_url stays). Actually plan says keep.
8. gecko/network.rs + profile_adapter + providers.
9. logging/mod.rs redaction.
10. id.rs: next_credential_id.
11. manager.rs: ProfileManager gets network manager, launch resolves proxy. This requires NetworkManager to exist.
12. commands/runtime.rs: replace refusal.
13. commands/network.rs: new.
14. commands/profile.rs: profile_delete → network cleanup. Let me read commands/profile.rs.
15. state/mod.rs + lib.rs: wire.
16. Cargo.toml: keyring + ureq socks-proxy.
17. frontend.
18. docs.

Let me be careful about ProfileManager::new signature change — it's used in lib.rs and tests (manager.rs tests, commands tests, maybe other places). Adding `network: Arc<NetworkManager>` to ProfileManager::new will break all construction sites. Let me grep for ProfileManager::new.

Actually, to minimize churn, maybe NetworkManager shouldn't be injected into ProfileManager. Alternative: ProfileManager::launch resolves proxy via a closure `network_resolver: Box<dyn Fn(&ProfileNetwork, Engine) -> Result<Option<String>, KeresError>>`? That's also injected. 

Hmm, but the launch test path: tests construct ProfileManager::new(repository, events, runtime, selector, environments). If I add network param, I update those tests. It's fine — a handful of sites.

Let me grep for `ProfileManager::new` across the repo.</think>

<｜DSML｜tool_calls>
<｜DSML｜invoke name="grep">
<｜DSML｜parameter name="path" string="true">C:\Users\Administrator\Desktop\keres\src-tauri