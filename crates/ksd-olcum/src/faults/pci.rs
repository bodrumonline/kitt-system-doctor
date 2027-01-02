//! Which device an address belonged to. Addresses are given out anew at every
//! start, so an old record is matched with the list of its own start.

use std::collections::HashMap;
use std::fs;

use super::{line, names};

const LISTS: names::Lists = names::Lists {
    ids: &["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"],
    hwdb: &[
        "/usr/lib/udev/hwdb.d/20-pci-vendor-model.hwdb",
        "/lib/udev/hwdb.d/20-pci-vendor-model.hwdb",
    ],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Id {
    pub vendor: u16,
    pub device: u16,
    /// Base class and subclass, e.g. `0x0300` for graphics.
    pub class: u16,
}

pub type Inventory = HashMap<String, Id>;

/// `pci 0000:a3:00.0: [1234:abcd] type 00 class 0x030000 …`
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

/// Names from the lists every distribution ships.
pub fn names(ids: &[Id]) -> HashMap<Id, String> {
    let keys: Vec<names::Key> = ids.iter().map(|i| (i.vendor, i.device)).collect();
    called(ids, &names::find(&LISTS, &keys))
}

/// A maker alone is no name of a device.
fn called(ids: &[Id], found: &HashMap<names::Key, names::Name>) -> HashMap<Id, String> {
    let name = |i: &Id| {
        let (maker, model) = found.get(&(i.vendor, i.device))?;
        (!model.is_empty()).then(|| format!("{} {model}", names::short(maker)))
    };
    ids.iter().filter_map(|i| Some((*i, name(i)?))).collect()
}

/// Maker and number of the board a device sits on, as the kernel read them
/// when it found the device.
pub fn board(bdf: &str) -> Option<(u16, u16)> {
    let hex = |f: &str| {
        let s = fs::read_to_string(format!("/sys/bus/pci/devices/{bdf}/{f}")).ok()?;
        u16::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
    };
    line::bdf(bdf)?;
    let board = (hex("subsystem_vendor")?, hex("subsystem_device")?);
    (board != (0, 0)).then_some(board)
}

/// Errors of the link since the start that were not corrected, as the kernel
/// counted them. `None` where it counts none.
pub fn errors(bdf: &str) -> Option<u64> {
    line::bdf(bdf)?;
    let total = |kind: &str| {
        let f = format!("/sys/bus/pci/devices/{bdf}/aer_dev_{kind}");
        counted(&fs::read_to_string(f).ok()?)
    };
    Some(total("nonfatal")? + total("fatal")?)
}

/// The last line, `TOTAL_ERR_FATAL 0`.
fn counted(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("TOTAL_ERR"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
#[path = "pci_tests.rs"]
mod tests;
