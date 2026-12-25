//! What stands behind one unit: its neighbours, its limits and its records.
//! Asked for one unit at a time, when the user opens it.

use std::time::Duration;

use crate::reading::Why;
use crate::run;
use crate::services::ServiceScope;

const LIMIT: Duration = Duration::from_secs(5);
const PROPERTIES: &str = "--property=Requires,BindsTo,Wants,RequiredBy,BoundBy,ConsistsOf,WantedBy,TriggeredBy,Triggers,CPUQuotaPerSecUSec,MemoryHigh,MemoryMax,RefuseManualStart,RefuseManualStop,CanStart,CanStop,Restart";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// Must run for this unit to run.
    pub needs: Vec<String>,
    /// Started along with it, but it runs without them.
    pub wants: Vec<String>,
    /// Stop when this unit is stopped.
    pub needed_by: Vec<String>,
    pub wanted_by: Vec<String>,
    /// Timers, paths and sockets that start it.
    pub triggered_by: Vec<String>,
    pub triggers: Vec<String>,
    /// Percent of one core.
    pub cpu_quota_pct: Option<f64>,
    pub memory_high: Option<u64>,
    pub memory_max: Option<u64>,
    pub may_start: bool,
    pub may_stop: bool,
    /// systemd starts it again when it ends by itself.
    pub restarts: bool,
}

fn command(scope: &ServiceScope, program: &str, args: &[&str]) -> Result<String, Why> {
    let mut all = if *scope == ServiceScope::User {
        vec!["--user"]
    } else {
        vec![]
    };
    all.extend(args);
    run::output(program, &all, LIMIT)
}

pub fn read(name: &str, scope: &ServiceScope) -> Result<Detail, Why> {
    command(scope, "systemctl", &["show", PROPERTIES, "--", name]).map(|t| parse(&t))
}

fn parse(text: &str) -> Detail {
    let get = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or("")
            .trim()
    };
    let list = |keys: &[&str]| -> Vec<String> {
        keys.iter()
            .flat_map(|k| get(k).split_whitespace())
            .map(str::to_string)
            .collect()
    };
    Detail {
        needs: list(&["Requires", "BindsTo"]),
        wants: list(&["Wants"]),
        needed_by: list(&["RequiredBy", "BoundBy", "ConsistsOf"]),
        wanted_by: list(&["WantedBy"]),
        triggered_by: list(&["TriggeredBy"]),
        triggers: list(&["Triggers"]),
        cpu_quota_pct: span_secs(get("CPUQuotaPerSecUSec")).map(|s| s * 100.0),
        // "infinity" means no limit and does not parse.
        memory_high: get("MemoryHigh").parse().ok(),
        memory_max: get("MemoryMax").parse().ok(),
        may_start: get("CanStart") != "no" && get("RefuseManualStart") != "yes",
        may_stop: get("CanStop") != "no" && get("RefuseManualStop") != "yes",
        restarts: !matches!(get("Restart"), "" | "no"),
    }
}

/// `1.500s`, `500ms`, `1min 30s`
fn span_secs(s: &str) -> Option<f64> {
    s.split_whitespace()
        .map(|p| {
            let at = p.find(|c: char| c.is_ascii_alphabetic())?;
            let factor = match &p[at..] {
                "us" => 1e-6,
                "ms" => 1e-3,
                "s" => 1.0,
                "min" => 60.0,
                "h" => 3600.0,
                _ => return None,
            };
            Some(p[..at].parse::<f64>().ok()? * factor)
        })
        .sum::<Option<f64>>()
        .filter(|v| *v > 0.0)
}

/// Those of `names` that are running now.
pub fn active(names: &[String], scope: &ServiceScope) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let mut args = vec!["show", "--property=Id,ActiveState", "--"];
    args.extend(names.iter().map(String::as_str));
    let text = command(scope, "systemctl", &args).unwrap_or_default();
    text.split("\n\n")
        .filter(|b| b.lines().any(|l| l == "ActiveState=active"))
        .filter_map(|b| {
            b.lines()
                .find_map(|l| l.strip_prefix("Id="))
                .map(str::to_string)
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub at: f64,
    pub text: String,
}

/// Warnings and errors of the last seven days, newest first.
pub fn errors(name: &str, scope: &ServiceScope) -> Result<Vec<Record>, Why> {
    let text = command(
        scope,
        "journalctl",
        &[
            "--unit",
            name,
            "--priority=warning",
            "--since=-7d",
            "--lines=40",
            "--reverse",
            "--quiet",
            "--no-pager",
            "-o",
            "short-unix",
        ],
    )?;
    Ok(text.lines().filter_map(record).collect())
}

/// Warnings and errors of the kernel in the last seven days, newest first.
pub fn kernel_log() -> Result<Vec<Record>, Why> {
    let args = [
        "--dmesg",
        "--boot=all",
        "--priority=warning",
        "--since=-7d",
        "--lines=60",
        "--reverse",
        "--quiet",
        "--no-pager",
        "-o",
        "short-unix",
    ];
    Ok(run::output("journalctl", &args, LIMIT)?
        .lines()
        .filter_map(record)
        .collect())
}

fn record(line: &str) -> Option<Record> {
    let (at, rest) = line.split_once(' ')?;
    let (_host, text) = rest.split_once(' ')?;
    Some(Record {
        at: at.parse().ok()?,
        text: text.to_string(),
    })
}

#[cfg(test)]
#[path = "service_detail_tests.rs"]
mod tests;
