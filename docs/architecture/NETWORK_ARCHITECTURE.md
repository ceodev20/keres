# Keres Browser — Network Architecture

**Version:** 2.0
**Status:** Implemented (Stage 8, August 2026)
**Companion docs:** `api/NETWORK_API.md`, `decisions/ADR-008-network-and-credential-storage.md`

---

## 1. Purpose

The Network Layer gives every Keres profile an independent, predictable network environment
behind Keres-owned abstractions. It owns configuration validation, credential handling,
proxy resolution at launch, per-profile network state, and the user-facing network test.

```text
Profile
   ↓
Network Manager
   ↓
Network Configuration
   ↓
Browser Engine (Chromium args / Gecko prefs)
   ↓
Network
```

The Network Layer never controls browser UI and never bypasses a profile's chosen network.

---

## 2. Supported Network Modes

Each profile chooses one mode:

```text
Direct            no proxy; the engine connects directly
Proxy             route through a configured HTTP / HTTPS / SOCKS5 proxy
```

Proxy authentication is optional (`username` + `password`). Credentialed **SOCKS5** is
supported on every engine via the local bridge (see §5); authenticated **HTTP/HTTPS**
proxies are supported on Chromium only — the Gecko engines advertise an honest
`Unsupported` capability and **refuse to launch** an authenticated HTTP/HTTPS profile
(`NETWORK_PROXY_UNSUPPORTED`) rather than silently applying a partial configuration.

DNS is **automatic only** in Stage 8 (engine-managed). `dnsMode: "automatic"` is reserved
in the schema; there is no behavior and no UI for custom DNS.

---

## 3. Schema v2 (profile/model.rs)

`ProfileNetwork` (persisted with the profile, serialized camelCase over IPC):

```text
ProfileNetwork {
  mode: Direct | Proxy
  proxy: Option<ProxyConfig>      // required when mode = Proxy
  dnsMode: Automatic              // reserved; always "automatic"
}

ProxyConfig {
  protocol: Http | Https | Socks5
  host: String                    // hostname or IPv4/IPv6 literal
  port: u16
  auth: ProxyAuth
}

ProxyAuth {
  type: "none"
  // or
  type: "credentials", credentialId: String   // never the secret itself
}
```

Key properties:

- A profile holds only a `credential_id` reference. The secret lives in the OS keyring.
- `ProxyConfig` never carries the password in the profile document.
- Network is applied **at launch** through the engine adapters; a proxy profile can never
  silently launch direct (fail-safe).
- Schema migration `v1 → v2` adds `network: { mode: "direct", proxy: null, dnsMode: "automatic" }`
  to existing profiles; legacy v1 proxy profiles surface a clear
  `NETWORK_CONFIGURATION_INVALID` error at launch instead of guessing.

---

## 4. Credential Flow (OS keyring)

Proxy credentials are stored in the **OS keyring** via the `keyring` crate
(`service = "com.keres.browser"`; Windows Credential Manager on Windows, Keychain on macOS,
Secret Service on Linux). Profile JSON and runtime configuration never contain secrets.

```text
credential_set(profileId, {username, password})
        ↓
CredentialStore (keyring, per-profile credential_id)
        ↓
store_secret(profileId, username, password)
        ↓
updates profile.network.proxy.auth = { type: "credentials", credentialId }
        ↓
credential_clear(profileId) removes the reference and deletes the keyring secret
```

`CredentialStore` is a trait (`set/get/delete`) with two implementations:

- `KeyringCredentialStore` — production, backed by the OS keyring.
- `InMemoryCredentialStore` — `#[cfg(test)]`, hermetic and CI-safe.

Credentials are resolved only inside `NetworkManager::resolve_proxy` and are handed to the
engine as the launch `proxy_url` (Chromium `--proxy-server` or Gecko prefs). Credentialed
SOCKS5 is bridged for every engine by the shared `SocksBridgeMap`
(`network/socks_bridge.rs`): the provider replaces the credentialed URL with a local bridge
endpoint (`socks5://127.0.0.1:<port>`), and the upstream credentials never reach the browser.
The resolved URL never crosses IPC; `runtime_proxy_url(runtime_id)` is test-only.

---

## 5. Engine Translation Tables

### Chromium

| Config | Launch argument |
| ------ | --------------- |
| HTTP proxy | `--proxy-server=http://host:port` |
| HTTPS proxy | `--proxy-server=https://host:port` |
| SOCKS5 proxy (no auth) | `--proxy-server=socks5://host:port` |
| SOCKS5 proxy (auth) | local bridge (`SocksBridgeMap`) → `--proxy-server=socks5://127.0.0.1:<port>` |

Chromium refuses `--proxy-server` URLs that carry credentials, so authenticated SOCKS5
is handled by a **local SOCKS5 bridge** (`network/socks_bridge.rs`): the browser talks
no-auth to `127.0.0.1:<random-port>`, and the bridge authenticates to the upstream proxy
(RFC 1929) and relays the tunnel. Bridges are owned per engine provider through the shared
`SocksBridgeMap` (`resolve(runtime_id, url)` starts and caches one bridge per runtime;
`stop(runtime_id)` tears it down in provider cleanup — every stop path). The
bridge never exposes the upstream credentials to the browser, IPC, or logs. Other
credentialed proxy types remain unsupported on Chromium (embedded-URL form is rejected
before launch).

### Gecko / Camoufox (`user.js` preferences)

| Config | Preference |
| ------ | ---------- |
| Proxy on | `network.proxy.type = 1` |
| Bypass list | `network.proxy.no_proxies_on = ""` |
| HTTP proxy | `network.proxy.http` / `network.proxy.http_port` |
| HTTPS proxy | `network.proxy.ssl` / `network.proxy.ssl_port` |
| SOCKS5 proxy | `network.proxy.socks` / `network.proxy.socks_port` + `network.proxy.socks_version = 5` + `network.proxy.socks_remote_dns = true` |
| SOCKS5 proxy (auth) | local bridge (`SocksBridgeMap`) → same prefs pointing at `127.0.0.1:<port>` |
| HTTP/HTTPS proxy (auth) | **Unsupported** — refused at launch (`NETWORK_PROXY_UNSUPPORTED`) |

Firefox has no reliable pref-based credential path, so Gecko and Camoufox authenticate
SOCKS5 the same way Chromium does: the provider bridges the credentialed URL to a local
credential-free endpoint and writes only plain preferences. Authenticated HTTP/HTTPS
proxies still need Firefox's interactive dialog and are refused (never silently applied
without auth) at the profile boundary; `gecko/network.rs` rejects any proxy URL carrying
`userinfo` as defense-in-depth.

---

## 6. Capability Levels

Engine capability keys (defined in `engines/core/capabilities.rs`):

| Capability | Chromium | Gecko | Camoufox |
| ---------- | -------- | ----- | -------- |
| `CAP_NETWORK_CONTROL` | Supported | Supported | Supported |
| `CAP_NETWORK_PROXY_HTTP` | Supported | Supported | Supported |
| `CAP_NETWORK_PROXY_HTTPS` | Supported | Supported | Supported |
| `CAP_NETWORK_PROXY_SOCKS5` | Supported | Supported | Supported |
| `CAP_NETWORK_PROXY_AUTH` | Supported | Supported (SOCKS5 via bridge) | Supported (SOCKS5 via bridge) |

Capabilities are honest and engine-scoped. Credentialed SOCKS5 is supported on every engine
through the local bridge; authenticated HTTP/HTTPS proxies are refused (never silently
dropped) on engines that cannot express them.

---

## 7. Network Test Semantics

`network_test(profileId)` probes a fixed URL **through the resolved proxy** using `ureq`
(with the `socks-proxy` feature; a pre-existing dependency). This verifies the
Keres→proxy path only.

- Direct profiles probe the target URL directly (reporting the effective connection).
- Proxy profiles build a `ureq::Proxy` from the resolved proxy URL (credentials escaped),
  pre-validated by the same `parse_proxy_url` used for launch.
- `ureq` cannot speak TLS to the proxy itself, so an `https://` proxy URL is probed over the
  plain CONNECT path (`https://` scheme rewritten to `http://`, userinfo preserved). This
  verifies proxy reachability, DNS, and authentication on the real path; TLS-to-proxy is a
  browser-level concern for Chromium's `--proxy-server=https://...`.
- Outcome states: `CONNECTED`, `DEGRADED` (proxy reachable but target failed),
  `DISCONNECTED`, `ERROR`. Timeouts surface as `NETWORK_PROXY_TIMEOUT`; HTTP 407 and
  `ureq::ErrorKind::ProxyUnauthorized` surface as `NETWORK_PROXY_AUTH_FAILED`.
- `NetworkTestResult.detail` is plain-language and safe to display; it never includes
  the proxy URL, userinfo, or credentials.
- An in-browser network test arrives with automation (Stages 9–10) and is documented as such.

---

## 8. Network State

Per-profile state is owned by `NetworkManager` and observable through events and IPC:

```text
UNKNOWN → CHECKING → CONNECTED | DEGRADED | DISCONNECTED | ERROR
```

State is serialized as SCREAMING_SNAKE_CASE. Events (Tauri channel `network://event`):

```text
NETWORK_CONFIGURED          profile configuration changed
NETWORK_TEST_STARTED        a user-initiated test began
NETWORK_TEST_COMPLETED      a user-initiated test finished
NETWORK_STATE_CHANGED       state transitioned
```

`NetworkStatus`/`NetworkTestResult` never contain the proxy URL userinfo or credentials.

---

## 9. Network Isolation

Network configuration is scoped to the profile. Profile A changing its proxy never affects
profile B; `NetworkManager::delete_profile` removes state when a profile is deleted.
Runtime processes bind only the proxy configured for their own profile.

---

## 10. Failure Handling

```text
Network Failure
      ↓
Network Manager
      ↓
State updated (ERROR / DISCONNECTED) + event published
      ↓
User notified (IPC status + UI)
```

Keres never silently switches to an unintended network configuration. Launch of a profile
that requires an unavailable or unsupported proxy fails with a structured error.

---

## 11. Security

The Network Layer:

- Validates hosts (hostname / IPv4 / IPv6) and ports (1–65535) before use.
- Refuses proxy URLs carrying credentials for engines that cannot express them.
- Stores secrets in the OS keyring, never in profile JSON.
- Never returns userinfo/credentials over IPC.
- Redacts `proxy_url`, `proxy-server`, `proxy_username` in logs (Rust + frontend).
- Never logs passwords, proxy credentials, or cookies.

---

## 12. Future Extensions (not in Stage 8)

- Custom DNS behavior (`dnsMode` values beyond `automatic`).
- In-browser network testing (automation stages).
- Additional proxy protocols / per-session routing / network presets.
- Network policies with configurable actions (fail-stop is the Stage 8 policy).

These remain optional and must not complicate the basic user experience.