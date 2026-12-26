//! Everything a report can contain, read once. Kinds of reports, languages and
//! formats are made from it without measuring again.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;

use ksd_olcum::battery::{self, BatteryInfo};
use ksd_olcum::cpu_info::{self, CpuState};
use ksd_olcum::dns::DnsServer;
use ksd_olcum::faults::{self, Faults};
use ksd_olcum::gpu::{Depth, GpuCollector, GpuInfo};
use ksd_olcum::health::{self, Health};
use ksd_olcum::latency::Latency;
use ksd_olcum::links::{self, Link};
use ksd_olcum::network::{NetworkSample, all_pids};
use ksd_olcum::processes::ProcInfo;
use ksd_olcum::reading::Why;
use ksd_olcum::sensors::{self, Chip};
use ksd_olcum::services::{self, ServiceInfo};
use ksd_olcum::system::SystemSummary;
use ksd_olcum::udp::Split;
use ksd_olcum::{Snapshot, disks, journal, records, units, usb};
use ksd_teshis::crash::{self, Analysis};
use ksd_teshis::evidence::{Stalls, UnitUse};
use ksd_teshis::incidents::{self, Incident};
use ksd_teshis::setup::Notes;
use ksd_teshis::{Evidence, Options, Report, diagnose, observe};

use crate::doc::{Method, Stat, Unit};
use crate::history;
use crate::meter::{self, Measured, Series};
use crate::privacy::Identity;
use crate::targets::Handles;

/// What a look without a window takes: rates need some time to pass.
pub const BRIEF: u32 = 3;
/// A diagnosis the user asked for is worth a report for so many seconds.
const KEPT: f64 = 900.0;
/// After this many seconds a diagnosis tells what was, not what is.
pub const OLD: f64 = 120.0;

#[derive(Default)]
pub struct Plan {
    /// Measured for the report over this many seconds; `None` takes what the
    /// window has.
    pub seconds: Option<u32>,
    /// Also send small packets to the router, the name servers and one server
    /// in use. Never a speed test.
    pub latency: bool,
    /// How far back the log is read.
    pub log_secs: f64,
    /// The user has not switched the graphics cards off.
    pub gpu: bool,
    pub window: Option<Window>,
}

/// What an open window has already measured.
pub struct Window {
    pub snapshot: Arc<Snapshot>,
    /// The diagnosis on screen, and whether the user asked for it.
    pub report: Option<(Report, bool)>,
}

/// Lets the window show how far it is, and end it.
#[derive(Default)]
pub struct Progress {
    cancel: AtomicBool,
    done: AtomicU32,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Share of the measurement, 0..1.
    pub fn done(&self) -> f32 {
        f32::from_bits(self.done.load(Ordering::Relaxed))
    }

    pub(crate) fn set(&self, share: f32) {
        self.done.store(share.to_bits(), Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    /// The computer slept meanwhile, so the averages would be of nothing.
    Slept,
}

/// Answers of machines in the network, when they were asked.
#[derive(Clone, Debug, Default)]
pub struct Answers {
    pub gateway: Option<Result<Latency, Why>>,
    pub internet: Option<Result<Latency, Why>>,
    pub dns: Vec<Result<DnsServer, Why>>,
}

pub struct Raw {
    pub method: Method,
    pub created: f64,
    pub from: f64,
    pub secs: f64,
    pub system: SystemSummary,
    pub series: Vec<Series>,
    pub processes: Vec<ProcInfo>,
    pub network: Arc<NetworkSample>,
    pub split: Option<Split>,
    pub links: Vec<Link>,
    pub answers: Answers,
    pub cpu: CpuState,
    pub gpus: Vec<GpuInfo>,
    pub chips: Vec<Chip>,
    pub health: Vec<(String, Result<Health, Why>)>,
    pub usb: Result<Vec<usb::Device>, Why>,
    pub battery: Option<BatteryInfo>,
    pub report: Option<Report>,
    pub units: Vec<UnitUse>,
    pub services: Vec<ServiceInfo>,
    pub incidents: Vec<Incident>,
    pub faults: Faults,
    /// Earlier starts, looked at apart from the period of the log.
    pub crash: Option<Analysis>,
    /// What the user saved and reported about the setup.
    pub notes: Notes,
    /// There are some, but they could not be read.
    pub notes_lost: bool,
    pub log_from: f64,
    pub log: Option<Why>,
    pub kernel_log: Option<Why>,
    pub identity: Identity,
    pub handles: Handles,
}

impl Raw {
    /// Findings first, then the errors of the log; what a report about a
    /// single one can be about.
    pub fn subjects(&self) -> impl Iterator<Item = Subject<'_>> {
        let findings = self.report.iter().flat_map(|r| &r.findings);
        findings
            .map(Subject::Finding)
            .chain(self.incidents.iter().map(Subject::Incident))
    }

    /// The diagnosis is too old to speak of this moment.
    pub fn old(&self) -> bool {
        (self.report.as_ref()).is_some_and(|r| self.created - r.taken.at >= OLD)
    }
}

#[derive(Clone, Copy)]
pub enum Subject<'a> {
    Finding(&'a ksd_teshis::Finding),
    Incident(&'a Incident),
}

/// Measures and reads; takes as long as the plan says and some seconds more.
pub fn gather(plan: Plan, progress: &Progress) -> Result<Raw, Stop> {
    // Right after its start the window does not know the programs yet.
    let kept =
        (plan.window.as_ref()).filter(|w| w.snapshot.ready && !w.snapshot.processes.is_empty());
    let (method, measured, report, evidence) = match (plan.seconds, kept) {
        (None, Some(w)) => {
            let known = match &w.report {
                Some((r, asked)) => {
                    let good = if *asked { KEPT } else { OLD };
                    (journal::now() - r.taken.at < good).then(|| r.clone())
                }
                None => None,
            };
            let (report, evidence) = match known {
                Some(r) => (Some(r), None),
                // What was found before may be over, so it is looked for anew.
                None => look(BRIEF, false, progress),
            };
            (
                Method::Window,
                meter::of_window(&w.snapshot),
                report,
                evidence,
            )
        }
        (seconds, _) => {
            let seconds = seconds.unwrap_or(BRIEF);
            let (measured, (report, evidence)) = thread::scope(|s| {
                let diagnosis = s.spawn(|| look(seconds, plan.latency, progress));
                let measured = meter::run(seconds, plan.gpu, progress);
                (measured, diagnosis.join().unwrap_or_default())
            });
            (Method::Timed, measured?, report, evidence)
        }
    };
    if progress.cancelled() {
        return Err(Stop::Cancelled);
    }
    progress.set(1.0);
    // Read afterwards, so that reading does not count as load of the computer.
    Ok(finish(&plan, method, measured, report, evidence))
}

fn look(seconds: u32, latency: bool, progress: &Progress) -> (Option<Report>, Option<Evidence>) {
    let options = Options {
        seconds,
        quick: !latency,
        ..Options::default()
    };
    // The observation knows only a flag of its own.
    let stop = AtomicBool::new(false);
    thread::scope(|s| {
        let run = s.spawn(|| observe(&options, &stop));
        while !run.is_finished() {
            if progress.cancelled() {
                stop.store(true, Ordering::Relaxed);
            }
            thread::sleep(std::time::Duration::from_millis(50));
        }
        let evidence = run.join().ok().flatten();
        (evidence.as_ref().map(diagnose), evidence)
    })
}

fn finish(
    plan: &Plan,
    method: Method,
    m: Measured,
    report: Option<Report>,
    evidence: Option<Evidence>,
) -> Raw {
    let now = journal::now();
    let log_from = now - plan.log_secs;
    let mut series = m.series;
    let mut answers = Answers::default();
    let names = m
        .system
        .disks
        .iter()
        .map(|d| (d.name.clone(), d.hardware.bus));
    let names: Vec<_> = names.collect();
    let mut peers = Vec::new();
    let mut unit_uses = None;
    if let Some(e) = evidence {
        if let (Method::Timed, Ok(p)) = (method, e.pressure) {
            add_waits(&mut series, p);
        }
        if plan.latency {
            answers.gateway = Some(e.net.gateway);
            answers.internet = Some(e.net.internet.map(|(_, l)| l));
            answers.dns = e.net.dns.into_iter().map(|(_, r)| r).collect();
        }
        let tail = e.net.tailscale.into_iter();
        peers.extend(tail.flat_map(|t| t.names));
        unit_uses = Some(e.units);
    }
    let gpu = plan.gpu && method == Method::Window;
    thread::scope(|s| {
        let log = s.spawn(move || read_log(log_from, now));
        let crash = s.spawn(|| crash::analyse(crash::read()));
        let health = s.spawn(move || {
            (names.into_iter())
                .filter(|(_, bus)| *bus != disks::Bus::Virtual)
                .map(|(d, _)| {
                    let h = health::read(d.trim_start_matches("/dev/"));
                    (d, h)
                })
                .collect::<Vec<_>>()
        });
        let units = s.spawn(move || unit_uses.unwrap_or_else(units_now));
        let cards =
            s.spawn(move || gpu.then(|| GpuCollector::init().sample(&all_pids, Depth::Sensors)));
        let handles = s.spawn(move || Handles::read(now));
        let usb = s.spawn(|| usb::devices().map(|(_, d)| d));
        let chips = sensors::read();
        let links = links::Links::default().collect();
        let cpu = cpu_info::read(m.system.logical_cores, None);
        let (incidents, faults, services, log, kernel_log) = log.join().unwrap_or_default();
        let notes = history::load(&history::path());
        Raw {
            method,
            created: now,
            from: m.from,
            secs: m.secs,
            gpus: cards.join().ok().flatten().unwrap_or(m.gpus),
            system: m.system,
            series,
            processes: m.processes,
            network: m.network,
            split: m.split,
            links,
            answers,
            cpu,
            chips,
            health: health.join().unwrap_or_default(),
            usb: usb.join().unwrap_or(Err(Why::ReadFailed)),
            battery: battery::collect(),
            report,
            units: units.join().unwrap_or_default(),
            services,
            incidents,
            faults,
            crash: crash.join().ok(),
            notes_lost: notes.is_err(),
            notes: notes.unwrap_or_default(),
            log_from,
            log,
            kernel_log,
            identity: Identity::read(peers),
            handles: handles.join().unwrap_or_default(),
        }
    })
}

/// Without a measurement of its own only what the units hold now is known.
fn units_now() -> Vec<UnitUse> {
    let found = units::scan();
    let mut details = units::details(&found.iter().collect::<Vec<_>>());
    (found.into_iter())
        .map(|unit| UnitUse {
            details: details.remove(&unit.name).unwrap_or_default(),
            unit,
            ..UnitUse::default()
        })
        .collect()
}

fn add_waits(series: &mut Vec<Series>, p: Stalls) {
    let waits = [
        ("wait.cpu", p.cpu.some),
        ("wait.memory", p.memory.full),
        ("wait.disk", p.io.some),
    ];
    series.extend(waits.map(|(key, share)| Series {
        key: key.into(),
        unit: Unit::Percent,
        stat: Stat::of([share * 100.0]).ok_or(Why::ReadFailed),
    }));
}

type LogRead = (
    Vec<Incident>,
    Faults,
    Vec<ServiceInfo>,
    Option<Why>,
    Option<Why>,
);

fn read_log(since: f64, now: f64) -> LogRead {
    let services = services::list();
    let (log, present, why) = match records::read(since) {
        Ok(log) => (log, records::present(), None),
        Err(why) => (
            records::Log {
                kernel: Some(why),
                ..Default::default()
            },
            records::Present::default(),
            Some(why),
        ),
    };
    let faults = faults::find(&log);
    let incidents = incidents::find(&log, &faults, &services, &present, now);
    (incidents, faults, services, why, log.kernel)
}
