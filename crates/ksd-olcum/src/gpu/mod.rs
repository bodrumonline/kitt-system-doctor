use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use nvml_wrapper::Nvml;

use crate::pcie::{self, Link};
use crate::reading::{Reading, Why};

mod amd;
mod intel;
mod names;
mod nvidia;
mod rest;
mod scan;

use intel::IntelFdinfo;
pub(crate) use nvidia::kernel_address;
use rest::Rest;
use scan::Found;

/// How often to look for cards that came, left or changed their driver.
const SCAN_EVERY: Duration = Duration::from_secs(10);

#[derive(Clone, Default, Debug)]
pub struct GpuInfo {
    pub vendor: String,
    pub name: String,
    pub util_pct: Reading<f32>,
    pub mem_used: Reading<u64>,
    pub mem_total: Reading<u64>,
    /// Memory is carved out of system RAM (integrated GPU): `mem_total` is
    /// the shared ceiling, not dedicated VRAM.
    pub mem_shared: bool,
    pub temp_c: Reading<f32>,
    /// Hottest point of the chip, and its memory.
    pub hotspot_c: Reading<f32>,
    pub mem_temp_c: Reading<f32>,
    pub fan_rpm: Reading<u32>,
    pub fan_pct: Reading<f32>,
    pub power_w: Reading<f32>,
    pub power_cap_w: Reading<f32>,
    pub clock_mhz: Reading<u32>,
    pub mem_clock_mhz: Reading<u32>,
    pub driver: String,
    /// The card slowed itself down because of heat.
    pub thermal_limit: Reading<bool>,
    /// PCI address as in the kernel log; empty when unknown.
    pub address: String,
    pub form: Form,
    /// Narrowest link to the processor, now and at best; read with the
    /// sensors only.
    pub link: Option<(Link, Link)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Form {
    Card,
    /// Part of the processor.
    Integrated,
    /// Shown to a virtual machine by its host.
    Virtual,
    /// Only the missing driver could tell.
    #[default]
    Unknown,
}

impl GpuInfo {
    pub fn integrated(&self) -> bool {
        self.form == Form::Integrated
    }

    fn all_unmeasured(self, why: Why) -> Self {
        Self {
            util_pct: Reading::Unmeasured(why),
            mem_used: Reading::Unmeasured(why),
            mem_total: Reading::Unmeasured(why),
            temp_c: Reading::Unmeasured(why),
            hotspot_c: Reading::Unmeasured(why),
            mem_temp_c: Reading::Unmeasured(why),
            fan_rpm: Reading::Unmeasured(why),
            fan_pct: Reading::Unmeasured(why),
            power_w: Reading::Unmeasured(why),
            power_cap_w: Reading::Unmeasured(why),
            clock_mhz: Reading::Unmeasured(why),
            mem_clock_mhz: Reading::Unmeasured(why),
            thermal_limit: Reading::Unmeasured(why),
            ..self
        }
    }

    pub fn mem_pct(&self) -> Reading<f32> {
        match self.mem_total.get() {
            Some(total) if total > 0 => self.mem_used.map(|u| u as f32 / total as f32 * 100.0),
            Some(_) => Reading::Unmeasured(Why::NotReported),
            None => self.mem_total.map(|_| 0.0),
        }
    }
}

/// How much to read. On AMD every sensor is a request to the card that takes
/// up to a millisecond, so nothing is read that nobody looks at.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Depth {
    /// Load and memory.
    Load,
    /// Also temperature, power and clocks.
    Sensors,
    /// Also whether heat holds the card back.
    Limits,
}

enum Kind {
    Amd(Rest),
    Intel(Option<IntelFdinfo>),
    Nvidia(Rest),
    /// No driver, or one that reports next to nothing: virtual machines,
    /// `nouveau`, cards handed to a guest. Listed, but without a load.
    Silent,
}

struct Card {
    found: Found,
    name: String,
    kind: Kind,
}

impl Card {
    fn new(found: Found) -> Self {
        let kind = match (found.vendor, found.driver.as_str()) {
            (scan::AMD, "amdgpu" | "radeon") => Kind::Amd(Rest::default()),
            (scan::INTEL, "i915" | "xe") => Kind::Intel(IntelFdinfo::new(&found.device)),
            (scan::NVIDIA, "nvidia") => Kind::Nvidia(Rest::default()),
            _ => Kind::Silent,
        };
        Self {
            name: names::card_name(&found.device),
            found,
            kind,
        }
    }

    fn form(&self) -> Form {
        match self.found.vendor {
            scan::INTEL => intel::form(&self.found.device),
            scan::NVIDIA => Form::Card,
            v if scan::is_virtual(v) => Form::Virtual,
            _ => Form::Unknown,
        }
    }

    /// What `nouveau` and other small drivers offer: the usual sensor files.
    /// They are left alone while the card could fall asleep.
    fn sensors_only(&self) -> GpuInfo {
        let device = &self.found.device;
        let base = self.unmeasured(Why::NotReported);
        if is_asleep(device) {
            return base.all_unmeasured(Why::Asleep);
        }
        let Some(hwmon) = hwmon_dir(device) else {
            return base;
        };
        if rest::autosuspend(device).is_some() {
            return base.all_unmeasured(Why::Resting);
        }
        GpuInfo {
            temp_c: read_num(&hwmon.join("temp1_input"), "hwmon").map(|v| v as f32 / 1e3),
            fan_rpm: read_num(&hwmon.join("fan1_input"), "hwmon").map(|v| v as u32),
            power_w: read_num(&hwmon.join("power1_input"), "hwmon").map(|v| v as f32 / 1e6),
            ..base
        }
    }

    fn unmeasured(&self, why: Why) -> GpuInfo {
        GpuInfo {
            vendor: scan::vendor_name(self.found.vendor).into(),
            name: self.name.clone(),
            driver: self.found.driver.clone(),
            address: pci_address(&self.found.device),
            form: self.form(),
            ..Default::default()
        }
        .all_unmeasured(why)
    }
}

pub struct GpuCollector {
    /// Open only while a card is being read: the library holds the cards
    /// open, which would keep an idle one awake.
    nvml: Option<Nvml>,
    nvml_missing: bool,
    cards: Vec<Card>,
    scanned: Instant,
    ram_total: u64,
    /// Address of the only card to read.
    only: Option<String>,
}

impl GpuCollector {
    /// One card alone and without NVIDIA's library, which takes more memory
    /// than all of the rest and holds the card open.
    pub fn one(address: &str) -> Self {
        let mut own = Self {
            nvml: None,
            nvml_missing: true,
            cards: vec![],
            scanned: Instant::now(),
            ram_total: meminfo_total_bytes(),
            only: Some(address.into()),
        };
        own.update(scan::cards());
        own
    }

    pub fn init() -> Self {
        Self {
            nvml: None,
            nvml_missing: false,
            cards: scan::cards().into_iter().map(Card::new).collect(),
            scanned: Instant::now(),
            ram_total: meminfo_total_bytes(),
            only: None,
        }
    }

    /// Borrow the NVML handle (if any) so the per-process GPU attribution can
    /// query `process_utilization_stats` without owning a second NVML init.
    pub fn nvml(&self) -> Option<&Nvml> {
        self.nvml.as_ref()
    }

    /// `pids` are the running processes, needed only for Intel cards.
    pub fn sample(&mut self, pids: &dyn Fn() -> Vec<u32>, depth: Depth) -> Vec<GpuInfo> {
        if self.scanned.elapsed() >= SCAN_EVERY {
            self.scanned = Instant::now();
            self.update(scan::cards());
        }
        self.open_nvml();
        let nvml = self.nvml.as_ref();
        let driver = nvml
            .and_then(|n| n.sys_driver_version().ok())
            .unwrap_or_default();
        self.cards
            .iter_mut()
            .map(|c| {
                let device = &c.found.device;
                match &mut c.kind {
                    Kind::Amd(rest) => GpuInfo {
                        driver: c.found.driver.clone(),
                        ..amd::read(device, &c.name, rest, depth)
                    },
                    Kind::Intel(clients) => GpuInfo {
                        driver: c.found.driver.clone(),
                        ..intel::read(device, clients.as_mut(), &c.name, self.ram_total, pids)
                    },
                    Kind::Nvidia(_) if is_asleep(device) => c.unmeasured(Why::Asleep),
                    Kind::Nvidia(rest) if rest.is_resting(Instant::now()) => {
                        c.unmeasured(Why::Resting)
                    }
                    Kind::Nvidia(rest) => {
                        match nvml.and_then(|n| n.device_by_pci_bus_id(pci_address(device)).ok()) {
                            Some(card) => {
                                let info = GpuInfo {
                                    link: slot(device, false),
                                    ..nvidia::read(&card, &driver)
                                };
                                let idle = nvidia::is_idle(&card, &info);
                                rest.after_read(Instant::now(), idle, rest::may_sleep(device));
                                info
                            }
                            None => c.unmeasured(Why::NotReported),
                        }
                    }
                    Kind::Silent => c.sensors_only(),
                }
            })
            .collect()
    }

    /// Keeps what is known about cards that are still there.
    fn update(&mut self, mut found: Vec<Found>) {
        if let Some(only) = &self.only {
            found.retain(|f| pci_address(&f.device) == *only);
        }
        if self.cards.iter().map(|c| &c.found).eq(&found) {
            return;
        }
        self.nvml_missing = self.only.is_some();
        let mut old = std::mem::take(&mut self.cards);
        self.cards = found
            .into_iter()
            .map(|f| match old.iter().position(|c| c.found == f) {
                Some(i) => old.swap_remove(i),
                None => Card::new(f),
            })
            .collect();
    }

    fn open_nvml(&mut self) {
        let now = Instant::now();
        let wanted = self.cards.iter_mut().any(|c| match &mut c.kind {
            Kind::Nvidia(rest) if is_asleep(&c.found.device) => {
                rest.reset();
                false
            }
            Kind::Nvidia(rest) => !rest.is_resting(now),
            _ => false,
        });
        if !wanted {
            self.nvml = None;
        } else if self.nvml.is_none() && !self.nvml_missing {
            self.nvml = Nvml::init().ok();
            self.nvml_missing = self.nvml.is_none();
        }
    }
}

/// Name of any PCI device from its address, else the address.
pub fn pci_name(address: &str) -> String {
    let device = Path::new("/sys/bus/pci/devices").join(address);
    if address.is_empty() || !device.exists() {
        return address.to_string();
    }
    names::pci_name(&device).unwrap_or_else(|| address.to_string())
}

/// Runtime-suspended cards must not be read: some counters wake the card.
fn is_asleep(device: &Path) -> bool {
    fs::read_to_string(device.join("power/runtime_status"))
        .is_ok_and(|s| matches!(s.trim(), "suspended" | "suspending"))
}

/// Whether a graphics device sits on a card or in the processor.
pub(crate) fn form_of(device: &Path, vendor: u32) -> Form {
    match vendor {
        scan::AMD => amd::form(device),
        scan::INTEL => intel::form(device),
        scan::NVIDIA => Form::Card,
        v if scan::is_virtual(v) => Form::Virtual,
        _ => Form::Unknown,
    }
}

fn pci_address(device: &Path) -> String {
    fs::canonicalize(device)
        .ok()
        .and_then(|p| Some(p.file_name()?.to_str()?.to_string()))
        .unwrap_or_default()
}

/// Link of a card in a slot. An integrated one has no slot to speak of.
fn slot(device: &Path, integrated: bool) -> Option<(Link, Link)> {
    (!integrated).then(|| pcie::link(device)).flatten()
}

fn hwmon_dir(device: &Path) -> Option<PathBuf> {
    let entry = fs::read_dir(device.join("hwmon")).ok()?.flatten().next()?;
    Some(entry.path())
}

/// Shared-memory ceiling for integrated GPUs, whose buffers live in RAM.
fn meminfo_total_bytes() -> u64 {
    let Ok(s) = fs::read_to_string("/proc/meminfo") else {
        return 0;
    };
    s.lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|v| v.trim().strip_suffix("kB"))
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|kb| kb * 1024)
        .unwrap_or(0)
}

fn read_num(path: &Path, source: &'static str) -> Reading<u64> {
    match fs::read_to_string(path) {
        Ok(s) => match s.trim().parse() {
            Ok(v) => Reading::new(v, source),
            Err(_) => Reading::Unmeasured(Why::ReadFailed),
        },
        // amdgpu answers EBUSY/EPERM while the card is falling asleep.
        Err(e) if matches!(e.raw_os_error(), Some(libc::EBUSY | libc::EPERM)) => {
            Reading::Unmeasured(Why::Asleep)
        }
        Err(e) => Reading::Unmeasured(Why::from(&e)),
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
