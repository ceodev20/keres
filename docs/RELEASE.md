# Keres — Release & Distribution Runbook

**Status:** Implemented (Stage 17)
**Date:** August 2026
**Companion:** `decisions/ADR-017-updates-and-distribution.md`

---

## 1. Version single-source checklist

The release version lives in `src-tauri/tauri.conf.json` (`version`). Before
tagging, sync — in the same commit:

| File | Field |
| ---- | ----- |
| `src-tauri/tauri.conf.json` | `version` (authoritative) |
| `src-tauri/Cargo.toml` | `[package] version` |
| `package.json` | `version` |
| `compatibility/playwright/package.json` | client semver (gateway-contract policy, ADR-017 D5) |
| `compatibility/python/pyproject.toml` | client semver |

Client SDKs version independently of the app: bump minor on additive
`KERES_GATEWAY_V1` capability, major on breaking protocol change.

## 2. Signing keys (updater)

- Keypair: generated once by `tauri signer generate`.
- **Private key:** `%USERPROFILE%\.keres\release\keres.key`
  (+ `.password`). NEVER committed; also stored as GitHub Actions secrets
  `KERES_UPDATER_PRIVATE_KEY` and `KERES_UPDATER_PRIVATE_KEY_PASSWORD`.
- **Public key:** committed at `src-tauri/updater.pubkey`. Rotating keys
  invalidates every installed client's trust anchor — treat rotation as a
  security event (document in the stage journal).
- Losing the private key or password = updates stop working until a new
  key is rolled out. There is no recovery; back the key up securely.

## 3. Cutting a release

```text
1. Sync versions (§1) on master.
2. Tag: git tag vX.Y.Z && git push origin vX.Y.Z
3. CI (.github/workflows/release.yml) builds:
   - MSI + NSIS installers (unsigned; see §5)
   - updater artifacts (*.msi.zip / *.exe.zip + .sig minisign signatures)
   - SHA256SUMS.txt
   - latest.json (update feed, windows-x86_64)
   ...and attaches everything to the GitHub Release.
4. Verify the Actions run is green before sharing links.
```

The `KERES_UPDATER_PRIVATE_KEY` / `KERES_UPDATER_PRIVATE_KEY_PASSWORD`
secrets are configured on `tunagy/keres`; the workflow will sign without
further setup. The repo is private, so release assets are collaborator-only
until distribution goes public (§4).

## 4. Update feed

- Feed format = Tauri-updater static JSON (ADR-017 D3):
  `{version, notes, platforms: {"windows-x86_64": {signature, url}}}`.
- Keres ships with `feedUrl` empty → update checking disabled. Point it at
  the raw Release asset URL of `latest.json` to enable (HTTPS required;
  loopback HTTP allowed only for tests/dev).
- While the repo is private, Release asset URLs require authentication —
  share installers manually and configure a public HTTPS host for feeds
  when public distribution begins.

## 5. Code signing status

Installers are **not Authenticode-signed** this stage (ADR-017 D2).
Reality to communicate honestly: SmartScreen will show "Windows protected
your PC" on first run; users choose "More info → Run anyway". Update
integrity is guaranteed by minisign signatures instead. When a certificate
is purchased: add a signtool step to `release.yml` between bundle and
feed generation; no other redesign needed.

## 6. Client SDK publishing

**Status: both packages are published (0.1.0, August 2026).**

| Package | Registry | Mechanism today | Target state (public repo) |
| ------- | -------- | --------------- | -------------------------- |
| `@keres/playwright` | npm | token via `NPM_TOKEN` secret / local userconfig | + provenance ON |
| `keres-playwright` | PyPI | token via `PYPI_API_TOKEN` (`__token__` auth) | Trusted Publishing (OIDC) |

Publishing workflows trigger on tags `client-npm-v*` / `client-py-v*`.
Manual local publishing uses the same build outputs (`npm pack`,
`python -m build`) — never bypass tests to publish.

## 7. Secrets inventory (GitHub repo settings)

| Secret | Used by |
| ------ | ------- |
| `KERES_UPDATER_PRIVATE_KEY` | release.yml (sign updater artifacts) |
| `KERES_UPDATER_PRIVATE_KEY_PASSWORD` | release.yml |
| `NPM_TOKEN` | publish-npm.yml |
| `PYPI_API_TOKEN` | publish-python.yml |

Tokens are never written into the repository, logs, or docs.
