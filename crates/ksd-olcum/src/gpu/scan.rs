//! Finds every graphics card on the PCI bus, with or without a driver.

use std::fs;
use std::path::{Path, PathBuf};

pub(super) const AMD: u32 = 0x1002;
pub(super) const INTEL: u32 = 0x8086;
pub(super) const NVIDIA: u32 = 0x10de;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Found {
    pub device: PathBuf,
    pub vendor: u32,
    /// Kernel driver in charge; empty without one.
    pub driver: String,
}

pub(super) fn cards() -> Vec<Found> {
    cards_in(Path::new("/sys/bus/pci/devices"))
}

fn cards_in(bus: &Path) -> Vec<Found> {
    let hex = |p: PathBuf| {
        let s = fs::read_to_string(p).ok()?;
        u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
    };
    let mut out: Vec<Found> = fs::read_dir(bus)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // Class 03 is "display controller", the lower bytes only its kind.
        .filter(|d| hex(d.join("class")).is_some_and(|c| c >> 16 == 0x03))
        .map(|device| Found {
            vendor: hex(device.join("vendor")).unwrap_or(0),
            driver: fs::read_link(device.join("driver"))
                .ok()
                .and_then(|p| Some(p.file_name()?.to_str()?.to_string()))
                .unwrap_or_default(),
            device,
        })
        .collect();
    out.sort_by(|a, b| a.device.cmp(&b.device));
    out
}

/// Vendors that exist only as the display of a virtual machine.
pub(super) fn is_virtual(vendor: u32) -> bool {
    matches!(vendor, 0x1af4 | 0x1b36 | 0x1234 | 0x15ad | 0x80ee | 0x1414)
}

pub(super) fn vendor_name(id: u32) -> &'static str {
    match id {
        AMD => "AMD",
        INTEL => "Intel",
        NVIDIA => "NVIDIA",
        0x1af4 | 0x1b36 => "Red Hat",
        0x1234 => "QEMU",
        0x15ad => "VMware",
        0x80ee => "VirtualBox",
        0x1414 => "Microsoft",
        0x1a03 => "ASPEED",
        0x102b => "Matrox",
        _ => "PCI",
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
