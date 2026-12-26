//! When automatic jobs run: systemd calendar expressions and cron lines.

use crate::reading::Lang;

/// A repetition in words a user knows, or the original expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Schedule {
    EveryMinutes(u32),
    EveryHours(u32),
    /// At this minute of every hour.
    Hourly(u32),
    Daily(Vec<(u32, u32)>),
    /// 0 is Sunday.
    Weekly(u32, u32, u32),
    Monthly(u32, u32, u32),
    EveryDays(u32),
    /// Anything rarer, as written.
    Expression(String),
    AfterBoot(String),
    AfterStart(String),
    AfterLastRun(String),
    AtBoot,
    /// Not by time: a watched path or an address that is listened on.
    Watches(String),
    Listens(String),
}

const DAYS_TR: [&str; 7] = [
    "pazar",
    "pazartesi",
    "salı",
    "çarşamba",
    "perşembe",
    "cuma",
    "cumartesi",
];
const DAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const DAY_KEYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const MONTH_KEYS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// systemd writes spans as `1d` or `1h 30min`, which only its users read.
fn span(s: &str, tr: bool) -> String {
    let words = |part: &str| {
        let at = part.find(|c: char| c.is_ascii_alphabetic())?;
        let (n, unit) = part.split_at(at);
        let (t, one, many) = match unit {
            "month" => ("ay", "month", "months"),
            "w" => ("hafta", "week", "weeks"),
            "d" => ("gün", "day", "days"),
            "h" => ("saat", "hour", "hours"),
            "min" => ("dakika", "minute", "minutes"),
            "s" => ("saniye", "second", "seconds"),
            _ => return None,
        };
        Some(format!(
            "{n} {}",
            if tr {
                t
            } else if n == "1" {
                one
            } else {
                many
            }
        ))
    };
    let parts: Option<Vec<String>> = s.split_whitespace().map(words).collect();
    parts
        .filter(|p| !p.is_empty())
        .map_or_else(|| s.to_string(), |p| p.join(" "))
}

impl Schedule {
    pub fn text(&self, l: Lang) -> String {
        let tr = l == Lang::Tr;
        let clock = |h: u32, m: u32| format!("{h:02}:{m:02}");
        match self {
            Schedule::EveryMinutes(1) if tr => "dakikada bir".into(),
            Schedule::EveryMinutes(1) => "every minute".into(),
            Schedule::EveryMinutes(n) if tr => format!("{n} dakikada bir"),
            Schedule::EveryMinutes(n) => format!("every {n} minutes"),
            Schedule::EveryHours(n) if tr => format!("{n} saatte bir"),
            Schedule::EveryHours(n) => format!("every {n} hours"),
            Schedule::Hourly(m) if tr => format!("her saat, {m}. dakikada"),
            Schedule::Hourly(m) => format!("every hour at minute {m}"),
            Schedule::Daily(at) => {
                let at: Vec<String> = at.iter().map(|(h, m)| clock(*h, *m)).collect();
                format!(
                    "{} {}",
                    if tr { "her gün" } else { "daily at" },
                    at.join(", ")
                )
            }
            Schedule::Weekly(d, h, m) if tr => {
                format!("her {} {}", DAYS_TR[*d as usize % 7], clock(*h, *m))
            }
            Schedule::Weekly(d, h, m) => {
                format!("every {} at {}", DAYS_EN[*d as usize % 7], clock(*h, *m))
            }
            Schedule::Monthly(d, h, m) if tr => format!("her ayın {d}. günü {}", clock(*h, *m)),
            Schedule::Monthly(d, h, m) => format!("on day {d} of each month at {}", clock(*h, *m)),
            Schedule::EveryDays(1) if tr => "günde bir".into(),
            Schedule::EveryDays(1) => "once a day".into(),
            Schedule::EveryDays(n) if tr => format!("{n} günde bir"),
            Schedule::EveryDays(n) => format!("every {n} days"),
            Schedule::Expression(e) => e.clone(),
            Schedule::AfterBoot(t) if tr => format!("açılıştan {} sonra", span(t, tr)),
            Schedule::AfterBoot(t) => format!("{} after boot", span(t, tr)),
            Schedule::AfterStart(t) if tr => {
                format!("zamanlayıcı açıldıktan {} sonra", span(t, tr))
            }
            Schedule::AfterStart(t) => format!("{} after the timer starts", span(t, tr)),
            Schedule::AfterLastRun(t) if tr => format!("önceki çalışmadan {} sonra", span(t, tr)),
            Schedule::AfterLastRun(t) => format!("{} after the previous run", span(t, tr)),
            Schedule::AtBoot if tr => "her açılışta".into(),
            Schedule::AtBoot => "at every boot".into(),
            Schedule::Watches(p) if tr => format!("değişince: {p}"),
            Schedule::Watches(p) => format!("when this changes: {p}"),
            Schedule::Listens(a) if tr => format!("bağlantı gelince: {a}"),
            Schedule::Listens(a) => format!("on a connection to {a}"),
        }
    }
}

/// From the normalized form systemd reports, e.g. `*-*-* 06,18:00:00`.
pub fn calendar(expression: &str) -> Schedule {
    known_calendar(expression).unwrap_or_else(|| Schedule::Expression(expression.to_string()))
}

fn known_calendar(e: &str) -> Option<Schedule> {
    let mut parts: Vec<&str> = e.split_whitespace().collect();
    let day = match parts.first()?.get(..3) {
        Some(d) if !parts[0].contains('-') => {
            let i = DAY_KEYS.iter().position(|k| d.eq_ignore_ascii_case(k))? as u32;
            // "Mon..Fri" and "Mon,Thu" stay as written.
            (parts.remove(0).len() == 3).then_some(i).map(Some)?
        }
        _ => None,
    };
    let [date, time] = parts[..] else { return None };
    let mut time = time.split(':');
    let (h, m, s) = (time.next()?, time.next()?, time.next()?);
    if s.parse::<u32>().ok()? != 0 {
        return None;
    }
    let every_day = date == "*-*-*";
    if let (true, None, Some((start, step))) = (every_day, day, m.split_once('/')) {
        return (h == "*" && start.parse::<u32>().ok()? < step.parse().ok()?)
            .then_some(Schedule::EveryMinutes(step.parse().ok()?));
    }
    let minute: u32 = m.parse().ok()?;
    if let (true, None) = (every_day, day) {
        if h == "*" {
            return Some(Schedule::Hourly(minute));
        }
        if let Some((_, step)) = h.split_once('/') {
            return Some(Schedule::EveryHours(step.parse().ok()?));
        }
        let hours: Option<Vec<(u32, u32)>> = h
            .split(',')
            .map(|h| Some((h.parse().ok()?, minute)))
            .collect();
        return hours.map(Schedule::Daily);
    }
    let hour: u32 = h.parse().ok()?;
    match day {
        Some(d) if every_day => Some(Schedule::Weekly(d, hour, minute)),
        None => Some(Schedule::Monthly(
            date.strip_prefix("*-*-")?.parse().ok()?,
            hour,
            minute,
        )),
        _ => None,
    }
}

/// The five time fields of a cron line as sets of allowed values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u64,
    days: u64,
    months: u64,
    weekdays: u64,
    /// Restricted days of month and of week count as "either", not "both".
    either_day: bool,
    text: String,
}

impl Cron {
    /// `None` when the line is not one cron would accept.
    pub fn parse(fields: &str) -> Option<Self> {
        let f: Vec<&str> = fields.split_whitespace().collect();
        let [m, h, dom, mon, dow] = f[..] else {
            return None;
        };
        let weekdays = set(dow, 0, 7, &DAY_KEYS, 0)?;
        Some(Self {
            minutes: set(m, 0, 59, &[], 0)?,
            hours: set(h, 0, 23, &[], 0)?,
            days: set(dom, 1, 31, &[], 0)?,
            months: set(mon, 1, 12, &MONTH_KEYS, 1)?,
            // Both 0 and 7 are Sunday.
            weekdays: (weekdays | weekdays >> 7) & 0x7f,
            either_day: !dom.starts_with('*') && !dow.starts_with('*'),
            text: f.join(" "),
        })
    }

    pub fn schedule(&self) -> Schedule {
        let one = |s: u64| (s.count_ones() == 1).then(|| s.trailing_zeros());
        let all_days = self.days == 0xffff_fffe;
        let all_months = self.months == 0x1ffe;
        let all_weekdays = self.weekdays == 0x7f;
        let raw = || Schedule::Expression(self.text.clone());
        if !all_months {
            return raw();
        }
        let every_day = all_days && all_weekdays;
        if every_day && self.hours == 0xff_ffff {
            return match (one(self.minutes), step(self.minutes, 60)) {
                (Some(m), _) => Schedule::Hourly(m),
                (_, Some(n)) => Schedule::EveryMinutes(n),
                _ => raw(),
            };
        }
        let Some(m) = one(self.minutes) else {
            return raw();
        };
        if every_day {
            if let Some(n) = step(self.hours, 24) {
                return Schedule::EveryHours(n);
            }
            return Schedule::Daily(
                (0..24)
                    .filter(|h| self.hours >> h & 1 == 1)
                    .map(|h| (h, m))
                    .collect(),
            );
        }
        let Some(h) = one(self.hours) else {
            return raw();
        };
        match (one(self.days), one(self.weekdays)) {
            (None, Some(d)) if all_days => Schedule::Weekly(d, h, m),
            (Some(d), None) if all_weekdays => Schedule::Monthly(d, h, m),
            _ => raw(),
        }
    }

    /// First minute after `now` (seconds since 1970) that matches, in local
    /// time; `None` for dates that never come.
    pub fn next(&self, now: f64) -> Option<f64> {
        let start = local(now as i64 + 60 - (now as i64).rem_euclid(60));
        // The rarest valid line is 29 February.
        for day in 0..366 * 8 {
            let mut t = start;
            t.tm_mday += day;
            // Noon, so that a clock change cannot move it to another day.
            (t.tm_hour, t.tm_min, t.tm_sec, t.tm_isdst) = (12, 0, 0, -1);
            seconds(&mut t)?;
            if !self.runs_on(&t) {
                continue;
            }
            for h in (0..24).filter(|h| self.hours >> h & 1 == 1) {
                for m in (0..60).filter(|m| self.minutes >> m & 1 == 1) {
                    if day == 0 && (h, m) < (start.tm_hour, start.tm_min) {
                        continue;
                    }
                    let mut at = t;
                    (at.tm_hour, at.tm_min, at.tm_isdst) = (h, m, -1);
                    return seconds(&mut at).map(|s| s as f64);
                }
            }
        }
        None
    }

    fn runs_on(&self, t: &libc::tm) -> bool {
        let day = self.days >> t.tm_mday & 1 == 1;
        let weekday = self.weekdays >> t.tm_wday & 1 == 1;
        let day = if self.either_day {
            day || weekday
        } else {
            day && weekday
        };
        day && self.months >> (t.tm_mon + 1) & 1 == 1
    }
}

/// `n` when the set is 0, n, 2n, … up to `end`, possibly with a later start.
fn step(set: u64, end: u32) -> Option<u32> {
    let first = set.trailing_zeros();
    let n = (set & (set - 1)).trailing_zeros().checked_sub(first)?;
    let whole = (first..end)
        .step_by(n as usize)
        .fold(0u64, |s, i| s | 1 << i);
    (n < end && end.is_multiple_of(n) && first < n && whole == set).then_some(n)
}

fn set(field: &str, low: u32, high: u32, names: &[&str], names_from: u32) -> Option<u64> {
    let value = |s: &str| -> Option<u32> {
        let named = names
            .iter()
            .position(|n| s.eq_ignore_ascii_case(n))
            .map(|i| i as u32 + names_from);
        named
            .or_else(|| s.parse().ok())
            .filter(|v| (low..=high).contains(v))
    };
    let mut out = 0u64;
    for part in field.split(',') {
        let (range, by) = match part.split_once('/') {
            Some((r, n)) => (r, n.parse::<u32>().ok().filter(|n| *n > 0)?),
            None => (part, 1),
        };
        let (from, to) = match range.split_once('-') {
            Some((a, b)) => (value(a)?, value(b)?),
            None if range == "*" => (low, high),
            None if part.contains('/') => (value(range)?, high),
            None => (value(range)?, value(range)?),
        };
        out = (from..=to)
            .step_by(by as usize)
            .fold(out, |s, v| s | 1 << v);
    }
    (out != 0).then_some(out)
}

fn local(secs: i64) -> libc::tm {
    // SAFETY: `localtime_r` only writes to the given local, and an all-zero
    // `tm` is a valid value.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut t);
        t
    }
}

fn seconds(t: &mut libc::tm) -> Option<i64> {
    // SAFETY: `mktime` reads and normalizes only `t`.
    let s = unsafe { libc::mktime(t) };
    (s != -1).then_some(s)
}

/// Seconds since 1970 of a local date and time; `None` for one that does not
/// exist.
pub fn from_local(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Option<f64> {
    let small = |v: u32| i32::try_from(v).ok().filter(|v| *v < 100);
    let mut t = local(0);
    t.tm_year = year.checked_sub(1900)?;
    t.tm_mon = small(month)? - 1;
    (t.tm_mday, t.tm_hour, t.tm_min) = (small(day)?, small(hour)?, small(minute)?);
    (t.tm_sec, t.tm_isdst) = (0, -1);
    let at = seconds(&mut t)? as f64;
    let same = (year, month, day, hour, minute);
    local_time(at)
        .is_some_and(|(y, mo, d, h, m, _)| (y, mo, d, h, m) == same)
        .then_some(at)
}

/// Local date and time, `2026-12-24 19:51`; `None` before 1970.
pub fn local_time(at: f64) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let t = (at > 0.0).then(|| local(at as i64))?;
    Some((
        t.tm_year + 1900,
        t.tm_mon as u32 + 1,
        t.tm_mday as u32,
        t.tm_hour as u32,
        t.tm_min as u32,
        t.tm_sec as u32,
    ))
}

#[cfg(test)]
#[path = "schedule_tests.rs"]
mod tests;
