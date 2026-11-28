// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 BuddyCast contributors.

//! The slice of Foundation's `Calendar`, `TimeZone` and `Locale` the Tinycast date grammars use,
//! on chrono and the IANA database chrono-tz embeds. Instants are Unix seconds (`f64`), like
//! Foundation's `Date`; wall times follow ICU's rules: a time inside a DST gap moves forward by
//! the gap, and a repeated time resolves to its first occurrence.

use chrono::{Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Timelike};
use chrono_tz::Tz;

/// Foundation's `Date`: seconds since 1970-01-01 00:00 UTC.
pub type Instant = f64;

// MARK: - Time zone

#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    Named(Tz),
    /// A fixed offset in seconds, Foundation's `GMT+0530` zones.
    Fixed(i32),
}

impl Zone {
    pub const UTC: Zone = Zone::Fixed(0);

    /// Foundation's `TimeZone(identifier:)`: an IANA name, `GMT`/`UTC`, or `GMT±HHMM`.
    pub fn named(identifier: &str) -> Option<Zone> {
        if identifier == "GMT" || identifier == "UTC" {
            return Some(Zone::UTC);
        }
        if let Some(body) = identifier.strip_prefix("GMT") {
            let sign = match body.chars().next()? {
                '+' => 1,
                '-' => -1,
                _ => return None,
            };
            let digits = &body[1..];
            if !digits.bytes().all(|b| b.is_ascii_digit()) || !(1..=4).contains(&digits.len()) {
                return None;
            }
            let (hours, minutes) = if digits.len() <= 2 {
                (digits.parse::<i32>().ok()?, 0)
            } else {
                let split = digits.len() - 2;
                (digits[..split].parse::<i32>().ok()?, digits[split..].parse::<i32>().ok()?)
            };
            if hours > 18 || minutes > 59 {
                return None;
            }
            return Some(Zone::Fixed(sign * (hours * 3600 + minutes * 60)));
        }
        identifier.parse::<Tz>().ok().map(Zone::Named)
    }

    /// Foundation's `TimeZone(secondsFromGMT:)`.
    pub fn from_seconds(seconds: i32) -> Option<Zone> {
        (seconds.abs() <= 18 * 3600).then_some(Zone::Fixed(seconds))
    }

    pub fn identifier(&self) -> String {
        match self {
            Zone::Named(tz) => tz.name().to_string(),
            Zone::Fixed(0) => "GMT".to_string(),
            Zone::Fixed(seconds) => {
                let sign = if *seconds < 0 { '-' } else { '+' };
                let minutes = seconds.abs() / 60;
                format!("GMT{sign}{:02}{:02}", minutes / 60, minutes % 60)
            }
        }
    }

    /// Seconds east of UTC at `instant`.
    pub fn offset_at(&self, instant: Instant) -> i32 {
        match self {
            Zone::Fixed(seconds) => *seconds,
            Zone::Named(tz) => {
                let seconds = instant.floor() as i64;
                match chrono::DateTime::from_timestamp(seconds, 0) {
                    Some(utc) => tz.offset_from_utc_datetime(&utc.naive_utc()).fix().local_minus_utc(),
                    None => 0,
                }
            }
        }
    }

    fn local_offsets(&self, naive: &NaiveDateTime) -> LocalResult<i32> {
        match self {
            Zone::Fixed(seconds) => LocalResult::Single(*seconds),
            Zone::Named(tz) => match tz.offset_from_local_datetime(naive) {
                LocalResult::Single(o) => LocalResult::Single(o.fix().local_minus_utc()),
                LocalResult::Ambiguous(a, b) => {
                    LocalResult::Ambiguous(a.fix().local_minus_utc(), b.fix().local_minus_utc())
                }
                LocalResult::None => LocalResult::None,
            },
        }
    }

    /// The instant a wall time names. In a gap, `next_time` lands on the transition itself
    /// (Foundation's `.nextTime` policy); otherwise the gap's length is added, as ICU does.
    fn resolve(&self, naive: &NaiveDateTime, fraction: f64, next_time: bool) -> Instant {
        let wall = naive.and_utc().timestamp();
        match self.local_offsets(naive) {
            LocalResult::Single(offset) => (wall - offset as i64) as f64 + fraction,
            LocalResult::Ambiguous(first, second) => {
                // The first occurrence is the earlier instant, so the larger offset.
                (wall - first.max(second) as i64) as f64 + fraction
            }
            LocalResult::None => {
                let probe = *naive - Duration::hours(6);
                let before = match self.local_offsets(&probe) {
                    LocalResult::Single(o) => o,
                    LocalResult::Ambiguous(a, b) => a.min(b),
                    LocalResult::None => 0,
                };
                let shifted = (wall - before as i64) as f64;
                if !next_time {
                    return shifted + fraction;
                }
                // The transition lies between the two readings; find its first second.
                let after = self.offset_at(shifted);
                let mut lo = wall - after as i64;
                let mut hi = wall - before as i64;
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    if self.offset_at(mid as f64) == before { lo = mid } else { hi = mid }
                }
                hi as f64
            }
        }
    }
}

// MARK: - Locale

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HourCycle {
    H12,
    H23,
}

/// The parts of a locale the formatters read: the language/region and an hour-cycle override.
#[derive(Clone, Debug, PartialEq)]
pub struct CalcLocale {
    /// A BCP 47 or POSIX-style identifier such as `en_US`, `en-GB` or `en_US@hours=h23`.
    pub identifier: String,
}

impl CalcLocale {
    pub fn new(identifier: &str) -> Self {
        Self { identifier: identifier.to_string() }
    }

    fn base(&self) -> &str {
        self.identifier.split(['@', '.']).next().unwrap_or("")
    }

    /// The region subtag, uppercased (`US` for `en_US`).
    pub fn region(&self) -> Option<String> {
        self.base()
            .split(['_', '-'])
            .skip(1)
            .find(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()))
            .map(str::to_uppercase)
    }

    fn hour_override(&self) -> Option<HourCycle> {
        let lower = self.identifier.to_lowercase();
        if lower.contains("hours=h23") || lower.contains("hours=h24") || lower.contains("-hc-h23") {
            Some(HourCycle::H23)
        } else if lower.contains("hours=h12") || lower.contains("hours=h11") || lower.contains("-hc-h12") {
            Some(HourCycle::H12)
        } else {
            None
        }
    }

    /// Whether `j` in a skeleton reads as a 12-hour clock.
    pub fn hour_cycle(&self) -> HourCycle {
        if let Some(cycle) = self.hour_override() {
            return cycle;
        }
        // CLDR's preferred hour cycle is 12-hour in these regions.
        const TWELVE_HOUR: &[&str] = &[
            "US", "CA", "AU", "NZ", "IN", "PH", "PK", "BD", "EG", "SA", "AE", "JO", "KW", "QA", "BH", "OM",
            "MY", "SG", "HK", "TW", "KR", "CO", "MX", "VE", "SV", "HN", "NI", "PR", "DO", "GT", "PA", "IE",
        ];
        match self.region() {
            Some(region) if TWELVE_HOUR.contains(&region.as_str()) => HourCycle::H12,
            Some(_) => HourCycle::H23,
            None => HourCycle::H12,
        }
    }

    /// CLDR's day-period symbols for English: `AM` in the US, `am` in the Commonwealth.
    pub fn am_pm(&self) -> (&'static str, &'static str) {
        match self.region().as_deref() {
            Some("GB" | "AU" | "IE" | "IN" | "NZ" | "ZA") => ("am", "pm"),
            _ => ("AM", "PM"),
        }
    }

    /// CLDR's first day of the week: 1 (Sunday) or 2 (Monday).
    pub fn first_weekday(&self) -> u32 {
        const SUNDAY_FIRST: &[&str] = &[
            "AG", "AS", "BD", "BR", "BS", "BT", "BW", "BZ", "CA", "CN", "CO", "DM", "DO", "ET", "GT", "GU", "HK",
            "HN", "ID", "IL", "IN", "JM", "JP", "KE", "KH", "KR", "LA", "MH", "MM", "MO", "MT", "MX", "MZ", "NI",
            "NP", "PA", "PE", "PH", "PK", "PR", "PT", "PY", "SA", "SG", "SV", "TH", "TT", "TW", "UM", "US", "VE",
            "VI", "WS", "YE", "ZA", "ZW",
        ];
        match self.region() {
            Some(region) if !SUNDAY_FIRST.contains(&region.as_str()) => 2,
            _ => 1,
        }
    }

    /// CLDR's minimal days in the first week: 4 across most of Europe (ISO weeks), else 1.
    pub fn minimum_days_in_first_week(&self) -> u32 {
        const FOUR: &[&str] = &[
            "AD", "AN", "AT", "AX", "BE", "BG", "CH", "CZ", "DE", "DK", "EE", "ES", "FI", "FJ", "FO", "FR", "GB",
            "GF", "GG", "GI", "GP", "GR", "HU", "IE", "IM", "IS", "IT", "JE", "LI", "LT", "LU", "MC", "MQ", "NL",
            "NO", "PL", "RE", "RU", "SE", "SJ", "SK", "SM", "VA",
        ];
        match self.region() {
            Some(region) if FOUR.contains(&region.as_str()) => 4,
            _ => 1,
        }
    }
}

// MARK: - Calendar

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    Second,
    Minute,
    Hour,
    Day,
    WeekOfYear,
    Month,
    Year,
}

/// A Gregorian calendar in one zone and locale, Foundation's `Calendar`.
#[derive(Clone, Debug, PartialEq)]
pub struct CalcCalendar {
    pub time_zone: Zone,
    pub locale: CalcLocale,
    /// 1 is Sunday, as Foundation counts.
    pub first_weekday: u32,
    pub minimum_days_in_first_week: u32,
}

/// A wall-clock reading of an instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    /// 1 is Sunday.
    pub weekday: u32,
}

impl CalcCalendar {
    /// A Gregorian calendar whose week rules follow `locale`, as Foundation's do.
    pub fn new(time_zone: Zone, locale: CalcLocale) -> Self {
        Self {
            first_weekday: locale.first_weekday(),
            minimum_days_in_first_week: locale.minimum_days_in_first_week(),
            time_zone,
            locale,
        }
    }

    pub fn with_zone(&self, zone: Zone) -> Self {
        let mut copy = self.clone();
        copy.time_zone = zone;
        copy
    }

    pub fn naive(&self, instant: Instant) -> NaiveDateTime {
        let whole = instant.floor();
        let seconds = whole as i64 + self.time_zone.offset_at(whole) as i64;
        chrono::DateTime::from_timestamp(seconds, 0).map(|d| d.naive_utc()).unwrap_or_default()
    }

    fn fraction(instant: Instant) -> f64 {
        instant - instant.floor()
    }

    pub fn parts(&self, instant: Instant) -> Parts {
        let naive = self.naive(instant);
        Parts {
            year: naive.year(),
            month: naive.month(),
            day: naive.day(),
            hour: naive.hour(),
            minute: naive.minute(),
            second: naive.second(),
            weekday: naive.weekday().num_days_from_sunday() + 1,
        }
    }

    pub fn year(&self, instant: Instant) -> i32 {
        self.naive(instant).year()
    }

    pub fn weekday(&self, instant: Instant) -> u32 {
        self.parts(instant).weekday
    }

    /// The instant a wall date and time names; out-of-range days roll over, as Foundation's do.
    pub fn date(&self, year: i32, month: u32, day: i64, hour: u32, minute: u32, second: u32) -> Option<Instant> {
        let first = NaiveDate::from_ymd_opt(year, month, 1)?;
        let date = first.checked_add_signed(Duration::try_days(day - 1)?)?;
        let naive = date.and_hms_opt(hour, minute, second)?;
        Some(self.time_zone.resolve(&naive, 0.0, false))
    }

    pub fn date_ymd(&self, year: i32, month: u32, day: i64) -> Option<Instant> {
        self.date(year, month, day, 0, 0, 0)
    }

    pub fn start_of_day(&self, instant: Instant) -> Instant {
        let naive = self.naive(instant).date().and_time(NaiveTime::MIN);
        self.time_zone.resolve(&naive, 0.0, false)
    }

    /// Foundation's `date(bySettingHour:minute:second:of:)` with its default `.nextTime` policy.
    pub fn setting_hour(&self, hour: u32, minute: u32, second: u32, of: Instant) -> Option<Instant> {
        let naive = self.naive(of).date().and_hms_opt(hour, minute, second)?;
        Some(self.time_zone.resolve(&naive, 0.0, true))
    }

    pub fn is_same_day(&self, a: Instant, b: Instant) -> bool {
        self.naive(a).date() == self.naive(b).date()
    }

    /// Foundation's `date(byAdding:value:to:)`: calendar units keep the wall clock, the rest are
    /// elapsed time.
    pub fn adding(&self, component: Component, value: i64, to: Instant) -> Option<Instant> {
        let seconds = match component {
            Component::Second => Some(value),
            Component::Minute => value.checked_mul(60),
            Component::Hour => value.checked_mul(3600),
            _ => None,
        };
        if let Some(seconds) = seconds {
            let result = to + seconds as f64;
            return (result.abs() < 1e14).then_some(result);
        }
        let naive = self.naive(to);
        let date = naive.date();
        let moved = match component {
            Component::Day => date.checked_add_signed(Duration::try_days(value)?)?,
            Component::WeekOfYear => date.checked_add_signed(Duration::try_days(value.checked_mul(7)?)?)?,
            Component::Month | Component::Year => {
                let months = if component == Component::Year { value.checked_mul(12)? } else { value };
                let total = (date.year() as i64).checked_mul(12)?.checked_add(date.month0() as i64)?.checked_add(months)?;
                let year = i32::try_from(total.div_euclid(12)).ok()?;
                let month = total.rem_euclid(12) as u32 + 1;
                let last = last_day_of_month(year, month)?;
                NaiveDate::from_ymd_opt(year, month, date.day().min(last))?
            }
            _ => unreachable!(),
        };
        let wall = moved.and_time(naive.time());
        Some(self.time_zone.resolve(&wall, Self::fraction(to), false))
    }

    /// Whole `component`s from `from` to `to`, truncated toward zero, as `dateComponents(_:from:to:)`.
    pub fn difference(&self, component: Component, from: Instant, to: Instant) -> Option<i64> {
        let (a, b) = (self.naive(from), self.naive(to));
        let mut count = match component {
            Component::Day => (b.date() - a.date()).num_days(),
            Component::Year => (b.year() - a.year()) as i64,
            Component::Month => (b.year() as i64 * 12 + b.month0() as i64) - (a.year() as i64 * 12 + a.month0() as i64),
            _ => return Some(((to - from) / component_seconds(component)).trunc() as i64),
        };
        loop {
            let candidate = self.adding(component, count, from)?;
            if count > 0 && candidate > to {
                count -= 1;
            } else if count < 0 && candidate < to {
                count += 1;
            } else {
                return Some(count);
            }
        }
    }

    /// The start and end of the period holding `instant`, as `dateInterval(of:for:)`.
    pub fn interval(&self, component: Component, instant: Instant) -> Option<(Instant, Instant)> {
        let date = self.naive(instant).date();
        let (start, end) = match component {
            Component::Day => (date, date.succ_opt()?),
            Component::WeekOfYear => {
                let start = self.week_start(date);
                (start, start.checked_add_signed(Duration::days(7))?)
            }
            Component::Month => {
                let start = NaiveDate::from_ymd_opt(date.year(), date.month(), 1)?;
                let end = if date.month() == 12 {
                    NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)?
                } else {
                    NaiveDate::from_ymd_opt(date.year(), date.month() + 1, 1)?
                };
                (start, end)
            }
            Component::Year => {
                (NaiveDate::from_ymd_opt(date.year(), 1, 1)?, NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)?)
            }
            _ => return None,
        };
        let resolve = |d: NaiveDate| self.time_zone.resolve(&d.and_time(NaiveTime::MIN), 0.0, false);
        Some((resolve(start), resolve(end)))
    }

    fn week_start(&self, date: NaiveDate) -> NaiveDate {
        let weekday = date.weekday().num_days_from_sunday() + 1;
        let back = (weekday + 7 - self.first_weekday) % 7;
        date - Duration::days(back as i64)
    }

    fn first_week_start(&self, year: i32) -> Option<NaiveDate> {
        let january = NaiveDate::from_ymd_opt(year, 1, 1)?;
        let start = self.week_start(january);
        let days_in_year = 7 - (january - start).num_days();
        Some(if days_in_year >= self.minimum_days_in_first_week as i64 { start } else { start + Duration::days(7) })
    }

    /// The week-numbering year and week of the year holding `instant`.
    pub fn week_of_year(&self, instant: Instant) -> Option<(i32, u32)> {
        let date = self.naive(instant).date();
        let mut year = date.year();
        if date < self.first_week_start(year)? {
            year -= 1;
        } else if date >= self.first_week_start(year + 1)? {
            year += 1;
        }
        let weeks = (self.week_start(date) - self.first_week_start(year)?).num_days() / 7;
        Some((year, weeks as u32 + 1))
    }

    pub fn week_of_month(&self, instant: Instant) -> u32 {
        let date = self.naive(instant).date();
        let first = date.with_day(1).unwrap_or(date);
        let lead = (first.weekday().num_days_from_sunday() + 1 + 7 - self.first_weekday) % 7;
        let mut week = (date.day() - 1 + lead) / 7 + 1;
        if 7 - lead < self.minimum_days_in_first_week {
            week -= 1;
        }
        week
    }

    pub fn day_of_year(&self, instant: Instant) -> u32 {
        self.naive(instant).ordinal()
    }

    /// The day of the week `weekday` in week `week` of week-year `year`.
    pub fn date_from_week(&self, weekday: u32, week: u32, year: i32) -> Option<Instant> {
        let start = self.first_week_start(year)?;
        let offset = (weekday + 7 - self.first_weekday) % 7;
        let date = start.checked_add_signed(Duration::days((week as i64 - 1) * 7 + offset as i64))?;
        Some(self.time_zone.resolve(&date.and_time(NaiveTime::MIN), 0.0, false))
    }
}

fn component_seconds(component: Component) -> f64 {
    match component {
        Component::Second => 1.0,
        Component::Minute => 60.0,
        Component::Hour => 3600.0,
        _ => 86400.0,
    }
}

fn last_day_of_month(year: i32, month: u32) -> Option<u32> {
    let next = if month == 12 { NaiveDate::from_ymd_opt(year + 1, 1, 1)? } else { NaiveDate::from_ymd_opt(year, month + 1, 1)? };
    Some(next.pred_opt()?.day())
}

/// Days from civil date `a` to civil date `b`.
pub fn civil_days_between(a: NaiveDate, b: NaiveDate) -> i64 {
    (b - a).num_days()
}

/// The ISO calendar date of an instant read in `zone`.
pub fn civil_date(zone: &Zone, instant: Instant) -> NaiveDate {
    CalcCalendar::new(zone.clone(), CalcLocale::new("en_US")).naive(instant).date()
}
