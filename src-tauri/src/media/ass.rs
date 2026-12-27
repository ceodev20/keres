//! ASS subtitle generation for TTS karaoke captions.
//!
//! Pure timing/formatting code: no filesystem or network access. Words are
//! grouped into three-word lines and each word gets an exact centisecond
//! `\kf` sweep tag so narration highlights in sync.

/// One timed word from the TTS engine, in milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssWord {
    pub start_ms: u64,
    pub duration_ms: u64,
    pub text: String,
}

/// Upper bound on words rendered into one ASS file. The input text is already
/// capped (~3500 chars), so this is purely defensive.
pub const MAX_ASS_WORDS: usize = 1_000;
/// Tail hold after the last spoken word.
pub const ASS_END_HOLD_MS: u64 = 80;

/// Formats milliseconds as an ASS timestamp: `H:MM:SS.cc`.
pub fn format_ass_time(ms: u64) -> String {
    let total_cs = ms / 10;
    let cs = total_cs % 100;
    let total_s = total_cs / 100;
    let s = total_s % 60;
    let total_m = total_s / 60;
    let m = total_m % 60;
    let h = total_m / 60;
    format!("{h}:{m:02}:{s:02}.{cs:02}")
}

/// Makes a word safe for ASS event text: override tags are braces/backslashes,
/// so strip braces and neutralize backslashes; collapse whitespace/newlines.
pub fn sanitize_ass_word(raw: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.trim().chars() {
        match ch {
            '{' | '}' => {}
            '\\' => cleaned.push('/'),
            '\n' | '\r' | '\t' => cleaned.push(' '),
            c if c.is_control() => cleaned.push(' '),
            c => cleaned.push(c),
        }
    }
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.to_uppercase()
}

/// Builds a complete ASS document with word-by-word karaoke highlighting.
///
/// Words are grouped into punchy three-word lines. Unspoken text uses the
/// secondary colour (white) and sweeps to the primary colour (yellow) through
/// `\kf` centisecond durations.
pub fn build_karaoke_ass(words: &[AssWord]) -> String {
    let cleaned: Vec<AssWord> = words
        .iter()
        .filter_map(|word| {
            let text = sanitize_ass_word(&word.text);
            (!text.is_empty()).then(|| AssWord {
                start_ms: word.start_ms,
                duration_ms: word.duration_ms.max(1),
                text,
            })
        })
        .take(MAX_ASS_WORDS)
        .collect();

    let mut ass = String::from(
        "[Script Info]\n\
         ScriptType: v4.00+\n\
         PlayResX: 1080\n\
         PlayResY: 1920\n\
         WrapStyle: 0\n\n\
         [V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Default,Arial Black,80,&H0000FFFF,&H00FFFFFF,&H00000000,&H80000000,-1,0,0,0,100,100,0,0,1,6,2,2,40,40,260,1\n\n\
         [Events]\n\
         Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );

    for chunk in cleaned.chunks(3) {
        let Some(first) = chunk.first() else {
            continue;
        };
        let Some(last) = chunk.last() else {
            continue;
        };
        let line_start = first.start_ms;
        let line_end = last.start_ms + last.duration_ms + ASS_END_HOLD_MS;

        let mut karaoke_line = String::new();
        for (index, word) in chunk.iter().enumerate() {
            let spoken_ms = if index + 1 < chunk.len() {
                chunk[index + 1]
                    .start_ms
                    .saturating_sub(word.start_ms)
                    .max(50)
            } else {
                word.duration_ms.max(50)
            };
            let centiseconds = (spoken_ms / 10).max(5);
            if index > 0 {
                karaoke_line.push(' ');
            }
            karaoke_line.push_str(&format!("{{\\kf{}}}{}", centiseconds, word.text));
        }

        ass.push_str(&format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
            format_ass_time(line_start),
            format_ass_time(line_end),
            karaoke_line
        ));
    }

    ass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ass_timestamps() {
        assert_eq!(format_ass_time(0), "0:00:00.00");
        assert_eq!(format_ass_time(45), "0:00:00.04");
        assert_eq!(format_ass_time(1_000), "0:00:01.00");
        assert_eq!(format_ass_time(3_661_000), "1:01:01.00");
        assert_eq!(format_ass_time(90_123), "0:01:30.12");
    }

    #[test]
    fn sanitizes_override_characters_and_whitespace() {
        assert_eq!(sanitize_ass_word("  hello\nworld\t"), "HELLO WORLD");
        assert_eq!(sanitize_ass_word("{\\b1}STOP{}"), "/B1STOP");
    }

    #[test]
    fn groups_three_words_per_line_with_kf_tags() {
        let words = vec![
            AssWord {
                start_ms: 0,
                duration_ms: 400,
                text: "one".into(),
            },
            AssWord {
                start_ms: 400,
                duration_ms: 400,
                text: "two".into(),
            },
            AssWord {
                start_ms: 800,
                duration_ms: 400,
                text: "three".into(),
            },
            AssWord {
                start_ms: 1_200,
                duration_ms: 400,
                text: "four".into(),
            },
        ];
        let ass = build_karaoke_ass(&words);
        assert!(ass.contains("PlayResX: 1080"));
        assert_eq!(ass.matches("Dialogue:").count(), 2);
        assert!(ass.contains("{\\kf40}ONE {\\kf40}TWO {\\kf40}THREE"));
        assert!(ass.contains("Dialogue: 0,0:00:00.00,0:00:01.28,Default,,0,0,0,,{\\kf40}ONE"));
        assert!(ass.contains("{\\kf40}FOUR"));
    }

    #[test]
    fn uses_gaps_so_karaoke_sweep_stays_continuous() {
        let words = vec![
            AssWord {
                start_ms: 0,
                duration_ms: 100,
                text: "a".into(),
            },
            AssWord {
                start_ms: 900,
                duration_ms: 100,
                text: "b".into(),
            },
        ];
        let ass = build_karaoke_ass(&words);
        // The gap belongs to word "a" so the highlight does not jump early.
        assert!(ass.contains("{\\kf90}A {\\kf10}B"), "{ass}");
    }

    #[test]
    fn empty_word_list_still_returns_valid_header() {
        let ass = build_karaoke_ass(&[]);
        assert!(ass.contains("[Events]"));
        assert!(!ass.contains("Dialogue:"));
    }

    #[test]
    fn skips_empty_sanitized_words() {
        let words = vec![
            AssWord {
                start_ms: 0,
                duration_ms: 200,
                text: "{}".into(),
            },
            AssWord {
                start_ms: 200,
                duration_ms: 200,
                text: "ok".into(),
            },
        ];
        let ass = build_karaoke_ass(&words);
        assert_eq!(ass.matches("Dialogue:").count(), 1);
        assert!(ass.contains("OK"));
    }
}
