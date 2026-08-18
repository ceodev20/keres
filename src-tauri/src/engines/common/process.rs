//! Process helpers shared by engine modules.

use std::process::{Child, ExitStatus};

use crate::errors::KeresError;

/// Waits for a child process to exit within `timeout`, killing it if it
/// overruns. Used for long-running install helpers (e.g. `msiexec /a`) where a
/// hung helper must never block the runtime forever.
pub fn wait_for_exit(
    mut child: Child,
    timeout: std::time::Duration,
) -> Result<ExitStatus, KeresError> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(KeresError::engine_runtime_download_failed(format!(
                        "helper process did not finish within {timeout:?}"
                    )));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(KeresError::engine_runtime_download_failed(format!(
                    "unable to wait for helper process: {error}"
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn wait_for_exit_returns_status_for_fast_process() {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/C", "exit /b 0"]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", "exit 0"]);
            command
        };
        let child = command.spawn().unwrap();
        let status = wait_for_exit(child, std::time::Duration::from_secs(5)).unwrap();
        assert!(status.success());
    }

    #[test]
    fn wait_for_exit_kills_slow_process() {
        let mut command = if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(["/C", "ping -n 6 127.0.0.1 > nul"]);
            command
        } else {
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 5"]);
            command
        };
        let child = command.spawn().unwrap();
        let error = wait_for_exit(child, std::time::Duration::from_millis(300)).unwrap_err();
        assert_eq!(error.code, "ENGINE_RUNTIME_DOWNLOAD_FAILED");
    }
}
