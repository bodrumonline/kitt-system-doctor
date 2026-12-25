//! Which records belong together, and to which part of the computer.

use std::collections::{HashMap, HashSet};

use ksd_olcum::journal::{self, Kind};
use ksd_olcum::records::{Log, Note, Record};

use crate::text::Lang;

/// Command of each unit that `systemd-run` made, by unit name.
pub(super) type Commands = HashMap<String, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    Disk,
    Memory,
    Processor,
    Gpu,
    Usb,
    Wifi,
    Kernel,
    Driver,
    Service,
    Program,
}

impl Area {
    pub fn text(self, l: Lang) -> &'static str {
        match (self, l) {
            (Area::Disk, _) => "Disk",
            (Area::Memory, Lang::Tr) => "Bellek",
            (Area::Memory, Lang::En) => "Memory",
            (Area::Processor, Lang::Tr) => "İşlemci",
            (Area::Processor, Lang::En) => "Processor",
            (Area::Gpu, _) => "GPU",
            (Area::Usb, _) => "USB",
            (Area::Wifi, _) => "Wi-Fi",
            (Area::Kernel, Lang::Tr) => "Çekirdek",
            (Area::Kernel, Lang::En) => "Kernel",
            (Area::Driver, Lang::Tr) => "Sürücü",
            (Area::Driver, Lang::En) => "Driver",
            (Area::Service, Lang::Tr) => "Hizmet",
            (Area::Service, Lang::En) => "Service",
            (Area::Program, _) => "Program",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Topic {
    /// The reason code of a lost Wi-Fi connection is not part of the topic.
    Kernel(Kind),
    /// A service or container reached its own limit; the machine had memory.
    MemoryLimit,
    /// The device corrected the error itself.
    Corrected,
    UncleanEnd,
    /// A named service.
    Unit,
    /// Units that did not start because another one did not.
    Dependent,
    /// A unit made for one command or one start of an application.
    Temporary,
    Crash,
    /// Other messages of a driver; the area it serves.
    Notice(Area),
    /// Errors a program wrote into the log.
    Program,
}

pub(super) fn shutdown(r: &Record) -> bool {
    r.program == "systemd-shutdown"
        || r.program == "systemd-journald" && r.text.contains("PID 1 (systemd-shutdow")
}

/// Made for one command: systemd deletes these when they are over.
pub(super) fn temporary(unit: &str, commands: &Commands) -> bool {
    let numbered = |p: &str| {
        (unit.strip_prefix(p)).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_hexdigit()))
    };
    unit.ends_with(".scope")
        || ["run-p", "run-u", "run-r"].iter().any(|p| numbered(p))
        || commands.contains_key(unit)
}

/// Units with no other failure than a missing one they need.
pub(super) fn dependent(log: &Log) -> HashSet<&str> {
    let units = |own: bool| {
        (log.records.iter())
            .filter(move |r| match &r.note {
                Some(Note::NotStarted(why)) => (why == "dependency") == own,
                Some(Note::Failed(_)) => !own,
                _ => false,
            })
            .filter_map(|r| r.unit.as_deref())
    };
    let others: HashSet<&str> = units(false).collect();
    units(true).filter(|u| !others.contains(u)).collect()
}

/// `sssd-nss.socket` and `sssd-pam.socket` belong to `sssd`.
fn family(unit: &str) -> &str {
    let name = unit.rsplit_once('.').map_or(unit, |(n, _)| n);
    let first = name.split('-').next().unwrap_or(name);
    // `systemd-…` and mounts share a beginning without belonging together.
    if ["systemd", ""].contains(&first) || unit.ends_with(".mount") {
        return unit;
    }
    first
}

pub(super) fn topic(
    r: &Record,
    commands: &Commands,
    failing: &HashSet<&str>,
    dependent: &HashSet<&str>,
) -> Option<(Topic, String)> {
    if let Some(Note::Crashed(_)) = r.note {
        return Some((Topic::Crash, r.program.clone()));
    }
    if r.kernel {
        return kernel(r);
    }
    if r.program == "systemd-oomd" {
        let unit = r.text.strip_prefix("Killed ")?.split(' ').next()?;
        let unit = unit.rsplit('/').next()?.to_string();
        return Some((Topic::Kernel(Kind::OutOfMemory), unit));
    }
    if ["systemd-shutdown", "systemd-journald"].contains(&r.program.as_str()) && r.note.is_none() {
        return (r.priority <= 3).then(|| (Topic::Program, r.program.clone()));
    }
    // A step before the program itself writes as `(name)`, about the unit.
    let about = r.text.split_once(": ").map(|(u, _)| u);
    let unit = [about, r.unit.as_deref()]
        .into_iter()
        .flatten()
        .find(|u| failing.contains(u));
    match unit {
        Some(u) if temporary(u, commands) => Some((Topic::Temporary, purpose(u, commands))),
        Some(u) if dependent.contains(u) => Some((Topic::Dependent, family(u).to_string())),
        Some(u) => Some((Topic::Unit, u.to_string())),
        // The end of a main process alone is no failure.
        None if r.note.is_some() || r.priority > 3 => None,
        None => {
            let name = r.program.trim_matches(['(', ')', '[', ']']);
            Some((Topic::Program, name.to_string()))
        }
    }
}

/// The same command run many times is one matter, whatever its unit is called.
pub(super) fn purpose(unit: &str, commands: &Commands) -> String {
    match commands.get(unit) {
        Some(command) => programs(command).join(" → "),
        None => {
            let id = ksd_olcum::cgroup::app_id_from_path(&format!("/app.slice/{unit}"));
            id.unwrap_or_else(|| {
                let plain = unit.trim_end_matches(".scope").trim_end_matches(".service");
                let plain = plain.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
                // Made by `systemd-run` without a name, its command is lost.
                if plain.starts_with("run-") {
                    "systemd-run".into()
                } else {
                    plain.to_string()
                }
            })
        }
    }
}

/// Programs that only start another one.
const WRAPPERS: [&str; 12] = [
    "bwrap",
    "env",
    "timeout",
    "ionice",
    "nice",
    "prlimit",
    "unshare",
    "setsid",
    "stdbuf",
    "sudo",
    "flatpak-spawn",
    "chrt",
];

/// The programs of a command line in the order they start each other:
/// `bwrap … -- /usr/bin/true` is `bwrap`, `true`.
pub(super) fn programs(command: &str) -> Vec<String> {
    let mut words: Vec<&str> = command.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(first) = words.first() {
        let name = first.trim_matches('"').rsplit('/').next().unwrap_or(first);
        out.push(name.to_string());
        let wrapped = WRAPPERS.contains(&name).then(|| wrapped(name, &words[1..]));
        let Some(at) = wrapped.flatten() else { break };
        words.drain(..=at);
    }
    out
}

/// Where the program that `wrapper` starts stands among its arguments: behind
/// `--`, or the first word that is no option, setting or number.
fn wrapped(wrapper: &str, args: &[&str]) -> Option<usize> {
    if let Some(i) = args.iter().position(|w| *w == "--") {
        return Some(i + 1);
    }
    // Options of these take words of their own.
    if ["bwrap", "sudo", "flatpak-spawn"].contains(&wrapper) {
        return None;
    }
    let option =
        |w: &str| w.contains('=') || w.starts_with(|c: char| c == '-' || c.is_ascii_digit());
    args.iter().position(|w| !option(w))
}

fn kernel(r: &Record) -> Option<(Topic, String)> {
    let m = r.text.as_str();
    if let Some((kind, device, _)) = journal::kernel(m) {
        let subject = subject(&kind, device, m);
        let topic = match kind {
            Kind::Boot
            | Kind::ShutdownBegun
            | Kind::UsbGone
            | Kind::UsbFound
            | Kind::MouseFound => return None,
            Kind::WifiDropped(_) => Topic::Kernel(Kind::WifiDropped(0)),
            Kind::OutOfMemory if m.contains("cgroup") => Topic::MemoryLimit,
            Kind::HardwareError if m.contains("orrected") && !m.contains("ncorrected") => {
                Topic::Corrected
            }
            k => Topic::Kernel(k),
        };
        return Some((topic, subject));
    }
    if m.starts_with("oom-kill:") {
        // Read together with the message that names the program.
        return None;
    }
    if m.contains(" segfault at ") || m.starts_with("traps: ") {
        let name = m.trim_start_matches("traps: ").split('[').next()?;
        return Some((Topic::Crash, name.trim().to_string()));
    }
    // Lines of a dump continue the message before them.
    let first = m.split([' ', ':', '(']).next().unwrap_or("");
    let continued = r.text.starts_with(['<', '[', '"', '#'])
        || m.contains("+0x")
        || first.len() < 3
        || [
            "RIP", "Call", "Code", "RSP", "Hardware", "Node", "Not", "CPU", "Mem-Info", "Tasks",
        ]
        .contains(&first);
    if r.priority > 4 || continued {
        return None;
    }
    let (area, name) = driver(first)?;
    Some((Topic::Notice(area), name.to_string()))
}

/// Area and driver of an ordinary kernel message, from its first word.
fn driver(first: &str) -> Option<(Area, &str)> {
    let starts = |names: &[&str]| names.iter().any(|n| first.starts_with(n));
    let area = if starts(&[
        "ath", "iwl", "mt7", "rtw", "rtl8", "brcm", "cfg80211", "wlan", "wlp",
    ]) {
        Area::Wifi
    } else if starts(&[
        "amdgpu", "i915", "xe", "nouveau", "nvidia", "NVRM", "radeon",
    ]) {
        Area::Gpu
    } else if starts(&[
        "nvme", "ata", "sd", "scsi", "block", "ntfs", "EXT4", "BTRFS", "XFS",
    ]) {
        Area::Disk
    } else if starts(&["usb", "hid", "xhci", "hub"]) {
        Area::Usb
    } else if starts(&[
        "snd",
        "Bluetooth",
        "btusb",
        "r8169",
        "igc",
        "e1000",
        "acpi",
        "ACPI",
    ]) {
        Area::Driver
    } else {
        return Some((Area::Kernel, ""));
    };
    Some((area, first))
}

/// `0000:0d:00.0`, also as `PCI:0000:0d:00`.
fn pci(m: &str) -> Option<String> {
    m.split(|c: char| !(c.is_ascii_hexdigit() || c == ':' || c == '.'))
        .map(|w| w.trim_matches([':', '.']))
        .rfind(|w| {
            let p: Vec<usize> = w.split([':', '.']).map(str::len).collect();
            p == [4, 2, 2, 1] || p == [4, 2, 2]
        })
        .map(str::to_string)
}

fn subject(kind: &Kind, device: &str, m: &str) -> String {
    let between = |a: char, b: char| {
        let (_, rest) = m.split_once(a)?;
        Some(rest.split_once(b)?.0.trim_start_matches("device ").trim())
    };
    let name = |s: &str| s.split(':').next().unwrap_or(s).to_string();
    match kind {
        Kind::DiskError => match m.split_once(" dev ") {
            Some((_, rest)) => rest.split([',', ' ']).next().unwrap_or("").to_string(),
            None if device == "nvme" => {
                let word = m.split([' ', ':']).nth(1).unwrap_or(device);
                word.to_string()
            }
            // `ata3.00` and `ata3` are the same socket.
            None => device.split('.').next().unwrap_or("").to_string(),
        },
        Kind::FilesystemError => between('(', ')').map(name).unwrap_or_default(),
        Kind::GpuFault | Kind::HardwareError => pci(m).unwrap_or_default(),
        Kind::Lockup => match m.split_once("task ") {
            Some((_, rest)) => name(rest),
            None => (m.rsplit_once('['))
                .and_then(|(_, r)| r.split_once(':'))
                .map(|(n, _)| n.to_string())
                .unwrap_or_default(),
        },
        Kind::OutOfMemory => {
            let killed = m.split_once("Killed process").map_or(m, |(_, r)| r);
            (killed.split_once('('))
                .and_then(|(_, r)| r.split_once(')'))
                .map(|(n, _)| n.to_string())
                .unwrap_or_default()
        }
        Kind::UsbError | Kind::WifiDropped(_) => match pci(m) {
            Some(controller) => controller,
            None => device.to_string(),
        },
        _ => String::new(),
    }
}

pub(super) fn area(topic: &Topic) -> Area {
    match topic {
        Topic::Kernel(k) => match k {
            Kind::DiskError | Kind::FilesystemError => Area::Disk,
            Kind::GpuFault => Area::Gpu,
            Kind::OutOfMemory => Area::Memory,
            Kind::UsbError | Kind::UsbGone | Kind::UsbFound | Kind::MouseFound => Area::Usb,
            Kind::WifiDropped(_) => Area::Wifi,
            Kind::HardwareError | Kind::Overheated => Area::Processor,
            Kind::Lockup | Kind::Boot | Kind::ShutdownBegun => Area::Kernel,
        },
        Topic::MemoryLimit => Area::Memory,
        Topic::Corrected => Area::Processor,
        Topic::UncleanEnd => Area::Kernel,
        Topic::Unit | Topic::Dependent | Topic::Temporary => Area::Service,
        Topic::Crash | Topic::Program => Area::Program,
        Topic::Notice(a) => *a,
    }
}
