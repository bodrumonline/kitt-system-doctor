//! Network and internet: who uses the line, how fast it answers, and what it
//! can do. Packets are sent only when the user asks for a measurement.

mod facts;
mod tables;

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use ksd_eylem::speed::{self, Outcome, Plan};
use ksd_olcum::dns::{self, DnsServer};
use ksd_olcum::latency::{self, Hop, Latency};
use ksd_olcum::network::NetworkSample;
use ksd_olcum::processes::ProcId;
use ksd_olcum::reading::Why;
use ksd_olcum::route::{self, Tailscale};
use ksd_olcum::service_detail;
use ksd_olcum::services::ServiceScope;
use ksd_olcum::{cgroup, journal};
use ksd_teshis::finding::Place;
use slint::{Model, ModelRc, SharedString, VecModel};

use crate::lang::{num, t};
use crate::monitor::Snapshot;
use crate::settings::{Line, Settings};
use crate::ui::errors::when;
use crate::ui::groups::{Group, Groups};
use crate::ui::model::sync;
use crate::ui::task::Task;
use crate::{MainWindow, TableRow};

/// Tailscale is asked through its own program, which costs a process start.
const TAILSCALE_EVERY: Duration = Duration::from_secs(30);
/// Data limits the user can choose from, in megabytes.
const QUOTAS: [u64; 3] = [25, 100, 300];
const PINGS: u32 = 20;

/// Answer times measured at the user's request.
struct Probe {
    at: f64,
    router: Option<(Ipv4Addr, Result<Latency, Why>)>,
    internet: Option<(Ipv4Addr, Result<Latency, Why>)>,
    dns: Vec<Result<DnsServer, (IpAddr, Why)>>,
}

/// The way to one server.
struct Way {
    target: Ipv4Addr,
    stops: Result<Vec<(Hop, Option<String>)>, Why>,
    reached: bool,
}

/// Bytes per process that the counter saw, while it had administrator rights.
struct Counted {
    at: f64,
    rows: Vec<(String, f64, f64)>,
    /// Share of the UDP estimate over the same time, when there was any.
    coverage: Option<f64>,
}

#[derive(Default)]
pub struct State {
    pub section: i32,
    /// Whether the link in the graph was chosen since the page was opened.
    pub linked: bool,
    pub quota: i32,
    names: HashMap<ProcId, String>,
    /// What triggers a service, by unit name; `None` while nobody knows yet.
    origins: HashMap<String, Option<Vec<String>>>,
    asking: Option<(String, Task<Option<Vec<String>>>)>,
    tailscale: Option<Result<Tailscale, Why>>,
    tailscale_task: Option<Task<Result<Tailscale, Why>>>,
    tailscale_at: Option<Instant>,
    probe: Option<Probe>,
    probing: Option<Task<Probe>>,
    way: Option<Way>,
    walking: Option<(Ipv4Addr, Task<Way>)>,
    chosen: Option<(SocketAddr, SocketAddr)>,
    pub speed: Option<(f64, Outcome)>,
    counted: Option<Counted>,
    /// UDP estimate of the last samples, to compare the counter with.
    udp_seen: VecDeque<(Instant, f64)>,
    /// What the rows on screen stand for.
    programs: Vec<Option<Place>>,
    processes: Vec<ProcId>,
    connections: Vec<(SocketAddr, SocketAddr)>,
    groups: Groups,
    lists: [Rc<VecModel<TableRow>>; 5],
}

impl State {
    /// Call while the page is on screen; tells whether something new came in.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if self.section == 0
            && self.tailscale_task.is_none()
            && self
                .tailscale_at
                .is_none_or(|t| t.elapsed() >= TAILSCALE_EVERY)
            // Not installed stays not installed.
            && !matches!(self.tailscale, Some(Err(Why::NotReported)))
        {
            self.tailscale_at = Some(Instant::now());
            self.tailscale_task = Some(Task::run(route::tailscale));
        }
        if let Some(s) = Task::take(&mut self.tailscale_task) {
            self.tailscale = Some(s);
            changed = true;
        }
        if let Some(p) = Task::take(&mut self.probing) {
            self.probe = Some(p);
            changed = true;
        }
        if let Some((target, task)) = self.walking.take() {
            let mut slot = Some(task);
            match Task::take(&mut slot) {
                Some(w) => {
                    self.way = Some(w);
                    changed = true;
                }
                None => self.walking = slot.map(|t| (target, t)),
            }
        }
        if let Some((unit, task)) = self.asking.take() {
            let mut slot = Some(task);
            match Task::take(&mut slot) {
                Some(origin) => {
                    self.origins.insert(unit, origin);
                    changed = true;
                }
                None => self.asking = slot.map(|t| (unit, t)),
            }
        }
        changed
    }

    /// Call once per new snapshot while the page is on screen.
    pub fn observe(&mut self, snap: &Snapshot) {
        let udp = snap.split.udp;
        self.udp_seen
            .push_back((Instant::now(), udp.rx_bps + udp.tx_bps));
        if self.udp_seen.len() > 60 {
            self.udp_seen.pop_front();
        }
    }

    pub fn choose(&mut self, section: i32) {
        self.section = section;
    }

    /// Echo requests to the router and to a server that is in use anyway, and
    /// one harmless question to each name server.
    pub fn measure(&mut self, snap: &Snapshot) {
        if self.probing.is_some() {
            return;
        }
        let internet = busiest_server(&snap.network).or_else(|| {
            // Nothing is connected: the name server is asked anyway.
            dns::servers().into_iter().find_map(|a| match a {
                IpAddr::V4(a) if route::is_public(a) => Some(a),
                _ => None,
            })
        });
        self.probing = Some(Task::run(move || measure(internet)));
    }

    pub fn walk(&mut self) {
        let Some((_, remote)) = self.chosen else {
            return;
        };
        let IpAddr::V4(target) = remote.ip() else {
            return;
        };
        if self.walking.is_none() {
            self.way = None;
            self.walking = Some((target, Task::run(move || walk(target))));
        }
    }

    pub fn choose_connection(&mut self, index: usize) {
        self.chosen = self.connections.get(index).copied();
    }

    pub fn program(&self, index: usize) -> Option<Place> {
        self.programs.get(index)?.clone()
    }

    pub fn process(&self, index: usize) -> Option<(String, ProcId)> {
        let id = *self.processes.get(index)?;
        Some((self.names.get(&id)?.clone(), id))
    }

    pub fn plan(&self, settings: &Settings) -> Plan {
        let quota = QUOTAS[(self.quota.max(0) as usize).min(QUOTAS.len() - 1)];
        Plan {
            server: settings
                .speed_server()
                .unwrap_or_else(|| speed::SERVER.to_string()),
            bytes: quota * 1_000_000,
        }
    }

    /// Keeps the result of the counter; `secs` is how long it ran.
    pub fn set_counted(&mut self, bytes: &HashMap<u32, (u64, u64)>, secs: f64) {
        let mut rows: Vec<(String, f64, f64)> = bytes
            .iter()
            .map(|(pid, (rx, tx))| {
                let name = tables::comm(*pid)
                    .unwrap_or_else(|| t("sona ermiş süreç", "process that has ended").to_string());
                (
                    format!("{name} ({pid})"),
                    *rx as f64 / secs,
                    *tx as f64 / secs,
                )
            })
            .collect();
        rows.sort_by(|a, b| (b.1 + b.2).total_cmp(&(a.1 + a.2)));
        rows.truncate(12);
        let seen: Vec<f64> = self
            .udp_seen
            .iter()
            .filter(|(at, _)| at.elapsed().as_secs_f64() <= secs + 2.0)
            .map(|(_, v)| *v)
            .collect();
        let estimate = seen.iter().sum::<f64>() / seen.len().max(1) as f64;
        let counted: f64 = rows.iter().map(|r| r.1 + r.2).sum();
        self.counted = Some(Counted {
            at: journal::now(),
            coverage: (estimate > 0.0).then(|| counted / estimate),
            rows,
        });
    }

    pub fn set_speed(&mut self, outcome: Outcome) {
        self.speed = Some((journal::now(), outcome));
    }

    /// The measured line, unless it is already the stored one.
    pub fn measured(&self, stored: Line) -> Option<Line> {
        let (at, o) = self.speed.as_ref()?;
        let line = Line {
            down: o.down.bps,
            up: o.up.bps,
            measured_at: Some(*at),
        };
        (line != stored).then_some(line)
    }

    /// Finds out what starts a service, one after the other.
    fn ask_origin(&mut self, unit: &str, user: bool) {
        if self.asking.is_some() || self.origins.contains_key(unit) {
            return;
        }
        let name = unit.to_string();
        let scope = if user {
            ServiceScope::User
        } else {
            ServiceScope::System
        };
        self.asking = Some((
            name.clone(),
            Task::run(move || {
                service_detail::read(&name, &scope)
                    .ok()
                    .map(|d| d.triggered_by)
            }),
        ));
    }
}

fn busiest_server(s: &NetworkSample) -> Option<Ipv4Addr> {
    s.connections
        .iter()
        .filter(|c| !c.same_host)
        .filter_map(|c| match c.remote.ip() {
            IpAddr::V4(a) if route::is_public(a) => Some((a, c.rx_bps + c.tx_bps)),
            _ => None,
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(a, _)| a)
}

fn ping(target: Ipv4Addr) -> Result<Latency, Why> {
    match latency::ping(target, PINGS, Duration::from_millis(200)) {
        Ok(Some(l)) => Ok(l),
        Ok(None) => Err(Why::TimedOut),
        Err(e) => Err(Why::from(&e)),
    }
}

fn measure(internet: Option<Ipv4Addr>) -> Probe {
    let router = latency::default_gateway().map(|(a, _)| a);
    let ask = |target: Option<Ipv4Addr>| thread::spawn(move || target.map(|a| (a, ping(a))));
    let (router, internet) = (ask(router), ask(internet));
    let dns: Vec<_> = dns::servers()
        .into_iter()
        .take(4)
        .map(|a| thread::spawn(move || dns::ask(a, 5, Duration::from_secs(1)).map_err(|w| (a, w))))
        .collect();
    Probe {
        router: router.join().ok().flatten(),
        internet: internet.join().ok().flatten(),
        dns: dns.into_iter().filter_map(|t| t.join().ok()).collect(),
        at: journal::now(),
    }
}

fn walk(target: Ipv4Addr) -> Way {
    match latency::trace(target) {
        Err(e) => Way {
            target,
            stops: Err(Why::from(&e)),
            reached: false,
        },
        Ok((hops, reached)) => {
            let asked: Vec<_> = hops
                .into_iter()
                .map(|h| (h, thread::spawn(move || dns::name_of(h.address.into()))))
                .collect();
            Way {
                target,
                stops: Ok(asked
                    .into_iter()
                    .map(|(h, name)| (h, name.join().ok().flatten()))
                    .collect()),
                reached,
            }
        }
    }
}

/// The unit a cgroup belongs to, and whether it is one of the user's.
fn unit_of(path: &str) -> Option<(String, bool)> {
    Some((cgroup::unit(path)?.to_string(), path.contains("/user@")))
}

/// Mbit/s with at most one decimal, as providers name their speeds.
fn mbit(bps: f64) -> String {
    let v = bps * 8.0 / 1e6;
    let digits = usize::from(v < 100.0);
    num(format!("{v:.digits$} Mbit/s"))
}

/// Text field value of a stored speed.
pub fn field(bps: Option<f64>) -> SharedString {
    bps.map_or(SharedString::default(), |b| {
        num(format!("{:.1}", b * 8.0 / 1e6)).into()
    })
}

pub fn apply(window: &MainWindow, state: &mut State, snap: &Snapshot, settings: &Settings) {
    window.set_net_section(state.section);
    window.set_net_quota(state.quota);
    window.set_net_subtitle(subtitle(snap).into());
    window.set_net_probing(state.probing.is_some());
    window.set_net_walking(state.walking.is_some());
    let line = settings.line();
    window.set_net_can_adopt(state.measured(line).is_some());
    let groups = match state.section {
        0 => facts::overview(state, snap, line, window_link(window, snap)),
        1 => {
            programs(window, state, snap);
            Vec::new()
        }
        2 => connections(window, state, snap),
        3 => {
            show(window, state, 0, facts::dns_rows(state.probe.as_ref()));
            window.set_net_note(facts::probe_note(state.probe.as_ref()).into());
            facts::delays(state.probe.as_ref(), snap)
        }
        _ => {
            window.set_net_note(line_note(line).into());
            facts::speed(state.speed.as_ref(), line, snap)
        }
    };
    let (left, right) = state.groups.show(groups);
    window.set_net_left(left);
    window.set_net_right(right);
}

fn subtitle(snap: &Snapshot) -> String {
    let link = snap.sample_interval_ms as f64 / 1000.0;
    let lists = link.max(ksd_olcum::sampler::NET_PAGE_REFRESH.as_secs_f64());
    num(format!(
        "{} {link} {} {lists} {}",
        t(
            "Canlı ölçüm · bağlantı hızları",
            "Live measurement · links are averages of"
        ),
        t(
            "sn, programlar ve protokoller",
            "s, programs and protocols of"
        ),
        t("sn ortalamasıdır", "s"),
    ))
}

fn line_note(line: Line) -> String {
    match (line.down.or(line.up), line.measured_at) {
        (None, _) => t(
            "Hattınızın hızını yazın ya da ölçün; kullanım bununla karşılaştırılır.",
            "Enter the speed of your line or measure it; use is compared with it.",
        )
        .to_string(),
        (Some(_), Some(at)) => format!("{} {}", t("Ölçüldü:", "Measured:"), when(at)),
        (Some(_), None) => t("Sizin yazdığınız değerler", "Values you entered").to_string(),
    }
}

/// The link whose graph is on screen.
fn window_link(window: &MainWindow, snap: &Snapshot) -> usize {
    let cards = window.get_perf_cards();
    let chosen = cards.iter().find(|c| c.selected);
    chosen
        .and_then(|c| c.id.strip_prefix("net")?.parse().ok())
        .unwrap_or(0)
        .min(snap.system.nets.len().saturating_sub(1))
}

fn show(window: &MainWindow, state: &State, slot: usize, rows: Vec<TableRow>) {
    sync(&state.lists[slot], rows);
    let model = ModelRc::from(state.lists[slot].clone());
    match slot {
        0 => window.set_net_dns(model),
        1 => window.set_net_programs(model),
        2 => window.set_net_processes(model),
        3 => window.set_net_udp(model),
        _ => window.set_net_connections(model),
    }
}

fn programs(window: &MainWindow, state: &mut State, snap: &Snapshot) {
    let sample = &snap.network;
    let units = tables::units(sample);
    for (unit, user) in units.values().filter(|(u, _)| u.ends_with(".service")) {
        state.ask_origin(unit, *user);
    }
    let (rows, places) = tables::programs(sample, &units, &state.origins);
    state.programs = places;
    show(window, state, 1, rows);
    let mut names = std::mem::take(&mut state.names);
    let (rows, ids) = tables::processes(sample, &mut names);
    state.processes = ids;
    show(window, state, 2, rows);
    let rows = tables::udp(sample, &mut names, state.counted.as_ref());
    show(window, state, 3, rows);
    names.retain(|id, _| sample.processes.contains_key(id));
    state.names = names;
    window.set_net_note(tables::program_note(snap).into());
    window.set_net_udp_note(tables::udp_note(state.counted.as_ref()).into());
}

fn connections(window: &MainWindow, state: &mut State, snap: &Snapshot) -> Vec<Group> {
    let mut names = std::mem::take(&mut state.names);
    let (rows, keys) = tables::connections(&snap.network, &mut names, state.chosen);
    state.connections = keys;
    state.names = names;
    show(window, state, 4, rows);
    window.set_net_note(tables::connection_note(snap).into());
    let chosen = state.chosen.and_then(|(local, remote)| {
        snap.network
            .connections
            .iter()
            .find(|c| c.local == local && c.remote == remote)
    });
    window.set_net_chosen(
        state
            .chosen
            .map_or(String::new(), |(_, r)| r.to_string())
            .into(),
    );
    window.set_net_can_walk(state.chosen.is_some_and(|(_, r)| r.is_ipv4()));
    facts::connection(state, chosen, snap)
}

#[cfg(test)]
#[path = "../network_tests.rs"]
mod tests;
