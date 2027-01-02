//! What names of the kernel stood for which device in one start: `card1`,
//! `nvme0`. Both are given out anew each time. Also which graphics card was
//! given a picture to show.

use std::collections::{BTreeMap, BTreeSet};

use super::line;

/// Addresses, for one start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nodes {
    /// By the number in `/dev/dri/cardN`.
    pub cards: BTreeMap<u32, String>,
    /// By the name of the controller, `nvme0`.
    pub disks: BTreeMap<String, String>,
    /// Controllers that took up their work.
    pub ready: BTreeSet<String>,
    /// Cards whose picture the kernel showed on a screen.
    pub shown: BTreeSet<String>,
    /// Cards that found no screen and never showed a picture later.
    pub dark: BTreeSet<String>,
}

enum News<'a> {
    Card(u32, &'a str),
    Disk(&'a str, &'a str),
    Ready(&'a str),
    Shown(&'a str),
    Dark(&'a str),
}

fn read(m: &str) -> Option<News<'_>> {
    if let Some(rest) = m.strip_prefix("nvme ") {
        let (disk, rest) = rest.split_once(": ")?;
        if let Some(bdf) = rest.strip_prefix("pci function ") {
            return Some(News::Disk(disk, line::bdf(bdf)?));
        }
        return rest.ends_with("/poll queues").then_some(News::Ready(disk));
    }
    // `[drm] Initialized i915 1.6.0 for 0000:00:02.0 on minor 0`
    if let Some((_, rest)) = m.split_once("Initialized ") {
        let (device, minor) = rest.split_once(" for ")?.1.split_once(" on minor ")?;
        let card = News::Card(minor.trim().parse().ok()?, line::bdf(device)?);
        return Some(card);
    }
    let bdf = line::bdf(m)?;
    if m.ends_with(" frame buffer device") {
        return Some(News::Shown(bdf));
    }
    if m.contains("Cannot find any crtc or sizes") {
        return Some(News::Dark(bdf));
    }
    // `[drm] Check your /sys/class/drm/card2/device/devcoredump/data`
    let (_, rest) = m.split_once("/sys/class/drm/card")?;
    Some(News::Card(rest.split('/').next()?.parse().ok()?, bdf))
}

pub fn needed(m: &str) -> bool {
    read(m).is_some()
}

impl Nodes {
    /// Takes in one message of the kernel, in the order of the log.
    pub fn learn(&mut self, m: &str) {
        match read(m) {
            Some(News::Card(n, bdf)) => {
                self.cards.insert(n, bdf.to_string());
            }
            Some(News::Disk(disk, bdf)) => {
                self.disks.insert(disk.to_string(), bdf.to_string());
            }
            Some(News::Ready(disk)) => {
                self.ready.insert(disk.to_string());
            }
            Some(News::Shown(bdf)) => {
                self.dark.remove(bdf);
                self.shown.insert(bdf.to_string());
            }
            Some(News::Dark(bdf)) if !self.shown.contains(bdf) => {
                self.dark.insert(bdf.to_string());
            }
            _ => {}
        }
    }

    /// The card a text names as `/dev/dri/cardN`.
    pub fn card_in(&self, m: &str) -> Option<&str> {
        Some(self.cards.get(&card(m)?)?.as_str())
    }

    pub fn is_empty(&self) -> bool {
        *self == Nodes::default()
    }
}

/// The number in `/dev/dri/cardN`.
pub fn card(m: &str) -> Option<u32> {
    let (_, rest) = m.split_once("/dev/dri/card")?;
    let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

#[cfg(test)]
#[path = "nodes_tests.rs"]
mod tests;
