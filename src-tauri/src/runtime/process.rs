use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

use crate::errors::KeresError;

/// Platform-specific spawn configuration so child processes can be cleaned up
/// as a tree rather than left orphaned.
///
/// Exercised by engine providers (Stage 4+); unused in release until then.
#[allow(dead_code)]
#[cfg(unix)]
fn configure_tree_process(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[allow(dead_code)]
#[cfg(windows)]
fn configure_tree_process(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW
    command.creation_flags(0x0000_0200 | 0x0800_0000);
}

/// Terminates a process tree (children included).
#[cfg(unix)]
fn terminate_tree(pid: u32) -> Result<(), KeresError> {
    // A negative pid targets the process group created at spawn time. The
    // signal must be named explicitly: `kill -631` would be parsed as signal
    // number 631, so the previous form never delivered SIGTERM and every
    // browser was force-killed (losing Chromium's unflushed cookie state).
    let group = format!("-{pid}");
    Command::new("kill")
        .args(["-TERM", "--", &group])
        .status()
        .map_err(|error| KeresError::process_termination_failed(pid, error))?;
    Ok(())
}

#[cfg(windows)]
fn terminate_tree(pid: u32) -> Result<(), KeresError> {
    Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .status()
        .map_err(|error| KeresError::process_termination_failed(pid, error))?;
    Ok(())
}

/// Tree-terminates a pid that is not currently tracked as a child. Only used
/// by the Stage 15 orphan sweep after ownership validation (managed PID record
/// + matching image name); nothing else may call this.
pub(crate) fn terminate_tree_pid(pid: u32) -> Result<(), KeresError> {
    terminate_tree(pid)
}

/// A tracked external process owned by the Keres runtime.
///
/// The Process Manager only ever controls processes it spawned itself; it never
/// terminates arbitrary PIDs. Dropping a still-alive process kills it so that
/// Keres never leaves unmanaged child processes behind.
#[derive(Debug)]
pub struct ManagedProcess {
    child: Option<Child>,
    pub pid: u32,
    #[allow(dead_code)]
    pub name: String,
    #[allow(dead_code)]
    pub started_at: Instant,
}

impl ManagedProcess {
    /// Exercised by engine providers (Stage 4+); unused in release until then.
    #[allow(dead_code)]
    pub fn spawn(name: impl Into<String>, command: &mut Command) -> Result<Self, KeresError> {
        configure_tree_process(command);
        let name = name.into();
        let child = command
            .spawn()
            .map_err(|error| KeresError::process_spawn_failed(name.clone(), error))?;
        let pid = child.id();
        Ok(Self {
            child: Some(child),
            pid,
            name,
            started_at: Instant::now(),
        })
    }

    /// Polls the process without blocking. Reaps the child on exit.
    pub fn poll(&mut self) -> Option<ExitStatus> {
        let child = self.child.as_mut()?;
        child.try_wait().ok().flatten()
    }

    #[allow(dead_code)]
    pub fn is_alive(&mut self) -> bool {
        self.poll().is_none()
    }

    /// Graceful termination of the process tree: SIGTERM, a bounded wait for a
    ///
    /// normal exit (so browsers flush cookie/network state), then force-kill if
    /// it ignored the signal. The whole tree is targeted first: `taskkill /T` can
    /// only find the group while the parent is alive.
    pub fn terminate(&mut self) -> Result<(), KeresError> {
        if self.poll().is_some() {
            return Ok(());
        }
        if self.child.is_none() {
            return Ok(());
        }
        // Ask the whole process group to shut down first. Chromium flushes its
        // cookie/network SQLite state during a normal exit; an immediate
        // SIGKILL loses Cloudflare clearance and login cookies. Give the tree
        // a bounded grace period, then force-kill if it ignored SIGTERM.
        let tree_result = terminate_tree(self.pid);
        if self.wait_for_exit(Duration::from_secs(15)) {
            return tree_result;
        }
        // A browser that ignores SIGTERM for this long is not shutting down
        // cleanly; force it rather than leaving an orphan.
        eprintln!("keres_runtime_forced_termination pid={}", self.pid);
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = self.poll();
        tree_result
    }

    /// Waits up to `timeout` for the process to exit on its own.
    #[allow(dead_code)]
    pub fn wait_for_exit(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.poll().is_some() {
                return true;
            }
            thread::sleep(Duration::from_millis(25));
        }
        self.poll().is_some()
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        if self.poll().is_none() {
            if let Some(child) = self.child.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let _ = terminate_tree(self.pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long_running_command() -> Command {
        #[cfg(windows)]
        {
            let mut command = Command::new("cmd");
            command.args(["/C", "ping -n 60 127.0.0.1 > nul"]);
            command
        }
        #[cfg(unix)]
        {
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 60"]);
            command
        }
    }

    #[test]
    fn spawn_starts_a_live_process() {
        let mut process = ManagedProcess::spawn("test", &mut long_running_command()).unwrap();
        assert!(process.is_alive());
        process.terminate().unwrap();
        assert!(!process.is_alive());
    }

    #[test]
    fn terminate_reaps_the_process() {
        let mut process = ManagedProcess::spawn("test", &mut long_running_command()).unwrap();
        process.terminate().unwrap();
        assert!(process.poll().is_some());
    }

    #[test]
    fn spawn_failure_is_structured() {
        let mut command = Command::new("definitely-not-a-real-binary-xyz");
        let result = ManagedProcess::spawn("missing", &mut command);
        assert!(result.is_err());
        let error = result.err().unwrap();
        assert_eq!(error.code, "PROCESS_SPAWN_FAILED");
        assert_eq!(error.category, crate::errors::ErrorCategory::Process);
    }

    #[test]
    fn wait_for_exit_returns_when_process_ends() {
        let mut process = ManagedProcess::spawn("test", &mut long_running_command()).unwrap();
        process.terminate().unwrap();
        assert!(process.wait_for_exit(Duration::from_secs(5)));
    }
}
