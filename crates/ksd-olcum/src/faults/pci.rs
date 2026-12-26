//! Which device an address belonged to. Addresses are given out anew at every
//! start, so an old record is matched with the list of its own start.

use std::collections::HashMap;
use std::fs;

use super::line;

const IDS: [&str; 2] = ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id {
    pub vendor: u16,
    pub device: u16,
    /// Base class and subclass, e.g. `0x0300` for graphics.
    pub class: u16,
}

pub type Inventory = HashMap<String, Id>;

/// `pci 0000:03:00.0: [1002:73bf] type 00 class 0x030000 …`
pub fn from_log(m: &str) -> Option<(&str, Id)> {
    let rest = m.strip_prefix("pci ")?;
    let (bdf, rest) = rest.split_once(": [")?;
    line::bdf(bdf)?;
    let (ids, rest) = rest.split_once(']')?;
    let (vendor, device) = ids.split_once(':')?;
    let class = rest.split_once("class 0x")?.1.split(' ').next()?;
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let id = Id {
        vendor: hex(vendor)?.try_into().ok()?,
        device: hex(device)?.try_into().ok()?,
        class: (hex(class)? >> 8).try_into().ok()?,
    };
    Some((bdf, id))
}

/// The devices of this moment. The kernel keeps these three values itself, no
/// device is asked.
pub fn now() -> Inventory {
    let list = fs::read_dir("/sys/bus/pci/devices");
    (list.into_iter().flatten().flatten())
        .filter_map(|e| {
            let hex = |f: &str| {
                let s = fs::read_to_string(e.path().join(f)).ok()?;
                u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
            };
            let id = Id {
                vendor: hex("vendor")?.try_into().ok()?,
                device: hex("device")?.try_into().ok()?,
                class: (hex("class")? >> 8).try_into().ok()?,
            };
            Some((e.file_name().into_string().ok()?, id))
        })
        .collect()
}

/// Names from the list every distribution ships; one pass for all.
pub fn names(ids: &[Id]) -> HashMap<Id, String> {
    if ids.is_empty() {
        return HashMap::new();
    }
    IDS.iter()
        .find_map(|p| fs::read(p).ok())
        .map(|db| names_in(&String::from_utf8_lossy(&db), ids))
        .unwrap_or_default()
}

/// Vendors start at column 0, their devices are indented by one tab.
fn names_in(db: &str, ids: &[Id]) -> HashMap<Id, String> {
    let mut out = HashMap::new();
    let mut vendor: Option<(u16, &str)> = None;
    let entry = |l: &str| u16::from_str_radix(l.get(..4)?, 16).ok();
    for l in db.lines() {
        // Classes follow behind the devices.
        if l.starts_with("C ") {
            break;
        }
        if let Some(l) = l.strip_prefix('\t') {
            let Some((v, maker)) = vendor.filter(|_| !l.starts_with('\t')) else {
                continue;
            };
            let Some(d) = entry(l) else { continue };
            for id in ids.iter().filter(|i| (i.vendor, i.device) == (v, d)) {
                let name = l[4..].trim();
                out.insert(*id, format!("{} {name}", short(maker)));
            }
        } else if let Some(v) = entry(l) {
            vendor = (ids.iter().any(|i| i.vendor == v)).then(|| (v, l[4..].trim()));
        }
    }
    out
}

/// `Advanced Micro Devices, Inc. [AMD/ATI]` is `AMD/ATI`, `Red Hat, Inc.` is
/// not `Red`.
fn short(maker: &str) -> &str {
    match maker.rsplit_once('[').and_then(|(_, r)| r.split_once(']')) {
        Some((name, _)) => name,
        None => match maker.split([' ', ',']).next() {
            Some(first) if first.len() > 3 => first,
            _ => maker.split(',').next().unwrap_or(maker),
        },
    }
}

#[cfg(test)]
#[path = "pci_tests.rs"]
mod tests;
