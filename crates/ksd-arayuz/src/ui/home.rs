//! The start page: how the machine is doing right now, and who uses it.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use ksd_olcum::network::Usage;
use ksd_olcum::pressure::{self, Pressure};
use ksd_olcum::processes::{ProcId, ProcInfo};
use ksd_olcum::schedule::local_time;
use ksd_olcum::{cpu_temp, journal, udp};
use slint::{ModelRc, VecModel};

use crate::lang::{self, pct, t};
use crate::monitor::Snapshot;
use crate::ui::processes;
use crate::ui::widgets::{format_bps, format_bytes};
use crate::ui::{confirm, performance};
use crate::{HomeApp, HomeNet, HomeTile, MainWindow};

const ROWS: usize = 6;

/// Share of the last interval in which work had to wait, 0..1.
#[derive(Clone, Copy, Debug, Default)]
struct Waits {
    cpu: f64,
    memory: f64,
    io: f64,
}

#[derive(Default)]
pub struct State {
    /// 0 processor, 1 memory, 2 disk.
    pub sort: i32,
    before: Option<(Pressure, Instant)>,
    waits: Option<Waits>,
    shown: Vec<ProcId>,
    counted: Vec<HomeNet>,
    tiles: Rc<VecModel<HomeTile>>,
    apps: Rc<VecModel<HomeApp>>,
    nets: Rc<VecModel<HomeNet>>,
}

impl State {
    /// Call once per new snapshot while the page is on screen.
    pub fn observe(&mut self) {
        let now = pressure::read().ok().map(|p| (p, Instant::now()));
        self.waits = self.before.zip(now).and_then(|((old, t0), (new, t1))| {
            let secs = t1.duration_since(t0).as_secs_f64();
            // After another page was open this would be an average of long ago.
            (secs > 0.0 && secs < 40.0).then(|| Waits {
                cpu: new.cpu.since(old.cpu, secs).some,
                memory: new.memory.since(old.memory, secs).full,
                io: new.io.since(old.io, secs).some,
            })
        });
        self.before = now;
    }

    pub fn app(&self, index: usize) -> Option<ProcId> {
        self.shown.get(index).copied()
    }

    pub fn set_counted(&mut self, bytes: &HashMap<u32, (u64, u64)>, procs: &[ProcInfo]) {
        let secs = f64::from(confirm::COUNT_SECS);
        let mut all: Vec<_> = bytes.iter().collect();
        all.sort_by_key(|(_, (rx, tx))| std::cmp::Reverse(rx + tx));
        let at = local_time(journal::now())
            .map_or(String::new(), |(_, _, _, h, m, _)| format!("{h:02}:{m:02}"));
        self.counted = all
            .into_iter()
            .take(5)
            .map(|(pid, (rx, tx))| {
                let name = procs.iter().find(|p| p.pid == *pid).map_or("", |p| &p.name);
                HomeNet {
                    who: format!("UDP/QUIC {at} · {name} ({pid})").into(),
                    down: format!("↓ {}", format_bps(*rx as f64 / secs)).into(),
                    up: format!("↑ {}", format_bps(*tx as f64 / secs)).into(),
                }
            })
            .collect();
    }

    /// One bit per resource that is near its limit, and [`OFFLINE`].
    pub fn alarms(&self, snap: &Snapshot) -> u32 {
        let tiles = tiles(snap, self.waits);
        // The processor stands out for two reasons, and one can end alone.
        let others: u32 = tiles
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, t)| t.level > 0)
            .map(|(i, _)| 1 << i)
            .sum();
        [
            (loaded(snap, self.waits), LOADED),
            (hot(snap), HOT),
            (snap.offline, OFFLINE),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(others, |all, (_, bit)| all | bit)
    }
}

/// Losing or regaining the internet calls for a new look, but a computer that
/// is meant to have none is not looked at more often for it.
pub const OFFLINE: u32 = 1 << 31;

/// Bits of the processor in [`State::alarms`].
pub const LOADED: u32 = 1;
pub const HOT: u32 = 1 << 30;

fn loaded(snap: &Snapshot, waits: Option<Waits>) -> bool {
    snap.system.cpu_total >= 85.0 || waits.is_some_and(|w| w.cpu >= 0.4)
}

fn hot(snap: &Snapshot) -> bool {
    let s = &snap.system;
    let temp = s.cpu_temp_c.get();
    temp.is_some_and(|c| cpu_temp::is_near(c, s.cpu_limit))
}

fn level(warn: bool, full: bool) -> i32 {
    if full { 2 } else { i32::from(warn) }
}

fn tiles(snap: &Snapshot, waits: Option<Waits>) -> Vec<HomeTile> {
    let s = &snap.system;
    let wait = |f: fn(Waits) -> f64| match waits {
        Some(w) => format!(
            "{} {}",
            t("bekleyen iş", "work waiting"),
            pct(f(w) * 100.0, 0)
        ),
        None => t("bekleme ölçülüyor", "measuring waits").to_string(),
    };
    let waited = |f: fn(Waits) -> f64, limit: f64| waits.is_some_and(|w| f(w) >= limit);
    let load = f64::from(s.cpu_total);
    let temp = s
        .cpu_temp_c
        .get()
        .map_or(String::new(), |c| format!(" · {c:.0} °C"));
    let mut out = vec![
        HomeTile {
            id: "cpu".into(),
            title: t("İşlemci", "Processor").into(),
            value: pct(load, 0).into(),
            detail: format!("{}{temp}", wait(|w| w.cpu)).into(),
            share: s.cpu_total / 100.0,
            level: level(
                loaded(snap, waits) || hot(snap),
                load >= 95.0 && waited(|w| w.cpu, 0.2),
            ),
        },
        HomeTile {
            id: "mem".into(),
            title: t("Bellek", "Memory").into(),
            value: format!(
                "{} / {}",
                format_bytes(s.ram_used),
                format_bytes(s.ram_total)
            )
            .into(),
            detail: format!(
                "{} {} · {}",
                t("takas", "swap"),
                format_bytes(s.swap_used),
                wait(|w| w.memory)
            )
            .into(),
            share: s.ram_used_pct / 100.0,
            level: level(
                s.ram_used_pct >= 88.0,
                s.ram_used_pct >= 95.0 || waited(|w| w.memory, 0.1),
            ),
        },
    ];
    let rate = |d: &ksd_olcum::disks::DiskInfo| {
        d.read_bps.get().zip(d.write_bps.get()).map(|(r, w)| r + w)
    };
    let busiest = s.disks.iter().enumerate().max_by(|a, b| {
        let key = |d| rate(d).unwrap_or(-1.0);
        key(a.1).total_cmp(&key(b.1))
    });
    if let Some((i, d)) = busiest {
        out.push(HomeTile {
            id: format!("disk{i}").into(),
            title: performance::disk_label(&d.name).into(),
            value: rate(d).map_or("—".into(), format_bps).into(),
            detail: wait(|w| w.io).into(),
            share: waits.map_or(-1.0, |w| w.io as f32),
            level: level(waited(|w| w.io, 0.2), waited(|w| w.io, 0.4)),
        });
    }
    let hottest = snap.gpus.iter().enumerate().max_by(|a, b| {
        let key = |g: &ksd_olcum::gpu::GpuInfo| g.util_pct.get().unwrap_or(-1.0);
        key(a.1).total_cmp(&key(b.1))
    });
    if let Some((i, g)) = hottest {
        let memory = g.mem_used.get().zip(g.mem_total.get());
        out.push(HomeTile {
            id: format!("gpu{i}").into(),
            title: if snap.gpus.len() > 1 {
                g.name.as_str().into()
            } else {
                t("Ekran kartı", "Graphics card").into()
            },
            value: g
                .util_pct
                .get()
                .map_or("—".into(), |v| pct(v.into(), 0))
                .into(),
            detail: match (g.util_pct.why(), memory) {
                (Some(w), None) => w.text(lang::current()).to_string(),
                (_, Some((used, all))) => {
                    format!("VRAM {} / {}", format_bytes(used), format_bytes(all))
                }
                _ => String::new(),
            }
            .into(),
            share: g.util_pct.get().map_or(-1.0, |v| v / 100.0),
            level: level(
                g.util_pct.get().is_some_and(|v| v >= 90.0),
                !g.mem_shared
                    && memory
                        .is_some_and(|(used, all)| all > 0 && used as f64 / all as f64 >= 0.93),
            ),
        });
    }
    let link = s.nets.iter().enumerate().max_by(|a, b| {
        let key = |n: &ksd_olcum::system::NetInfo| (n.rx_bps + n.tx_bps, n.rx_total as f64);
        key(a.1)
            .partial_cmp(&key(b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some((i, n)) = link {
        out.push(HomeTile {
            id: format!("net{i}").into(),
            title: performance::iface_label(&s.nets, i).into(),
            value: format!("↓ {}", format_bps(n.rx_bps)).into(),
            detail: format!("↑ {}", format_bps(n.tx_bps)).into(),
            share: -1.0,
            level: 0,
        });
    }
    out
}

/// Users of the internet, and what about them is not known.
fn users(snap: &Snapshot) -> (Vec<HomeNet>, String) {
    let n = &snap.network;
    if let Some(w) = n.status.why() {
        return (vec![], w.text(lang::current()).to_string());
    }
    let busy = |u: &Usage| u.rx_bps + u.tx_bps;
    let mut all: Vec<_> = n
        .services
        .iter()
        .filter(|s| busy(&s.usage) >= 100.0)
        .collect();
    all.sort_by(|a, b| busy(&b.usage).total_cmp(&busy(&a.usage)));
    let row = |who: String, rx: f64, tx: f64| HomeNet {
        who: who.into(),
        down: format!("↓ {}", format_bps(rx)).into(),
        up: format!("↑ {}", format_bps(tx)).into(),
    };
    let mut rows: Vec<HomeNet> = all
        .iter()
        .take(ROWS - 1)
        .map(|s| row(s.service.clone(), s.usage.rx_bps, s.usage.tx_bps))
        .collect();
    let s = &snap.split;
    let rest = udp::Rates {
        rx_bps: s.udp.rx_bps + s.other.rx_bps,
        tx_bps: s.udp.tx_bps + s.other.tx_bps,
    };
    let mut note = String::new();
    if rest.rx_bps + rest.tx_bps > 0.0 {
        rows.push(row(
            t("UDP/QUIC ve diğer", "UDP/QUIC and other").into(),
            rest.rx_bps,
            rest.tx_bps,
        ));
        note = t(
            "Çekirdek UDP/QUIC trafiğini süreç bazında saymaz; kimin olduğu ancak isteğe bağlı ölçümle görülür.",
            "The kernel does not count UDP/QUIC per process; who it belongs to shows only in the optional measurement.",
        )
        .into();
    } else if rows.is_empty() {
        note = t(
            "Şu anda kayda değer internet trafiği yok.",
            "No notable internet traffic right now.",
        )
        .into();
    }
    (rows, note)
}

pub fn apply(window: &MainWindow, state: &mut State, snap: &Snapshot) {
    use crate::ui::model::sync;
    if !snap.ready {
        return;
    }
    sync(&state.tiles, tiles(snap, state.waits));
    let top = processes::top(&snap.processes, state.sort, ROWS);
    let ended = processes::ended_share(&snap.processes, snap.processes_load);
    state.shown = top.iter().map(|a| a.id).collect();
    sync(
        &state.apps,
        top.into_iter()
            .map(|a| HomeApp {
                name: a.name.into(),
                cpu: a.cpu.into(),
                memory: a.memory.into(),
                disk: a.disk.into(),
            })
            .chain(ended.map(|share| {
                HomeApp {
                    name: t(
                        "listede olmayan, çoğu biten süreçler",
                        "not in the list, mostly ended processes",
                    )
                    .into(),
                    cpu: pct(share.into(), 0).into(),
                    memory: "—".into(),
                    disk: "—".into(),
                }
            }))
            .collect(),
    );
    let (mut rows, note) = users(snap);
    rows.extend(state.counted.iter().cloned());
    sync(&state.nets, rows);
    window.set_home_tiles(ModelRc::from(state.tiles.clone()));
    window.set_home_apps(ModelRc::from(state.apps.clone()));
    window.set_home_nets(ModelRc::from(state.nets.clone()));
    window.set_home_net_note(note.into());
    window.set_home_app_sort(state.sort);
}

#[cfg(test)]
#[path = "home_tests.rs"]
mod tests;
