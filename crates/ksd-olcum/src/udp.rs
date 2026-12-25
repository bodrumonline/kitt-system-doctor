//! UDP and QUIC traffic, which the kernel does not count per socket.
//!
//! Without privileges the amount on the link is still known exactly enough:
//! everything the interface moved minus all TCP on it. Who caused it is known
//! only when a single program holds UDP sockets. For exact numbers per process
//! an administrator can attach a counter to the kernel's UDP functions; see
//! [`counter_command`].

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::network::Connection;

/// Payload and header estimate of TCP can be off by a few percent (other
/// header options, packets still in flight), so less than this is not UDP.
const TOLERANCE: f64 = 0.05;
const FLOOR_BPS: f64 = 12_500.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rates {
    pub rx_bps: f64,
    pub tx_bps: f64,
}

/// Traffic on one interface that TCP does not explain. `connections` must be
/// those that use this interface, over the same time as the two rates.
pub fn not_tcp<'a>(
    link_rx_bps: f64,
    link_tx_bps: f64,
    connections: impl Iterator<Item = &'a Connection>,
) -> Rates {
    let (rx, tx) = connections.fold((0.0, 0.0), |(rx, tx), c| {
        (rx + c.rx_wire_bps, tx + c.tx_wire_bps)
    });
    let rest = |link: f64, tcp: f64| {
        let rest = link - tcp;
        if rest > FLOOR_BPS.max(link * TOLERANCE) {
            rest
        } else {
            0.0
        }
    };
    Rates {
        rx_bps: rest(link_rx_bps, rx),
        tx_bps: rest(link_tx_bps, tx),
    }
}

/// UDP packets of this machine and packets it passes on for others, per second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Packets {
    pub received: f64,
    pub sent: f64,
    /// Containers and virtual machines reach the internet this way.
    pub forwarded: f64,
}

/// Kernel totals; same-host packets are in them.
#[derive(Default)]
pub struct PacketCounter {
    before: Option<([u64; 3], Instant)>,
}

impl PacketCounter {
    /// Rates since the previous call; `None` in the first one or unreadable.
    pub fn collect(&mut self) -> Option<Packets> {
        let now = parse_packets(
            &fs::read_to_string("/proc/net/snmp").ok()?,
            // Missing when IPv6 is off.
            &fs::read_to_string("/proc/net/snmp6").unwrap_or_default(),
        )?;
        let at = Instant::now();
        let (old, then) = self.before.replace((now, at))?;
        let secs = at.duration_since(then).as_secs_f64();
        let rate = |i: usize| now[i].saturating_sub(old[i]) as f64 / secs.max(1e-3);
        Some(Packets {
            received: rate(0),
            sent: rate(1),
            forwarded: rate(2),
        })
    }
}

/// Received, sent and forwarded packets.
fn parse_packets(v4: &str, v6: &str) -> Option<[u64; 3]> {
    let four = |group: &str, name: &str| {
        let mut lines = v4.lines().filter(|l| l.starts_with(group));
        let at = lines.next()?.split_whitespace().position(|w| w == name)?;
        lines
            .next()?
            .split_whitespace()
            .nth(at)?
            .parse::<u64>()
            .ok()
    };
    let six = |name: &str| {
        v6.lines()
            .find_map(|l| l.strip_prefix(name)?.trim().parse::<u64>().ok())
            .unwrap_or(0)
    };
    Some([
        four("Udp:", "InDatagrams")? + six("Udp6InDatagrams"),
        four("Udp:", "OutDatagrams")? + six("Udp6OutDatagrams"),
        four("Ip:", "ForwDatagrams")? + six("Ip6OutForwDatagrams"),
    ])
}

/// The traffic of the real links in parts, as sure as each can be known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Split {
    /// Measured per connection by the kernel, headers estimated.
    pub tcp: Rates,
    /// Not TCP, and this machine did move UDP packets: an estimate.
    pub udp: Rates,
    /// Neither: traffic of containers, virtual machines or other protocols.
    pub other: Rates,
}

/// Largest payload one counted UDP packet can stand for: the kernel joins
/// packets of a stream before it counts them.
const LARGEST_PACKET: f64 = 65_535.0;

/// `rest` is what TCP does not explain; see [`not_tcp`].
pub fn split(tcp: Rates, rest: Rates, packets: Option<Packets>) -> Split {
    let part = |rest: f64, count: fn(Packets) -> f64| {
        // Without the counter nothing says that it was UDP.
        let udp = packets.map_or(0.0, |p| rest.min(count(p) * LARGEST_PACKET));
        (udp, rest - udp)
    };
    let (rx, other_rx) = part(rest.rx_bps, |p| p.received);
    let (tx, other_tx) = part(rest.tx_bps, |p| p.sent);
    Split {
        tcp,
        udp: Rates {
            rx_bps: rx,
            tx_bps: tx,
        },
        other: Rates {
            rx_bps: other_rx,
            tx_bps: other_tx,
        },
    }
}

/// Counts UDP payload per process inside the kernel and ends by itself after
/// `seconds`, or earlier when the program that asked for it ends. An IPv6
/// socket that sends IPv4 runs through both send functions and is counted once.
///
/// Received bytes are taken where the kernel hands a packet over. The return of
/// the receive functions misses calls while many threads wait, and counts
/// packets that are only looked at; it serves where the first is not reached.
/// All these values are 32 bits wide: read as 64, an error is four billion.
const COUNTER: &str = "\
kprobe:udpv6_sendmsg { @v6[tid] = 1; }
kretprobe:udpv6_sendmsg { if ((int32)retval > 0) { @tx[pid] = sum((int32)retval); } delete(@v6[tid]); }
kretprobe:udp_sendmsg /!@v6[tid]/ { if ((int32)retval > 0) { @tx[pid] = sum((int32)retval); } }
kprobe:skb_consume_udp { if ((int32)arg2 > 0) { @rx[pid] = sum((int32)arg2); } }
kretprobe:udp_recvmsg,kretprobe:udpv6_recvmsg { if ((int32)retval > 0) { @returned[pid] = sum((int32)retval); } }
interval:s:SECONDS { clear(@v6); exit(); }
tracepoint:sched:sched_process_exit /pid == OWNER && tid == pid/ { clear(@v6); exit(); }
";

/// Where distributions install it. What runs as administrator is not looked up
/// in `PATH`, which any program of the user can change.
const PLACES: [&str; 2] = ["/usr/bin/bpftrace", "/usr/sbin/bpftrace"];

pub fn counter_installed() -> bool {
    PLACES.iter().any(|p| Path::new(p).is_file())
}

/// Program and arguments. Needs administrator rights, so it is only ever run
/// at the user's explicit request.
pub fn counter_command(seconds: u32) -> (&'static str, Vec<String>) {
    let script = COUNTER
        .replace("SECONDS", &seconds.to_string())
        .replace("OWNER", &std::process::id().to_string());
    let program = PLACES.iter().find(|p| Path::new(p).is_file());
    (
        program.unwrap_or(&PLACES[0]),
        vec!["-f".into(), "json".into(), "-e".into(), script],
    )
}

/// Bytes `(received, sent)` per process from the counter's output.
pub fn parse_counter(json_lines: &str) -> HashMap<u32, (u64, u64)> {
    let mut received = map(json_lines, "\"@rx\":");
    if received.is_empty() {
        received = map(json_lines, "\"@returned\":");
    }
    let mut out: HashMap<u32, (u64, u64)> = HashMap::new();
    for (pid, bytes) in received {
        out.entry(pid).or_default().0 += bytes;
    }
    for (pid, bytes) in map(json_lines, "\"@tx\":") {
        out.entry(pid).or_default().1 += bytes;
    }
    out
}

fn map(json_lines: &str, name: &str) -> Vec<(u32, u64)> {
    json_lines
        .lines()
        .filter_map(|l| Some(l.split_once(name)?.1.split_once('{')?.1.split_once('}')?.0))
        .flat_map(|body| body.split(','))
        .filter_map(|pair| {
            let number = |s: &str| s.trim().trim_matches('"').parse::<u64>().ok();
            let (pid, bytes) = pair.split_once(':')?;
            Some((number(pid)? as u32, number(bytes)?))
        })
        .collect()
}

#[cfg(test)]
#[path = "udp_tests.rs"]
mod tests;
