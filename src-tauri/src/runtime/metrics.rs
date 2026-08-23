//! In-process reliability & performance metrics (Stage 15).
//!
//! A std-only registry of bounded, in-memory samples. Metrics are observability
//! data, never profile configuration: they are never persisted, never cross an
//! IPC boundary automatically, and never leave the machine (local-first,
//! AGENTS.md §21). The snapshot exposed over IPC carries aggregates only.
//!
//! The process-global instance exists because launch/health/operation timings
//! originate in layers that do not otherwise share state (providers, the health
//! monitor, the automation pipeline). This is infrastructure telemetry, not the
//! forbidden global mutable *configuration* state (AGENTS.md §35): nothing reads
//! it to make decisions.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde::Serialize;

use crate::runtime::model::Engine;

/// Bounded sample capacity per collection. Old samples are dropped FIFO so a
/// long-running app cannot grow memory through metrics.
const LAUNCH_CAPACITY: usize = 128;
const OPERATION_CAPACITY: usize = 512;
const HEALTH_PASS_CAPACITY: usize = 256;

/// Cumulative security-event counters (Stage 16). Counts only — no
/// identifiers, addresses, or token material ever reaches a counter. These
/// make authorization enforcement *observable* without introducing any new
/// access-control machinery.
#[derive(Debug, Default)]
pub struct SecurityCounters {
    mcp_auth_failures: AtomicU64,
    gateway_auth_failures: AtomicU64,
    permission_denials: AtomicU64,
}

impl SecurityCounters {
    fn snapshot(&self) -> SecuritySnapshot {
        SecuritySnapshot {
            mcp_auth_failures: self.mcp_auth_failures.load(Ordering::Relaxed),
            gateway_auth_failures: self.gateway_auth_failures.load(Ordering::Relaxed),
            permission_denials: self.permission_denials.load(Ordering::Relaxed),
        }
    }
}

/// IPC-safe view of the security counters.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecuritySnapshot {
    pub mcp_auth_failures: u64,
    pub gateway_auth_failures: u64,
    pub permission_denials: u64,
}

/// One measured browser launch, split into the phases the provider controls.
#[derive(Debug, Clone)]
pub struct LaunchSample {
    pub engine: Engine,
    /// Engine resolution source (`managed` | `system` | `env`), empty when the
    /// launch failed before resolution completed.
    pub source: String,
    pub resolve_ms: u64,
    pub prepare_ms: u64,
    pub spawn_and_readiness_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone)]
struct OperationSample {
    name: String,
    duration_ms: u64,
}

/// Aggregate view of one metric family, safe for IPC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Aggregate {
    pub key: String,
    pub count: u64,
    pub min_ms: u64,
    pub max_ms: u64,
    pub last_ms: u64,
}

/// IPC-safe snapshot of everything the registry currently remembers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub launches: Vec<Aggregate>,
    pub launch_detail: Vec<SerializedLaunch>,
    pub starts: Vec<Aggregate>,
    pub operations: Vec<Aggregate>,
    pub health_pass: Option<Aggregate>,
    pub security: SecuritySnapshot,
    pub collected_at_ms: u64,
}

/// One launch rendered for IPC. Contains no identifiers beyond the engine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SerializedLaunch {
    pub engine: String,
    pub source: String,
    pub resolve_ms: u64,
    pub prepare_ms: u64,
    pub spawn_and_readiness_ms: u64,
    pub total_ms: u64,
}

#[derive(Default)]
pub struct MetricsRegistry {
    /// Provider-measured launches with phase detail (resolve/prepare/readiness).
    launches: Mutex<VecDeque<LaunchSample>>,
    /// Runtime-manager-measured total start durations per engine.
    starts: Mutex<VecDeque<(Engine, u64)>>,
    operations: Mutex<VecDeque<OperationSample>>,
    health_passes_ms: Mutex<VecDeque<u64>>,
    security: SecurityCounters,
}

impl MetricsRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a full launch measurement (success path only; failures are
    /// reported as structured errors, never silently as fast launches).
    pub fn record_launch(
        &self,
        engine: Engine,
        source: &str,
        resolve_ms: u64,
        prepare_ms: u64,
        spawn_and_readiness_ms: u64,
    ) {
        let total_ms = resolve_ms + prepare_ms + spawn_and_readiness_ms;
        push_bounded(
            &self.launches,
            LaunchSample {
                engine,
                source: source.to_string(),
                resolve_ms,
                prepare_ms,
                spawn_and_readiness_ms,
                total_ms,
            },
            LAUNCH_CAPACITY,
        );
    }

    /// Records the total wall-clock start duration measured around
    /// `provider.spawn` by the runtime manager.
    pub fn record_runtime_start(&self, engine: Engine, startup_duration_ms: u64) {
        push_bounded(&self.starts, (engine, startup_duration_ms), LAUNCH_CAPACITY);
    }

    /// Records how long an automation operation took end-to-end.
    pub fn record_operation(&self, name: &str, duration_ms: u64) {
        push_bounded(
            &self.operations,
            OperationSample {
                name: name.to_string(),
                duration_ms,
            },
            OPERATION_CAPACITY,
        );
    }

    /// Records how long one full health-monitor pass took (all probes done).
    pub fn record_health_pass(&self, started: Instant) {
        push_bounded(
            &self.health_passes_ms,
            started.elapsed().as_millis() as u64,
            HEALTH_PASS_CAPACITY,
        );
    }

    /// Records an MCP HTTP request rejected for a missing/invalid token.
    /// Never called with (or stores) the presented material.
    pub fn record_mcp_auth_failure(&self) {
        self.security
            .mcp_auth_failures
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Records a gateway WebSocket handshake/first-frame auth rejection.
    pub fn record_gateway_auth_failure(&self) {
        self.security
            .gateway_auth_failures
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Records an authorization denial on an authenticated surface (MCP tier
    /// enforcement, gateway tier enforcement).
    pub fn record_permission_denied(&self) {
        self.security
            .permission_denials
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        let launches = aggregate(
            self.launches
                .lock()
                .expect("metrics launches lock poisoned")
                .iter()
                .map(|sample| (launch_key(&sample.engine), sample.total_ms)),
        );
        let starts = aggregate(
            self.starts
                .lock()
                .expect("metrics starts lock poisoned")
                .iter()
                .map(|(engine, ms)| (engine.to_string(), *ms)),
        );
        let launch_detail = self
            .launches
            .lock()
            .expect("metrics launches lock poisoned")
            .iter()
            .rev()
            .take(32)
            .map(|sample| SerializedLaunch {
                engine: sample.engine.to_string(),
                source: sample.source.clone(),
                resolve_ms: sample.resolve_ms,
                prepare_ms: sample.prepare_ms,
                spawn_and_readiness_ms: sample.spawn_and_readiness_ms,
                total_ms: sample.total_ms,
            })
            .collect();
        let operations = aggregate(
            self.operations
                .lock()
                .expect("metrics operations lock poisoned")
                .iter()
                .map(|sample| (sample.name.clone(), sample.duration_ms)),
        );
        let health_pass = {
            let passes = self
                .health_passes_ms
                .lock()
                .expect("metrics health lock poisoned");
            if passes.is_empty() {
                None
            } else {
                aggregate(passes.iter().map(|ms| ("pass".to_string(), *ms)))
                    .into_iter()
                    .next()
            }
        };
        MetricsSnapshot {
            launches,
            launch_detail,
            starts,
            operations,
            health_pass,
            security: self.security.snapshot(),
            collected_at_ms: crate::runtime::model::now_millis(),
        }
    }
}

fn launch_key(engine: &Engine) -> String {
    engine.to_string()
}

fn aggregate(samples: impl Iterator<Item = (String, u64)>) -> Vec<Aggregate> {
    let mut grouped: HashMap<String, Vec<u64>> = HashMap::new();
    for (key, ms) in samples {
        grouped.entry(key).or_default().push(ms);
    }
    let mut aggregates: Vec<Aggregate> = grouped
        .into_iter()
        .map(|(key, values)| {
            let count = values.len() as u64;
            let min_ms = *values.iter().min().unwrap_or(&0);
            let max_ms = *values.iter().max().unwrap_or(&0);
            let last_ms = *values.last().unwrap_or(&0);
            Aggregate {
                key,
                count,
                min_ms,
                max_ms,
                last_ms,
            }
        })
        .collect();
    aggregates.sort_by(|a, b| a.key.cmp(&b.key));
    aggregates
}

fn push_bounded<T>(queue: &Mutex<VecDeque<T>>, value: T, capacity: usize) {
    let mut queue = queue.lock().expect("metrics queue lock poisoned");
    while queue.len() >= capacity {
        queue.pop_front();
    }
    queue.push_back(value);
}

/// The process-wide registry. See the module docs for why this global exists.
pub fn global() -> &'static MetricsRegistry {
    static REGISTRY: OnceLock<MetricsRegistry> = OnceLock::new();
    REGISTRY.get_or_init(MetricsRegistry::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_samples_aggregate_per_engine() {
        let registry = MetricsRegistry::new();
        registry.record_launch(Engine::Chromium, "managed", 10, 5, 100);
        registry.record_launch(Engine::Chromium, "managed", 20, 5, 200);
        registry.record_launch(Engine::Camoufox, "managed", 30, 5, 300);
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.launches.len(), 2);
        let chromium = snapshot
            .launches
            .iter()
            .find(|aggregate| aggregate.key == "chromium")
            .unwrap();
        assert_eq!(chromium.count, 2);
        assert_eq!(chromium.min_ms, 115);
        assert_eq!(chromium.max_ms, 225);
        assert_eq!(chromium.last_ms, 225);
    }

    #[test]
    fn operations_aggregate_by_name() {
        let registry = MetricsRegistry::new();
        registry.record_operation("navigate", 120);
        registry.record_operation("navigate", 80);
        registry.record_operation("snapshot", 40);
        let snapshot = registry.snapshot();
        let navigate = snapshot
            .operations
            .iter()
            .find(|aggregate| aggregate.key == "navigate")
            .unwrap();
        assert_eq!(navigate.count, 2);
        assert_eq!(navigate.min_ms, 80);
    }

    #[test]
    fn health_passes_are_recorded_once_measured() {
        let registry = MetricsRegistry::new();
        assert!(registry.snapshot().health_pass.is_none());
        registry.record_health_pass(Instant::now());
        let snapshot = registry.snapshot();
        let pass = snapshot.health_pass.unwrap();
        assert_eq!(pass.count, 1);
    }

    #[test]
    fn runtime_starts_aggregate_per_engine() {
        let registry = MetricsRegistry::new();
        registry.record_runtime_start(Engine::Chromium, 900);
        registry.record_runtime_start(Engine::Chromium, 1500);
        let snapshot = registry.snapshot();
        let chromium = snapshot
            .starts
            .iter()
            .find(|aggregate| aggregate.key == "chromium")
            .unwrap();
        assert_eq!(chromium.count, 2);
        assert_eq!(chromium.min_ms, 900);
        assert_eq!(chromium.last_ms, 1500);
    }

    #[test]
    fn rings_stay_bounded() {
        let registry = MetricsRegistry::new();
        for index in 0..(OPERATION_CAPACITY + 50) {
            registry.record_operation("op", index as u64);
        }
        let snapshot = registry.snapshot();
        let op = snapshot
            .operations
            .iter()
            .find(|aggregate| aggregate.key == "op")
            .unwrap();
        assert_eq!(op.count, OPERATION_CAPACITY as u64);
    }

    #[test]
    fn snapshot_is_ipc_serializable() {
        let registry = MetricsRegistry::new();
        registry.record_launch(Engine::Gecko, "system", 1, 2, 3);
        let json = serde_json::to_value(registry.snapshot()).unwrap();
        assert_eq!(json["launchDetail"][0]["engine"], "gecko");
        assert_eq!(json["launchDetail"][0]["totalMs"], 6);
    }

    #[test]
    fn security_counters_accumulate_and_serialize() {
        let registry = MetricsRegistry::new();
        let snapshot = registry.snapshot();
        assert_eq!(snapshot.security.mcp_auth_failures, 0);
        assert_eq!(snapshot.security.gateway_auth_failures, 0);
        assert_eq!(snapshot.security.permission_denials, 0);

        registry.record_mcp_auth_failure();
        registry.record_mcp_auth_failure();
        registry.record_gateway_auth_failure();
        registry.record_permission_denied();

        let json = serde_json::to_value(registry.snapshot()).unwrap();
        assert_eq!(json["security"]["mcpAuthFailures"], 2);
        assert_eq!(json["security"]["gatewayAuthFailures"], 1);
        assert_eq!(json["security"]["permissionDenials"], 1);
    }
}
