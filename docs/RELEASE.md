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
3. CI (.github/workflows/release.yml) builds a 3-OS matrix in parallel:
   - Windows x64: MSI + NSIS installers (unsigned; see §5)
   - macOS universal (Apple Silicon + Intel): DMG + .app.tar.gz
   - Linux x64: AppImage + .deb
   - standalone `keres-cli-<os>` binaries for direct download
   each with minisign-signed updater artifacts (*.sig), then merges the
   per-OS feed fragments into one multi-platform latest.json,
   SHA256SUMS.txt, attaches everything to the GitHub Release, and mirrors
   it all to the PUBLIC tunagy/keres-releases repo.
4. Verify the Actions run is green before sharing links.
```

Secrets: `KERES_UPDATER_PRIVATE_KEY` /
`KERES_UPDATER_PRIVATE_KEY_PASSWORD` (signing) plus `RELEASE_PAT` (a
classic PAT with `repo` scope — the built-in token cannot publish
cross-repo to the public mirror). The source repo is private, so its own
release assets stay collaborator-only; the public gets installers + feed
only, never source.

**Public distribution is ENABLED.** Installed apps check the built-in
feed on the public mirror and each OS installs its own artifact
(Windows MSI/NSIS handoff, macOS bundle swap, AppImage swap;
`.deb` installs update through apt). While the mirror holds no release
yet, checks against the built-in feed return `UPDATE_FEED_UNPUBLISHED`
("no update feed is published yet") instead of a raw HTTP error; custom
feeds keep their full errors, and offline machines still get a network
error rather than the unpublished message.

## 4. Update feed

- Feed format = Tauri-updater static JSON (ADR-017 D3):
  `{version, notes, platforms: {"windows-x86_64": {signature, url}, "darwin-aarch64": …, "darwin-x86_64": …, "linux-x86_64": …}}`.
- Keres ships with automatic updates **on** and a **built-in default feed**
  pointing at the PUBLIC releases mirror:
  `https://github.com/tunagy/keres-releases/releases/latest/download/latest.json`.
  `release.yml` mirrors installers + the signed feed to that repo on every
  tag (via the `RELEASE_PAT` secret), so unauthenticated update checks and
  downloads work while the source stays private. The merge job refuses to
  publish a feed missing any of the four platform keys, and refuses feed
  URLs that don't resolve to mirrored files.
- Users can override the feed (Settings → Updates → Advanced) or switch
  updates off entirely; both are honored by startup checks and manual checks.
- Publishing a new version = sync versions → tag `vX.Y.Z` → CI attaches
  `latest.json` to the Release; every installed app that checks sees it.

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
