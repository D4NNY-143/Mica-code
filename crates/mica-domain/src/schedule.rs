use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{
    DateTime, Datelike, Days, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc,
    Weekday,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chat::ReasoningEffort;
use crate::config::ProviderKind;

const MAX_SEARCH_DAYS: u64 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleTarget {
    ThisSession,
    NewOnce,
    New,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPreset {
    pub provider: ProviderKind,
    pub model: String,
    pub reasoning_effort: ReasoningEffort,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub id: Uuid,
    pub title: String,
    pub prompt: String,
    pub rrule: String,
    pub target: ScheduleTarget,
    pub active: bool,
    #[serde(default)]
    pub ended: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub next_run_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_delivered_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scheduled_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_session_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub preset: SessionPreset,
}

#[derive(Debug, Clone)]
pub struct ScheduleStore {
    path: PathBuf,
    tasks: Vec<ScheduledTask>,
}

impl ScheduleStore {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let tasks = if path.exists() {
            let bytes = fs::read(&path).map_err(|error| error.to_string())?;
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?
        } else {
            Vec::new()
        };
        Ok(Self { path, tasks })
    }

    pub fn empty(path: PathBuf) -> Self {
        Self {
            path,
            tasks: Vec::new(),
        }
    }

    pub fn tasks(&self) -> &[ScheduledTask] {
        &self.tasks
    }

    pub fn tasks_mut(&mut self) -> &mut Vec<ScheduledTask> {
        &mut self.tasks
    }

    pub fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(&self.tasks).map_err(|error| error.to_string())?;
        fs::write(&self.path, bytes).map_err(|error| error.to_string())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone)]
struct Recurrence {
    start: DateTime<Utc>,
    offset: FixedOffset,
    frequency: Frequency,
    interval: u64,
    count: Option<u64>,
    until: Option<DateTime<Utc>>,
    hours: Vec<u32>,
    minutes: Vec<u32>,
    second: u32,
    weekdays: HashSet<Weekday>,
    month_days: HashSet<u32>,
    months: HashSet<u32>,
}

pub fn next_occurrence(
    rrule: &str,
    after: DateTime<Utc>,
) -> Result<Option<DateTime<Utc>>, String> {
    let recurrence = parse_recurrence(rrule)?;
    let start_date = recurrence
        .start
        .with_timezone(&recurrence.offset)
        .date_naive();
    let mut occurrences = 0u64;
    for day_offset in 0..MAX_SEARCH_DAYS {
        let date = start_date
            .checked_add_days(Days::new(day_offset))
            .ok_or_else(|| "recurrence date overflow".to_string())?;
        if !date_matches(&recurrence, start_date, date) {
            continue;
        }
        for hour in &recurrence.hours {
            for minute in &recurrence.minutes {
                let local = date
                    .and_hms_opt(*hour, *minute, recurrence.second)
                    .ok_or_else(|| "invalid recurrence local time".to_string())?;
                let Some(local) = recurrence.offset.from_local_datetime(&local).single() else {
                    continue;
                };
                let utc = local.with_timezone(&Utc);
                if utc < recurrence.start {
                    continue;
                }
                if recurrence.until.is_some_and(|until| utc > until) {
                    return Ok(None);
                }
                occurrences = occurrences.saturating_add(1);
                if recurrence.count.is_some_and(|count| occurrences > count) {
                    return Ok(None);
                }
                if utc > after {
                    return Ok(Some(utc));
                }
            }
        }
    }
    Err(format!(
        "recurrence search exceeded {MAX_SEARCH_DAYS} days without another occurrence"
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OccurrenceResolution {
    pub latest_due: DateTime<Utc>,
    pub next: Option<DateTime<Utc>>,
}

pub fn resolve_due(
    rrule: &str,
    stored_next: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<OccurrenceResolution, String> {
    if stored_next > now {
        return Err("the stored occurrence is not due".into());
    }
    let mut latest_due = stored_next;
    let mut cursor = stored_next;
    for _ in 0..10_000 {
        match next_occurrence(rrule, cursor)? {
            Some(next) if next <= now => {
                latest_due = next;
                cursor = next;
            }
            Some(next) => {
                return Ok(OccurrenceResolution {
                    latest_due,
                    next: Some(next),
                });
            }
            None => {
                return Ok(OccurrenceResolution {
                    latest_due,
                    next: None,
                });
            }
        }
    }
    Err("more than 10000 missed occurrences; refine the recurrence before delivery".into())
}

fn date_matches(recurrence: &Recurrence, start: NaiveDate, date: NaiveDate) -> bool {
    match recurrence.frequency {
        Frequency::Daily => {
            (date - start).num_days() as u64 % recurrence.interval == 0
        }
        Frequency::Weekly => {
            let week = ((date - start).num_days()
                + start.weekday().num_days_from_monday() as i64)
                .div_euclid(7);
            week as u64 % recurrence.interval == 0
                && recurrence.weekdays.contains(&date.weekday())
        }
        Frequency::Monthly => {
            let months = (date.year() - start.year()) * 12 + date.month() as i32 - start.month() as i32;
            months >= 0
                && months as u64 % recurrence.interval == 0
                && recurrence.month_days.contains(&date.day())
        }
        Frequency::Yearly => {
            (date.year() - start.year()) >= 0
                && (date.year() - start.year()) as u64 % recurrence.interval == 0
                && recurrence.months.contains(&date.month())
                && recurrence.month_days.contains(&date.day())
        }
    }
}

fn parse_recurrence(rrule: &str) -> Result<Recurrence, String> {
    let normalized = rrule.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().filter(|line| !line.is_empty()).collect();
    if lines.len() != 2 || !lines[0].starts_with("DTSTART") || !lines[1].starts_with("RRULE:") {
        return Err("rrule requires exactly one DTSTART line and one RRULE line".into());
    }
    let (start, offset) = parse_dtstart(lines[0])?;
    let mut frequency = None;
    let mut interval = 1u64;
    let mut count = None;
    let mut until = None;
    let mut hours = None;
    let mut minutes = None;
    let mut weekdays = None;
    let mut month_days = None;
    let mut months = None;
    let mut seen = HashSet::new();
    for part in lines[1].trim_start_matches("RRULE:").split(';') {
        let (key, value) = part
            .split_once('=')
            .ok_or_else(|| format!("invalid RRULE part '{part}'"))?;
        if !seen.insert(key) {
            return Err(format!("duplicate RRULE key '{key}'"));
        }
        match key {
            "FREQ" => {
                frequency = Some(match value {
                    "DAILY" => Frequency::Daily,
                    "WEEKLY" => Frequency::Weekly,
                    "MONTHLY" => Frequency::Monthly,
                    "YEARLY" => Frequency::Yearly,
                    _ => return Err(format!("unsupported FREQ '{value}'")),
                })
            }
            "INTERVAL" => interval = parse_number(value, 1, 1_000, key)? as u64,
            "COUNT" => count = Some(parse_number(value, 1, 1_000, key)? as u64),
            "UNTIL" => until = Some(parse_utc(value)?),
            "BYHOUR" => hours = Some(parse_values(value, 0, 23, key)?),
            "BYMINUTE" => minutes = Some(parse_values(value, 0, 59, key)?),
            "BYDAY" => {
                let values = value
                    .split(',')
                    .map(|value| match value {
                        "MO" => Ok(Weekday::Mon),
                        "TU" => Ok(Weekday::Tue),
                        "WE" => Ok(Weekday::Wed),
                        "TH" => Ok(Weekday::Thu),
                        "FR" => Ok(Weekday::Fri),
                        "SA" => Ok(Weekday::Sat),
                        "SU" => Ok(Weekday::Sun),
                        _ => Err(format!("unsupported BYDAY value '{value}'")),
                    })
                    .collect::<Result<HashSet<_>, _>>()?;
                weekdays = Some(values);
            }
            "BYMONTHDAY" => {
                month_days = Some(
                    parse_values(value, 1, 31, key)?
                        .into_iter()
                        .collect::<HashSet<_>>(),
                )
            }
            "BYMONTH" => {
                months = Some(
                    parse_values(value, 1, 12, key)?
                        .into_iter()
                        .collect::<HashSet<_>>(),
                )
            }
            _ => return Err(format!("unsupported RRULE key '{key}'")),
        }
    }
    let frequency = frequency.ok_or_else(|| "RRULE requires FREQ".to_string())?;
    let has_weekdays = weekdays.is_some();
    let has_month_days = month_days.is_some();
    let has_months = months.is_some();
    let local_start = start.with_timezone(&offset);
    let hours = hours.unwrap_or_else(|| vec![local_start.hour()]);
    let minutes = minutes.unwrap_or_else(|| vec![local_start.minute()]);
    let weekdays = weekdays.unwrap_or_else(|| {
        if frequency == Frequency::Weekly {
            HashSet::from([local_start.weekday()])
        } else {
            HashSet::new()
        }
    });
    let month_days = month_days.unwrap_or_else(|| {
        if matches!(frequency, Frequency::Monthly | Frequency::Yearly) {
            HashSet::from([local_start.day()])
        } else {
            HashSet::new()
        }
    });
    let months = months.unwrap_or_else(|| {
        if frequency == Frequency::Yearly {
            HashSet::from([local_start.month()])
        } else {
            HashSet::new()
        }
    });
    if frequency != Frequency::Weekly && has_weekdays {
        return Err("BYDAY is supported only for WEEKLY in Mica's RFC 5545 subset".into());
    }
    if !matches!(frequency, Frequency::Monthly | Frequency::Yearly) && has_month_days {
        return Err("BYMONTHDAY requires MONTHLY or YEARLY".into());
    }
    if frequency != Frequency::Yearly && has_months {
        return Err("BYMONTH requires YEARLY".into());
    }
    Ok(Recurrence {
        start,
        offset,
        frequency,
        interval,
        count,
        until,
        hours: sorted(hours, 24)?,
        minutes: sorted(minutes, 60)?,
        second: local_start.second(),
        weekdays,
        month_days,
        months,
    })
}

fn parse_dtstart(line: &str) -> Result<(DateTime<Utc>, FixedOffset), String> {
    if let Some(value) = line.strip_prefix("DTSTART:") {
        let start = parse_utc(value)?;
        return Ok((start, FixedOffset::east_opt(0).expect("UTC offset")));
    }
    let (zone, value) = line
        .strip_prefix("DTSTART;TZID=")
        .and_then(|line| line.split_once(':'))
        .ok_or_else(|| "unsupported DTSTART format".to_string())?;
    let local = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")
        .map_err(|_| "DTSTART local time must use YYYYMMDDTHHMMSS".to_string())?;
    let offset = if zone == "UTC" {
        FixedOffset::east_opt(0).expect("UTC offset")
    } else if let Some(hours) = zone
        .strip_prefix("Etc/GMT+")
        .or_else(|| zone.strip_prefix("Etc/GMT-"))
    {
        let hours: i32 = hours
            .parse()
            .map_err(|_| "invalid Etc/GMT offset".to_string())?;
        if !(0..=14).contains(&hours) {
            return Err("Etc/GMT offset must be between 0 and 14".into());
        }
        let sign = if zone.starts_with("Etc/GMT+") { -1 } else { 1 };
        FixedOffset::east_opt(sign * hours * 3600)
            .ok_or_else(|| "invalid fixed offset".to_string())?
    } else {
        return Err(format!(
            "time zone '{zone}' is not supported; Mica accepts UTC and fixed Etc/GMT±N zones only"
        ));
    };
    let local = offset
        .from_local_datetime(&local)
        .single()
        .ok_or_else(|| "DTSTART names a nonexistent or ambiguous local time".to_string())?;
    Ok((local.with_timezone(&Utc), offset))
}

fn parse_utc(value: &str) -> Result<DateTime<Utc>, String> {
    NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%SZ")
        .map(|value| Utc.from_utc_datetime(&value))
        .map_err(|_| "UTC instant must use YYYYMMDDTHHMMSSZ".to_string())
}

fn parse_number(value: &str, minimum: u32, maximum: u32, key: &str) -> Result<u32, String> {
    let value: u32 = value
        .parse()
        .map_err(|_| format!("{key} must be an integer"))?;
    if (minimum..=maximum).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{key} must be between {minimum} and {maximum}"))
    }
}

fn parse_values(value: &str, minimum: u32, maximum: u32, key: &str) -> Result<Vec<u32>, String> {
    let values = value
        .split(',')
        .map(|value| parse_number(value, minimum, maximum, key))
        .collect::<Result<Vec<_>, _>>()?;
    if values.is_empty() || values.len() > maximum as usize + 1 {
        return Err(format!("{key} has too many values"));
    }
    Ok(values)
}

fn sorted(values: Vec<u32>, maximum: usize) -> Result<Vec<u32>, String> {
    let values: HashSet<u32> = values.into_iter().collect();
    if values.is_empty() || values.len() > maximum {
        return Err("too many recurrence time values".into());
    }
    let mut values: Vec<u32> = values.into_iter().collect();
    values.sort_unstable();
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn daily_weekly_monthly_and_yearly_occurrences_are_computed() {
        let daily = "DTSTART:20260101T080000Z\nRRULE:FREQ=DAILY;INTERVAL=2;BYHOUR=8,18;BYMINUTE=30";
        assert_eq!(
            next_occurrence(daily, utc("2026-01-01T09:00:00Z")).unwrap(),
            Some(utc("2026-01-01T18:30:00Z"))
        );
        assert_eq!(
            next_occurrence(daily, utc("2026-01-01T19:00:00Z")).unwrap(),
            Some(utc("2026-01-03T08:30:00Z"))
        );
        let weekly = "DTSTART:20260101T080000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;BYHOUR=8;BYMINUTE=0";
        assert_eq!(
            next_occurrence(weekly, utc("2026-01-01T09:00:00Z")).unwrap(),
            Some(utc("2026-01-02T08:00:00Z"))
        );
        let monthly = "DTSTART:20260131T080000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;BYHOUR=8;BYMINUTE=0";
        assert_eq!(
            next_occurrence(monthly, utc("2026-01-31T09:00:00Z")).unwrap(),
            Some(utc("2026-03-31T08:00:00Z"))
        );
        let yearly = "DTSTART:20240229T080000Z\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=29;BYHOUR=8;BYMINUTE=0";
        assert_eq!(
            next_occurrence(yearly, utc("2024-03-01T00:00:00Z")).unwrap(),
            Some(utc("2028-02-29T08:00:00Z"))
        );
    }

    #[test]
    fn count_until_fixed_offsets_and_unsupported_rules_are_explicit() {
        let once = "DTSTART:20260101T080000Z\nRRULE:FREQ=DAILY;COUNT=1";
        assert_eq!(next_occurrence(once, utc("2025-01-01T00:00:00Z")).unwrap(), Some(utc("2026-01-01T08:00:00Z")));
        assert_eq!(next_occurrence(once, utc("2026-01-02T00:00:00Z")).unwrap(), None);
        let once_with_seconds = "DTSTART:20260101T080045Z\nRRULE:FREQ=DAILY;COUNT=1";
        assert_eq!(
            next_occurrence(once_with_seconds, utc("2026-01-01T08:00:44Z")).unwrap(),
            Some(utc("2026-01-01T08:00:45Z"))
        );
        assert_eq!(
            next_occurrence(once_with_seconds, utc("2026-01-01T08:00:45Z")).unwrap(),
            None
        );
        let fixed = "DTSTART;TZID=Etc/GMT-5:20260101T080000\nRRULE:FREQ=DAILY;COUNT=1";
        assert_eq!(next_occurrence(fixed, utc("2025-01-01T00:00:00Z")).unwrap(), Some(utc("2026-01-01T03:00:00Z")));
        let fixed_west = "DTSTART;TZID=Etc/GMT+5:20260101T080000\nRRULE:FREQ=DAILY;COUNT=1";
        assert_eq!(next_occurrence(fixed_west, utc("2025-01-01T00:00:00Z")).unwrap(), Some(utc("2026-01-01T13:00:00Z")));
        assert!(next_occurrence("DTSTART;TZID=Europe/Berlin:20260101T080000\nRRULE:FREQ=DAILY", utc("2025-01-01T00:00:00Z")).is_err());
        assert!(next_occurrence("DTSTART:20260101T080000Z\nRRULE:FREQ=MONTHLY;BYSETPOS=-1", utc("2025-01-01T00:00:00Z")).is_err());
    }

    #[test]
    fn catch_up_collapses_to_the_latest_due_occurrence() {
        let daily = "DTSTART:20260101T080000Z\nRRULE:FREQ=DAILY;BYHOUR=8;BYMINUTE=0";
        let resolved = resolve_due(daily, utc("2026-01-01T08:00:00Z"), utc("2026-01-05T12:00:00Z"))
            .unwrap();
        assert_eq!(resolved.latest_due, utc("2026-01-05T08:00:00Z"));
        assert_eq!(resolved.next, Some(utc("2026-01-06T08:00:00Z")));

        let twice = "DTSTART:20260101T080000Z\nRRULE:FREQ=DAILY;COUNT=2";
        let resolved = resolve_due(twice, utc("2026-01-01T08:00:00Z"), utc("2026-02-01T00:00:00Z"))
            .unwrap();
        assert_eq!(resolved.latest_due, utc("2026-01-02T08:00:00Z"));
        assert_eq!(resolved.next, None);
    }

    #[test]
    fn store_round_trip_preserves_tasks() {
        let path = std::env::temp_dir().join(format!(
            "mica-schedule-test-{}.json",
            Uuid::new_v4()
        ));
        let mut store = ScheduleStore::empty(path.clone());
        let now = Utc::now();
        store.tasks_mut().push(ScheduledTask {
            id: Uuid::new_v4(),
            title: "Reminder".into(),
            prompt: "Check status".into(),
            rrule: "DTSTART:20260101T080000Z\nRRULE:FREQ=DAILY;COUNT=1".into(),
            target: ScheduleTarget::ThisSession,
            active: true,
            ended: false,
            created_at: now,
            updated_at: now,
            next_run_at: Some(now),
            last_delivered_at: None,
            last_scheduled_at: None,
            target_session_id: None,
            last_error: None,
            preset: SessionPreset {
                provider: ProviderKind::LmStudio,
                model: "local".into(),
                reasoning_effort: ReasoningEffort::Auto,
            },
        });
        store.save().unwrap();
        let restored = ScheduleStore::load(path.clone()).unwrap();
        assert_eq!(restored.tasks(), store.tasks());
        fs::remove_file(path).unwrap();
    }
}
