//! A measurement made for one report: it runs for the time asked for, once a
//! second, and ends.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ksd_olcum::cpu_temp::{self, CpuTemp};
use ksd_olcum::disks::DiskCollector;
use ksd_olcum::gpu::{Depth, GpuCollector, GpuInfo};
use ksd_olcum::interfaces::Interfaces;
use ksd_olcum::network::{NetworkCollector, NetworkSample, all_pids};
use ksd_olcum::processes::{ProcId, ProcInfo, ProcessScanner};
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::sleep::Sleep;
use ksd_olcum::system::SystemSummary;
use ksd_olcum::udp::{PacketCounter, Rates, Split};
use ksd_olcum::wifi::WifiCollector;
use ksd_olcum::{Snapshot, cpu, memory, sampler};

use crate::doc::{Stat, Unit};
use crate::gather::{Progress, Stop};

const EVERY: Duration = Duration::from_secs(1);
/// Reading every connection costs more than all the rest together, and the
/// rates cover the whole time in between anyway.
const NETWORK_EVERY: u32 = 10;
/// Temperatures and the load of the cards change slowly or cost more to read.
const SLOW_EVERY: u32 = 3;

/// Values of one quantity, or why there are none.
#[derive(Clone, Debug)]
pub struct Series {
    pub key: String,
    pub unit: Unit,
    pub stat: Result<Stat, Why>,
}

/// Samples by quantity, in the order they were first seen.
#[derive(Default)]
struct Log(Vec<(String, Unit, Vec<f64>, Why)>);

impl Log {
    fn add(&mut self, key: impl Into<String>, unit: Unit, value: Result<f64, Why>) {
        let key = key.into();
        let i = match self.0.iter().position(|s| s.0 == key) {
            Some(i) => i,
            None => {
                self.0.push((key, unit, Vec::new(), Why::NoBaseline));
                self.0.len() - 1
            }
        };
        match value {
            Ok(v) => self.0[i].2.push(v),
            Err(w) => self.0[i].3 = w,
        }
    }

    fn done(self) -> Vec<Series> {
        self.0
            .into_iter()
            .map(|(key, unit, values, why)| Series {
                key,
                unit,
                stat: Stat::of(values).ok_or(why),
            })
            .collect()
    }
}

fn value<T: Copy + Into<f64>>(r: &Reading<T>) -> Result<f64, Why> {
    r.get()
        .map(Into::into)
        .ok_or(r.why().unwrap_or(Why::NoBaseline))
}

/// What is measured the same way for the open window and for a report.
pub struct Measured {
    pub system: SystemSummary,
    pub gpus: Vec<GpuInfo>,
    pub processes: Vec<ProcInfo>,
    pub network: Arc<NetworkSample>,
    pub split: Option<Split>,
    pub series: Vec<Series>,
    /// Seconds since 1970 at the start.
    pub from: f64,
    pub secs: f64,
}

pub fn run(seconds: u32, gpu: bool, progress: &Progress) -> Result<Measured, Stop> {
    let from = ksd_olcum::journal::now();
    let mut sleep = Sleep::default();
    sleep.noticed();
    let mut log = Log::default();
    let mut disks = DiskCollector::default();
    let mut nets = Interfaces::default();
    let mut link = Interfaces::default();
    let mut network = NetworkCollector::new();
    let mut scanner = ProcessScanner::new();
    let mut packets = PacketCounter::default();
    let mut cards = gpu.then(GpuCollector::init);
    let temp = CpuTemp::find();

    disks.collect();
    nets.collect();
    scanner.scan(true);
    let mut cores = cpu::read();
    let cores_first = cpu::read();
    network.sample();
    link.collect();
    packets.collect();
    let started = Instant::now();
    let mut traffic = Traffic {
        at: Some(started),
        ..Traffic::default()
    };

    // A look right after the last one would cover some milliseconds only.
    let (mut last_disks, mut last_nets) = (Vec::new(), Vec::new());

    for n in 1..=seconds.max(1) {
        while started.elapsed() < EVERY * n {
            if progress.cancelled() {
                return Err(Stop::Cancelled);
            }
            thread::sleep(
                Duration::from_millis(50).min((EVERY * n).saturating_sub(started.elapsed())),
            );
        }
        if sleep.noticed() {
            return Err(Stop::Slept);
        }
        progress.set(n as f32 / seconds.max(1) as f32);
        let now = cpu::read();
        log.add("cpu.load", Unit::Percent, load(&now, &cores));
        cores = now;
        add_memory(&mut log);
        last_disks = disks.collect();
        for d in &last_disks {
            let key = |what: &str| format!("disk.{}.{what}", short(&d.name));
            log.add(key("read"), Unit::BytesPerSec, value(&d.read_bps));
            log.add(key("write"), Unit::BytesPerSec, value(&d.write_bps));
            let busy = value(&d.busy_share).map(|v| v * 100.0);
            log.add(key("busy"), Unit::Percent, busy);
            // Without a request there is no time to answer.
            if let Ok(ms) = value(&d.latency_ms) {
                log.add(key("latency"), Unit::Ms, Ok(ms));
            }
        }
        last_nets = nets.collect();
        for i in &last_nets {
            log.add(
                format!("net.{}.received", i.name),
                Unit::BytesPerSec,
                Ok(i.rx_bps),
            );
            log.add(
                format!("net.{}.sent", i.name),
                Unit::BytesPerSec,
                Ok(i.tx_bps),
            );
        }
        if n % SLOW_EVERY == 1 || n == seconds {
            log.add("cpu.temperature", Unit::Celsius, value(&temp.read()));
            if let Some(c) = &mut cards {
                add_cards(&mut log, &c.sample(&all_pids, Depth::Load));
            }
        }
        if n % NETWORK_EVERY == 0 || n == seconds {
            traffic.add(network.sample(), link.collect(), &mut packets);
        }
    }

    let secs = started.elapsed().as_secs_f64();
    let mut processes = scanner.scan(true);
    for p in &mut processes {
        traffic.give(p);
    }
    let mut wifi = WifiCollector::new();
    let mut system = SystemSummary::look(
        last_nets,
        (temp.read(), temp.limit(&cpu_temp::model())),
        wifi.collect(),
        last_disks,
    );
    if let (Ok(now), Ok(first)) = (cpu::read(), cores_first) {
        system.per_core = now.since(&first);
        system.cpu_total = mean(&system.per_core);
    }
    Ok(Measured {
        gpus: cards
            .as_mut()
            .map_or_else(Vec::new, |c| c.sample(&all_pids, Depth::Limits)),
        split: traffic.split(),
        network: Arc::new(traffic.last.unwrap_or_default()),
        system,
        processes,
        series: log.done(),
        from,
        secs,
    })
}

/// What the open window has already measured, without measuring anything.
pub fn of_window(s: &Snapshot) -> Measured {
    let mut log = Log::default();
    let h = &s.history;
    let mut all = |key: String, unit, values: &mut dyn Iterator<Item = f64>| {
        for v in values {
            log.add(key.clone(), unit, Ok(v));
        }
    };
    all(
        "cpu.load".into(),
        Unit::Percent,
        &mut h.cpu_total.iter().map(|v| f64::from(*v)),
    );
    let total = s.system.ram_total as f64;
    let used = h.ram_used_pct.iter().map(|v| f64::from(*v) / 100.0 * total);
    all("memory.used".into(), Unit::Bytes, &mut used.into_iter());
    if s.system.swap_total > 0 {
        let used = s.system.swap_used as f64;
        all("swap.used".into(), Unit::Bytes, &mut std::iter::once(used));
    }
    let sorted = |m: &HashMap<String, VecDeque<f64>>| {
        let mut v: Vec<_> = m.iter().map(|(k, q)| (k.clone(), q.clone())).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    for (lists, what) in [(&h.disk_read_bps, "read"), (&h.disk_write_bps, "write")] {
        for (name, q) in sorted(lists) {
            all(
                format!("disk.{}.{what}", short(&name)),
                Unit::BytesPerSec,
                &mut q.into_iter(),
            );
        }
    }
    for (lists, what) in [(&h.net_rx_bps, "received"), (&h.net_tx_bps, "sent")] {
        for (name, q) in sorted(lists) {
            all(
                format!("net.{name}.{what}"),
                Unit::BytesPerSec,
                &mut q.into_iter(),
            );
        }
    }
    for (g, q) in s.gpus.iter().zip(&h.gpu_util) {
        all(
            format!("gpu.{}.load", g.address),
            Unit::Percent,
            &mut q.iter().map(|v| f64::from(*v)),
        );
    }
    log.add(
        "cpu.temperature",
        Unit::Celsius,
        value(&s.system.cpu_temp_c),
    );
    for g in &s.gpus {
        let key = format!("gpu.{}.load", g.address);
        if let Err(why) = value(&g.util_pct) {
            log.add(key, Unit::Percent, Err(why));
        }
    }
    let secs = h.cpu_total.len() as f64 * s.sample_interval_ms as f64 / 1000.0;
    Measured {
        system: s.system.clone(),
        gpus: s.gpus.clone(),
        processes: s.processes.to_vec(),
        network: s.network.clone(),
        split: s.network.status.get().map(|()| s.split),
        series: log.done(),
        from: ksd_olcum::journal::now() - secs,
        secs,
    }
}

fn load(now: &Result<cpu::Cores, Why>, before: &Result<cpu::Cores, Why>) -> Result<f64, Why> {
    match (now, before) {
        (Ok(now), Ok(before)) => Ok(f64::from(mean(&now.since(before)))),
        (Err(w), _) | (_, Err(w)) => Err(*w),
    }
}

fn mean(v: &[f32]) -> f32 {
    v.iter().sum::<f32>() / v.len().max(1) as f32
}

fn add_memory(log: &mut Log) {
    match memory::read() {
        Ok(m) => {
            let used = m.total.saturating_sub(m.available) as f64;
            log.add("memory.used", Unit::Bytes, Ok(used));
            if m.swap_total > 0 {
                log.add("swap.used", Unit::Bytes, Ok(m.swap_used() as f64));
            }
        }
        Err(w) => log.add("memory.used", Unit::Bytes, Err(w)),
    }
}

fn add_cards(log: &mut Log, cards: &[GpuInfo]) {
    for g in cards {
        let key = |what: &str| format!("gpu.{}.{what}", g.address);
        log.add(key("load"), Unit::Percent, value(&g.util_pct));
        let used = g.mem_used.map(|v| v as f64);
        log.add(key("memory"), Unit::Bytes, value(&used));
    }
}

fn short(disk: &str) -> &str {
    disk.trim_start_matches("/dev/")
}

/// Network use over the whole measurement, from looks some seconds apart.
#[derive(Default)]
struct Traffic {
    bytes: HashMap<ProcId, (f64, f64)>,
    split: Split,
    secs: f64,
    at: Option<Instant>,
    last: Option<NetworkSample>,
}

impl Traffic {
    fn add(
        &mut self,
        sample: NetworkSample,
        link: Vec<ksd_olcum::system::NetInfo>,
        packets: &mut PacketCounter,
    ) {
        let now = Instant::now();
        let secs = self
            .at
            .replace(now)
            .map_or(0.0, |t| (now - t).as_secs_f64());
        let part = sampler::traffic(&link, &sample, packets.collect());
        let add = |sum: &mut Rates, r: Rates| {
            sum.rx_bps += r.rx_bps * secs;
            sum.tx_bps += r.tx_bps * secs;
        };
        add(&mut self.split.tcp, part.tcp);
        add(&mut self.split.udp, part.udp);
        add(&mut self.split.other, part.other);
        self.secs += secs;
        for (id, u) in &sample.processes {
            let b = self.bytes.entry(*id).or_default();
            b.0 += u.rx_bps * secs;
            b.1 += u.tx_bps * secs;
        }
        self.last = Some(sample);
    }

    fn give(&self, p: &mut ProcInfo) {
        let Some(last) = &self.last else { return };
        // The disk counters need the same access right as the sockets.
        let readable = p.disk_read_bps.why() != Some(Why::PermissionDenied);
        let (rx, tx, partial) = last.process(p.id(), readable);
        let bytes = self.bytes.get(&p.id());
        let mean = |r: Reading<f64>, pick: fn(&(f64, f64)) -> f64| {
            r.map(|_| bytes.map_or(0.0, pick) / self.secs)
        };
        p.net_rx_bps = mean(rx, |b| b.0);
        p.net_tx_bps = mean(tx, |b| b.1);
        p.net_partial = partial;
    }

    fn split(&self) -> Option<Split> {
        self.last.as_ref()?.status.get()?;
        let mean = |r: Rates| Rates {
            rx_bps: r.rx_bps / self.secs,
            tx_bps: r.tx_bps / self.secs,
        };
        Some(Split {
            tcp: mean(self.split.tcp),
            udp: mean(self.split.udp),
            other: mean(self.split.other),
        })
    }
}

#[cfg(test)]
#[path = "meter_tests.rs"]
mod tests;
