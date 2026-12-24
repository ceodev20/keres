//! Long-run stability soak (Stage 15).
//!
//! Spawns one headless runtime per resolvable engine, drives the full
//! automation contract in cycles for a bounded
//! duration, samples child-process memory, and asserts:
//!
//! - every runtime stays alive and operations keep succeeding,
//! - child memory growth stays inside a generous leak bound,
//! - PID records are removed by cleanup (no orphan-sweep leftovers).
//!
//! Env gates: `KERES_TEST_SOAK=1` to run, `KERES_TEST_SOAK_SECS` to override
//! the duration (default 90 s), `KERES_TEST_SOAK_MAX_GROWTH_KB` for the memory
//! bound (default 300_000 KB — coarse on purpose: this catches leaks, it does
//! not budget precise footprints).

use std::time::{Duration, Instant};

use crate::engines::chromium::provider::ChromiumProvider;
use crate::engines::gecko::camoufox::provider::CamoufoxProvider;
use crate::engines::gecko::provider::GeckoProvider;
use crate::runtime::model::{Engine, ResourceLimits, RuntimeConfig};
use crate::runtime::provider::RuntimeProvider;

const DEFAULT_SOAK_SECS: u64 = 90;
const DEFAULT_MAX_GROWTH_KB: u64 = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemorySampleKb(pub u64);

/// Child RSS via the OS task list. Windows parses `tasklist` CSV; Unix reads
/// `/proc/<pid>/stat` resident pages.
fn sample_memory(pid: u32) -> Option<MemorySampleKb> {
    #[cfg(windows)]
    {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()?;
        let line = String::from_utf8_lossy(&output.stdout);
        let first = line.lines().next()?.trim();
        if !first.starts_with('"') {
            return None;
        }
        // "chrome.exe","123","Console","1","123,456 K"
        let mem_field = first.split('"').nth(9)?;
        let digits: String = mem_field.chars().filter(|c| c.is_ascii_digit()).collect();
        digits.parse::<u64>().ok().map(MemorySampleKb)
    }
    #[cfg(unix)]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // rss is the 24th field in kilobytes... actually pages; page size 4 KiB
        // on the platforms Keres supports today.
        let after_comm = stat.rsplit(')').next()?.trim_start();
        let fields: Vec<&str> = after_comm.split_whitespace().collect();
        let rss_pages: u64 = fields.get(21)?.parse().ok()?;
        Some(MemorySampleKb(rss_pages * 4))
    }
}

struct SoakRuntime {
    engine: Engine,
    /// The live child. Held for the soak's duration: dropping a
    /// `ManagedProcess` kills its tree, so this must outlive every cycle.
    process: crate::runtime::process::ManagedProcess,
    endpoint: crate::runtime::model::RuntimeEndpoint,
}

impl SoakRuntime {
    fn pid(&self) -> u32 {
        self.process.pid
    }
}

enum AnyProvider {
    Chromium(ChromiumProvider),
    Gecko(GeckoProvider),
    Camoufox(CamoufoxProvider),
}

impl AnyProvider {
    fn spawn(
        &self,
        config: &RuntimeConfig,
    ) -> Result<crate::runtime::provider::SpawnedRuntime, crate::errors::KeresError> {
        match self {
            Self::Chromium(provider) => provider.spawn(config),
            Self::Gecko(provider) => provider.spawn(config),
            Self::Camoufox(provider) => provider.spawn(config),
        }
    }
    fn cleanup(&self, runtime_id: &str) {
        match self {
            Self::Chromium(provider) => provider.cleanup(runtime_id),
            Self::Gecko(provider) => provider.cleanup(runtime_id),
            Self::Camoufox(provider) => provider.cleanup(runtime_id),
        }
    }
    fn pid_file_dir(&self) -> std::path::PathBuf {
        match self {
            Self::Chromium(provider) => provider.manager().pid_file_dir(),
            Self::Gecko(provider) => provider.manager().pid_file_dir(),
            Self::Camoufox(provider) => provider.manager().pid_file_dir(),
        }
    }
}

#[test]
fn soak_keeps_concurrent_runtimes_stable() {
    if std::env::var_os("KERES_TEST_SOAK").is_none() {
        eprintln!("skipping: set KERES_TEST_SOAK=1 to run the stability soak");
        return;
    }
    let duration = std::env::var("KERES_TEST_SOAK_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_SOAK_SECS);
    let max_growth_kb = std::env::var("KERES_TEST_SOAK_MAX_GROWTH_KB")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(DEFAULT_MAX_GROWTH_KB);
    let temp = tempfile::tempdir().expect("soak tempdir");
    // Engines resolve from the managed runtime root (lab convention) so
    // Camoufox — which has no system-discovery fallback — is reachable.
    let runtime_dir = match std::env::var(crate::lab::runner::ENV_LAB_RUNTIME_DIR) {
        Ok(dir) if !dir.trim().is_empty() => std::path::PathBuf::from(dir),
        _ => crate::mcp::stdio_proxy::mirrored_app_data_dir()
            .map(|dir| dir.join("runtimes"))
            .unwrap_or_else(|| temp.path().to_path_buf()),
    };

    let candidates: Vec<(Engine, AnyProvider)> = vec![
        (
            Engine::Chromium,
            AnyProvider::Chromium(ChromiumProvider::new(runtime_dir.clone())),
        ),
        (
            Engine::Gecko,
            AnyProvider::Gecko(GeckoProvider::new(runtime_dir.clone())),
        ),
        (
            Engine::Camoufox,
            AnyProvider::Camoufox(CamoufoxProvider::new(runtime_dir)),
        ),
    ];

    let mut runtimes: Vec<(usize, SoakRuntime)> = Vec::new();
    let mut providers: Vec<AnyProvider> = Vec::new();
    for (index, (engine, provider)) in candidates.into_iter().enumerate() {
        let config = RuntimeConfig {
            runtime_id: format!("rt_soak_{index}"),
            engine,
            profile_id: None,
            profile_data_dir: None,
            proxy_url: None,
            headless: true,
            startup_url: None,
            environment: None,
            downloads_dir: None,
            chromium_browser: None,
            resource_limits: ResourceLimits::default(),
        };
        match provider.spawn(&config) {
            Ok(mut spawned) => {
                assert!(
                    spawned.process.is_alive(),
                    "soak runtime died immediately; never fake success"
                );
                let endpoint = spawned
                    .endpoint
                    .expect("soak spawn must expose an endpoint");
                providers.push(provider);
                runtimes.push((
                    index,
                    SoakRuntime {
                        engine,
                        process: spawned.process,
                        endpoint,
                    },
                ));
            }
            Err(error) => {
                eprintln!("soak: skipping {engine} (spawn failed: {})", error.message);
                provider.cleanup(&format!("rt_soak_{index}"));
            }
        }
    }
    assert!(
        !runtimes.is_empty(),
        "no engine resolvable for the soak; install one or set KERES_*_PATH"
    );

    // Baseline memory sample after a short warmup so first-cycle allocations
    // do not count as growth.
    std::thread::sleep(Duration::from_secs(5));
    let mut baselines = std::collections::HashMap::new();
    for (index, runtime) in &runtimes {
        if let Some(sample) = sample_memory(runtime.pid()) {
            baselines.insert(*index, sample);
        }
    }

    let deadline = Instant::now() + Duration::from_secs(duration.max(10));
    let mut cycle = 0usize;
    while Instant::now() < deadline {
        for (index, runtime) in &runtimes {
            assert!(
                sample_memory(runtime.pid()).is_some(),
                "runtime {index} ({}) died mid-soak",
                runtime.engine
            );
            // Full automation contract each cycle: navigation, input,
            // evaluation, snapshot, screenshot, cookies.
            crate::engines::common::live_automation::run_automation_contract(
                runtime.engine,
                &runtime.endpoint,
            )
            .unwrap_or_else(|error| {
                panic!(
                    "automation contract failed on cycle {cycle} for {} ({index}): {error:?}",
                    runtime.engine
                )
            });
        }
        cycle += 1;
    }

    // Final memory comparison against the warm baseline.
    let mut worst_growth_kb = 0u64;
    for (index, runtime) in &runtimes {
        if let (Some(baseline), Some(final_sample)) =
            (baselines.get(index), sample_memory(runtime.pid()))
        {
            let growth = final_sample.0.saturating_sub(baseline.0);
            worst_growth_kb = worst_growth_kb.max(growth);
            println!(
                "soak: {} (rt_{index}) memory {} KB -> {} KB (growth {growth} KB)",
                runtime.engine, baseline.0, final_sample.0
            );
            assert!(
                growth <= max_growth_kb,
                "{} grew {growth} KB over {cycle} cycles (bound {max_growth_kb} KB)",
                runtime.engine
            );
        }
    }

    // Explicit teardown: terminate the tree, then clean scratch + PID records.
    // No orphan sweep input may survive a clean stop.
    for ((index, runtime), provider) in runtimes.iter_mut().zip(providers.iter()) {
        let _ = runtime.process.terminate();
        provider.cleanup(&format!("rt_soak_{index}"));
        let dir = provider.pid_file_dir();
        assert!(
            !dir.join(format!("rt_soak_{index}.pid.json")).exists(),
            "cleanup left a PID record behind for rt_soak_{index}"
        );
    }

    println!("soak: completed {cycle} contract cycles, worst growth {worst_growth_kb} KB");
}
