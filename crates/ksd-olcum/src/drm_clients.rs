//! Finds which processes hold GPU handles without reading every file
//! descriptor of every process on each sample.
//!
//! Known handles are read every time. New processes are scanned at once, and
//! the rest in rotation, so a handle opened late appears within `ROTATION`
//! samples.

use std::collections::{HashMap, HashSet};
use std::fs;

const ROTATION: u64 = 5;

#[derive(Default)]
pub struct DrmClients {
    handles: HashMap<u32, Vec<String>>,
    seen: HashSet<u32>,
    turn: u64,
}

impl DrmClients {
    /// `(pid, fdinfo text)` for every GPU handle of the given processes.
    pub fn read(&mut self, pids: &[u32]) -> Vec<(u32, String)> {
        self.turn += 1;
        for &pid in pids {
            let due = (pid as u64 + self.turn).is_multiple_of(ROTATION);
            if due || !self.seen.contains(&pid) {
                match gpu_handles(pid) {
                    h if h.is_empty() => self.handles.remove(&pid),
                    h => self.handles.insert(pid, h),
                };
            }
        }
        self.seen = pids.iter().copied().collect();
        self.handles.retain(|pid, _| self.seen.contains(pid));
        self.handles
            .iter()
            .flat_map(|(pid, fds)| fds.iter().map(move |fd| (*pid, fd)))
            .filter_map(|(pid, fd)| {
                let text = fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")).ok()?;
                Some((pid, text))
            })
            .collect()
    }
}

fn gpu_handles(pid: u32) -> Vec<String> {
    let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
        return Vec::new();
    };
    fds.flatten()
        .filter(|fd| fs::read_link(fd.path()).is_ok_and(|t| t.starts_with("/dev/dri/")))
        .map(|fd| fd.file_name().to_string_lossy().into_owned())
        .collect()
}

/// How long an engine worked for a client. Most drivers count nanoseconds,
/// Intel's `xe` cycles together with the cycles that passed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Engine {
    pub busy: u64,
    pub passed: Option<u64>,
}

impl Engine {
    /// Adds another client of the same engine; the time passes for all alike.
    pub fn add(&mut self, other: Engine) {
        self.busy += other.busy;
        self.passed = self.passed.max(other.passed);
    }

    /// Share of the time since `before`, 0..1 for one client.
    pub fn share(self, before: Engine, secs: f64) -> Option<f64> {
        let busy = self.busy.saturating_sub(before.busy) as f64;
        let of = match (self.passed, before.passed) {
            (Some(now), Some(old)) => now.saturating_sub(old) as f64,
            (None, None) => secs * 1e9,
            _ => 0.0,
        };
        (of > 0.0).then(|| busy / of)
    }
}

/// The engine counters of one `fdinfo` text, by the driver's engine name.
pub fn engines(text: &str) -> HashMap<String, Engine> {
    let mut out: HashMap<String, Engine> = HashMap::new();
    for l in text.lines() {
        let Some((key, value)) = l.split_once(':') else {
            continue;
        };
        let number = |s: &str| s.trim().parse::<u64>().ok();
        if let Some(name) = key.strip_prefix("drm-engine-") {
            if let Some(ns) = value.trim().strip_suffix(" ns").and_then(number) {
                out.entry(name.into()).or_default().busy += ns;
            }
        } else if let Some(name) = key.strip_prefix("drm-cycles-") {
            if let Some(n) = number(value) {
                out.entry(name.into()).or_default().busy += n;
            }
        } else if let Some(name) = key.strip_prefix("drm-total-cycles-") {
            out.entry(name.into()).or_default().passed = number(value);
        }
    }
    out
}

#[cfg(test)]
#[path = "drm_clients_tests.rs"]
mod tests;
