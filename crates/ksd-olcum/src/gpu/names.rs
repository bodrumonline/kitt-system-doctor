//! Card names from the PCI ids of the card itself, using the databases every
//! distribution ships with Mesa and pciutils.

use std::fs;
use std::path::Path;

const AMD_IDS: &str = "/usr/share/libdrm/amdgpu.ids";
const PCI_IDS: [&str; 2] = ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"];

fn id(device: &Path, f: &str) -> Option<u32> {
    let s = fs::read_to_string(device.join(f)).ok()?;
    u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok()
}

pub(super) fn pci_name(device: &Path) -> Option<String> {
    let (vendor, dev) = (id(device, "vendor")?, id(device, "device")?);
    PCI_IDS
        .iter()
        .find_map(|p| from_pci_ids(&fs::read_to_string(p).ok()?, vendor, dev))
}

pub(super) fn card_name(device: &Path) -> String {
    let id = |f: &str| id(device, f);
    let (Some(vendor), Some(dev)) = (id("vendor"), id("device")) else {
        return "GPU".into();
    };
    if vendor == 0x1002
        && let Some(rev) = id("revision")
        && let Ok(db) = fs::read_to_string(AMD_IDS)
        && let Some(name) = from_amd_ids(&db, dev, rev)
    {
        return name;
    }
    pci_name(device).unwrap_or_else(|| format!("GPU [{vendor:04x}:{dev:04x}]"))
}

/// Lines are `device id,\trevision id,\tname`, ids in hex.
fn from_amd_ids(db: &str, device: u32, revision: u32) -> Option<String> {
    db.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut f = l.splitn(3, ',').map(str::trim);
        let hex = |s: &str| u32::from_str_radix(s, 16).ok();
        let same = hex(f.next()?)? == device && hex(f.next()?)? == revision;
        same.then(|| f.next().map(str::to_string)).flatten()
    })
}

/// Vendors start at column 0, their devices are indented by one tab.
fn from_pci_ids(db: &str, vendor: u32, device: u32) -> Option<String> {
    let vendor = format!("{vendor:04x}  ");
    let device = format!("\t{device:04x}  ");
    db.lines()
        .skip_while(|l| !l.starts_with(&vendor))
        .skip(1)
        .take_while(|l| l.starts_with('\t') || l.starts_with('#'))
        .find_map(|l| l.strip_prefix(&device))
        .map(|name| name.trim().to_string())
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
