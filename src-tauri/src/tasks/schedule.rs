//! Task schedules (Stage 24).
//!
//! A schedule answers WHEN a task becomes eligible; it never describes WHAT
//! the task does or HOW it executes. One schedule per task, embedded in
//! `task.json` (ADR-029): no orphan schedules, atomic with the definition,
//! portable by construction.
//!
//! Timezone model: the IANA name is preserved verbatim (never discarded) and
//! wall-clock math runs at the stored `utc_offset_minutes`. A future
//! DST-aware engine (server stage) reinterprets the same persisted name with
//! full zone rules; desktop v1 documents this boundary honestly instead of
//! pretending at DST correctness without a zone database.

use serde::{Deserialize, Serialize};

pub const SCHEDULE_SCHEMA_VERSION: u32 = 1;

/// Fastest allowed recurrence. Guards against schedule bombs
/// (`every minute` + retries) per SCHEDULER_ARCHITECTURE §108–109.
pub const MIN_RECURRING_INTERVAL_MS: u64 = 5 * 60 * 1000;
/// Default late-wake tolerance before an occurrence counts as missed (§66).
pub const MISFIRE_GRACE_MS_DEFAULT: u64 = 15 * 60 * 1000;
/// Default catch-up after an outage: re-run once, never flood (§64–65).
pub const MAX_CATCH_UP_DEFAULT: u32 = 1;
/// Scanner cadence for due schedules (task dispatch itself stays at 200ms).
pub const SCHEDULE_SCAN_INTERVAL_MS: u64 = 5_000;

/// Schedule vocabulary v1. `Event`/`Webhook`/`Manual` trigger kinds from the
/// architecture doc are intentionally absent: they arrive with later stages
/// and are refused at validation until then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Once,
    Daily,
    Weekly,
    Monthly,
    Interval,
    /// Accepted and validated by the backend; the default UI exposes presets
    /// only (progressive disclosure). Advanced surfaces may supply cron.
    Cron,
}

/// What happens when Keres wakes past an occurrence (§58–62).
/// `AskUser` is deferred to the notification stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissedRunPolicy {
    #[default]
    Skip,
    RunOnRecovery,
}

/// How to resolve e.g. the 31st in a 30-day month (§12).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonthDayPolicy {
    #[default]
    Skip,
    RunLastDay,
}

/// One task's schedule. Fields split into authoring inputs (set by the user)
/// and runtime state (maintained by the scheduler); IPC requests only carry
/// the authoring half — see `ScheduleRequest` in `commands::task`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub kind: ScheduleKind,
    /// IANA name, preserved verbatim (e.g. `"Africa/Lagos"`). Never a bare
    /// offset: the name survives machine moves and future DST handling.
    pub timezone: String,
    /// Fixed UTC offset in minutes used for wall-clock math in v1.
    /// Range-checked to ±14h. Supplied by the frontend from
    /// `Intl.DateTimeFormat` alongside the name.
    pub utc_offset_minutes: i32,

    // --- authoring inputs (kind-specific; unused fields must stay None) ----
    /// `Once`: exact UTC instant to fire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_at_ms: Option<u64>,
    /// `Daily`/`Weekly`/`Monthly`: wall-clock time of day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minute: Option<u8>,
    /// `Weekly`: 0 = Monday … 6 = Sunday, at least one, sorted unique.
    #[serde(default)]
    pub days_of_week: Vec<u8>,
    /// `Monthly`: 1–31 with explicit short-month policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_of_month: Option<u8>,
    #[serde(default)]
    pub month_policy: MonthDayPolicy,
    /// `Interval`: milliseconds between runs, anchored to `anchor_ms` so
    /// executions never drift (§13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_ms: Option<u64>,
    /// `Cron`: five-field standard expression (`M H dom mon dow`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron_expr: Option<String>,

    /// Optional eligibility window (UTC millis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at_ms: Option<u64>,

    #[serde(default)]
    pub missed_policy: MissedRunPolicy,
    #[serde(default = "default_misfire_grace_ms")]
    pub misfire_grace_ms: u64,
    #[serde(default = "default_max_catch_up")]
    pub max_catch_up: u32,
    /// Paused schedules keep their definition and history; the scanner
    /// ignores them and `next_run_at_ms` is frozen until resumed.
    #[serde(default)]
    pub paused: bool,

    // --- runtime state (scheduler-owned; never accepted from IPC) -----------
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_triggered_at_ms: Option<u64>,
    /// `"{task_id}:{scheduled_utc_ms:013}"` — idempotency key (§26).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_occurrence_id: Option<String>,
    /// Occurrence handed to the queue but not yet dispatched. Rebuilds the
    /// exact queue entry after a restart; cleared on dispatch or dequeue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_occurrence: Option<ScheduledOccurrence>,
    #[serde(default)]
    pub trigger_count: u32,

    #[serde(default = "default_schedule_schema_version")]
    pub schema_version: u32,
}

fn default_misfire_grace_ms() -> u64 {
    MISFIRE_GRACE_MS_DEFAULT
}

fn default_max_catch_up() -> u32 {
    MAX_CATCH_UP_DEFAULT
}

fn default_schedule_schema_version() -> u32 {
    SCHEDULE_SCHEMA_VERSION
}

impl Schedule {
    /// Human-readable issue list; empty means the schedule is well-formed.
    /// Referential checks (agent/profile existence) stay in
    /// [`crate::tasks::validation`]; frequency caps are enforced here.
    pub fn validate(&self) -> Vec<String> {
        let mut issues = Vec::new();

        if self.timezone.trim().is_empty() {
            issues.push("the schedule needs a timezone".to_string());
        } else if !is_plausible_timezone(&self.timezone) {
            issues.push(format!(
                "the timezone '{}' does not look like a valid IANA name (e.g. Africa/Lagos)",
                self.timezone.trim()
            ));
        }
        if self.utc_offset_minutes < -840 || self.utc_offset_minutes > 840 {
            issues.push("the UTC offset must be between -14 and +14 hours".to_string());
        }
        if let (Some(start), Some(end)) = (self.start_at_ms, self.end_at_ms) {
            if end <= start {
                issues.push("the schedule ends before it starts".to_string());
            }
        }
        if self.max_catch_up == 0 {
            issues.push(
                "catch-up runs must be at least 1 when recovery re-runs are wanted".to_string(),
            );
        }
        if self.max_catch_up > 10 {
            issues.push(
                "catch-up runs are capped at 10 to avoid flooding after an outage".to_string(),
            );
        }

        match self.kind {
            ScheduleKind::Once => {
                if self.run_at_ms.is_none() {
                    issues.push("a one-time schedule needs a date and time".to_string());
                }
            }
            ScheduleKind::Daily => {
                issues.extend(check_time_of_day(self.hour, self.minute));
            }
            ScheduleKind::Weekly => {
                issues.extend(check_time_of_day(self.hour, self.minute));
                if self.days_of_week.is_empty() {
                    issues.push("a weekly schedule needs at least one weekday".to_string());
                }
                if self.days_of_week.iter().any(|day| *day > 6) {
                    issues.push("weekdays must be between Monday (0) and Sunday (6)".to_string());
                }
            }
            ScheduleKind::Monthly => {
                issues.extend(check_time_of_day(self.hour, self.minute));
                match self.day_of_month {
                    None => issues.push("a monthly schedule needs a day of the month".to_string()),
                    Some(day) if day == 0 || day > 31 => {
                        issues.push("the day of the month must be between 1 and 31".to_string())
                    }
                    _ => {}
                }
            }
            ScheduleKind::Interval => match self.interval_ms {
                None => issues.push("an interval schedule needs an interval".to_string()),
                Some(interval) if interval < MIN_RECURRING_INTERVAL_MS => issues.push(format!(
                    "intervals shorter than {} minutes are not allowed",
                    MIN_RECURRING_INTERVAL_MS / 60_000
                )),
                _ => {}
            },
            ScheduleKind::Cron => match self.cron_expr.as_deref() {
                None => issues.push("a cron schedule needs an expression".to_string()),
                Some(expr) => {
                    issues.extend(crate::tasks::schedule_engine::validate_cron(expr));
                }
            },
        }

        // Stray-field hygiene: kind-irrelevant inputs are a user mistake, not
        // silent dead config.
        issues.extend(self.check_stray_fields());
        issues
    }

    /// Clamp user inputs into safe bounds (mirrors TaskRetryPolicy::sanitized).
    pub fn sanitized_kind_params(&mut self) {
        self.misfire_grace_ms = self.misfire_grace_ms.min(24 * 60 * 60 * 1000);
        self.max_catch_up = self.max_catch_up.clamp(1, 10);
        self.days_of_week.sort_unstable();
        self.days_of_week.dedup();
        self.timezone = self.timezone.trim().to_string();
    }

    /// True when the scanner may consider this schedule at all.
    pub fn is_scannable(&self) -> bool {
        !self.paused
    }

    fn check_stray_fields(&self) -> Vec<String> {
        let mut issues = Vec::new();
        let mut stray = |present: bool, what: &str| {
            if present {
                issues.push(format!("{what} does not apply to this schedule type"));
            }
        };
        match self.kind {
            ScheduleKind::Once => {
                stray(
                    self.hour.is_some() || self.minute.is_some(),
                    "a time of day",
                );
                stray(!self.days_of_week.is_empty(), "weekdays");
                stray(self.day_of_month.is_some(), "a day of the month");
                stray(self.interval_ms.is_some(), "an interval");
                stray(self.cron_expr.is_some(), "a cron expression");
            }
            ScheduleKind::Daily => {
                stray(self.run_at_ms.is_some(), "a one-time date");
                stray(!self.days_of_week.is_empty(), "weekdays");
                stray(self.day_of_month.is_some(), "a day of the month");
                stray(self.interval_ms.is_some(), "an interval");
                stray(self.cron_expr.is_some(), "a cron expression");
            }
            ScheduleKind::Weekly => {
                stray(self.run_at_ms.is_some(), "a one-time date");
                stray(self.day_of_month.is_some(), "a day of the month");
                stray(self.interval_ms.is_some(), "an interval");
                stray(self.cron_expr.is_some(), "a cron expression");
            }
            ScheduleKind::Monthly => {
                stray(self.run_at_ms.is_some(), "a one-time date");
                stray(!self.days_of_week.is_empty(), "weekdays");
                stray(self.interval_ms.is_some(), "an interval");
                stray(self.cron_expr.is_some(), "a cron expression");
            }
            ScheduleKind::Interval => {
                stray(self.run_at_ms.is_some(), "a one-time date");
                stray(
                    self.hour.is_some() || self.minute.is_some(),
                    "a time of day",
                );
                stray(!self.days_of_week.is_empty(), "weekdays");
                stray(self.day_of_month.is_some(), "a day of the month");
                stray(self.cron_expr.is_some(), "a cron expression");
            }
            ScheduleKind::Cron => {
                stray(self.run_at_ms.is_some(), "a one-time date");
                stray(
                    self.hour.is_some() || self.minute.is_some(),
                    "a time of day",
                );
                stray(!self.days_of_week.is_empty(), "weekdays");
                stray(self.day_of_month.is_some(), "a day of the month");
                stray(self.interval_ms.is_some(), "an interval");
            }
        }
        issues.into_iter().map(|s| s.to_string()).collect()
    }
}

fn check_time_of_day(hour: Option<u8>, minute: Option<u8>) -> Vec<String> {
    let mut issues = Vec::new();
    match (hour, minute) {
        (Some(h), Some(m)) if h <= 23 && m <= 59 => {}
        _ => issues.push("the schedule needs a valid time of day".to_string()),
    }
    issues
}

/// Shape check only (`Area/City`, `Etc/UTC`, `UTC`…); v1 has no zone database
/// by design (ADR-029), so semantic DST resolution is a documented deferral.
fn is_plausible_timezone(name: &str) -> bool {
    let name = name.trim();
    if name.eq_ignore_ascii_case("utc") || name.eq_ignore_ascii_case("etc/utc") {
        return true;
    }
    let mut parts = name.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(area), Some(city), None) => {
            !area.is_empty()
                && !city.is_empty()
                && area
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '+')
                && city
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '+')
        }
        _ => false,
    }
}

/// Builds the deterministic occurrence identity for a task + scheduled instant.
pub fn occurrence_id(task_id: &str, scheduled_at_ms: u64) -> String {
    format!("{task_id}:{scheduled_at_ms:013}")
}

/// One due occurrence handed from the scanner to the queue. Persisted as the
/// schedule's `pending_occurrence` so a restart rebuilds the exact queue
/// entry instead of guessing (recovery precision, not approximation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledOccurrence {
    pub scheduled_for_ms: u64,
    pub occurrence_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daily() -> Schedule {
        Schedule {
            kind: ScheduleKind::Daily,
            timezone: "Africa/Lagos".to_string(),
            utc_offset_minutes: 60,
            run_at_ms: None,
            hour: Some(9),
            minute: Some(0),
            days_of_week: vec![],
            day_of_month: None,
            month_policy: MonthDayPolicy::Skip,
            interval_ms: None,
            anchor_ms: None,
            cron_expr: None,
            start_at_ms: None,
            end_at_ms: None,
            missed_policy: MissedRunPolicy::Skip,
            misfire_grace_ms: MISFIRE_GRACE_MS_DEFAULT,
            max_catch_up: MAX_CATCH_UP_DEFAULT,
            paused: false,
            next_run_at_ms: None,
            last_triggered_at_ms: None,
            last_occurrence_id: None,
            pending_occurrence: None,
            trigger_count: 0,
            schema_version: SCHEDULE_SCHEMA_VERSION,
        }
    }

    #[test]
    fn valid_daily_has_no_issues() {
        assert!(daily().validate().is_empty());
    }

    #[test]
    fn timezone_shape_is_checked() {
        let mut s = daily();
        s.timezone = " ".to_string();
        assert!(s.validate().iter().any(|i| i.contains("timezone")));
        s.timezone = "not a zone".to_string();
        assert!(s.validate().iter().any(|i| i.contains("IANA")));
        s.timezone = "Europe/London".to_string();
        assert!(s.validate().is_empty());
        s.timezone = "UTC".to_string();
        assert!(s.validate().is_empty());
    }

    #[test]
    fn offset_range_is_checked() {
        let mut s = daily();
        s.utc_offset_minutes = 900;
        assert!(s.validate().iter().any(|i| i.contains("UTC offset")));
    }

    #[test]
    fn short_intervals_are_refused() {
        let mut s = daily();
        s.kind = ScheduleKind::Interval;
        s.hour = None;
        s.minute = None;
        s.interval_ms = Some(60_000);
        assert!(s.validate().iter().any(|i| i.contains("shorter than")));
        s.interval_ms = Some(5 * 60_000);
        assert!(s.validate().is_empty());
    }

    #[test]
    fn stray_fields_are_reported() {
        let mut s = daily();
        s.interval_ms = Some(600_000);
        assert!(s.validate().iter().any(|i| i.contains("does not apply")));
    }

    #[test]
    fn occurrence_ids_are_deterministic() {
        assert_eq!(
            occurrence_id("task_1", 1_000),
            "task_1:0000000001000".to_string()
        );
    }
}
