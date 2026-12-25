//! Pressure stall information: how long work waited for CPU, memory or I/O.

use std::fs;

use crate::reading::Why;

/// Time in microseconds since boot during which some, or all, tasks waited.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stall {
    pub some_us: u64,
    pub full_us: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressure {
    pub cpu: Stall,
    pub memory: Stall,
    pub io: Stall,
}

/// Share of the time between two readings, 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Share {
    pub some: f64,
    pub full: f64,
}

impl Stall {
    pub fn since(self, before: Stall, secs: f64) -> Share {
        let share = |now: u64, old: u64| (now.saturating_sub(old) as f64 / 1e6 / secs).min(1.0);
        Share {
            some: share(self.some_us, before.some_us),
            full: share(self.full_us, before.full_us),
        }
    }
}

pub fn read() -> Result<Pressure, Why> {
    let stall = |what: &str| {
        let text =
            fs::read_to_string(format!("/proc/pressure/{what}")).map_err(|e| Why::from(&e))?;
        parse(&text).ok_or(Why::ReadFailed)
    };
    Ok(Pressure {
        cpu: stall("cpu")?,
        memory: stall("memory")?,
        io: stall("io")?,
    })
}

fn parse(text: &str) -> Option<Stall> {
    let total = |kind: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(kind))?;
        line.rsplit_once("total=")?.1.trim().parse().ok()
    };
    Some(Stall {
        some_us: total("some")?,
        // Old kernels have no "full" line for the CPU.
        full_us: total("full").unwrap_or(0),
    })
}

#[cfg(test)]
#[path = "pressure_tests.rs"]
mod tests;
