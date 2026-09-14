//! Deterministic schedule calculation (Stage 24).
//!
//! One pure implementation powers both the backend scanner and the UI
//! preview (SCHEDULER_ARCHITECTURE §119: never two calculators). All math is
//! civil-date arithmetic over `u64` UTC millis — no wall-clock reads, no I/O,
//! no zone database. `TimeProvider` is just the `after_ms` argument, which
//! makes every test a time-travel test (§168) with fixed timestamps.
//!
//! Wall-clock model: `local_ms = utc_ms + utc_offset_minutes * 60_000`.
//! The schedule's IANA name is carried through untouched; only the stored
//! offset drives arithmetic (see `schedule.rs` for the documented boundary).

use crate::tasks::schedule::{Schedule, ScheduleKind, MIN_RECURRING_INTERVAL_MS};

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
/// Cron search horizon: one leap year of minutes. Past that the expression
/// is treated as having no upcoming occurrence (caller expires the task).
const CRON_SEARCH_MINUTES: i64 = 366 * 24 * 60;
/// Reference instant for order-invariant frequency checks (2026-01-01T00:00Z).
const FREQUENCY_PROBE_MS: u64 = 1_767_225_600_000;

// --- civil calendar (Howard Hinnant's algorithms, Monday = 0 epoch) ---------

const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    (y, m, d)
}

/// Monday = 0 … Sunday = 6. 1970-01-01 was a Thursday.
fn weekday_mon0(days: i64) -> i64 {
    ((days % 7) + 7 + 3) % 7
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn floor_div_euclid(a: i64, b: i64) -> i64 {
    let (q, r) = (a / b, a % b);
    if r != 0 && ((r < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

// --- core API ---------------------------------------------------------------

/// UTC millis for a civil midnight. Hand-rolled epoch constants are a
/// standing invitation to off-by-days bugs — derive anchors instead.
/// Test-only today; kept public for future schedule tooling.
#[allow(dead_code)]
pub const fn utc_midnight_ms(year: i64, month: i64, day: i64) -> u64 {
    (days_from_civil(year, month, day) * DAY_MS) as u64
}

/// Next scheduled UTC instant strictly after `after_utc_ms`, honoring the
/// kind rules and the `[start_at, end_at]` window. `None` means no future
/// occurrence exists (one-time in the past, window closed) — the caller
/// expires the schedule rather than spinning forever.
pub fn next_occurrence(schedule: &Schedule, after_utc_ms: u64) -> Option<u64> {
    let offset_ms = schedule.utc_offset_minutes as i64 * MINUTE_MS;
    let after_local = after_utc_ms as i64 + offset_ms;

    let candidate_utc = match schedule.kind {
        ScheduleKind::Once => {
            let run_at = schedule.run_at_ms?;
            if run_at > after_utc_ms {
                Some(run_at)
            } else {
                None
            }
        }
        ScheduleKind::Daily => {
            let (hour, minute) = time_of_day(schedule)?;
            let base_days = floor_div_euclid(after_local, DAY_MS);
            (0..=1).find_map(|off| {
                let candidate_local = (base_days + off) * DAY_MS
                    + hour as i64 * 3_600_000
                    + minute as i64 * MINUTE_MS;
                (candidate_local > after_local).then(|| (candidate_local - offset_ms) as u64)
            })
        }
        ScheduleKind::Weekly => {
            let (hour, minute) = time_of_day(schedule)?;
            if schedule.days_of_week.is_empty() {
                return None;
            }
            let base_days = floor_div_euclid(after_local, DAY_MS);
            (0..=7).find_map(|off| {
                let days = base_days + off;
                if !schedule.days_of_week.contains(&(weekday_mon0(days) as u8)) {
                    return None;
                }
                let candidate_local =
                    days * DAY_MS + hour as i64 * 3_600_000 + minute as i64 * MINUTE_MS;
                (candidate_local > after_local).then(|| (candidate_local - offset_ms) as u64)
            })
        }
        ScheduleKind::Monthly => {
            let (hour, minute) = time_of_day(schedule)?;
            let day = schedule.day_of_month? as i64;
            let base_days = floor_div_euclid(after_local, DAY_MS);
            let (base_y, base_m, _) = civil_from_days(base_days);
            let mut base_index = base_y * 12 + (base_m - 1);
            // If this month's slot is still ahead, it wins; otherwise scan on.
            if let Some(slot) = monthly_slot(base_y, base_m, day, schedule, hour, minute, offset_ms)
            {
                if (slot as i64) > after_utc_ms as i64 {
                    return bounded_by_window(schedule, slot);
                }
                base_index += 1;
            } else {
                // Day skipped this month (e.g. Feb 31 under SKIP): start scan
                // at the next month rather than re-examining this one.
                base_index += 1;
            }
            (0..36)
                .find_map(|k| {
                    let index = base_index + k;
                    let y = floor_div_euclid(index, 12);
                    let m = index - y * 12 + 1;
                    let slot = monthly_slot(y, m, day, schedule, hour, minute, offset_ms)?;
                    (slot as i64 > after_utc_ms as i64).then_some(slot)
                })
                .and_then(|slot| bounded_by_window(schedule, slot))
        }
        ScheduleKind::Interval => {
            let interval = schedule.interval_ms? as i128;
            if interval <= 0 {
                return None;
            }
            let anchor = schedule.anchor_ms.unwrap_or(0) as i128;
            let after = after_utc_ms as i128;
            let next = if after < anchor {
                anchor
            } else {
                anchor + ((after - anchor) / interval + 1) * interval
            };
            u64::try_from(next).ok()
        }
        ScheduleKind::Cron => {
            let expr = schedule.cron_expr.as_deref()?;
            let cron = parse_cron(expr).ok()?;
            next_cron_occurrence(&cron, after_local, offset_ms)
        }
    }?;

    bounded_by_window(schedule, candidate_utc)
}

/// First `count` occurrences strictly after `from_utc_ms`. Powers the
/// schedule preview shown before activation (§117).
pub fn preview(schedule: &Schedule, from_utc_ms: u64, count: usize) -> Vec<u64> {
    let mut out = Vec::new();
    let mut after = from_utc_ms;
    for _ in 0..count.min(20) {
        match next_occurrence(schedule, after) {
            Some(next) => {
                out.push(next);
                after = next;
            }
            None => break,
        }
    }
    out
}

/// Cron frequency guard used by `Schedule::validate`: even the tightest two
/// consecutive occurrences must respect the global minimum interval.
pub fn cron_respects_minimum_interval(expr: &str) -> bool {
    let Ok(cron) = parse_cron(expr) else {
        return true; // syntax issues are reported separately
    };
    let dummy_offset = 0;
    let Some(first) = next_cron_occurrence(&cron, FREQUENCY_PROBE_MS as i64, dummy_offset) else {
        return true;
    };
    let Some(second) = next_cron_occurrence(&cron, first as i64, dummy_offset) else {
        return true;
    };
    second.saturating_sub(first) >= MIN_RECURRING_INTERVAL_MS
}

/// Syntax validation returning human-readable issues (empty = valid).
pub fn validate_cron(expr: &str) -> Vec<String> {
    match parse_cron(expr) {
        Ok(_) => {
            if !cron_respects_minimum_interval(expr) {
                vec![format!(
                    "this cron expression runs more often than every {} minutes, which is not allowed",
                    MIN_RECURRING_INTERVAL_MS / 60_000
                )]
            } else {
                Vec::new()
            }
        }
        Err(issue) => vec![issue],
    }
}

// --- helpers ----------------------------------------------------------------

fn time_of_day(schedule: &Schedule) -> Option<(u8, u8)> {
    match (schedule.hour, schedule.minute) {
        (Some(h), Some(m)) if h <= 23 && m <= 59 => Some((h, m)),
        _ => None,
    }
}

fn bounded_by_window(schedule: &Schedule, candidate_utc: u64) -> Option<u64> {
    if let Some(start) = schedule.start_at_ms {
        if candidate_utc < start {
            // Before the window: jump the cursor to the window start. The
            // caller (scanner/activation) recomputes from there.
            return next_occurrence_after_window_start(schedule, start);
        }
    }
    if let Some(end) = schedule.end_at_ms {
        if candidate_utc > end {
            return None;
        }
    }
    Some(candidate_utc)
}

/// Recompute the first occurrence at/after the window start without
/// recursing through the window check again.
fn next_occurrence_after_window_start(schedule: &Schedule, start_ms: u64) -> Option<u64> {
    let unwindowed = Schedule {
        start_at_ms: None,
        end_at_ms: schedule.end_at_ms,
        ..schedule.clone()
    };
    let next = next_occurrence(&unwindowed, start_ms.saturating_sub(1))?;
    if let Some(end) = schedule.end_at_ms {
        if next > end {
            return None;
        }
    }
    Some(next)
}

fn monthly_slot(
    year: i64,
    month: i64,
    day: i64,
    schedule: &Schedule,
    hour: u8,
    minute: u8,
    offset_ms: i64,
) -> Option<u64> {
    let dim = days_in_month(year, month);
    let resolved = if day > dim {
        match schedule.month_policy {
            crate::tasks::schedule::MonthDayPolicy::Skip => return None,
            crate::tasks::schedule::MonthDayPolicy::RunLastDay => dim,
        }
    } else {
        day
    };
    let days = days_from_civil(year, month, resolved);
    let local = days * DAY_MS + hour as i64 * 3_600_000 + minute as i64 * MINUTE_MS;
    u64::try_from(local - offset_ms).ok()
}

// --- minimal five-field cron -------------------------------------------------

#[derive(Debug, Clone)]
struct CronSchedule {
    minutes: Vec<u8>,
    hours: Vec<u8>,
    days_of_month: Vec<u8>,
    months: Vec<u8>,
    days_of_week: Vec<u8>, // Mon = 0 … Sun = 6
    dom_restricted: bool,
    dow_restricted: bool,
}

fn parse_cron_field(
    field: &str,
    min: u8,
    max: u8,
    what: &str,
    sunday_alias: bool,
) -> Result<(Vec<u8>, bool), String> {
    if field.trim().is_empty() {
        return Err(format!("the cron expression has an empty {what} field"));
    }
    let mut values = Vec::new();
    for part in field.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, s)) => {
                let step: u32 = s
                    .parse()
                    .map_err(|_| format!("'{s}' is not a valid step in the cron {what} field"))?;
                if step == 0 || step > 100 {
                    return Err(format!(
                        "'{s}' is not a valid step in the cron {what} field"
                    ));
                }
                (r, step)
            }
            None => (part, 1),
        };
        let (lo, hi) = if range == "*" || range.is_empty() {
            (min as u32, max as u32)
        } else if let Some((a, b)) = range.split_once('-') {
            let a: u32 = a
                .parse()
                .map_err(|_| format!("'{a}' is not a valid {what} in the cron expression"))?;
            let b: u32 = b
                .parse()
                .map_err(|_| format!("'{b}' is not a valid {what} in the cron expression"))?;
            (a, b)
        } else {
            let v: u32 = range
                .parse()
                .map_err(|_| format!("'{range}' is not a valid {what} in the cron expression"))?;
            (v, v)
        };
        if lo > hi {
            return Err(format!(
                "'{part}' is a reversed range in the cron {what} field"
            ));
        }
        let mut v = lo;
        while v <= hi {
            let mut mapped = v;
            if sunday_alias && what == "weekday" && v == 7 {
                mapped = 0; // cron Sunday alias → internal Sunday
            }
            if mapped < min as u32 || mapped > max as u32 {
                return Err(format!(
                    "'{part}' is out of range for the cron {what} field ({}–{})",
                    min, max
                ));
            }
            // Internal weekday is Mon = 0; cron uses Sun = 0.
            let internal = if what == "weekday" {
                ((mapped + 6) % 7) as u8
            } else {
                mapped as u8
            };
            if !values.contains(&internal) {
                values.push(internal);
            }
            v += step;
        }
    }
    values.sort_unstable();
    let restricted = !(values.len() as u32 == (max - min + 1) as u32);
    Ok((values, restricted))
}

fn parse_cron(expr: &str) -> Result<CronSchedule, String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(
            "the cron expression needs five fields: minute hour day-of-month month weekday"
                .to_string(),
        );
    }
    let (minutes, _) = parse_cron_field(fields[0], 0, 59, "minute", false)?;
    let (hours, _) = parse_cron_field(fields[1], 0, 23, "hour", false)?;
    let (days_of_month, dom_restricted) = parse_cron_field(fields[2], 1, 31, "day", false)?;
    let (months, _) = parse_cron_field(fields[3], 1, 12, "month", false)?;
    let (days_of_week, dow_restricted) = parse_cron_field(fields[4], 0, 7, "weekday", true)?;
    Ok(CronSchedule {
        minutes,
        hours,
        days_of_month,
        months,
        days_of_week,
        dom_restricted,
        dow_restricted,
    })
}

fn decompose_local_ms(local_ms: i64) -> (i64, i64, i64, u8, u8, u8) {
    let days = floor_div_euclid(local_ms, DAY_MS);
    let (y, m, d) = civil_from_days(days);
    let day_ms = local_ms - days * DAY_MS;
    let hh = (day_ms / 3_600_000) as u8;
    let mm = ((day_ms % 3_600_000) / MINUTE_MS) as u8;
    (y, m, d, hh, mm, weekday_mon0(days) as u8)
}

fn cron_matches(cron: &CronSchedule, y: i64, m: i64, d: i64, hh: u8, mm: u8, dow: u8) -> bool {
    if !cron.minutes.contains(&mm) || !cron.hours.contains(&hh) {
        return false;
    }
    if !cron.months.contains(&(m as u8)) {
        return false;
    }
    // Standard cron day semantics: restricted fields OR together (§14 doc).
    let dom_match = cron.days_of_month.contains(&(d as u8));
    let dow_match = cron.days_of_week.contains(&dow);
    let _ = y;
    match (cron.dom_restricted, cron.dow_restricted) {
        (false, false) => true,
        (true, false) => dom_match,
        (false, true) => dow_match,
        (true, true) => dom_match || dow_match,
    }
}

fn next_cron_occurrence(cron: &CronSchedule, after_local_ms: i64, offset_ms: i64) -> Option<u64> {
    // Minute precision: start at the next whole minute strictly after `after`.
    let mut candidate = (floor_div_euclid(after_local_ms, MINUTE_MS) + 1) * MINUTE_MS;
    let horizon = candidate + CRON_SEARCH_MINUTES * MINUTE_MS;
    while candidate <= horizon {
        let (y, m, d, hh, mm, dow) = decompose_local_ms(candidate);
        if cron_matches(cron, y, m, d, hh, mm, dow) {
            return u64::try_from(candidate - offset_ms).ok();
        }
        candidate += MINUTE_MS;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::schedule::{
        MissedRunPolicy, MonthDayPolicy, Schedule, MAX_CATCH_UP_DEFAULT, MISFIRE_GRACE_MS_DEFAULT,
        SCHEDULE_SCHEMA_VERSION,
    };

    /// 2026-08-20T00:00:00Z, a Thursday. Derived, never hand-computed.
    const AUG20: u64 = utc_midnight_ms(2026, 8, 20);
    /// Lagos (UTC+1, no DST): wall clock = UTC + 1h.
    const LAGOS_OFFSET: i32 = 60;

    fn base(kind: ScheduleKind) -> Schedule {
        Schedule {
            kind,
            timezone: "Africa/Lagos".to_string(),
            utc_offset_minutes: LAGOS_OFFSET,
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

    /// UTC millis for a Lagos wall-clock time on 2026-08-20.
    fn lagos(hour: u8, minute: u8) -> u64 {
        AUG20 + (hour as u64) * 3_600_000 + (minute as u64) * 60_000 - 3_600_000
    }

    #[test]
    fn daily_fires_today_then_tomorrow() {
        let s = base(ScheduleKind::Daily);
        // 08:00 Lagos → today's 09:00.
        assert_eq!(next_occurrence(&s, lagos(8, 0)), Some(lagos(9, 0)));
        // Exactly at 09:00 → strictly after means tomorrow.
        assert_eq!(
            next_occurrence(&s, lagos(9, 0)),
            Some(lagos(9, 0) + 86_400_000)
        );
    }

    #[test]
    fn weekly_picks_next_matching_weekday() {
        let mut s = base(ScheduleKind::Weekly);
        // Mon(0), Wed(2), Fri(4). Aug 20 2026 is a Thursday.
        s.days_of_week = vec![0, 2, 4];
        // Thursday 08:00 → Friday 09:00.
        assert_eq!(
            next_occurrence(&s, lagos(8, 0)),
            Some(lagos(9, 0) + 86_400_000)
        );
        // Friday 10:00 (after slot) → Monday 09:00 (+3 days).
        let fri_late = lagos(9, 0) + 86_400_000 + 3_600_000;
        assert_eq!(
            next_occurrence(&s, fri_late),
            Some(lagos(9, 0) + 4 * 86_400_000)
        );
    }

    #[test]
    fn monthly_handles_short_months() {
        let mut s = base(ScheduleKind::Monthly);
        s.day_of_month = Some(31);
        s.month_policy = MonthDayPolicy::Skip;
        // After Aug 31 09:00 Lagos → September has 30 days, skipped → Oct 31.
        let aug31 = utc_midnight_ms(2026, 8, 31) + 8 * 3_600_000; // Lagos 09:00 = 08:00Z
        let next = next_occurrence(&s, aug31).expect("must resolve");
        let (y, m, d, hh, mm, _) = decompose_local_ms(next as i64 + 3_600_000);
        assert_eq!((y, m, d, hh, mm), (2026, 10, 31, 9, 0));

        s.month_policy = MonthDayPolicy::RunLastDay;
        let next = next_occurrence(&s, aug31).expect("must resolve");
        let (y, m, d, _, _, _) = decompose_local_ms(next as i64 + 3_600_000);
        assert_eq!((y, m, d), (2026, 9, 30));
    }

    #[test]
    fn interval_is_anchored_without_drift() {
        let mut s = base(ScheduleKind::Interval);
        s.interval_ms = Some(30 * 60_000);
        s.anchor_ms = Some(AUG20);
        // 45 min after anchor → next is the 60-min mark, not 45+30.
        assert_eq!(
            next_occurrence(&s, AUG20 + 45 * 60_000),
            Some(AUG20 + 60 * 60_000)
        );
        // Before anchor → anchor itself.
        assert_eq!(next_occurrence(&s, AUG20 - 1), Some(AUG20));
    }

    #[test]
    fn once_fires_exactly_once() {
        let mut s = base(ScheduleKind::Once);
        s.run_at_ms = Some(lagos(9, 0));
        assert_eq!(next_occurrence(&s, lagos(8, 0)), Some(lagos(9, 0)));
        assert_eq!(next_occurrence(&s, lagos(9, 0)), None);
    }

    #[test]
    fn cron_weekday_mornings() {
        let mut s = base(ScheduleKind::Cron);
        s.cron_expr = Some("0 9 * * 1-5".to_string());
        // Thu Aug 20 08:00 Lagos → today 09:00.
        assert_eq!(next_occurrence(&s, lagos(8, 0)), Some(lagos(9, 0)));
        // Fri Aug 21 10:00 Lagos → Mon Aug 24 09:00.
        let fri_late = lagos(9, 0) + 86_400_000 + 3_600_000;
        assert_eq!(
            next_occurrence(&s, fri_late),
            Some(lagos(9, 0) + 4 * 86_400_000)
        );
    }

    #[test]
    fn cron_rejects_bad_syntax_and_hot_frequencies() {
        assert!(!validate_cron("not a cron").is_empty());
        assert!(!validate_cron("0 9 * *").is_empty()); // four fields
        assert!(!validate_cron("61 9 * * *").is_empty()); // minute out of range
        assert!(!validate_cron("* * * * *").is_empty()); // every minute: too hot
        assert!(validate_cron("*/15 * * * *").is_empty());
        assert!(validate_cron("0 9 * * 1-5").is_empty());
    }

    #[test]
    fn window_bounds_are_honored() {
        let mut s = base(ScheduleKind::Daily);
        s.end_at_ms = Some(lagos(8, 0)); // window closes before today's slot
        assert_eq!(next_occurrence(&s, lagos(7, 0)), None);
    }

    #[test]
    fn preview_returns_ordered_upcoming_runs() {
        let s = base(ScheduleKind::Daily);
        let runs = preview(&s, lagos(8, 0), 3);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0], lagos(9, 0));
        assert_eq!(runs[1] - runs[0], 86_400_000);
    }
}
