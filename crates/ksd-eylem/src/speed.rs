//! The optional speed test: loads the line on purpose for a few seconds and
//! watches what that does to the answer times. It uses data, so it runs only
//! after the user has seen the server and the limit and agreed.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ksd_olcum::latency::{self, Latency};
use ksd_olcum::network::NetworkCollector;
use ksd_olcum::run;

/// Serves `/__down?bytes=N` and takes anything at `/__up`. Another server with
/// these two addresses can be set in the configuration file.
pub const SERVER: &str = "https://speed.cloudflare.com";
/// One connection rarely fills a fast line.
const STREAMS: u64 = 4;
/// Longest time for each direction.
const LIMIT_SECS: u32 = 8;
/// Exit code of curl when `--max-time` ended the transfer.
const TIME_IS_UP: i32 = 28;
const PING_EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub server: String,
    /// Payload at most, both directions together.
    pub bytes: u64,
}

impl Plan {
    /// Lines are usually slower towards the internet.
    pub fn down(&self) -> u64 {
        self.bytes / 5 * 4
    }

    pub fn up(&self) -> u64 {
        self.bytes - self.down()
    }

    /// Host part of the server address.
    pub fn host(&self) -> &str {
        let rest = self.server.split_once("://").map_or("", |(_, r)| r);
        rest.split(['/', '?']).next().unwrap_or(rest)
    }

    /// What runs, shortened to what matters.
    pub fn command_line(&self) -> String {
        let s = &self.server;
        format!(
            "{STREAMS} × curl --max-time {LIMIT_SECS} {s}/__down?bytes={}\n{STREAMS} × curl --max-time {LIMIT_SECS} -X POST -T - {s}/__up",
            self.down() / STREAMS
        )
    }

    /// Only plain web addresses reach the command line.
    pub fn is_valid(&self) -> bool {
        let scheme = self.server.starts_with("https://") || self.server.starts_with("http://");
        let plain = |c: char| c.is_ascii_alphanumeric() || ":/.-_[]".contains(c);
        scheme && !self.host().is_empty() && self.server.chars().all(plain)
    }
}

/// Answer times of the router and of the test server.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Delays {
    pub router: Option<Latency>,
    pub server: Option<Latency>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Direction {
    /// Payload per second; `None` when nothing came through.
    pub bps: Option<f64>,
    pub bytes: u64,
    pub secs: f64,
    /// While the line was busy.
    pub delays: Delays,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub host: String,
    pub idle: Delays,
    pub down: Direction,
    pub up: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Cancelled,
    /// `curl` is not installed.
    Missing,
    NoAnswer,
}

/// Blocks for up to twenty seconds. Its commands end with it.
pub fn run(plan: &Plan, cancel: &AtomicBool) -> Result<Outcome, Failure> {
    if !plan.is_valid() {
        return Err(Failure::NoAnswer);
    }
    let targets = Targets {
        router: latency::default_gateway().map(|(a, _)| a),
        server: address(plan),
    };
    let idle = watch(targets, || {
        // Long enough for fifteen answers of an unloaded line.
        pause(PING_EVERY * 15, cancel);
    })
    .0;
    let (delays, down) = watch(targets, || download(plan, cancel));
    let down = Direction { delays, ..down? };
    pause(Duration::from_millis(500), cancel);
    let (delays, up) = watch(targets, || upload(plan, cancel));
    let up = Direction { delays, ..up? };
    if cancel.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    if down.bps.is_none() && up.bps.is_none() {
        return Err(Failure::NoAnswer);
    }
    Ok(Outcome {
        host: plan.host().to_string(),
        idle,
        down,
        up,
    })
}

#[derive(Clone, Copy)]
struct Targets {
    router: Option<Ipv4Addr>,
    server: Option<Ipv4Addr>,
}

fn address(plan: &Plan) -> Option<Ipv4Addr> {
    let host = plan.host();
    let port = if plan.server.starts_with("https") {
        443
    } else {
        80
    };
    let with_port = if host
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        host.to_string()
    } else {
        format!("{host}:{port}")
    };
    with_port
        .to_socket_addrs()
        .ok()?
        .find_map(|a| match a.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
}

/// Answer times over exactly the time `work` takes.
fn watch<T>(targets: Targets, work: impl FnOnce() -> T) -> (Delays, T) {
    let go_on = Arc::new(AtomicBool::new(true));
    let ping = |to: Option<Ipv4Addr>| -> JoinHandle<Option<Latency>> {
        let go_on = go_on.clone();
        thread::spawn(move || {
            latency::ping_while(to?, 300, PING_EVERY, &go_on)
                .ok()
                .flatten()
        })
    };
    let (router, server) = (ping(targets.router), ping(targets.server));
    let done = work();
    go_on.store(false, Ordering::Relaxed);
    let delays = Delays {
        router: router.join().ok().flatten(),
        server: server.join().ok().flatten(),
    };
    (delays, done)
}

fn pause(time: Duration, cancel: &AtomicBool) {
    let end = Instant::now() + time;
    while Instant::now() < end && !cancel.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(20));
    }
}

fn curl(args: &[&str]) -> Command {
    let mut c = Command::new("curl");
    // First of all: the user's own curl settings must not change the test.
    c.args(["-q", "--silent", "--fail", "--proto", "=https,http"])
        .args(["--connect-timeout", "5", "--max-time"])
        .arg(LIMIT_SECS.to_string())
        .args(args)
        .stderr(Stdio::null());
    run::tie(&mut c);
    c
}

fn failed(e: std::io::Error) -> Failure {
    match e.kind() {
        std::io::ErrorKind::NotFound => Failure::Missing,
        _ => Failure::NoAnswer,
    }
}

fn stop(all: &mut [Child]) {
    for c in all {
        let _ = c.kill();
        let _ = c.wait();
    }
}

fn download(plan: &Plan, cancel: &AtomicBool) -> Result<Direction, Failure> {
    let url = format!("{}/__down?bytes={}", plan.server, plan.down() / STREAMS);
    let received = Arc::new(AtomicU64::new(0));
    let mut all = Vec::new();
    let mut readers = Vec::new();
    for _ in 0..STREAMS {
        let started = curl(&[&url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match started {
            Ok(c) => c,
            Err(e) => {
                stop(&mut all);
                return Err(failed(e));
            }
        };
        if let Some(mut pipe) = child.stdout.take() {
            let received = received.clone();
            readers.push(thread::spawn(move || {
                let mut buffer = vec![0u8; 1 << 16];
                while let Ok(n @ 1..) = pipe.read(&mut buffer) {
                    received.fetch_add(n as u64, Ordering::Relaxed);
                }
            }));
        }
        all.push(child);
    }
    let started = Instant::now();
    let mut seen = vec![(0.0, 0)];
    while !readers.iter().all(JoinHandle::is_finished) {
        if cancel.load(Ordering::Relaxed) {
            stop(&mut all);
            return Err(Failure::Cancelled);
        }
        thread::sleep(Duration::from_millis(20));
        seen.push((
            started.elapsed().as_secs_f64(),
            received.load(Ordering::Relaxed),
        ));
    }
    for r in readers {
        let _ = r.join();
    }
    for mut c in all {
        let _ = c.wait();
    }
    let secs = seen.last().map_or(0.0, |s| s.0);
    Ok(Direction {
        bps: steady_rate(&seen),
        bytes: received.load(Ordering::Relaxed),
        secs,
        delays: Delays::default(),
    })
}

/// Rate in the middle of a transfer: connections start slowly, and at the end
/// not all of them are still running.
fn steady_rate(seen: &[(f64, u64)]) -> Option<f64> {
    let total = seen.last()?.1;
    let at = |share: f64| {
        let wanted = total as f64 * share;
        seen.iter().find(|(_, b)| *b as f64 >= wanted)
    };
    let (from, to) = (at(0.2)?, at(0.9)?);
    let (secs, bytes) = (to.0 - from.0, to.1 - from.1);
    if secs >= 0.1 && bytes > 0 {
        return Some(bytes as f64 / secs);
    }
    // Over before a middle could be seen.
    let first = seen.iter().rev().find(|(_, b)| *b == 0)?;
    let last = seen.iter().find(|(_, b)| *b == total)?;
    (total > 0 && last.0 > first.0).then(|| total as f64 / (last.0 - first.0))
}

fn upload(plan: &Plan, cancel: &AtomicBool) -> Result<Direction, Failure> {
    let url = format!("{}/__up", plan.server);
    let each = plan.up() / STREAMS;
    let length = format!("Content-Length: {each}");
    let mut arrived = Arrived::new();
    let mut all = Vec::new();
    for _ in 0..STREAMS {
        // Without the empty "Expect" the server is first asked for permission.
        let started = curl(&["-X", "POST", "-T", "-", "-H", "Expect:", "-H", &length])
            // The length is known, so nothing has to be sent in chunks.
            .args(["-H", "Transfer-Encoding:"])
            .args(["-H", "Content-Type: application/octet-stream"])
            .args(["-o", "/dev/null", "-w"])
            .arg("%{size_upload} %{time_pretransfer} %{time_total} %{local_port}")
            .arg(&url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let mut child = match started {
            Ok(c) => c,
            Err(e) => {
                stop(&mut all);
                return Err(failed(e));
            }
        };
        if let Some(mut pipe) = child.stdin.take() {
            thread::spawn(move || {
                let zeros = [0u8; 1 << 14];
                let mut left = each;
                while left > 0 {
                    let n = left.min(zeros.len() as u64) as usize;
                    // Fails once curl ends, which ends this thread too.
                    if pipe.write_all(&zeros[..n]).is_err() {
                        return;
                    }
                    left -= n as u64;
                }
            });
        }
        all.push(child);
    }
    loop {
        if cancel.load(Ordering::Relaxed) {
            stop(&mut all);
            return Err(Failure::Cancelled);
        }
        arrived.look_if_due();
        if all.iter_mut().all(|c| !matches!(c.try_wait(), Ok(None))) {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let mut cut_off = false;
    let reports: Vec<String> = all
        .into_iter()
        .filter_map(|mut c| {
            // curl reports what it sent even when the server refused it.
            let code = c.wait().ok()?.code()?;
            if code != 0 && code != TIME_IS_UP {
                return None;
            }
            cut_off |= code == TIME_IS_UP;
            let mut text = String::new();
            c.stdout.take()?.read_to_string(&mut text).ok()?;
            Some(text)
        })
        .collect();
    if !cut_off {
        return Ok(sent(&reports));
    }
    let ports: Vec<u16> = reports
        .iter()
        .filter_map(|r| r.split_whitespace().nth(3)?.parse().ok())
        .collect();
    Ok(arrived.of(&ports))
}

const LOOK_EVERY: Duration = Duration::from_millis(200);

/// What the other side has confirmed. When time runs out, curl also counts
/// what still waits in the queues of this machine, and on a slow line that is
/// a good part of it.
struct Arrived {
    network: NetworkCollector,
    started: Instant,
    last: Instant,
    /// Put on the line since the start, by local port.
    sent: HashMap<u16, f64>,
    /// Confirmed by the other side.
    seen: Vec<(f64, HashMap<u16, f64>)>,
}

impl Arrived {
    fn new() -> Self {
        let mut network = NetworkCollector::new();
        network.sample();
        Self {
            network,
            started: Instant::now(),
            last: Instant::now(),
            sent: HashMap::new(),
            seen: Vec::new(),
        }
    }

    fn look_if_due(&mut self) {
        if self.last.elapsed() < LOOK_EVERY {
            return;
        }
        let sample = self.network.sample();
        let now = Instant::now();
        let secs = now.duration_since(self.last).as_secs_f64();
        self.last = now;
        let mut arrived = HashMap::new();
        for c in &sample.connections {
            let sent = self.sent.entry(c.local.port()).or_default();
            *sent += c.tx_bps * secs;
            let on_the_way = c.health.queued_bytes.saturating_sub(c.health.unsent_bytes);
            arrived.insert(c.local.port(), (*sent - f64::from(on_the_way)).max(0.0));
        }
        let at = now.duration_since(self.started).as_secs_f64();
        self.seen.push((at, arrived));
    }

    fn of(&self, ports: &[u16]) -> Direction {
        let sum = |all: &HashMap<u16, f64>| ports.iter().filter_map(|p| all.get(p)).sum::<f64>();
        let mut seen = vec![(0.0, 0)];
        // The last look finds only the connections that are still open.
        for (t, all) in &self.seen {
            if ports.iter().all(|p| all.contains_key(p)) {
                seen.push((*t, sum(all) as u64));
            }
        }
        let last = seen[seen.len() - 1];
        Direction {
            bps: steady_rate(&seen),
            bytes: last.1,
            secs: last.0,
            delays: Delays::default(),
        }
    }
}

/// `time_total` ends with the server's answer, so all of it has arrived.
fn sent(reports: &[String]) -> Direction {
    let all: Vec<(u64, f64, f64)> = reports
        .iter()
        .filter_map(|r| {
            let mut f = r.split_whitespace();
            let size = f.next()?.parse().ok()?;
            Some((size, f.next()?.parse().ok()?, f.next()?.parse().ok()?))
        })
        .filter(|(size, begun, ended)| *size > 0 && ended > begun)
        .collect();
    let bytes = all.iter().map(|r| r.0).sum();
    let begun = all.iter().map(|r| r.1).fold(f64::INFINITY, f64::min);
    let ended = all.iter().map(|r| r.2).fold(0.0, f64::max);
    Direction {
        bps: (bytes > 0).then(|| bytes as f64 / (ended - begun)),
        bytes,
        secs: if bytes > 0 { ended - begun } else { 0.0 },
        delays: Delays::default(),
    }
}

#[cfg(test)]
#[path = "speed_tests.rs"]
mod tests;
