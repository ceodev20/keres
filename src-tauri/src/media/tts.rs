//! Text-to-speech and karaoke subtitle generation (ADR-099).
//!
//! The default provider is `kothok-edge-tts`, an online Microsoft Edge Read
//! Aloud client. Script text is sent to that service during real runs; it is
//! never sent during verification/dry-run. The `TtsProvider` trait keeps the
//! dependency swappable for a future local/offline provider.

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::sync::Once;
use std::time::Duration;

use crate::media::ass::{self, AssWord};
use crate::media::{MEDIA_MAX_TTS_AUDIO_BYTES, MEDIA_MAX_TTS_CHARS, MEDIA_TTS_TIMEOUT_SECS};

/// One word with timing from the TTS provider, in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsWord {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: String,
}

/// Synthesized audio plus word timings.
#[derive(Debug, Clone)]
pub struct TtsAudio {
    pub mp3: Vec<u8>,
    pub words: Vec<TtsWord>,
    pub duration_ms: u64,
}

/// Swappable speech backend. Synchronous so Rhai primitives stay simple;
/// implementations own any async threading they need.
pub trait TtsProvider: Send + Sync {
    fn synthesize(&self, text: &str, voice: &str) -> Result<TtsAudio, String>;
}

/// Validates and normalizes the utterance text.
pub fn validate_text(text: &str) -> Result<&str, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("tts_generate needs non-empty text".to_string());
    }
    if trimmed.chars().count() > MEDIA_MAX_TTS_CHARS {
        return Err(format!(
            "tts_generate text is too long ({} characters; limit {MEDIA_MAX_TTS_CHARS}). Split it into separate calls.",
            trimmed.chars().count()
        ));
    }
    Ok(trimmed)
}

/// Validates a full Edge voice short-name such as `en-US-AndrewNeural`.
pub fn validate_voice(voice: &str) -> Result<(), String> {
    if voice.chars().any(char::is_control) {
        return Err("tts_generate voice must be a single voice short-name".to_string());
    }
    let trimmed = voice.trim();
    if trimmed.is_empty() {
        return Err("tts_generate needs a voice name like en-US-AndrewNeural".to_string());
    }
    if trimmed.len() > 128 || trimmed.chars().any(char::is_whitespace) {
        return Err("tts_generate voice must be a single voice short-name".to_string());
    }
    let mut parts = trimmed.split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next().unwrap_or("");
    let name = parts.collect::<Vec<_>>().join("-");
    let language_ok =
        (2..=3).contains(&language.len()) && language.chars().all(|ch| ch.is_ascii_alphabetic());
    let region_ok =
        (2..=4).contains(&region.len()) && region.chars().all(|ch| ch.is_ascii_alphanumeric());
    let name_ok = !name.is_empty()
        && name.ends_with("Neural")
        && name.chars().all(|ch| ch.is_ascii_alphanumeric());
    if !(language_ok && region_ok && name_ok) {
        return Err(
            "tts_generate voice must look like en-US-AndrewNeural (language-region-NameNeural)"
                .to_string(),
        );
    }
    Ok(())
}

/// Derives the BCP-47 language tag from a validated voice short-name.
pub fn derive_lang(voice: &str) -> Result<String, String> {
    validate_voice(voice)?;
    let mut parts = voice.trim().split('-');
    let language = parts.next().unwrap_or("");
    let region = parts.next().unwrap_or("");
    Ok(format!("{language}-{region}"))
}

/// Deterministic duration estimate used only during verification/dry-run so a
/// recipe that threads `tts_generate`'s return value into a timeline can be
/// proven without touching the network.
pub fn estimate_duration_ms(text: &str) -> u64 {
    let words = text.split_whitespace().count() as u64;
    (words.saturating_mul(300)).saturating_add(350).max(800)
}

/// Synthesizes text and writes the MP3 plus karaoke ASS to the paths the
/// caller already resolved inside the workspace. Returns duration in ms.
pub fn generate(
    provider: &dyn TtsProvider,
    text: &str,
    voice: &str,
    mp3_path: &Path,
    ass_path: &Path,
) -> Result<u64, String> {
    let text = validate_text(text)?;
    validate_voice(voice)?;
    let audio = provider.synthesize(text, voice.trim())?;
    if audio.mp3.is_empty() {
        return Err("TTS returned no audio".to_string());
    }
    if audio.mp3.len() > MEDIA_MAX_TTS_AUDIO_BYTES {
        return Err(format!(
            "TTS audio exceeds the {} byte limit",
            MEDIA_MAX_TTS_AUDIO_BYTES
        ));
    }
    let words: Vec<AssWord> = audio
        .words
        .iter()
        .map(|word| AssWord {
            start_ms: word.start_ms,
            duration_ms: word.duration_ms,
            text: word.text.clone(),
        })
        .collect();
    let ass_text = ass::build_karaoke_ass(&words);
    fs::write(mp3_path, &audio.mp3)
        .map_err(|error| format!("unable to write TTS audio: {error}"))?;
    if let Err(error) = fs::write(ass_path, ass_text.as_bytes()) {
        let _ = fs::remove_file(mp3_path);
        return Err(format!("unable to write karaoke subtitles: {error}"));
    }
    let duration_ms = if audio.duration_ms > 0 {
        audio.duration_ms
    } else {
        let max_end = audio
            .words
            .iter()
            .map(|word| word.start_ms + word.duration_ms)
            .max()
            .unwrap_or(0);
        if max_end > 0 {
            max_end + 350
        } else {
            estimate_duration_ms(text)
        }
    };
    Ok(duration_ms)
}

/// `kothok-edge-tts` installs rustls's ring provider once before connecting.
fn ensure_tls() {
    static INIT: Once = Once::new();
    INIT.call_once(kothok_edge_tts::init_tls);
}

/// Online Microsoft Edge Read Aloud provider.
#[derive(Debug, Default, Clone, Copy)]
pub struct EdgeTtsProvider;

impl TtsProvider for EdgeTtsProvider {
    fn synthesize(&self, text: &str, voice: &str) -> Result<TtsAudio, String> {
        let text = validate_text(text)?.to_string();
        validate_voice(voice)?;
        let voice = voice.trim().to_string();
        let lang = derive_lang(&voice)?;
        ensure_tls();

        // The Script engine calls primitives synchronously and may itself run
        // inside a Tokio worker; a fresh OS thread with its own current-thread
        // runtime avoids nested-runtime panics and keeps the wait bounded.
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("keres-edge-tts".to_string())
            .spawn(move || {
                let result = synthesize_blocking(&text, &voice, &lang);
                let _ = sender.send(result);
            })
            .map_err(|error| format!("unable to start TTS worker: {error}"))?;

        match receiver.recv_timeout(Duration::from_secs(MEDIA_TTS_TIMEOUT_SECS)) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!(
                "TTS synthesis timed out after {MEDIA_TTS_TIMEOUT_SECS} seconds"
            )),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("TTS worker stopped unexpectedly".to_string())
            }
        }
    }
}

fn synthesize_blocking(text: &str, voice: &str, lang: &str) -> Result<TtsAudio, String> {
    use kothok_edge_tts::{EdgeTts, Engine};

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("unable to start TTS runtime: {error}"))?;
    let events = runtime.block_on(async {
        match tokio::time::timeout(
            Duration::from_secs(MEDIA_TTS_TIMEOUT_SECS),
            EdgeTts.synthesize(text, voice, "+0%", lang),
        )
        .await
        {
            Ok(Ok(events)) => Ok(events),
            Ok(Err(error)) => Err(format!("TTS synthesis failed: {error}")),
            Err(_) => Err(format!(
                "TTS synthesis timed out after {MEDIA_TTS_TIMEOUT_SECS} seconds"
            )),
        }
    })?;
    events_to_audio(events)
}

/// Converts Edge TTS events (100-nanosecond ticks) into MP3 bytes plus
/// millisecond word timing. Bounds audio bytes and word count.
pub(crate) fn events_to_audio(events: Vec<kothok_edge_tts::TtsEvent>) -> Result<TtsAudio, String> {
    use kothok_edge_tts::TtsEvent;

    let mut mp3: Vec<u8> = Vec::new();
    let mut words: Vec<TtsWord> = Vec::new();
    let mut max_end_ms: u64 = 0;

    for event in events {
        match event {
            TtsEvent::Audio(chunk) => {
                if mp3.len().saturating_add(chunk.len()) > MEDIA_MAX_TTS_AUDIO_BYTES {
                    return Err(format!(
                        "TTS audio exceeds the {} byte limit",
                        MEDIA_MAX_TTS_AUDIO_BYTES
                    ));
                }
                mp3.extend_from_slice(&chunk);
            }
            TtsEvent::WordBoundary {
                offset,
                duration,
                text,
            } => {
                let text = text.trim().to_string();
                if text.is_empty() || words.len() >= ass::MAX_ASS_WORDS {
                    continue;
                }
                let start_ms = offset / 10_000;
                let duration_ms = (duration / 10_000).max(30);
                max_end_ms = max_end_ms.max(start_ms.saturating_add(duration_ms));
                words.push(TtsWord {
                    start_ms,
                    duration_ms,
                    text,
                });
            }
            TtsEvent::TurnEnd => {}
        }
    }

    if mp3.is_empty() {
        return Err("TTS returned no audio".to_string());
    }
    words.sort_by_key(|word| word.start_ms);
    let duration_ms = if max_end_ms > 0 {
        max_end_ms.saturating_add(350)
    } else {
        // 48 kbps mono MP3: bytes * 8 / 48000 seconds.
        (mp3.len() as u64 / 6).saturating_add(350).max(800)
    };
    Ok(TtsAudio {
        mp3,
        words,
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kothok_edge_tts::TtsEvent;

    struct FakeProvider {
        audio: TtsAudio,
    }

    impl TtsProvider for FakeProvider {
        fn synthesize(&self, _text: &str, _voice: &str) -> Result<TtsAudio, String> {
            Ok(self.audio.clone())
        }
    }

    #[test]
    fn validates_voice_short_names() {
        for voice in [
            "en-US-AndrewNeural",
            "en-US-EmmaMultilingualNeural",
            "zh-CN-XiaoxiaoNeural",
            "fil-PH-AngeloNeural",
        ] {
            assert!(validate_voice(voice).is_ok(), "{voice}");
        }
        for voice in [
            "",
            "Andrew",
            "en-US-",
            "en-US-Andrew",
            "en-US-Andrew Neural",
            "en-US-AndrewNeural\n",
            "e-US-AndrewNeural",
        ] {
            assert!(validate_voice(voice).is_err(), "{voice}");
        }
    }

    #[test]
    fn derives_language_from_voice() {
        assert_eq!(derive_lang("en-US-AndrewNeural").unwrap(), "en-US");
        assert_eq!(derive_lang("zh-CN-XiaoxiaoNeural").unwrap(), "zh-CN");
        assert_eq!(derive_lang("fil-PH-AngeloNeural").unwrap(), "fil-PH");
    }

    #[test]
    fn validates_text_limits() {
        assert!(validate_text("  hello  ").unwrap() == "hello");
        assert!(validate_text("   ").is_err());
        let too_long = "a".repeat(MEDIA_MAX_TTS_CHARS + 1);
        assert!(validate_text(&too_long).is_err());
    }

    #[test]
    fn converts_boundary_ticks_to_milliseconds() {
        let events = vec![
            TtsEvent::Audio(vec![1, 2, 3]),
            TtsEvent::WordBoundary {
                offset: 5_000_000,
                duration: 2_000_000,
                text: " hello ".into(),
            },
            TtsEvent::WordBoundary {
                offset: 10_000_000,
                duration: 1_000_000,
                text: "world".into(),
            },
            TtsEvent::TurnEnd,
        ];
        let audio = events_to_audio(events).unwrap();
        assert_eq!(audio.mp3, vec![1, 2, 3]);
        assert_eq!(audio.words.len(), 2);
        assert_eq!(audio.words[0].start_ms, 500);
        assert_eq!(audio.words[0].duration_ms, 200);
        assert_eq!(audio.words[0].text, "hello");
        assert_eq!(audio.words[1].start_ms, 1_000);
        assert_eq!(audio.duration_ms, 1_000 + 100 + 350);
        assert!(events_to_audio(vec![TtsEvent::TurnEnd]).is_err());
    }

    #[test]
    fn generate_writes_mp3_and_karaoke_ass() {
        let dir = tempfile::tempdir().unwrap();
        let mp3 = dir.path().join("voice.mp3");
        let ass = dir.path().join("voice.ass");
        let provider = FakeProvider {
            audio: TtsAudio {
                mp3: vec![9, 8, 7],
                words: vec![
                    TtsWord {
                        start_ms: 0,
                        duration_ms: 300,
                        text: "Stop".into(),
                    },
                    TtsWord {
                        start_ms: 300,
                        duration_ms: 300,
                        text: "paying".into(),
                    },
                ],
                duration_ms: 950,
            },
        };
        let ms = generate(&provider, "Stop paying", "en-US-AndrewNeural", &mp3, &ass).unwrap();
        assert_eq!(ms, 950);
        assert_eq!(fs::read(&mp3).unwrap(), vec![9, 8, 7]);
        let subtitles = fs::read_to_string(&ass).unwrap();
        assert!(subtitles.contains("{\\kf30}STOP {\\kf30}PAYING"));
    }

    #[test]
    #[ignore = "contacts the online Edge TTS service; run manually with --ignored"]
    fn live_edge_tts_smoke() {
        let audio = EdgeTtsProvider
            .synthesize("Keres media smoke test.", "en-US-AndrewNeural")
            .unwrap();
        assert!(!audio.mp3.is_empty());
        assert!(audio.duration_ms > 500, "{}", audio.duration_ms);
        assert!(!audio.words.is_empty());
    }

    #[test]
    fn duration_estimate_is_deterministic() {
        assert_eq!(estimate_duration_ms("hello"), 800);
        assert_eq!(estimate_duration_ms("hello world"), 950);
        assert_eq!(estimate_duration_ms("one two three"), 1_250);
        assert!(estimate_duration_ms("") >= 800);
    }
}
