//! Live matrix orchestration (test-only).
//!
//! Spawns throwaway headless runtimes through the production providers,
//! measures them through the same sessions/Automation API everything else
//! uses, and produces a [`LabReport`]. This module is compiled only for
//! tests; it never ships and never touches production profiles.

#![cfg(test)]

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::automation::model::NavigationWaitUntil;
use crate::engines::chromium::capabilities::chromium_capability_matrix;
use crate::engines::chromium::provider::ChromiumProvider;
use crate::engines::common::live_automation;
use crate::engines::gecko::camoufox::capabilities::camoufox_capability_matrix;
use crate::engines::gecko::camoufox::provider::CamoufoxProvider;
use crate::engines::gecko::capabilities::gecko_capability_matrix;
use crate::engines::gecko::provider::GeckoProvider;
use crate::errors::{ErrorCategory, KeresError};
use crate::fingerprint::manifest::EnvironmentManifest;
use crate::lab::baseline::BaselineStore;
use crate::lab::collect;
use crate::lab::factory;
use crate::lab::fixtures::FixtureServer;
use crate::lab::identity;
use crate::lab::matrix::{expand, MatrixCell};
use crate::lab::model::{LabCheck, LabReport, LabRunMetadata, LabStatus, Severity, SuiteResult};
use crate::lab::probes;
use crate::lab::suites;
use crate::runtime::model::{Engine, ResourceLimits, RuntimeConfig};
use crate::runtime::provider::RuntimeProvider;

const ISOLATION_COOKIE_NAME: &str = "keres_lab";
const ISOLATION_COOKIE_VALUE: &str = "iso1";

/// Env override for the runtime root the lab resolves engines from.
pub const ENV_LAB_RUNTIME_DIR: &str = "KERES_TEST_LAB_RUNTIME_DIR";

/// The runtime root used to resolve engine installations: the production
/// `<app_data>/runtimes` directory (so managed installs — including Camoufox,
/// which has no system-discovery fallback — are visible), overridable for
/// hermetic redirection. The lab only *reads* installed runtimes from here;
/// spawned scratch directories are cleaned up by each provider.
fn lab_runtime_dir() -> std::path::PathBuf {
    if let Ok(dir) = std::env::var(ENV_LAB_RUNTIME_DIR) {
        if !dir.trim().is_empty() {
            return std::path::PathBuf::from(dir);
        }
    }
    crate::mcp::stdio_proxy::mirrored_app_data_dir()
        .map(|dir| dir.join("runtimes"))
        .unwrap_or_else(|| std::env::temp_dir().join("keres-lab-runtimes"))
}

enum LabProvider {
    Chromium(ChromiumProvider),
    Gecko(GeckoProvider),
    Camoufox(CamoufoxProvider),
}

impl LabProvider {
    fn new(cell: &MatrixCell, runtime_dir: std::path::PathBuf) -> Self {
        match cell.engine {
            Engine::Chromium => Self::Chromium(ChromiumProvider::new(runtime_dir)),
            Engine::Gecko => Self::Gecko(GeckoProvider::new(runtime_dir)),
            Engine::Camoufox => Self::Camoufox(CamoufoxProvider::new(runtime_dir)),
        }
    }

    /// The resolved engine version, or `None` when no runtime can be found on
    /// this machine (the caller skips the cell instead of faking results).
    fn version(&self) -> Option<String> {
        let version = match self {
            Self::Chromium(provider) => provider.version(),
            Self::Gecko(provider) => provider.version(),
            Self::Camoufox(provider) => provider.version(),
        };
        (version != "not-installed").then_some(version)
    }

    fn capabilities(&self) -> crate::engines::core::capabilities::EngineCapabilities {
        match self {
            Self::Chromium(_) => chromium_capability_matrix(),
            Self::Gecko(_) => gecko_capability_matrix(),
            Self::Camoufox(_) => camoufox_capability_matrix(),
        }
    }

    fn spawn(
        &self,
        runtime_id: &str,
        manifest: &EnvironmentManifest,
    ) -> Result<crate::runtime::provider::SpawnedRuntime, KeresError> {
        let config = RuntimeConfig {
            runtime_id: runtime_id.to_string(),
            engine: self.family(),
            profile_id: None,
            profile_data_dir: None,
            proxy_url: None,
            headless: true,
            startup_url: None,
            environment: Some(manifest.clone()),
            downloads_dir: None,
            chromium_browser: None,
            resource_limits: ResourceLimits::default(),
        };
        let spawned = match self {
            Self::Chromium(provider) => provider.spawn(&config),
            Self::Gecko(provider) => provider.spawn(&config),
            Self::Camoufox(provider) => provider.spawn(&config),
        }?;
        Ok(spawned)
    }

    fn cleanup(&self, runtime_id: &str) {
        match self {
            Self::Chromium(provider) => provider.cleanup(runtime_id),
            Self::Gecko(provider) => provider.cleanup(runtime_id),
            Self::Camoufox(provider) => provider.cleanup(runtime_id),
        }
    }

    fn family(&self) -> Engine {
        match self {
            Self::Chromium(provider) => provider.family(),
            Self::Gecko(provider) => provider.family(),
            Self::Camoufox(provider) => provider.family(),
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Runs the full engine-matrix suite for one cell: browser API checks,
/// declared-vs-observed identity conformance, network reachability, and the
/// Stage 10 automation contract.
fn run_cell_suite(
    cell: &MatrixCell,
    provider: &LabProvider,
    manifest: &EnvironmentManifest,
    server: &FixtureServer,
) -> Result<SuiteResult, KeresError> {
    let started = Instant::now();
    let started_at_ms = now_ms();
    let runtime_id = format!("lab_{}", cell.seed.replace('-', "_"));

    let mut spawned = provider.spawn(&runtime_id, manifest)?;
    let endpoint = spawned.endpoint.clone().ok_or_else(|| {
        KeresError::engine_startup_failed("live lab runtime produced no endpoint")
    })?;
    let session = crate::engines::protocol::session_for(cell.engine, &endpoint)?;

    let outcome = (|| -> Result<Vec<LabCheck>, KeresError> {
        let native_id = {
            let pages = session.list_pages()?;
            match pages.first() {
                Some(page) => page.native_id.clone(),
                None => session.create_page()?.native_id,
            }
        };

        // All measurement happens against the fixture origin so cookies and
        // fetch have a deterministic HTTP context.
        let blank = server.url("/lab/blank");
        let navigation = session.navigate(&native_id, &blank, NavigationWaitUntil::Load)?;
        if navigation.status != crate::automation::model::NavigationStatus::Completed {
            return Err(KeresError::internal(format!(
                "fixture navigation did not complete: {:?}",
                navigation.status
            )));
        }

        let measurements = collect::measure(session.as_ref(), &native_id)?;
        let mut checks = suites::api_checks(&measurements);
        checks.extend(identity::analyze(
            cell.engine,
            &provider.capabilities(),
            manifest,
            &measurements,
        ));

        let fetch_result =
            collect::run_probe(session.as_ref(), &native_id, &probes::network_fetch(&blank))?;
        checks.push(suites::network_check(&fetch_result));

        Ok(checks)
    })();

    // The measurement session MUST be fully closed before the automation
    // contract opens its own: stock Gecko's BiDi RemoteAgent allows exactly
    // one active session per runtime ("Maximum number of active sessions").
    session.close();
    let outcome = match outcome {
        Ok(mut checks) => {
            // Stage 10 automation contract rides the same runtime so interface
            // health lands in the same report (vision §33–34) — on its own
            // fresh session.
            checks.push(
                match live_automation::run_automation_contract(cell.engine, &endpoint) {
                    Ok(()) => LabCheck::new(
                        "automation.contract",
                        "automation",
                        LabStatus::Pass,
                        Severity::Info,
                    )
                    .with_detail("Stage 10 cross-engine contract passed"),
                    Err(error) => LabCheck::new(
                        "automation.contract",
                        "automation",
                        LabStatus::Fail,
                        Severity::High,
                    )
                    .with_detail(format!("automation contract failed: {error}")),
                },
            );
            Ok(checks)
        }
        Err(error) => Err(error),
    };

    let _ = spawned.process.terminate();
    provider.cleanup(&runtime_id);

    outcome.map(|checks| SuiteResult {
        suite_id: "matrix".to_string(),
        engine: cell.engine,
        engine_version: provider.version().unwrap_or_else(|| "unknown".into()),
        duration_ms: started.elapsed().as_millis() as u64,
        started_at_ms,
        checks,
    })
}

/// Cross-profile cookie isolation for one engine (vision §30): runtime B must
/// never observe runtime A's fixture cookie.
fn run_isolation_suite(
    cell: &MatrixCell,
    provider: &LabProvider,
    manifest: &EnvironmentManifest,
    server: &FixtureServer,
) -> Result<SuiteResult, KeresError> {
    let started = Instant::now();
    let started_at_ms = now_ms();
    let id_a = format!("lab_iso_a_{}", cell.seed.replace('-', "_"));
    let id_b = format!("lab_iso_b_{}", cell.seed.replace('-', "_"));

    // The two runtimes are exercised STRICTLY sequentially: BiDi runtimes
    // (Gecko/Camoufox) allow exactly one active session each, and the cookie
    // persists in runtime A's profile directory on disk after it is stopped —
    // which is precisely the state isolation must hold across.
    let phase_a = || -> Result<String, KeresError> {
        let mut spawned_a = provider.spawn(&id_a, manifest)?;
        let endpoint_a = spawned_a.endpoint.clone().ok_or_else(|| {
            KeresError::engine_startup_failed("isolation runtime A produced no endpoint")
        })?;
        let session_a = crate::engines::protocol::session_for(cell.engine, &endpoint_a)?;
        let page_a = ensure_page(session_a.as_ref())?;

        // Set the cookie inside runtime A only.
        let set_url = server.url(&format!(
            "/lab/set-cookie?name={ISOLATION_COOKIE_NAME}&value={ISOLATION_COOKIE_VALUE}"
        ));
        session_a.navigate(&page_a, &set_url, NavigationWaitUntil::Load)?;
        session_a.navigate(
            &page_a,
            &server.url("/lab/read-cookie"),
            NavigationWaitUntil::Load,
        )?;
        let raw = collect::run_probe(session_a.as_ref(), &page_a, probes::COOKIE_READ)?;
        session_a.close();
        let _ = spawned_a.process.terminate();
        Ok(raw
            .get("cookie")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string())
    };

    let jar_a = match phase_a() {
        Ok(jar) => jar,
        Err(error) => {
            provider.cleanup(&id_a);
            provider.cleanup(&id_b);
            return Err(error);
        }
    };

    let phase_b = || -> Result<Vec<LabCheck>, KeresError> {
        let mut spawned_b = provider.spawn(&id_b, manifest)?;
        let endpoint_b = spawned_b.endpoint.clone().ok_or_else(|| {
            KeresError::engine_startup_failed("isolation runtime B produced no endpoint")
        })?;
        let session_b = crate::engines::protocol::session_for(cell.engine, &endpoint_b)?;
        let page_b = ensure_page(session_b.as_ref())?;

        session_b.navigate(
            &page_b,
            &server.url("/lab/read-cookie"),
            NavigationWaitUntil::Load,
        )?;
        let raw = collect::run_probe(session_b.as_ref(), &page_b, probes::COOKIE_READ)?;

        session_b.close();
        let _ = spawned_b.process.terminate();

        Ok(vec![suites::isolation_check(
            ISOLATION_COOKIE_NAME,
            ISOLATION_COOKIE_VALUE,
            Some(jar_a.as_str()),
            raw.get("cookie")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default(),
        )])
    };

    let outcome = phase_b();

    provider.cleanup(&id_a);
    provider.cleanup(&id_b);

    outcome.map(|checks| SuiteResult {
        suite_id: "matrix.isolation".to_string(),
        engine: cell.engine,
        engine_version: provider.version().unwrap_or_else(|| "unknown".into()),
        duration_ms: started.elapsed().as_millis() as u64,
        started_at_ms,
        checks,
    })
}

fn ensure_page(
    session: &dyn crate::engines::protocol::automation::AutomationSession,
) -> Result<String, KeresError> {
    let pages = session.list_pages()?;
    Ok(match pages.first() {
        Some(page) => page.native_id.clone(),
        None => session.create_page()?.native_id,
    })
}

fn metadata() -> LabRunMetadata {
    LabRunMetadata {
        schema_version: crate::lab::LAB_SCHEMA_VERSION,
        keres_version: env!("CARGO_PKG_VERSION").to_string(),
        os: crate::platform::os().to_string(),
        arch: crate::platform::arch().to_string(),
        suite_versions: [
            ("matrix".to_string(), 1),
            ("matrix.isolation".to_string(), 1),
        ]
        .into_iter()
        .collect(),
    }
}

/// Runs every resolvable matrix cell and assembles the report. Baselines load
/// from `KERES_TEST_LAB_BASELINE_DIR` when set (first run saves instead).
pub fn run_matrix(server: &FixtureServer) -> Result<(LabReport, usize), KeresError> {
    let filter = std::env::var(crate::lab::ENV_LAB_ENGINES).ok();
    let cells = expand(filter.as_deref())?;
    // Engines resolve from the production managed-install location (Camoufox
    // has no system-discovery fallback); override with
    // KERES_TEST_LAB_RUNTIME_DIR for hermetic redirection.
    let runtime_root = lab_runtime_dir();
    let mut skipped = 0usize;

    let mut report = LabReport::new(metadata());
    let baselines = std::env::var("KERES_TEST_LAB_BASELINE_DIR").ok();

    for cell in &cells {
        let provider = LabProvider::new(cell, runtime_root.clone());
        let Some(version) = provider.version() else {
            skipped += 1;
            eprintln!(
                "[lab] skipping {}: no runtime resolvable on this machine",
                cell.label()
            );
            continue;
        };
        let _ = version;
        let manifest =
            factory::with_declared_graphics(factory::test_manifest(cell.engine, &cell.seed));

        let suite = run_cell_suite(cell, &provider, &manifest, server)?;
        record_baseline(&mut report, &suite, baselines.as_deref());
        report.ingest(suite);

        let isolation = run_isolation_suite(cell, &provider, &manifest, server)?;
        record_baseline(&mut report, &isolation, baselines.as_deref());
        report.ingest(isolation);
    }

    report.finalize();
    Ok((report, skipped))
}

fn record_baseline(report: &mut LabReport, suite: &SuiteResult, dir: Option<&str>) {
    let Some(dir) = dir else { return };
    match BaselineStore::new(dir).load_or_save(suite) {
        Ok(regressions) => {
            if !regressions.is_empty() {
                eprintln!(
                    "[lab] {} regressions detected for {}/{}",
                    regressions.len(),
                    suite.suite_id,
                    suite.engine
                );
                let mut all = std::mem::take(&mut report.regressions);
                all.extend(regressions);
                report.set_regressions(all);
            }
        }
        Err(error) if error.category == ErrorCategory::Lab => {
            eprintln!("[lab] baseline handling note: {error}");
        }
        Err(error) => eprintln!("[lab] baseline diff failed: {error}"),
    }
}
