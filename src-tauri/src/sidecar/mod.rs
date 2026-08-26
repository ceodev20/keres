//! Keres Local — the built-in llama-server sidecar (ADR-023).
//!
//! A tiny OpenAI-compatible server running ONE local GGUF model, started
//! lazily when an agent bound to `keres_local` needs it. This is NOT a
//! browser engine and deliberately not a `RuntimeProvider`: it shares none
//! of the browser shape (pages/sessions/protocols). It is a second kind of
//! managed child process beside MCP/gateway lifecycle wiring.
//!
//! ```text
//! agent run (provider = keres_local)
//!   → SidecarManager::ensure_started(model)   [lazy, warm reuse]
//!       → spawn <root>/versions/<tag>/llama-server.exe
//!             -m <root>/models/<model>.gguf --host 127.0.0.1 --port N
//!       → bounded /health readiness wait
//!   → provider layer talks plain /v1 HTTP to 127.0.0.1:N
//! ```
//!
//! Acquisition (ADR-023 D2): binary zip + model files ship on the Keres
//! release mirror described by a pinned-digest manifest; verification is
//! streaming sha256, fail-closed before anything executes.

pub mod manifest;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::errors::{ErrorCategory, KeresError};

/// The two installable models (ADR-023 D3). Static catalog; honest sizes
/// for UI copy. GGUF file names match upstream Qwen release artifacts.
pub const MODEL_QWEN_05B: &str = "qwen2.5-0.5b-instruct-q4_k_m";
pub const MODEL_QWEN_15B: &str = "qwen2.5-1.5b-instruct-q4_k_m";

pub struct ModelSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub file_name: &'static str,
    /// Approximate download size for UI copy (bytes).
    pub approx_size_bytes: u64,
}

pub const KNOWN_MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: MODEL_QWEN_05B,
        label: "Qwen2.5 0.5B Instruct",
        file_name: "qwen2.5-0.5b-instruct-q4_k_m.gguf",
        approx_size_bytes: 400_000_000,
    },
    ModelSpec {
        id: MODEL_QWEN_15B,
        label: "Qwen2.5 1.5B Instruct",
        file_name: "qwen2.5-1.5b-instruct-q4_k_m.gguf",
        approx_size_bytes: 1_100_000_000,
    },
];

/// Resolves one static model descriptor.
pub fn model_spec(model_id: &str) -> Option<&'static ModelSpec> {
    KNOWN_MODELS.iter().find(|spec| spec.id == model_id)
}

fn error(code: &'static str, message: impl Into<String>) -> KeresError {
    KeresError::new(code, ErrorCategory::Engine, message)
}

// --- status ------------------------------------------------------------------

/// One model's installation state as surfaced by IPC/UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInstallStatus {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub size_bytes: u64,
}

/// What the Built-in AI card renders.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SidecarStatus {
    pub binary_installed: bool,
    pub sidecar_tag: Option<String>,
    pub models: Vec<ModelInstallStatus>,
    /// Live state: idle | starting | ready | unhealthy
    pub runtime_state: String,
    pub port: Option<u16>,
    pub loaded_model: Option<String>,
}

// --- process seam ------------------------------------------------------------

/// The minimal contract SidecarManager needs from a spawned server process.
/// Production wraps a real child; hermetic tests inject fakes so lifecycle
/// transitions are provable without a multi-gigabyte toolchain.
pub trait ServerProcess: Send {
    fn is_alive(&self) -> bool;
    fn kill(&mut self);
}

struct OsProcess(std::sync::Mutex<std::process::Child>);

impl ServerProcess for OsProcess {
    fn is_alive(&self) -> bool {
        matches!(
            self.0.lock().expect("sidecar child lock").try_wait(),
            Ok(None) // still running
        )
    }
    fn kill(&mut self) {
        let mut child = self.0.lock().expect("sidecar child lock");
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Spawn spec handed to [`SpawnFn`] — everything needed to launch the server.
pub struct SpawnSpec {
    pub exe: PathBuf,
    pub model_path: PathBuf,
    pub port: u16,
}

/// Injectable launcher (production spawns the real binary).
pub type SpawnFn =
    Box<dyn Fn(&SpawnSpec) -> Result<Box<dyn ServerProcess>, KeresError> + Send + Sync>;

/// Readiness probe (production polls GET /health with backoff).
pub type HealthFn = Box<dyn Fn(u16, Duration) -> Result<(), KeresError> + Send + Sync>;

struct RunningSidecar {
    port: u16,
    model: String,
    process: Box<dyn ServerProcess>,
}

/// Owns at most one llama-server process. Lock discipline mirrors the rest
/// of the platform: one mutex, no callbacks under lock, network waits happen
/// through injected functions outside the guard where possible.
pub struct SidecarManager {
    root: PathBuf,
    inner: Mutex<Inner>,
    spawn: SpawnFn,
    health: HealthFn,
}

struct Inner {
    running: Option<RunningSidecar>,
    unhealthy: Option<String>,
}

impl SidecarManager {
    /// Production constructor: real spawning + real /health polling.
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            inner: Mutex::new(Inner {
                running: None,
                unhealthy: None,
            }),
            spawn: Box::new(spawn_os_process),
            health: Box::new(poll_health),
        }
    }

    #[cfg(test)]
    fn with_seams(root: PathBuf, spawn: SpawnFn, health: HealthFn) -> Self {
        Self {
            root,
            inner: Mutex::new(Inner {
                running: None,
                unhealthy: None,
            }),
            spawn,
            health,
        }
    }

    fn versions_dir(&self) -> PathBuf {
        self.root.join("versions")
    }

    /// Install root (`<runtime_dir>/keres-local`) — acquisition commands
    /// stage artifacts here.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn models_dir(&self) -> PathBuf {
        self.root.join("models")
    }

    fn installed_sidecar_exe(&self) -> Option<PathBuf> {
        // One version directory layout (flatten_single_root); pick the only
        // entry carrying the binary.
        let entries = std::fs::read_dir(self.versions_dir()).ok()?;
        for entry in entries.flatten() {
            let candidate = entry.path().join("llama-server.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn installed_model_path(&self, model_id: &str) -> Option<PathBuf> {
        let spec = model_spec(model_id)?;
        let path = self.models_dir().join(spec.file_name);
        path.is_file().then_some(path)
    }

    /// Snapshot for IPC/UI (Built-in AI card).
    pub fn status(&self) -> SidecarStatus {
        let tag = self.installed_sidecar_exe().and_then(|exe| {
            exe.parent()
                .and_then(Path::file_name)
                .map(|name| name.to_string_lossy().to_string())
        });
        let models = KNOWN_MODELS
            .iter()
            .map(|spec| ModelInstallStatus {
                id: spec.id.to_string(),
                label: spec.label.to_string(),
                installed: self.installed_model_path(spec.id).is_some(),
                size_bytes: spec.approx_size_bytes,
            })
            .collect();
        let inner = self.inner.lock().expect("sidecar lock");
        let (runtime_state, port, loaded_model) = match &inner.running {
            Some(running) if running.process.is_alive() => {
                ("ready", Some(running.port), Some(running.model.clone()))
            }
            Some(running) => ("unhealthy", None, Some(running.model.clone())),
            None => {
                if inner.unhealthy.is_some() {
                    ("unhealthy", None, None)
                } else {
                    ("idle", None, None)
                }
            }
        };
        SidecarStatus {
            binary_installed: tag.is_some(),
            sidecar_tag: tag,
            models,
            runtime_state: runtime_state.to_string(),
            port,
            loaded_model,
        }
    }

    /// True when the given model id is installed (drives dropdowns + the
    /// exact-model preference at run time).
    pub fn has_model(&self, model_id: &str) -> bool {
        model_spec(model_id)
            .map(|spec| self.models_dir().join(spec.file_name).is_file())
            .unwrap_or(false)
    }

    /// True when at least one model + the binary are installed (drives
    /// provider "configured" state).
    pub fn usable_model(&self) -> Option<&'static str> {
        self.installed_sidecar_exe()?;
        KNOWN_MODELS
            .iter()
            .find(|spec| self.installed_model_path(spec.id).is_some())
            .map(|spec| spec.id)
    }

    /// The live loopback base URL for the provider layer.
    ///
    /// Currently exercised by the hermetic suite and reserved for future IPC
    /// diagnostics (the run path resolves endpoints through `ensure_started`
    /// instead).
    #[allow(dead_code)]
    pub fn endpoint(&self) -> Option<String> {
        let inner = self.inner.lock().expect("sidecar lock");
        inner.running.as_ref().and_then(|running| {
            running
                .process
                .is_alive()
                .then(|| format!("http://127.0.0.1:{}/v1", running.port))
        })
    }

    /// Lazily starts (or re-points) the server for one execution. Returns
    /// the live `/v1` endpoint. Warm reuse when the right model is loaded;
    /// restart-on-mismatch otherwise (ADR-023 D4).
    pub fn ensure_started(&self, preferred_model: &str) -> Result<String, KeresError> {
        let mut inner = self.inner.lock().expect("sidecar lock");

        // Decide WITHOUT holding a running borrow across other field writes.
        enum Next {
            Reuse(u16),
            Restart,
            Fresh,
        }
        let next = match inner.running.as_mut() {
            Some(running) if running.process.is_alive() && running.model == preferred_model => {
                Next::Reuse(running.port)
            }
            Some(running) if running.process.is_alive() => {
                // Different model requested: swap by restart (documented).
                running.process.kill();
                Next::Restart
            }
            Some(_) => Next::Fresh, // previous process died; heal below
            None => Next::Fresh,
        };
        match next {
            Next::Reuse(port) => {
                inner.unhealthy = None;
                return Ok(format!("http://127.0.0.1:{port}/v1"));
            }
            Next::Restart | Next::Fresh => inner.unhealthy = None,
        }
        inner.running = None;

        let exe = self.installed_sidecar_exe().ok_or_else(|| {
            error(
                "LOCAL_MODEL_NOT_INSTALLED",
                "the built-in AI runtime is not installed yet",
            )
        })?;
        let model_path = self.installed_model_path(preferred_model).ok_or_else(|| {
            error(
                "LOCAL_MODEL_NOT_INSTALLED",
                format!("model '{preferred_model}' is not downloaded"),
            )
        })?;

        let port = crate::engines::common::ports::pick_free_port_with_attempts(20)
            .map_err(|e| error("SIDECAR_START_FAILED", e.to_string()))?;
        let spec = SpawnSpec {
            exe,
            model_path,
            port,
        };
        let mut process = (self.spawn)(&spec).inspect_err(|spawn_error| {
            inner.unhealthy = Some(spawn_error.to_string());
        })?;
        // Readiness happens under the lock: single-manager semantics make
        // the hold safe (no double-spawn during the wait) and the health
        // function itself bounds the duration.
        if let Err(health_error) = (self.health)(port, Duration::from_secs(120)) {
            process.kill();
            inner.unhealthy = Some(health_error.to_string());
            return Err(health_error);
        }
        inner.running = Some(RunningSidecar {
            port,
            model: preferred_model.to_string(),
            process,
        });
        Ok(format!("http://127.0.0.1:{port}/v1"))
    }

    /// Manual stop (UI) and shutdown-order cleanup share this.
    pub fn stop(&self) {
        let mut inner = self.inner.lock().expect("sidecar lock");
        if let Some(mut running) = inner.running.take() {
            running.process.kill();
        }
        inner.unhealthy = None;
    }

    /// Whether an explicit failure is being surfaced (status rendering +
    /// diagnostics tests).
    #[allow(dead_code)]
    pub fn last_error(&self) -> Option<String> {
        self.inner.lock().expect("sidecar lock").unhealthy.clone()
    }
}

/// Production launcher: tree-kill friendly child on the OS level.
///
/// `--jinja` is REQUIRED for reliable tool-calling: it makes llama-server use
/// the model's native chat template (Qwen2.5 handles tool calls well through
/// it) instead of the legacy completion fallback (small-model round).
fn spawn_os_process(spec: &SpawnSpec) -> Result<Box<dyn ServerProcess>, KeresError> {
    let child = std::process::Command::new(&spec.exe)
        .args(server_args(&spec.model_path, spec.port))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| {
            KeresError::new(
                "SIDECAR_START_FAILED",
                ErrorCategory::Engine,
                format!("spawn failed: {error}"),
            )
        })?;
    Ok(Box::new(OsProcess(std::sync::Mutex::new(child))))
}

/// The exact llama-server argument line (unit-pinned).
pub(crate) fn server_args(model_path: &std::path::Path, port: u16) -> Vec<String> {
    // CPU-tuning flags for small local models (observed: 43-58 s/turn on a
    // 2-core host without them). --mlock pins weights in RAM (no page-fault
    // stalls), -ub raises the prompt-eval batch size (fewer passes over the
    // prompt on few cores), and explicit thread counts stop llama.cpp from
    // under- or over-subscribing this box.
    let threads = std::thread::available_parallelism()
        .map(|count| count.get().clamp(1, 16))
        .unwrap_or(2)
        .to_string();
    vec![
        "-m".to_string(),
        model_path.to_string_lossy().to_string(),
        "--host".to_string(),
        "127.0.0.1".to_string(),
        "--port".to_string(),
        port.to_string(),
        "--jinja".to_string(),
        // 16k context: agent budget ~12k tokens after reserve; KV-RAM cost
        // stays modest for 0.5B/1.5B Q4 models.
        "-c".to_string(),
        "16384".to_string(),
        "--threads".to_string(),
        threads.clone(),
        "--threads-batch".to_string(),
        threads,
        "--mlock".to_string(),
        "-ub".to_string(),
        "1024".to_string(),
    ]
}

/// Production readiness: poll GET /health until 200 or deadline.
fn poll_health(port: u16, timeout: Duration) -> Result<(), KeresError> {
    let url = format!("http://127.0.0.1:{port}/health");
    let deadline = Instant::now() + timeout;
    let mut delay = 100u64;
    loop {
        if Instant::now() >= deadline {
            return Err(error(
                "SIDECAR_START_TIMEOUT",
                "built-in AI runtime did not become healthy in time",
            ));
        }
        if let Ok(response) = ureq::get(&url).timeout(Duration::from_secs(2)).call() {
            if response.status() == 200 {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(delay.min(1000)));
        delay = delay.saturating_mul(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    fn temp_root(tag: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().join(tag);
        std::fs::create_dir_all(&root).unwrap();
        (dir, root)
    }

    fn fake_spawn(counter: Arc<AtomicUsize>) -> SpawnFn {
        Box::new(move |_spec| {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakeProcess::default()) as Box<dyn ServerProcess>)
        })
    }

    fn ok_health(_port: u16, _timeout: Duration) -> Result<(), KeresError> {
        Ok(())
    }

    struct FakeProcess {
        alive: std::sync::atomic::AtomicBool,
    }
    impl FakeProcess {
        fn new() -> Self {
            Self {
                alive: std::sync::atomic::AtomicBool::new(true),
            }
        }
    }
    impl Default for FakeProcess {
        fn default() -> Self {
            Self::new()
        }
    }
    impl ServerProcess for FakeProcess {
        fn is_alive(&self) -> bool {
            self.alive.load(Ordering::SeqCst)
        }
        fn kill(&mut self) {
            self.alive.store(false, Ordering::SeqCst);
        }
    }

    fn install_fixtures(root: &Path, models: &[&str]) {
        let version_dir = root.join("versions").join("b1234");
        std::fs::create_dir_all(&version_dir).unwrap();
        std::fs::write(version_dir.join("llama-server.exe"), b"fake").unwrap();
        std::fs::create_dir_all(root.join("models")).unwrap();
        for model in models {
            let spec = model_spec(model).unwrap();
            std::fs::write(root.join("models").join(spec.file_name), b"gguf").unwrap();
        }
    }

    #[test]
    fn launch_flags_enable_tool_templates_and_16k_context() {
        let args = server_args(std::path::Path::new("C:\\m\\q.gguf"), 9377);
        let contains = |flag: &str| args.iter().any(|a| a == flag);
        assert!(contains("--jinja"), "native chat template for tool calls");
        assert!(contains("--mlock"), "pin weights in RAM");
        assert!(contains("-ub"), "prompt-eval batch");
        assert!(contains("--threads"));
        assert!(contains("--threads-batch"));
        assert!(contains("-c"));
        let ctx = args
            .iter()
            .position(|a| a == "-c")
            .and_then(|index| args.get(index + 1))
            .expect("-c carries a value");
        assert_eq!(ctx, "16384");
        assert!(args.windows(2).any(|w| w[0] == "--port" && w[1] == "9377"));
    }

    #[test]
    fn status_reflects_installation_and_runtime_state() {
        let (_guard, root) = temp_root("status");
        let manager = SidecarManager::with_seams(
            root.clone(),
            fake_spawn(Arc::new(AtomicUsize::new(0))),
            Box::new(ok_health),
        );
        let empty = manager.status();
        assert!(!empty.binary_installed);
        assert_eq!(empty.runtime_state, "idle");

        install_fixtures(&root, &[MODEL_QWEN_05B]);
        let ready_to_install = manager.status();
        assert!(ready_to_install.binary_installed);
        assert_eq!(ready_to_install.sidecar_tag.as_deref(), Some("b1234"));
        let zero_five = ready_to_install
            .models
            .iter()
            .find(|model| model.id == MODEL_QWEN_05B)
            .unwrap();
        assert!(zero_five.installed);
        let one_five = ready_to_install
            .models
            .iter()
            .find(|model| model.id == MODEL_QWEN_15B)
            .unwrap();
        assert!(!one_five.installed);
        assert_eq!(manager.usable_model(), Some(MODEL_QWEN_05B));
    }

    #[test]
    fn ensure_started_refuses_without_installation() {
        let (_guard, root) = temp_root("refuses");
        let manager = SidecarManager::with_seams(
            root.clone(),
            fake_spawn(Arc::new(AtomicUsize::new(0))),
            Box::new(ok_health),
        );
        let error = manager.ensure_started(MODEL_QWEN_05B).unwrap_err();
        assert_eq!(error.code, "LOCAL_MODEL_NOT_INSTALLED");

        install_fixtures(&root, &[]);
        let missing_model = manager.ensure_started(MODEL_QWEN_15B).unwrap_err();
        assert_eq!(missing_model.code, "LOCAL_MODEL_NOT_INSTALLED");
        assert!(missing_model.message.contains("not downloaded"));
    }

    #[test]
    fn warm_reuse_and_restart_on_model_mismatch() {
        let (_guard, root) = temp_root("reuse");
        install_fixtures(&root, &[MODEL_QWEN_05B, MODEL_QWEN_15B]);
        let spawns = Arc::new(AtomicUsize::new(0));
        let manager =
            SidecarManager::with_seams(root, fake_spawn(Arc::clone(&spawns)), Box::new(ok_health));

        let first = manager.ensure_started(MODEL_QWEN_05B).unwrap();
        assert_eq!(spawns.load(Ordering::SeqCst), 1);
        let again = manager.ensure_started(MODEL_QWEN_05B).unwrap();
        assert_eq!(first, again, "same model stays warm");
        assert_eq!(spawns.load(Ordering::SeqCst), 1, "no re-spawn");

        let swapped = manager.ensure_started(MODEL_QWEN_15B).unwrap();
        assert_ne!(first, swapped);
        assert_eq!(spawns.load(Ordering::SeqCst), 2, "mismatch restarts once");
        assert_eq!(
            manager.status().loaded_model.as_deref(),
            Some(MODEL_QWEN_15B)
        );
    }

    #[test]
    fn crash_marks_unhealthy_and_next_demand_heals() {
        let (_guard, root) = temp_root("crash");
        install_fixtures(&root, &[MODEL_QWEN_05B]);
        let spawns = Arc::new(AtomicUsize::new(0));
        // The FIRST spawn dies immediately (simulated crash); later ones live.
        let dying_first = {
            let counter = Arc::clone(&spawns);
            Box::new(move |_spec: &SpawnSpec| {
                let index = counter.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(FakeProcess {
                    alive: std::sync::atomic::AtomicBool::new(index != 0),
                }) as Box<dyn ServerProcess>)
            }) as SpawnFn
        };
        let manager = SidecarManager::with_seams(root, dying_first, Box::new(ok_health));

        manager.ensure_started(MODEL_QWEN_05B).unwrap();
        assert_eq!(manager.status().runtime_state, "unhealthy");

        // Next demand heals: kills nothing living, respawns fresh.
        let healed = manager.ensure_started(MODEL_QWEN_05B).unwrap();
        assert_eq!(manager.status().runtime_state, "ready");
        assert!(healed.starts_with("http://127.0.0.1:"));
        assert!(manager.last_error().is_none(), "recovery clears the mark");
    }

    #[test]
    fn stop_shuts_the_server_down_and_status_goes_idle() {
        let (_guard, root) = temp_root("stop");
        install_fixtures(&root, &[MODEL_QWEN_05B]);
        let manager = SidecarManager::with_seams(
            root,
            fake_spawn(Arc::new(AtomicUsize::new(0))),
            Box::new(ok_health),
        );
        manager.ensure_started(MODEL_QWEN_05B).unwrap();
        assert_eq!(manager.status().runtime_state, "ready");
        manager.stop();
        let after = manager.status();
        assert_eq!(after.runtime_state, "idle");
        assert!(after.port.is_none());
        assert!(manager.endpoint().is_none());
    }

    #[test]
    fn failed_health_check_kills_the_child_and_marks_unhealthy() {
        let (_guard, root) = temp_root("badhealth");
        install_fixtures(&root, &[MODEL_QWEN_05B]);
        let spawns = Arc::new(AtomicUsize::new(0));
        let killed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&killed);
        let spawn_that_tracks_kill = Box::new(move |_spec: &SpawnSpec| {
            spawns.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(TrackingProcess {
                inner: FakeProcess::new(),
                killed: Arc::clone(&flag),
            }) as Box<dyn ServerProcess>)
        }) as SpawnFn;
        let failing_health = Box::new(|_port: u16, _timeout: Duration| -> Result<(), KeresError> {
            Err(error("SIDECAR_START_TIMEOUT", "never healthy"))
        }) as HealthFn;
        let manager = SidecarManager::with_seams(root, spawn_that_tracks_kill, failing_health);
        assert_eq!(
            manager.ensure_started(MODEL_QWEN_05B).unwrap_err().code,
            "SIDECAR_START_TIMEOUT"
        );
        assert!(killed.load(Ordering::SeqCst), "doomed child was killed");
        assert_eq!(manager.status().runtime_state, "unhealthy");
    }

    struct TrackingProcess {
        inner: FakeProcess,
        killed: Arc<std::sync::atomic::AtomicBool>,
    }
    impl ServerProcess for TrackingProcess {
        fn is_alive(&self) -> bool {
            self.inner.is_alive()
        }
        fn kill(&mut self) {
            self.killed.store(true, Ordering::SeqCst);
            self.inner.kill();
        }
    }
}
