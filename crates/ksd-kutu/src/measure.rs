//! Takes the measurements. Everything is read, nothing is asked of a device
//! that sleeps or could fall asleep.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use ksd_olcum::cpu_temp::CpuTemp;
use ksd_olcum::devices::{self, Device};
use ksd_olcum::disks::{Meter, Traffic};
use ksd_olcum::faults;
use ksd_olcum::gpu::{Depth, GpuCollector, GpuInfo};
use ksd_olcum::memory::{self, Memory};
use ksd_olcum::pressure::{self, Pressure};
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::records::{self, Record};
use ksd_olcum::setup::Part;
use ksd_olcum::sleep::{self, Sleep};
use ksd_olcum::tape::{
    self, CARDS, Card, DISKS, Disk, Event, Head, SLEEPERS, Sample, Value, Waits,
};
use ksd_olcum::{cpu, journal};

use crate::worker::Worker;

/// All sources are asked at once and get this long together.
const PATIENCE: Duration = Duration::from_secs(2);
/// The log is read with every second measurement.
const LOG_EVERY: u64 = 2;
/// A fault that repeats is noted once in this time; the log has the rest.
const REPEAT: f64 = 60.0;
const MOST_EVENTS: usize = 16;
const MIB: f64 = 1024.0 * 1024.0;

/// Seconds since 1970, and since the start of the kernel without sleep.
pub fn clocks() -> (f64, f64) {
    (journal::now(), sleep::up())
}

struct Basics {
    cpu: Value,
    memory: Result<Memory, Why>,
    waits: Waits,
    disks: Vec<Result<Traffic, Why>>,
}

#[derive(Default)]
struct Before {
    at: Option<Instant>,
    cores: Option<cpu::Cores>,
    pressure: Option<Pressure>,
}

pub struct Measure {
    n: u64,
    sleep: Sleep,
    disks: Vec<String>,
    cards: Vec<Part>,
    sleepers: Vec<Part>,
    basics: Worker<Basics>,
    heat: Worker<Value>,
    graphics: Vec<Worker<Card>>,
    power: Worker<String>,
    log: Worker<Result<Vec<Record>, Why>>,
    noted: Noted,
}

impl Measure {
    pub fn start() -> Self {
        let all = devices::list();
        let part = |d: &Device| Part {
            bdf: d.bdf.clone(),
            id: d.id,
            name: d.name.clone(),
        };
        let cards: Vec<Part> = (all.iter().filter(|d| d.graphics()))
            .take(CARDS)
            .map(part)
            .collect();
        let sleepers: Vec<Part> = (all.iter().filter(|d| devices::matters(d, &all)))
            .take(SLEEPERS)
            .map(part)
            .collect();
        let mut meter = Meter::find();
        meter.names.truncate(DISKS);
        let paths: Vec<String> = (sleepers.iter())
            .map(|p| format!("/sys/bus/pci/devices/{}/power/runtime_status", p.bdf))
            .collect();
        let since = sleep::up();
        Self {
            n: 0,
            sleep: Sleep::default(),
            disks: meter.names.clone(),
            basics: Worker::start(move || (meter, Before::default()), |(m, b)| basics(m, b)),
            heat: Worker::start(CpuTemp::find, |t| value(t.read())),
            graphics: (cards.iter())
                .map(|c| {
                    let bdf = c.bdf.clone();
                    Worker::start(move || GpuCollector::one(&bdf), card)
                })
                .collect(),
            power: Worker::start(move || paths, |p| p.iter().map(|p| state(p)).collect()),
            log: Worker::start(|| (), |_| records::kernel_errors(journal::now() - 30.0)),
            cards,
            sleepers,
            noted: Noted::since(since),
        }
    }

    pub fn head(&mut self) -> Head {
        self.log.ask();
        let log = self.log.answer(Instant::now() + PATIENCE);
        let (at, up) = clocks();
        Head {
            boot: faults::current_boot(),
            at,
            up,
            interval: tape::INTERVAL,
            memory: memory::read().map_or(0, |m| m.total >> 20),
            disks: self.disks.clone(),
            cards: self.cards.clone(),
            sleepers: self.sleepers.clone(),
            log: match log {
                None => Some(Why::TimedOut),
                Some(Err(why)) => Some(why),
                Some(Ok(_)) if journal::kernel_hidden() => Some(Why::PermissionDenied),
                Some(Ok(_)) => None,
            },
        }
    }

    pub fn take(&mut self) -> (Sample, Vec<Event>) {
        let until = Instant::now() + PATIENCE;
        let look = self.n.is_multiple_of(LOG_EVERY);
        self.basics.ask();
        self.heat.ask();
        self.power.ask();
        self.graphics.iter_mut().for_each(Worker::ask);
        if look {
            self.log.ask();
        }
        let (at, up) = clocks();
        let late = Err(Why::TimedOut);
        let basics = self.basics.answer(until).unwrap_or_else(|| Basics {
            cpu: late,
            memory: Err(Why::TimedOut),
            waits: waits(late),
            disks: vec![Err(Why::TimedOut); self.disks.len()],
        });
        let of = |f: fn(&Memory) -> u64| basics.memory.map(|m| (f(&m) as f64 / MIB) as f32);
        let sample = Sample {
            n: self.n,
            at,
            up,
            slept: self.sleep.noticed(),
            cpu: basics.cpu,
            celsius: self.heat.answer(until).unwrap_or(late),
            free: of(|m| m.available),
            swap: of(Memory::swap_used),
            waits: basics.waits,
            disks: basics.disks.into_iter().map(disk).collect(),
            cards: (self.graphics.iter_mut())
                .map(|w| w.answer(until).unwrap_or(all(late)))
                .collect(),
            power: (self.power.answer(until)).unwrap_or_else(|| "?".repeat(self.sleepers.len())),
        };
        self.n += 1;
        let records = look.then(|| self.log.answer(until)).flatten();
        let events = self
            .noted
            .pick(records.and_then(Result::ok).unwrap_or_default());
        (sample, events)
    }
}

fn value(r: Reading<f32>) -> Value {
    match r {
        Reading::Value { value, .. } => Ok(value),
        Reading::Unmeasured(why) => Err(why),
    }
}

fn state(path: &str) -> char {
    let word = fs::read_to_string(Path::new(path)).unwrap_or_default();
    tape::state(word.trim())
}

fn waits(v: Value) -> Waits {
    Waits {
        cpu: v,
        memory: v,
        memory_all: v,
        io: v,
        io_all: v,
    }
}

fn basics(meter: &mut Meter, before: &mut Before) -> Basics {
    let now = Instant::now();
    let secs = before.at.replace(now);
    let secs = secs.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
    let cores = cpu::read();
    let load = match (&cores, &before.cores) {
        (Err(why), _) => Err(*why),
        (Ok(now), Some(old)) => {
            let all = now.since(old);
            Ok(all.iter().sum::<f32>() / all.len().max(1) as f32)
        }
        _ => Err(Why::NoBaseline),
    };
    before.cores = cores.ok();
    let pressure = pressure::read();
    let share = match (pressure, before.pressure) {
        (Err(why), _) => waits(Err(why)),
        (Ok(p), Some(old)) if secs > 0.0 => {
            let pct = |v: f64| Ok((v * 100.0) as f32);
            let cpu = p.cpu.since(old.cpu, secs);
            let memory = p.memory.since(old.memory, secs);
            let io = p.io.since(old.io, secs);
            Waits {
                cpu: pct(cpu.some),
                memory: pct(memory.some),
                memory_all: pct(memory.full),
                io: pct(io.some),
                io_all: pct(io.full),
            }
        }
        _ => waits(Err(Why::NoBaseline)),
    };
    before.pressure = pressure.ok();
    Basics {
        cpu: load,
        memory: memory::read(),
        waits: share,
        disks: meter.read(secs),
    }
}

fn disk(t: Result<Traffic, Why>) -> Disk {
    let of = |f: fn(Traffic) -> f64| t.map(|t| f(t) as f32);
    Disk {
        busy: of(|t| t.busy * 100.0),
        wait: t.and_then(|t| t.wait_ms.map(|w| w as f32).ok_or(Why::NoTarget)),
        read: of(|t| t.read / MIB),
        written: of(|t| t.written / MIB),
    }
}

fn all(v: Value) -> Card {
    Card {
        load: v,
        memory: v,
        celsius: v,
        watts: v,
    }
}

fn card(c: &mut GpuCollector) -> Card {
    // The load of an Intel card is the sum over all programs; looking through
    // those costs more than everything else here.
    match c.sample(&Vec::new, Depth::Sensors).pop() {
        Some(info) => shown(&info),
        None => all(Err(Why::NotReported)),
    }
}

fn shown(g: &GpuInfo) -> Card {
    let used = g.mem_used.map(|b| (b as f64 / MIB) as f32);
    let mut out = Card {
        load: value(g.util_pct),
        memory: value(used),
        celsius: value(g.temp_c),
        watts: value(g.power_w),
    };
    let left_out = |v: &mut Value| {
        if *v != Err(Why::Asleep) {
            *v = Err(Why::NotAsked);
        }
    };
    if g.vendor == "Intel" {
        left_out(&mut out.load);
        left_out(&mut out.memory);
    } else if g.driver == "nvidia" {
        out = all(out.load);
        for v in [
            &mut out.load,
            &mut out.memory,
            &mut out.celsius,
            &mut out.watts,
        ] {
            left_out(v);
        }
    }
    out
}

/// Which messages of the kernel are on the tape already.
struct Noted {
    n: u64,
    up: f64,
    last: HashMap<String, f64>,
}

impl Noted {
    fn since(up: f64) -> Self {
        Self {
            n: 0,
            up,
            last: HashMap::new(),
        }
    }

    fn pick(&mut self, records: Vec<Record>) -> Vec<Event> {
        let mut out = Vec::new();
        let start = self.up;
        for r in records.into_iter().filter(|r| r.up > start) {
            self.up = self.up.max(r.up);
            // The same message with another count or time in it.
            let kind: String = r.text.chars().filter(|c| !c.is_ascii_digit()).collect();
            // Two graphics cards may write the same words.
            let kind = format!("{}{kind}", faults::line::bdf(&r.text).unwrap_or(""));
            let new = self.last.get(&kind).is_none_or(|t| r.up - t >= REPEAT);
            if new && out.len() < MOST_EVENTS {
                self.last.insert(kind, r.up);
                out.push(Event::new(self.n, r.at, r.up, &r.text));
                self.n += 1;
            }
        }
        let now = self.up;
        self.last.retain(|_, t| now - *t < REPEAT);
        out
    }
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
