//! Everything that starts work by itself: systemd timers, paths and sockets,
//! and cron. Only read, never changed.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::time::Duration;

use crate::run;
use crate::schedule::{Cron, Schedule, calendar};
use crate::services::ServiceScope;

const LIMIT: Duration = Duration::from_secs(10);
const PROPERTIES: &str = "--property=Id,Description,ActiveState,UnitFileState,Triggers,TimersCalendar,TimersMonotonic,LastTriggerUSec,Paths,Listen,FragmentPath";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Timer,
    Cron,
    Path,
    Socket,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub kind: Kind,
    pub scope: ServiceScope,
    /// Unit name, or the file a cron line is in.
    pub name: String,
    /// Units it starts, or the command.
    pub runs: String,
    pub description: String,
    pub schedule: Vec<Schedule>,
    /// Seconds since 1970. `None` when it does not depend on time, is switched
    /// off, or cannot be told in advance.
    pub next: Option<f64>,
    pub last: Option<f64>,
    pub active: bool,
    /// `enabled`, `disabled`, `static`, …; empty for cron.
    pub autostart: String,
    pub file: String,
    /// Account a cron line runs as.
    pub user: String,
}

/// Soonest next run first; jobs without one follow by name.
pub fn list(now: f64) -> Vec<Job> {
    let mut out = units(ServiceScope::System);
    out.extend(units(ServiceScope::User));
    out.extend(cron(now));
    out.sort_by(|a, b| {
        let key = |j: &Job| j.next.unwrap_or(f64::MAX);
        key(a)
            .total_cmp(&key(b))
            .then(b.active.cmp(&a.active))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

fn systemctl(scope: &ServiceScope, args: &[&str]) -> String {
    let mut all = if *scope == ServiceScope::User {
        vec!["--user"]
    } else {
        vec![]
    };
    all.extend(args);
    run::output("systemctl", &all, LIMIT).unwrap_or_default()
}

fn units(scope: ServiceScope) -> Vec<Job> {
    let list = |what| {
        systemctl(
            &scope,
            &[
                what,
                "--type=timer,path,socket",
                "--all",
                "--plain",
                "--no-legend",
                "--no-pager",
            ],
        )
    };
    let texts = [list("list-unit-files"), list("list-units")];
    let names: BTreeSet<&str> = texts
        .iter()
        .flat_map(|t| t.lines())
        .filter_map(|l| l.split_whitespace().next())
        // Templates only run as instances, which are listed by themselves.
        .filter(|n| !n.contains("@."))
        .collect();
    if names.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["show", "--timestamp=unix", PROPERTIES, "--"];
    args.extend(&names);
    let next = next_runs(&systemctl(
        &scope,
        &["list-timers", "--all", "--output=json", "--no-pager"],
    ));
    let shown = systemctl(&scope, &args);
    let mut seen = BTreeSet::new();
    shown
        .split("\n\n")
        .filter_map(|b| parse_unit(b, &scope, &next))
        // An alias shows the unit it stands for a second time.
        .filter(|j| seen.insert(j.name.clone()))
        .collect()
}

/// Next run per timer from `list-timers --output=json`.
fn next_runs(json: &str) -> HashMap<String, f64> {
    json.split('{')
        .filter_map(|o| {
            let unit = o.split_once("\"unit\":\"")?.1.split('"').next()?;
            let at = o.split_once("\"next\":")?.1.split([',', '}']).next()?;
            let us: f64 = at.trim().parse().ok()?;
            (us > 0.0).then(|| (unit.to_string(), us / 1e6))
        })
        .collect()
}

fn parse_unit(block: &str, scope: &ServiceScope, next: &HashMap<String, f64>) -> Option<Job> {
    let all = |key: &'static str| {
        block
            .lines()
            .filter_map(move |l| l.strip_prefix(key)?.strip_prefix('='))
    };
    let get = |key| all(key).next().unwrap_or("").to_string();
    let name = get("Id");
    let kind = match name.rsplit_once('.')?.1 {
        "timer" => Kind::Timer,
        "path" => Kind::Path,
        "socket" => Kind::Socket,
        _ => return None,
    };
    let schedule = match kind {
        Kind::Timer => all("TimersCalendar")
            .chain(all("TimersMonotonic"))
            .filter_map(timer)
            .collect(),
        Kind::Path => all("Paths")
            .map(|p| Schedule::Watches(without_kind(p)))
            .collect(),
        _ => all("Listen")
            .map(|a| Schedule::Listens(without_kind(a)))
            .collect(),
    };
    Some(Job {
        kind,
        scope: scope.clone(),
        runs: get("Triggers"),
        description: get("Description"),
        schedule,
        next: next.get(&name).copied(),
        last: get("LastTriggerUSec")
            .strip_prefix('@')
            .and_then(|t| t.parse().ok()),
        active: get("ActiveState") == "active",
        autostart: get("UnitFileState"),
        file: get("FragmentPath"),
        user: String::new(),
        name,
    })
}

/// `/run/cups/cups.sock (Stream)` without the part in parentheses.
fn without_kind(s: &str) -> String {
    s.rsplit_once(" (").map_or(s, |(a, _)| a).to_string()
}

/// `{ OnCalendar=Mon *-*-* 00:00:00 ; next_elapse=… }`
fn timer(value: &str) -> Option<Schedule> {
    let (key, when) = value
        .trim_start_matches("{ ")
        .split(" ; ")
        .next()?
        .split_once('=')?;
    let when = when.trim().to_string();
    Some(match key {
        "OnCalendar" => calendar(&when),
        "OnBootUSec" | "OnStartupUSec" => Schedule::AfterBoot(when),
        "OnActiveUSec" => Schedule::AfterStart(when),
        _ => Schedule::AfterLastRun(when),
    })
}

fn cron(now: f64) -> Vec<Job> {
    let mut out = Vec::new();
    let mut read = |file: &str| {
        if let Ok(text) = fs::read_to_string(file) {
            out.extend(parse_crontab(&text, file, true, now));
        }
    };
    read("/etc/crontab");
    let mut files: Vec<_> = fs::read_dir("/etc/cron.d")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    for f in files {
        // cron itself skips names with a dot.
        if f.file_name()
            .is_some_and(|n| !n.to_string_lossy().contains('.'))
        {
            read(&f.to_string_lossy());
        }
    }
    if let Ok(text) = run::output("crontab", &["-l"], LIMIT) {
        out.extend(parse_crontab(&text, "crontab -l", false, now));
    }
    if let Ok(text) = fs::read_to_string("/etc/anacrontab") {
        out.extend(parse_anacrontab(&text));
    }
    out
}

/// System files name the account in a sixth field.
fn parse_crontab(text: &str, file: &str, system: bool, now: f64) -> Vec<Job> {
    let named = |s: &str| {
        Some(match s {
            "@yearly" | "@annually" => "0 0 1 1 *",
            "@monthly" => "0 0 1 * *",
            "@weekly" => "0 0 * * 0",
            "@daily" | "@midnight" => "0 0 * * *",
            "@hourly" => "0 * * * *",
            _ => return None,
        })
    };
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let mut rest = line;
            let mut take = || {
                let (word, tail) = rest.split_once(char::is_whitespace)?;
                rest = tail.trim_start();
                Some(word)
            };
            let (schedule, next) = if line.starts_with('@') {
                match take()? {
                    "@reboot" => (Schedule::AtBoot, None),
                    s => {
                        let c = Cron::parse(named(s)?)?;
                        (c.schedule(), c.next(now))
                    }
                }
            } else {
                let fields: Option<Vec<&str>> = (0..5).map(|_| take()).collect();
                let c = Cron::parse(&fields?.join(" "))?;
                (c.schedule(), c.next(now))
            };
            let user = if system {
                take()?.to_string()
            } else {
                String::new()
            };
            Some(cron_job(file, user, rest, schedule, next))
        })
        .collect()
}

/// `1 5 cron.daily run-parts …`: days, delay in minutes, name, command.
fn parse_anacrontab(text: &str) -> Vec<Job> {
    text.lines()
        .filter_map(|l| {
            let (days, rest) = l.trim().split_once(char::is_whitespace)?;
            let schedule = match days {
                "@daily" => Schedule::EveryDays(1),
                "@weekly" => Schedule::EveryDays(7),
                "@monthly" => Schedule::EveryDays(30),
                d => Schedule::EveryDays(d.parse().ok()?),
            };
            let (_, rest) = rest.trim_start().split_once(char::is_whitespace)?;
            let (_, command) = rest.trim_start().split_once(char::is_whitespace)?;
            Some(cron_job(
                "/etc/anacrontab",
                "root".into(),
                command.trim(),
                schedule,
                None,
            ))
        })
        .collect()
}

fn cron_job(file: &str, user: String, command: &str, schedule: Schedule, next: Option<f64>) -> Job {
    Job {
        kind: Kind::Cron,
        scope: if user.is_empty() {
            ServiceScope::User
        } else {
            ServiceScope::System
        },
        name: file.to_string(),
        runs: command.to_string(),
        description: folder_jobs(command),
        schedule: vec![schedule],
        next,
        last: None,
        active: true,
        autostart: String::new(),
        file: file.to_string(),
        user,
    }
}

/// The scripts behind a `run-parts` command, which would otherwise be hidden.
fn folder_jobs(command: &str) -> String {
    let Some(dir) = command
        .split_whitespace()
        .find(|w| w.starts_with("/etc/cron."))
    else {
        return String::new();
    };
    let mut names: Vec<String> = fs::read_dir(dir.trim_end_matches(';'))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.contains('.'))
        .collect();
    names.sort();
    names.join(", ")
}

#[cfg(test)]
#[path = "automation_tests.rs"]
mod tests;
