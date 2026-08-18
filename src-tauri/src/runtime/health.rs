use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::runtime::events::{EventBus, RuntimeEvent};
use crate::runtime::registry::{Runtime, RuntimeRegistry};
use crate::runtime::state::RuntimeState;

/// Probes whether a runtime's automation endpoint currently answers. The check
/// is protocol-aware but engine-agnostic:
///
/// - `cdp` (Chromium) has an HTTP `/json/version` endpoint,
/// - `bidi` (Gecko) exposes only a WebSocket listener, so a TCP connect to the
///   debug port is the readiness signal.
///
/// Failure is reported, never trusted as proof of a dead browser.
fn endpoint_available(runtime: &Runtime) -> bool {
    let Some(endpoint) = runtime.endpoint() else {
        return false;
    };
    match endpoint.protocol.as_str() {
        "cdp" => {
            let url = format!("{}/json/version", endpoint.address);
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(1))
                .build();
            agent.get(&url).call().is_ok()
        }
        "bidi" => {
            let address = std::net::SocketAddr::new(
                endpoint
                    .host
                    .parse()
                    .unwrap_or_else(|_| std::net::IpAddr::from([127, 0, 0, 1])),
                endpoint.port,
            );
            std::net::TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
        }
        _ => false,
    }
}

/// Lightweight health monitor that polls managed processes and transitions
/// runtimes into failure states on unexpected termination.
///
/// The monitor never blocks unrelated runtimes: each runtime is inspected
/// independently, and locks are never held across runtime boundaries.
pub struct HealthMonitor {
    registry: Arc<RuntimeRegistry>,
    events: Arc<EventBus>,
    interval: Duration,
    shutdown: Arc<AtomicBool>,
}

impl HealthMonitor {
    pub fn new(registry: Arc<RuntimeRegistry>, events: Arc<EventBus>, interval: Duration) -> Self {
        Self {
            registry,
            events,
            interval,
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Performs a single pass over all registered runtimes.
    pub fn check_once(&self) {
        for runtime in self.registry.list() {
            self.check_runtime(&runtime);
        }
    }

    fn check_runtime(&self, runtime: &Runtime) {
        match runtime.state() {
            RuntimeState::Starting => self.check_starting(runtime),
            RuntimeState::Running => self.check_running(runtime),
            _ => runtime.update_health(false, false, None),
        }
    }

    fn check_starting(&self, runtime: &Runtime) {
        let exited = {
            let mut process = runtime.process_mut();
            process
                .as_mut()
                .map(|process| process.poll().is_some())
                .unwrap_or(false)
        };
        if exited {
            let _ = runtime.set_state(RuntimeState::Failed);
            self.events.publish(RuntimeEvent::RuntimeFailed {
                runtime_id: runtime.id.clone(),
            });
            runtime.update_health(
                false,
                false,
                Some("process exited during startup".to_string()),
            );
            runtime.detach_process();
        } else {
            runtime.update_health(true, endpoint_available(runtime), None);
        }
    }

    fn check_running(&self, runtime: &Runtime) {
        let exited = {
            let mut process = runtime.process_mut();
            process
                .as_mut()
                .map(|process| process.poll().is_some())
                .unwrap_or(false)
        };
        if exited {
            let _ = runtime.set_state(RuntimeState::Crashed);
            self.events.publish(RuntimeEvent::RuntimeCrashed {
                runtime_id: runtime.id.clone(),
            });
            runtime.update_health(
                false,
                false,
                Some("process exited unexpectedly".to_string()),
            );
            runtime.detach_process();
        } else {
            runtime.update_health(true, endpoint_available(runtime), None);
        }
    }

    /// Runs until `request_shutdown` is called.
    pub fn run_forever(&self) {
        while !self.shutdown.load(Ordering::SeqCst) {
            self.check_once();
            std::thread::sleep(self.interval);
        }
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::model::{Engine, ResourceLimits, RuntimeCapabilities};
    use crate::runtime::process::ManagedProcess;
    use std::process::Command;
    use std::sync::Mutex;

    fn immediate_exit_command() -> Command {
        #[cfg(windows)]
        {
            let mut command = Command::new("cmd");
            command.args(["/C", "exit 1"]);
            command
        }
        #[cfg(unix)]
        {
            let mut command = Command::new("sh");
            command.args(["-c", "exit 1"]);
            command
        }
    }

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

    fn running_runtime(id: &str) -> Arc<Runtime> {
        let runtime = Arc::new(Runtime::new(
            id.to_string(),
            Engine::Chromium,
            "dummy".to_string(),
            "0.0.0".to_string(),
            None,
            None,
            None,
            RuntimeCapabilities::default(),
            ResourceLimits::default(),
            false,
            None,
            None,
        ));
        runtime.set_state_unchecked(RuntimeState::Running);
        runtime
    }

    fn monitor(registry: Arc<RuntimeRegistry>, events: Arc<EventBus>) -> HealthMonitor {
        HealthMonitor::new(registry, events, Duration::from_millis(10))
    }

    #[test]
    fn alive_process_remains_running() {
        let registry = Arc::new(RuntimeRegistry::new());
        let runtime = running_runtime("rt_alive");
        registry.register(Arc::clone(&runtime));
        let process = ManagedProcess::spawn("alive", &mut long_running_command()).unwrap();
        runtime.attach_process(process);

        let health = monitor(Arc::clone(&registry), Arc::new(EventBus::new()));
        health.check_once();
        assert_eq!(runtime.state(), RuntimeState::Running);
        health.request_shutdown();

        let mut process = runtime.process_mut();
        process.as_mut().unwrap().terminate().unwrap();
    }

    #[test]
    fn exited_process_during_startup_marks_failed() {
        let registry = Arc::new(RuntimeRegistry::new());
        let runtime = running_runtime("rt_failed");
        runtime.set_state_unchecked(RuntimeState::Starting);
        registry.register(Arc::clone(&runtime));
        let mut process = ManagedProcess::spawn("fail", &mut immediate_exit_command()).unwrap();
        assert!(process.wait_for_exit(Duration::from_secs(5)));
        runtime.attach_process(process);

        let health = monitor(Arc::clone(&registry), Arc::new(EventBus::new()));
        health.check_once();
        assert_eq!(runtime.state(), RuntimeState::Failed);
        health.request_shutdown();
    }

    #[test]
    fn exited_process_during_running_marks_crashed_and_publishes_event() {
        let registry = Arc::new(RuntimeRegistry::new());
        registry.register(Arc::clone(&running_runtime("rt_crash")));

        let events = Arc::new(EventBus::new());
        let seen = Arc::new(Mutex::new(false));
        let captured = Arc::clone(&seen);
        events.subscribe(Box::new(move |event| {
            if matches!(event, RuntimeEvent::RuntimeCrashed { .. }) {
                *captured.lock().unwrap() = true;
            }
        }));

        let runtime = registry.get("rt_crash").unwrap();
        let mut process = ManagedProcess::spawn("crash", &mut immediate_exit_command()).unwrap();
        assert!(process.wait_for_exit(Duration::from_secs(5)));
        runtime.attach_process(process);

        let health = monitor(Arc::clone(&registry), Arc::clone(&events));
        health.check_once();
        assert_eq!(runtime.state(), RuntimeState::Crashed);
        assert!(*seen.lock().unwrap());
        health.request_shutdown();
    }

    #[test]
    fn runtime_without_process_is_not_crashed() {
        let registry = Arc::new(RuntimeRegistry::new());
        registry.register(running_runtime("rt_none"));
        let health = monitor(Arc::clone(&registry), Arc::new(EventBus::new()));
        health.check_once();
        let runtime = registry.get("rt_none").unwrap();
        assert_eq!(runtime.state(), RuntimeState::Running);
        health.request_shutdown();
    }
}
