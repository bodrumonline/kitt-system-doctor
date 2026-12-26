//! Faults of devices and drivers, from the records of the kernel. One model
//! for the diagnosis, the page of system errors, the crash analysis and the
//! reports, so that none of them can contradict another.
//!
//! A record proves that something happened. It does not prove which part is
//! broken, and faults close in time need not be cause and effect.

pub mod line;
pub mod pci;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;

use crate::journal::{self, Kind};
use crate::records::{Log, Record};

/// Records closer together than this are one occurrence.
const TOGETHER: f64 = 60.0;
/// Faults this close are named together.
const RELATED: f64 = 120.0;
/// Raw records kept for one fault: the first and the newest ones.
const RAW: usize = 100;
const SET_BACK: f64 = 30.0;
/// From so many occurrences within one start a small fault counts for more.
const OFTEN: usize = 3;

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
    RuntimePm,
    Acpi,
    /// A job inside the kernel that kept a processor busy for too long.
    Worker,
    /// The log was not closed, although the system ended in order.
    Journal,
}

impl Class {
    pub const ALL: [Class; 23] = [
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
            Class::RuntimePm => "runtime_pm",
            Class::Acpi => "acpi",
            Class::Worker => "kernel_worker",
            Class::Journal => "journal_damaged",
        }
    }

    /// Something stood still for a moment at least.
    pub fn stops(self) -> bool {
        matches!(
            self,
            Class::Panic | Class::Lockup | Class::GpuReset | Class::GpuRing | Class::GpuDriver
        )
    }

    pub fn graphics(self) -> bool {
        (Class::GpuReset..=Class::DisplayLink).contains(&self)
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

#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    pub bdf: String,
    pub id: Option<pci::Id>,
    /// Empty when the list of names does not have it.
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
    pub level: Level,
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
    known: HashMap<(String, String), Hardware>,
}

impl Faults {
    /// How to call what a record of this start is about.
    pub fn subject(&self, boot: &str, l: &line::Line) -> String {
        let bdf = whole(l.bdf);
        let device = match self.known.get(&(boot.to_string(), bdf.clone())) {
            Some(h) => h.label(),
            None => bdf,
        };
        subject(l.class, device, l.driver, l.part)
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
        match (self.name.as_str(), self.twins) {
            ("", _) => self.bdf.clone(),
            (n, true) => format!("{n} ({})", self.bdf),
            (n, false) => n.to_string(),
        }
    }
}

fn subject(class: Class, device: String, driver: &str, part: &str) -> String {
    let named_by_part = matches!(class, Class::Worker | Class::Nvme | Class::Lockup);
    match (device.as_str(), driver) {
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
    pci::from_log(m).is_some() || reset_reason(m).is_some()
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
    /// Devices of an earlier start.
    pub earlier: fn(&str) -> pci::Inventory,
    pub names: fn(&[pci::Id]) -> HashMap<pci::Id, String>,
}

impl Host {
    pub fn this() -> Self {
        Self {
            boot: current_boot(),
            devices: pci::now(),
            earlier: devices_of,
            names: pci::names,
        }
    }

    /// Knows nothing; what is left comes from the records alone.
    pub fn none() -> Self {
        Self {
            boot: String::new(),
            devices: HashMap::new(),
            earlier: |_| HashMap::new(),
            names: |_| HashMap::new(),
        }
    }
}

pub fn find(log: &Log) -> Faults {
    find_on(log, &Host::this())
}

pub fn find_on(log: &Log, host: &Host) -> Faults {
    let mut boots = boots(log, &host.boot);
    let mut out = Faults {
        all: group(&log.records, &boots),
        ..Faults::default()
    };
    // The start of a long run lies before the period; its devices do not.
    for f in &out.all {
        let Some(b) = boots.iter_mut().find(|b| b.id == f.boot) else {
            continue;
        };
        if b.devices.is_empty() && f.hardware.is_some() {
            b.devices = if b.id == host.boot {
                host.devices.clone()
            } else {
                (host.earlier)(&b.id)
            };
        }
    }
    name(&mut out.all, &boots, host);
    let known = out.all.iter().filter_map(|f| {
        let h = f.hardware.clone()?;
        Some(((f.boot.clone(), h.bdf.clone()), h))
    });
    out.known = known.collect();
    out.unsorted = unsorted(&log.records);
    out.other = other(&log.records);
    out.boots = boots;
    out
}

/// The form of systemd's IDs of a start.
pub fn is_boot(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn devices_of(boot: &str) -> pci::Inventory {
    if !is_boot(boot) {
        return HashMap::new();
    }
    let boot = format!("_BOOT_ID={boot}");
    let grep = "--grep=^pci .*: \\[....:....\\] type";
    let text = journal::query(&["-o", "cat", grep, &boot, "_TRANSPORT=kernel"]);
    (text.unwrap_or_default().lines())
        .filter_map(pci::from_log)
        .map(|(a, id)| (a.to_string(), id))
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
        if r.kernel
            && let Some((a, id)) = pci::from_log(&r.text)
        {
            b.devices.insert(a.to_string(), id);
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
type Key<'a> = (&'a str, Class, &'a str, &'a str);

struct Hit<'a> {
    at: f64,
    up: f64,
    text: &'a str,
    line: line::Line<'a>,
}

fn group(records: &[Record], boots: &[Boot]) -> Vec<Fault> {
    let mut groups: BTreeMap<Key, Vec<Hit>> = BTreeMap::new();
    for r in records.iter().filter(|r| r.kernel) {
        let Some(l) = line::line(&r.text) else {
            continue;
        };
        // Without an address the part has to tell them apart.
        let place = match (l.bdf, l.class) {
            ("", Class::Worker | Class::Nvme | Class::Lockup) => l.part,
            (a, _) => a,
        };
        let hit = Hit {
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
    for (i, b) in boots.iter().enumerate() {
        out.extend(ending(b, boots.get(i + 1)));
    }
    out.sort_by(|a, b| a.first.total_cmp(&b.first));
    settle(&mut out);
    relate(&mut out);
    out
}

fn fault(key: &Key, hits: &[Hit]) -> Fault {
    let (boot, class, place, driver) = *key;
    let mut parts: Vec<String> = Vec::new();
    for h in hits.iter().filter(|h| !h.line.part.is_empty()) {
        if !parts.iter().any(|p| p == h.line.part) {
            parts.push(h.line.part.to_string());
        }
    }
    let outcome = outcome(hits.iter().map(|h| h.line.step));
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
        // Details alone leave open how bad it was.
        level: (hits.iter().filter(|h| h.line.step != Step::Detail))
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
            bdf: whole(b),
            id: None,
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
    };
    judge(&mut f);
    f
}

fn moment(hits: &[Hit]) -> Moment {
    let outcome = outcome(hits.iter().map(|h| h.line.step));
    let decisive = |h: &&Hit| match outcome {
        Outcome::Failed => h.line.step == Step::Failed,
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
    if f.outcome == Outcome::Recovered && f.level == Level::Serious && f.times < OFTEN {
        f.level = Level::Warning;
    }
}

/// The last word counts, but a failure is not undone by a later success.
fn outcome(steps: impl Iterator<Item = Step>) -> Outcome {
    let mut out = Outcome::Unknown;
    for s in steps {
        out = match (out, s) {
            (Outcome::Failed, _) | (_, Step::Failed) => Outcome::Failed,
            (_, Step::Recovered) => Outcome::Recovered,
            (_, Step::Waiting) => Outcome::Waiting,
            (_, Step::Seen) => Outcome::Unknown,
            (before, Step::Detail) => before,
        };
    }
    out
}

/// A reset of the whole card answers the ring that hung before it.
fn settle(all: &mut [Fault]) {
    let resets: Vec<(String, Option<Hardware>, f64, Outcome)> = (all.iter())
        .filter(|f| f.class == Class::GpuReset)
        .map(|f| (f.boot.clone(), f.hardware.clone(), f.up.1, f.outcome))
        .collect();
    for f in all.iter_mut() {
        if f.class != Class::GpuRing || f.outcome != Outcome::Unknown {
            continue;
        }
        let answer = resets.iter().find(|(boot, hw, at, _)| {
            *boot == f.boot && *hw == f.hardware && (0.0..=RELATED).contains(&(at - f.up.1))
        });
        if let Some((.., outcome)) = answer {
            f.outcome = *outcome;
            judge(f);
        }
    }
}

fn ending(b: &Boot, next: Option<&Boot>) -> Vec<Fault> {
    let base = |class: Class, level, pattern, certainty, text: String| Fault {
        id: id(&[&b.id, class.id(), "", ""]),
        boot: b.id.clone(),
        class,
        level,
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

fn relate(all: &mut [Fault]) {
    let spans: Vec<(String, String, f64, f64)> = (all.iter())
        .map(|f| (f.id.clone(), f.boot.clone(), f.up.0, f.up.1))
        .collect();
    for f in all.iter_mut() {
        f.related = (spans.iter())
            .filter(|(id, boot, first, last)| {
                *id != f.id
                    && *boot == f.boot
                    && *first - f.up.1 <= RELATED
                    && f.up.0 - *last <= RELATED
            })
            .map(|(id, ..)| id.clone())
            .collect();
    }
}

fn name(all: &mut [Fault], boots: &[Boot], host: &Host) {
    let now = &host.devices;
    let mut ids: HashSet<pci::Id> = HashSet::new();
    for f in all.iter_mut() {
        let Some(h) = &mut f.hardware else { continue };
        let own = boots.iter().find(|b| b.id == f.boot).map(|b| &b.devices);
        (h.id, h.matched) = match own.filter(|d| !d.is_empty()) {
            // A device plugged in later is not in the list of the start.
            Some(d) => match d.get(&h.bdf) {
                Some(id) => (Some(*id), Match::Exact),
                None => (None, Match::Unknown),
            },
            None => match now.get(&h.bdf) {
                Some(id) => (Some(*id), Match::Presumed),
                None => (None, Match::Unknown),
            },
        };
        let list = own.filter(|d| !d.is_empty()).unwrap_or(now);
        h.twins = list.values().filter(|i| Some(**i) == h.id).count() > 1;
        ids.extend(h.id);
    }
    let names = (host.names)(&ids.into_iter().collect::<Vec<_>>());
    for h in all.iter_mut().filter_map(|f| f.hardware.as_mut()) {
        if let Some(n) = h.id.and_then(|i| names.get(&i)) {
            h.name.clone_from(n);
        }
    }
}

fn unsorted(records: &[Record]) -> Vec<Loose> {
    (records.iter())
        .filter(|r| r.kernel && r.priority <= 3)
        .filter(|r| line::line(&r.text).is_none() && journal::kernel(&r.text).is_none())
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
    (records.iter().filter(|r| r.kernel))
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

/// FNV-1a: short, and the same on every computer.
fn id(parts: &[&str]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.join("\n").bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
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
