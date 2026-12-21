//! When an applied workflow runs by itself: daily or weekly at a time on this machine's clock, or
//! every few hours. The background sync (`brain sync --scheduled`, every two minutes) runs one due
//! workflow per tick ([`super::run::run_due`]). A run missed while the machine slept or was off
//! runs once at the next tick, never once per missed time.

use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use super::{Result, WorkflowError, check_name, generate};
use crate::autoswitch::events::iso_seconds;
use crate::brain::config::{AppliedWorkflow, BrainState, BrainStore, Repeat, WorkflowSchedule};

const WEEKDAYS: [(&str, Weekday); 7] = [
    ("mon", Weekday::Monday),
    ("tue", Weekday::Tuesday),
    ("wed", Weekday::Wednesday),
    ("thu", Weekday::Thursday),
    ("fri", Weekday::Friday),
    ("sat", Weekday::Saturday),
    ("sun", Weekday::Sunday),
];
const MAX_HOURS: u32 = 24;

/// `HH:MM`, 00:00 to 23:59.
fn parse_time(text: &str) -> Option<(i8, i8)> {
    let (h, m) = text.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    let (h, m) = (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

fn parse_weekday(text: &str) -> Option<Weekday> {
    WEEKDAYS.iter().find(|(w, _)| *w == text).map(|(_, d)| *d)
}

/// Why `s` cannot be kept, or `Ok`. Only the fields its `repeat` uses may be set.
pub fn check(s: &WorkflowSchedule) -> std::result::Result<(), String> {
    if !generate::is_verified(&s.provider) {
        return Err(format!(
            "'{}' is not a provider HaryX can run a workflow with; use claude or codex.",
            s.provider
        ));
    }
    let time_ok = s.time.as_deref().is_some_and(|t| parse_time(t).is_some());
    let day_ok = s
        .weekday
        .as_deref()
        .is_some_and(|d| parse_weekday(d).is_some());
    match s.repeat {
        Repeat::Daily if !time_ok || s.weekday.is_some() || s.hours.is_some() => {
            Err("A daily run takes a time (HH:MM) and nothing else.".into())
        }
        Repeat::Weekly if !time_ok || !day_ok || s.hours.is_some() => {
            Err("A weekly run takes a day (mon … sun) and a time (HH:MM).".into())
        }
        Repeat::Hours
            if !s.hours.is_some_and(|h| (1..=MAX_HOURS).contains(&h))
                || s.time.is_some()
                || s.weekday.is_some() =>
        {
            Err(format!("Run every 1 to {MAX_HOURS} hours."))
        }
        _ => Ok(()),
    }
}

fn parse_ts(text: &str) -> Option<Timestamp> {
    text.parse().ok()
}

/// The first time `s` is due strictly after `after`, on the clock of `tz`.
pub fn next_after(s: &WorkflowSchedule, after: Timestamp, tz: &TimeZone) -> Option<Timestamp> {
    if s.repeat == Repeat::Hours {
        let hours = i64::from(s.hours?);
        return after.checked_add(SignedDuration::from_hours(hours)).ok();
    }
    let (h, m) = parse_time(s.time.as_deref()?)?;
    let weekday = match s.repeat {
        Repeat::Weekly => Some(parse_weekday(s.weekday.as_deref()?)?),
        _ => None,
    };
    let mut day: Date = after.to_zoned(tz.clone()).date();
    // Eight days always reach the next matching weekday after today's time has passed.
    for _ in 0..8 {
        if weekday.is_none_or(|w| day.weekday() == w) {
            let at = day.at(h, m, 0, 0).to_zoned(tz.clone()).ok()?.timestamp();
            if at > after {
                return Some(at);
            }
        }
        day = day.tomorrow().ok()?;
    }
    None
}

/// When `applied`'s schedule runs next: the first time due after it was set or last ran.
pub fn next_run(applied: &AppliedWorkflow, tz: &TimeZone) -> Option<Timestamp> {
    let s = applied.schedule.as_ref()?;
    let since = parse_ts(&s.since)?;
    let last = applied.last_run.as_ref().and_then(|r| parse_ts(&r.at));
    let anchor = last.map_or(since, |l| l.max(since));
    next_after(s, anchor, tz)
}

pub fn next_run_iso(applied: &AppliedWorkflow, tz: &TimeZone) -> Option<String> {
    next_run(applied, tz).map(iso_seconds)
}

/// The workflow due longest ago at `now`, if any.
pub fn due(state: &BrainState, now: Timestamp, tz: &TimeZone) -> Option<String> {
    state
        .workflows
        .iter()
        .filter_map(|(name, a)| Some((next_run(a, tz)?, name)))
        .filter(|(at, _)| *at <= now)
        .min()
        .map(|(_, name)| name.clone())
}

/// Set (`Some`) or clear (`None`) the schedule of the applied workflow `name`.
pub fn set(store: &BrainStore, name: &str, schedule: Option<WorkflowSchedule>) -> Result<()> {
    check_name(name).map_err(WorkflowError::Invalid)?;
    if let Some(s) = &schedule {
        check(s).map_err(WorkflowError::Invalid)?;
    }
    if !store.state().workflows.contains_key(name) {
        return Err(WorkflowError::NotFound(format!(
            "'{name}' is not applied on this machine; apply it before scheduling it."
        )));
    }
    store
        .update_state(|st| {
            if let Some(a) = st.workflows.get_mut(name) {
                a.schedule = schedule;
            }
        })
        .map(drop)
        .map_err(|e| WorkflowError::Io(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched(
        repeat: Repeat,
        time: Option<&str>,
        day: Option<&str>,
        hours: Option<u32>,
    ) -> WorkflowSchedule {
        WorkflowSchedule {
            provider: "claude".into(),
            repeat,
            time: time.map(Into::into),
            weekday: day.map(Into::into),
            hours,
            since: "2026-12-21T00:00:00Z".into(),
        }
    }

    fn ts(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn check_takes_only_the_fields_of_its_repeat() {
        assert!(check(&sched(Repeat::Daily, Some("08:00"), None, None)).is_ok());
        assert!(check(&sched(Repeat::Daily, Some("8:00"), None, None)).is_err());
        assert!(check(&sched(Repeat::Daily, Some("24:00"), None, None)).is_err());
        assert!(check(&sched(Repeat::Daily, Some("08:00"), None, Some(2))).is_err());
        assert!(check(&sched(Repeat::Weekly, Some("23:59"), Some("sun"), None)).is_ok());
        assert!(check(&sched(Repeat::Weekly, Some("23:59"), Some("sunday"), None)).is_err());
        assert!(check(&sched(Repeat::Hours, None, None, Some(24))).is_ok());
        assert!(check(&sched(Repeat::Hours, None, None, Some(0))).is_err());
        assert!(check(&sched(Repeat::Hours, Some("08:00"), None, Some(3))).is_err());
        let mut zed = sched(Repeat::Hours, None, None, Some(3));
        zed.provider = "zed".into();
        assert!(check(&zed).is_err());
    }

    #[test]
    fn daily_is_today_when_the_time_is_ahead_else_tomorrow() {
        let s = sched(Repeat::Daily, Some("08:00"), None, None);
        let tz = TimeZone::UTC;
        assert_eq!(
            next_after(&s, ts("2026-12-22T07:59:00Z"), &tz),
            Some(ts("2026-12-22T08:00:00Z"))
        );
        assert_eq!(
            next_after(&s, ts("2026-12-22T08:00:00Z"), &tz),
            Some(ts("2026-12-23T08:00:00Z"))
        );
    }

    #[test]
    fn daily_follows_the_machine_clock() {
        let s = sched(Repeat::Daily, Some("08:00"), None, None);
        let tz = TimeZone::get("Asia/Ho_Chi_Minh").unwrap();
        // 08:00 at UTC+7 is 01:00 UTC.
        assert_eq!(
            next_after(&s, ts("2026-12-22T00:00:00Z"), &tz),
            Some(ts("2026-12-22T01:00:00Z"))
        );
    }

    #[test]
    fn weekly_finds_the_next_matching_day() {
        // 2026-12-22 is a Tuesday.
        let s = sched(Repeat::Weekly, Some("09:30"), Some("mon"), None);
        let tz = TimeZone::UTC;
        assert_eq!(
            next_after(&s, ts("2026-12-22T10:00:00Z"), &tz),
            Some(ts("2026-12-28T09:30:00Z"))
        );
        let tue = sched(Repeat::Weekly, Some("09:30"), Some("tue"), None);
        assert_eq!(
            next_after(&tue, ts("2026-12-22T10:00:00Z"), &tz),
            Some(ts("2026-12-29T09:30:00Z"))
        );
        assert_eq!(
            next_after(&tue, ts("2026-12-22T09:00:00Z"), &tz),
            Some(ts("2026-12-22T09:30:00Z"))
        );
    }

    #[test]
    fn hours_count_from_the_last_run() {
        let s = sched(Repeat::Hours, None, None, Some(6));
        assert_eq!(
            next_after(&s, ts("2026-12-22T10:15:00Z"), &TimeZone::UTC),
            Some(ts("2026-12-22T16:15:00Z"))
        );
    }

    #[test]
    fn a_missed_run_is_due_once_and_the_earliest_goes_first() {
        let tz = TimeZone::UTC;
        let mut state = BrainState::default();
        let daily = AppliedWorkflow {
            schedule: Some(sched(Repeat::Daily, Some("08:00"), None, None)),
            ..AppliedWorkflow::default()
        };
        let hourly = AppliedWorkflow {
            schedule: Some(sched(Repeat::Hours, None, None, Some(1))),
            ..AppliedWorkflow::default()
        };
        state.workflows.insert("daily".into(), daily);
        state.workflows.insert("hourly".into(), hourly);
        state
            .workflows
            .insert("plain".into(), AppliedWorkflow::default());
        assert_eq!(due(&state, ts("2026-12-20T23:00:00Z"), &tz), None);
        // Since 00:00: hourly due at 01:00, daily at 08:00. Days later, hourly is still first.
        assert_eq!(
            due(&state, ts("2026-12-25T12:00:00Z"), &tz).as_deref(),
            Some("hourly")
        );
        // After a run at 12:00, daily (missed since the 21st) runs once; not again until tomorrow.
        let ran = |at: &str| crate::brain::config::WorkflowRun {
            at: at.into(),
            provider: "claude".into(),
            scheduled: true,
            note: None,
            error: None,
        };
        state.workflows.get_mut("hourly").unwrap().last_run = Some(ran("2026-12-25T12:00:00Z"));
        assert_eq!(
            due(&state, ts("2026-12-25T12:02:00Z"), &tz).as_deref(),
            Some("daily")
        );
        state.workflows.get_mut("daily").unwrap().last_run = Some(ran("2026-12-25T12:02:00Z"));
        assert_eq!(due(&state, ts("2026-12-25T12:04:00Z"), &tz), None);
        assert_eq!(
            next_run_iso(&state.workflows["daily"], &tz).as_deref(),
            Some("2026-12-26T08:00:00Z")
        );
    }
}
