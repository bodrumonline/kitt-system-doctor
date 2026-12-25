//! Processor time by core and by thread.

use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use crate::reading::Why;

/// `(busy, total)` clock ticks since boot, per core.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cores(Vec<(u64, u64)>);

pub fn read() -> Result<Cores, Why> {
    fs::read_to_string("/proc/stat")
        .map(|s| parse(&s))
        .map_err(|e| Why::from(&e))
}

impl Cores {
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Load of every core since `before`, 0..100.
    pub fn since(&self, before: &Cores) -> Vec<f32> {
        self.0
            .iter()
            .zip(&before.0)
            .map(|(now, old)| {
                let total = now.1.saturating_sub(old.1).max(1);
                now.0.saturating_sub(old.0) as f32 / total as f32 * 100.0
            })
            .collect()
    }
}

fn parse(stat: &str) -> Cores {
    let per_core = stat
        .lines()
        .filter(|l| l.starts_with("cpu") && !l.starts_with("cpu "))
        .map(|l| {
            let t: Vec<u64> = l
                .split_whitespace()
                .skip(1)
                .filter_map(|v| v.parse().ok())
                .collect();
            // user nice system idle iowait irq softirq steal; guest time is
            // already part of user.
            let total: u64 = t.iter().take(8).sum();
            let idle: u64 = t.iter().skip(3).take(2).sum();
            (total - idle, total)
        })
        .collect();
    Cores(per_core)
}

/// Load of the busiest thread of a process in percent of one core. Watches
/// for `time`.
pub fn busiest_thread(pid: u32, time: Duration) -> Option<f32> {
    let mut before = threads(pid)?;
    // While threads come and go, one listing can skip another thread.
    before.extend(threads(pid)?);
    let started = Instant::now();
    thread::sleep(time);
    let mut after = threads(pid)?;
    after.extend(threads(pid)?);
    // SAFETY: sysconf takes no pointers and has no preconditions.
    let per_sec = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let secs = started.elapsed().as_secs_f64();
    after
        .iter()
        .filter_map(|(tid, ticks)| {
            let old = before.iter().find(|(t, _)| t == tid)?.1;
            Some((ticks.saturating_sub(old) as f64 / per_sec / secs * 100.0) as f32)
        })
        .max_by(f32::total_cmp)
}

fn threads(pid: u32) -> Option<Vec<(u32, u64)>> {
    let tasks = fs::read_dir(format!("/proc/{pid}/task")).ok()?;
    Some(
        tasks
            .flatten()
            .filter_map(|t| {
                let stat = fs::read_to_string(t.path().join("stat")).ok()?;
                let f: Vec<&str> = stat
                    .get(stat.rfind(')')? + 1..)?
                    .split_whitespace()
                    .collect();
                let ticks = f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?;
                Some((t.file_name().to_str()?.parse().ok()?, ticks))
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "cpu_tests.rs"]
mod tests;
