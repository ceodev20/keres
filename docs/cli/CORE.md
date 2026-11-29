# CLI — profiles, sessions, runtimes, engines, network

## Profiles

```bash
keres profile list
keres profile create "Client A" --engine chromium --env private
keres profile create "Mobile" --device mobile --network socks5 \
  --proxy-host 127.0.0.1 --proxy-port 1080
keres profile get "Client A"
keres profile open "Client A"
keres profile start "Client A"
keres profile stop "Client A" [--force]
keres profile update "Client A" --rename "Client B" --engine gecko --env automation
keres profile delete "Client A" [--force]
keres profile export "Client A" --output client-a.kprofile
keres profile import client-a.kprofile --as "Client A"
```

`create` options:

| Option | Values |
| --- | --- |
| `--engine` | `chromium`, `gecko`, `camoufox` |
| `--env` | `standard`, `private`, `automation`, `developer` |
| `--as` | `host`, `windows`, `linux`, `macos`, `android`, `ios` |
| `--device` | `desktop`, `laptop`, `tablet`, `mobile` |
| `--network` | `direct`, `socks5`, `http` |
| `--proxy-host`, `--proxy-port`, `--proxy-proto`, `--proxy-user` | proxy details |
| `--url` | startup URL |
| `--headless` | no window |

Profile logins are secrets:

```bash
keres profile capture-logins "Client A"
keres profile inject-logins "Client A"
```

Passwords come from `KERES_VAULT_PASSWORD` or a hidden prompt, never a flag.

## Sessions and pages

```bash
keres session list
keres session open --profile "Client A" [--url https://example.com]
keres session get <SESSION_ID>
keres session pages <SESSION_ID>
keres session page-new <SESSION_ID>
keres session page-close <SESSION_ID> <PAGE_ID>
keres session close <SESSION_ID>
```

## Runtimes

```bash
keres runtime list
keres runtime health <RUNTIME_ID>
keres runtime stop <RUNTIME_ID>
```

## Engines

```bash
keres engine status [chromium|gecko|camoufox]
keres engine install camoufox
keres engine remove camoufox
```

Installing engines is a user action and is Pro-gated where the engine is a
paid surface.

## Environments and network

```bash
keres env get --profile "Client A"
keres env set --profile "Client A" --preset private
keres network get --profile "Client A"
keres network set --profile "Client A" --mode socks5 --host 127.0.0.1 --port 1080
keres network test --profile "Client A"
```

Proxy passwords are read from `KERES_PROXY_PASSWORD` or a hidden prompt; they
are stored in the OS keyring, never in profile JSON.
