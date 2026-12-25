//! Memory headroom, swap traffic and out-of-memory kills.

use std::fs;

use crate::reading::Why;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    pub total: u64,
    /// What programs can still get without swapping.
    pub available: u64,
    pub swap_total: u64,
    pub swap_free: u64,
    /// Bytes moved from and to swap since boot.
    pub swapped_in: u64,
    pub swapped_out: u64,
    /// Processes the kernel ended for lack of memory since boot.
    pub oom_kills: u64,
}

impl Memory {
    pub fn swap_used(&self) -> u64 {
        self.swap_total.saturating_sub(self.swap_free)
    }
}

pub fn read() -> Result<Memory, Why> {
    let text = |p| fs::read_to_string(p).map_err(|e| Why::from(&e));
    parse(&text("/proc/meminfo")?, &text("/proc/vmstat")?, page_size()).ok_or(Why::ReadFailed)
}

fn page_size() -> u64 {
    // SAFETY: sysconf takes no pointers and has no preconditions.
    unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64
}

fn parse(meminfo: &str, vmstat: &str, page: u64) -> Option<Memory> {
    let kib = |key: &str| -> Option<u64> {
        let line = meminfo
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
        Some(line.split_whitespace().next()?.parse::<u64>().ok()? * 1024)
    };
    let count = |key: &str| -> Option<u64> {
        let line = vmstat
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(' '))?;
        line.trim().parse().ok()
    };
    Some(Memory {
        total: kib("MemTotal")?,
        available: kib("MemAvailable")?,
        swap_total: kib("SwapTotal")?,
        swap_free: kib("SwapFree")?,
        swapped_in: count("pswpin")? * page,
        swapped_out: count("pswpout")? * page,
        oom_kills: count("oom_kill")?,
    })
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
