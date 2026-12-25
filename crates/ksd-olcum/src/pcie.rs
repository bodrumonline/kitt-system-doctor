//! Width and speed of a device's way to the processor.

use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Link {
    /// Gigatransfers per second of one lane.
    pub speed: f32,
    pub lanes: u32,
}

impl Link {
    /// Only for comparing links; encoding overhead is left out.
    fn capacity(self) -> f32 {
        self.speed * self.lanes as f32
    }
}

/// The narrowest link between the device and the processor, now and at best.
/// A card behind a switch of its own shows a full link while its slot does not.
///
/// Idle links slow down to save power, so a slow one is no fault by itself.
pub fn link(device: &Path) -> Option<(Link, Link)> {
    let mut dir = fs::canonicalize(device).ok()?;
    let (mut now, mut best): (Option<Link>, Option<Link>) = (None, None);
    let narrower = |old: Option<Link>, new: Option<Link>| match (old, new) {
        (Some(o), Some(n)) if n.capacity() >= o.capacity() => Some(o),
        (o, None) => o,
        (_, n) => n,
    };
    // Devices sit below their bridges; the root itself has no such files.
    while dir.starts_with("/sys/devices") || cfg!(test) {
        now = narrower(now, one(&dir, "current"));
        best = narrower(best, one(&dir, "max"));
        match dir.parent() {
            Some(p) if p.join("class").exists() => dir = p.to_path_buf(),
            _ => break,
        }
    }
    now.zip(best)
}

fn one(dir: &Path, which: &str) -> Option<Link> {
    let text = |f: &str| fs::read_to_string(dir.join(format!("{which}_link_{f}"))).ok();
    let speed = text("speed")?.split_whitespace().next()?.parse().ok()?;
    let lanes: u32 = text("width")?.trim().parse().ok()?;
    // 255 lanes: the firmware does not know.
    (lanes > 0 && lanes <= 32).then_some(Link { speed, lanes })
}

#[cfg(test)]
#[path = "pcie_tests.rs"]
mod tests;
