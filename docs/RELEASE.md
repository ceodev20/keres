# Keres — Release & Distribution Runbook

**Status:** Implemented (Stage 17) — Windows-first distribution
**Date:** October 2026
**Companion:** `decisions/ADR-017-updates-and-distribution.md`

---

## 1. Version single-source checklist

The release version lives in `src-tauri/tauri.conf.json` (`version`). Before
tagging, sync — in the same commit:

| File | Field |
| ---- | ----- |
| `src-tauri/tauri.conf.json` | `version` (authoritative) |
| `src-tauri/Cargo.toml` | `[package] version` |
| `src-tauri/Cargo.lock` | the `keres` package entry |
| `package.json` | `version` |
| `compatibility/sdk/package.json` | client semver (gateway-contract policy, ADR-017 D5) |
| `compatibility/python-sdk/pyproject.toml` | client semver |
| `compatibility/playwright/package.json` | deprecated shim semver |
| `compatibility/python/pyproject.toml` | deprecated shim semver |

Client SDKs version independently of the app: bump minor on additive
`KERES_GATEWAY_V1` capability, major on breaking protocol change. A release
that changes neither the app nor the gateway contract leaves the clients
alone.

## 2. Signing keys (updater)

- Keypair: generated once by `tauri signer generate`.
- **Private key:** `%USERPROFILE%\.keres\release\keres.key`
  (+ `.password`). NEVER committed; also stored as GitHub Actions secrets
  `KERES_UPDATER_PRIVATE_KEY` and `KERES_UPDATER_PRIVATE_KEY_PASSWORD`.
- **Public key:** committed at `src-tauri/updater.pubkey` (also embedded in
  `src-tauri/tauri.conf.json` → `plugins.updater.pubkey`). Rotating keys
  invalidates every installed client's trust anchor — treat rotation as a
  security event (document in the stage journal).
- Losing the private key or password = updates stop working until a new
  key is rolled out. There is no recovery; back the key up securely.

## 3. Targets — Windows first

Which desktops a pipeline builds is **configuration, not code**. Two
repository variables drive it:

| Variable | Used by | Value today |
| -------- | ------- | ----------- |
| `CI_TARGETS` | `ci.yml` | `windows` |
| `RELEASE_TARGETS` | `release.yml` | `windows` |

Each is a comma-separated list of `windows`, `macos`, `linux`. Adding
macOS or Linux later is a variable change, not a workflow change:

```
RELEASE_TARGETS = windows,macos,linux
```

`.github/scripts/release-plan.mjs` turns the list into the build matrix,
the per-OS feed fragments and the platform keys a complete feed must carry.
Both workflows ask it; nothing else hardcodes an OS.

**What a Windows-only release publishes:** an MSI + NSIS installer, the
standalone CLI binary, and a `latest.json` that carries the
`windows-x86_64` key only. That is deliberate: a feed that lists a
platform it never built would tell those users "no artifact for platform"
on update day. When macOS joins, the same run publishes a feed with
`darwin-aarch64` + `darwin-x86_64`, and the feed merger refuses to
publish unless every enabled platform key is present.

`workflow_dispatch` on either workflow overrides the variable for a
one-off run (`targets` input).

## 4. Cutting a release

```text
1. Sync versions (§1) on master and let CI go green.
2. Tag: git tag vX.Y.Z && git push origin vX.Y.Z
3. CI (.github/workflows/release.yml):
   - plan the OS matrix from RELEASE_TARGETS
   - build each OS in parallel:
     Windows x64: MSI + NSIS installers (unsigned; see §7)
     macOS universal (Apple Silicon + Intel): DMG + .app.tar.gz
     Linux x64: AppImage + .deb
     - standalone `keres-cli-<os>` binaries for direct download
     each with minisign-signed updater artifacts (*.sig), then merges the
     per-OS feed fragments into one latest.json + SHA256SUMS.txt,
     attaches everything to the GitHub Release, mirrors it to the PUBLIC
     tunagy/keres-releases repo, and PROVES the public feed resolves.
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

## 5. Update feed

- Feed format = Tauri-updater static JSON (ADR-017 D3):
  `{version, notes, platforms: {"windows-x86_64": {signature, url}, "darwin-aarch64": …, "darwin-x86_64": …, "linux-x86_64": …}}`.
- Keres ships with automatic updates **on** and a **built-in default feed**
  pointing at the PUBLIC releases mirror:
  `https://github.com/tunagy/keres-releases/releases/latest/download/latest.json`.
  `release.yml` mirrors installers + the signed feed to that repo on every
  tag (via the `RELEASE_PAT` secret), so unauthenticated update checks and
  downloads work while the source stays private. The merge job refuses to
  publish a feed missing any enabled platform key, and refuses feed
  URLs that don't resolve to mirrored files.
- The default feed URL resolves through `releases/latest`, i.e. the newest
  published release of the mirror. Only app releases may be published
  there — a newer unrelated release (a local-runtime bundle, say) makes
  the default feed 404. The release workflow verifies the default URL
  after publishing and fails the run if it does not resolve.
- Users can override the feed (Settings → Updates → Advanced) or switch
  updates off entirely; both are honored by startup checks and manual checks.
- Publishing a new version = sync versions → tag `vX.Y.Z` → CI attaches
  `latest.json` to the Release; every installed app that checks sees it.

## 6. Client SDK publishing

**Status: current and compatibility packages are published.**

| Package | Registry | Mechanism today | Target state (public repo) |
| ------- | -------- | --------------- | -------------------------- |
| `@keres/sdk` | npm | token via `NPM_TOKEN` secret / local userconfig | + provenance ON |
| `keres-sdk` | PyPI | token via `PYPI_API_TOKEN` (`__token__` auth) | Trusted Publishing (OIDC) |
| `@keres/playwright` | npm | deprecated shim re-exporting `@keres/sdk` (`^0.1.0`) | remove after migration |
| `keres-playwright` | PyPI | deprecated shim re-exporting `keres-sdk` | remove after migration |

Publishing workflows trigger on dedicated tags per package:

| Tag | Package | Workflow |
| --- | ------- | -------- |
| `client-sdk-npm-v*` (or legacy `client-npm-v*`) | `@keres/sdk` | `publish-npm.yml` |
| `client-playwright-npm-v*` | `@keres/playwright` shim | `publish-npm.yml` |
| `client-sdk-py-v*` (or legacy `client-py-v*`) | `keres-sdk` | `publish-python.yml` |
| `client-playwright-py-v*` | `keres-playwright` shim | `publish-python.yml` |

A shim is only published when its own version is bumped; registries reject a
duplicate version, so the workflow fails fast rather than overwriting. Manual
local publishing uses the same build outputs (`npm pack`, `python -m build`) —
never bypass tests to publish. `ci.yml` builds both JS clients and runs both
Python test suites on every push.

## 7. Code signing status

Installers are **not Authenticode-signed** this stage (ADR-017 D2).
Reality to communicate honestly: SmartScreen will show "Windows protected
your PC" on first run; users choose "More info → Run anyway". Update
integrity is guaranteed by minisign signatures instead. When a certificate
is purchased: add a signtool step to `release.yml` between bundle and
feed generation; no other redesign needed.

## 8. The release pipeline proves itself

A green workflow that published an unusable feed is a failed release, so
`release.yml` ends with two checks that run against the PUBLIC mirror:

1. **The feed resolves** — the versioned URL *and* the built-in default
   URL are fetched, parsed, and must name the version just published and
   carry at least one platform. Retried for a short while, because a
   freshly published release is not always immediately visible.
2. **The artifacts resolve** — every artifact URL in the feed is fetched
   (range request) and must return the file.

This is what the previous pipeline did not do: it published a release
whose assets never became visible, and nothing noticed until a user
tried to update.

### 8.1 Traps this pipeline already hit

Each of these cost a release run. They are recorded so the next one does
not pay for them again.

| Trap | What happens | Guard |
| ---- | ------------ | ----- |
| A release created with the workflow's own `GITHUB_TOKEN` lands as a **DRAFT** (a PAT does not) | The release is invisible on the release page and does not count as "latest" | Both publish steps end with `gh release edit --draft=false --latest` |
| The default shell on a **Windows** runner is PowerShell | A `run:` block written in bash dies with a PowerShell `ParserError` | `shell: bash` on every block that needs it; the blocks are checked with `bash -n` before pushing |
| The mirror needs a token that can write **cross-repo** | `401 Bad credentials` on the mirror step | `RELEASE_PAT` (classic PAT, `repo` scope). Rotate it when it expires — the mirror step is the only one that notices |
| The built-in feed resolves through `releases/latest` | A newer, unrelated release in the mirror makes the feed 404 | Only app releases may be published to the mirror; the release workflow verifies the default URL after publishing |
| A test binary that links the Tauri runtime cannot start on Windows | `STATUS_ENTRYPOINT_NOT_FOUND` before the first assertion: Common Controls v6 is not bound | `src-tauri/build.rs` embeds the side-by-side manifest into the test targets |

## 9. Toolchain and tooling

- **Rust is pinned** by `rust-toolchain.toml` (channel `1.97.1`, with
  `rustfmt` + `clippy`). A floating `stable` breaks CI whenever upstream
  ships a new lint — which is how the Rust half of CI stayed red for
  weeks. Bump the pin deliberately, together with the code it flags.
- **Line endings are pinned** by `.gitattributes` (`* text=auto eol=lf`).
  Without it a Windows clone gets CRLF while the Linux runners get LF,
  and every LF-defaulting formatter disagrees with the working tree.
- `npm run format:check` (Prettier) and `cargo fmt --check` (rustfmt) are
  both gates. Run `npm run format` and `cargo fmt` before pushing.

## 10. Secrets inventory (GitHub repo settings)

| Secret | Used by |
| ------ | ------- |
| `KERES_UPDATER_PRIVATE_KEY` | release.yml (sign updater artifacts) |
| `KERES_UPDATER_PRIVATE_KEY_PASSWORD` | release.yml |
| `RELEASE_PAT` | release.yml (public mirror — cross-repo write) |
| `NPM_TOKEN` | publish-npm.yml |
| `PYPI_API_TOKEN` | publish-python.yml |

Tokens are never written into the repository, logs, or docs.
