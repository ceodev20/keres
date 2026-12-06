//! Gecko version parsing and detection.
//!
//! Firefox's `--version` output has a `major.minor` shape (`Mozilla Firefox
//! 142.0`) rather than Chromium's always-three-part scheme, so the parser
//! accepts any 2+ dot-separated numeric parts.

use std::path::Path;
use std::process::Command;

use crate::engines::common::version_probe::{run_version_probe, VERSION_PROBE_TIMEOUT};
use crate::errors::KeresError;

/// Extracts the first `digits[.digits...]` sequence (2+ parts) from a
/// `--version` style string such as `Mozilla Firefox 153.0.4`. Prerelease
/// suffixes are stripped: `Camoufox Camoufox 152.0.4-beta.28` yields
/// `152.0.4` (the `-beta.28` tail is distribution metadata, not part of the
/// compatibility version). Without this, Camoufox's `--version` output never
/// parses and the variant reports invalid.
pub fn parse_version(output: &str) -> Option<String> {
    for token in output.split_whitespace() {
        let Some(digit_start) = token.find(|c: char| c.is_ascii_digit()) else {
            continue;
        };
        let rest = &token[digit_start..];
        let bytes = rest.as_bytes();
        let mut parts = 0;
        let mut end = 0;
        let mut i = 0;
        while i < bytes.len() {
            let num_start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if num_start == i {
                break;
            }
            parts += 1;
            end = i;
            if i < bytes.len() && bytes[i] == b'.' {
                if i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
                    i += 1;
                    continue;
                }
                break;
            }
            break;
        }
        if parts >= 2 {
            return Some(rest[..end].to_string());
        }
    }
    None
}

/// Runs `<executable> --version` with a hard timeout and parses the reported
/// Gecko version. A binary that does not answer within the timeout is treated
/// as invalid rather than letting discovery block forever.
pub fn detect_version(executable: &Path) -> Result<String, KeresError> {
    let mut command = Command::new(executable);
    command.arg("--version");
    // Firefox refuses to answer even --version without a display in some
    // server images. Headless probing is version-only and starts no browser.
    command.env("MOZ_HEADLESS", "1");
    run_version_probe(&mut command, VERSION_PROBE_TIMEOUT, parse_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_two_part_version() {
        assert_eq!(
            parse_version("Mozilla Firefox 142.0").as_deref(),
            Some("142.0")
        );
    }

    #[test]
    fn extracts_three_part_version() {
        assert_eq!(
            parse_version("Mozilla Firefox 153.0.4").as_deref(),
            Some("153.0.4")
        );
    }

    #[test]
    fn ignores_non_version_output() {
        assert_eq!(parse_version("hello world"), None);
    }

    #[test]
    fn rejects_single_part_tokens() {
        assert_eq!(parse_version("Mozilla 142"), None);
    }

    #[test]
    fn strips_prerelease_suffix() {
        assert_eq!(
            parse_version("Camoufox Camoufox 152.0.4-beta.28").as_deref(),
            Some("152.0.4")
        );
    }

    #[test]
    fn strips_parenthesized_build_metadata() {
        assert_eq!(
            parse_version("Mozilla Firefox 155.0.1 (x86_64)").as_deref(),
            Some("155.0.1")
        );
    }

    #[test]
    fn missing_binary_is_structured_error() {
        let executable = Path::new("definitely-not-a-real-firefox-binary");
        let error = detect_version(executable).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }
}
