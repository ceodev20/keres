//! Chromium version parsing and detection.

use std::path::Path;
use std::process::Command;

use crate::engines::common::version_probe::{run_version_probe, VERSION_PROBE_TIMEOUT};
use crate::errors::KeresError;

/// Extracts the first `digits.digits.digits[.digits]` sequence found in a
/// `--version` style string such as `Google Chrome 140.0.6874.45`.
pub fn parse_version(output: &str) -> Option<String> {
    for token in output.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let parts: Vec<&str> = trimmed.split('.').collect();
        if parts.len() >= 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        {
            return Some(parts.join("."));
        }
    }
    None
}

/// Builds the `<executable> --headless --version` probe command.
///
/// `--headless` keeps the probe invisible: on Windows, spawning a headed
/// `chrome.exe --version` while another Chrome instance holds the profile
/// lock flashes a blank white window that immediately closes (singleton
/// forwarding). Headless never creates a window and the printed version is
/// identical, so every background probe (app-start discovery, update checks,
/// first launch resolution) stays invisible.
fn version_command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    command.arg("--headless");
    command.arg("--version");
    command
}

/// Runs `<executable> --headless --version` with a hard timeout and parses
/// the reported Chromium version. A binary that does not answer within the
/// timeout is treated as invalid rather than letting discovery block forever.
pub fn detect_version(executable: &Path) -> Result<String, KeresError> {
    let mut command = version_command(executable);
    run_version_probe(&mut command, VERSION_PROBE_TIMEOUT, parse_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chrome_version() {
        assert_eq!(
            parse_version("Google Chrome 140.0.6874.45").as_deref(),
            Some("140.0.6874.45")
        );
    }

    #[test]
    fn parses_chrome_for_testing_version() {
        assert_eq!(
            parse_version("Google Chrome for Testing 141.0.6789.00").as_deref(),
            Some("141.0.6789.00")
        );
    }

    #[test]
    fn parses_chromium_and_edge() {
        assert_eq!(
            parse_version("Chromium 140.0.6874.0").as_deref(),
            Some("140.0.6874.0")
        );
        assert_eq!(
            parse_version("Microsoft Edge 130.0.6723.70").as_deref(),
            Some("130.0.6723.70")
        );
    }

    #[test]
    fn handles_three_part_versions() {
        assert_eq!(
            parse_version("Google Chrome 131.0.6778").as_deref(),
            Some("131.0.6778")
        );
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("Chromium version is unknown"), None);
        assert_eq!(parse_version("not.a.version.here"), None);
        assert_eq!(parse_version("v140"), None);
    }

    #[test]
    fn extracts_version_amid_stray_tokens() {
        assert_eq!(
            parse_version("Mozilla/5.0 Chrome/140.0.6874.45 (x64)").as_deref(),
            Some("140.0.6874.45")
        );
    }

    #[test]
    fn missing_binary_is_structured_error() {
        let executable = Path::new("definitely-not-a-real-binary-xyz");
        let error = detect_version(executable).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }

    #[test]
    fn version_probe_is_headless_and_version_only() {
        // The probe must never flash a window: assert the exact argv.
        let command = version_command(Path::new("chrome"));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec!["--headless".to_string(), "--version".to_string()]
        );
    }
}
