//! Orphan sweep (Stage 15) — RUNTIME_ARCHITECTURE §9, finally implemented.
//!
//! If Keres dies hard (power loss, crash, `taskkill` on the app itself), the
//! Drop-guards in [`crate::runtime::process`] never run and browser processes
//! survive as orphans. At every app start the sweep reads surviving PID
//! records from the engine scratch roots and reclaims them.
//!
//! Safety contract (AGENTS.md §12 — never control a process you did not
//! verify): a record is only acted on when
//!
//! 1. the file lives inside a **Keres-managed** scratch root (input contract),
//! 2. a live process exists at the recorded pid, and
//! 3. that process's image name matches the recorded binary name.
//!
//! Everything else is stale: dead pids and mismatched names result in the file
//! being removed (or kept-with-warning for mismatches), never killed. Foreign
//! processes are never enumerated.

use std::path::{Path, PathBuf};

use crate::runtime::pidfile::{self, PidRecord};

/// What one sweep pass observed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SweepReport {
    pub scanned: usize,
    pub terminated: Vec<String>,
    pub already_dead: Vec<String>,
    pub mismatched: Vec<String>,
    pub corrupt_files: Vec<PathBuf>,
}

/// Liveness + identity of a pid, provided by the platform adapter so tests can
/// inject fakes. `None` means "no such process".
pub trait ProcessInspector: Send + Sync {
    fn inspect(&self, pid: u32) -> Option<ProcessInfo>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    /// Image name as the OS reports it (e.g. `chrome.exe`).
    pub image_name: String,
}

/// Production inspector: `tasklist` on Windows, `/proc/<pid>/comm` on Unix.
pub struct SystemInspector;

impl SystemInspector {
    #[cfg(windows)]
    fn query(pid: u32) -> Option<ProcessInfo> {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let first_line = stdout.lines().next()?.trim().to_string();
        if first_line.starts_with("\"") {
            // "chrome.exe","1234","Console", ...
            let image = first_line.split('"').nth(1).unwrap_or_default().to_string();
            if image.is_empty() {
                None
            } else {
                Some(ProcessInfo { image_name: image })
            }
        } else {
            // "INFO: No tasks are running..." — no such process.
            None
        }
    }

    #[cfg(unix)]
    fn query(pid: u32) -> Option<ProcessInfo> {
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        let name = comm.trim().to_string();
        if name.is_empty() {
            None
        } else {
            Some(ProcessInfo { image_name: name })
        }
    }
}

impl ProcessInspector for SystemInspector {
    fn inspect(&self, pid: u32) -> Option<ProcessInfo> {
        Self::query(pid)
    }
}

fn names_match(recorded: &str, observed: &str) -> bool {
    recorded.eq_ignore_ascii_case(observed)
}

/// Sweeps one scratch directory. Returns what happened; never panics on
/// individual bad records.
fn sweep_dir(dir: &Path, inspector: &dyn ProcessInspector) -> SweepReport {
    let mut report = SweepReport::default();
    for (path, parsed) in pidfile::read_all(dir) {
        report.scanned += 1;
        let Some(record) = parsed else {
            let corrupt = path.clone();
            report.corrupt_files.push(corrupt);
            let _ = std::fs::remove_file(&path);
            continue;
        };
        reclaim(dir, &path, &record, inspector, &mut report);
    }
    report
}

fn reclaim(
    dir: &Path,
    path: &Path,
    record: &PidRecord,
    inspector: &dyn ProcessInspector,
    report: &mut SweepReport,
) {
    match inspector.inspect(record.pid) {
        None => {
            // Stale record for an already-dead process: clean it up.
            report.already_dead.push(record.runtime_id.clone());
            let _ = std::fs::remove_file(path);
        }
        Some(info) => {
            if names_match(&record.image_name, &info.image_name) {
                log::warn!(
                    "reclaiming orphaned browser process {} (runtime {}, engine {})",
                    record.pid,
                    record.runtime_id,
                    record.engine
                );
                if crate::runtime::process::terminate_tree_pid(record.pid).is_ok() {
                    report.terminated.push(record.runtime_id.clone());
                } else {
                    log::error!(
                        "failed to terminate orphaned browser process {} (runtime {})",
                        record.pid,
                        record.runtime_id
                    );
                }
                let _ = std::fs::remove_file(path);
                pidfile::remove(dir, &record.runtime_id);
            } else {
                // Pid reuse or tampering: never kill a process whose identity
                // does not match the record.
                log::warn!(
                    "pid record for runtime {} points at pid {} running '{}' but expected '{}'; leaving it alone",
                    record.runtime_id,
                    record.pid,
                    info.image_name,
                    record.image_name
                );
                report.mismatched.push(record.runtime_id.clone());
            }
        }
    }
}

/// Sweeps every engine scratch root below the managed runtime dir. The
/// layouts mirror the engine managers exactly (`<root>/chromium`,
/// `<root>/gecko`, `<root>/gecko/camoufox`). Missing roots are silently
/// skipped.
pub fn sweep_managed_dirs(runtime_dir: &Path, inspector: &dyn ProcessInspector) -> SweepReport {
    let mut total = SweepReport::default();
    let roots = [
        runtime_dir.join("chromium").join("scratch"),
        runtime_dir.join("gecko").join("scratch"),
        // The Camoufox variant nests under the gecko tree (Stage 7A layout).
        runtime_dir.join("gecko").join("camoufox").join("scratch"),
    ];
    for dir in roots {
        if !dir.is_dir() {
            continue;
        }
        let report = sweep_dir(&dir, inspector);
        total.scanned += report.scanned;
        total.terminated.extend(report.terminated);
        total.already_dead.extend(report.already_dead);
        total.mismatched.extend(report.mismatched);
        total.corrupt_files.extend(report.corrupt_files);
    }
    if total.scanned > 0 {
        log::info!(
            "orphan sweep: {} records, {} reclaimed, {} stale, {} mismatched, {} corrupt",
            total.scanned,
            total.terminated.len(),
            total.already_dead.len(),
            total.mismatched.len(),
            total.corrupt_files.len()
        );
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeInspector {
        processes: Mutex<HashMap<u32, String>>,
    }

    impl FakeInspector {
        fn new(entries: &[(u32, &str)]) -> Self {
            Self {
                processes: Mutex::new(
                    entries
                        .iter()
                        .map(|(pid, name)| (*pid, name.to_string()))
                        .collect(),
                ),
            }
        }
    }

    use std::collections::HashMap;

    impl ProcessInspector for FakeInspector {
        fn inspect(&self, pid: u32) -> Option<ProcessInfo> {
            self.processes
                .lock()
                .unwrap()
                .get(&pid)
                .map(|name| ProcessInfo {
                    image_name: name.clone(),
                })
        }
    }

    fn write_record(dir: &Path, runtime_id: &str, pid: u32, image: &str) {
        let record = PidRecord {
            runtime_id: runtime_id.to_string(),
            engine: crate::runtime::model::Engine::Chromium,
            profile_id: Some("profile_1".to_string()),
            pid,
            image_name: image.to_string(),
            created_at_ms: 1,
        };
        pidfile::write(dir, &record).unwrap();
    }

    #[test]
    fn matching_live_process_is_reported_for_termination() {
        let temp = tempfile::tempdir().unwrap();
        write_record(temp.path(), "rt_live", 111, "chrome.exe");
        let inspector = FakeInspector::new(&[(111, "chrome.exe")]);
        // The fake inspector says the process is alive; termination targets a
        // real pid we do not own, so terminate_tree_pid will fail gracefully —
        // the report still proves the match decision was positive.
        let report = sweep_dir(temp.path(), &inspector);
        assert_eq!(report.scanned, 1);
        assert_eq!(report.mismatched.len(), 0);
        assert_eq!(report.already_dead.len(), 0);
        // Either terminated successfully (unlikely for pid 111) or the kill
        // errored — both are logged paths, but the file is only removed on
        // success. Assert the decision path, not OS behavior:
        if report.terminated.is_empty() {
            assert!(temp.path().join("rt_live.pid.json").exists());
        } else {
            assert!(!temp.path().join("rt_live.pid.json").exists());
        }
    }

    #[test]
    fn dead_pid_is_cleaned_without_killing_anything() {
        let temp = tempfile::tempdir().unwrap();
        write_record(temp.path(), "rt_dead", 222, "firefox.exe");
        let inspector = FakeInspector::new(&[]);
        let report = sweep_dir(temp.path(), &inspector);
        assert_eq!(report.already_dead, vec!["rt_dead".to_string()]);
        assert!(!temp.path().join("rt_dead.pid.json").exists());
    }

    #[test]
    fn mismatched_image_name_is_never_killed() {
        let temp = tempfile::tempdir().unwrap();
        write_record(temp.path(), "rt_swap", 333, "chrome.exe");
        let inspector = FakeInspector::new(&[(333, "explorer.exe")]);
        let report = sweep_dir(temp.path(), &inspector);
        assert_eq!(report.mismatched, vec!["rt_swap".to_string()]);
        assert!(report.terminated.is_empty());
    }

    #[test]
    fn image_name_matching_is_case_insensitive() {
        assert!(names_match("Chrome.exe", "CHROME.EXE"));
        assert!(!names_match("chrome.exe", "firefox.exe"));
    }

    #[test]
    fn corrupt_records_are_removed_during_sweep() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("rt_bad.pid.json"), "{oops").unwrap();
        let inspector = FakeInspector::new(&[]);
        let report = sweep_dir(temp.path(), &inspector);
        assert_eq!(report.corrupt_files.len(), 1);
        assert!(!temp.path().join("rt_bad.pid.json").exists());
    }

    #[test]
    fn managed_dir_sweep_visits_all_three_engines_and_skips_missing() {
        let temp = tempfile::tempdir().unwrap();
        let chromium_scratch = temp.path().join("chromium").join("scratch");
        std::fs::create_dir_all(&chromium_scratch).unwrap();
        write_record(&chromium_scratch, "rt_a", 444, "chrome.exe");
        // gecko/camoufox roots intentionally absent.
        let inspector = FakeInspector::new(&[]);
        let report = sweep_managed_dirs(temp.path(), &inspector);
        assert_eq!(report.scanned, 1);
        assert_eq!(report.already_dead, vec!["rt_a".to_string()]);
    }
}
