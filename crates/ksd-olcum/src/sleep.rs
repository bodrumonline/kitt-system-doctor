//! Notices that the computer slept.
//!
//! `Instant` stands still while it sleeps. That is right for rates, but the
//! samples before and after would look like neighbours, and what was found
//! before would look fresh.

use std::time::Duration;

/// Suspending itself lets the two clocks drift by some milliseconds.
const SHORTEST: Duration = Duration::from_secs(2);

pub struct Sleep {
    asleep: Duration,
}

impl Default for Sleep {
    fn default() -> Self {
        Self { asleep: total() }
    }
}

impl Sleep {
    /// Whether the computer slept since the last call.
    pub fn noticed(&mut self) -> bool {
        self.compare(total())
    }

    fn compare(&mut self, now: Duration) -> bool {
        let slept = now.saturating_sub(self.asleep) >= SHORTEST;
        self.asleep = now;
        slept
    }
}

/// Seconds since the start of the kernel without the time asleep, as the
/// records of the kernel count them.
pub fn up() -> f64 {
    clock(libc::CLOCK_MONOTONIC).as_secs_f64()
}

/// Time spent asleep since the start: only one of the clocks counts it.
fn total() -> Duration {
    clock(libc::CLOCK_BOOTTIME).saturating_sub(clock(libc::CLOCK_MONOTONIC))
}

fn clock(id: libc::clockid_t) -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is a valid timespec for the call to fill in; on failure it
    // stays zero.
    unsafe { libc::clock_gettime(id, &mut t) };
    Duration::new(t.tv_sec.max(0) as u64, t.tv_nsec as u32)
}

#[cfg(test)]
#[path = "sleep_tests.rs"]
mod tests;
