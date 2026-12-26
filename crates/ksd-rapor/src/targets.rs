//! What a repair plan may name: processes, services, applications started at
//! login, Wi-Fi cards and PCI devices, each under a mark only this computer can recognise.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

use ksd_cozum::seal::{Kind, Origin, Secrets, Target};
use ksd_olcum::devices::{self, Device};
use ksd_olcum::links;
use ksd_olcum::processes::{ProcId, ProcInfo};
use ksd_olcum::services::{self, ServiceScope, critical, protective};
use ksd_olcum::startup::{self, StartupEntry};
use ksd_teshis::finding::Place;

use crate::doc::Kind as Report;
use crate::gather::{Raw, Subject};

const BUSIEST: usize = 8;
const MOST_PROCESSES: usize = 40;
const MOST_SERVICES: usize = 60;
const MOST_ENTRIES: usize = 40;

/// The thing itself, as this computer knows it.
#[derive(Clone, Debug, PartialEq)]
pub enum Real {
    Process(ProcId),
    Service {
        name: String,
        scope: ServiceScope,
    },
    Startup(PathBuf),
    Wifi(String),
    Pci {
        bdf: String,
        vendor: u16,
        device: u16,
    },
}

impl Real {
    pub fn kind(&self) -> Kind {
        match self {
            Real::Process(_) => Kind::Process,
            Real::Service { .. } => Kind::Service,
            Real::Startup(_) => Kind::Startup,
            Real::Wifi(_) => Kind::Wifi,
            Real::Pci { .. } => Kind::Pci,
        }
    }

    /// Its mark in a report of this origin.
    pub fn id(&self, origin: &Origin, secrets: &Secrets) -> String {
        let what = match self {
            Real::Process(p) => format!("{}\n{}", p.pid, p.start_ticks),
            Real::Service { name, scope } => {
                let scope = match scope {
                    ServiceScope::System => "system",
                    ServiceScope::User => "user",
                };
                format!("{scope}\n{name}")
            }
            Real::Startup(path) => path.to_string_lossy().into_owned(),
            Real::Wifi(name) => name.clone(),
            Real::Pci {
                bdf,
                vendor,
                device,
            } => format!("{bdf}\n{vendor:04x}\n{device:04x}"),
        };
        origin.target(secrets, self.kind(), &what)
    }
}

/// Read here and never written anywhere: what the marks are made with.
pub fn secrets() -> Secrets {
    let read = |path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        text.trim().to_string()
    };
    Secrets {
        computer: read("/etc/machine-id"),
        boot: read("/proc/sys/kernel/random/boot_id"),
    }
}

/// `None` when the system gives no random numbers.
pub fn origin(secrets: &Secrets, now: f64) -> Option<Origin> {
    let mut random = [0; 16];
    let mut file = fs::File::open("/dev/urandom").ok()?;
    file.read_exact(&mut random).ok()?;
    Some(Origin::new(secrets, random, now as u64))
}

/// What the actions of a plan depend on besides what a report reads anyway.
#[derive(Default)]
pub struct Handles {
    pub secrets: Secrets,
    pub origin: Option<Origin>,
    pub applications: Vec<StartupEntry>,
    /// State of the unit files, of the system and of the user.
    pub files: [HashMap<String, String>; 2],
    pub disk_priorities: bool,
    /// The command that sets power saving is installed.
    pub wifi_tool: bool,
    pub user: u32,
    /// Those whose sleep can be allowed or forbidden.
    pub devices: Vec<Device>,
}

impl Handles {
    pub fn read(now: f64) -> Self {
        let secrets = secrets();
        Self {
            origin: origin(&secrets, now),
            secrets,
            applications: startup::applications(),
            files: [ServiceScope::System, ServiceScope::User].map(|s| services::file_states(&s)),
            disk_priorities: ksd_olcum::disks::priorities() != Default::default(),
            wifi_tool: iw().is_some(),
            user: own_user(),
            devices: sleepers(),
        }
    }
}

/// Only from where the system itself keeps it: it will run as administrator.
pub fn iw() -> Option<&'static str> {
    let places = ["/usr/sbin/iw", "/usr/bin/iw", "/sbin/iw"];
    places.into_iter().find(|p| fs::metadata(p).is_ok())
}

impl From<&Device> for Real {
    fn from(d: &Device) -> Self {
        Real::Pci {
            bdf: d.bdf.clone(),
            vendor: d.id.vendor,
            device: d.id.device,
        }
    }
}

/// Devices a plan may name.
pub fn sleepers() -> Vec<Device> {
    let all = devices::list();
    let manages = |d: &&Device| {
        let status = d.power.status.as_deref();
        d.power.control.is_some() && !matches!(status, None | Some("unsupported" | "error"))
    };
    (all.iter().filter(manages))
        .filter(|d| devices::matters(d, &all))
        .cloned()
        .collect()
}

/// As reports and plans call it.
pub fn device_name(d: &Device) -> String {
    match d.name.as_str() {
        "" => d.bdf.clone(),
        n => n.into(),
    }
}

fn own_user() -> u32 {
    user_of("self").unwrap_or(u32::MAX)
}

/// Effective user of a process.
pub fn user_of(pid: impl std::fmt::Display) -> Option<u32> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

struct Lister<'a> {
    raw: &'a Raw,
    origin: &'a Origin,
    out: Vec<Target>,
}

/// With `software` also what is busy, running or started at login; otherwise
/// only what the findings of the report name, so that a report about the
/// network does not tell which programs are installed.
pub fn list(raw: &Raw, kind: Report, software: bool, wifi: bool) -> Vec<Target> {
    let Some(origin) = &raw.handles.origin else {
        return vec![];
    };
    let mut l = Lister {
        raw,
        origin,
        out: vec![],
    };
    let named: Vec<&Place> = (raw.subjects().enumerate())
        .filter(|(i, _)| !matches!(kind, Report::Single(n) if n != *i))
        .flat_map(|(_, s)| match s {
            Subject::Finding(f) => &f.places,
            Subject::Incident(i) => &i.places,
        })
        .collect();
    l.processes(&named, software);
    l.services(&named, software);
    if software {
        for e in raw.handles.applications.iter().take(MOST_ENTRIES) {
            let guards = protective(&e.name) || protective(&e.exec);
            let actions = match (guards, e.enabled) {
                (false, true) => vec!["startup.disable"],
                (false, false) => vec!["startup.enable"],
                (true, _) => continue,
            };
            let on = if e.enabled { "enabled" } else { "disabled" };
            l.add(Real::Startup(e.path.clone()), &e.name, on.into(), actions);
        }
    }
    if wifi && raw.handles.wifi_tool {
        for k in raw.links.iter().filter(|k| k.kind == links::Kind::Wifi) {
            let real = Real::Wifi(k.name.clone());
            l.add(real, &k.name, "Wi-Fi".into(), vec!["wifi.power_save"]);
        }
    }
    let incidents = named_faults(raw, kind);
    for d in &raw.handles.devices {
        let faulty = incidents.contains(&(d.id.vendor, d.id.device));
        if faulty || matches!(kind, Report::Problems | Report::Crash) {
            let control = d.power.control.as_deref().unwrap_or_default();
            let detail = format!("PCI {}, runtime PM: {control}", d.bdf);
            l.add(d.into(), &device_name(d), detail, vec!["pci.runtime_pm"]);
        }
    }
    l.out
}

/// Models with a fault in what the report is about.
fn named_faults(raw: &Raw, kind: Report) -> HashSet<(u16, u16)> {
    (raw.subjects().enumerate())
        .filter(|(i, _)| !matches!(kind, Report::Single(n) if n != *i))
        .filter_map(|(_, s)| match s {
            Subject::Incident(i) => Some(&i.faults),
            Subject::Finding(_) => None,
        })
        .flatten()
        .filter_map(|f| f.hardware.as_ref()?.id)
        .map(|id| (id.vendor, id.device))
        .collect()
}

impl Lister<'_> {
    fn add(&mut self, real: Real, name: &str, detail: String, actions: Vec<&'static str>) {
        let pid = match &real {
            Real::Process(p) => Some(p.pid),
            _ => None,
        };
        self.out.push(Target {
            id: real.id(self.origin, &self.raw.handles.secrets),
            kind: real.kind(),
            name: name.into(),
            detail,
            pid,
            actions,
        });
    }

    fn processes(&mut self, named: &[&Place], all: bool) {
        let raw = self.raw;
        let mut wanted: Vec<u32> = (named.iter())
            .filter_map(|p| match p {
                Place::Process(pid) => Some(*pid),
                _ => None,
            })
            .collect();
        if all {
            let of = |r: &ksd_olcum::reading::Reading<f64>| r.get().unwrap_or_default();
            let measures: [&dyn Fn(&ProcInfo) -> f64; 4] = [
                &|p| f64::from(p.cpu_pct.get().unwrap_or_default()),
                &|p| p.mem_bytes as f64,
                &|p| of(&p.disk_read_bps) + of(&p.disk_write_bps),
                &|p| of(&p.net_rx_bps) + of(&p.net_tx_bps),
            ];
            for m in measures {
                // Threads of the kernel have no command line and take no change.
                let mut busy: Vec<_> = (raw.processes.iter())
                    .filter(|p| m(p) > 0.0 && !p.cmd.is_empty())
                    .collect();
                busy.sort_by(|a, b| m(b).total_cmp(&m(a)));
                wanted.extend(busy.iter().take(BUSIEST).map(|p| p.pid));
            }
        }
        let units: HashMap<u32, &ksd_olcum::units::Unit> = (raw.units.iter())
            .flat_map(|u| u.unit.pids.iter().map(|p| (*p, &u.unit)))
            .collect();
        let mut seen = HashSet::from([std::process::id()]);
        wanted.retain(|p| seen.insert(*p));
        for pid in wanted.into_iter().take(MOST_PROCESSES) {
            let Some(p) = raw.processes.iter().find(|p| p.pid == pid) else {
                continue;
            };
            let unit = units.get(&pid);
            let mut actions = vec!["process.inspect"];
            if !p.cmd.is_empty() {
                let name = unit.map_or("", |u| u.name.as_str());
                if weighable(name) {
                    actions.push("application.cpu_priority");
                }
                if raw.handles.disk_priorities && user_of(pid) == Some(raw.handles.user) {
                    actions.push("process.io_priority");
                }
            }
            let detail = unit.map(|u| u.name.clone()).unwrap_or_default();
            self.add(Real::Process(p.id()), &p.name, detail, actions);
        }
    }

    fn services(&mut self, named: &[&Place], all: bool) {
        let raw = self.raw;
        let scope = |user| match user {
            true => ServiceScope::User,
            false => ServiceScope::System,
        };
        let mut wanted: Vec<(String, ServiceScope)> = (named.iter())
            .filter_map(|p| match p {
                Place::Unit { name, user } => Some((name.clone(), scope(*user))),
                _ => None,
            })
            .collect();
        if all {
            let failed = raw.services.iter().filter(|s| s.active == "failed");
            wanted.extend(failed.map(|s| (s.name.clone(), s.scope.clone())));
            let mut busy: Vec<_> = (raw.units.iter())
                .filter(|u| u.unit.is_service() && !u.unit.pids.is_empty())
                .collect();
            busy.sort_by(|a, b| {
                let cpu = |u: &ksd_teshis::evidence::UnitUse| u.cpu_pct.unwrap_or_default();
                (cpu(b).total_cmp(&cpu(a))).then_with(|| b.unit.memory.cmp(&a.unit.memory))
            });
            let of = busy
                .iter()
                .map(|u| (u.unit.name.clone(), scope(u.unit.is_user())));
            wanted.extend(of);
        }
        let mut seen: Vec<&(String, ServiceScope)> = Vec::new();
        for w in &wanted {
            if w.0.ends_with(".service") && !seen.contains(&w) && seen.len() < MOST_SERVICES {
                seen.push(w);
            }
        }
        for (name, scope) in seen {
            let known = raw
                .services
                .iter()
                .find(|s| s.name == *name && s.scope == *scope);
            let Some(known) = known else { continue };
            let file = raw.handles.files[usize::from(*scope == ServiceScope::User)].get(name);
            let mut actions = vec!["service.inspect"];
            if !critical(name) && !protective(name) {
                if known.active == "active" || known.active == "activating" {
                    actions.extend(["service.stop", "service.restart", "service.limits"]);
                    actions.push("application.cpu_priority");
                } else {
                    actions.push("service.start");
                }
                match file.map(String::as_str) {
                    Some("enabled") => actions.push("startup.disable"),
                    Some("disabled") => actions.push("startup.enable"),
                    _ => {}
                }
            }
            let kind = match scope {
                ServiceScope::System => "system",
                ServiceScope::User => "user",
            };
            let detail = format!("{kind}, {}: {}", known.active, known.description);
            let real = Real::Service {
                name: name.clone(),
                scope: scope.clone(),
            };
            self.add(real, name, detail, actions);
        }
    }
}

/// Units whose share of the processor can be changed: services and what the
/// desktop started as an application, but nothing the session consists of.
pub fn weighable(unit: &str) -> bool {
    let app = unit.starts_with("app-") && unit.ends_with(".scope");
    (app || unit.ends_with(".service")) && !critical(unit) && !protective(unit)
}

#[cfg(test)]
#[path = "targets_tests.rs"]
mod tests;
