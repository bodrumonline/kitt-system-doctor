//! Everything a change of one unit depends on, read in one go so that nothing
//! changes in between.

use std::collections::BTreeSet;
use std::time::Duration;

use crate::reading::Why;
use crate::run;
use crate::services::ServiceScope;

const LIMIT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitState {
    /// `loaded`, `not-found`, `masked`
    pub load: String,
    /// `active`, `inactive`, `failed`
    pub active: String,
    pub sub: String,
    /// `enabled`, `disabled`, `static`, …
    pub file: String,
    pub path: String,
    /// Files that add to `path`.
    pub drop_ins: Vec<String>,
    /// New for every start of the unit.
    pub invocation: String,
    /// As systemd takes it back; `[not set]` and `infinity` mean none.
    pub cpu_weight: Option<u64>,
    /// Microseconds of one core per second.
    pub cpu_quota: Option<u64>,
    pub memory_high: Option<u64>,
    pub memory: Option<u64>,
    pub may_start: bool,
    pub may_stop: bool,
    /// A cgroup of its own that takes limits.
    pub controls: String,
    pub needed_by: Vec<String>,
    pub triggered_by: Vec<String>,
    /// The number of a start or stop that is still to be done.
    pub job: String,
}

impl UnitState {
    /// Whether the unit runs. One that systemd starts over and over does not.
    pub fn runs(&self) -> bool {
        matches!(self.active.as_str(), "active" | "reloading" | "refreshing")
            || self.active == "activating" && !self.sub.starts_with("auto-restart")
    }

    /// Whether `cgroup`, a path as in `/proc/<pid>/cgroup`, is of this unit. A
    /// container can hold a unit of the same name.
    pub fn holds(&self, cgroup: &str) -> bool {
        !self.controls.is_empty()
            && (cgroup.strip_prefix(&self.controls))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

pub fn read(name: &str, scope: &ServiceScope) -> Result<UnitState, Why> {
    let mut args = vec![
        "show",
        "--property=LoadState,ActiveState,SubState,UnitFileState,FragmentPath,InvocationID,CPUWeight,CPUQuotaPerSecUSec,MemoryHigh,MemoryCurrent,CanStart,CanStop,RefuseManualStart,RefuseManualStop,ControlGroup,RequiredBy,BoundBy,ConsistsOf,TriggeredBy,DropInPaths,Job",
        "--",
        name,
    ];
    if *scope == ServiceScope::User {
        args.insert(0, "--user");
    }
    run::output("systemctl", &args, LIMIT).map(|t| parse(&t))
}

fn parse(text: &str) -> UnitState {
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
    UnitState {
        load: get("LoadState").into(),
        active: get("ActiveState").into(),
        sub: get("SubState").into(),
        file: get("UnitFileState").into(),
        path: get("FragmentPath").into(),
        invocation: get("InvocationID").into(),
        cpu_weight: get("CPUWeight").parse().ok(),
        cpu_quota: micros(get("CPUQuotaPerSecUSec")),
        memory_high: get("MemoryHigh").parse().ok(),
        memory: get("MemoryCurrent").parse().ok(),
        may_start: get("CanStart") != "no" && get("RefuseManualStart") != "yes",
        may_stop: get("CanStop") != "no" && get("RefuseManualStop") != "yes",
        controls: get("ControlGroup").into(),
        needed_by: list(&["RequiredBy", "BoundBy", "ConsistsOf"]),
        triggered_by: list(&["TriggeredBy"]),
        drop_ins: list(&["DropInPaths"]),
        job: Some(get("Job")).filter(|j| *j != "0").unwrap_or("").into(),
    }
}

/// What systemd stops along with `names`, as far as it runs now: units that
/// need one of them, and those that need these in turn.
pub fn stopped_along(names: &[String], scope: &ServiceScope) -> Result<Vec<String>, Why> {
    let keys = ["RequiredBy", "BoundBy", "ConsistsOf", "PropagatesStopTo"];
    let all = follow(names, &mut |some| show(some, scope, &keys), &keys)?;
    let own = |n: &String| names.contains(n);
    let on = all.into_iter().filter(|u| u.on && !own(&u.name));
    Ok(on.map(|u| u.name).collect())
}

/// What systemd stops to start `name`: units that exclude it or one of those
/// it brings along, and what needs them.
pub fn stopped_for(name: &str, scope: &ServiceScope) -> Result<Vec<String>, Why> {
    let along = ["Requires", "BindsTo", "Wants"];
    let mut keys = along.to_vec();
    keys.extend(["Conflicts", "ConflictedBy"]);
    let all = follow(
        &[name.to_string()],
        &mut |some| show(some, scope, &keys),
        &along,
    )?;
    let against: BTreeSet<String> = (all.iter())
        .flat_map(|u| u.of(&["Conflicts", "ConflictedBy"]))
        .collect();
    let against: Vec<String> = against.into_iter().collect();
    let on = show(&against, scope, &[])?.into_iter().filter(|u| u.on);
    let on: Vec<String> = on.map(|u| u.name).collect();
    let mut out = stopped_along(&on, scope)?;
    out.extend(on);
    out.sort();
    out.dedup();
    Ok(out)
}

struct Near {
    name: String,
    on: bool,
    lists: Vec<(String, Vec<String>)>,
}

impl Near {
    fn of(&self, keys: &[&str]) -> Vec<String> {
        (self.lists.iter())
            .filter(|(k, _)| keys.contains(&k.as_str()))
            .flat_map(|(_, v)| v.clone())
            .collect()
    }
}

type Ask<'a> = dyn FnMut(&[String]) -> Result<Vec<Near>, Why> + 'a;

/// `from` and everything reached from there through `keys`.
fn follow(from: &[String], ask: &mut Ask, keys: &[&str]) -> Result<Vec<Near>, Why> {
    let mut known: BTreeSet<String> = from.iter().cloned().collect();
    let mut next: Vec<String> = known.iter().cloned().collect();
    let mut all = Vec::new();
    while !next.is_empty() {
        let found = ask(&next)?;
        let near = found.iter().flat_map(|u| u.of(keys));
        next = near.filter(|n| known.insert(n.clone())).collect();
        all.extend(found);
    }
    Ok(all)
}

fn show(names: &[String], scope: &ServiceScope, keys: &[&str]) -> Result<Vec<Near>, Why> {
    if names.is_empty() {
        return Ok(vec![]);
    }
    let wanted = format!("--property=Id,ActiveState,{}", keys.join(","));
    let mut args = vec!["show", wanted.trim_end_matches(','), "--"];
    if *scope == ServiceScope::User {
        args.insert(0, "--user");
    }
    args.extend(names.iter().map(String::as_str));
    run::output("systemctl", &args, LIMIT).map(|t| t.split("\n\n").filter_map(near).collect())
}

fn near(block: &str) -> Option<Near> {
    let mut out = Near {
        name: String::new(),
        on: false,
        lists: vec![],
    };
    for (k, v) in block.lines().filter_map(|l| l.split_once('=')) {
        match k {
            "Id" => out.name = v.into(),
            "ActiveState" => out.on = !matches!(v, "inactive" | "failed"),
            _ => out
                .lists
                .push((k.into(), v.split_whitespace().map(str::to_string).collect())),
        }
    }
    (!out.name.is_empty()).then_some(out)
}

/// `1.500s`, `500ms`, `1min 30s`; exact to the microsecond.
fn micros(s: &str) -> Option<u64> {
    let mut sum = 0.0;
    for part in s.split_whitespace() {
        let at = part.find(|c: char| c.is_ascii_alphabetic())?;
        let factor = match &part[at..] {
            "us" => 1.0,
            "ms" => 1e3,
            "s" => 1e6,
            "min" => 60e6,
            _ => return None,
        };
        sum += part[..at].parse::<f64>().ok()? * factor;
    }
    (sum > 0.0).then_some(sum.round() as u64)
}

#[cfg(test)]
#[path = "unit_state_tests.rs"]
mod tests;
