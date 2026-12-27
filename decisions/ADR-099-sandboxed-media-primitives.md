# ADR-099: Sandboxed Media Primitives (TTS + Timeline Rendering)

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-043 (Rhai script steps), ADR-044 (one files sandbox), ADR-052 (image primitives), `src-tauri/src/media/`, `src-tauri/src/human/script.rs`, `src-tauri/src/storage/mod.rs`, `src-tauri/src/human/playback.rs`

## Context

Creators wanted Keres recipes to assemble short videos end to end: script text, synthesize a voiceover with word timing, then stitch clips, captions, transitions, and background music into an MP4. The obvious shortcut — exposing `shell()`/`exec()` to Rhai — would destroy ADR-043's sandbox and let any recipe run arbitrary OS commands.

At the same time, Keres is local-first and distributed as a small desktop installer. Bundling a ~100 MB FFmpeg binary would inflate every install, and adding a C-FFI media stack would bring painful Windows build requirements (`libclang`, vcpkg, static libass).

## Decisions

### D1 — Rust is the kitchen; Rhai gets two scoped primitives

Add an additive v12 primitive surface (no shell, no process API, no raw filter strings):

```rust
tts_generate(text, voice, out_mp3, out_ass) -> int   // duration_ms
render_timeline(scenes, music_path, out_mp4) -> string
```

- `tts_generate` validates the voice short-name, caps text at 3,500 characters, writes an MP3 plus word-by-word karaoke ASS (`\kf` sweep tags, three-word lines), and returns the exact duration for timeline scenes.
- `render_timeline` accepts a Rhai array of maps (or JSON string) with `clip_path`, optional `audio_path`/`ass_path`, required `duration_ms`, and optional `transition` from a fixed allowlist. Unknown fields fail with a precise message instead of rendering the wrong thing.
- All paths resolve through `agent::workspace::resolve_sandboxed`; inputs must be files; outputs must live in the workspace with the expected extension. `dry_run` performs validation only: no TTS network call, no FFmpeg download/spawn, no writes.

### D2 — Online TTS behind a provider seam, disclosed honestly

`kothok-edge-tts = 0.2.10` (MIT, pinned) is an online Microsoft Edge Read Aloud WebSocket client, not an offline engine. It is wrapped behind a `TtsProvider` trait so a local/offline provider can replace it later. Keres states plainly that real runs send script text to Microsoft; verification/dry-run never does. Requests run on a dedicated OS thread with a fresh current-thread Tokio runtime to avoid nested-runtime panics; `init_tls()` is called once for rustls' ring provider.

Live smoke found upstream 0.2.10 still targets the retired `speech.platform.bing.com` synthesis host, which returns HTTP 403 since October 2026. Keres vendors the same MIT crate with a small patch (`src-tauri/vendor/kothok-edge-tts`, documented in `PATCHES.md`) pointing synthesis at `api.msedgeservices.com/tts/cognitiveservices/websocket/v1` and passing the legacy token as `Ocp-Apim-Subscription-Key` — the current Edge host strategy. The patch also removes the crate's debug/warn body excerpts so utterance text and word metadata never enter Keres logs. It is recorded in `Cargo.toml` `[patch.crates-io]`; remove it when upstream publishes an updated release. Live TTS smoke passed against the patched endpoint.

Never log utterance text or subtitle content — only character counts, voice name, duration, and sizes.

### D3 — Lazy, verified FFmpeg acquisition (never bundled)

`src-tauri/src/media/ffmpeg.rs` owns a pinned per-target manifest (`ffmpeg-static` b6.1.1 release assets: single gzip binaries with immutable release URLs, SHA-256 embedded in the binary, gzip extraction via the already-present `flate2`). Resolution order:

1. A managed verified copy under the shared app-data `tools_dir/ffmpeg/<version>/`.
2. A probed system FFmpeg found only through absolute `PATH` entries (relative entries skipped; current-directory hijack avoided).
3. A lazy download into `tools_dir` with a SHA-256 check that fails closed, bounded decompression, an install lock, and a capability probe.

A binary only counts if it exposes the required capabilities: filters `ass` (libass), `xfade`, `acrossfade`, `sidechaincompress`, and encoders `libx264`, `aac`. Downloads that fail verification or lack capabilities are refused with an actionable error. The downloaded asset's source, version, license, URL, and hash are recorded in a local `NOTICE.txt`; lazy download reduces installer size but does not erase third-party license obligations.

### D4 — Private process invocation and staged filter inputs

FFmpeg is invoked with `std::process::Command` using an absolute program path and native argument arrays — no shell, no `cmd`/`sh`. The renderer:

- Maps inputs explicitly (`-map 0:v:0 -map 1:a:0`), so a clip's own audio cannot displace the voiceover; silent scenes synthesize an `anullsrc` track.
- Normalizes every segment to 1080×1920 @ 30 fps, `yuv420p`, 48 kHz stereo AAC, `settb=AVTB`.
- Stages ASS captions as `sub_<index>.ass` inside a per-run temp directory and runs FFmpeg with that cwd. No user path ever enters `-vf`/`-filter_complex`; transitions and numeric offsets are from fixed allowlists/validated scenes.
- Pads non-last scenes by the 0.25 s crossfade overlap, so total output duration equals the sum of scene durations and narration is not clipped. Chains `xfade` + `acrossfade`; optional looping background music is auto-ducked via `sidechaincompress` + `amix`.
- Bounds concurrency (shared gate), child wall-clock timeouts (kill on timeout), captured stderr, scene count/duration/text caps, and output staging. Renders write to a sibling temp file and rename into place, so failures never leave partial output.

### D5 — Verification and replay semantics

The existing proof-then-real replay flow stays intact. Dry-run TTS returns a deterministic duration estimate so timelines validate without network/files; dry-run render validates schema and clips without FFmpeg. Hosts (`commands/human.rs`, `human/playback.rs`, `agent/runtime.rs`) inject a `MediaRuntime` built from `StoragePaths` (`tools_dir`, `temp_dir`). A missing runtime fails honestly ("media primitives are not configured for this run").

New dependency review (§26):

- **`kothok-edge-tts 0.2.10`** (MIT): online TTS client; ~small crate, its TLS/WebSocket deps (`rustls`, `ring`, `tokio-tungstenite 0.24`) are already in Keres' graph via ureq/tokio.
- **`flate2 1`** (MIT/Apache): gzip decoding for the single-binary FFmpeg artifacts; already present transitively through zip/pdf tooling.

## Consequences

- `SCRIPT_PRIMITIVES_VERSION` moves 11 → 12 (additive; `SCRIPT_MIN_COMPATIBLE_VERSION` stays 1). Existing v1–v11 recipes keep their exact meaning.
- A creator recipe can build a narrated, captioned, transitioned short video with two readable primitives while Rhai remains fully sandboxed.
- Replay of a media recipe performs a dry-run proof first and then real work; TTS replay requires network access (documented), while FFmpeg is cached after the first verified download.
- Progress UI, `render_short`/SRT compatibility, long-text TTS chunking, and cloud-runner pre-provisioning are explicitly deferred to follow-ups.
- The manifest pins one immutable release; updating FFmpeg is a deliberate release-time change (new URL/SHA-256 + capability probe), never a silent rolling "latest" fetch.
