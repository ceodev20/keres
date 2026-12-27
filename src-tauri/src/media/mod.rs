//! Sandbox-agnostic media operations used by Script steps (ADR-099).
//!
//! Like `images` and `documents`, this module never decides which paths are
//! allowed: callers resolve workspace paths through `resolve_sandboxed`
//! first. FFmpeg is the only external process and is invoked privately
//! through `std::process::Command` with hardcoded arguments — Rhai never gets
//! shell or process access. FFmpeg itself is resolved from a managed,
//! SHA-256-verified lazy download (or an already-installed system binary),
//! never bundled in the installer.

pub mod ass;
pub mod ffmpeg;
pub mod process;
pub mod render;
pub mod tts;

use std::path::{Path, PathBuf};
use std::sync::Arc;
/// Longest single TTS utterance. The Edge endpoint caps one request near
/// ~4 KB; a clear error beats a silently truncated voiceover.
pub const MEDIA_MAX_TTS_CHARS: usize = 3_500;
/// Network synthesis ceiling (the crate also has its own idle timeout).
pub const MEDIA_TTS_TIMEOUT_SECS: u64 = 45;
/// Cap on one TTS turn's raw MP3 bytes.
pub const MEDIA_MAX_TTS_AUDIO_BYTES: usize = 8 * 1024 * 1024;
/// Cross-dissolve overlap between timeline scenes.
pub const MEDIA_XFADE_DURATION_SECS: f64 = 0.25;
/// Shared wall-clock overlap in milliseconds (derived once, exact integer).
pub const MEDIA_XFADE_MS: u64 = 250;
/// Scene-count and duration ceilings keep one script from monopolizing CPU
/// and disk through FFmpeg.
pub const MEDIA_MAX_SCENES: usize = 32;
pub const MEDIA_MAX_SCENE_DURATION_MS: u64 = 5 * 60 * 1000;
pub const MEDIA_MAX_TOTAL_DURATION_MS: u64 = 15 * 60 * 1000;
/// Per-process ceiling for one FFmpeg invocation. Segment/merge time scales
/// with duration; the runner adds a grace period for slower machines.
pub const MEDIA_FFMPEG_TIMEOUT_SECS: u64 = 120;
pub const MEDIA_FFMPEG_TIMEOUT_GRACE: u64 = 60;
/// Shared render gate: two FFMpeg pipelines at once, no more.
pub const MEDIA_MAX_CONCURRENT_RENDERS: usize = 2;
pub const MEDIA_RENDER_QUEUE_TIMEOUT_SECS: u64 = 10 * 60;
/// Downloaded FFmpeg archive/binary size sanity caps.
pub const MEDIA_MAX_FFMPEG_DOWNLOAD_BYTES: u64 = 160 * 1024 * 1024;
pub const MEDIA_MAX_FFMPEG_BINARY_BYTES: u64 = 256 * 1024 * 1024;

/// Runtime services the Script engine injects into media primitives.
///
/// `tools_dir` is the shared machine-level tools root (FFmpeg lives there);
/// `temp_dir` is the host temp root for per-render staging. Tests can inject a
/// fake TTS provider, a fixed FFmpeg path, and a fake process runner so no
/// network or external binary is required.
pub struct MediaRuntime {
    tools_dir: PathBuf,
    temp_dir: PathBuf,
    tts: Arc<dyn tts::TtsProvider>,
    ffmpeg: Option<PathBuf>,
    runner: Arc<dyn render::ProcessRunner>,
}

impl MediaRuntime {
    pub fn new(tools_dir: PathBuf, temp_dir: PathBuf) -> Self {
        Self {
            tools_dir,
            temp_dir,
            tts: Arc::new(tts::EdgeTtsProvider),
            ffmpeg: None,
            runner: Arc::new(render::SystemProcessRunner),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_tts(mut self, tts: Arc<dyn tts::TtsProvider>) -> Self {
        self.tts = tts;
        self
    }

    #[cfg(test)]
    pub(crate) fn with_ffmpeg(mut self, ffmpeg: PathBuf) -> Self {
        self.ffmpeg = Some(ffmpeg);
        self
    }

    #[cfg(test)]
    pub(crate) fn with_runner(mut self, runner: Arc<dyn render::ProcessRunner>) -> Self {
        self.runner = runner;
        self
    }

    /// Synthesizes `text` into an MP3 plus karaoke ASS inside the paths the
    /// caller already resolved. Returns the duration in milliseconds.
    pub fn generate_tts(
        &self,
        text: &str,
        voice: &str,
        mp3_path: &Path,
        ass_path: &Path,
    ) -> Result<u64, String> {
        tts::generate(self.tts.as_ref(), text, voice, mp3_path, ass_path)
    }

    /// Renders a validated timeline. Paths in `scenes`/`music`/`output` are
    /// already resolved inside the caller's workspace.
    pub fn render_timeline(
        &self,
        scenes: &[render::ResolvedScene],
        music: Option<&Path>,
        output: &Path,
    ) -> Result<(), String> {
        let ffmpeg = match self.ffmpeg.as_ref() {
            Some(path) => path.clone(),
            None => ffmpeg::ensure_ffmpeg(&self.tools_dir)?,
        };
        render::render_timeline(
            &ffmpeg,
            scenes,
            music,
            output,
            &self.temp_dir,
            self.runner.as_ref(),
        )
    }
}
