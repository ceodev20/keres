//! Timeline rendering for the `render_timeline` Rhai primitive.
//!
//! All paths arrive already resolved inside the caller's workspace. The only
//! FFmpeg input that enters a filter graph is the generated ASS filename
//! (staged as a safe ASCII name in a per-run temp directory); every other path
//! is passed as a native process argument. FFmpeg invocations are bounded,
//! serialized by a small shared gate, and cleaned up on failure.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::media::process;
use crate::media::{
    MEDIA_FFMPEG_TIMEOUT_GRACE, MEDIA_FFMPEG_TIMEOUT_SECS, MEDIA_MAX_CONCURRENT_RENDERS,
    MEDIA_MAX_SCENES, MEDIA_MAX_SCENE_DURATION_MS, MEDIA_MAX_TOTAL_DURATION_MS,
    MEDIA_RENDER_QUEUE_TIMEOUT_SECS, MEDIA_XFADE_DURATION_SECS, MEDIA_XFADE_MS,
};

pub const OUTPUT_WIDTH: u32 = 1080;
pub const OUTPUT_HEIGHT: u32 = 1920;
pub const OUTPUT_FPS: u32 = 30;
pub const OUTPUT_SAMPLE_RATE: u32 = 48_000;

/// One scene in the Rhai `scenes` array. Unknown fields are rejected so a
/// misspelled key (`clip` instead of `clip_path`) fails with a precise error
/// instead of silently rendering the wrong thing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneSpec {
    pub clip_path: String,
    #[serde(default)]
    pub audio_path: Option<String>,
    #[serde(default)]
    pub ass_path: Option<String>,
    pub duration_ms: u64,
    #[serde(default = "default_transition")]
    pub transition: String,
}

fn default_transition() -> String {
    "fade".to_string()
}

/// A scene whose paths have already been resolved/validated by the caller.
#[derive(Debug, Clone)]
pub struct ResolvedScene {
    pub clip: PathBuf,
    pub audio: Option<PathBuf>,
    pub ass: Option<PathBuf>,
    pub duration_ms: u64,
    pub transition: String,
}

/// Injectable process runner (real FFmpeg in production, recording fake in
/// tests).
pub trait ProcessRunner: Send + Sync {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        timeout: Duration,
    ) -> Result<(), String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run(
        &self,
        program: &Path,
        args: &[String],
        cwd: &Path,
        timeout: Duration,
    ) -> Result<(), String> {
        process::run_status(program, args, Some(cwd), timeout)
    }
}

/// Parses `scenes` from either a Rhai array/map (converted to JSON) or a JSON
/// string, then validates the schema and bounds.
pub fn parse_scenes(value: &serde_json::Value) -> Result<Vec<SceneSpec>, String> {
    let parsed = match value {
        serde_json::Value::String(raw) => serde_json::from_str::<serde_json::Value>(raw)
            .map_err(|error| format!("invalid scenes JSON: {error}"))?,
        other => other.clone(),
    };
    let scenes: Vec<SceneSpec> =
        serde_json::from_value(parsed).map_err(|error| format!("invalid scenes: {error}"))?;
    validate_scene_specs(&scenes)?;
    Ok(scenes)
}

/// Validates scene count, paths, durations, and transitions.
pub fn validate_scene_specs(scenes: &[SceneSpec]) -> Result<(), String> {
    if scenes.is_empty() {
        return Err("render_timeline needs at least one scene".to_string());
    }
    if scenes.len() > MEDIA_MAX_SCENES {
        return Err(format!(
            "render_timeline supports at most {MEDIA_MAX_SCENES} scenes"
        ));
    }
    let mut total = 0u64;
    for (index, scene) in scenes.iter().enumerate() {
        let number = index + 1;
        if scene.clip_path.trim().is_empty() {
            return Err(format!("scene {number} needs a clip_path"));
        }
        if scene.duration_ms == 0 {
            return Err(format!(
                "scene {number} duration_ms must be greater than zero"
            ));
        }
        if scene.duration_ms > MEDIA_MAX_SCENE_DURATION_MS {
            return Err(format!(
                "scene {number} duration_ms exceeds the {} ms limit",
                MEDIA_MAX_SCENE_DURATION_MS
            ));
        }
        normalize_transition(&scene.transition)?;
        total = total
            .checked_add(scene.duration_ms)
            .ok_or_else(|| "timeline duration overflows".to_string())?;
        if total > MEDIA_MAX_TOTAL_DURATION_MS {
            return Err(format!(
                "timeline exceeds the {} ms total duration limit",
                MEDIA_MAX_TOTAL_DURATION_MS
            ));
        }
    }
    Ok(())
}

/// Maps a scene transition to a safe FFmpeg xfade filter name. Empty defaults
/// to `fade`; unknown names are rejected (no arbitrary filter input).
pub fn normalize_transition(raw: &str) -> Result<&'static str, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("fade");
    }
    match trimmed {
        "fade" => Ok("fade"),
        "wipeleft" => Ok("wipeleft"),
        "wiperight" => Ok("wiperight"),
        "wipeup" => Ok("wipeup"),
        "wipedown" => Ok("wipedown"),
        "slideleft" => Ok("slideleft"),
        "slideright" => Ok("slideright"),
        "smoothleft" => Ok("smoothleft"),
        "smoothright" => Ok("smoothright"),
        "circleopen" => Ok("circleopen"),
        "dissolve" => Ok("dissolve"),
        _ => Err(format!(
            "unsupported transition '{trimmed}' (use fade, wipeleft, wiperight, wipeup, wipedown, slideleft, slideright, smoothleft, smoothright, circleopen, or dissolve)"
        )),
    }
}

/// Total output duration in milliseconds (sum of the original scene
/// durations; the crossfade overlap is paid from the per-scene padding).
pub fn total_duration_ms(scenes: &[ResolvedScene]) -> u64 {
    scenes.iter().map(|scene| scene.duration_ms).sum()
}

/// Per-scene duration used for the intermediate render. Every scene except the
/// last gets one crossfade overlap of padding so narration is never clipped.
pub fn padded_duration_ms(scenes: &[ResolvedScene], index: usize) -> u64 {
    let base = scenes[index].duration_ms;
    if index + 1 < scenes.len() {
        base.saturating_add(MEDIA_XFADE_MS)
    } else {
        base
    }
}

/// Offsets (ms) for each `xfade` transition into scene 1..N. With padding on
/// every non-last segment, the offset into scene k is exactly the sum of the
/// original durations of scenes 0..k.
pub fn xfade_offsets_ms(scenes: &[ResolvedScene]) -> Vec<u64> {
    let mut offsets = Vec::new();
    let mut cumulative = 0u64;
    for (index, scene) in scenes.iter().enumerate() {
        if index > 0 {
            offsets.push(cumulative);
        }
        cumulative = cumulative.saturating_add(scene.duration_ms);
    }
    offsets
}

fn path_argument(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_string)
        .ok_or_else(|| format!("path is not valid UTF-8: {}", path.display()))
}

fn seconds(milliseconds: u64) -> String {
    format!("{:.3}", milliseconds as f64 / 1000.0)
}

fn ffmpeg_timeout(duration_ms: u64) -> Duration {
    Duration::from_secs(
        MEDIA_FFMPEG_TIMEOUT_SECS
            .saturating_add(MEDIA_FFMPEG_TIMEOUT_GRACE)
            .saturating_add(duration_ms / 1000),
    )
}

/// Builds the per-scene FFmpeg arguments. `sub_{index}.ass` lives in the
/// process cwd (the per-run temp directory) when `scene.ass` is present.
pub fn segment_args(
    scene: &ResolvedScene,
    index: usize,
    duration_ms: u64,
    output_name: &str,
) -> Result<Vec<String>, String> {
    let clip = path_argument(&scene.clip)?;
    let mut args = vec![
        "-y".to_string(),
        "-stream_loop".to_string(),
        "-1".to_string(),
        "-i".to_string(),
        clip,
    ];
    match scene.audio.as_ref() {
        Some(audio) => {
            args.push("-i".to_string());
            args.push(path_argument(audio)?);
        }
        None => {
            args.push("-f".to_string());
            args.push("lavfi".to_string());
            args.push("-i".to_string());
            args.push(format!("anullsrc=r={OUTPUT_SAMPLE_RATE}:cl=stereo"));
        }
    }
    let mut video_filter = format!(
        "scale={OUTPUT_WIDTH}:{OUTPUT_HEIGHT}:force_original_aspect_ratio=increase,crop={OUTPUT_WIDTH}:{OUTPUT_HEIGHT},fps={OUTPUT_FPS},format=yuv420p,setsar=1,settb=AVTB"
    );
    if scene.ass.is_some() {
        video_filter.push_str(&format!(",ass=filename=sub_{index}.ass"));
    }
    args.extend([
        "-t".to_string(),
        seconds(duration_ms),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        "1:a:0".to_string(),
        "-vf".to_string(),
        video_filter,
        "-af".to_string(),
        "apad,aresample=48000:async=1:first_pts=0".to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "fast".to_string(),
        "-crf".to_string(),
        "22".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-ar".to_string(),
        OUTPUT_SAMPLE_RATE.to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        output_name.to_string(),
    ]);
    Ok(args)
}

/// Builds the `xfade` + `acrossfade` merge arguments for two or more
/// normalized segments. No user path enters the filter graph.
pub fn merge_args(
    scenes: &[ResolvedScene],
    segment_names: &[String],
    output_name: &str,
) -> Result<Vec<String>, String> {
    if segment_names.len() < 2 {
        return Err("merge_args requires at least two segments".to_string());
    }
    let offsets = xfade_offsets_ms(scenes);
    let mut args = vec!["-y".to_string()];
    for name in segment_names {
        args.push("-i".to_string());
        args.push(name.clone());
    }

    let mut filters = Vec::new();
    let mut previous_video = "[0:v]".to_string();
    let mut previous_audio = "[0:a]".to_string();
    for (index, scene) in scenes.iter().enumerate().skip(1) {
        let transition = normalize_transition(&scene.transition)?;
        let final_output = index + 1 == segment_names.len();
        let video_label = if final_output {
            "[vout]".to_string()
        } else {
            format!("[v{index}]")
        };
        let audio_label = if final_output {
            "[aout]".to_string()
        } else {
            format!("[a{index}]")
        };
        let offset = offsets.get(index - 1).copied().unwrap_or(0) as f64 / 1000.0;
        filters.push(format!(
            "{previous_video}[{index}:v]xfade=transition={transition}:duration={MEDIA_XFADE_DURATION_SECS:.2}:offset={offset:.3}{video_label}"
        ));
        filters.push(format!(
            "{previous_audio}[{index}:a]acrossfade=d={MEDIA_XFADE_DURATION_SECS:.2}:c1=tri:c2=tri{audio_label}"
        ));
        previous_video = video_label;
        previous_audio = audio_label;
    }

    args.extend([
        "-filter_complex".to_string(),
        filters.join(";"),
        "-map".to_string(),
        "[vout]".to_string(),
        "-map".to_string(),
        "[aout]".to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "fast".to_string(),
        "-crf".to_string(),
        "22".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-ar".to_string(),
        OUTPUT_SAMPLE_RATE.to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-t".to_string(),
        seconds(total_duration_ms(scenes)),
        "-movflags".to_string(),
        "+faststart".to_string(),
        output_name.to_string(),
    ]);
    Ok(args)
}

/// Builds the background-music mix arguments. The music path is a native
/// input argument; the filter graph only uses `[0:a]` / `[1:a]` labels.
pub fn music_args(
    merged_name: &str,
    music: &Path,
    scenes: &[ResolvedScene],
    output: &Path,
) -> Result<Vec<String>, String> {
    const DUCK_FILTER: &str = "[1:a]volume=0.20[bg];[bg][0:a]sidechaincompress=threshold=0.03:ratio=6:attack=50:release=300[ducked];[0:a][ducked]amix=inputs=2:duration=first:dropout_transition=0[afinal]";
    Ok(vec![
        "-y".to_string(),
        "-i".to_string(),
        merged_name.to_string(),
        "-stream_loop".to_string(),
        "-1".to_string(),
        "-i".to_string(),
        path_argument(music)?,
        "-filter_complex".to_string(),
        DUCK_FILTER.to_string(),
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        "[afinal]".to_string(),
        "-c:v".to_string(),
        "copy".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-ar".to_string(),
        OUTPUT_SAMPLE_RATE.to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-t".to_string(),
        seconds(total_duration_ms(scenes)),
        "-movflags".to_string(),
        "+faststart".to_string(),
        path_argument(output)?,
    ])
}

struct RenderGate {
    active: Mutex<usize>,
    available: Condvar,
}

static RENDER_GATE: OnceLock<RenderGate> = OnceLock::new();

struct RenderPermit {
    gate: &'static RenderGate,
}

impl Drop for RenderPermit {
    fn drop(&mut self) {
        if let Ok(mut active) = self.gate.active.lock() {
            *active = active.saturating_sub(1);
            self.gate.available.notify_one();
        }
    }
}

fn acquire_render_permit() -> Result<RenderPermit, String> {
    let gate = RENDER_GATE.get_or_init(|| RenderGate {
        active: Mutex::new(0),
        available: Condvar::new(),
    });
    let deadline = Instant::now() + Duration::from_secs(MEDIA_RENDER_QUEUE_TIMEOUT_SECS);
    let mut active = gate
        .active
        .lock()
        .map_err(|_| "render gate is unavailable".to_string())?;
    loop {
        if *active < MEDIA_MAX_CONCURRENT_RENDERS {
            *active += 1;
            return Ok(RenderPermit { gate });
        }
        let now = Instant::now();
        if now >= deadline {
            return Err("another media render is still running; try again shortly".to_string());
        }
        let (guard, timeout) = gate
            .available
            .wait_timeout(active, deadline.saturating_duration_since(now))
            .map_err(|_| "render gate is unavailable".to_string())?;
        active = guard;
        if timeout.timed_out() && *active >= MEDIA_MAX_CONCURRENT_RENDERS {
            return Err("another media render is still running; try again shortly".to_string());
        }
    }
}

struct TempOutput {
    path: PathBuf,
    armed: bool,
}

impl TempOutput {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempOutput {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn random_suffix() -> String {
    format!("{:016x}", rand::random::<u64>())
}

/// Renders a validated timeline to `output`. All paths are expected to be
/// resolved inside the caller's workspace; this function additionally checks
/// that every input is an existing file and that `output` ends in `.mp4`.
pub fn render_timeline(
    ffmpeg: &Path,
    scenes: &[ResolvedScene],
    music: Option<&Path>,
    output: &Path,
    temp_root: &Path,
    runner: &dyn ProcessRunner,
) -> Result<(), String> {
    if scenes.is_empty() {
        return Err("render_timeline needs at least one scene".to_string());
    }
    if scenes.len() > MEDIA_MAX_SCENES {
        return Err(format!(
            "render_timeline supports at most {MEDIA_MAX_SCENES} scenes"
        ));
    }
    let total = total_duration_ms(scenes);
    if total == 0 || total > MEDIA_MAX_TOTAL_DURATION_MS {
        return Err("timeline duration is outside the allowed range".to_string());
    }
    let extension = output
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    if extension.as_deref() != Some("mp4") {
        return Err("render_timeline output must end in .mp4".to_string());
    }
    for (index, scene) in scenes.iter().enumerate() {
        if scene.duration_ms == 0 || scene.duration_ms > MEDIA_MAX_SCENE_DURATION_MS {
            return Err(format!(
                "scene {} duration is outside the allowed range",
                index + 1
            ));
        }
        normalize_transition(&scene.transition)?;
        if !scene.clip.is_file() {
            return Err(format!(
                "scene {} clip does not exist or is not a file",
                index + 1
            ));
        }
        if let Some(audio) = &scene.audio {
            if !audio.is_file() {
                return Err(format!(
                    "scene {} audio does not exist or is not a file",
                    index + 1
                ));
            }
        }
        if let Some(ass) = &scene.ass {
            if !ass.is_file() {
                return Err(format!(
                    "scene {} captions file does not exist or is not a file",
                    index + 1
                ));
            }
        }
    }
    if let Some(music) = music {
        if !music.is_file() {
            return Err("background music does not exist or is not a file".to_string());
        }
    }
    let output_parent = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| "render output has no parent folder".to_string())?;
    fs::create_dir_all(output_parent)
        .map_err(|error| format!("unable to create output folder: {error}"))?;
    let output_name = output
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "render output name is not valid UTF-8".to_string())?;
    let temp_output_path =
        output_parent.join(format!(".{output_name}.{}.part.mp4", random_suffix()));
    let mut temp_output = TempOutput::new(temp_output_path);

    let _permit = acquire_render_permit()?;
    fs::create_dir_all(temp_root)
        .map_err(|error| format!("unable to prepare media temp folder: {error}"))?;
    let temp_dir = tempfile::Builder::new()
        .prefix("keres-render-")
        .tempdir_in(temp_root)
        .map_err(|error| format!("unable to create render temp folder: {error}"))?;
    let temp_path = temp_dir.path();

    for (index, scene) in scenes.iter().enumerate() {
        if let Some(ass) = &scene.ass {
            let staged = temp_path.join(format!("sub_{index}.ass"));
            fs::copy(ass, &staged).map_err(|error| format!("unable to stage captions: {error}"))?;
        }
    }

    let mut segment_names = Vec::with_capacity(scenes.len());
    for (index, scene) in scenes.iter().enumerate() {
        let duration_ms = padded_duration_ms(scenes, index);
        let output_name = format!("seg_{index}.mp4");
        let args = segment_args(scene, index, duration_ms, &output_name)?;
        runner
            .run(ffmpeg, &args, temp_path, ffmpeg_timeout(duration_ms))
            .map_err(|error| format!("FFmpeg failed on scene {}: {error}", index + 1))?;
        segment_names.push(output_name);
    }

    let merged_name = if scenes.len() == 1 {
        segment_names[0].clone()
    } else {
        let name = "merged.mp4".to_string();
        let args = merge_args(scenes, &segment_names, &name)?;
        runner
            .run(ffmpeg, &args, temp_path, ffmpeg_timeout(total))
            .map_err(|error| format!("FFmpeg timeline merge failed: {error}"))?;
        name
    };

    if let Some(music) = music {
        let args = music_args(&merged_name, music, scenes, temp_output.path())?;
        runner
            .run(ffmpeg, &args, temp_path, ffmpeg_timeout(total))
            .map_err(|error| format!("FFmpeg background music mix failed: {error}"))?;
    } else {
        fs::copy(temp_path.join(&merged_name), temp_output.path())
            .map_err(|error| format!("unable to prepare rendered output: {error}"))?;
    }

    match fs::rename(temp_output.path(), output) {
        Ok(()) => {}
        Err(_) if output.exists() => {
            fs::remove_file(output)
                .map_err(|error| format!("unable to replace existing output: {error}"))?;
            fs::rename(temp_output.path(), output)
                .map_err(|error| format!("unable to move rendered output into place: {error}"))?;
        }
        Err(error) => {
            return Err(format!(
                "unable to move rendered output into place: {error}"
            ));
        }
    }
    temp_output.disarm();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeRunner {
        calls: Mutex<Vec<(Vec<String>, PathBuf)>>,
        fail_on: Option<usize>,
    }

    impl ProcessRunner for FakeRunner {
        fn run(
            &self,
            _program: &Path,
            args: &[String],
            cwd: &Path,
            _timeout: Duration,
        ) -> Result<(), String> {
            let mut calls = self.calls.lock().unwrap();
            let index = calls.len();
            calls.push((args.to_vec(), cwd.to_path_buf()));
            if self.fail_on == Some(index) {
                return Err("simulated ffmpeg failure".to_string());
            }
            // The output path is always the last argument. Write a byte so the
            // orchestration can copy/move successfully.
            if let Some(output) = args.last() {
                let path = if Path::new(output).is_absolute() {
                    PathBuf::from(output)
                } else {
                    cwd.join(output)
                };
                let _ = fs::write(path, b"fake");
            }
            Ok(())
        }
    }

    fn scene(clip: PathBuf, duration_ms: u64, transition: &str) -> ResolvedScene {
        ResolvedScene {
            clip,
            audio: None,
            ass: None,
            duration_ms,
            transition: transition.to_string(),
        }
    }

    fn dummy_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, b"x").unwrap();
        path
    }

    #[test]
    fn parses_valid_scenes_and_rejects_unknown_fields() {
        let value = serde_json::json!([
            {"clip_path": "a.mp4", "duration_ms": 1000},
            {"clip_path": "b.mp4", "audio_path": "b.mp3", "ass_path": "b.ass", "duration_ms": 2000, "transition": "wipeleft"}
        ]);
        let scenes = parse_scenes(&value).unwrap();
        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[0].transition, "fade");
        assert_eq!(scenes[1].transition, "wipeleft");

        let typo = serde_json::json!([{"clip": "a.mp4", "duration_ms": 1000}]);
        let error = parse_scenes(&typo).unwrap_err();
        assert!(error.contains("unknown field"), "{error}");

        let string_form = serde_json::json!(r#"[{"clip_path":"a.mp4","duration_ms":1000}]"#);
        assert_eq!(parse_scenes(&string_form).unwrap().len(), 1);
    }

    #[test]
    fn validates_durations_and_transitions() {
        let good = ResolvedScene {
            clip: PathBuf::from("a.mp4"),
            audio: None,
            ass: None,
            duration_ms: 1_000,
            transition: "fade".into(),
        };
        assert!(normalize_transition("").unwrap() == "fade");
        assert_eq!(normalize_transition("wipeleft").unwrap(), "wipeleft");
        assert!(normalize_transition("fade;rm").is_err());

        let specs = vec![SceneSpec {
            clip_path: "a.mp4".into(),
            audio_path: None,
            ass_path: None,
            duration_ms: 0,
            transition: "fade".into(),
        }];
        assert!(validate_scene_specs(&specs).is_err());

        let too_many = vec![SceneSpec {
            clip_path: "a.mp4".into(),
            audio_path: None,
            ass_path: None,
            duration_ms: 1,
            transition: "bogus".into(),
        }];
        assert!(validate_scene_specs(&too_many).is_err());
        assert!(total_duration_ms(&[good]) == 1_000);
    }

    #[test]
    fn offsets_and_padding_keep_total_duration_exact() {
        let scenes = vec![
            scene(PathBuf::from("a.mp4"), 1_000, "fade"),
            scene(PathBuf::from("b.mp4"), 2_000, "fade"),
            scene(PathBuf::from("c.mp4"), 1_500, "fade"),
        ];
        assert_eq!(xfade_offsets_ms(&scenes), vec![1_000, 3_000]);
        assert_eq!(padded_duration_ms(&scenes, 0), 1_250);
        assert_eq!(padded_duration_ms(&scenes, 1), 2_250);
        assert_eq!(padded_duration_ms(&scenes, 2), 1_500);
        assert_eq!(total_duration_ms(&scenes), 4_500);
        // sum(padded) - 2 * overlap == total
        assert_eq!(1_250 + 2_250 + 1_500 - 2 * MEDIA_XFADE_MS, 4_500);
    }

    #[test]
    fn segment_args_map_video_and_voiceover_explicitly() {
        let scene = ResolvedScene {
            clip: PathBuf::from("/workspace/clip one.mp4"),
            audio: Some(PathBuf::from("/workspace/voice.mp3")),
            ass: Some(PathBuf::from("/workspace/sub title.ass")),
            duration_ms: 2_000,
            transition: "fade".into(),
        };
        let args = segment_args(&scene, 0, 2_250, "seg_0.mp4").unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-map 0:v:0 -map 1:a:0"), "{joined}");
        assert!(joined.contains("-i /workspace/voice.mp3"), "{joined}");
        assert!(joined.contains("-t 2.250"), "{joined}");
        assert!(joined.contains("ass=filename=sub_0.ass"), "{joined}");
        // No user path interpolated into the filter string.
        assert!(!args
            .iter()
            .any(|arg| arg.contains("ass=filename=sub_0.ass") && arg.contains("/workspace")));

        let silent = ResolvedScene {
            clip: PathBuf::from("/workspace/clip.mp4"),
            audio: None,
            ass: None,
            duration_ms: 1_000,
            transition: "fade".into(),
        };
        let args = segment_args(&silent, 0, 1_000, "seg_0.mp4").unwrap();
        assert!(args.join(" ").contains("anullsrc=r=48000:cl=stereo"));
    }

    #[test]
    fn merge_args_chain_transitions_without_user_paths() {
        let scenes = vec![
            scene(PathBuf::from("/workspace/a.mp4"), 1_000, "fade"),
            scene(PathBuf::from("/workspace/b.mp4"), 2_000, "wipeleft"),
            scene(PathBuf::from("/workspace/c.mp4"), 1_500, "fade"),
        ];
        let names = vec!["seg_0.mp4".into(), "seg_1.mp4".into(), "seg_2.mp4".into()];
        let args = merge_args(&scenes, &names, "merged.mp4").unwrap();
        let filter_index = args
            .iter()
            .position(|arg| arg == "-filter_complex")
            .unwrap();
        let filter = &args[filter_index + 1];
        assert!(
            filter.contains("[0:v][1:v]xfade=transition=wipeleft:duration=0.25:offset=1.000"),
            "{filter}"
        );
        assert!(
            filter.contains("[v1][2:v]xfade=transition=fade:duration=0.25:offset=3.000[vout]"),
            "{filter}"
        );
        assert!(
            filter.contains("[0:a][1:a]acrossfade=d=0.25:c1=tri:c2=tri[a1]"),
            "{filter}"
        );
        assert!(
            filter.contains("[a1][2:a]acrossfade=d=0.25:c1=tri:c2=tri[aout]"),
            "{filter}"
        );
        assert!(!filter.contains("/workspace"), "{filter}");
        assert!(args.join(" ").contains("-t 4.500"));
    }

    #[test]
    fn music_args_duck_background_and_keep_music_as_native_input() {
        let scenes = vec![scene(PathBuf::from("/workspace/a.mp4"), 1_000, "fade")];
        let args = music_args(
            "merged.mp4",
            Path::new("/workspace/music track.mp3"),
            &scenes,
            Path::new("/workspace/out.mp4"),
        )
        .unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-i merged.mp4 -stream_loop -1 -i /workspace/music track.mp3"));
        assert!(joined.contains("sidechaincompress"));
        assert!(args.iter().any(|arg| arg.contains("[1:a]volume=0.20")));
        assert!(args.iter().all(|arg| !arg.contains("/workspace")
            || arg.ends_with("music track.mp3")
            || arg.ends_with("out.mp4")));
    }

    #[test]
    fn renders_multi_scene_timeline_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        let temp = dir.path().join("temp");
        fs::create_dir_all(&workspace).unwrap();
        let clip_a = dummy_file(&workspace, "a.mp4");
        let clip_b = dummy_file(&workspace, "b.mp4");
        let ass = dummy_file(&workspace, "b.ass");
        let scenes = vec![
            scene(clip_a, 1_000, "fade"),
            ResolvedScene {
                clip: clip_b,
                audio: None,
                ass: Some(ass),
                duration_ms: 2_000,
                transition: "wipeleft".into(),
            },
        ];
        let runner = FakeRunner::default();
        let output = workspace.join("out.mp4");
        render_timeline(Path::new("ffmpeg"), &scenes, None, &output, &temp, &runner).unwrap();
        assert_eq!(fs::read(&output).unwrap(), b"fake");
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 3, "2 segments + 1 merge");
        assert_eq!(calls[0].0.last().unwrap(), "seg_0.mp4");
        assert_eq!(calls[1].0.last().unwrap(), "seg_1.mp4");
        assert_eq!(calls[2].0.last().unwrap(), "merged.mp4");
        // Captions reach FFmpeg as a staged ASCII name, never as a user path.
        assert!(calls[1]
            .0
            .iter()
            .any(|arg| arg.contains("ass=filename=sub_1.ass")));
        drop(calls);
        // No leftover part file in the workspace.
        let leftovers: Vec<_> = fs::read_dir(&workspace)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".part.mp4"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    #[ignore = "downloads real FFmpeg and renders media; run manually with --ignored"]
    fn live_end_to_end_render_with_managed_ffmpeg() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        let tools = dir.path().join("tools");
        let temp = dir.path().join("temp");
        fs::create_dir_all(&workspace).unwrap();
        let ffmpeg = crate::media::ffmpeg::ensure_ffmpeg(&tools).unwrap();

        let clip_a = workspace.join("a.mp4");
        let clip_b = workspace.join("b.mp4");
        let audio = workspace.join("voice.m4a");
        let make_clip = |output: &Path, color: &str| {
            let args: Vec<String> = vec![
                "-y",
                "-f",
                "lavfi",
                "-i",
                &format!("color=c={color}:s=320x240:d=1:r=30"),
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                output.to_str().unwrap(),
            ]
            .into_iter()
            .map(str::to_string)
            .collect();
            process::run_status(&ffmpeg, &args, Some(&workspace), Duration::from_secs(60)).unwrap();
        };
        make_clip(&clip_a, "black");
        make_clip(&clip_b, "blue");
        let audio_args: Vec<String> = vec![
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:a",
            "aac",
            audio.to_str().unwrap(),
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        process::run_status(
            &ffmpeg,
            &audio_args,
            Some(&workspace),
            Duration::from_secs(60),
        )
        .unwrap();
        let ass = workspace.join("subs.ass");
        fs::write(
            &ass,
            crate::media::ass::build_karaoke_ass(&[crate::media::ass::AssWord {
                start_ms: 0,
                duration_ms: 500,
                text: "LIVE".into(),
            }]),
        )
        .unwrap();

        let scenes = vec![
            ResolvedScene {
                clip: clip_a,
                audio: Some(audio.clone()),
                ass: Some(ass.clone()),
                duration_ms: 900,
                transition: "fade".into(),
            },
            ResolvedScene {
                clip: clip_b,
                audio: Some(audio),
                ass: Some(ass),
                duration_ms: 900,
                transition: "wipeleft".into(),
            },
        ];
        let output = workspace.join("out.mp4");
        render_timeline(&ffmpeg, &scenes, None, &output, &temp, &SystemProcessRunner).unwrap();
        assert!(output.is_file());
        assert!(fs::metadata(&output).unwrap().len() > 10_000);
        let verify_args: Vec<String> = vec![
            "-v".into(),
            "error".into(),
            "-i".into(),
            output.to_str().unwrap().to_string(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ];
        let checked =
            process::run_capture(&ffmpeg, &verify_args, None, Duration::from_secs(60)).unwrap();
        assert!(checked.success, "{}", checked.stderr);
    }

    #[test]
    fn failed_render_leaves_no_partial_output() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().join("workspace");
        let temp = dir.path().join("temp");
        fs::create_dir_all(&workspace).unwrap();
        let clip = dummy_file(&workspace, "a.mp4");
        let scenes = vec![scene(clip, 1_000, "fade")];
        let runner = FakeRunner {
            fail_on: Some(0),
            ..Default::default()
        };
        let output = workspace.join("out.mp4");
        let error = render_timeline(Path::new("ffmpeg"), &scenes, None, &output, &temp, &runner)
            .unwrap_err();
        assert!(error.contains("simulated ffmpeg failure"), "{error}");
        assert!(!output.exists());
        let leftovers: Vec<_> = fs::read_dir(&workspace)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".part.mp4"))
            .collect();
        assert!(leftovers.is_empty());
    }
}
