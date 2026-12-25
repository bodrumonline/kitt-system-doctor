//! Lets an idle card fall asleep while it is being watched.
//!
//! Load, temperature, power and clock reads restart the card's autosuspend
//! timer, so polling them every second would keep it awake (tens of watts)
//! for as long as the program is open.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// Idle time before resting, so gaps in a bursty load stay visible.
const SETTLE: Duration = Duration::from_secs(3);
/// Slack on top of the kernel's own delay, which is checked lazily.
const MARGIN: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Rest {
    idle_since: Option<Instant>,
    until: Option<Instant>,
}

impl Rest {
    pub(super) fn is_resting(&self, now: Instant) -> bool {
        self.until.is_some_and(|t| now < t)
    }

    /// Note the outcome of a sensor read. `autosuspend` is `None` when the
    /// card cannot sleep now anyway, so reading it costs nothing.
    pub(super) fn after_read(&mut self, now: Instant, idle: bool, autosuspend: Option<Duration>) {
        self.until = None;
        let Some(delay) = autosuspend.filter(|_| idle) else {
            self.idle_since = None;
            return;
        };
        let since = *self.idle_since.get_or_insert(now);
        if now.duration_since(since) >= SETTLE {
            self.until = Some(now + delay + MARGIN);
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The kernel's autosuspend delay, or `None` while the card is pinned awake:
/// power management off, a display attached, or work in progress.
pub(super) fn autosuspend(device: &Path) -> Option<Duration> {
    let power = |f: &str| fs::read_to_string(device.join("power").join(f)).ok();
    if power("control")?.trim() != "auto" {
        return None;
    }
    if power("runtime_usage").is_some_and(|s| s.trim() != "0") {
        return None;
    }
    let ms: u64 = power("autosuspend_delay_ms")?.trim().parse().ok()?;
    Some(Duration::from_millis(ms))
}

/// The same without asking who uses the card: while NVML is open that is this
/// program itself. Drivers that manage sleep on their own name no delay.
pub(super) fn may_sleep(device: &Path) -> Option<Duration> {
    let power = |f: &str| fs::read_to_string(device.join("power").join(f)).ok();
    if power("control")?.trim() != "auto" {
        return None;
    }
    let ms = power("autosuspend_delay_ms").and_then(|s| s.trim().parse().ok());
    Some(Duration::from_millis(ms.unwrap_or(5000)))
}

#[cfg(test)]
#[path = "rest_tests.rs"]
mod tests;
