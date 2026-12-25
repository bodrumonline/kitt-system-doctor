//! On-demand round-trip measurement with unprivileged ICMP echo sockets.
//! Nothing here runs unless a caller asks for it.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Latency {
    pub sent: u32,
    pub received: u32,
    pub min_ms: f64,
    pub median_ms: f64,
    /// Nine of ten replies were at least this fast.
    pub p90_ms: f64,
    pub max_ms: f64,
    /// Mean change from one answer to the next. Calls and games suffer from
    /// this more than from an even delay.
    pub jitter_ms: f64,
}

impl Latency {
    /// Lost share of all requests, 0..1.
    pub fn loss(&self) -> f64 {
        f64::from(self.sent.saturating_sub(self.received)) / f64::from(self.sent.max(1))
    }
}

/// IPv4 default gateway and its interface, from the kernel routing table.
pub fn default_gateway() -> Option<(Ipv4Addr, String)> {
    parse_gateway(&fs::read_to_string("/proc/net/route").ok()?)
}

fn parse_gateway(table: &str) -> Option<(Ipv4Addr, String)> {
    table
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let gw = u32::from_str_radix(f.get(2)?, 16).ok()?;
            let metric: u32 = f.get(6)?.parse().ok()?;
            let is_default = *f.get(1)? == "00000000" && *f.get(7)? == "00000000";
            (is_default && gw != 0).then(|| (metric, gw, f[0].to_string()))
        })
        .min_by_key(|(metric, ..)| *metric)
        .map(|(_, gw, iface)| (Ipv4Addr::from(gw.to_ne_bytes()), iface))
}

/// How long after the last request an answer still counts. Full queues hold
/// packets for more than a second; giving up early would call that loss.
const LATE: Duration = Duration::from_secs(3);

/// Echo `count` times. `Ok(None)` means no reply came back at all. Requests
/// leave at a fixed pace, whether or not earlier ones have been answered.
pub fn ping(target: Ipv4Addr, count: u32, interval: Duration) -> io::Result<Option<Latency>> {
    ping_while(target, count, interval, &AtomicBool::new(true))
}

/// The same, but no new request leaves once `go_on` is false.
pub fn ping_while(
    target: Ipv4Addr,
    count: u32,
    interval: Duration,
    go_on: &AtomicBool,
) -> io::Result<Option<Latency>> {
    let sock = open(target, LATE)?;
    let mut sent = 0;
    let mut waiting: HashMap<u16, Instant> = HashMap::new();
    let mut rtts = Vec::new();
    for seq in 0..count {
        let now = Instant::now();
        waiting.insert(seq as u16, now);
        send(&sock, seq as u16)?;
        sent += 1;
        let last = seq + 1 == count || !go_on.load(Ordering::Relaxed);
        let until = now + if last { LATE } else { interval };
        while !(last && waiting.is_empty()) && readable(&sock, until)? {
            let answer = receive(&sock)?;
            let at = Instant::now();
            if let Some(sent) = answer.and_then(|seq| waiting.remove(&seq)) {
                rtts.push((at - sent).as_secs_f64() * 1000.0);
            }
        }
        if last {
            break;
        }
    }
    Ok(summarize(sent, rtts))
}

/// Waits for an answer until the given moment.
fn readable(sock: &OwnedFd, until: Instant) -> io::Result<bool> {
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(false);
        }
        let mut fd = libc::pollfd {
            fd: sock.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = left.as_micros().div_ceil(1000) as i32;
        // SAFETY: `fd` is one valid pollfd that outlives the call.
        match unsafe { libc::poll(&raw mut fd, 1, ms) } {
            0 => return Ok(false),
            n if n > 0 => return Ok(true),
            _ => {
                let e = io::Error::last_os_error();
                if e.kind() != io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        }
    }
}

fn summarize(sent: u32, mut rtts: Vec<f64>) -> Option<Latency> {
    let steps = rtts.windows(2).map(|w| (w[1] - w[0]).abs());
    let jitter_ms = steps.sum::<f64>() / rtts.len().saturating_sub(1).max(1) as f64;
    rtts.sort_by(f64::total_cmp);
    Some(Latency {
        sent,
        received: rtts.len() as u32,
        min_ms: *rtts.first()?,
        median_ms: rtts[rtts.len() / 2],
        p90_ms: rtts[(rtts.len() * 9).div_ceil(10).saturating_sub(1)],
        max_ms: *rtts.last()?,
        jitter_ms,
    })
}

/// A router on the way to a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hop {
    pub distance: u8,
    pub address: Ipv4Addr,
    pub rtt_ms: f64,
}

/// Routers towards `target` up to the first one on the internet, found by
/// echo requests that expire on the way. Silent routers are left out.
pub fn hops(target: Ipv4Addr) -> io::Result<Vec<Hop>> {
    // Many routers stay silent; several in a row will not end soon.
    walk(target, 10, 3, crate::route::is_public).map(|(mut hops, reached)| {
        if reached {
            hops.pop();
        }
        hops
    })
}

/// The whole way to `target`, and whether it answered at the end of it.
pub fn trace(target: Ipv4Addr) -> io::Result<(Vec<Hop>, bool)> {
    // Some networks hide every router, yet the target itself answers.
    walk(target, 30, 30, |_| false)
}

fn walk(
    target: Ipv4Addr,
    limit: u8,
    patience: u32,
    enough: impl Fn(Ipv4Addr) -> bool,
) -> io::Result<(Vec<Hop>, bool)> {
    const TIMEOUT: Duration = Duration::from_millis(600);
    let mut silent = 0;
    let sock = open(target, TIMEOUT)?;
    set_option(&sock, libc::IPPROTO_IP, libc::IP_RECVERR, 1)?;
    let mut found = Vec::new();
    for distance in 1..=limit {
        set_option(&sock, libc::IPPROTO_IP, libc::IP_TTL, distance.into())?;
        let started = Instant::now();
        match echo(&sock, 1000 + u16::from(distance), TIMEOUT) {
            Ok(Some(rtt)) => {
                found.push(Hop {
                    distance,
                    address: target,
                    rtt_ms: rtt.as_secs_f64() * 1000.0,
                });
                return Ok((found, true));
            }
            Ok(None) if silent + 1 == patience => break,
            Ok(None) => silent += 1,
            Err(e) if e.raw_os_error() == Some(libc::EHOSTUNREACH) => {
                silent = 0;
                let rtt_ms = started.elapsed().as_secs_f64() * 1000.0;
                if let Some(address) = expired_at(&sock) {
                    found.push(Hop {
                        distance,
                        address,
                        rtt_ms,
                    });
                    if enough(address) {
                        break;
                    }
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok((found, false))
}

/// Address of the router that reported the last expired request.
fn expired_at(sock: &OwnedFd) -> Option<Ipv4Addr> {
    let mut data = [0u8; 128];
    let mut control = [0u64; 64];
    let mut iov = libc::iovec {
        iov_base: data.as_mut_ptr().cast(),
        iov_len: data.len(),
    };
    // SAFETY: msghdr is a plain C struct for which all-zero is valid.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &raw mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = size_of_val(&control) as _;
    let flags = libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT;
    // SAFETY: every buffer in `msg` outlives the call and its length is
    // right; the control messages are walked with the kernel's own macros.
    unsafe {
        if libc::recvmsg(sock.as_raw_fd(), &raw mut msg, flags) < 0 {
            return None;
        }
        let mut c = libc::CMSG_FIRSTHDR(&raw const msg);
        while let Some(h) = c.as_ref() {
            if h.cmsg_level == libc::IPPROTO_IP && h.cmsg_type == libc::IP_RECVERR {
                let e = libc::CMSG_DATA(c).cast::<libc::sock_extended_err>();
                let from = libc::SO_EE_OFFENDER(e).cast::<libc::sockaddr_in>();
                let from = std::ptr::read_unaligned(from);
                return (i32::from(from.sin_family) == libc::AF_INET)
                    .then(|| Ipv4Addr::from(from.sin_addr.s_addr.to_ne_bytes()));
            }
            c = libc::CMSG_NXTHDR(&raw const msg, c);
        }
    }
    None
}

fn set_option(sock: &OwnedFd, level: i32, name: i32, value: i32) -> io::Result<()> {
    // SAFETY: `value` lives across the call and the length matches it.
    let r = unsafe {
        libc::setsockopt(
            sock.as_raw_fd(),
            level,
            name,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

fn open(target: Ipv4Addr, timeout: Duration) -> io::Result<OwnedFd> {
    // SAFETY: plain syscall without pointers; the result is checked below.
    let fd = unsafe {
        libc::socket(
            libc::AF_INET,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::IPPROTO_ICMP,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` was just returned by socket() and has no other owner.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let addr = libc::sockaddr_in {
        sin_family: libc::AF_INET as u16,
        sin_port: 0,
        sin_addr: libc::in_addr {
            s_addr: u32::from_ne_bytes(target.octets()),
        },
        sin_zero: [0; 8],
    };
    let wait = libc::timeval {
        tv_sec: timeout.as_secs() as _,
        tv_usec: timeout.subsec_micros() as _,
    };
    // SAFETY: both structs live across the calls and the lengths match them.
    let ok = unsafe {
        libc::setsockopt(
            fd.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const wait).cast(),
            size_of::<libc::timeval>() as u32,
        ) == 0
            && libc::connect(
                fd.as_raw_fd(),
                (&raw const addr).cast(),
                size_of::<libc::sockaddr_in>() as u32,
            ) == 0
    };
    if ok {
        Ok(fd)
    } else {
        Err(io::Error::last_os_error())
    }
}

fn echo(sock: &OwnedFd, seq: u16, timeout: Duration) -> io::Result<Option<Duration>> {
    let started = Instant::now();
    send(sock, seq)?;
    while started.elapsed() < timeout {
        match receive(sock) {
            Ok(Some(s)) if s == seq => return Ok(Some(started.elapsed())),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

fn send(sock: &OwnedFd, seq: u16) -> io::Result<()> {
    const ECHO_REQUEST: u8 = 8;
    // The kernel fills in the identifier and checksum for ping sockets.
    let mut packet = [0u8; 64];
    packet[0] = ECHO_REQUEST;
    packet[6..8].copy_from_slice(&seq.to_be_bytes());
    // SAFETY: `packet` is valid for its full length during the call.
    let n = unsafe { libc::send(sock.as_raw_fd(), packet.as_ptr().cast(), packet.len(), 0) };
    if n < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Number of the next answer, `None` for anything that is not one.
fn receive(sock: &OwnedFd) -> io::Result<Option<u16>> {
    let mut reply = [0u8; 128];
    // SAFETY: the kernel writes at most `reply.len()` bytes into `reply`.
    let n = unsafe { libc::recv(sock.as_raw_fd(), reply.as_mut_ptr().cast(), reply.len(), 0) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.kind() == io::ErrorKind::Interrupted {
            Ok(None)
        } else {
            Err(e)
        };
    }
    Ok((n >= 8).then(|| u16::from_be_bytes([reply[6], reply[7]])))
}

#[cfg(test)]
#[path = "latency_tests.rs"]
mod tests;
