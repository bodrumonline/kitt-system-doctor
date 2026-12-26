//! The PCI devices of this moment: what they are, what they hang on and how
//! their power is managed. Everything here is kept by the kernel or a driver;
//! no device is woken to answer.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::faults::pci::{self, Id};
use crate::gpu::{self, Form};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    /// Graphics on a card of its own.
    Card,
    /// Graphics inside the processor.
    BuiltIn,
    /// Graphics; only the missing driver could tell where.
    Graphics,
    Usb4,
    Bridge,
    Nvme,
    Usb,
    Network,
    #[default]
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connector {
    /// As the kernel log calls it: `HDMI-A-2`.
    pub name: String,
    pub connected: bool,
    /// It shows a picture now.
    pub enabled: bool,
}

/// Power management while running, in the kernel's own words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Power {
    /// `active`, `suspended`, `unsupported`…
    pub status: Option<String>,
    /// `auto` may sleep, `on` is kept awake.
    pub control: Option<String>,
    /// Seconds since the start.
    pub active: Option<f64>,
    pub suspended: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub bdf: String,
    pub id: Id,
    /// Empty when the list of names does not have it.
    pub name: String,
    pub role: Role,
    /// Empty without one.
    pub driver: String,
    /// Address of the bridge it hangs on.
    pub parent: Option<String>,
    pub power: Power,
    pub connectors: Vec<Connector>,
    /// Name and version of each part a graphics driver tells.
    pub firmware: Vec<(String, String)>,
    pub vbios: Option<String>,
}

impl Device {
    pub fn graphics(&self) -> bool {
        self.role <= Role::Graphics
    }
}

/// Everything on the bus, by address.
pub fn list() -> Vec<Device> {
    let mut all = read(Path::new("/sys/bus/pci/devices"));
    let ids: Vec<Id> = all.iter().map(|d| d.id).collect();
    name(&mut all, &pci::names(&ids));
    all
}

/// The device at an address at this moment, without its name.
pub fn at(bdf: &str) -> Option<Device> {
    let plain = |c: char| c.is_ascii_hexdigit() || ":.".contains(c);
    let sane = !bdf.is_empty() && !bdf.starts_with('.') && bdf.chars().all(plain);
    device(&Path::new("/sys/bus/pci/devices").join(bdf)).filter(|_| sane)
}

/// Graphics, USB4 and disks, and the bridges that lead to them: the devices
/// whose sleep has a story of failures.
pub fn matters(d: &Device, all: &[Device]) -> bool {
    let own = |d: &Device| d.graphics() || matches!(d.role, Role::Usb4 | Role::Nvme);
    own(d) || d.role == Role::Bridge && below(all, &d.bdf).into_iter().any(own)
}

fn name(all: &mut [Device], names: &HashMap<Id, String>) {
    for d in all {
        if let Some(n) = names.get(&d.id) {
            d.name.clone_from(n);
        }
    }
}

fn read(bus: &Path) -> Vec<Device> {
    let entries = fs::read_dir(bus).into_iter().flatten().flatten();
    let mut all: Vec<Device> = entries.filter_map(|e| device(&e.path())).collect();
    all.sort_by(|a, b| a.bdf.cmp(&b.bdf));
    all
}

/// Those that hang on `bdf`, directly or behind further bridges.
pub fn below<'a>(all: &'a [Device], bdf: &str) -> Vec<&'a Device> {
    let hangs = |d: &&Device| {
        let mut up = d.parent.as_deref();
        // A chain is never longer than the list.
        for _ in 0..all.len() {
            match up {
                Some(p) if p == bdf => return true,
                Some(p) => {
                    let parent = all.iter().find(|x| x.bdf == p);
                    up = parent.and_then(|x| x.parent.as_deref());
                }
                None => return false,
            }
        }
        false
    };
    all.iter().filter(hangs).collect()
}

fn text(path: PathBuf) -> Option<String> {
    let s = fs::read_to_string(path).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn device(link: &Path) -> Option<Device> {
    let hex = |f: &str| u32::from_str_radix(text(link.join(f))?.trim_start_matches("0x"), 16).ok();
    let class = hex("class")?;
    let id = Id {
        vendor: hex("vendor")?.try_into().ok()?,
        device: hex("device")?.try_into().ok()?,
        class: (class >> 8).try_into().ok()?,
    };
    let own = fs::canonicalize(link).ok()?;
    let part = |p: &Path| Some(p.file_name()?.to_str()?.to_string());
    let driver = fs::read_link(link.join("driver")).ok();
    let driver = driver.and_then(|d| part(&d)).unwrap_or_default();
    let above = own.parent()?;
    let role = role(&own, id, class, &driver);
    let shows = role <= Role::Graphics;
    Some(Device {
        bdf: part(link)?,
        id,
        name: String::new(),
        role,
        driver,
        parent: above.join("class").exists().then(|| part(above)).flatten(),
        power: power(&own),
        connectors: if shows { connectors(&own) } else { vec![] },
        firmware: if shows { firmware(&own) } else { vec![] },
        vbios: text(own.join("vbios_version")).filter(|_| shows),
    })
}

fn role(device: &Path, id: Id, class: u32, driver: &str) -> Role {
    match id.class {
        c if c >> 8 == 0x03 => match gpu::form_of(device, id.vendor.into()) {
            Form::Card => Role::Card,
            Form::Integrated => Role::BuiltIn,
            _ => Role::Graphics,
        },
        _ if class == 0x0c_0340 || driver == "thunderbolt" => Role::Usb4,
        0x0604 => Role::Bridge,
        0x0108 => Role::Nvme,
        0x0c03 => Role::Usb,
        c if c >> 8 == 0x02 => Role::Network,
        _ => Role::Other,
    }
}

fn power(device: &Path) -> Power {
    let get = |f: &str| text(device.join("power").join(f));
    let secs = |f: &str| Some(get(f)?.parse::<f64>().ok()? / 1e3);
    Power {
        status: get("runtime_status"),
        control: get("control"),
        active: secs("runtime_active_time"),
        suspended: secs("runtime_suspended_time"),
    }
}

/// The driver answers with what it found last; only writing asks the socket.
fn connectors(device: &Path) -> Vec<Connector> {
    let dirs = |p: &Path| -> Vec<PathBuf> {
        let l = fs::read_dir(p).into_iter().flatten().flatten();
        l.map(|e| e.path()).collect()
    };
    // `controlD66` lists the same ones again.
    let card = |p: &&PathBuf| {
        p.file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b"card"))
    };
    let mut out: Vec<Connector> = (dirs(&device.join("drm")).iter())
        .filter(card)
        .flat_map(|card| dirs(card))
        .filter_map(|c| {
            let status = text(c.join("status"))?;
            // `card1-HDMI-A-1`
            let name = c.file_name()?.to_str()?.split_once('-')?.1.to_string();
            Some(Connector {
                connected: status == "connected",
                enabled: text(c.join("enabled")).as_deref() == Some("enabled"),
                name,
            })
        })
        .filter(|c| !c.name.starts_with("Writeback"))
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn firmware(device: &Path) -> Vec<(String, String)> {
    let files = fs::read_dir(device.join("fw_version"));
    let mut out: Vec<(String, String)> = (files.into_iter().flatten().flatten())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let version = text(e.path())?;
            let part = name.trim_end_matches("_fw_version").to_string();
            // Zero: the chip has no such part, or it is not loaded.
            let none = version.trim_start_matches("0x").chars().all(|c| c == '0');
            (!none).then_some((part, version))
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
