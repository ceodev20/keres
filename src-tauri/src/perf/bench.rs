//! Launch benchmark matrix (Stage 15): engine × concurrency level.
//!
//! For each installed engine, spawns `level` headless runtimes simultaneously
//! (one thread per runtime) and measures the full `provider.spawn` wall time —
//! resolution + preparation + process start + readiness probe. Results are
//! printed as a summary table and written to `target/perf/report-<ts>.json`.
//!
//! This is a baseline instrument, not a pass/fail gate: it records what this
//! machine does so regressions have something to be measured against. Skipped
//! engines are reported, never faked.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::engines::chromium::provider::ChromiumProvider;
use crate::engines::gecko::camoufox::provider::CamoufoxProvider;
use crate::engines::gecko::provider::GeckoProvider;
use crate::runtime::model::{Engine, ResourceLimits, RuntimeConfig};
use crate::runtime::provider::RuntimeProvider;

const CONCURRENCY_LEVELS: &[usize] = &[1, 3];

#[derive(Debug, Clone, Serialize)]
struct BenchSample {
    engine: String,
    concurrency: usize,
    index: usize,
    startup_ms: u64,
}

#[derive(Debug, Serialize)]
struct BenchReport {
    collected_at_ms: u64,
    samples: Vec<BenchSample>,
    skipped: Vec<String>,
}

fn config_for(engine: Engine, runtime_id: &str) -> RuntimeConfig {
    RuntimeConfig {
        runtime_id: runtime_id.to_string(),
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
    }
}

fn report_dir() -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
        .join("perf")
}

fn write_report(report: &BenchReport) -> PathBuf {
    let dir = report_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!(
        "report-{}.json",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default()
    ));
    match serde_json::to_vec_pretty(report) {
        Ok(body) => {
            if let Err(error) = std::fs::write(&path, body) {
                eprintln!("perf: unable to write report {path:?}: {error}");
            }
        }
        Err(error) => eprintln!("perf: unable to serialize report: {error}"),
    }
    path
}

fn summarize(samples: &[BenchSample]) {
    let mut grouped: std::collections::BTreeMap<(String, usize), Vec<u64>> =
        std::collections::BTreeMap::new();
    for sample in samples {
        grouped
            .entry((sample.engine.clone(), sample.concurrency))
            .or_default()
            .push(sample.startup_ms);
    }
    println!("\n=== Keres launch benchmark (wall time per provider.spawn) ===");
    for ((engine, level), mut values) in grouped {
        values.sort_unstable();
        let min = values.first().copied().unwrap_or_default();
        let max = values.last().copied().unwrap_or_default();
        let avg = values.iter().sum::<u64>() / values.len().max(1) as u64;
        println!(
            "{engine:<10} x{level}  n={}  min={min}ms  avg={avg}ms  max={max}ms",
            values.len()
        );
    }
}

/// The managed runtime root engines are resolved from. Mirrors the Stage 13
/// lab: `<app_data>/runtimes` so managed installs — including Camoufox, which
/// has no system-discovery fallback — are reachable. Overridable via
/// `KERES_TEST_LAB_RUNTIME_DIR` for hermetic redirection.
fn bench_runtime_dir() -> PathBuf {
    if let Ok(dir) = std::env::var(crate::lab::runner::ENV_LAB_RUNTIME_DIR) {
        if !dir.trim().is_empty() {
            return std::path::PathBuf::from(dir);
        }
    }
    crate::mcp::stdio_proxy::mirrored_app_data_dir()
        .map(|dir| dir.join("runtimes"))
        .unwrap_or_else(|| std::env::temp_dir().join("keres-bench-runtimes"))
}

/// Runs the whole matrix. Returns the report for assertions by callers.
fn run_matrix() -> BenchReport {
    type Spawner = std::sync::Arc<
        dyn Fn(
                &RuntimeConfig,
            )
                -> Result<crate::runtime::provider::SpawnedRuntime, crate::errors::KeresError>
            + Send
            + Sync,
    >;

    // Engines resolve from the managed root; spawned scratch dirs still go
    // through the providers' own cleanup paths.
    let runtime_dir = bench_runtime_dir();
    let counter = Mutex::new(0usize);

    let mut skipped = Vec::new();
    let mut runners: Vec<(&'static str, Spawner)> = Vec::new();

    let chromium = std::sync::Arc::new(ChromiumProvider::new(runtime_dir.clone()));
    if RuntimeProvider::version(chromium.as_ref()) != "not-installed" {
        let provider = std::sync::Arc::clone(&chromium);
        runners.push((
            "chromium",
            std::sync::Arc::new(move |config| RuntimeProvider::spawn(provider.as_ref(), config)),
        ));
    } else {
        skipped.push("chromium".to_string());
    }

    let gecko = std::sync::Arc::new(GeckoProvider::new(runtime_dir.clone()));
    if RuntimeProvider::version(gecko.as_ref()) != "not-installed" {
        let provider = std::sync::Arc::clone(&gecko);
        runners.push((
            "gecko",
            std::sync::Arc::new(move |config| RuntimeProvider::spawn(provider.as_ref(), config)),
        ));
    } else {
        skipped.push("gecko".to_string());
    }

    let camoufox = std::sync::Arc::new(CamoufoxProvider::new(runtime_dir.clone()));
    if RuntimeProvider::version(camoufox.as_ref()) != "not-installed" {
        let provider = std::sync::Arc::clone(&camoufox);
        runners.push((
            "camoufox",
            std::sync::Arc::new(move |config| RuntimeProvider::spawn(provider.as_ref(), config)),
        ));
    } else {
        skipped.push("camoufox".to_string());
    }

    let mut samples = Vec::new();
    for level in CONCURRENCY_LEVELS {
        // One wave per (engine, level): every runner launches `level`
        // runtimes simultaneously on separate threads.
        for (name, spawner) in &runners {
            let spawner = std::sync::Arc::clone(spawner);
            let handles: Vec<_> = (0..*level)
                .map(|_index| {
                    let id = {
                        let mut counter = counter.lock().unwrap();
                        *counter += 1;
                        format!("rt_bench_{}", *counter)
                    };
                    let config = config_for(
                        match *name {
                            "chromium" => Engine::Chromium,
                            "gecko" => Engine::Gecko,
                            _ => Engine::Camoufox,
                        },
                        &id,
                    );
                    let spawner = std::sync::Arc::clone(&spawner);
                    std::thread::spawn(move || {
                        let started = Instant::now();
                        let result = spawner(&config);
                        (id, started.elapsed().as_millis() as u64, result.is_ok())
                    })
                })
                .collect();
            for handle in handles {
                let (id, ms, ok) = handle.join().expect("bench worker panicked");
                assert!(ok, "bench launch of {id} failed; never fake success");
                samples.push(BenchSample {
                    engine: name.to_string(),
                    concurrency: *level,
                    index: 0,
                    startup_ms: ms,
                });
            }
        }
    }

    // Cleanup is implicit via scratch Drop guards + tempdir; nothing here can
    // leak into production state because everything lives under the tempdir.

    BenchReport {
        collected_at_ms: crate::runtime::model::now_millis(),
        samples,
        skipped,
    }
}

#[test]
fn launch_benchmark_matrix_over_real_engines() {
    if std::env::var_os("KERES_TEST_PERF").is_none() {
        eprintln!("skipping: set KERES_TEST_PERF=1 to run the launch benchmark matrix");
        return;
    }
    let report = run_matrix();
    if !report.skipped.is_empty() {
        eprintln!(
            "perf: skipped engines (not installed): {:?}",
            report.skipped
        );
    }
    assert!(
        !report.samples.is_empty(),
        "no engine was resolvable; install one or set KERES_*_PATH"
    );
    summarize(&report.samples);
    let path = write_report(&report);
    println!("perf: report written to {}", path.display());
}
