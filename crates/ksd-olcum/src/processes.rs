//! Process table read directly from `/proc`.
//!
//! Each process costs two small reads per scan (`stat`, `io`); names, command
//! lines, users and cgroups are cached per process identity. Rates use the time
//! between two reads of the same process, so a skipped or late scan cannot
//! distort them.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::time::Instant;

use sysinfo::Users;

use crate::cpu;
use crate::reading::{Reading, Why};

const STAT: &str = "/proc/PID/stat";
const IO: &str = "/proc/PID/io";
/// Cgroup and user can change after start; each process is rechecked once in
/// this many scans, and always while young.
const RECHECK_EVERY: u64 = 10;
const YOUNG_SECS: u64 = 10;

/// A PID alone is reused by the kernel; together with the start time it names
/// one process for as long as the machine is up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcId {
    pub pid: u32,
    /// Clock ticks since boot (`/proc/PID/stat` field 22).
    pub start_ticks: u64,
}

#[derive(Clone, Default)]
pub struct ProcInfo {
    pub pid: u32,
    pub start_ticks: u64,
    pub parent: Option<u32>,
    pub name: String,
    pub exe: String,
    pub cmd: String,
    pub user: String,
    /// Percent of the whole machine (all logical cores = 100).
    pub cpu_pct: Reading<f32>,
    pub mem_bytes: u64,
    pub virt_bytes: u64,
    pub disk_read_bps: Reading<f64>,
    pub disk_write_bps: Reading<f64>,
    pub net_rx_bps: Reading<f64>,
    pub net_tx_bps: Reading<f64>,
    /// The process also holds UDP sockets, whose bytes the kernel does not
    /// count, so the network rates are a lower bound.
    pub net_partial: bool,
    pub status: String,
    pub threads: usize,
    /// Seconds since the epoch.
    pub start_time: u64,
    /// freedesktop app id from the process's systemd cgroup when it was launched
    /// as an application (see [`super::cgroup`]); drives the Apps/Background split.
    pub app_id: Option<String>,
}

impl ProcInfo {
    pub fn id(&self) -> ProcId {
        ProcId {
            pid: self.pid,
            start_ticks: self.start_ticks,
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.status == "Stopped"
    }
}

/// Current start time of `pid`, or `None` when it does not exist.
pub fn start_ticks(pid: u32) -> Option<u64> {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_stat(&text).map(|s| s.start_ticks)
}

/// Any process with non-zero CPU usage over the sampling window counts as
/// Running; most are caught asleep between bursts, so the bare state is noisy.
fn derive_status(state: char, cpu_pct: Option<f32>) -> &'static str {
    if cpu_pct.is_some_and(|c| c > 0.0) && !matches!(state, 'Z' | 'X' | 'T' | 't') {
        return "Running";
    }
    match state {
        'R' => "Running",
        'S' | 'I' | 'P' | 'K' | 'W' => "Idle",
        'D' => "Waiting",
        'T' | 't' => "Stopped",
        'Z' | 'X' => "Zombie",
        _ => "Unknown",
    }
}

#[derive(Debug, PartialEq)]
struct Stat<'a> {
    comm: &'a str,
    state: char,
    parent: u32,
    cpu_ticks: u64,
    threads: usize,
    start_ticks: u64,
    virt_bytes: u64,
    rss_pages: u64,
}

fn parse_stat(text: &str) -> Option<Stat<'_>> {
    // The name is in parentheses and may itself contain spaces or ')'.
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let f: Vec<&str> = text.get(close + 1..)?.split_ascii_whitespace().collect();
    let num = |field: usize| f.get(field - 3)?.parse::<u64>().ok();
    Some(Stat {
        comm: text.get(open + 1..close)?,
        state: f.first()?.chars().next()?,
        parent: num(4)? as u32,
        cpu_ticks: num(14)? + num(15)?,
        threads: num(20)? as usize,
        start_ticks: num(22)?,
        virt_bytes: num(23)?,
        rss_pages: num(24)?,
    })
}

fn parse_io(text: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name)?.trim().parse().ok())
    };
    Some((field("read_bytes:")?, field("write_bytes:")?))
}

struct Known {
    id: ProcId,
    name: String,
    exe: String,
    cmd: String,
    user: String,
    app_id: Option<String>,
    detailed: bool,
    cpu: (u64, Instant),
    /// Once refused, reads stay refused; skipping them halves the scan cost.
    io: Result<(u64, u64, Instant), Why>,
}

pub struct ProcessScanner {
    known: HashMap<u32, Known>,
    users: Users,
    cores: f64,
    ticks_per_sec: f64,
    page_bytes: u64,
    boot_time: u64,
    scans: u64,
    last: Option<Instant>,
    machine: Option<cpu::Cores>,
    machine_load: Option<f32>,
    text: String,
}

impl ProcessScanner {
    pub fn new() -> Self {
        // SAFETY: sysconf takes no pointers and has no preconditions.
        let conf = |name| unsafe { libc::sysconf(name) }.max(1) as u64;
        Self {
            known: HashMap::new(),
            users: Users::new_with_refreshed_list(),
            cores: conf(libc::_SC_NPROCESSORS_ONLN) as f64,
            ticks_per_sec: conf(libc::_SC_CLK_TCK) as f64,
            page_bytes: conf(libc::_SC_PAGESIZE),
            boot_time: sysinfo::System::boot_time(),
            scans: 0,
            last: None,
            machine: None,
            machine_load: None,
            text: String::new(),
        }
    }

    /// Load of the whole machine between the last two scans. It is more than
    /// its processes add up to when some of them ended in between.
    pub fn machine_load(&self) -> Option<f32> {
        self.machine_load
    }

    /// `detailed` also fills command line, executable, user and app id.
    pub fn scan(&mut self, detailed: bool) -> Vec<ProcInfo> {
        let previous_scan = self.last.replace(Instant::now());
        let cores = cpu::read().ok();
        self.machine_load = cores.as_ref().zip(self.machine.as_ref()).map(|(n, b)| {
            let cores = n.since(b);
            cores.iter().sum::<f32>() / cores.len().max(1) as f32
        });
        self.machine = cores;
        self.scans += 1;
        let mut out = Vec::with_capacity(self.known.len() + 16);
        let mut known = HashMap::with_capacity(self.known.len() + 16);
        let Ok(entries) = fs::read_dir("/proc") else {
            return out;
        };
        for e in entries.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse().ok()) else {
                continue;
            };
            // `None`: the process ended between listing and reading.
            if let Some((info, k)) = self.read(pid, detailed, previous_scan) {
                out.push(info);
                known.insert(pid, k);
            }
        }
        self.known = known;
        out
    }

    fn read(
        &mut self,
        pid: u32,
        detailed: bool,
        previous_scan: Option<Instant>,
    ) -> Option<(ProcInfo, Known)> {
        let mut text = std::mem::take(&mut self.text);
        let result = self.read_into(&mut text, pid, detailed, previous_scan);
        self.text = text;
        result
    }

    fn read_into(
        &mut self,
        text: &mut String,
        pid: u32,
        detailed: bool,
        previous_scan: Option<Instant>,
    ) -> Option<(ProcInfo, Known)> {
        read_to(text, &format!("/proc/{pid}/stat")).ok()?;
        let read_at = Instant::now();
        let stat = parse_stat(text)?;
        let id = ProcId {
            pid,
            start_ticks: stat.start_ticks,
        };
        let old = self.known.remove(&pid).filter(|k| k.id == id);
        // A process born after the previous scan did all its work since then.
        let born = old.is_none().then_some(previous_scan).flatten();
        let start_time = self.boot_time + (stat.start_ticks as f64 / self.ticks_per_sec) as u64;

        let cpu_before = old.as_ref().map(|k| k.cpu).or(born.map(|t| (0, t)));
        let cpu_pct = match cpu_before {
            Some((ticks, at)) => {
                rate(stat.cpu_ticks, ticks, read_at, at).map_or(Reading::default(), |r| {
                    let pct = r / self.ticks_per_sec / self.cores * 100.0;
                    Reading::new(pct as f32, STAT)
                })
            }
            None => Reading::default(),
        };

        let same_name = old.as_ref().is_some_and(|k| k.name == stat.comm);
        let mut k = match old {
            Some(k) if same_name => k,
            old => Known {
                id,
                name: stat.comm.to_string(),
                exe: String::new(),
                cmd: String::new(),
                user: String::new(),
                app_id: None,
                detailed: false,
                cpu: (0, read_at),
                io: old.map_or(Err(Why::NoBaseline), |k| k.io),
            },
        };
        k.cpu = (stat.cpu_ticks, read_at);
        let info = ProcInfo {
            pid,
            start_ticks: stat.start_ticks,
            parent: (stat.parent != 0).then_some(stat.parent),
            name: k.name.clone(),
            cpu_pct,
            mem_bytes: stat.rss_pages * self.page_bytes,
            virt_bytes: stat.virt_bytes,
            status: derive_status(stat.state, cpu_pct.get()).to_string(),
            threads: stat.threads,
            start_time,
            ..Default::default()
        };

        let (disk_read_bps, disk_write_bps) = read_disk(text, &mut k.io, pid, born);
        if detailed {
            self.fill_details(&mut k, start_time);
        }
        let info = ProcInfo {
            disk_read_bps,
            disk_write_bps,
            exe: k.exe.clone(),
            cmd: k.cmd.clone(),
            user: k.user.clone(),
            app_id: k.app_id.clone(),
            ..info
        };
        Some((info, k))
    }

    fn fill_details(&mut self, k: &mut Known, start_time: u64) {
        let pid = k.id.pid;
        if !k.detailed {
            k.exe = fs::read_link(format!("/proc/{pid}/exe"))
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            k.cmd = fs::read(format!("/proc/{pid}/cmdline"))
                .map(|b| join_cmdline(&b))
                .unwrap_or_default();
        }
        let young = now_secs().saturating_sub(start_time) < YOUNG_SECS;
        if !k.detailed || young || (self.scans + pid as u64).is_multiple_of(RECHECK_EVERY) {
            k.app_id = fs::read_to_string(format!("/proc/{pid}/cgroup"))
                .ok()
                .and_then(|c| super::cgroup::app_id(&c));
            if let Ok(m) = fs::metadata(format!("/proc/{pid}")) {
                k.user = self.user_name(m.uid());
            }
        }
        k.detailed = true;
    }

    fn user_name(&mut self, uid: u32) -> String {
        let find = |users: &Users| {
            users
                .list()
                .iter()
                .find(|u| **u.id() == uid)
                .map(|u| u.name().to_string())
        };
        find(&self.users).unwrap_or_else(|| uid.to_string())
    }
}

impl Default for ProcessScanner {
    fn default() -> Self {
        Self::new()
    }
}

fn read_disk(
    text: &mut String,
    known: &mut Result<(u64, u64, Instant), Why>,
    pid: u32,
    born: Option<Instant>,
) -> (Reading<f64>, Reading<f64>) {
    let refused = |w| (Reading::Unmeasured(w), Reading::Unmeasured(w));
    if *known == Err(Why::PermissionDenied) {
        return refused(Why::PermissionDenied);
    }
    if let Err(e) = read_to(text, &format!("/proc/{pid}/io")) {
        *known = Err(Why::from(&e));
        return refused(Why::from(&e));
    }
    let at = Instant::now();
    let Some((read, written)) = parse_io(text) else {
        return refused(Why::ReadFailed);
    };
    let before = known.ok().or(born.map(|t| (0, 0, t)));
    *known = Ok((read, written, at));
    let Some((r0, w0, t0)) = before else {
        return refused(Why::NoBaseline);
    };
    let bps = |now, old| rate(now, old, at, t0).map_or(Reading::default(), |r| Reading::new(r, IO));
    (bps(read, r0), bps(written, w0))
}

fn rate(now: u64, before: u64, at: Instant, since: Instant) -> Option<f64> {
    let secs = at.duration_since(since).as_secs_f64();
    (secs > 0.0).then(|| now.saturating_sub(before) as f64 / secs)
}

fn read_to(buf: &mut String, path: &str) -> io::Result<()> {
    let mut bytes = std::mem::take(buf).into_bytes();
    bytes.clear();
    let r = File::open(path).and_then(|mut f| f.read_to_end(&mut bytes));
    *buf = String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    r.map(|_| ())
}

fn join_cmdline(raw: &[u8]) -> String {
    raw.split(|b| *b == 0)
        .map(|a| String::from_utf8_lossy(a).trim().to_string())
        .filter(|a| !a.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn read_cwd(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd"))
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

pub fn read_fd_count(pid: u32) -> Option<usize> {
    std::fs::read_dir(format!("/proc/{pid}/fd"))
        .ok()
        .map(|it| it.count())
}

// Best-effort lookup of well-known config locations on Linux:
//   * $XDG_CONFIG_HOME/<name> (defaults to ~/.config/<name>)
//   * ~/.<name>               (legacy dotdir convention)
//   * /etc/<name>             (system-wide config dir)
//   * /etc/<name>.conf        (system-wide config file)
// Tries both the process `name` and the exe basename, plus a Capitalized
// variant (so "code" finds `~/.config/Code`). Returns only existing paths.
pub fn find_config_paths(name: &str, exe: &str) -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;

    let exe_base = std::path::Path::new(exe)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();

    let mut candidate_names: Vec<String> = Vec::new();
    for n in [name, exe_base.as_str()] {
        let n = n.trim();
        if n.is_empty() {
            continue;
        }
        candidate_names.push(n.to_string());
        candidate_names.push(n.to_lowercase());
        let mut chars = n.chars();
        if let Some(first) = chars.next() {
            let capitalized: String = first.to_uppercase().chain(chars).collect();
            candidate_names.push(capitalized);
        }
    }
    candidate_names.sort();
    candidate_names.dedup();

    let xdg_config: PathBuf = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_default();
    let home: Option<PathBuf> = std::env::var_os("HOME").map(PathBuf::from);

    let mut out: Vec<PathBuf> = Vec::new();
    for cn in &candidate_names {
        let mut try_push = |p: PathBuf| {
            if p.exists() && !out.contains(&p) {
                out.push(p);
            }
        };
        if !xdg_config.as_os_str().is_empty() {
            try_push(xdg_config.join(cn));
        }
        if let Some(h) = home.as_ref() {
            try_push(h.join(format!(".{cn}")));
        }
        try_push(PathBuf::from(format!("/etc/{cn}")));
        try_push(PathBuf::from(format!("/etc/{cn}.conf")));
    }
    out
}

#[cfg(test)]
#[path = "processes_tests.rs"]
mod tests;
