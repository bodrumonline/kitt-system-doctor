//! Per-connection, per-process and per-service TCP throughput and link health.
//!
//! Counters come from the kernel's own `tcp_info` through `sock_diag`, so no
//! packet capture, root or helper is needed. Sockets that close between two
//! samples are still counted: the kernel announces their final counters on the
//! destroy multicast groups.
//!
//! UDP (QUIC included) has no per-socket byte counter. Processes holding UDP
//! sockets are therefore flagged, and never reported as using no network.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

use crate::cgroup;
use crate::cgroup_index::{self, CgroupIndex};
use crate::netlink::{NLM_F_DUMP, Socket, attrs, u32_at, u64_at};
use crate::processes::{ProcId, start_ticks};
use crate::reading::{Reading, Why};

const SOURCE: &str = "sock_diag tcp_info";
const SOCK_DIAG_BY_FAMILY: u16 = 20;
const TCPDIAG_GETSOCK: u16 = 18;
const INET_DIAG_INFO: u16 = 2;
const INET_DIAG_CGROUP_ID: u16 = 21;
const DESTROY_GROUPS: [u32; 2] = [1, 3];
const MSG_LEN: usize = 72;
/// `tcp_info` up to and including `tcpi_bytes_retrans` (Linux 4.19).
const TCP_INFO_MIN: usize = 216;
/// Every state that carries data; excludes TIME_WAIT, CLOSE and LISTEN.
const TCP_STATES: u32 = 1 << 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 5 | 1 << 8 | 1 << 9 | 1 << 11;
/// Shortest time between two searches through every process.
const FULL_FD_SCAN_EVERY: Duration = Duration::from_secs(5);
/// Sockets of other users' processes stay unresolved for good, so looking for
/// them again is only worth it now and then.
const RETRY_UNRESOLVED_EVERY: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Connection {
    pub local: SocketAddr,
    pub remote: SocketAddr,
    /// Both ends are on this machine; such traffic never reaches the link.
    pub same_host: bool,
    pub process: Reading<ProcId>,
    pub service: Option<String>,
    /// Cgroup of the socket, which names the systemd unit behind it.
    pub cgroup: Option<String>,
    /// Payload only.
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// The same traffic as the network interface counts it, with headers.
    pub rx_wire_bps: f64,
    pub tx_wire_bps: f64,
    pub health: TcpHealth,
}

/// A UDP socket. Its traffic has no counter; see [`crate::udp`].
#[derive(Clone, Debug)]
pub struct UdpSocket {
    pub local: SocketAddr,
    /// Set when the program tied the socket to one server, as browsers do for
    /// QUIC. Most other UDP sockets have none.
    pub remote: Option<SocketAddr>,
    pub process: Reading<ProcId>,
    pub cgroup: Option<String>,
}

/// Evidence for why a connection is slow. Shares are of the sampled interval.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TcpHealth {
    pub rtt_ms: f64,
    /// Lowest RTT the kernel saw recently; `rtt_ms - min_rtt_ms` is queueing.
    pub min_rtt_ms: f64,
    pub retransmit_bps: f64,
    pub delivery_bps: f64,
    /// The sender had too little data to measure the path's capacity.
    pub app_limited: bool,
    pub busy_share: f64,
    /// Blocked by the remote side's receive window.
    pub remote_window_share: f64,
    pub send_buffer_share: f64,
    /// Handed over by the program but not confirmed by the other side, and
    /// the part of it that has not even left yet.
    pub queued_bytes: u32,
    pub unsent_bytes: u32,
    /// Received but not yet read by the program.
    pub unread_bytes: u32,
    /// Share of received segments that arrived out of order: a sign of loss
    /// or reordering on the way here.
    pub out_of_order_share: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// Loopback traffic, kept apart from link usage.
    pub same_host_bps: f64,
    pub tcp_sockets: u32,
    pub udp_sockets: u32,
}

#[derive(Clone, Debug)]
pub struct ServiceUsage {
    pub service: String,
    pub usage: Usage,
}

#[derive(Clone, Debug, Default)]
pub struct NetworkSample {
    pub status: Reading<()>,
    pub connections: Vec<Connection>,
    pub udp: Vec<UdpSocket>,
    pub processes: HashMap<ProcId, Usage>,
    pub services: Vec<ServiceUsage>,
    /// TCP traffic on the link in total, and the part without a known process.
    pub tcp: Usage,
    pub unknown_process: Usage,
    /// Close notifications were dropped, so short connections may be missing.
    pub incomplete: bool,
}

impl NetworkSample {
    pub fn process(&self, id: ProcId, own_user: bool) -> (Reading<f64>, Reading<f64>, bool) {
        if let Some(w) = self.status.why() {
            return (Reading::Unmeasured(w), Reading::Unmeasured(w), false);
        }
        match self.processes.get(&id) {
            Some(u) if u.tcp_sockets == 0 && u.udp_sockets > 0 => (
                Reading::Unmeasured(Why::NotReported),
                Reading::Unmeasured(Why::NotReported),
                true,
            ),
            Some(u) => (
                Reading::new(u.rx_bps, SOURCE),
                Reading::new(u.tx_bps, SOURCE),
                u.udp_sockets > 0,
            ),
            None if own_user => (Reading::new(0.0, SOURCE), Reading::new(0.0, SOURCE), false),
            None => (
                Reading::Unmeasured(Why::PermissionDenied),
                Reading::Unmeasured(Why::PermissionDenied),
                false,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Counters {
    received: u64,
    sent: u64,
    retransmitted: u64,
    busy_us: u64,
    remote_window_us: u64,
    send_buffer_us: u64,
    segments_in: u64,
    segments_out: u64,
    out_of_order: u64,
}

struct Socks {
    cookie: u64,
    local: SocketAddr,
    remote: SocketAddr,
    inode: u32,
    cgroup: u64,
    counters: Counters,
    health: TcpHealth,
}

#[derive(Clone)]
struct Tracked {
    counters: Counters,
    inode: u32,
    cgroup: Option<String>,
    owner: Option<ProcId>,
}

pub struct NetworkCollector {
    diag: std::io::Result<Socket>,
    closed: Option<Socket>,
    tracked: HashMap<u64, Tracked>,
    owners: HashMap<u32, Option<ProcId>>,
    cgroups: CgroupIndex,
    last: Option<Instant>,
    last_full_scan: Option<Instant>,
}

impl NetworkCollector {
    pub fn new() -> Self {
        Self {
            diag: Socket::open(libc::NETLINK_SOCK_DIAG),
            closed: open_closed().ok(),
            tracked: HashMap::new(),
            owners: HashMap::new(),
            cgroups: CgroupIndex::default(),
            last: None,
            last_full_scan: None,
        }
    }

    pub fn sample(&mut self) -> NetworkSample {
        let diag = match &mut self.diag {
            Ok(d) => d,
            Err(e) => {
                return NetworkSample {
                    status: Reading::Unmeasured(Why::from(&*e)),
                    ..Default::default()
                };
            }
        };
        let mut open = Vec::new();
        let mut udp = Vec::new();
        let mut result: std::io::Result<()> = Ok(());
        for family in [libc::AF_INET as u8, libc::AF_INET6 as u8] {
            result = result.and(dump_udp(diag, family, |b| udp.extend(parse_udp(b))));
        }
        // Last, so that `now` is as close as possible to the byte counters.
        result = result.and(dump_tcp(diag, |b| open.extend(parse(b))));
        let now = Instant::now();
        if let Err(e) = result {
            return NetworkSample {
                status: Reading::Unmeasured(Why::from(&e)),
                ..Default::default()
            };
        }
        let mut closed = Vec::new();
        // Without the close notifications short connections go missing.
        let incomplete = match &mut self.closed {
            Some(s) => s.drain(|b| closed.extend(parse(b))).unwrap_or(true),
            None => true,
        };

        self.resolve_owners(&open, &udp, now);

        let elapsed = self.last.map(|t| now.duration_since(t).as_secs_f64());
        self.last = Some(now);
        let Some(secs) = elapsed.filter(|s| *s > 0.0) else {
            for s in open {
                let t = self.track(&s);
                self.tracked.insert(s.cookie, t);
            }
            return NetworkSample::default();
        };

        let mut out = NetworkSample {
            status: Reading::new((), SOURCE),
            incomplete,
            ..Default::default()
        };
        let mut services: HashMap<String, Usage> = HashMap::new();
        let mut next = HashMap::with_capacity(open.len());
        let still_open: HashSet<u64> = open.iter().map(|s| s.cookie).collect();
        let finished = closed
            .into_iter()
            .filter(|s| !still_open.contains(&s.cookie));
        for (s, is_open) in open
            .into_iter()
            .map(|s| (s, true))
            .chain(finished.map(|s| (s, false)))
        {
            // A socket first seen now was opened since the previous sample,
            // so all its traffic belongs to this interval.
            let before = self.tracked.get(&s.cookie).map(|t| t.counters);
            let before = before.unwrap_or_default();
            let t = self.track(&s);
            let c = connection(&s, before, &t, secs);
            add(&mut out, &mut services, &c, is_open);
            out.connections.push(c);
            if is_open {
                next.insert(s.cookie, t);
            }
        }
        self.tracked = next;

        for s in udp {
            let owner = self.owners.get(&s.inode).copied().flatten();
            let cgroup = self.cgroup(s.cgroup);
            if let Some(id) = owner {
                out.processes.entry(id).or_default().udp_sockets += 1;
            }
            if let Some(service) = cgroup.as_deref().and_then(service_name) {
                services.entry(service).or_default().udp_sockets += 1;
            }
            out.udp.push(UdpSocket {
                local: s.local,
                remote: s.remote,
                process: owned_by(owner),
                cgroup,
            });
        }
        out.services = services
            .into_iter()
            .map(|(service, usage)| ServiceUsage { service, usage })
            .collect();
        out.services.sort_by(|a, b| {
            let k = |u: &Usage| u.rx_bps + u.tx_bps;
            k(&b.usage)
                .total_cmp(&k(&a.usage))
                .then_with(|| a.service.cmp(&b.service))
        });
        out
    }

    fn track(&mut self, s: &Socks) -> Tracked {
        let old = self.tracked.get(&s.cookie);
        // The kernel clears the inode and cgroup of a socket its process has
        // already closed; what was learnt while it was open still holds.
        let inode = match (s.inode, old) {
            (0, Some(o)) => o.inode,
            (i, _) => i,
        };
        let old_cgroup = old.and_then(|o| o.cgroup.clone());
        let old_owner = old.and_then(|o| o.owner);
        Tracked {
            counters: s.counters,
            inode,
            cgroup: old_cgroup.or_else(|| self.cgroup(s.cgroup)),
            owner: self.owners.get(&inode).copied().flatten().or(old_owner),
        }
    }

    fn cgroup(&mut self, id: u64) -> Option<String> {
        if id == 0 {
            return None;
        }
        self.cgroups.path(id).map(str::to_string)
    }

    /// Map socket inodes to processes, reading file descriptors only for
    /// sockets not seen before and only in the cgroup that created them.
    fn resolve_owners(&mut self, tcp: &[Socks], udp: &[UdpOwner], now: Instant) {
        let live: HashMap<u32, u64> = tcp
            .iter()
            .map(|s| (s.inode, s.cgroup))
            .chain(udp.iter().map(|s| (s.inode, s.cgroup)))
            .filter(|(inode, _)| *inode != 0)
            .collect();
        self.owners.retain(|i, _| live.contains_key(i));
        let alive: HashSet<ProcId> = self
            .owners
            .values()
            .flatten()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .filter(|id| start_ticks(id.pid) == Some(id.start_ticks))
            .collect();
        self.owners
            .retain(|_, o| o.is_none_or(|id| alive.contains(&id)));

        let mut wanted: HashSet<u32> = live
            .keys()
            .filter(|i| !self.owners.contains_key(i))
            .copied()
            .collect();
        let groups: HashSet<u64> = wanted.iter().map(|i| live[i]).collect();
        for g in groups {
            if let Some(path) = self.cgroups.path(g) {
                let pids = cgroup_index::pids(path);
                scan_fds(pids, &mut wanted, &mut self.owners);
            }
        }
        let due = |every| {
            self.last_full_scan
                .is_none_or(|t| now.duration_since(t) >= every)
        };
        // A process can hand a socket to another cgroup or move itself.
        if due(RETRY_UNRESOLVED_EVERY) {
            let unresolved = self.owners.iter().filter(|(_, o)| o.is_none());
            wanted.extend(unresolved.map(|(i, _)| *i));
        }
        if !wanted.is_empty() && due(FULL_FD_SCAN_EVERY) {
            scan_fds(all_pids(), &mut wanted, &mut self.owners);
            self.last_full_scan = Some(now);
            // Only now is it known that no readable process holds them.
            self.owners.extend(wanted.into_iter().map(|i| (i, None)));
        }
    }
}

impl Default for NetworkCollector {
    fn default() -> Self {
        Self::new()
    }
}

/// Which connections hold received data their program has not read yet.
/// One look says little, because a program may be between two reads.
#[derive(Default)]
pub struct UnreadWatch {
    diag: Option<Socket>,
    waiting: HashMap<(SocketAddr, SocketAddr), u32>,
    looks: u32,
}

impl UnreadWatch {
    /// A program that keeps up leaves less than this behind.
    const WAITING_BYTES: u32 = 16 * 1024;

    pub fn new() -> Self {
        Self {
            diag: Socket::open(libc::NETLINK_SOCK_DIAG).ok(),
            ..Self::default()
        }
    }

    pub fn look(&mut self) {
        let Some(diag) = &mut self.diag else { return };
        let mut now = Vec::new();
        let done = dump_tcp(diag, |b| {
            now.extend(
                parse(b)
                    .filter(|s| s.health.unread_bytes >= Self::WAITING_BYTES)
                    .map(|s| (s.local, s.remote)),
            );
        });
        if done.is_ok() {
            self.looks += 1;
            for c in now {
                *self.waiting.entry(c).or_default() += 1;
            }
        }
    }

    /// In how many of all looks data was waiting.
    pub fn of(&self, c: &Connection) -> (u32, u32) {
        (
            self.waiting.get(&(c.local, c.remote)).copied().unwrap_or(0),
            self.looks,
        )
    }
}

fn open_closed() -> std::io::Result<Socket> {
    let s = Socket::open(libc::NETLINK_SOCK_DIAG)?;
    s.set_receive_buffer(1 << 20)?;
    for g in DESTROY_GROUPS {
        s.join(g)?;
    }
    Ok(s)
}

/// The older request type covers IPv4 and IPv6 in one pass. Each pass walks
/// the kernel's whole connection table (about 7 ms with 64 GB of RAM), so two
/// passes would double the cost of a sample.
fn dump_tcp(sock: &mut Socket, mut each: impl FnMut(&[u8])) -> std::io::Result<()> {
    let mut req = vec![0, 0, 0, 1 << (INET_DIAG_INFO - 1)];
    req.resize(52, 0);
    req.extend(TCP_STATES.to_ne_bytes());
    req.resize(60, 0);
    sock.request(TCPDIAG_GETSOCK, NLM_F_DUMP, &req, |_, b| each(b))
}

fn dump_udp(sock: &mut Socket, family: u8, mut each: impl FnMut(&[u8])) -> std::io::Result<()> {
    let mut req = vec![family, libc::IPPROTO_UDP as u8, 0, 0];
    req.extend(u32::MAX.to_ne_bytes());
    req.resize(56, 0);
    sock.request(SOCK_DIAG_BY_FAMILY, NLM_F_DUMP, &req, |_, b| each(b))
}

fn parse(body: &[u8]) -> Option<Socks> {
    if body.len() < MSG_LEN {
        return None;
    }
    let mut info = None;
    let mut cgroup = 0;
    for (t, v) in attrs(&body[MSG_LEN..]) {
        match t {
            INET_DIAG_INFO if v.len() >= TCP_INFO_MIN => info = Some(v),
            INET_DIAG_CGROUP_ID => cgroup = u64_at(v, 0),
            _ => {}
        }
    }
    let i = info?;
    let us_to_ms = |at| u32_at(i, at) as f64 / 1000.0;
    Some(Socks {
        cookie: u64_at(body, 44),
        local: address(body, 4, 8),
        remote: address(body, 6, 24),
        inode: u32_at(body, 68),
        cgroup,
        counters: Counters {
            received: u64_at(i, 128),
            sent: u64_at(i, 200),
            retransmitted: u64_at(i, 208),
            busy_us: u64_at(i, 168),
            remote_window_us: u64_at(i, 176),
            send_buffer_us: u64_at(i, 184),
            segments_in: u32_at(i, 140).into(),
            segments_out: u32_at(i, 136).into(),
            // Newer than the rest of the structure (Linux 5.4).
            out_of_order: if i.len() >= 228 {
                u32_at(i, 224).into()
            } else {
                0
            },
        },
        health: TcpHealth {
            rtt_ms: us_to_ms(68),
            min_rtt_ms: us_to_ms(148),
            delivery_bps: u64_at(i, 160) as f64,
            app_limited: i[7] & 1 != 0,
            unsent_bytes: u32_at(i, 144),
            unread_bytes: u32_at(body, 56),
            queued_bytes: u32_at(body, 60),
            ..Default::default()
        },
    })
}

struct UdpOwner {
    local: SocketAddr,
    remote: Option<SocketAddr>,
    inode: u32,
    cgroup: u64,
}

fn parse_udp(body: &[u8]) -> Option<UdpOwner> {
    let cgroup = attrs(body.get(MSG_LEN..)?)
        .find(|(t, _)| *t == INET_DIAG_CGROUP_ID)
        .map_or(0, |(_, v)| u64_at(v, 0));
    let remote = address(body, 6, 24);
    Some(UdpOwner {
        local: address(body, 4, 8),
        remote: (remote.port() != 0).then_some(remote),
        inode: u32_at(body, 68),
        cgroup,
    })
}

fn address(body: &[u8], port_at: usize, addr_at: usize) -> SocketAddr {
    let port = u16::from_be_bytes([body[port_at], body[port_at + 1]]);
    let raw: [u8; 16] = body[addr_at..addr_at + 16].try_into().unwrap_or([0; 16]);
    let ip = if body[0] == libc::AF_INET as u8 {
        IpAddr::V4(Ipv4Addr::new(raw[0], raw[1], raw[2], raw[3]))
    } else {
        Ipv6Addr::from(raw).to_canonical()
    };
    SocketAddr::new(ip, port)
}

/// Name of the application or service a cgroup path stands for.
pub fn service_name(cgroup: &str) -> Option<String> {
    cgroup::app_id_from_path(cgroup).or_else(|| cgroup::unit(cgroup).map(str::to_string))
}

fn owned_by(owner: Option<ProcId>) -> Reading<ProcId> {
    match owner {
        Some(id) => Reading::new(id, "/proc/PID/fd"),
        None => Reading::Unmeasured(Why::PermissionDenied),
    }
}

/// Ethernet, IP and TCP headers with the usual timestamp option.
fn header_bytes(local: IpAddr) -> f64 {
    let ip = if local.is_ipv4() { 20 } else { 40 };
    (14 + ip + 32) as f64
}

fn connection(s: &Socks, before: Counters, t: &Tracked, secs: f64) -> Connection {
    let d = |now: u64, old: u64| now.saturating_sub(old) as f64;
    let c = s.counters;
    let share = |now, old| (d(now, old) / (secs * 1e6)).clamp(0.0, 1.0);
    let rx = d(c.received, before.received) / secs;
    let tx = d(c.sent, before.sent) / secs;
    let segments_in = d(c.segments_in, before.segments_in);
    Connection {
        local: s.local,
        remote: s.remote,
        same_host: s.remote.ip().is_loopback() || s.remote.ip() == s.local.ip(),
        process: owned_by(t.owner),
        service: t.cgroup.as_deref().and_then(service_name),
        cgroup: t.cgroup.clone(),
        rx_bps: rx,
        tx_bps: tx,
        rx_wire_bps: rx + segments_in / secs * header_bytes(s.local.ip()),
        tx_wire_bps: tx
            + d(c.segments_out, before.segments_out) / secs * header_bytes(s.local.ip()),
        health: TcpHealth {
            retransmit_bps: d(c.retransmitted, before.retransmitted) / secs,
            busy_share: share(c.busy_us, before.busy_us),
            remote_window_share: share(c.remote_window_us, before.remote_window_us),
            send_buffer_share: share(c.send_buffer_us, before.send_buffer_us),
            out_of_order_share: d(c.out_of_order, before.out_of_order) / segments_in.max(1.0),
            ..s.health
        },
    }
}

fn add(
    out: &mut NetworkSample,
    services: &mut HashMap<String, Usage>,
    c: &Connection,
    is_open: bool,
) {
    let to = |u: &mut Usage| {
        if c.same_host {
            u.same_host_bps += c.rx_bps + c.tx_bps;
        } else {
            u.rx_bps += c.rx_bps;
            u.tx_bps += c.tx_bps;
        }
        u.tcp_sockets += is_open as u32;
    };
    to(&mut out.tcp);
    match c.process.get() {
        Some(id) => to(out.processes.entry(id).or_default()),
        None => to(&mut out.unknown_process),
    }
    if let Some(s) = &c.service {
        to(services.entry(s.clone()).or_default());
    }
}

pub fn all_pids() -> Vec<u32> {
    fs::read_dir("/proc")
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn scan_fds(pids: Vec<u32>, wanted: &mut HashSet<u32>, owners: &mut HashMap<u32, Option<ProcId>>) {
    for pid in pids {
        if wanted.is_empty() {
            return;
        }
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(target) = fs::read_link(fd.path()) else {
                continue;
            };
            let Some(inode) = target.to_str().and_then(socket_inode) else {
                continue;
            };
            if wanted.contains(&inode)
                && let Some(start_ticks) = start_ticks(pid)
            {
                wanted.remove(&inode);
                owners.insert(inode, Some(ProcId { pid, start_ticks }));
            }
        }
    }
}

fn socket_inode(link: &str) -> Option<u32> {
    link.strip_prefix("socket:[")?
        .strip_suffix(']')?
        .parse()
        .ok()
}

#[cfg(test)]
#[path = "network_tests.rs"]
mod tests;
