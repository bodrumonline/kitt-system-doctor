//! Services and application scopes with what they hold and did.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::cgroup;
use crate::run;

const ROOT: &str = "/sys/fs/cgroup";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    /// Cgroup path, e.g. `/system.slice/ssh.service`.
    pub path: String,
    pub name: String,
    /// Memory that cannot be given back without ending or swapping it. The
    /// file cache is not included: the kernel drops it when needed.
    pub memory: Option<u64>,
    pub swap: Option<u64>,
    pub cpu_us: Option<u64>,
    /// Everything charged to the unit, with file cache; what a limit counts.
    pub charged: Option<u64>,
    /// Lowest memory limit set for the unit itself, in bytes.
    pub limit: Option<u64>,
    /// How often the kernel had to hold the unit back at its limit.
    pub limit_hits: Option<u64>,
    /// Processes the kernel ended here for lack of memory.
    pub oom_kills: Option<u64>,
    pub pids: Vec<u32>,
    /// It has processes this program cannot see, because it runs in a sandbox
    /// or container of its own.
    pub hidden: bool,
}

impl Unit {
    pub fn is_user(&self) -> bool {
        self.path.starts_with("/user.slice/")
    }

    pub fn is_service(&self) -> bool {
        self.name.ends_with(".service")
    }

    /// Program the desktop started as this scope, taken from its name.
    pub fn launched_pid(&self) -> Option<u32> {
        let body = self.name.strip_prefix("app-")?.strip_suffix(".scope")?;
        body.rsplit_once('-')?.1.parse().ok()
    }

    pub fn app_id(&self) -> Option<String> {
        cgroup::app_id_from_path(&self.path)
    }
}

pub fn scan() -> Vec<Unit> {
    let mut out = Vec::new();
    walk(Path::new(ROOT), &mut out);
    out
}

fn walk(dir: &Path, out: &mut Vec<Unit>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let holds_a_session = name.starts_with("user@");
        if (name.ends_with(".service") || name.ends_with(".scope")) && !holds_a_session {
            out.push(read(&path, name));
        } else {
            walk(&path, out);
        }
    }
}

fn read(dir: &Path, name: String) -> Unit {
    let text = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    let stat = text("memory.stat");
    let memory = field(&stat, "anon").map(|anon| anon + field(&stat, "shmem").unwrap_or(0));
    let events = text("memory.events");
    let bound = |f: &str| text(f).trim().parse::<u64>().ok();
    let mut pids = Vec::new();
    collect_pids(dir, &mut pids);
    let hidden = drop_unseen(&mut pids);
    Unit {
        path: dir.to_string_lossy()[ROOT.len()..].to_string(),
        name,
        memory,
        swap: text("memory.swap.current").trim().parse().ok(),
        cpu_us: field(&text("cpu.stat"), "usage_usec"),
        charged: text("memory.current").trim().parse().ok(),
        // "max" means no limit and does not parse.
        limit: bound("memory.high")
            .into_iter()
            .chain(bound("memory.max"))
            .min(),
        limit_hits: field(&events, "high")
            .zip(field(&events, "max"))
            .map(|(h, m)| h + m),
        oom_kills: field(&events, "oom_kill"),
        pids,
        hidden,
    }
}

/// The kernel writes 0 for a process outside the reader's PID namespace.
fn drop_unseen(pids: &mut Vec<u32>) -> bool {
    let all = pids.len();
    pids.retain(|p| *p != 0);
    pids.len() < all
}

fn collect_pids(dir: &Path, out: &mut Vec<u32>) {
    let own = fs::read_to_string(dir.join("cgroup.procs")).unwrap_or_default();
    out.extend(own.lines().filter_map(|l| l.parse::<u32>().ok()));
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            collect_pids(&e.path(), out);
        }
    }
}

fn field(text: &str, key: &str) -> Option<u64> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(' ')?.trim().parse().ok())
}

/// What systemd knows about a unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub description: String,
    /// Timers and other units that start it.
    pub triggered_by: Vec<String>,
    /// Starts with the system or the login session.
    pub enabled: bool,
    /// Time since boot in microseconds at which it became active.
    pub active_since_us: Option<u64>,
}

pub fn details(units: &[&Unit]) -> HashMap<String, Details> {
    let mut out = HashMap::new();
    for user in [false, true] {
        let names: Vec<&str> = units
            .iter()
            .filter(|u| u.is_user() == user)
            .map(|u| u.name.as_str())
            .collect();
        if names.is_empty() {
            continue;
        }
        let mut args = vec![
            "show",
            "--property=Id,Description,TriggeredBy,UnitFileState,ActiveEnterTimestampMonotonic,ExecMainStartTimestampMonotonic",
        ];
        if user {
            args.insert(0, "--user");
        }
        args.push("--");
        args.extend(&names);
        if let Ok(text) = run::output("systemctl", &args, Duration::from_secs(5)) {
            out.extend(parse_details(&text));
        }
    }
    out
}

fn parse_details(text: &str) -> Vec<(String, Details)> {
    text.split("\n\n")
        .filter_map(|block| {
            let get = |key: &str| {
                block
                    .lines()
                    .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                    .unwrap_or("")
            };
            let id = get("Id");
            let time = |key| get(key).parse::<u64>().ok().filter(|t| *t > 0);
            (!id.is_empty()).then(|| {
                let d = Details {
                    description: get("Description").to_string(),
                    triggered_by: get("TriggeredBy")
                        .split_whitespace()
                        .map(str::to_string)
                        .collect(),
                    enabled: get("UnitFileState") == "enabled",
                    // A running one-shot job (a backup) never becomes active.
                    active_since_us: time("ActiveEnterTimestampMonotonic")
                        .or(time("ExecMainStartTimestampMonotonic")),
                };
                (id.to_string(), d)
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;
