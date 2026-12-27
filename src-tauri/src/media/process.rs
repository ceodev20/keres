//! Private child-process execution for FFmpeg probes and renders.
//!
//! No shell is ever involved: the program is an absolute binary path and every
//! argument is passed as an OS argument. Pipes are drained on helper threads so
//! a chatty child cannot deadlock on a full pipe buffer, and every invocation
//! is bounded by a wall-clock timeout with a forced kill.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Maximum captured stdout/stderr kept in memory per process.
pub const PROCESS_OUTPUT_CAP: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct ProcessOutput {
    pub success: bool,
    pub status_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

fn base_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    hide_console_window(&mut command);
    command
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

fn drain_capped<R: Read + Send + 'static>(
    mut reader: R,
    cap: usize,
) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut collected = Vec::with_capacity(cap.min(4_096));
        let mut buffer = [0u8; 8_192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if collected.len() < cap {
                        let take = (cap - collected.len()).min(read);
                        collected.extend_from_slice(&buffer[..take]);
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&collected).into_owned()
    })
}

/// Runs `program` with `args` and returns captured output. A timeout kills the
/// child and returns an error instead of hanging the script execution.
pub fn run_capture(
    program: &Path,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
) -> Result<ProcessOutput, String> {
    let mut command = base_command(program);
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("unable to start {}: {error}", program.display()))?;

    let stdout = child
        .stdout
        .take()
        .map(|pipe| drain_capped(pipe, PROCESS_OUTPUT_CAP));
    let stderr = child
        .stderr
        .take()
        .map(|pipe| drain_capped(pipe, PROCESS_OUTPUT_CAP));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!(
                        "{} timed out after {} seconds",
                        program.display(),
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                break Err(format!("unable to wait for {}: {error}", program.display()));
            }
        }
    };

    let stdout = stdout
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();
    let stderr = stderr
        .map(|handle| handle.join().unwrap_or_default())
        .unwrap_or_default();
    let status = status?;

    Ok(ProcessOutput {
        success: status.success(),
        status_code: status.code(),
        stdout,
        stderr,
    })
}

/// Runs a process that must exit successfully. Failures carry a bounded tail
/// of stderr so FFmpeg diagnostics are actionable without dumping unbounded
/// output into a script error.
pub fn run_status(
    program: &Path,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
) -> Result<(), String> {
    let output = run_capture(program, args, cwd, timeout)?;
    if output.success {
        return Ok(());
    }
    let detail = stderr_tail(&output.stderr);
    let code = output
        .status_code
        .map(|code| format!("exit code {code}"))
        .unwrap_or_else(|| "terminated by signal".to_string());
    if detail.is_empty() {
        Err(format!("{} failed ({code})", program.display()))
    } else {
        Err(format!("{} failed ({code}): {detail}", program.display()))
    }
}

fn stderr_tail(stderr: &str) -> String {
    let trimmed = stderr.trim();
    const MAX: usize = 1_200;
    if trimmed.len() <= MAX {
        return trimmed.to_string();
    }
    let mut start = trimmed.len() - MAX;
    while !trimmed.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &trimmed[start..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_program_is_a_structured_error() {
        let program = std::env::temp_dir().join("keres-definitely-not-a-real-program-xyz");
        let error = run_capture(&program, &[], None, Duration::from_secs(1)).unwrap_err();
        assert!(error.contains("unable to start"), "{error}");
    }

    #[test]
    fn stderr_tail_bounds_output() {
        let long = "x".repeat(2_000);
        let tail = stderr_tail(&long);
        assert!(tail.starts_with('…'));
        assert!(tail.len() < 1_300);
    }
}
