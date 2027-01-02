//! Messages drivers write as a warning that may mean nothing at all. The words
//! alone do not tell, so `line` stays silent about them; `harm` weighs them by
//! what the same start wrote before and after.

use super::line::{Line, after};
use super::{Class, Level, Step, usb};

const HID: [&str; 9] = [
    "unknown main item tag",
    "unknown global tag",
    "unknown local item tag",
    "unexpected long global item",
    "unbalanced collection",
    "unbalanced delimiter",
    "item fetching failed",
    "parsing failed",
    "parse failed",
];

const USB: [&str; 14] = [
    "device descriptor read",
    "device not accepting address",
    "Device not responding to setup address",
    "unable to enumerate",
    "unable to read config index",
    "can't read configurations",
    "string descriptor 0 read error",
    "can't set config",
    "attempt power cycle",
    "insufficient available bus power",
    "over-current",
    "Cannot enable",
    "cannot reset",
    "unable to get BOS descriptor",
];

const NVME: [&str; 4] = [
    "missing or invalid SUBNQN",
    "bad crto",
    "No UUID available providing old NGUID",
    "Ignoring bogus Namespace Identifiers",
];

/// Bus, maker, model and number of an input device: `0003:1234:ABCD.0003`.
fn hid(word: &str) -> bool {
    let parts: Vec<&str> = word.split([':', '.']).collect();
    parts.len() == 4
        && word.matches('.').count() == 1
        && parts
            .iter()
            .all(|p| p.len() == 4 && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Driver, device and the rest of `hid-generic 0003:1234:ABCD.0003: …`; older
/// kernels write `hid-generic: probe of 0003:1234:ABCD.0003 failed …`.
fn input(m: &str) -> Option<(&str, &str, &str)> {
    let (driver, rest) = m.split_once(' ')?;
    let word = rest.split([' ', ')']).next()?.trim_end_matches(':');
    if hid(word) {
        return Some((driver, word, rest));
    }
    let word = m.split_once(": probe of ")?.1.split(' ').next()?;
    hid(word).then_some((driver.trim_end_matches(':'), word, rest))
}

/// Maker and model of an input device that was set up, with its bus.
pub(super) fn ready(m: &str) -> Option<(u16, u16)> {
    let (_, word, rest) = input(m)?;
    rest.contains("hidraw").then(|| model(word)).flatten()
}

/// From `1234:ABCD` or the whole word.
pub(super) fn model(word: &str) -> Option<(u16, u16)> {
    let hex = |s: &str| u16::from_str_radix(s, 16).ok();
    let word = if hid(word) { word.get(5..14)? } else { word };
    let (vendor, product) = word.split_once(':')?;
    Some((hex(vendor)?, hex(product)?))
}

pub fn read(m: &str) -> Option<Line<'_>> {
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    let found = |class, level, step, driver, part| {
        Some(Line {
            class,
            level,
            step,
            bdf: "",
            driver,
            part,
        })
    };
    if let Some(rest) = m.strip_prefix("usb ") {
        let step = match has(&["unable to enumerate", "Cannot enable"]) {
            true => Step::Undone,
            false => Step::Seen,
        };
        let (head, words) = rest.split_once(": ")?;
        // What a device says of itself can be anything.
        let own = ["Product: ", "Manufacturer: ", "SerialNumber: "];
        let told = own.iter().any(|w| words.starts_with(w));
        return ((has(&USB) && !told)
            .then(|| found(Class::UsbSetup, Level::Warning, step, "", head)))
        .flatten();
    }
    if (m.starts_with("nvme nvme") || m.starts_with("block nvme")) && has(&NVME) {
        let disk = after(m, m.split(' ').next()?);
        // `nvme0n1` is a part of `nvme0`.
        let end = disk[4..].find(|c: char| !c.is_ascii_digit());
        let disk = end.map_or(disk, |e| &disk[..4 + e]);
        return found(Class::NvmeIdentity, Level::Note, Step::Seen, "nvme", disk);
    }
    let (driver, device, _) = input(m)?;
    let failed = m.contains("probe") && m.contains("failed with error");
    if !failed && !has(&HID) {
        return None;
    }
    let step = if failed { Step::Undone } else { Step::Seen };
    found(Class::Hid, Level::Warning, step, driver, device.get(5..14)?)
}

/// Where a remark or another record without an address belongs.
pub(super) fn place(l: &Line) -> String {
    match l.class {
        Class::UsbSetup => usb::port(l.part),
        _ => l.part.to_string(),
    }
}

#[cfg(test)]
#[path = "remark_tests.rs"]
mod tests;
