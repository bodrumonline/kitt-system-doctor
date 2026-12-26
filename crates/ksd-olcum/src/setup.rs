//! How the computer is set up at this moment, as far as an ordinary user may
//! read it, and what the log still tells about it for earlier starts. Nothing
//! is changed and no sleeping device is woken for an answer.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::devices::{self, Device, Role, matters};
use crate::faults::{self, pci::Id};
use crate::reading::Why;
use crate::{health, journal, pcie};

/// What a value is good for when two setups are compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Stays until somebody or an update changes it.
    Setting,
    /// Only grows, over the whole life of the part.
    Counter,
    /// Of this moment; another value is no change of the setup.
    State,
}

macro_rules! keys {
    ($($name:ident $id:literal $kind:ident,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Key { $($name,)* }

        impl Key {
            pub const ALL: &[Key] = &[$(Key::$name,)*];

            pub fn id(self) -> &'static str {
                match self { $(Key::$name => $id,)* }
            }

            pub fn kind(self) -> Kind {
                match self { $(Key::$name => Kind::$kind,)* }
            }
        }
    };
}

keys! {
    Board "board" Setting,
    Bios "bios" Setting,
    BiosDate "bios-date" Setting,
    Agesa "agesa" Setting,
    Microcode "microcode" Setting,
    Kernel "kernel" Setting,
    KernelOptions "kernel-options" Setting,
    Aspm "pcie-aspm" Setting,
    Mesa "mesa" Setting,
    MemorySize "memory-size" Setting,
    MemorySpeed "memory-speed" Setting,
    MemoryRated "memory-rated" Setting,
    MemoryModules "memory-modules" Setting,
    Driver "driver" Setting,
    DriverOptions "driver-options" Setting,
    Vbios "vbios" Setting,
    Firmware "firmware" Setting,
    PowerLevel "gpu-power-level" Setting,
    Screens "screens" State,
    RuntimeControl "runtime-control" Setting,
    RuntimeStatus "runtime-status" State,
    RuntimeActive "runtime-active" State,
    RuntimeAsleep "runtime-suspended" State,
    LinkWidth "link-width" Setting,
    LinkSpeed "link-speed" State,
    UnsafeStops "unsafe-shutdowns" Counter,
    MediaErrors "media-errors" Counter,
    LifeUsed "life-used" Counter,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its address in this start.
    pub bdf: String,
    pub id: Id,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: Key,
    /// `None` for the computer as a whole.
    pub part: Option<Part>,
    /// In the words of the source; numbers without a unit are seconds or counts.
    pub value: Result<String, Why>,
    /// Who told it.
    pub source: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Setup {
    pub at: f64,
    pub boot: String,
    pub items: Vec<Item>,
}

impl Setup {
    pub fn get(&self, key: Key) -> Option<&str> {
        let found = self.items.iter().find(|i| i.key == key)?;
        found.value.as_deref().ok()
    }
}

const DMI: &str = "/sys/class/dmi/id";
const UDEV: &str = "/run/udev/data/+dmi:id";

pub fn read() -> Setup {
    read_with(&devices::list())
}

pub fn read_with(all: &[Device]) -> Setup {
    let mut items = board();
    items.extend(memory(
        fs::read_to_string(UDEV)
            .map_err(|e| Why::from(&e))
            .as_deref(),
    ));
    items.extend(system());
    for d in all {
        items.extend(device(d, all));
    }
    Setup {
        at: journal::now(),
        boot: faults::current_boot(),
        items,
    }
}

fn whole(key: Key, value: Result<String, Why>, source: &'static str) -> Item {
    Item {
        key,
        part: None,
        value,
        source,
    }
}

/// An empty file is no value.
fn line(path: impl AsRef<Path>) -> Result<String, Why> {
    let s = fs::read_to_string(path).map_err(|e| Why::from(&e))?;
    let s = s.trim();
    if s.is_empty() {
        return Err(Why::NotReported);
    }
    Ok(s.to_string())
}

fn board() -> Vec<Item> {
    let get = |f: &str| line(Path::new(DMI).join(f));
    let board = match (get("board_vendor"), get("board_name")) {
        (Ok(v), Ok(n)) => Ok(format!("{v} {n}")),
        (Ok(one), _) | (_, Ok(one)) => Ok(one),
        (Err(why), _) => Err(why),
    };
    let table = fs::read("/sys/firmware/dmi/tables/DMI").map_err(|e| Why::from(&e));
    let agesa = table.and_then(|t| agesa(&t).ok_or(Why::NotReported));
    vec![
        whole(Key::Board, board, "DMI"),
        whole(Key::Bios, get("bios_version"), "DMI"),
        whole(Key::BiosDate, get("bios_date"), "DMI"),
        whole(Key::Agesa, agesa, "DMI"),
    ]
}

/// AMD's part of the firmware puts `AGESA!V9` before its own version.
fn agesa(table: &[u8]) -> Option<String> {
    let mut strings = table.split(|b| *b == 0).map(String::from_utf8_lossy);
    strings.find(|s| s.contains("AGESA!V"))?;
    let version = strings.next()?.trim().to_string();
    let plain = version.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    (plain && !version.is_empty()).then_some(version)
}

/// systemd reads the table of the firmware at the start and lets everyone see
/// the memory modules.
fn memory(udev: Result<&str, &Why>) -> Vec<Item> {
    const SOURCE: &str = "DMI (udev)";
    let udev = match udev {
        Ok(text) => text,
        Err(why) => return vec![whole(Key::MemorySpeed, Err(*why), SOURCE)],
    };
    let mut slots: HashMap<u32, HashMap<&str, &str>> = HashMap::new();
    for l in udev.lines() {
        let entry = l.strip_prefix("E:MEMORY_DEVICE_").and_then(|r| {
            let (slot, rest) = r.split_once('_')?;
            let (key, value) = rest.split_once('=')?;
            Some((slot.parse().ok()?, key, value.trim()))
        });
        if let Some((slot, key, value)) = entry {
            slots.entry(slot).or_default().insert(key, value);
        }
    }
    let mut used: Vec<(&u32, &HashMap<&str, &str>)> = slots
        .iter()
        .filter(|(_, m)| m.get("SIZE").is_some_and(|s| *s != "0"))
        .collect();
    used.sort_by_key(|(slot, _)| **slot);
    // The slowest sets the pace; modules that differ are all named.
    let each = |key: &str| -> Result<String, Why> {
        let mut all: Vec<&str> = (used.iter())
            .filter_map(|(_, m)| m.get(key).copied())
            .filter(|v| !v.is_empty() && !["Unknown", "Not Specified"].contains(v))
            .collect();
        all.dedup();
        match &all[..] {
            [] => Err(Why::NotReported),
            some => Ok(some.join(", ")),
        }
    };
    let sizes: Option<Vec<u64>> = (used.iter())
        .map(|(_, m)| m.get("SIZE")?.parse().ok())
        .collect();
    let size = sizes.filter(|s| !s.is_empty()).ok_or(Why::NotReported);
    let modules = |(_, m): &(&u32, &HashMap<&str, &str>)| {
        let get = |k: &str| m.get(k).copied().unwrap_or("?");
        format!("{}: {}", get("LOCATOR"), get("PART_NUMBER"))
    };
    let modules: Vec<String> = used.iter().map(modules).collect();
    let some = |v: Vec<String>| match v.is_empty() {
        true => Err(Why::NotReported),
        false => Ok(v.join(", ")),
    };
    vec![
        whole(
            Key::MemorySize,
            size.map(|s| s.iter().sum::<u64>().to_string()),
            SOURCE,
        ),
        whole(Key::MemorySpeed, each("CONFIGURED_SPEED_MTS"), SOURCE),
        whole(Key::MemoryRated, each("SPEED_MTS"), SOURCE),
        whole(Key::MemoryModules, some(modules), SOURCE),
    ]
}

/// Options of the kernel that have to do with power, devices or stability. The
/// others may name disks or people.
const OPTIONS: [&str; 14] = [
    "acpi",
    "amd_iommu",
    "amd_pstate",
    "amdgpu.",
    "i915.",
    "idle",
    "intel_idle.",
    "iommu",
    "nouveau.",
    "nvidia",
    "nvme",
    "pci",
    "processor.",
    "usbcore.",
];

fn options(cmdline: &str) -> String {
    let kept: Vec<&str> = (cmdline.split_whitespace())
        .filter(|o| OPTIONS.iter().any(|k| o.starts_with(k)))
        .collect();
    kept.join(" ")
}

fn system() -> Vec<Item> {
    let microcode = fs::read_to_string("/proc/cpuinfo").map_err(|e| Why::from(&e));
    let microcode = microcode.and_then(|s| {
        let l = s.lines().find(|l| l.starts_with("microcode"));
        let v = l.and_then(|l| Some(revision(l.split_once(':')?.1)));
        v.ok_or(Why::NotReported)
    });
    let aspm = line("/sys/module/pcie_aspm/parameters/policy").and_then(|s| {
        let chosen = s.split_once('[').and_then(|(_, r)| r.split_once(']'));
        chosen.map(|(c, _)| c.to_string()).ok_or(Why::NotReported)
    });
    vec![
        whole(Key::Microcode, microcode, "/proc/cpuinfo"),
        whole(Key::Kernel, line("/proc/sys/kernel/osrelease"), "/proc/sys"),
        whole(
            Key::KernelOptions,
            line("/proc/cmdline").map(|c| options(&c)),
            "/proc/cmdline",
        ),
        whole(Key::Aspm, aspm, "sysfs"),
        whole(Key::Mesa, mesa(Path::new("/usr")), "libgallium"),
    ]
}

/// `0x0b40403b` and `0xb40403b` are the same.
fn revision(s: &str) -> String {
    let digits = s.trim().trim_start_matches("0x").trim_start_matches('0');
    format!("0x{digits}")
}

/// The library of Mesa carries the version in its name; asking Mesa itself
/// would open a graphics card.
fn mesa(usr: &Path) -> Result<String, Why> {
    let list = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten();
    let places = (list(usr.join("lib")).map(|e| e.path()))
        .chain([usr.join("lib"), usr.join("lib64")])
        .filter(|p| p.is_dir());
    let mut found = places.flat_map(list).filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let v = name.strip_prefix("libgallium-")?.strip_suffix(".so")?;
        Some(v.to_string())
    });
    found.next().ok_or(Why::NotReported)
}

fn device(d: &Device, all: &[Device]) -> Vec<Item> {
    if !matters(d, all) {
        return vec![];
    }
    let own = d.role != Role::Bridge;
    let part = Part {
        bdf: d.bdf.clone(),
        id: d.id,
        name: d.name.clone(),
    };
    let dir = Path::new("/sys/bus/pci/devices").join(&d.bdf);
    let mut out = Vec::new();
    let mut add = |key, value: Result<String, Why>, source| {
        out.push(Item {
            key,
            part: Some(part.clone()),
            value,
            source,
        });
    };
    let told = |v: Option<String>| v.ok_or(Why::NotReported);
    let secs = |v: Option<f64>| told(v.map(|v| format!("{v:.0}")));
    if own && !d.driver.is_empty() {
        add(Key::Driver, Ok(d.driver.clone()), "sysfs");
    }
    add(Key::RuntimeControl, told(d.power.control.clone()), "sysfs");
    if !own {
        return out;
    }
    add(Key::RuntimeStatus, told(d.power.status.clone()), "sysfs");
    add(Key::RuntimeActive, secs(d.power.active), "sysfs");
    add(Key::RuntimeAsleep, secs(d.power.suspended), "sysfs");
    let asleep = pcie::asleep(&dir);
    let link = match pcie::link(&dir) {
        Some(l) => Ok(l),
        None if asleep => Err(Why::Asleep),
        None => Err(Why::NotReported),
    };
    let lanes = link.map(|(now, best)| format!("{}/{}", now.lanes, best.lanes));
    let speed = link.map(|(now, best)| format!("{}/{}", now.speed, best.speed));
    add(Key::LinkWidth, lanes, "sysfs");
    add(Key::LinkSpeed, speed, "sysfs");
    if d.graphics() {
        if let Some(v) = &d.vbios {
            add(Key::Vbios, Ok(v.clone()), "sysfs");
        }
        if !d.firmware.is_empty() {
            let all: Vec<String> = (d.firmware.iter())
                .map(|(n, v)| format!("{n} {v}"))
                .collect();
            add(Key::Firmware, Ok(all.join(", ")), "sysfs");
        }
        if d.driver == "amdgpu" {
            let level = match asleep {
                true => Err(Why::Asleep),
                false => line(dir.join("power_dpm_force_performance_level")),
            };
            add(Key::PowerLevel, level, "sysfs");
            let of = |n: &str| {
                let p = Path::new("/sys/module/amdgpu/parameters").join(n);
                Some(format!("{n}={}", line(p).ok()?))
            };
            let set: Vec<String> = ["runpm", "aspm", "ppfeaturemask"]
                .into_iter()
                .filter_map(of)
                .collect();
            add(Key::DriverOptions, Ok(set.join(" ")), "sysfs");
        }
        let used: Vec<&str> = (d.connectors.iter())
            .filter(|c| c.connected)
            .map(|c| c.name.as_str())
            .collect();
        add(Key::Screens, Ok(used.join(", ")), "sysfs");
    }
    if d.role == Role::Nvme {
        let disk = nvme(&dir);
        if let Some((controller, _)) = &disk {
            add(
                Key::Firmware,
                line(controller.join("firmware_rev")),
                "sysfs",
            );
        }
        let health = match disk {
            _ if asleep => Err(Why::Asleep),
            Some((_, name)) => health::read(&name),
            None => Err(Why::NotReported),
        };
        let count = |v: Option<u64>| v.map(|v| v.to_string()).ok_or(Why::NotReported);
        let of = |f: fn(&health::Health) -> Option<u64>| {
            health.as_ref().map_err(|w| *w).and_then(|h| count(f(h)))
        };
        add(Key::UnsafeStops, of(|h| h.unsafe_stops), "SMART (UDisks2)");
        add(Key::MediaErrors, of(|h| h.media_errors), "SMART (UDisks2)");
        add(
            Key::LifeUsed,
            of(|h| h.used_pct.map(u64::from)),
            "SMART (UDisks2)",
        );
    }
    out
}

/// Directory of the controller and name of its first disk.
fn nvme(device: &Path) -> Option<(PathBuf, String)> {
    let list = |p: &Path| fs::read_dir(p).into_iter().flatten().flatten();
    let controller = list(&device.join("nvme")).next()?.path();
    let mut disks: Vec<String> = list(&controller)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with("nvme") && n.contains('n'))
        .filter(|n| Path::new("/sys/block").join(n).exists())
        .collect();
    disks.sort();
    Some((controller, disks.into_iter().next()?))
}

/// What the kernel wrote about the setup when an earlier start began.
pub fn past(boot: &str) -> Vec<Item> {
    if !faults::is_boot(boot) {
        return vec![];
    }
    let boot = format!("_BOOT_ID={boot}");
    let grep = "--grep=^Linux version |^DMI: .*BIOS |^microcode: Current revision";
    let text = journal::query(&["-o", "cat", grep, &boot, "_TRANSPORT=kernel"]);
    from_log(&text.unwrap_or_default())
}

fn from_log(text: &str) -> Vec<Item> {
    const SOURCE: &str = "journal";
    let mut out: Vec<Item> = Vec::new();
    let mut add = |key, value: &str| {
        if !value.is_empty() && !out.iter().any(|i| i.key == key) {
            out.push(whole(key, Ok(value.to_string()), SOURCE));
        }
    };
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("Linux version ") {
            add(Key::Kernel, rest.split(' ').next().unwrap_or_default());
        } else if let Some((_, bios)) =
            (l.strip_prefix("DMI: ")).and_then(|r| r.rsplit_once(", BIOS "))
        {
            // The version may hold spaces, the date does not.
            if let Some((version, date)) = bios.trim().rsplit_once(' ') {
                add(Key::Bios, version.trim());
                add(Key::BiosDate, date);
            }
        } else if let Some(v) = l.strip_prefix("microcode: Current revision: ") {
            add(Key::Microcode, &revision(v));
        }
    }
    out
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
