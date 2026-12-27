# Media Architecture

**Status:** Implemented (December 2026)
**Related ADRs:** ADR-043, ADR-044, ADR-052, ADR-099

## Scope

Keres exposes two sandboxed Rhai media primitives for creator recipes:

```text
tts_generate(text, voice, out_mp3, out_ass) -> duration_ms
render_timeline(scenes, music_path, out_mp4) -> summary
```

Rhai never receives shell or process access. Both primitives resolve every path inside the saved-files workspace (`ai_files`) and delegate to private Rust code.

## Module map

```text
src-tauri/src/media/
  mod.rs        caps, MediaRuntime (tools_dir + temp_dir + provider/runner seams)
  tts.rs        TtsProvider trait, EdgeTtsProvider (kothok-edge-tts), sync bridge
  ass.rs        pure ASS timing/escaping + karaoke (\kf) generator
  ffmpeg.rs     pinned manifest, managed/system discovery, probe, lazy download
  process.rs    shell-free child execution with pipes drained + timeouts
  render.rs     scene schema/validation, pure arg/filter builders, orchestration
```

`ScriptCtx::media` is injected by real hosts from `StoragePaths`:

- `StoragePaths.tools_dir` — global app-data `tools/` (FFmpeg cached once per machine, shared across workspaces).
- `StoragePaths.temp_dir` — per-render staging root.

## TTS pipeline

```text
Rhai tts_generate(text, voice, mp3, ass)
        |
        v
validate text (<=3500 chars) + voice short-name
        |
        v
TtsProvider (EdgeTtsProvider by default; online Microsoft Read Aloud;
              vendored kothok-edge-tts patch uses api.msedgeservices.com)
        |
        +--> thread with current-thread Tokio runtime + timeout
        |
        v
TtsAudio { mp3 bytes, word timings (ticks/10_000 -> ms), duration }
        |
        +--> write MP3 in workspace
        +--> build karaoke ASS (3-word lines, \kf sweep, escaped text)
        |
        v
duration_ms returned to the recipe
```

Dry-run verification returns a deterministic estimated duration and touches neither network nor files. Text and subtitle content are never logged.

## Timeline pipeline

```text
scenes array (maps or JSON string)
        |
        v
parse Scenes (deny unknown fields) -> validate caps/transitions
        |
        v
resolve every path with resolve_sandboxed (profile audio/ass may appear later in dry-run)
        |
        v
dry-run? -> validate + summary only
        |
        v
ensure_ffmpeg(tools_dir): managed -> system(PATH, probed) -> pinned lazy download
        |
        v
per scene: normalize 1080x1920@30 yuv420p + 48k stereo, stage ASS as sub_N.ass,
           explicit -map 0:v:0 -map 1:a:0 (or anullsrc), pad audio
        |
        v
2+ scenes: xfade (video) + acrossfade (audio), 0.25s overlap; non-last scenes padded
        |
        v
optional background music: loop + volume 0.20 + sidechain duck + amix
        |
        v
render to sibling .part.mp4 -> atomic rename into workspace output
```

Duration math: every scene keeps its original duration; non-last intermediate segments gain one 0.25 s pad and each transition consumes 0.25 s, so `sum(scene durations)` is the exact output duration. Offsets into scene `k` equal the sum of preceding original scene durations.

Every FFmpeg child is bounded by a timeout, killed on timeout, and serialized through a two-permit render gate. Temp directories and partial outputs are removed on failure.

## FFmpeg acquisition and integrity

`src-tauri/src/media/ffmpeg.rs` embeds a small manifest of immutable release artifacts (`ffmpeg-static` b6.1.1 gzip single-binary builds) with per-platform URL, version, license, and SHA-256. Installed copies live at:

```text
<app_data>/tools/ffmpeg/<version>/ffmpeg(.exe)
<app_data>/tools/ffmpeg/<version>/NOTICE.txt
```

Capability probe requires:

- Filters: `ass` (libass), `xfade`, `acrossfade`, `sidechaincompress`
- Encoders: `libx264`, `aac`

A download is verified against the embedded SHA-256 before bounded gzip decompression; a lock file prevents concurrent duplicate downloads; the staged binary is probed for capabilities before being moved into place. Verification failures fail closed. System FFmpeg is only considered from absolute `PATH` entries and must pass the same probe.

## Security boundaries

- Paths: `agent::workspace::resolve_sandboxed` for every input/output; absolute paths, `..`, and symlink escapes are structural errors. Output must carry the expected extension (`.mp3`/`.ass`/`.mp4`) and inputs cannot be overwritten.
- Processes: no shell; absolute binary path; native argument arrays; fixed filter strings; staged ASCII caption filenames; allowlisted transitions; validated numeric duration/offset values.
- Network: TTS is an explicit online egress (disclosed in the script guide and privacy docs); FFmpeg download is HTTPS with pinned SHA-256.
- Dry-run: no TTS call, no FFmpeg download/spawn, no file writes.
- Logs: metadata only (counts, voice, duration, scene count, sizes) — never utterance text, captions, or file contents.

## Deferred

- UI progress events for renders/downloads.
- `render_short`/SRT sugar surface.
- Chunked long-form TTS (v1 returns a clear error above 3,500 characters).
- Pre-provisioning FFmpeg on cloud runners.
