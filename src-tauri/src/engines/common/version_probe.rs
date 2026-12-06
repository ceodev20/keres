//! Engine version probing with a hard timeout.
//!
//! A healthy browser answers `--version` in well under a second, but a binary
//! already running on the system can otherwise block the probe indefinitely
//! (this bit Chromium discovery). Every engine's version probe therefore runs
//! with a hard deadline and treats an unresponsive binary as invalid.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::errors::KeresError;

/// How long we wait for `--version` before giving up on a candidate.
pub const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Hides the probe's window on Windows. Version probes are background work:
/// they must never flash a console (or any transient) window while the user
/// is launching or browsing. `CREATE_NO_WINDOW` is a no-op for the version
/// text itself; output piping is unaffected.
#[cfg(windows)]
fn hide_probe_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000);
}

/// Runs a version probe with a hard timeout, killing the process if it
/// overruns, and parses the combined output with `parse`.
pub fn run_version_probe(
    command: &mut Command,
    timeout: Duration,
    parse: impl Fn(&str) -> Option<String>,
) -> Result<String, KeresError> {
    let executable = command.get_program().to_string_lossy().into_owned();
    #[cfg(windows)]
    hide_probe_window(command);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        KeresError::engine_runtime_invalid(format!("unable to run {executable}: {error}"))
    })?;

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(KeresError::engine_runtime_invalid(format!(
                        "{executable} did not report a version within {timeout:?}"
                    )));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(KeresError::engine_runtime_invalid(format!(
                    "unable to run {executable}: {error}"
                )));
            }
        }
    }

    let mut stdout = String::new();
    let mut stderr = String::new();
    if let Some(mut output) = child.stdout.take() {
        let _ = output.read_to_string(&mut stdout);
    }
    if let Some(mut output) = child.stderr.take() {
        let _ = output.read_to_string(&mut stderr);
    }
    let combined = format!("{stdout} {stderr}");
    parse(&combined).ok_or_else(|| {
        KeresError::engine_runtime_invalid(format!(
            "no version reported by {executable} ({:?})",
            combined.trim()
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_any(output: &str) -> Option<String> {
        Some(output.trim().to_string())
    }

    #[test]
    fn unresponsive_binary_times_out_instead_of_hanging() {
        // `ping -n 4` sleeps ~3s, well beyond the probe timeout.
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/C", "ping -n 4 127.0.0.1 > nul"]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 3"]);
            command
        };
        let error =
            run_version_probe(&mut command, Duration::from_millis(300), parse_any).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }

    #[test]
    fn missing_binary_is_structured_error() {
        let mut command = Command::new("definitely-not-a-real-binary-xyz");
        command.arg("--version");
        let error = run_version_probe(&mut command, Duration::from_secs(1), parse_any).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }

    #[test]
    fn parse_failure_is_structured_error() {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/C", "echo hello"]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", "echo hello"]);
            command
        };
        let error = run_version_probe(&mut command, Duration::from_secs(2), |_| None).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_INVALID");
    }
}
