//! Dev-only runtime provider used to exercise the runtime lifecycle, crash
//! detection, and cleanup end-to-end before real engines exist (Stage 4+).
//!
//! This provider is compiled only in debug builds and is never shipped. It
//! spawns a real throwaway OS process so the Process Manager is genuinely
//! tested, but it exposes no real browser protocol, so its endpoint is `None`.

use std::process::Command;

use crate::errors::KeresError;
use crate::runtime::model::{Engine, RuntimeCapabilities, RuntimeConfig};
use crate::runtime::process::ManagedProcess;
use crate::runtime::provider::{RuntimeProvider, SpawnedRuntime};

pub struct DummyProvider;

impl RuntimeProvider for DummyProvider {
    fn id(&self) -> &str {
        "dummy"
    }

    fn family(&self) -> Engine {
        Engine::Chromium
    }

    fn version(&self) -> String {
        "0.0.0-dev".to_string()
    }

    fn capabilities(&self) -> RuntimeCapabilities {
        RuntimeCapabilities {
            protocol: "dummy".to_string(),
            ..RuntimeCapabilities::default()
        }
    }

    fn spawn(&self, config: &RuntimeConfig) -> Result<SpawnedRuntime, KeresError> {
        let mut command = long_running_command();
        let _ = config;
        let process = ManagedProcess::spawn("dummy-runtime", &mut command)?;
        Ok(SpawnedRuntime {
            process,
            endpoint: None,
        })
    }
}

fn long_running_command() -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", "ping -n 2147483647 127.0.0.1 > nul"]);
        command
    }
    #[cfg(unix)]
    {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 2147483647"]);
        command
    }
}
