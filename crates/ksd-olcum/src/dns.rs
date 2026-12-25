//! Response time of the configured name servers.
//!
//! Asks for the address of a root name server. The question says nothing about
//! what the user does. It must be an address: small resolvers in phones and
//! routers leave questions about name servers unanswered.

use std::fs;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::reading::Why;

/// The query after its identifier: type A for `a.root-servers.net`.
const QUESTION: &[u8] = b"\x01\0\0\x01\0\0\0\0\0\0\x01a\x0croot-servers\x03net\0\0\x01\0\x01";
const PORT: u16 = 53;

#[derive(Clone, Debug, PartialEq)]
pub struct DnsServer {
    pub address: IpAddr,
    pub sent: u32,
    pub answered: u32,
    /// Answers in which the server reported an error.
    pub refused: u32,
    pub median_ms: Option<f64>,
}

/// Servers that really get the queries, not the local stub in front of them.
pub fn servers() -> Vec<IpAddr> {
    ["/run/systemd/resolve/resolv.conf", "/etc/resolv.conf"]
        .iter()
        .find_map(|p| fs::read_to_string(p).ok())
        .map(|s| parse_servers(&s))
        .unwrap_or_default()
}

/// Name an address goes by, asked from the configured name servers.
pub fn name_of(address: IpAddr) -> Option<String> {
    let mut host = [0u8; 256];
    let get = |sa: *const libc::sockaddr, len: usize, host: &mut [u8; 256]| {
        // SAFETY: `sa` points to a socket address of `len` bytes and the
        // buffer has the length that is passed along.
        unsafe {
            libc::getnameinfo(
                sa,
                len as u32,
                host.as_mut_ptr().cast(),
                host.len() as u32,
                std::ptr::null_mut(),
                0,
                libc::NI_NAMEREQD,
            )
        }
    };
    // SAFETY: plain C structs for which all-zero is valid.
    let (mut v4, mut v6): (libc::sockaddr_in, libc::sockaddr_in6) = unsafe { std::mem::zeroed() };
    let failed = match address {
        IpAddr::V4(a) => {
            v4.sin_family = libc::AF_INET as u16;
            v4.sin_addr.s_addr = u32::from_ne_bytes(a.octets());
            get((&raw const v4).cast(), size_of_val(&v4), &mut host)
        }
        IpAddr::V6(a) => {
            v6.sin6_family = libc::AF_INET6 as u16;
            v6.sin6_addr.s6_addr = a.octets();
            get((&raw const v6).cast(), size_of_val(&v6), &mut host)
        }
    };
    if failed != 0 {
        return None;
    }
    let name = std::ffi::CStr::from_bytes_until_nul(&host).ok()?;
    Some(name.to_str().ok()?.to_string())
}

fn parse_servers(text: &str) -> Vec<IpAddr> {
    text.lines()
        .filter_map(|l| l.strip_prefix("nameserver")?.trim().parse().ok())
        .collect()
}

pub fn ask(address: IpAddr, count: u32, limit: Duration) -> Result<DnsServer, Why> {
    ask_at(SocketAddr::new(address, PORT), count, limit)
}

fn ask_at(server: SocketAddr, count: u32, limit: Duration) -> Result<DnsServer, Why> {
    let any: IpAddr = match server.ip() {
        IpAddr::V4(_) => [0u8; 4].into(),
        IpAddr::V6(_) => [0u8; 16].into(),
    };
    let io = |e: std::io::Error| Why::from(&e);
    let sock = UdpSocket::bind((any, 0)).map_err(io)?;
    sock.connect(server).map_err(|_| Why::NoTarget)?;
    sock.set_read_timeout(Some(limit)).map_err(io)?;
    let mut out = DnsServer {
        address: server.ip(),
        sent: count,
        answered: 0,
        refused: 0,
        median_ms: None,
    };
    let mut times = Vec::new();
    for n in 0..count {
        let id = (0x4b53 + n as u16).to_be_bytes();
        let query: Vec<u8> = [&id, QUESTION].concat();
        let started = Instant::now();
        if sock.send(&query).is_err() {
            continue;
        }
        let mut buf = [0u8; 1500];
        while started.elapsed() < limit {
            match sock.recv(&mut buf) {
                // A late answer to an earlier question does not count.
                Ok(n) if n >= 12 && buf[..2] == id => {
                    times.push(started.elapsed().as_secs_f64() * 1000.0);
                    out.answered += 1;
                    out.refused += u32::from(buf[3] & 0x0f != 0);
                    break;
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }
    times.sort_by(f64::total_cmp);
    out.median_ms = times.get(times.len() / 2).copied();
    Ok(out)
}

#[cfg(test)]
#[path = "dns_tests.rs"]
mod tests;
