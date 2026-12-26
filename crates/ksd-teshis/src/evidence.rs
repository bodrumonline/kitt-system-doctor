//! Everything the rules may look at. Filled by [`crate::observe`] on a live
//! machine, or from recorded values in tests.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};

use ksd_olcum::cpu_temp::Limit;
use ksd_olcum::disks::DiskInfo;
use ksd_olcum::dns::DnsServer;
use ksd_olcum::faults::Faults;
use ksd_olcum::gpu::GpuInfo;
use ksd_olcum::input::Mouse;
use ksd_olcum::journal::{Activity, Event};
use ksd_olcum::latency::{Hop, Latency};
use ksd_olcum::memory::Memory;
use ksd_olcum::network::TcpHealth;
use ksd_olcum::pressure::Share;
use ksd_olcum::reading::{Reading, Why};
use ksd_olcum::route::{Route, Tailscale};
use ksd_olcum::udp::Rates;
use ksd_olcum::units::{Details, Unit};
use ksd_olcum::wifi::WifiInfo;

use crate::finding::Who;
use crate::text::{Text, text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Symptom {
    #[default]
    General,
    SlowInternet,
    MouseLost,
    Freeze,
}

/// What the user measured with a speed test, in bytes per second. The program
/// cannot know it: measuring it would need a third-party server.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpeedTest {
    pub down_bps: Option<f64>,
    pub up_bps: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Evidence {
    pub symptom: Symptom,
    /// When the observation ended, seconds since 1970.
    pub at: f64,
    /// Period the symptom was seen in, seconds since 1970.
    pub period: (f64, f64),
    pub observed_secs: f64,
    pub uptime_secs: f64,
    pub cpu: Cpu,
    pub pressure: Result<Stalls, Why>,
    pub memory: Result<MemoryUse, Why>,
    pub gpus: Vec<GpuInfo>,
    /// `(process, card address, bytes)`, largest first.
    pub gpu_memory: Vec<(u32, String, u64)>,
    pub disks: Vec<DiskInfo>,
    pub programs: HashMap<u32, Program>,
    pub units: Vec<UnitUse>,
    pub events: Result<Vec<Event>, Why>,
    pub faults: Result<Faults, Why>,
    pub activity: Result<Activity, Why>,
    pub mice: Result<Vec<Mouse>, Why>,
    pub mouse_battery: Reading<f32>,
    pub net: Net,
}

#[derive(Clone, Debug, Default)]
pub struct Cpu {
    /// Load per core, 0..100.
    pub cores: Vec<f32>,
    /// Average during the observation.
    pub temp_c: Reading<f32>,
    pub peak_c: Option<f32>,
    pub limit: Option<Limit>,
    /// How often heat held a core back during the observation. Only Intel
    /// processors count it.
    pub throttled: Reading<u64>,
    /// Clock of the fastest core, averaged over the observation.
    pub fastest_mhz: Option<f64>,
    pub base_mhz: Option<u32>,
}

impl Cpu {
    pub fn load(&self) -> f64 {
        let sum: f32 = self.cores.iter().sum();
        f64::from(sum) / self.cores.len().max(1) as f64 / 100.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stalls {
    pub cpu: Share,
    pub memory: Share,
    pub io: Share,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemoryUse {
    pub now: Memory,
    pub swap_in_bps: f64,
    pub swap_out_bps: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub parent: Option<u32>,
    pub name: String,
    pub cmd: String,
    /// Percent of one core.
    pub cpu_pct: f64,
    /// Load of its busiest thread; only measured for busy programs.
    pub thread_pct: Option<f64>,
    pub memory: u64,
    /// `None`: another user's process, which may not be read.
    pub disk_bps: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct UnitUse {
    pub unit: Unit,
    pub details: Details,
    /// Percent of one core during the observation.
    pub cpu_pct: Option<f64>,
    /// Times the kernel held it back at its memory limit meanwhile.
    pub limit_hits: u64,
    /// Sockets connected to another machine or program.
    pub connections: usize,
    pub net_bps: f64,
    /// `Some(false)`: none of its processes can have a window. Only asked for
    /// when the program that was started has ended.
    pub on_display: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Net {
    pub route: Result<Route, Why>,
    pub link: Option<Link>,
    /// Probed twice a second, so the radio can sleep in between.
    pub gateway: Result<Latency, Why>,
    /// Probed a hundred times a second, which keeps the radio awake.
    pub gateway_awake: Result<Latency, Why>,
    pub internet: Result<(Ipv4Addr, Latency), Why>,
    /// First router on the internet side.
    pub provider: Option<(Hop, Latency)>,
    pub dns: Vec<(IpAddr, Result<DnsServer, Why>)>,
    pub flows: Vec<Flow>,
    pub not_tcp: Rates,
    /// Programs with UDP sockets that can reach the internet.
    pub udp_holders: Vec<Source>,
    /// Those of them with an open conversation to a QUIC (HTTP/3) port.
    pub quic: Vec<Source>,
    pub tailscale: Option<Tailscale>,
    pub speed_test: SpeedTest,
}

#[derive(Clone, Debug, Default)]
pub struct Link {
    pub name: String,
    pub rx_bps: Reading<f64>,
    pub tx_bps: Reading<f64>,
    pub wifi: Option<WifiInfo>,
    /// Share of sent frames that had to be repeated or failed.
    pub repeated: Option<f64>,
    /// Share of time the radio channel was in use by anyone.
    pub channel_busy: Option<f64>,
}

/// Traffic between one source and one remote machine.
#[derive(Clone, Debug)]
pub struct Flow {
    pub source: Source,
    pub remote: IpAddr,
    pub tunnel: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// Of its busiest connection.
    pub health: TcpHealth,
    /// In how many looks its busiest connection held unread data, and the
    /// number of looks.
    pub unread_looks: (u32, u32),
}

/// Where traffic comes from, as far as it could be read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Source {
    pub pid: Option<u32>,
    pub cgroup: Option<String>,
}

const SHELLS: [&str; 10] = [
    "bash",
    "sh",
    "zsh",
    "fish",
    "dash",
    "sudo",
    "su",
    "tmux: server",
    "screen",
    "login",
];
const INTERPRETERS: [&str; 6] = ["python", "node", "ruby", "perl", "java", "bun"];

impl Evidence {
    /// Program names from the one that started the work down to `pid`,
    /// staying within its service or application.
    pub fn chain(&self, pid: u32) -> Vec<String> {
        let unit = self.unit_of(pid).map(|u| &u.unit.path);
        let mut names = Vec::new();
        let mut at = Some(pid);
        while let Some(pid) = at
            && names.len() < 8
            && let Some(p) = self.programs.get(&pid)
            && self.unit_of(pid).map(|u| &u.unit.path) == unit
        {
            if !SHELLS.contains(&p.name.as_str()) {
                names.push(p.label());
            }
            at = p.parent;
        }
        names.dedup();
        names.reverse();
        names
    }

    pub fn unit_of(&self, pid: u32) -> Option<&UnitUse> {
        self.units.iter().find(|u| u.unit.pids.contains(&pid))
    }

    pub fn unit(&self, cgroup: &str) -> Option<&UnitUse> {
        // A service can have cgroups of its own below the unit.
        self.units.iter().find(|u| {
            cgroup
                .strip_prefix(&u.unit.path)
                .is_some_and(|r| r.is_empty() || r.starts_with('/'))
        })
    }

    /// "restic → ssh (PID 71) · yedek.service, started by yedek.timer"
    pub fn who(&self, s: &Source) -> Who {
        let unit = s
            .cgroup
            .as_deref()
            .and_then(|c| self.unit(c))
            .or_else(|| s.pid.and_then(|p| self.unit_of(p)));
        let program = match s.pid {
            Some(pid) if self.programs.contains_key(&pid) => {
                Some(format!("{} (PID {pid})", self.chain(pid).join(" → ")))
            }
            _ => unit.map(|u| self.members(u)).filter(|m| !m.is_empty()),
        };
        let text = match (program, unit) {
            (Some(p), Some(u)) => {
                let t = self.started_by(u);
                text!(l => format!("{p} · {}", t.get(l)), format!("{p} · {}", t.get(l)))
            }
            (Some(p), None) => Text::name(&p),
            (None, Some(u)) => self.started_by(u),
            (None, None) => text!("okunamayan süreç", "unreadable process"),
        };
        Who {
            text,
            source: Some(s.clone()),
            candidates: Vec::new(),
        }
    }

    /// A scope made for one task has left the application that asked for it,
    /// but its first process is still a child of it.
    fn started_by(&self, u: &UnitUse) -> Text {
        let own = describe(u);
        let task = u.unit.name.ends_with(".scope")
            && !u.unit.name.starts_with("session-")
            && u.unit.app_id().is_none();
        let outside = |pid: &u32| {
            let mut at = self.programs.get(pid)?.parent?;
            // Bounded, as a table read while processes end may hold a circle.
            for _ in 0..64 {
                if !u.unit.pids.contains(&at) {
                    return Some(at);
                }
                at = self.programs.get(&at)?.parent?;
            }
            None
        };
        let origin = (u.unit.pids.iter().filter(|_| task))
            .find_map(outside)
            .and_then(|pid| {
                let name = self.chain(pid).pop().filter(|n| n != "systemd")?;
                let app = self.unit_of(pid).and_then(|u| u.unit.app_id());
                Some(app.map_or(name.clone(), |a| format!("{name} ({a})")))
            });
        match origin {
            Some(o) => text!(l =>
                format!("{}, başlatan: {o}", own.get(l)),
                format!("{}, started by {o}", own.get(l))),
            None => own,
        }
    }

    pub fn who_unit(&self, u: &UnitUse) -> Who {
        self.who(&Source {
            pid: None,
            cgroup: Some(u.unit.path.clone()),
        })
    }

    /// Up to three programs of a unit whose socket owner cannot be read.
    fn members(&self, u: &UnitUse) -> String {
        let mut names: Vec<String> = Vec::new();
        for pid in &u.unit.pids {
            if let Some(p) = self.programs.get(pid)
                && !SHELLS.contains(&p.name.as_str())
                && !names.contains(&p.label())
            {
                names.push(p.label());
            }
        }
        names.truncate(3);
        names.join(", ")
    }

    pub fn events(&self) -> &[Event] {
        self.events.as_deref().unwrap_or(&[])
    }
}

impl Program {
    /// Interpreters are named by the script they run.
    pub fn label(&self) -> String {
        if !INTERPRETERS.iter().any(|i| self.name.starts_with(i)) {
            return self.name.clone();
        }
        let script = self
            .cmd
            .split(' ')
            .skip(1)
            .find(|a| !a.starts_with('-') && !a.is_empty())
            .and_then(|a| a.rsplit('/').next());
        match script {
            Some(s) if s != self.name => format!("{} [{s}]", self.name),
            _ => self.name.clone(),
        }
    }
}

fn describe(u: &UnitUse) -> Text {
    let name = u.unit.app_id().unwrap_or_else(|| u.unit.name.clone());
    if u.details.triggered_by.is_empty() {
        return Text::name(&name);
    }
    let timers = u.details.triggered_by.join(", ");
    text!(l =>
        format!("{name}, başlatan: {timers}"),
        format!("{name}, started by {timers}"),
    )
}
