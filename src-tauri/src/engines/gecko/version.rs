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
/// `--version` style string such as `Mozilla Firefox 153.0.4`.
pub fn parse_version(output: &str) -> Option<String> {
    for token in output.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() >= 2
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(parts.join("."));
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
    fn missing_binary_is_structured_error() {
        let executable = Path::new("definitely-not-a-real-firefox-binary");
        let error = detect_version(executable).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }
}
