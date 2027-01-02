//! Faults of devices and drivers, from the records of the kernel. One model
//! for the diagnosis, the page of system errors, the crash analysis and the
//! reports, so that none of them can contradict another.
//!
//! A record proves that something happened. It does not prove which part is
//! broken, and faults close in time need not be cause and effect.

mod bonds;
mod cards;
pub mod gpu;
pub mod harm;
pub mod limits;
pub mod line;
mod names;
pub mod nodes;
pub mod pci;
mod remark;
pub mod usb;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use crate::crashes::Gap;
use crate::journal::{self, Kind};
use crate::records::{self, Log, Record};
pub use bonds::{Bond, Link};
pub use cards::Adapter;
pub use harm::Harm;
use limits::{OFTEN, RELATED, TOGETHER};

/// Raw records kept for one fault: the first and the newest ones.
const RAW: usize = 100;
const SET_BACK: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Panic,
    Oops,
    /// The log ends without a shutdown.
    UncleanEnd,
    /// The kernel noticed work or a processor that made no progress.
    Lockup,
    /// Reported by the processor itself, or by the reset it caused.
    Machine,
    MemoryError,
    PcieResume,
    PcieLink,
    PcieError,
    GpuReset,
    GpuRing,
    GpuFence,
    GpuPageFault,
    GpuFirmware,
    GpuDriver,
    Display,
    DisplayLink,
    Usb4,
    Nvme,
    /// An NVMe disk describes itself incompletely.
    NvmeIdentity,
    /// A USB device did not answer while it was being set up.
    UsbSetup,
    /// An input device describes its functions wrongly.
    Hid,
    RuntimePm,
    Acpi,
    /// A job inside the kernel that kept a processor busy for too long.
    Worker,
    /// The log was not closed, although the system ended in order.
    Journal,
}

impl Class {
    pub const ALL: [Class; 26] = [
        Class::Panic,
        Class::Oops,
        Class::UncleanEnd,
        Class::Lockup,
        Class::Machine,
        Class::MemoryError,
        Class::PcieResume,
        Class::PcieLink,
        Class::PcieError,
        Class::GpuReset,
        Class::GpuRing,
        Class::GpuFence,
        Class::GpuPageFault,
        Class::GpuFirmware,
        Class::GpuDriver,
        Class::Display,
        Class::DisplayLink,
        Class::Usb4,
        Class::Nvme,
        Class::NvmeIdentity,
        Class::UsbSetup,
        Class::Hid,
        Class::RuntimePm,
        Class::Acpi,
        Class::Worker,
        Class::Journal,
    ];

    /// For files; never changes.
    pub fn id(self) -> &'static str {
        match self {
            Class::Panic => "kernel_panic",
            Class::Oops => "kernel_oops",
            Class::UncleanEnd => "unexpected_end",
            Class::Lockup => "lockup",
            Class::Machine => "machine_check",
            Class::MemoryError => "memory_edac",
            Class::PcieResume => "pcie_resume",
            Class::PcieLink => "pcie_link",
            Class::PcieError => "pcie_aer",
            Class::GpuReset => "gpu_reset",
            Class::GpuRing => "gpu_ring_timeout",
            Class::GpuFence => "gpu_fence",
            Class::GpuPageFault => "gpu_page_fault",
            Class::GpuFirmware => "gpu_firmware",
            Class::GpuDriver => "gpu_driver",
            Class::Display => "display_timeout",
            Class::DisplayLink => "display_link",
            Class::Usb4 => "usb4",
            Class::Nvme => "nvme",
            Class::NvmeIdentity => "nvme_identity",
            Class::UsbSetup => "usb_setup",
            Class::Hid => "hid_description",
            Class::RuntimePm => "runtime_pm",
            Class::Acpi => "acpi",
            Class::Worker => "kernel_worker",
            Class::Journal => "journal_damaged",
        }
    }

    /// The kernel itself says that the system, or work in it, stood still. A
    /// card that did not answer is no such record: the system may have gone on.
    pub fn stops(self) -> bool {
        matches!(self, Class::Panic | Class::Lockup)
    }

    pub fn graphics(self) -> bool {
        (Class::GpuReset..=Class::DisplayLink).contains(&self)
    }

    /// Records of these name a part, and the start tells which device it was.
    fn by_part(self) -> bool {
        matches!(
            self,
            Class::Nvme | Class::NvmeIdentity | Class::UsbSetup | Class::Hid
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Note,
    Warning,
    Serious,
    /// The system or a whole device was lost, by the kernel's own words.
    Critical,
}

/// What one message says about the course of the fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Seen,
    /// Belongs to a fault but says nothing about its course.
    Detail,
    Waiting,
    Recovered,
    Failed,
    /// A step of the driver or the kernel failed. Nothing says that anyone
    /// tried to recover the device.
    Undone,
}

/// How the fault ended, as far as the log tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The log has no word about it.
    Unknown,
    /// The kernel still waited when its last record was written.
    Waiting,
    Recovered,
    Failed,
    /// See [`Step::Undone`].
    Undone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Once,
    Repeated,
    FailedRecovery,
    /// The kernel itself recorded that the system went down.
    Crash,
}

/// How far the record carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Certainty {
    /// The kernel names the event and the device.
    Stated,
    /// The kernel names the event, but no device.
    Unnamed,
    /// Concluded from what is missing in the log.
    Concluded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Match {
    /// From the list of devices of the very start the record is from.
    Exact,
    /// From the devices of this moment; the address may have changed since.
    Presumed,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    Pci,
    Usb,
    /// An input device without a cable, known by its maker and model alone.
    Air,
}

/// One device, whatever it hangs on.
#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub bus: Bus,
    /// `0000:a3:00.0` on PCI, the port `1-3.3` on USB. Empty when several
    /// ports held the same model.
    pub address: String,
    /// Maker and model; the class of the device only on PCI.
    pub id: Option<pci::Id>,
    /// Maker and number of the board, where the device is still there.
    pub board: Option<(u16, u16)>,
    /// Empty when the lists of names do not have it.
    pub name: String,
    pub matched: Match,
    /// The computer has several of this very model.
    pub twins: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    /// The same for the same records, whenever they are read.
    pub id: String,
    pub boot: String,
    pub class: Class,
    /// How much it matters, after how often it came and how it ended.
    pub level: Level,
    /// How grave the event was by itself, whatever became of it.
    pub peak: Level,
    pub pattern: Pattern,
    pub outcome: Outcome,
    pub certainty: Certainty,
    pub hardware: Option<Hardware>,
    pub driver: String,
    /// Rings, connectors, disks or jobs named, each once.
    pub parts: Vec<String>,
    /// Seconds since 1970.
    pub first: f64,
    pub last: f64,
    /// The same moments in seconds since the start. Unlike the clock of the
    /// day they cannot be set back.
    pub up: (f64, f64),
    /// Separate occurrences.
    pub times: usize,
    pub records: usize,
    /// Oldest first.
    pub raw: Vec<(f64, String)>,
    /// Oldest first; of many the first and the newest ones.
    pub moments: Vec<Moment>,
    /// Ids of other faults of the same start at the same time.
    pub related: Vec<String>,
    /// Of a hang or reset of a graphics card: what was counted, and by what
    /// means it ended.
    pub gpu: Option<gpu::Course>,
    /// The hang this reset answers. Pages show the two as one event.
    pub part_of: Option<String>,
    /// After the last recovery that failed, a later one worked. For graphics
    /// `outcome` tells it already.
    pub healed: bool,
    /// Of a warning whose words alone do not tell: what was looked at.
    pub harm: Option<Harm>,
}

/// One occurrence of a fault: its records close together.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub at: f64,
    /// Seconds since the start, of its first and its last record.
    pub up: (f64, f64),
    pub records: usize,
    pub outcome: Outcome,
    /// The record that tells most: the last one that says how it ended.
    pub text: String,
}

/// An error of the kernel this program has no rule for.
#[derive(Clone, Debug, PartialEq)]
pub struct Loose {
    pub at: f64,
    pub up: f64,
    pub boot: String,
    pub text: String,
}

/// One run of the system from its start to its end, as the log has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Boot {
    pub id: String,
    pub first: f64,
    pub last: f64,
    /// Seconds from its start to its last record.
    pub up: f64,
    /// Its start is in what was read.
    pub from_start: bool,
    pub ended: End,
    /// The clock was set back by so many seconds while it ran. Setting it
    /// forward looks like a time asleep.
    pub set_back: f64,
    /// What the hardware told the next start about the reset before it.
    pub reset: Vec<String>,
    /// The next start found the log not closed.
    pub damaged: bool,
    pub devices: pci::Inventory,
    pub usb: usb::Inventory,
    pub nodes: nodes::Nodes,
    /// When input devices were set up, by maker and model.
    pub inputs: Vec<(f64, (u16, u16))>,
    /// Its graphics cards; only where something is told about them.
    pub cards: Vec<Adapter>,
}

impl Boot {
    /// What a program of this start meant by `/dev/dri/cardN`.
    pub fn card(&self, node: u32) -> Option<&Adapter> {
        self.cards.iter().find(|c| c.node == node)
    }

    /// Takes in what a message of the kernel tells about the devices.
    fn learn(&mut self, up: f64, m: &str) {
        if let Some((a, id)) = pci::from_log(m) {
            self.devices.insert(a.to_string(), id);
        } else if let Some(model) = remark::ready(m) {
            self.inputs.push((up, model));
        } else {
            self.usb.learn(up, m);
            self.nodes.learn(m);
        }
    }

    /// Takes in what it wrote before the period that was read.
    fn recall(&mut self, first: &[(f64, String)]) {
        let mut whole = Boot::default();
        for (up, m) in first {
            whole.learn(*up, m);
        }
        if !whole.devices.is_empty() {
            self.devices = whole.devices;
        }
        if !whole.nodes.is_empty() {
            self.nodes = whole.nodes;
        }
        if !whole.usb.0.is_empty() {
            (self.usb, self.inputs) = (whole.usb, whole.inputs);
        }
    }

    /// Times since the start come from the kernel itself, except in records
    /// without one.
    fn up_known(&self) -> bool {
        self.up > 0.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum End {
    /// Its last records were not read, or it is the present one.
    #[default]
    Open,
    Orderly,
    Unclean,
}

#[derive(Clone, Debug, Default)]
pub struct Faults {
    /// Oldest first.
    pub all: Vec<Fault>,
    /// Oldest first.
    pub boots: Vec<Boot>,
    /// Errors of the kernel this program has no rule for. They are not
    /// nothing.
    pub unsorted: Vec<Loose>,
    /// Errors of disks, file systems, memory, heat and USB. They have rules of
    /// their own, but belong to what happened in a start.
    pub other: Vec<(Kind, Loose)>,
    /// Crashes of programs beside hangs of the graphics, oldest first.
    pub links: Vec<Link>,
    /// What is missing among the crashes.
    pub gaps: Vec<Gap>,
    known: HashMap<(String, String), Hardware>,
    /// Records that belong to another fault than their words alone tell, by
    /// `key`, with the id of that fault.
    moved: HashMap<u64, String>,
}

impl Faults {
    /// How to call what a record of this start is about.
    pub fn subject(&self, boot: &str, l: &line::Line) -> String {
        let (bdf, part) = (whole(l.bdf), remark::place(l));
        let place = if bdf.is_empty() { &part } else { &bdf };
        let device = match self.known.get(&(boot.to_string(), place.clone())) {
            Some(h) => h.label(),
            None => bdf,
        };
        subject(l.class, device, l.driver, &part)
    }

    /// Kind of fault and subject a record of the kernel belongs to.
    pub fn place(&self, r: &Record) -> Option<(Class, String)> {
        let moved = (!self.moved.is_empty() && line::graphics(&r.text))
            .then(|| self.moved.get(&key(r)))
            .flatten();
        if let Some(f) = moved.and_then(|id| self.all.iter().find(|f| f.id == *id)) {
            return Some((f.class, f.subject()));
        }
        let l = read(&r.text)?;
        Some((l.class, self.subject(&r.boot, &l)))
    }

    /// Hangs of a graphics card between two moments, each device once.
    pub fn hangs(&self, from: f64, to: f64) -> Vec<&Fault> {
        let within = |m: &Moment| m.at <= to && m.at + (m.up.1 - m.up.0) >= from;
        (self.all.iter())
            .filter(|f| f.gpu.as_ref().is_some_and(|g| g.events > 0))
            .filter(|f| f.moments.iter().any(within))
            .collect()
    }

    /// Those that make a difference; the rest are notes.
    pub fn grave(&self) -> impl Iterator<Item = &Fault> {
        self.all.iter().filter(|f| f.level > Level::Note)
    }
}

impl Fault {
    pub fn subject(&self) -> String {
        let device = self
            .hardware
            .as_ref()
            .map_or(String::new(), Hardware::label);
        let part = self.parts.first().map_or("", String::as_str);
        subject(self.class, device, &self.driver, part)
    }
}

impl Hardware {
    /// The name alone, so that a device stays the same one when its address
    /// changes; with the address where the name does not tell it from others.
    pub fn label(&self) -> String {
        match (self.name.as_str(), self.id) {
            (n, _) if !n.is_empty() && !self.twins => n.to_string(),
            (n, _) if !n.is_empty() => format!("{n} ({})", self.address),
            (_, Some(i)) if !self.pci() => format!("USB {:04x}:{:04x}", i.vendor, i.device),
            _ => self.address.clone(),
        }
    }
}

/// A fault, or a warning that has to be weighed.
pub fn read(m: &str) -> Option<line::Line<'_>> {
    line::line(m).or_else(|| remark::read(m))
}

fn subject(class: Class, device: String, driver: &str, part: &str) -> String {
    // The same port must stay the same matter, whatever was plugged in.
    if class == Class::UsbSetup {
        return part.to_string();
    }
    let named_by_part = class.by_part() || matches!(class, Class::Worker | Class::Lockup);
    match (device.as_str(), driver) {
        ("", _) if class == Class::Hid => part.to_string(),
        ("", "" | "nvme") if named_by_part => part.to_string(),
        ("", d) if named_by_part => format!("{d}: {part}"),
        ("", d) => d.to_string(),
        _ => device,
    }
}

/// NVIDIA's driver leaves the function of the address out.
fn whole(bdf: &str) -> String {
    if bdf.is_empty() || bdf.contains('.') {
        bdf.to_string()
    } else {
        format!("{bdf}.0")
    }
}

/// Records that are no fault, but needed to understand one.
pub fn needed(m: &str) -> bool {
    pci::from_log(m).is_some()
        || reset_reason(m).is_some()
        || usb::needed(m)
        || nodes::needed(m)
        || remark::ready(m).is_some()
}

/// `x86/amd: Previous system reset reason [0x…]: …`
fn reset_reason(m: &str) -> Option<&str> {
    let (_, rest) = m.split_once("Previous system reset reason [")?;
    Some(rest.split_once("]: ")?.1.trim())
}

/// Reasons that are a fault by themselves; the others also follow an ordinary
/// shutdown.
fn reset_fault(reason: &str) -> bool {
    [
        "uncorrected error",
        "sync flood",
        "parity error",
        "thermal",
        "watchdog timer",
        "internal CPU shutdown",
    ]
    .iter()
    .any(|w| reason.contains(w))
}

pub fn shutdown(r: &Record) -> bool {
    r.program == "systemd-shutdown"
        || r.program == "systemd-journald" && r.text.contains("PID 1 (systemd-shutdow")
}

fn damaged(r: &Record) -> bool {
    r.program == "systemd-journald" && r.text.contains("corrupted or uncleanly shut down")
}

pub fn current_boot() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|s| s.trim().replace('-', ""))
        .unwrap_or_default()
}

/// What the records themselves do not hold.
pub struct Host {
    pub boot: String,
    pub devices: pci::Inventory,
    /// What a start wrote about its devices: seconds since it, message.
    pub earlier: fn(&str) -> Vec<(f64, String)>,
    pub names: fn(&[pci::Id]) -> HashMap<pci::Id, String>,
    pub usb_names: fn(&[(u16, u16, String)]) -> usb::Names,
    pub board: fn(&str) -> Option<(u16, u16)>,
    /// Errors counted on the link of a device since the present start.
    pub errors: fn(&str) -> Option<u64>,
}

impl Host {
    pub fn this() -> Self {
        Self {
            boot: current_boot(),
            devices: pci::now(),
            earlier: devices_of,
            names: pci::names,
            usb_names: usb::names,
            board: pci::board,
            errors: pci::errors,
        }
    }

    /// Knows nothing; what is left comes from the records alone.
    pub fn none() -> Self {
        Self {
            boot: String::new(),
            devices: HashMap::new(),
            earlier: |_| vec![],
            names: |_| HashMap::new(),
            usb_names: |_| HashMap::new(),
            board: |_| None,
            errors: |_| None,
        }
    }
}

pub fn find(log: &Log) -> Faults {
    find_on(log, &Host::this())
}

pub fn find_on(log: &Log, host: &Host) -> Faults {
    let mut boots = boots(log, &host.boot);
    let twice = repeats(log);
    let (all, moved) = group(&log.records, &boots, &twice);
    let mut out = Faults {
        all,
        moved,
        ..Faults::default()
    };
    let named = cards::named(&log.records);
    // The start of a long run lies before the period; its devices do not.
    for b in boots.iter_mut().filter(|b| !b.from_start) {
        let own = || out.all.iter().filter(|f| f.boot == b.id);
        let named = named.contains(b.id.as_str());
        if !named && !own().any(|f| f.hardware.is_some() || f.class.by_part()) {
            continue;
        }
        // Today's list is at hand, but tells nothing about parts.
        let today = b.id == host.boot && !named && !own().any(|f| harm::weighed(f.class));
        if !today {
            let first = (host.earlier)(&b.id);
            b.recall(&first);
        }
        if b.devices.is_empty() && b.id == host.boot {
            b.devices = host.devices.clone();
        }
    }
    name(&mut out.all, &boots, host);
    harm::weigh(&mut out.all, &boots, host);
    cards::put(&mut boots, &out.all, &named, host);
    let known = out.all.iter().filter_map(|f| {
        let h = f.hardware.clone()?;
        let place = match f.class.by_part() {
            true => f.parts.first()?.clone(),
            false => h.address.clone(),
        };
        Some(((f.boot.clone(), place), h))
    });
    out.known = known.collect();
    out.unsorted = unsorted(&log.records, &twice, &out.moved);
    out.other = other(&log.records);
    out.links = bonds::find(&log.records, &out.all, &boots);
    out.gaps.clone_from(&log.gaps);
    out.boots = boots;
    out
}

/// The form of systemd's IDs of a start.
pub fn is_boot(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What a start wrote about its devices, oldest first.
pub fn devices_of(boot: &str) -> Vec<(f64, String)> {
    if !is_boot(boot) {
        return vec![];
    }
    let boot = format!("_BOOT_ID={boot}");
    let grep = "--grep=^pci .*: \\[....:....\\] type|^usb .*: (New USB device found|Product|USB disconnect)|hidraw|pci function|/poll queues| on minor |frame buffer device|Cannot find any crtc|/sys/class/drm/card";
    let fields = "--output-fields=MESSAGE";
    let text = journal::query(&["-o", "export", fields, grep, &boot, "_TRANSPORT=kernel"]);
    records::entries(&text.unwrap_or_default())
        .filter_map(|e| {
            let m = e.get("MESSAGE").filter(|m| needed(m))?;
            let up: f64 = e.get("__MONOTONIC_TIMESTAMP")?.parse().ok()?;
            Some((up / 1e6, m.to_string()))
        })
        .collect()
}

fn boots(log: &Log, current: &str) -> Vec<Boot> {
    let records = &log.records;
    // In the order they ran, which after a change of the clock is not the
    // order of their times.
    let mut out: Vec<Boot> = (log.order.iter())
        .map(|id| Boot {
            id: id.clone(),
            ..Boot::default()
        })
        .collect();
    let mut index: HashMap<&str, usize> = (log.order.iter().enumerate())
        .map(|(i, b)| (b.as_str(), i))
        .collect();
    let mut offsets: HashMap<usize, f64> = HashMap::new();
    for r in records.iter().filter(|r| !r.boot.is_empty()) {
        let i = *index.entry(&r.boot).or_insert_with(|| {
            out.push(Boot {
                id: r.boot.clone(),
                first: r.at,
                last: r.at,
                up: r.up,
                ..Boot::default()
            });
            out.len() - 1
        });
        let b = &mut out[i];
        let ahead = offsets.entry(i).or_insert(r.at - r.up);
        b.set_back = b.set_back.max(*ahead - (r.at - r.up));
        *ahead = ahead.max(r.at - r.up);
        if b.first == 0.0 {
            (b.first, b.last, b.up) = (r.at, r.at, r.up);
        }
        // By the time since the start: the clock may have been set.
        if r.up >= b.up {
            (b.last, b.up) = (r.at, r.up);
        }
        if shutdown(r) {
            b.ended = End::Orderly;
        } else if r.kernel && r.text.starts_with("Linux version ") {
            b.from_start = true;
        }
        if r.kernel {
            b.learn(r.up, &r.text);
        }
    }
    // Small corrections come from the network.
    for b in out.iter_mut().filter(|b| b.set_back < SET_BACK) {
        b.set_back = 0.0;
    }
    // What a start says about the one before it.
    for r in records {
        let Some(&i) = index.get(r.boot.as_str()) else {
            continue;
        };
        let Some(before) = i.checked_sub(1) else {
            continue;
        };
        if damaged(r) {
            out[before].damaged = true;
        } else if r.kernel
            && let Some(why) = reset_reason(&r.text)
        {
            out[before].reset.push(why.to_string());
        }
    }
    for i in 1..out.len() {
        let known = out[i].from_start && out[i - 1].id != current;
        if known && out[i - 1].ended == End::Open {
            out[i - 1].ended = End::Unclean;
        }
    }
    out
}

/// What belongs together: within one start, the same kind of fault at the
/// same device.
type Key<'a> = (&'a str, Class, String, &'a str);

struct Hit<'a> {
    record: usize,
    at: f64,
    up: f64,
    text: &'a str,
    line: line::Line<'a>,
}

/// Records that are in the log a second time: the journal can hold one twice,
/// and the black box writes down what the journal has as well. Equal words alone
/// do not make a copy, as the kernel repeats itself within a millisecond. A copy
/// has the same time, or comes from the black box and has the rounded time of a
/// record that no other copy belongs to. Copies stand next to each other, as
/// every log is in the order of its times.
pub fn repeats(log: &Log) -> HashSet<usize> {
    let all = &log.records;
    let within = |a: f64, b: f64, limit: f64| (a - b).abs() < limit;
    let rounded = limits::ROUNDED + limits::SAME_INSTANT;
    let boxed = |r: &Record| {
        let own = log.boxed.get(&r.boot);
        own.is_some_and(|e| e.iter().any(|e| e.up == r.up && e.text == r.text))
    };
    let mut out = HashSet::new();
    let mut told = HashSet::new();
    for (i, r) in all.iter().enumerate().filter(|(_, r)| r.kernel) {
        let near = |j: &usize| within(all[*j].at, r.at, rounded);
        let same = |j: usize, limit: f64| {
            let b = &all[j];
            b.kernel && within(b.up, r.up, limit) && b.text == r.text && b.boot == r.boot
        };
        let before = || (0..i).rev().take_while(near);
        if before().any(|j| same(j, limits::SAME_INSTANT)) {
            out.insert(i);
        } else if boxed(r) {
            let after = (i + 1..all.len()).take_while(near);
            let of = (before().chain(after))
                .find(|j| same(*j, rounded) && !told.contains(j) && !boxed(&all[*j]));
            if let Some(j) = of {
                told.insert(j);
                out.insert(i);
            }
        }
    }
    out
}

/// Tells a record from all others.
fn key(r: &Record) -> u64 {
    let start = fnv(0xcbf2_9ce4_8422_2325, r.boot.as_bytes());
    fnv(fnv(start, &r.up.to_bits().to_le_bytes()), r.text.as_bytes())
}

/// The events of one card, with its address and driver.
struct Card<'a> {
    bdf: &'a str,
    driver: &'a str,
    events: Vec<gpu::Event>,
}

fn cards<'a>(records: &'a [Record], boots: &'a [Boot], twice: &HashSet<usize>) -> Vec<Card<'a>> {
    type Marks<'a> = (&'a str, Vec<gpu::Mark<'a>>);
    let mut all: BTreeMap<(&str, String), Marks> = BTreeMap::new();
    for (i, r) in records.iter().enumerate() {
        if !r.kernel || twice.contains(&i) {
            continue;
        }
        // Most records are not about graphics at all.
        if !line::graphics(&r.text) {
            continue;
        }
        let (mut bdf, driver) = line::source(&r.text);
        let Some(sign) = gpu::read(driver, &r.text) else {
            continue;
        };
        if bdf.is_empty() {
            bdf = only_card(boots, &r.boot, driver).unwrap_or("");
        }
        // Cards without an address are kept apart by their driver.
        let place = if bdf.is_empty() {
            driver.into()
        } else {
            whole(bdf)
        };
        let marks = all.entry((&r.boot, place)).or_insert((bdf, vec![]));
        marks.1.push(gpu::Mark {
            record: i,
            up: r.up,
            sign,
        });
    }
    (all.into_values())
        .map(|(bdf, mut marks)| {
            marks.sort_by(|a, b| a.up.total_cmp(&b.up));
            Card {
                bdf,
                driver: line::source(&records[marks[0].record].text).1,
                events: gpu::events(&marks),
            }
        })
        .collect()
}

/// Older kernels name no device with a hang. Which one it was is certain only
/// where that start had a single card of the maker.
fn only_card<'a>(boots: &'a [Boot], boot: &str, driver: &str) -> Option<&'a str> {
    let vendor = gpu::vendor(driver)?;
    let devices = &boots.iter().find(|b| b.id == boot)?.devices;
    let mut own = (devices.iter()).filter(|(_, d)| d.vendor == vendor && d.class >> 8 == 3);
    let (bdf, _) = own.next()?;
    own.next().is_none().then_some(bdf.as_str())
}

/// The faults, and the records that belong to another one than their words
/// alone tell.
fn group(
    records: &[Record],
    boots: &[Boot],
    twice: &HashSet<usize>,
) -> (Vec<Fault>, HashMap<u64, String>) {
    let cards = cards(records, boots, twice);
    let follows: HashMap<usize, line::Line> = (cards.iter())
        .flat_map(|c| c.events.iter().map(move |e| (c, e)))
        .flat_map(|(c, e)| e.follows.iter().map(move |f| (c, f)))
        .map(|(c, &(i, class))| {
            let own = line::line(&records[i].text);
            let l = line::Line {
                class,
                level: own.map_or(Level::Warning, |l| l.level),
                step: own.map_or(Step::Detail, |l| l.step),
                bdf: c.bdf,
                driver: c.driver,
                part: "",
            };
            (i, l)
        })
        .collect();
    let mut groups: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    for (i, r) in records.iter().enumerate() {
        if !r.kernel || twice.contains(&i) {
            continue;
        }
        let Some(l) = follows.get(&i).copied().or_else(|| read(&r.text)) else {
            continue;
        };
        // Without an address the part has to tell them apart.
        let place = match (l.bdf, l.class) {
            ("", c) if c.by_part() || matches!(c, Class::Worker | Class::Lockup) => {
                remark::place(&l)
            }
            (a, _) => a.to_string(),
        };
        let hit = Hit {
            record: i,
            at: r.at,
            up: r.up,
            text: &r.text,
            line: l,
        };
        groups
            .entry((&r.boot, l.class, place, l.driver))
            .or_default()
            .push(hit);
    }
    let mut out: Vec<Fault> = groups.iter().map(|(k, hits)| fault(k, hits)).collect();
    let events: Vec<&gpu::Event> = cards.iter().flat_map(|c| &c.events).collect();
    let holds: Vec<HashSet<usize>> = (groups.values())
        .map(|hits| hits.iter().map(|h| h.record).collect())
        .collect();
    tell(&mut out, &events, &holds, records);
    let mut moved = HashMap::new();
    for (f, own) in out.iter().zip(&holds) {
        let id = f.part_of.as_ref().unwrap_or(&f.id);
        for i in own {
            if f.part_of.is_some() || follows.contains_key(i) {
                moved.insert(key(&records[*i]), id.clone());
            }
        }
    }
    for (i, b) in boots.iter().enumerate() {
        out.extend(ending(b, boots.get(i + 1)));
    }
    whole_event(&mut out);
    out.sort_by(|a, b| a.first.total_cmp(&b.first));
    relate(&mut out);
    (out, moved)
}

/// Gives the faults of the graphics what the events of their card tell.
fn tell(all: &mut [Fault], events: &[&gpu::Event], holds: &[HashSet<usize>], records: &[Record]) {
    let ids: Vec<String> = all.iter().map(|f| f.id.clone()).collect();
    for (f, own) in all.iter_mut().zip(holds) {
        if !matches!(f.class, Class::GpuReset | Class::GpuRing | Class::GpuDriver) {
            continue;
        }
        let mine: Vec<&gpu::Event> = (events.iter().copied())
            .filter(|e| e.records.iter().any(|i| own.contains(i)))
            .collect();
        if mine.is_empty() {
            continue;
        }
        let reset = f.class == Class::GpuReset;
        let mut course = gpu::Course::new(mine.iter().copied(), |i| records[i].at);
        if reset {
            (course.events, course.timeouts) = (0, 0);
            course.engine = gpu::Resets::default();
            // A reset alone is an event; one that answers a hang is part of it.
            let answers = |e: &&gpu::Event| {
                let hang = e.hang?;
                holds.iter().position(|h| h.contains(&hang))
            };
            let hangs: Option<Vec<usize>> = mine.iter().map(answers).collect();
            f.part_of = hangs.map(|h| ids[h[0]].clone());
            // Told with the hang.
            if f.part_of.is_some() {
                course.acts.clear();
            }
        }
        f.gpu = Some(course);
        let ended = |e: &gpu::Event| match reset {
            true => e.chip,
            false => e.tells.then_some(e.outcome),
        };
        for m in &mut f.moments {
            let same = |e: &&&gpu::Event| e.up.0 <= m.up.1 && m.up.0 <= e.up.1;
            let Some(e) = mine.iter().rev().find(same) else {
                continue;
            };
            if let Some(o) = ended(e) {
                m.outcome = o;
                if !reset {
                    m.text.clone_from(&records[e.told].text);
                }
            }
        }
        if let Some(o) = mine.iter().rev().find_map(|e| ended(e)) {
            f.outcome = o;
        }
        judge(f);
    }
}

fn fault(key: &Key, hits: &[Hit]) -> Fault {
    let (boot, class, place, driver) = (key.0, key.1, key.2.as_str(), key.3);
    let mut parts: Vec<String> = Vec::new();
    for p in hits.iter().map(|h| remark::place(&h.line)) {
        if !p.is_empty() && !parts.contains(&p) {
            parts.push(p);
        }
    }
    let outcome = outcome(hits.iter().map(|h| h.line.step));
    let failed = hits.iter().rposition(|h| h.line.step == Step::Failed);
    // An error the link corrected by itself is no word about the recovery.
    let healed = failed.is_some_and(|i| {
        (hits[i..].iter()).any(|h| h.line.step == Step::Recovered && h.line.level > Level::Note)
    });
    let together: Vec<&[Hit]> = hits.chunk_by(|a, b| b.up - a.up <= TOGETHER).collect();
    let times = together.len();
    let mut moments: Vec<Moment> = together.iter().map(|h| moment(h)).collect();
    if moments.len() > RAW {
        moments.drain(RAW / 2..moments.len() - RAW / 2);
    }
    let bdf = hits.iter().map(|h| h.line.bdf).find(|b| !b.is_empty());
    let (first, start) = (hits[0].at, hits[0].up);
    let mut raw: Vec<(f64, String)> = hits.iter().map(|h| (h.at, h.text.to_string())).collect();
    if raw.len() > RAW {
        raw.drain(RAW / 2..raw.len() - RAW / 2);
    }
    let mut f = Fault {
        id: id(&[boot, class.id(), place, driver]),
        boot: boot.to_string(),
        class,
        level: Level::Note,
        // Details alone leave open how bad it was.
        peak: (hits.iter().filter(|h| h.line.step != Step::Detail))
            .map(|h| h.line.level)
            .max()
            .unwrap_or(Level::Warning),
        pattern: Pattern::Once,
        outcome,
        certainty: match bdf {
            Some(_) => Certainty::Stated,
            None if parts.is_empty() && !matches!(class, Class::Panic | Class::Oops) => {
                Certainty::Unnamed
            }
            None if class == Class::Worker => Certainty::Unnamed,
            None => Certainty::Stated,
        },
        hardware: bdf.map(|b| Hardware {
            bus: Bus::Pci,
            address: whole(b),
            id: None,
            board: None,
            name: String::new(),
            matched: Match::Unknown,
            twins: false,
        }),
        driver: driver.to_string(),
        parts,
        first,
        last: hits.last().map_or(first, |h| h.at),
        up: (start, hits.last().map_or(start, |h| h.up)),
        times,
        records: hits.len(),
        raw,
        moments,
        related: vec![],
        gpu: None,
        part_of: None,
        healed,
        harm: None,
    };
    judge(&mut f);
    f
}

fn moment(hits: &[Hit]) -> Moment {
    let outcome = outcome(hits.iter().map(|h| h.line.step));
    let decisive = |h: &&Hit| match outcome {
        Outcome::Failed => h.line.step == Step::Failed,
        Outcome::Undone => h.line.step == Step::Undone,
        Outcome::Recovered => h.line.step == Step::Recovered,
        Outcome::Waiting => h.line.step == Step::Waiting,
        Outcome::Unknown => h.line.step == Step::Seen,
    };
    let told = hits.iter().rev().find(decisive).unwrap_or(&hits[0]);
    Moment {
        at: hits[0].at,
        up: (hits[0].up, hits[hits.len() - 1].up),
        records: hits.len(),
        outcome,
        text: told.text.to_string(),
    }
}

/// Severity by how it ended and how often it came.
fn judge(f: &mut Fault) {
    f.pattern = if f.class == Class::Panic {
        Pattern::Crash
    } else if f.outcome == Outcome::Failed {
        Pattern::FailedRecovery
    } else if f.times > 1 {
        Pattern::Repeated
    } else {
        Pattern::Once
    };
    f.level = f.peak;
    // Every start writes some notes; only often within one it means more.
    // How long a job of the kernel took never becomes a fault by itself.
    if f.times >= OFTEN
        && !matches!(f.class, Class::Worker | Class::Acpi)
        && f.level < Level::Serious
    {
        f.level = if f.level == Level::Note {
            Level::Warning
        } else {
            Level::Serious
        };
    }
    // Many timeouts at once, or a reset that failed first, stay grave.
    let rough = (f.gpu.as_ref()).is_some_and(|g| g.timeouts >= OFTEN || g.rough());
    if f.outcome == Outcome::Recovered && f.level == Level::Serious && f.times < OFTEN && !rough {
        f.level = Level::Warning;
    }
}

/// The last word counts, but a failure is not undone by a later success.
fn outcome(steps: impl Iterator<Item = Step>) -> Outcome {
    let mut out = Outcome::Unknown;
    for s in steps {
        out = match (out, s) {
            (Outcome::Failed, _) | (_, Step::Failed) => Outcome::Failed,
            (Outcome::Undone, _) | (_, Step::Undone) => Outcome::Undone,
            (_, Step::Recovered) => Outcome::Recovered,
            (_, Step::Waiting) => Outcome::Waiting,
            (_, Step::Seen) => Outcome::Unknown,
            (before, Step::Detail) => before,
        };
    }
    out
}

fn ending(b: &Boot, next: Option<&Boot>) -> Vec<Fault> {
    let base = |class: Class, level, pattern, certainty, text: String| Fault {
        id: id(&[&b.id, class.id(), "", ""]),
        boot: b.id.clone(),
        class,
        level,
        peak: level,
        pattern,
        outcome: Outcome::Unknown,
        certainty,
        hardware: None,
        driver: String::new(),
        parts: vec![],
        first: b.last,
        last: b.last,
        up: (b.up, b.up),
        times: 1,
        records: 1,
        moments: vec![Moment {
            at: b.last,
            up: (b.up, b.up),
            records: 1,
            outcome: Outcome::Unknown,
            text: text.clone(),
        }],
        raw: vec![(b.last, text)],
        related: vec![],
        gpu: None,
        part_of: None,
        healed: false,
        harm: None,
    };
    let mut out = Vec::new();
    if b.ended == End::Unclean {
        let started = next.map_or(b.last, |n| n.first);
        let mut f = base(
            Class::UncleanEnd,
            Level::Warning,
            Pattern::Once,
            Certainty::Concluded,
            "last record before the end".into(),
        );
        f.raw.push((started, "next start of the kernel".into()));
        out.push(f);
    } else if b.damaged && b.ended == End::Orderly {
        out.push(base(
            Class::Journal,
            Level::Note,
            Pattern::Once,
            Certainty::Stated,
            "systemd-journald: corrupted or uncleanly shut down".into(),
        ));
    }
    if let Some(why) = b.reset.iter().find(|w| reset_fault(w)) {
        out.push(base(
            Class::Machine,
            Level::Critical,
            Pattern::Crash,
            Certainty::Stated,
            format!("Previous system reset reason: {why}"),
        ));
    }
    out
}

/// A hang holds the records of the resets that answer it as well, so that
/// every page counts the same ones.
fn whole_event(all: &mut [Fault]) {
    let parts: Vec<Fault> = (all.iter().filter(|f| f.part_of.is_some()).cloned()).collect();
    for p in parts {
        let Some(f) = all.iter_mut().find(|f| Some(&f.id) == p.part_of.as_ref()) else {
            continue;
        };
        f.records += p.records;
        f.first = f.first.min(p.first);
        f.last = f.last.max(p.last);
        f.up = (f.up.0.min(p.up.0), f.up.1.max(p.up.1));
        f.raw.extend(p.raw);
        f.raw.sort_by(|a, b| a.0.total_cmp(&b.0));
        if f.raw.len() > RAW {
            f.raw.drain(RAW / 2..f.raw.len() - RAW / 2);
        }
    }
}

fn relate(all: &mut [Fault]) {
    // A part of an event is no other event.
    let spans: Vec<(String, String, f64, f64)> = (all.iter())
        .filter(|f| f.part_of.is_none())
        .map(|f| (f.id.clone(), f.boot.clone(), f.up.0, f.up.1))
        .collect();
    for f in all.iter_mut() {
        f.related = (spans.iter())
            .filter(|(id, boot, first, last)| {
                *id != f.id
                    && f.part_of.as_ref() != Some(id)
                    && *boot == f.boot
                    && *first - f.up.1 <= RELATED
                    && f.up.0 - *last <= RELATED
            })
            .map(|(id, ..)| id.clone())
            .collect();
    }
}

/// The device a part stood for in that start, as far as it tells.
fn of_part(f: &Fault, b: &Boot) -> Option<Hardware> {
    let part = f.parts.first()?;
    let device = |bus, address: &str, id, name: &str, matched| Hardware {
        bus,
        address: address.to_string(),
        id,
        board: None,
        name: name.to_string(),
        matched,
        twins: false,
    };
    let plugged = |(vendor, device): (u16, u16)| {
        Some(pci::Id {
            vendor,
            device,
            class: 0,
        })
    };
    let id = |s: &usb::Stay| plugged((s.vendor, s.product));
    match f.class {
        Class::Nvme | Class::NvmeIdentity => {
            let bdf = b.nodes.disks.get(part)?;
            Some(device(Bus::Pci, bdf, None, "", Match::Unknown))
        }
        Class::UsbSetup => {
            // What answers later at the same port is mostly the same device.
            let (s, how) = match (b.usb.at(part, f.up.0), b.usb.after(part, f.up.0)) {
                (Some(s), _) => (s, Match::Exact),
                (None, Some(s)) => (s, Match::Presumed),
                (None, None) => return Some(device(Bus::Usb, part, None, "", Match::Unknown)),
            };
            Some(device(Bus::Usb, part, id(s), &s.name, how))
        }
        Class::Hid => {
            let model = remark::model(part)?;
            let all = b.usb.of(model.0, model.1, f.up.1);
            match all.as_slice() {
                [s] => Some(device(Bus::Usb, &s.port, id(s), &s.name, Match::Exact)),
                [] => Some(device(Bus::Air, "", plugged(model), "", Match::Exact)),
                [s, ..] => {
                    let h = device(Bus::Usb, "", id(s), &s.name, Match::Exact);
                    Some(h)
                }
            }
        }
        _ => None,
    }
}

fn name(all: &mut [Fault], boots: &[Boot], host: &Host) {
    let now = &host.devices;
    let mut ids: HashSet<pci::Id> = HashSet::new();
    let mut plugged: Vec<(u16, u16, String)> = Vec::new();
    for f in all.iter_mut() {
        let boot = boots.iter().find(|b| b.id == f.boot);
        if f.hardware.is_none() && f.class.by_part() {
            f.hardware = boot.and_then(|b| of_part(f, b));
        }
        let Some(h) = &mut f.hardware else { continue };
        if !h.pci() {
            if let Some(i) = h.id {
                plugged.push((i.vendor, i.device, h.name.clone()));
            }
            continue;
        }
        let own = boot.map(|b| &b.devices);
        (h.id, h.matched) = match own.filter(|d| !d.is_empty()) {
            // A device plugged in later is not in the list of the start.
            Some(d) => match d.get(&h.address) {
                Some(id) => (Some(*id), Match::Exact),
                None => (None, Match::Unknown),
            },
            None => match now.get(&h.address) {
                Some(id) => (Some(*id), Match::Presumed),
                None => (None, Match::Unknown),
            },
        };
        let list = own.filter(|d| !d.is_empty()).unwrap_or(now);
        h.twins = list.values().filter(|i| Some(**i) == h.id).count() > 1;
        // Only while the same device still sits there.
        if h.id.is_some() && now.get(&h.address) == h.id.as_ref() {
            h.board = (host.board)(&h.address);
        }
        ids.extend(h.id);
    }
    let names = (host.names)(&ids.into_iter().collect::<Vec<_>>());
    let usb_names = (host.usb_names)(&plugged);
    for h in all.iter_mut().filter_map(|f| f.hardware.as_mut()) {
        let found = match (h.id, h.pci()) {
            (Some(i), true) => names.get(&i),
            (Some(i), false) => usb_names.get(&(i.vendor, i.device)),
            _ => None,
        };
        if let Some(n) = found {
            h.name.clone_from(n);
        }
    }
}

fn unsorted(
    records: &[Record],
    twice: &HashSet<usize>,
    moved: &HashMap<u64, String>,
) -> Vec<Loose> {
    (records.iter().enumerate())
        .filter(|(i, _)| !twice.contains(i))
        .map(|(_, r)| r)
        // A driver may write its error numbers as a mere warning.
        .filter(|r| r.kernel && (r.priority <= 3 || gpu::unknown_code(&r.text)))
        .filter(|r| moved.is_empty() || !moved.contains_key(&key(r)))
        .filter(|r| read(&r.text).is_none() && journal::kernel(&r.text).is_none())
        .filter(|r| !continued(&r.text) && !explained(&r.text))
        .map(loose)
        .collect()
}

fn loose(r: &Record) -> Loose {
    Loose {
        at: r.at,
        up: r.up,
        boot: r.boot.clone(),
        text: r.text.clone(),
    }
}

fn other(records: &[Record]) -> Vec<(Kind, Loose)> {
    (records.iter())
        .filter(|r| r.kernel && read(&r.text).is_none())
        .filter_map(|r| {
            let (kind, ..) = journal::kernel(&r.text)?;
            let own = matches!(
                kind,
                Kind::DiskError
                    | Kind::FilesystemError
                    | Kind::OutOfMemory
                    | Kind::Overheated
                    | Kind::UsbError
            );
            own.then(|| (kind, loose(r)))
        })
        .collect()
}

/// Lines of a dump belong to the message before them.
pub fn continued(m: &str) -> bool {
    let first = m.split([' ', ':', '(']).next().unwrap_or("");
    m.starts_with(['<', '[', '"', '#', ' ']) && !m.starts_with("[drm")
        || m.contains("+0x")
        || first.len() < 3
        || [
            "RIP", "Call", "Code", "RSP", "Hardware", "Node", "Not", "CPU", "Mem-Info", "Tasks",
        ]
        .contains(&first)
}

/// Known messages that come with a fault told elsewhere.
fn explained(m: &str) -> bool {
    m.contains("oom-kill:") || m.contains(" segfault at ") || m.contains("Process ")
}

fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// FNV-1a: short, and the same on every computer.
fn id(parts: &[&str]) -> String {
    let h = fnv(0xcbf2_9ce4_8422_2325, parts.join("\n").as_bytes());
    format!("event-{h:016x}")
}

/// Records written as `BOOT PRIORITY SECONDS PROGRAM: MESSAGE`, one per line;
/// `#` begins a remark. For tests of this and other crates.
#[doc(hidden)]
pub fn from_case(text: &str) -> Log {
    let mut starts: HashMap<&str, f64> = HashMap::new();
    let lines = text.lines().filter(|l| !l.starts_with('#'));
    let records = lines
        .filter_map(|l| {
            let mut f = l.splitn(4, ' ');
            let (boot, priority, at) = (f.next()?, f.next()?, f.next()?);
            let (program, text) = f.next()?.split_once(": ")?;
            let at: f64 = at.parse().ok()?;
            Some(Record {
                at,
                up: at - *starts.entry(boot).or_insert(at),
                boot: boot.to_string(),
                priority: priority.parse().ok()?,
                kernel: program == "kernel",
                program: program.to_string(),
                text: text.to_string(),
                ..Record::default()
            })
        })
        .collect();
    Log {
        records,
        ..Log::default()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod gpu_tests;
