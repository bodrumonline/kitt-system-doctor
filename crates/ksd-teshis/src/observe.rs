//! Collects evidence on the live machine.
//!
//! Runs only while called. Network probes go to the gateway, the configured
//! name servers and one internet server this machine already talks to.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ksd_olcum::disks::DiskCollector;
use ksd_olcum::latency::{self, Latency};
use ksd_olcum::network::{
    Connection, NetworkCollector, NetworkSample, UdpSocket, UnreadWatch, all_pids,
};
use ksd_olcum::processes::{ProcInfo, ProcessScanner};
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::units::{self, Unit};
use ksd_olcum::wifi::{WifiCollector, WifiCounters, WifiInfo};
use ksd_olcum::{
    cpu, cpu_info, cpu_temp, display, dns, faults, gpu, gpu_attribution, input, interfaces,
    journal, memory, pressure, records, route, udp,
};

use crate::evidence::{
    Cpu, Evidence, Flow, Link, MemoryUse, Net, Program, Source, SpeedTest, Stalls, Symptom, UnitUse,
};

/// Slow enough for a power-saving radio to sleep between two probes.
const LOOK_EVERY: Duration = Duration::from_millis(500);
const PROBE_EVERY: Duration = Duration::from_millis(500);
const DAY: f64 = 86_400.0;
/// Local discovery and time services; never the cause of a busy link.
const LOCAL_UDP_PORTS: [u16; 7] = [53, 67, 68, 123, 1900, 5353, 5355];

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub symptom: Symptom,
    /// When the symptom was seen; the last ten minutes when unset.
    pub period: Option<(f64, f64)>,
    pub seconds: u32,
    /// Internet server to probe instead of one already in use.
    pub target: Option<Ipv4Addr>,
    pub speed_test: SpeedTest,
    /// Leave out everything that sends packets, and look only briefly.
    pub quick: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            symptom: Symptom::General,
            period: None,
            seconds: 8,
            target: None,
            speed_test: SpeedTest::default(),
            quick: false,
        }
    }
}

impl Options {
    /// For the start page: this machine only, without a single packet.
    pub fn quick() -> Self {
        Self {
            seconds: 3,
            quick: true,
            ..Self::default()
        }
    }
}

/// Bytes per second from a speed test result in Mbit/s, with either decimal
/// separator.
pub fn parse_speed(mbit: &str) -> Option<f64> {
    let v: f64 = mbit.trim().replace(',', ".").parse().ok()?;
    (v.is_finite() && v > 0.0).then_some(v * 1e6 / 8.0)
}

/// `None` when `cancel` was set meanwhile.
pub fn observe(o: &Options, cancel: &AtomicBool) -> Option<Evidence> {
    let mut network = NetworkCollector::new();
    let mut scanner = ProcessScanner::new();
    let mut disks = DiskCollector::default();
    let mut wifi = WifiCollector::new();
    let mut gpus = gpu::GpuCollector::init();

    // A short look first, only to pick a server that is in use right now.
    network.sample();
    let target = if o.quick {
        None
    } else {
        wait(Duration::from_secs(1), cancel)?;
        let glance = network.sample();
        o.target.or_else(|| busiest_server(&glance))
    };
    let quick = o.quick;
    let route = target.map_or_else(route::out, route::to);
    let gateway = route.as_ref().ok().and_then(|r| r.gateway);
    let interface = route.as_ref().ok().map(|r| r.interface.clone());

    let probes = (o.seconds * 1000 / PROBE_EVERY.as_millis() as u32).max(4);
    let ping = |to: Option<Ipv4Addr>, after: Duration| {
        thread::spawn(move || match (quick, to) {
            (true, _) => Err(Why::NotAsked),
            (_, None) => Err(Why::NoTarget),
            (_, Some(to)) => {
                thread::sleep(after);
                probe(to, probes, PROBE_EVERY)
            }
        })
    };
    // Never both at once: the first packet would wake a sleeping radio for the
    // second, and which of the two looks slow would be left to chance.
    let to_gateway = ping(gateway, Duration::ZERO);
    let to_internet = ping(target, PROBE_EVERY / 2);

    scanner.scan(true);
    let units_before: HashMap<String, Unit> = units::scan()
        .into_iter()
        .map(|u| (u.path.clone(), u))
        .collect();
    let cores_before = cpu::read();
    let stalls_before = pressure::read();
    let memory_before = memory::read();
    let wifi_before = wifi.collect();
    disks.collect();
    let started = Instant::now();
    let link_before = interface.as_deref().map(interfaces::bytes);
    // The baseline for the rates, as close to the link counters as possible.
    let net_start = Instant::now();
    network.sample();

    let mut unread = UnreadWatch::new();
    let mut gpu_load: HashMap<String, Vec<f32>> = HashMap::new();
    let cpu_temp = cpu_temp::CpuTemp::find();
    let logical = cores_before.as_ref().map_or(0, cpu::Cores::count);
    let clocks_before = cpu_info::read(logical, None);
    let mut heat = Vec::new();
    let mut fastest = Vec::new();
    for i in 0..o.seconds.saturating_mul(1000) / LOOK_EVERY.as_millis() as u32 {
        wait(LOOK_EVERY, cancel)?;
        unread.look();
        // Both change with the load, so they are read while it is measured.
        heat.extend(cpu_temp.read().get());
        let clocks = cpu_info::read(logical, Some(clocks_before.info.clone()));
        fastest.extend(clocks.mhz.iter().filter_map(Reading::get).max());
        if i % 2 == 1 {
            for g in gpus.sample(&all_pids, gpu::Depth::Load) {
                gpu_load
                    .entry(g.address)
                    .or_default()
                    .extend(g.util_pct.get());
            }
        }
    }

    let sample = network.sample();
    let link_after = interface.as_deref().map(interfaces::bytes);
    let link_secs = net_start.elapsed().as_secs_f64();
    let secs = started.elapsed().as_secs_f64();
    let disks = disks.collect();
    let wifi_after = wifi.collect();
    let cores = match (cpu::read(), cores_before) {
        (Ok(now), Ok(before)) => now.since(&before),
        _ => Vec::new(),
    };
    let throttled_before = clocks_before.throttled.get().unwrap_or(0);
    let cpu = Cpu {
        cores,
        temp_c: match mean(heat.iter().copied().map(f64::from)) {
            Some(t) => Reading::new(t as f32, "hwmon"),
            None => cpu_temp.read(),
        },
        peak_c: heat.iter().copied().max_by(f32::total_cmp),
        limit: cpu_temp.limit(&cpu_temp::model()),
        throttled: cpu_info::read(logical, Some(clocks_before.info.clone()))
            .throttled
            .map(|now| now.saturating_sub(throttled_before)),
        fastest_mhz: mean(fastest.into_iter().map(f64::from)),
        base_mhz: clocks_before.info.base_mhz,
    };
    let stalls = stalls_before.and_then(|b| {
        let n = pressure::read()?;
        Ok(Stalls {
            cpu: n.cpu.since(b.cpu, secs),
            memory: n.memory.since(b.memory, secs),
            io: n.io.since(b.io, secs),
        })
    });
    let memory = memory_before.and_then(|b| {
        let now = memory::read()?;
        let rate = |now: u64, old: u64| now.saturating_sub(old) as f64 / secs;
        Ok(MemoryUse {
            now,
            swap_in_bps: rate(now.swapped_in, b.swapped_in),
            swap_out_bps: rate(now.swapped_out, b.swapped_out),
        })
    });
    let procs = scanner.scan(true);
    let mut gpus = gpus.sample(&all_pids, gpu::Depth::Limits);
    // The cards report the load of a moment; work with short gaps needs more.
    for g in &mut gpus {
        let seen = gpu_load.get(&g.address).filter(|v| v.len() > 1);
        if let (Some(v), Reading::Value { value, .. }) = (seen, &mut g.util_pct) {
            *value = v.iter().sum::<f32>() / v.len() as f32;
        }
    }
    let units_after = units::scan();
    let to_gateway = to_gateway.join().unwrap_or(Err(Why::ReadFailed));
    let to_internet = to_internet.join().unwrap_or(Err(Why::ReadFailed));
    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    // The rest is either history or disturbs the quiet between two probes.
    let now = journal::now();
    let period = o.period.unwrap_or((now - 600.0, now));
    let uptime = uptime();
    let events_since = (period.0 - DAY).min(now - uptime.min(DAY));
    let gateway_awake = thread::spawn(move || {
        if quick {
            return Err(Why::NotAsked);
        }
        probe(gateway.ok_or(Why::NoTarget)?, 40, Duration::from_millis(10))
    });
    let provider = thread::spawn(move || {
        let hop = *latency::hops(target?)
            .ok()?
            .last()
            .filter(|h| route::is_public(h.address))?;
        Some((hop, probe(hop.address, 5, Duration::from_millis(100)).ok()?))
    });
    let dns = thread::spawn(move || {
        let servers = if quick { Vec::new() } else { dns::servers() };
        let asked: Vec<_> = servers
            .into_iter()
            .take(3)
            .map(|s| {
                (
                    s,
                    thread::spawn(move || dns::ask(s, 3, Duration::from_secs(1))),
                )
            })
            .collect();
        asked
            .into_iter()
            .map(|(s, t)| (s, t.join().unwrap_or(Err(Why::ReadFailed))))
            .collect::<Vec<_>>()
    });
    let tailscale = thread::spawn(move || (!quick).then(|| route::tailscale().ok()).flatten());
    let events = thread::spawn(move || journal::events(events_since, now));
    let device_faults = thread::spawn(move || {
        let log = records::read_kernel(events_since)?;
        log.kernel.map_or_else(|| Ok(faults::find(&log)), Err)
    });
    let activity = thread::spawn(move || journal::activity(period.0, period.1));

    let programs = programs(&procs);
    let addresses = route::addresses();
    let link = interface.map(|name| {
        link(
            &name,
            link_before.zip(link_after),
            link_secs,
            &wifi_before,
            &wifi_after,
        )
    });
    let on_link = |c: &&Connection| {
        !c.same_host
            && link
                .as_ref()
                .is_some_and(|l| addresses.get(&c.local.ip()) == Some(&l.name))
    };
    let not_tcp = link.as_ref().map_or_else(Default::default, |l| {
        let known = |r: &Reading<f64>| r.get().unwrap_or(0.0);
        udp::not_tcp(
            known(&l.rx_bps),
            known(&l.tx_bps),
            sample.connections.iter().filter(on_link),
        )
    });
    let units = unit_uses(units_after, &units_before, &sample, secs);
    let pids: Vec<u32> = procs.iter().map(|p| p.pid).collect();
    let gpu_memory = gpu_attribution::memory_by_process(&pids)
        .into_iter()
        .map(|m| (m.pid, m.address, m.bytes))
        .collect();
    let mice = input::mice();
    let mouse_battery = match mice.as_deref() {
        Ok([m, ..]) => input::battery(&m.name),
        _ => Reading::Unmeasured(Why::NoTarget),
    };
    let gateway_awake = gateway_awake.join().unwrap_or(Err(Why::ReadFailed));

    Some(Evidence {
        symptom: o.symptom,
        at: now,
        period,
        observed_secs: secs,
        uptime_secs: uptime,
        cpu,
        pressure: stalls,
        memory,
        gpus,
        gpu_memory,
        disks,
        programs,
        units,
        events: events.join().unwrap_or(Err(Why::ReadFailed)),
        faults: device_faults.join().unwrap_or(Err(Why::ReadFailed)),
        activity: activity.join().unwrap_or(Err(Why::ReadFailed)),
        mice,
        mouse_battery,
        net: Net {
            route,
            link,
            gateway: to_gateway,
            gateway_awake,
            internet: to_internet.and_then(|l| Ok((target.ok_or(Why::NoTarget)?, l))),
            provider: provider.join().ok().flatten(),
            dns: dns.join().unwrap_or_default(),
            flows: flows(&sample, &unread, &addresses),
            not_tcp,
            udp_holders: udp_holders(&sample, |_| true),
            quic: udp_holders(&sample, |u| u.remote.is_some_and(|r| r.port() == 443)),
            tailscale: tailscale.join().ok().flatten(),
            speed_test: o.speed_test,
        },
    })
}

fn mean(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (sum, n) = values.fold((0.0, 0), |(s, n), v| (s + v, n + 1));
    (n > 0).then(|| sum / f64::from(n))
}

fn wait(time: Duration, cancel: &AtomicBool) -> Option<()> {
    let end = Instant::now() + time;
    while Instant::now() < end {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
    }
    Some(())
}

fn probe(target: Ipv4Addr, count: u32, every: Duration) -> Result<Latency, Why> {
    match latency::ping(target, count, every) {
        Ok(Some(l)) => Ok(l),
        Ok(None) => Err(Why::TimedOut),
        Err(e) => Err(Why::from(&e)),
    }
}

fn uptime() -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split(' ').next()?.parse().ok())
        .unwrap_or(0.0)
}

/// The internet server with the most traffic, or any that is connected.
fn busiest_server(s: &NetworkSample) -> Option<Ipv4Addr> {
    s.connections
        .iter()
        .filter_map(|c| match c.remote.ip() {
            IpAddr::V4(ip) if route::is_public(ip) => Some((ip, c.rx_bps + c.tx_bps)),
            _ => None,
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(ip, _)| ip)
}

type Bytes = Result<(u64, u64), Why>;

fn link(
    name: &str,
    bytes: Option<(Bytes, Bytes)>,
    secs: f64,
    wifi_before: &HashMap<String, WifiInfo>,
    wifi_after: &HashMap<String, WifiInfo>,
) -> Link {
    let rate = |pick: fn(&(u64, u64)) -> u64| match &bytes {
        Some((Ok(before), Ok(after))) => Reading::new(
            pick(after).saturating_sub(pick(before)) as f64 / secs,
            "/proc/net/dev",
        ),
        Some((Err(w), _) | (_, Err(w))) => Reading::Unmeasured(*w),
        None => Reading::Unmeasured(Why::NoTarget),
    };
    let (rx_bps, tx_bps) = (rate(|b| b.0), rate(|b| b.1));
    let wifi = wifi_after.get(name).cloned();
    let counters = wifi_before
        .get(name)
        .zip(wifi.as_ref())
        .map(|(b, a)| (b.counters, a.counters));
    Link {
        name: name.to_string(),
        rx_bps,
        tx_bps,
        repeated: counters.and_then(|(b, a)| repeated(b, a)),
        channel_busy: counters.and_then(|(b, a)| channel_busy(b, a)),
        wifi,
    }
}

fn repeated(before: WifiCounters, after: WifiCounters) -> Option<f64> {
    let change =
        |f: fn(&WifiCounters) -> Option<u32>| Some(f64::from(f(&after)?.checked_sub(f(&before)?)?));
    // Some drivers have the counter but never raise it.
    after.retries.filter(|r| *r > 0)?;
    let sent = change(|c| c.sent)?;
    (sent >= 50.0).then_some((change(|c| c.retries)? + change(|c| c.failed)?) / sent)
}

fn channel_busy(before: WifiCounters, after: WifiCounters) -> Option<f64> {
    let change = |f: fn(&WifiCounters) -> Option<u64>| f(&after)?.checked_sub(f(&before)?);
    let active = change(|c| c.channel_active_ms)?;
    // Less is a glimpse from a scan, not a measurement of this period.
    (active >= 1000).then(|| change(|c| c.channel_busy_ms).map(|b| b as f64 / active as f64))?
}

fn programs(procs: &[ProcInfo]) -> HashMap<u32, Program> {
    let cores = thread::available_parallelism().map_or(1, usize::from) as f64;
    let mut out: HashMap<u32, Program> = procs
        .iter()
        .map(|p| {
            let disk = p.disk_read_bps.get().zip(p.disk_write_bps.get());
            let program = Program {
                parent: p.parent,
                name: p.name.clone(),
                cmd: p.cmd.clone(),
                cpu_pct: p.cpu_pct.get().map_or(0.0, |v| f64::from(v) * cores),
                thread_pct: None,
                memory: p.mem_bytes,
                disk_bps: disk.map(|(r, w)| r + w),
            };
            (p.pid, program)
        })
        .collect();
    let mut busy: Vec<(u32, f64)> = out
        .iter()
        .filter(|(_, p)| p.cpu_pct >= 80.0)
        .map(|(pid, p)| (*pid, p.cpu_pct))
        .collect();
    busy.sort_by(|a, b| b.1.total_cmp(&a.1));
    let watchers: Vec<_> = busy
        .into_iter()
        .take(4)
        .map(|(pid, _)| {
            (
                pid,
                thread::spawn(move || cpu::busiest_thread(pid, Duration::from_millis(800))),
            )
        })
        .collect();
    for (pid, w) in watchers {
        if let (Ok(Some(pct)), Some(p)) = (w.join(), out.get_mut(&pid)) {
            p.thread_pct = Some(pct.into());
        }
    }
    out
}

fn unit_uses(
    after: Vec<Unit>,
    before: &HashMap<String, Unit>,
    net: &NetworkSample,
    secs: f64,
) -> Vec<UnitUse> {
    let details = units::details(&after.iter().collect::<Vec<_>>());
    // The desktop can spread one application over several scopes, so its
    // processes are judged together.
    let mut orphaned: HashMap<u32, Vec<u32>> = HashMap::new();
    for u in &after {
        if let Some(p) = u.launched_pid()
            && !std::fs::exists(format!("/proc/{p}")).unwrap_or(true)
        {
            orphaned.entry(p).or_default().extend(&u.pids);
        }
    }
    let mut out: Vec<UnitUse> = after
        .into_iter()
        .map(|unit| {
            let old = before.get(&unit.path).and_then(|u| u.cpu_us);
            let hits = before.get(&unit.path).and_then(|u| u.limit_hits);
            UnitUse {
                limit_hits: unit
                    .limit_hits
                    .zip(hits)
                    .map_or(0, |(now, old)| now.saturating_sub(old)),
                cpu_pct: unit
                    .cpu_us
                    .zip(old)
                    .map(|(now, old)| now.saturating_sub(old) as f64 / secs / 1e4),
                details: details.get(&unit.name).cloned().unwrap_or_default(),
                connections: 0,
                net_bps: 0.0,
                on_display: orphaned
                    .get(&unit.launched_pid().unwrap_or(0))
                    .and_then(|pids| Some(!display::connected(pids).ok()?.is_empty())),
                unit,
            }
        })
        .collect();
    for c in &net.connections {
        let Some(path) = &c.cgroup else { continue };
        if let Some(u) = out.iter_mut().find(|u| {
            path.strip_prefix(&u.unit.path)
                .is_some_and(|r| r.is_empty() || r.starts_with('/'))
        }) {
            u.connections += 1;
            u.net_bps += c.rx_bps + c.tx_bps;
        }
    }
    out
}

fn source(process: &Reading<ksd_olcum::processes::ProcId>, cgroup: &Option<String>) -> Source {
    Source {
        pid: process.get().map(|id| id.pid),
        cgroup: cgroup.clone(),
    }
}

fn flows(
    s: &NetworkSample,
    unread: &UnreadWatch,
    addresses: &HashMap<IpAddr, String>,
) -> Vec<Flow> {
    let mut merged: HashMap<(Source, IpAddr), Flow> = HashMap::new();
    let mut busiest: HashMap<(Source, IpAddr), f64> = HashMap::new();
    for c in s.connections.iter().filter(|c| !c.same_host) {
        let key = (source(&c.process, &c.cgroup), c.remote.ip());
        let speed = c.rx_bps + c.tx_bps;
        let f = merged.entry(key.clone()).or_insert_with(|| Flow {
            source: key.0.clone(),
            remote: key.1,
            tunnel: addresses
                .get(&c.local.ip())
                .is_some_and(|i| route::is_tunnel(i)),
            rx_bps: 0.0,
            tx_bps: 0.0,
            health: c.health,
            unread_looks: unread.of(c),
        });
        f.rx_bps += c.rx_bps;
        f.tx_bps += c.tx_bps;
        let top = busiest.entry(key).or_insert(speed);
        if speed > *top {
            *top = speed;
            f.health = c.health;
            f.unread_looks = unread.of(c);
        }
    }
    let mut out: Vec<Flow> = merged.into_values().collect();
    out.sort_by(|a, b| (b.rx_bps + b.tx_bps).total_cmp(&(a.rx_bps + a.tx_bps)));
    out
}

fn udp_holders(s: &NetworkSample, wanted: impl Fn(&UdpSocket) -> bool) -> Vec<Source> {
    let mut seen = HashSet::new();
    s.udp
        .iter()
        .filter(|u| !u.local.ip().is_loopback() && !LOCAL_UDP_PORTS.contains(&u.local.port()))
        .filter(|u| wanted(u))
        .map(|u| source(&u.process, &u.cgroup))
        .filter(|u| u.pid.is_some() || u.cgroup.is_some())
        .filter(|u| seen.insert(u.clone()))
        .collect()
}

#[cfg(test)]
#[path = "observe_tests.rs"]
mod tests;
