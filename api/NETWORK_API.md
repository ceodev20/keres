# Keres Browser — NETWORK_API

**Version:** 1.0
**Status:** Implemented (Stage 8)
**Date:** August 2026

---

> **Stage 8 status (2026-08):** implemented end-to-end (Rust + React). Commands
> live in `src-tauri/src/commands/network.rs` and are registered in the Tauri
> `invoke_handler`; frontend access is via `src/services/network.ts` and
> `src/stores/networkStore.ts`, surfaced on the Profiles page as a `NetworkCard`.
> Proxy credentials are stored in the OS keyring; the profile holds only a
> `credential_id`.

---

## 1. Purpose

NETWORK_API defines the API for a profile's network configuration: status,
validation, testing, and credential management. The configuration model is
persisted with the profile (`profile/model.rs`, schema v2); secrets never cross
IPC in responses or status snapshots.

## 2. Core Principle

> One profile. One network configuration. Never silently direct.

A profile that requires a proxy can never launch direct. Engines that cannot
honor authenticated proxies refuse to launch (`NETWORK_PROXY_UNSUPPORTED`) rather
than silently applying a partial configuration.

## 3. Architecture

```text
UI
  ↓
Network API
  ↓
NetworkManager (network/manager.rs)
  ├── resolve_proxy → resolved proxy_url (launch material)
  ├── test → ureq probe through the resolved proxy
  └── status / events
  ↓
CredentialStore (OS keyring) → credential_id in profile metadata
```

## 4. Commands

### 4.1 `network_get(profile_id) → NetworkStatus`

Returns the live per-profile network status snapshot.

Errors: `PROFILE_NOT_FOUND`, `INVALID_ARGUMENT` (empty id).

### 4.2 `network_validate(profile_id) → void`

Validates the stored network configuration through the authoritative path
(host/port/protocol/auth completeness). `Ok` means the profile is launch-ready
from a network standpoint.

Errors: `PROFILE_NOT_FOUND`, `NETWORK_CONFIGURATION_INVALID`.

### 4.3 `network_test(profile_id) → NetworkTestResult`

Runs a network test on a worker thread **through the profile's resolved proxy**,
using the engine the profile would launch with. The probe target is fixed; this
verifies the Keres→proxy path only (in-browser testing arrives with automation,
Stages 9–10).

Errors: `PROFILE_NOT_FOUND`, plus probe outcomes encoded in the result (see §7).

### 4.4 `credential_set(profile_id, { username, password }) → { credentialId }`

Stores proxy credentials in the OS keyring and attaches the generated
`credentialId` to the profile's proxy. The password never crosses IPC in the
response and is never persisted in profile metadata.

Errors: `PROFILE_NOT_FOUND`, `NETWORK_CONFIGURATION_INVALID` (no proxy on the
profile), `NETWORK_CREDENTIAL_STORE_FAILED`.

### 4.5 `credential_clear(profile_id) → void`

Removes the profile's proxy credential reference and deletes the secret from the
OS keyring. No-op when the profile has no credential reference.

Errors: `PROFILE_NOT_FOUND`, `NETWORK_CREDENTIAL_STORE_FAILED`.

---

## 5. Data Model (frontend view)

```ts
NetworkStatus {
  profileId: string;
  state: "UNKNOWN" | "CHECKING" | "CONNECTED" | "DEGRADED" | "DISCONNECTED" | "ERROR";
  connection: string | null;      // e.g. "SOCKS5 proxy.example.com:1080"
  latencyMs: number | null;
  lastCheckedAtMs: number | null;
  error: string | null;           // stable error code when state is ERROR/DISCONNECTED
}

NetworkTestResult {
  profileId: string;
  ok: boolean;
  state: NetworkStatus["state"];
  latencyMs: number;
  checkedAtMs: number;
  detail: string;                 // plain-language, safe to display
  errorCode: string | null;       // stable machine-readable failure, if any
}

CredentialSetResponse {
  credentialId: string;
}

ProfileNetwork {                  // persisted with the profile (schema v2)
  mode: "direct" | "proxy";
  proxy: ProxyConfig | null;      // required when mode === "proxy"
  dnsMode: "automatic";           // reserved, automatic-only in Stage 8
}

ProxyConfig {
  protocol: "http" | "https" | "socks5";
  host: string;                   // hostname or IPv4/IPv6 literal
  port: number;
  auth: { type: "none" }
      | { type: "credentials"; credentialId: string };
}
```

---

## 6. Events (Tauri channel `network://event`)

```ts
type NetworkEventPayload =
  | { type: "NETWORK_CONFIGURED"; profileId: string }
  | { type: "NETWORK_TEST_STARTED"; profileId: string }
  | {
      type: "NETWORK_TEST_COMPLETED";
      profileId: string;
      state: NetworkState;
      latencyMs: number | null;
    }
  | { type: "NETWORK_STATE_CHANGED"; profileId: string; state: NetworkState };
```

The frontend subscribes once via `subscribeNetworkEvents()` in
`src/services/network.ts` and refreshes the affected profile's status.

---

## 7. Error Codes

| Code                              | Category | Meaning                                                                                          |
| --------------------------------- | -------- | ------------------------------------------------------------------------------------------------ |
| `NETWORK_CONFIGURATION_INVALID`   | Network  | Configuration is incomplete or invalid (bad host/port, missing proxy details).                   |
| `NETWORK_PROXY_UNAVAILABLE`       | Network  | Proxy is unreachable (connection/DNS/proxy-connect failure).                                     |
| `NETWORK_PROXY_AUTH_FAILED`       | Network  | Proxy rejected the stored credentials (SOCKS auth or CONNECT 407).                               |
| `NETWORK_PROXY_TIMEOUT`           | Network  | Probe/connection timed out.                                                                      |
| `NETWORK_PROXY_UNSUPPORTED`       | Network  | The engine cannot honor the configuration (e.g. Gecko + authenticated proxy); launch is refused. |
| `NETWORK_CREDENTIAL_NOT_FOUND`    | Network  | The referenced `credentialId` has no secret in the keyring.                                      |
| `NETWORK_CREDENTIAL_STORE_FAILED` | Network  | OS keyring operation failed.                                                                     |
| `NETWORK_TEST_FAILED`             | Network  | Probe target misbehaved.                                                                         |

All are recoverable (`ErrorCategory::Network`). `NETWORK_PROXY_NOT_SUPPORTED`
(Stage 7-era) is retired; the launch-time capability refusal is now
`NETWORK_PROXY_UNSUPPORTED`.

---

## 8. Security & Privacy

- Proxy credentials live in the OS keyring (`service = "com.keres.browser"`);
  profile JSON and runtime configuration carry only a `credentialId`.
- `NetworkStatus`/`NetworkTestResult` never contain proxy URLs, userinfo, or
  credentials.
- `credential_set` accepts the password once and never returns it.
- Logs redact `proxy_url`, `proxy-server`, and `proxy_username` (Rust
  `logging/mod.rs` and frontend `src/lib/redact.ts`).
- Frontend inputs are validated on the Rust side before any write or probe.

## 9. Related

- `docs/architecture/NETWORK_ARCHITECTURE.md`
- `decisions/ADR-008-network-and-credential-storage.md`
- `api/PROFILE_API.md`
- `stages/stage8.md`
