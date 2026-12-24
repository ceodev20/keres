# Keres Cloud runner

Long-running execution happens in a pre-baked Linux image. One machine and one
volume per account group. The machine is woken by the Keres control plane about
60 seconds before a scheduled run, executes through the same Core as the
Desktop/CLI, reports its result, and exits. Exiting is the sleep signal.

## Build

```sh
docker build -f cloud/Dockerfile -t registry.fly.io/keres-cloud-runner-staging:v0.1.85 .
docker push registry.fly.io/keres-cloud-runner-staging:v0.1.85

# Or build remotely (no local Docker needed):
flyctl deploy --remote-only --build-only --push \
  -c fly.cloud.toml --app keres-cloud-runner-staging --image-label v0.1.85
```

CI builds this image on release tags; machines never compile or download the
runner at boot. The image also bakes Camoufox under `/opt/camoufox`, so a
profile that selects Camoufox never downloads or unpacks a browser onto its
volume. Managed machines provision a 10 GB data volume for profile data,
bundles, and Chromium/Firefox state. Interactive sessions run a decoration-free
Openbox window manager on the X11/VNC display so Gecko and Camoufox windows are
mapped and visible instead of leaving the remote screen black. The runner
verifies a mapped browser window and samples its painted pixels through
ImageMagick/xwd before reporting ready; all-black or missing windows fail with
an explicit `CLOUD_BROWSER_BLACK_SCREEN` / `CLOUD_BROWSER_WINDOW_NOT_VISIBLE`
error. Interactive sessions store engine-neutral cookies and origin storage in
`portable-state/<profile>.json` inside the escrow-encrypted profile bundle, and
acknowledge saved/failed state before an ephemeral machine is retired.

## Machine environment

The control plane starts a machine with:

| Variable                   | Purpose                                            |
| -------------------------- | -------------------------------------------------- |
| `KERES_CONTROL_URL`        | Keres control plane base URL (https)               |
| `KERES_MACHINE_ID`         | Machine identity                                   |
| `KERES_MACHINE_TOKEN`      | Short-lived, machine-scoped bearer token           |
| `KERES_MODE`               | `scheduled`, `interactive`, or `sync`              |
| `KERES_INTERACTIVE_X11`    | `xvfb` (Gecko/Camoufox) or `tigervnc`              |
| `KERES_INTERACTIVE_SCREEN` | Exact `WIDTHxHEIGHT` for an interactive VNC screen |
| `KERES_BUNDLE_KEY`         | Optional escrow passphrase (ADR-061)               |
| `KERES_IMAGE_VERSION`      | Image/runner compatibility check                   |
| `KERES_CAMOUFOX_PATH`      | Baked Camoufox binary (`/opt/camoufox/camoufox`)   |
| `KERES_CAMOUFOX_VERSION`   | Baked Camoufox compatibility version (`158.0.1`)   |

`KERES_BUNDLE_KEY` is a Fly secret for managed machines. In device-key mode it
is absent and the runner reports `CLOUD_NEEDS_UNLOCK`; it never falls back to
plaintext.

## Local smoke

```sh
docker run --rm \
  -e KERES_CONTROL_URL=https://api.keresruntime.com \
  -e KERES_MACHINE_ID=cm_test \
  -e KERES_MACHINE_TOKEN=... \
  -e KERES_MODE=sync \
  -v keres-data:/data \
  registry.fly.io/keres-cloud-runner-staging:v0.1.85
```

## Boundaries

- No inbound management port and no public VNC port.
- No browser debugging port exposed.
- User data only on `/data`; the root filesystem is shared and read-only in
  production.
- Browser provider/bundle keys are never written to logs or job records.

## Bring your own server

Create an enrollment from the desktop Cloud page, then run:

```sh
docker build -f cloud/Dockerfile -t ghcr.io/tunagy/keres-runner:latest .
docker run -d --name keres-runner --restart unless-stopped \
  --shm-size=2g -p 127.0.0.1:6080:6080 \
  -e KERES_CONTROL_URL=https://staging-api.keresruntime.com \
  -e KERES_ENROLL_TOKEN=<token> \
  -e KERES_CLOUD_TRANSPORT=selkies \
  -e KERES_PUBLIC_URL=https://browser.example.com \
  -v keres-data:/data \
  ghcr.io/tunagy/keres-runner:latest
```

The runner keeps polling the control plane and executes queued jobs. It does
not call a provider sleep endpoint. Use escrow bundle sync so unattended jobs
can unlock the profile; device-key mode reports `needs_unlock` instead. To open
the cloud browser on a self-hosted runner, terminate TLS in front of
`127.0.0.1:6080` (Caddy/Cloudflare Tunnel) and pass `--public-url` to the
installer so the runner registers that HTTPS origin. Without it, scheduled
tasks still work and browser opens return `CLOUD_BROWSER_ENDPOINT_REQUIRED`.

## Cloud packs and add-ons

| Pack      | Machine              | Included compute | Workspace | Cloud Files |
| --------- | -------------------- | ---------------: | --------: | ----------: |
| Efficient | 1 shared vCPU / 1 GB |      300 h/month |     10 GB |       10 GB |
| Balanced  | 1 shared vCPU / 2 GB |      150 h/month |      7 GB |        7 GB |
| Power     | 2 shared vCPU / 4 GB |       75 h/month |      5 GB |        5 GB |

Compute add-on: +100 h/month per quantity ($9.99). Storage add-on: +10 GB to
both workspace and Cloud Files ($4.99). Add-ons are separate recurring Lemon
Squeezy subscriptions aggregated by account; only the Base subscription grants
Pro/cloud. The machine volume grows through Fly's volume extend endpoint and
cannot shrink without recreating the machine.
